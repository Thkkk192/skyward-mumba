use crate::relabel;
use anyhow::Result;
use skyward_files::{Cancelled, Clash, Ownership, Progress, Relabeling};
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

pub enum Task {
    Copy {
        from: PathBuf,
        into: PathBuf,
        clash: Clash,
        ownership: Ownership,
    },
    Move {
        from: PathBuf,
        into: PathBuf,
        clash: Clash,
        ownership: Ownership,
    },
    Delete {
        path: PathBuf,
    },

    Relabel {
        rules: Vec<PathBuf>,
    },
}

#[derive(Clone)]
pub enum End {
    Done,

    Stopped,
    Failed(String),
}

#[derive(Clone)]
pub enum Event {
    Progress(Progress),
    Relabeling(Relabeling),
    Ended(End),
}

pub struct Worker {
    cancel: Arc<AtomicBool>,

    worker: skyward_sys::worker::Worker<Event>,
}

impl Worker {
    pub fn start(task: Task) -> Result<Worker> {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let worker = skyward_sys::worker::Worker::start("files", move |tell| {
            let mut told = Instant::now() - PROGRESS_EVERY;
            let mut last = None;
            let mut report = |event: Event| {
                if told.elapsed() >= PROGRESS_EVERY {
                    told = Instant::now();
                    tell.tell(event.clone());
                }
                last = Some(event);
            };
            let mut progress = |p: Progress| report(Event::Progress(p));
            let ended = match task {
                Task::Copy {
                    from,
                    into,
                    clash,
                    ownership,
                } => skyward_files::copy(&[from], &into, clash, ownership, &stop, &mut progress),
                Task::Move {
                    from,
                    into,
                    clash,
                    ownership,
                } => {
                    skyward_files::move_into(&[from], &into, clash, ownership, &stop, &mut progress)
                }
                Task::Delete { path } => skyward_files::delete(&[path], &stop, &mut progress),
                Task::Relabel { rules } => {
                    relabel::run(&rules, &stop, &mut |r| report(Event::Relabeling(r)))
                }
            };

            if let Some(event) = last {
                tell.tell(event);
            }
            tell.tell(Event::Ended(match ended {
                Ok(()) => End::Done,
                Err(e) if e.is::<Cancelled>() => End::Stopped,
                Err(e) => End::Failed(format!("{e:#}")),
            }));
        })?;
        Ok(Worker { cancel, worker })
    }

    pub fn fd(&self) -> RawFd {
        self.worker.fd()
    }

    pub fn events(&self) -> Vec<Event> {
        self.worker.events()
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
