use anyhow::{Context, Result};
use skyward_systems::{Overview, State, Who, install};
use skyward_vab::Slot;
use std::os::fd::RawFd;
use std::sync::mpsc::{self, Sender};

pub enum Task {
    Read,

    Resume,

    Switch(Who),

    SwitchNamed(String),

    Remove,
}

pub enum Event {
    Resumed(Who),

    NotResumed(String),

    Switched(Who),

    Failed(String),

    Read(Result<Overview, String>),
}

pub fn next_slot() -> Result<Slot> {
    let (binder, hardware) = (
        skyward_binder::driver::Binder::open()?,
        skyward_binder::driver::Binder::hardware()?,
    );
    let control = skyward_vab::boot::BootControl::open(&binder, &hardware)?;
    Ok(control.slots()?.active)
}

fn read(version_prop: &str) -> Result<Overview> {
    let current = skyward_vab::current_slot()?.context("not an A/B phone")?;
    let props = skyward_info::installed_props(current)?;
    let state = install::state()?;
    let changed = match state.system {
        Some(_) => install::changed(&state, next_slot()?)?,
        None => false,
    };
    let held = install::held(&state, current)?;
    Ok(install::overview(
        &state,
        skyward_systems::installed_name(&props, version_prop),
        changed,
        held,
    ))
}

fn starting(state: &State) -> Who {
    match state.occupied {
        Some(_) => Who::Other,
        None => Who::Installed,
    }
}

fn resume() -> Result<Option<Who>> {
    Ok(match install::resume()? {
        true => Some(starting(&install::state()?)),
        false => None,
    })
}

fn switch(to: Who) -> Result<()> {
    install::resume()?;
    if starting(&install::state()?) == to {
        return Ok(());
    }
    install::switch_to(next_slot()?, to)
}

fn switched(done: Result<Who>) -> Event {
    match done {
        Ok(to) => Event::Switched(to),
        Err(e) => Event::Failed(format!("{e:#}")),
    }
}

fn named(name: &str) -> Result<Who> {
    Who::named(name, &install::state()?)
        .with_context(|| format!("no system named {name:?} is installed"))
}

pub struct Worker {
    tasks: Sender<Task>,

    pending: usize,
    worker: skyward_sys::worker::Worker<Event>,
}

impl Worker {
    pub fn start(version_prop: String) -> Result<Worker> {
        let (tasks, todo) = mpsc::channel::<Task>();
        let worker = skyward_sys::worker::Worker::start("systems", move |tell| {
            for task in todo {
                let told = match task {
                    Task::Read => None,
                    Task::Resume => match resume() {
                        Ok(resumed) => resumed.map(Event::Resumed),
                        Err(e) => Some(Event::NotResumed(format!("{e:#}"))),
                    },
                    Task::Switch(to) => Some(switched(switch(to).map(|()| to))),
                    Task::SwitchNamed(name) => Some(switched(
                        named(&name).and_then(|to| switch(to).map(|()| to)),
                    )),
                    Task::Remove => install::remove()
                        .err()
                        .map(|e| Event::Failed(format!("{e:#}"))),
                };
                if let Some(event) = told {
                    tell.tell(event);
                }
                tell.tell(Event::Read(
                    read(&version_prop).map_err(|e| format!("{e:#}")),
                ));
            }
        })?;
        Ok(Worker {
            tasks,
            pending: 0,
            worker,
        })
    }

    pub fn send(&mut self, task: Task) {
        self.tasks
            .send(task)
            .expect("the systems' worker takes tasks while the screen holds it");
        self.pending += 1;
    }

    pub fn fd(&self) -> RawFd {
        self.worker.fd()
    }

    pub fn busy(&self) -> bool {
        self.pending > 0
    }

    pub fn events(&mut self) -> Vec<Event> {
        let events = self.worker.events();
        self.pending -= events
            .iter()
            .filter(|e| matches!(e, Event::Read(_)))
            .count();
        events
    }
}
