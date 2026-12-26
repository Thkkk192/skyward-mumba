use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub lang: Lang,

    pub language_chosen: bool,
    pub dark: bool,
    pub brightness: f32,

    pub screen_off: usize,

    pub follow_system_zone: bool,

    pub time_zone: usize,

    pub system_zone: Option<SystemZone>,

    pub now: i64,
    pub vibrate: bool,

    pub vibration: f32,

    pub file_transfer: bool,
    pub reboot: usize,

    pub wipe: [bool; WIPES.len()],

    pub cache_partition: bool,

    pub phone_logs: usize,
    pub pattern: Vec<usize>,

    pub confirm: f32,
    pub install: Install,

    pub source: Source,

    pub package_name: Option<String>,

    pub script_output: Vec<String>,

    pub check_signature: bool,

    pub recovery_partitions: bool,

    pub keep_recovery: bool,

    pub reflash: Option<Reflash>,

    pub mounts: Result<Vec<MountRow>, String>,
    pub mount_failure: Option<MountFailure>,

    pub backup: [bool; 5],

    pub backup_to: Place,
    pub compress: bool,
    pub verify: bool,

    pub backups: Vec<BackupEntry>,

    pub restore: Option<(BackupEntry, [bool; 5])>,

    pub backup_job: Option<BackupJob>,

    pub logs: [bool; 2],

    pub logs_to: usize,

    pub boot_slots: Option<Result<BootSlots, String>>,

    pub next_slot: Option<Slot>,

    pub dual_boot: bool,

    pub systems: Option<Result<Overview, String>>,

    pub system_pick: Option<Who>,

    pub systems_work: Option<SystemsWork>,

    pub system_notice: Option<String>,

    pub data: Data,
    pub code: String,

    pub search: String,

    pub layer: Layer,

    pub held: Option<Action>,

    pub files: Folder,

    pub storage: Folder,

    pub usb_drive: Option<UsbDrive>,
    pub drive: Folder,

    pub file: Option<FileRow>,
    pub fastboot: Fastboot,
    pub erase: Erase,
    pub asked: Asked,

    pub clip: Option<Clip>,

    pub new_name: String,

    pub editor: Option<Editor>,

    pub asking_delete: bool,

    pub clash: Option<(Clip, String, Vec<String>)>,

    pub job: Option<FileJob>,

    pub relabel: Option<RelabelJob>,

    pub filesystems: Option<Result<Vec<FsRow>, String>>,

    pub fs_chosen: usize,
    pub fs_action: FsAction,

    pub part_work: Option<PartWork>,

    pub update: Standing,
}

impl Default for State {
    fn default() -> Self {
        State {
            lang: Lang::Hans,
            language_chosen: false,
            dark: false,
            brightness: SLIDER_START,

            screen_off: 3,
            follow_system_zone: true,
            time_zone: listed(FIRST_ZONE).expect("the first zone is one listed"),
            system_zone: None,
            now: 0,
            vibrate: true,
            vibration: SLIDER_START,
            file_transfer: true,
            reboot: 0,
            wipe: [false; WIPES.len()],
            cache_partition: false,
            phone_logs: 0,
            pattern: Vec::new(),
            confirm: 0.0,
            install: Install::Idle,
            source: Source::Computer,
            package_name: None,
            script_output: Vec::new(),
            check_signature: false,
            recovery_partitions: false,
            keep_recovery: true,
            reflash: None,
            mounts: Ok(Vec::new()),
            mount_failure: None,
            backup: [true, true, false, false, true],
            backup_to: Place::Storage,
            compress: false,
            verify: true,
            backups: Vec::new(),
            restore: None,
            backup_job: None,
            logs: [true, true],
            logs_to: 0,
            boot_slots: None,
            next_slot: None,
            dual_boot: false,
            systems: None,
            system_pick: None,
            systems_work: None,
            system_notice: None,
            data: Data::Closed,
            code: String::new(),
            search: String::new(),
            layer: Layer::Letters,
            held: None,
            files: Folder::new("/"),
            storage: Folder::new(""),
            usb_drive: None,
            drive: Folder::new(""),
            file: None,
            fastboot: Fastboot {
                running: false,
                link: UsbLink::Unplugged,
            },
            erase: Erase::default(),
            asked: Asked::default(),
            clip: None,
            new_name: String::new(),
            editor: None,
            asking_delete: false,
            clash: None,
            job: None,
            relabel: None,
            filesystems: None,
            fs_chosen: 0,
            fs_action: FsAction::Repair,
            part_work: None,
            update: Standing::None,
        }
    }
}

impl State {
    pub fn key_held(&self) -> Option<Cap> {
        match self.held {
            Some(Action::Type(cap)) => Some(cap),
            _ => None,
        }
    }

    pub fn folder(&self, screen: Screen) -> &Folder {
        match screen {
            Screen::Files => &self.files,
            Screen::Choose(Place::Storage) => &self.storage,
            Screen::Choose(Place::UsbDrive) => &self.drive,
            other => unreachable!("{other:?} lists no folder"),
        }
    }

    pub(super) fn folder_mut(&mut self, screen: Screen) -> &mut Folder {
        match screen {
            Screen::Files => &mut self.files,
            Screen::Choose(Place::Storage) => &mut self.storage,
            Screen::Choose(Place::UsbDrive) => &mut self.drive,
            other => unreachable!("{other:?} lists no folder"),
        }
    }

    pub fn place_open(&self, place: Place) -> bool {
        match place {
            Place::Storage => self.data.storage_open(),
            Place::UsbDrive => self.usb_drive == Some(UsbDrive::Shown),
        }
    }

    pub fn offers(&self, screen: Screen) -> bool {
        match screen {
            Screen::Systems => self.dual_boot,
            _ => true,
        }
    }
}
