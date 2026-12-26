use crate::mount;
use anyhow::{Context, Result, bail};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path};

const SYS_BLOCK: &str = "/sys/block";

const DEV_BLOCK: &str = "/dev/block";

const FILESYSTEMS: [(&str, &str); 5] = [
    ("vfat", "utf8"),
    ("exfat", "iocharset=utf8"),
    ("ntfs3", "iocharset=utf8"),
    ("ext4", ""),
    ("f2fs", ""),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub disk: String,

    pub parts: Vec<(String, u64)>,
}

impl Drive {
    pub fn ready(&self) -> bool {
        std::iter::once(&self.disk)
            .chain(self.parts.iter().map(|(name, _)| name))
            .all(|name| Path::new(DEV_BLOCK).join(name).exists())
    }

    fn candidates(&self) -> Vec<&str> {
        if self.parts.is_empty() {
            return vec![&self.disk];
        }
        let mut parts: Vec<&(String, u64)> = self.parts.iter().collect();
        parts.sort_by_key(|&(_, size)| std::cmp::Reverse(*size));
        parts.into_iter().map(|(name, _)| name.as_str()).collect()
    }
}

pub fn drives() -> Result<Vec<Drive>> {
    drives_in(Path::new(SYS_BLOCK))
}

fn drives_in(listed: &Path) -> Result<Vec<Drive>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(listed).with_context(|| format!("read {}", listed.display()))? {
        let link = entry
            .with_context(|| format!("read {}", listed.display()))?
            .path();
        let Some(device) = present(fs::canonicalize(&link))
            .with_context(|| format!("follow {}", link.display()))?
        else {
            continue;
        };
        if !on_usb(&device) {
            continue;
        }

        let Some(size) = sectors(&device)? else {
            continue;
        };
        if size == 0 {
            continue;
        }
        let Some(inside) =
            present(fs::read_dir(&device)).with_context(|| format!("read {}", device.display()))?
        else {
            continue;
        };
        let mut parts = Vec::new();
        for entry in inside {
            let dir = entry
                .with_context(|| format!("read {}", device.display()))?
                .path();
            if !dir.join("partition").is_file() {
                continue;
            }
            let Some(size) = sectors(&dir)? else { continue };
            parts.push((name(&dir)?, size * 512));
        }
        parts.sort();
        found.push(Drive {
            disk: name(&link)?,
            parts,
        });
    }
    found.sort_by(|a, b| a.disk.cmp(&b.disk));
    Ok(found)
}

fn on_usb(device: &Path) -> bool {
    device.components().any(|part| match part {
        Component::Normal(name) => name
            .to_str()
            .and_then(|n| n.strip_prefix("usb"))
            .is_some_and(|bus| !bus.is_empty() && bus.bytes().all(|b| b.is_ascii_digit())),
        _ => false,
    })
}

fn sectors(dir: &Path) -> Result<Option<u64>> {
    let path = dir.join("size");
    let Some(text) =
        present(fs::read_to_string(&path)).with_context(|| format!("read {}", path.display()))?
    else {
        return Ok(None);
    };
    let sectors = text
        .trim()
        .parse()
        .with_context(|| format!("{} holds {text:?}", path.display()))?;
    Ok(Some(sectors))
}

fn name(path: &Path) -> Result<String> {
    Ok(path
        .file_name()
        .with_context(|| format!("{} has no name", path.display()))?
        .to_string_lossy()
        .into_owned())
}

fn present<T>(r: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn mount(drive: &Drive, at: &Path) -> Result<(String, &'static str)> {
    fs::create_dir_all(at).with_context(|| format!("create {}", at.display()))?;
    let mut tried = Vec::new();
    for name in drive.candidates() {
        let device = Path::new(DEV_BLOCK).join(name);
        for (filesystem, own) in FILESYSTEMS {
            let options: Vec<String> = ["ro", "nosuid", "nodev", "noexec", own]
                .map(str::to_string)
                .into();
            match mount::mount(&device, at, filesystem, &options) {
                Ok(()) => return Ok((name.to_string(), filesystem)),
                Err(e) => tried.push(format!("{name} as {filesystem}: {}", e.root_cause())),
            }
        }
    }
    bail!(
        "{} holds no filesystem the kernel reads: {}",
        drive.disk,
        tried.join("; ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn disk(root: &Path, path: &str, sectors: u64, parts: &[(&str, u64)]) {
        let dir = root.join("devices").join(path);
        fs::create_dir_all(dir.join("queue")).unwrap();
        fs::write(dir.join("size"), format!("{sectors}\n")).unwrap();
        for (k, (part, sectors)) in parts.iter().enumerate() {
            fs::create_dir_all(dir.join(part)).unwrap();
            fs::write(dir.join(part).join("partition"), format!("{}\n", k + 1)).unwrap();
            fs::write(dir.join(part).join("size"), format!("{sectors}\n")).unwrap();
        }
        let name = dir.file_name().unwrap().to_owned();
        fs::create_dir_all(root.join("block")).unwrap();
        symlink(&dir, root.join("block").join(name)).unwrap();
    }

    #[test]
    fn only_disks_on_a_usb_bus_that_hold_something_are_drives() {
        let root = std::env::temp_dir().join(format!("skyward-usb-{}", std::process::id()));
        disk(
            &root,
            "platform/soc/1d84000.ufshc/host0/target0:0:0/0:0:0:0/block/sda",
            61_440_000,
            &[("sda1", 8), ("sda2", 2_048)],
        );
        disk(&root, "virtual/block/loop0", 2_048, &[]);
        let usb = "platform/soc/a600000.ssusb/a600000.dwc3/xhci-hcd.0.auto/usb1";
        disk(
            &root,
            &format!("{usb}/1-1/1-1:1.0/host1/target1:0:0/1:0:0:0/block/sdg"),
            60_437_492,
            &[("sdg2", 60_000_000), ("sdg1", 409_600)],
        );
        disk(
            &root,
            &format!("{usb}/1-2/1-2:1.0/host2/target2:0:0/2:0:0:0/block/sdh"),
            0,
            &[],
        );
        let found = drives_in(&root.join("block")).unwrap();
        let sdg = Drive {
            disk: "sdg".into(),
            parts: vec![
                ("sdg1".into(), 409_600 * 512),
                ("sdg2".into(), 60_000_000 * 512),
            ],
        };
        assert_eq!(
            found,
            [sdg],
            "the phone's storage, a loop device and an empty card reader are left out"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_largest_partition_is_tried_first_and_a_disk_without_any_whole() {
        let mac = Drive {
            disk: "sdg".into(),
            parts: vec![
                ("sdg1".into(), 209_715_200),
                ("sdg2".into(), 63_000_000_000),
            ],
        };
        assert_eq!(
            mac.candidates(),
            ["sdg2", "sdg1"],
            "the data before the EFI partition in front of it"
        );
        let floppy = Drive {
            disk: "sdh".into(),
            parts: Vec::new(),
        };
        assert_eq!(floppy.candidates(), ["sdh"]);
    }
}
