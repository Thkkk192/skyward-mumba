use crate::worker::{self, Told};
use anyhow::{Context, Result};
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const WAKEUP_COUNT: &str = "/sys/power/wakeup_count";

const STATE: &str = "/sys/power/state";

const MEM_SLEEP: &str = "/sys/power/mem_sleep";

const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_MOST: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slept {
    Woke,

    Refused(String),
}

struct Leave {
    allowed: bool,
    not_before: Instant,
}

pub struct Sleeper {
    leave: Arc<(Mutex<Leave>, Condvar)>,
    told: Told<Slept>,
}

impl Sleeper {
    pub fn start() -> Result<Sleeper> {
        fs::write(MEM_SLEEP, "s2idle").with_context(|| format!("write s2idle to {MEM_SLEEP}"))?;
        let (tell, told) = worker::telling().context("make the sleeper's wake pipe")?;
        let leave = Arc::new((
            Mutex::new(Leave {
                allowed: false,
                not_before: Instant::now(),
            }),
            Condvar::new(),
        ));
        let shared = leave.clone();
        thread::Builder::new()
            .name("sleeper".into())
            .spawn(move || {
                let mut retry = RETRY_FIRST;
                loop {
                    let (lock, cvar) = &*shared;
                    {
                        let mut l = lock
                            .lock()
                            .expect("the sleeper's leave is not held by a thread that panicked");
                        while !l.allowed || Instant::now() < l.not_before {
                            l = if l.allowed {
                                let left = l.not_before.saturating_duration_since(Instant::now());
                                cvar.wait_timeout(l, left)
                                    .expect(
                                        "the sleeper's leave is not held by a thread that panicked",
                                    )
                                    .0
                            } else {
                                cvar.wait(l).expect(
                                    "the sleeper's leave is not held by a thread that panicked",
                                )
                            };
                        }
                    }
                    let slept = sleep(|| {
                        lock.lock()
                            .expect("the sleeper's leave is not held by a thread that panicked")
                            .allowed
                    });
                    let Some(slept) = slept else { continue };
                    {
                        let mut l = lock
                            .lock()
                            .expect("the sleeper's leave is not held by a thread that panicked");
                        l.allowed = false;
                        match &slept {
                            Slept::Woke => retry = RETRY_FIRST,
                            Slept::Refused(_) => {
                                l.not_before = Instant::now() + retry;
                                retry = (retry * 2).min(RETRY_MOST);
                            }
                        }
                    }

                    tell.tell(slept);
                }
            })
            .context("start the sleeper")?;
        Ok(Sleeper { leave, told })
    }

    pub fn fd(&self) -> RawFd {
        self.told.fd()
    }

    pub fn allow(&self, allowed: bool) {
        let (lock, cvar) = &*self.leave;
        let mut l = lock
            .lock()
            .expect("the sleeper's leave is not held by a thread that panicked");
        if l.allowed != allowed {
            l.allowed = allowed;
            cvar.notify_one();
        }
    }

    pub fn slept(&self) -> Vec<Slept> {
        self.told.take()
    }
}

pub struct Wakeful {
    epoll: OwnedFd,
}

impl Wakeful {
    pub fn new() -> Result<Wakeful> {
        let fd = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error()).context("make an epoll set");
        }
        Ok(Wakeful {
            epoll: unsafe { OwnedFd::from_raw_fd(fd) },
        })
    }

    pub fn add(&self, fd: RawFd) -> Result<()> {
        let mut event = libc::epoll_event {
            events: (libc::EPOLLIN | libc::EPOLLWAKEUP) as u32,
            u64: fd as u64,
        };
        if unsafe { libc::epoll_ctl(self.epoll.as_raw_fd(), libc::EPOLL_CTL_ADD, fd, &mut event) }
            != 0
        {
            return Err(io::Error::last_os_error()).context("follow a file in the epoll set");
        }
        Ok(())
    }

    pub fn fd(&self) -> RawFd {
        self.epoll.as_raw_fd()
    }
}

fn sleep(allowed: impl Fn() -> bool) -> Option<Slept> {
    let count = match fs::read_to_string(WAKEUP_COUNT) {
        Ok(count) => count,
        Err(e) => return Some(Slept::Refused(format!("read {WAKEUP_COUNT}: {e}"))),
    };
    if !allowed() {
        return None;
    }
    if let Err(e) = fs::write(WAKEUP_COUNT, count.trim()) {
        return Some(Slept::Refused(format!(
            "a wakeup event came as the phone was to sleep: {e}"
        )));
    }
    Some(match fs::write(STATE, "mem") {
        Ok(()) => Slept::Woke,
        Err(e) => Slept::Refused(format!("the kernel would not suspend: {e}")),
    })
}
