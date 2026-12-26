use crate::tools::{self, Ran, Tool};
use anyhow::{Result, bail};
use std::path::Path;

const FSCK_F2FS: &str = "fsck.f2fs";
pub const E2FSCK: &str = "e2fsck";

const CHECK_F2FS: [&str; 5] = ["-a", "--no-kernel-check", "-c", "10000", "--debug-cache"];

const REPAIR_F2FS: [&str; 6] = [
    "-f",
    "-y",
    "--no-kernel-check",
    "-c",
    "10000",
    "--debug-cache",
];

const REPAIR_EXT: [&str; 2] = ["-f", "-y"];

const UNSHARE_EXT: [&str; 3] = ["-p", "-E", "unshare_blocks"];

const CLEAN: i32 = 0;
const FIXED: [i32; 2] = [1, 2];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub status: i32,

    pub said: String,
}

pub fn check(device: &Path, filesystem: &str) -> Result<Checked> {
    match filesystem {
        "f2fs" => {
            let ran = tools::find(FSCK_F2FS)?.run(&arguments(&CHECK_F2FS, device)?)?;
            Ok(Checked {
                status: ran.status,
                said: ran.said,
            })
        }
        other => bail!(
            "{} holds {other}, which the recovery does not check before writing to it",
            device.display()
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    Clean,

    Fixed,

    Failed,
}

pub fn repair(device: &Path, filesystem: &str) -> Result<(Fixed, Ran)> {
    let ran = match filesystem {
        "f2fs" => tools::find(FSCK_F2FS)?.run(&arguments(&REPAIR_F2FS, device)?)?,
        "ext4" | "ext3" | "ext2" => tools::find(E2FSCK)?.run(&arguments(&REPAIR_EXT, device)?)?,
        other => bail!(
            "{} holds {other}, which the recovery does not repair",
            device.display()
        ),
    };
    Ok((left_by(ran.status), ran))
}

pub fn unshare_blocks(e2fsck: &Tool, device: &Path) -> Result<(Fixed, Ran)> {
    let ran = e2fsck.run(&arguments(&UNSHARE_EXT, device)?)?;
    Ok((left_by(ran.status), ran))
}

fn left_by(status: i32) -> Fixed {
    match status {
        CLEAN => Fixed::Clean,
        s if FIXED.contains(&s) => Fixed::Fixed,
        _ => Fixed::Failed,
    }
}

fn arguments(options: &[&str], device: &Path) -> Result<Vec<String>> {
    let mut args: Vec<String> = options.iter().map(|o| o.to_string()).collect();
    args.push(tools::path(device)?);
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f2fs_is_checked_as_the_phone_checks_it_less_the_monthly_whole_check() {
        let args = arguments(&CHECK_F2FS, Path::new("/dev/block/dm-8")).unwrap();
        assert_eq!(
            args,
            [
                "-a",
                "--no-kernel-check",
                "-c",
                "10000",
                "--debug-cache",
                "/dev/block/dm-8"
            ]
        );
    }

    #[test]
    fn a_repair_goes_through_the_whole_partition_and_fixes_without_asking() {
        let f2fs = arguments(&REPAIR_F2FS, Path::new("/dev/block/dm-8")).unwrap();
        assert_eq!(
            f2fs,
            [
                "-f",
                "-y",
                "--no-kernel-check",
                "-c",
                "10000",
                "--debug-cache",
                "/dev/block/dm-8"
            ]
        );
        let ext = arguments(&REPAIR_EXT, Path::new("/dev/block/dm-9")).unwrap();
        assert_eq!(ext, ["-f", "-y", "/dev/block/dm-9"]);
        let unshare = arguments(&UNSHARE_EXT, Path::new("/dev/block/dm-3")).unwrap();
        assert_eq!(unshare, ["-p", "-E", "unshare_blocks", "/dev/block/dm-3"]);
    }

    #[test]
    fn a_filesystem_the_recovery_does_not_check_or_repair_is_refused() {
        assert!(
            check(Path::new("/dev/x"), "ext4").is_err(),
            "only f2fs is checked before mounting"
        );
        assert!(repair(Path::new("/dev/x"), "erofs").is_err());
    }

    #[test]
    fn what_a_check_leaves_is_read_from_its_status() {
        assert_eq!(left_by(0), Fixed::Clean);
        assert_eq!(left_by(1), Fixed::Fixed);
        assert_eq!(left_by(2), Fixed::Fixed, "fixed, with a restart to follow");
        assert_eq!(left_by(4), Fixed::Failed, "errors left uncorrected");
        assert_eq!(left_by(8), Fixed::Failed);
    }
}
