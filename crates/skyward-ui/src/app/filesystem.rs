use super::*;

pub const DATA_PARTITION: &str = "data";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsRow {
    pub name: String,
    pub mount_point: String,

    pub filesystem: Option<String>,

    pub size: u64,

    pub others: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsAction {
    Repair,

    Remake(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsChoice {
    Repair,
    Remake(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartWork {
    pub kind: PartKind,

    pub asked: bool,

    pub items: Vec<(String, ItemState)>,

    pub output: Vec<String>,

    pub outcome: Option<Result<(), PartStop>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartKind {
    Disable,

    Unshare,
    Repair,

    Remake(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemState {
    Waiting,
    Working,
    Ended(ItemEnd),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemEnd {
    Erased,
    Unshared,

    NotShared(String),

    Clean,
    Fixed,
    Made,

    Failed(Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartStop {
    Refused(Refusal),

    Unmounted(&'static str),
    Failed(String),
}

impl App {
    pub fn set_filesystems(&mut self, rows: Result<Vec<FsRow>, String>) {
        self.state.filesystems = Some(rows);
        self.refresh();
    }

    pub(super) fn fs_row(&self) -> Option<&FsRow> {
        self.state
            .filesystems
            .as_ref()?
            .as_ref()
            .ok()?
            .get(self.state.fs_chosen)
    }

    pub fn part_work_started(&mut self, kind: PartKind, asked: bool) {
        self.state.part_work = Some(PartWork {
            kind,
            asked,
            items: Vec::new(),
            output: Vec::new(),
            outcome: None,
        });
        match asked {
            true => {
                self.stack = vec![(Screen::PartWork, 0.0, Focus::Unset)];
                self.reset_split_caches();
                self.settle_page();
            }
            false => self.open(Screen::PartWork),
        }
        self.refresh();
    }

    pub fn part_listed(&mut self, names: Vec<String>) {
        let work = self
            .state
            .part_work
            .as_mut()
            .expect("only work under way lists its partitions");
        work.items = names
            .into_iter()
            .map(|name| (name, ItemState::Waiting))
            .collect();
        self.refresh();
    }

    pub fn part_at(&mut self, index: usize) {
        let work = self
            .state
            .part_work
            .as_mut()
            .expect("only work under way moves on");
        work.items[index].1 = ItemState::Working;
        self.refresh();
    }

    pub fn part_ended(&mut self, index: usize, end: ItemEnd, said: &str) {
        let work = self
            .state
            .part_work
            .as_mut()
            .expect("only work under way ends a partition");
        work.items[index].1 = ItemState::Ended(end);
        let lines: Vec<String> = said
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        if !lines.is_empty() {
            work.output = lines[lines.len().saturating_sub(SCRIPT_LINES)..].to_vec();
        }
        self.refresh();
    }

    pub fn part_work_ended(&mut self, outcome: Result<(), PartStop>, now: u64) {
        let work = self
            .state
            .part_work
            .as_mut()
            .expect("only work under way ends");
        let failed = outcome.is_err()
            || work
                .items
                .iter()
                .any(|(_, s)| matches!(s, ItemState::Ended(ItemEnd::Failed(_))));
        let lit = failed || !work.asked;
        let data = work.kind == PartKind::Repair
            && work.items.iter().any(|(name, _)| name == DATA_PARTITION);
        work.outcome = Some(outcome);
        if data && self.state.data != Data::Erased {
            self.state.data = Data::Closed;
        }
        if lit {
            self.wake(now);
        }
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    fn fs_rows() -> Vec<FsRow> {
        let row = |name: &str, filesystem: Option<&str>, others: &[&str]| FsRow {
            name: name.into(),
            mount_point: format!("/{name}"),
            filesystem: filesystem.map(str::to_string),
            size: 64 << 20,
            others: others.iter().map(|o| o.to_string()).collect(),
        };
        vec![
            row("data", None, &[]),
            row("metadata", Some("f2fs"), &[]),
            row("cache", Some("ext4"), &["f2fs"]),
        ]
    }

    #[test]
    fn the_filesystem_page_does_to_a_partition_what_is_chosen_and_reads_them_again_after() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Advanced, W, H, PPD);
        assert_eq!(
            tap(&mut app, &f, &i, Action::Open(Screen::Filesystems)),
            vec![Effect::ReadFilesystems]
        );
        app.set_filesystems(Ok(fs_rows()));
        tap(&mut app, &f, &i, Action::OpenFilesystem(2));
        assert_eq!(app.screen(), Screen::Filesystem);
        assert_eq!(
            app.state.fs_action,
            FsAction::Repair,
            "a repair, which changes nothing the partition holds, to begin with"
        );
        tap(&mut app, &f, &i, Action::ChooseFs(FsChoice::Remake(0)));
        assert_eq!(app.state.fs_action, FsAction::Remake("f2fs".into()));
        let remake = Effect::Filesystem {
            name: "cache".into(),
            action: FsAction::Remake("f2fs".into()),
        };
        assert_eq!(swipe(&mut app, &f, &i, Confirm::Filesystem), vec![remake]);
        app.part_work_started(PartKind::Remake("f2fs".into()), false);
        assert_eq!(app.screen(), Screen::PartWork);
        app.part_listed(vec!["cache".into()]);
        app.part_at(0);
        assert!(!app.frame(&f, &i).back, "no going back while it works");
        app.key(Key::Back, 0);
        assert_eq!(
            (app.screen(), toast(&app)),
            (Screen::PartWork, Some("请等待完成后再返回"))
        );
        app.part_ended(0, ItemEnd::Made, "");
        app.part_work_ended(Ok(()), 0);
        assert!(app.frame(&f, &i).back);
        assert_eq!(
            tap_at(&mut app, &f, &i, Action::Back, 2000),
            vec![Effect::ReadFilesystems],
            "the partition may hold another now"
        );
        assert_eq!(app.screen(), Screen::Filesystem);
        assert_eq!(app.state.part_work, None);
        assert_eq!(
            app.state.fs_action,
            FsAction::Repair,
            "what to do to it is chosen afresh"
        );
    }

    #[test]
    fn work_on_the_data_partition_waits_for_it_to_open_and_leaves_it_closed() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Filesystems, W, H, PPD);
        app.set_filesystems(Ok(fs_rows()));
        tap(&mut app, &f, &i, Action::OpenFilesystem(0));
        tap(&mut app, &f, &i, Action::ChooseFs(FsChoice::Repair));
        app.state.data = Data::Opening;
        app.refresh();
        assert!(swipe(&mut app, &f, &i, Confirm::Filesystem).is_empty());
        assert_eq!(toast(&app), Some("正在打开 data 分区，请稍后再试"));
        app.state.data = Data::Open;
        app.refresh();
        let repair = Effect::Filesystem {
            name: "data".into(),
            action: FsAction::Repair,
        };
        assert_eq!(swipe(&mut app, &f, &i, Confirm::Filesystem), vec![repair]);
        app.part_work_started(PartKind::Repair, false);
        app.part_listed(vec!["data".into()]);
        app.part_at(0);
        app.part_ended(
            0,
            ItemEnd::Fixed,
            "[FSCK] valid_block_count matching with CP   [Fail]\n\nDone: 3.2 secs\n",
        );
        app.part_work_ended(Ok(()), 0);
        let work = app
            .state
            .part_work
            .clone()
            .expect("the page shows how it ended");
        assert_eq!(
            work.items,
            [("data".to_string(), ItemState::Ended(ItemEnd::Fixed))]
        );
        assert_eq!(
            work.output,
            [
                "[FSCK] valid_block_count matching with CP   [Fail]",
                "Done: 3.2 secs"
            ],
            "blank lines left out"
        );
        assert_eq!(
            app.state.data,
            Data::Closed,
            "worked on, the partition is closed"
        );
    }

    #[test]
    fn partition_work_the_system_asked_for_is_the_only_page_and_offers_somewhere_to_go_only_when_it_fell_short()
     {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Home, W, H, PPD);
        app.part_work_started(PartKind::Disable, true);
        assert_eq!(app.stack.len(), 1);
        assert_eq!(app.screen(), Screen::PartWork);
        app.part_listed(vec![
            "/dev/block/by-name/userdata".into(),
            "/dev/block/by-name/metadata".into(),
        ]);
        app.part_at(0);
        app.part_ended(0, ItemEnd::Erased, "");
        app.part_at(1);
        app.part_ended(1, ItemEnd::Erased, "");
        app.part_work_ended(Ok(()), 0);
        let reboot = |app: &mut App| {
            app.frame(&f, &i)
                .hits
                .iter()
                .any(|h| h.action == Action::RebootTo(Target::System))
        };
        assert!(!reboot(&mut app), "done, the phone leaves on its own");
        app.part_work_started(PartKind::Disable, true);
        app.part_work_ended(Err(PartStop::Refused(Refusal::Unverified)), 0);
        assert!(reboot(&mut app), "refused, the user chooses where to go");
        let frame = app.frame(&f, &i);
        assert!(!frame.back);
        assert!(
            frame.hits.iter().any(|h| h.action == Action::EnterRecovery),
            "the recovery, which ran without the slot's partitions, brings them up to go on"
        );
    }
}
