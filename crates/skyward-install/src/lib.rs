pub mod adb;
pub mod asked;
pub mod blockmap;
pub mod commands;
pub mod fuse;
pub mod image;
pub mod keep;
pub mod ota;
pub mod package;
pub mod script;
pub mod signature;
pub mod wipe;

#[cfg(target_os = "android")]
mod ffs;
#[cfg(target_os = "android")]
mod run;

pub use image::{Filesystem, ImageKind, Place, Ramdisk, Target};
#[cfg(target_os = "android")]
pub use run::{Detach, Installer};
use skyward_info::{Battery, Charge};
use skyward_vab::{Slot, SnapshotState};

const BATTERY_ALONE: u8 = 20;
const BATTERY_CHARGING: u8 = 15;

pub fn least_charge(charging: bool) -> u8 {
    if charging {
        BATTERY_CHARGING
    } else {
        BATTERY_ALONE
    }
}

pub fn battery_refusal(battery: &Battery) -> Option<Refusal> {
    let charging = matches!(
        battery.charge,
        Charge::Charging | Charge::Full | Charge::NotCharging
    );
    (battery.level < least_charge(charging)).then_some(Refusal::Battery {
        level: battery.level,
        charging,
    })
}

pub const ENGINE_LOG: &str = "/skyward/run/update_engine.log";

pub const SCRIPT_LOG: &str = "/skyward/run/install-script.log";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub keep: bool,

    pub signed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Waiting,

    Checking {
        size: u64,
    },

    Ready {
        version: Option<String>,
        wipe: bool,
    },

    Installing {
        version: Option<String>,
    },

    Overwriting,

    Image {
        kind: ImageKind,
        size: u64,
        partitions: Vec<Target>,
    },

    Script,

    System {
        name: String,
        version: String,
        sizes: Vec<u64>,
    },

    Running,

    Print(String),
    Progress(Stage),

    Reflashed(Reflash),

    Wipe,

    Reboot(String),

    Done(Outcome),
    Finished(Outcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reflash {
    Written(Vec<Slot>),

    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Writing {
        done: u64,
        total: u64,
    },

    Verifying {
        index: usize,
        count: usize,
        partition: String,
    },

    Finishing,

    Resizing,

    Flashing {
        done: u64,
        total: u64,
    },

    Script {
        thousandths: u16,
    },

    Signature {
        done: u64,
        total: u64,
    },

    Reflashing {
        done: u64,
        total: u64,
    },

    Allocating {
        done: u64,
        total: u64,
    },

    Root {
        done: u64,
        total: u64,
    },

    Storing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Installed { slot: Slot, wipe: bool },

    Flashed { partition: String, slots: Vec<Slot> },

    Ran { wipe_cache: bool },

    SystemInstalled { name: String },

    Cancelled,

    Refused(Refusal),
    Failed(Failure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Unknown,

    Image,

    NotAb(String),

    NotBrick(String),

    NoSerial,

    Panicked,

    OtherDevice(String),

    OtherSerial,

    Incremental,

    Older { package: i64, installed: i64 },

    OlderPatch { package: String, installed: String },

    NoPartition,

    Battery { level: u8, charging: bool },

    Pending(SnapshotState),

    OldHost,

    Unsigned,

    Unverified,

    SystemAsked,

    DataClosed,

    SystemInstalled(String),

    NoRoom { least: u64, room: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Engine(i32),

    Script(i32),

    Disconnected,

    Unreadable(String),

    Changed,

    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Flash { partition: String, slots: Vec<Slot> },

    Install,

    InstallSystem { size: u64 },

    Wiped(bool),

    Cancel,
}
