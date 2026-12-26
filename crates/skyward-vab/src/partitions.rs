use crate::snapshots::{self, Merge, SnapshotStatus, Snapshots};
use crate::{METADATA, MergeStatus, Slot, SnapshotState, snapshot_state};
use anyhow::{Context, Result, ensure};
use skyward_block::{BY_NAME, devnum, dm, mount};
use skyward_lp::{ATTR_DISABLED, Extent, Metadata, Partition};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mounted {
    pub partition: String,
    pub device: PathBuf,
    pub mount_point: PathBuf,
    pub filesystem: String,
}

#[derive(Debug, Clone, Default)]
pub struct Mounts {
    pub partitions: Vec<Mounted>,

    pub damaged: Vec<String>,
}

pub fn mount_point(base: &str) -> PathBuf {
    let root = Path::new("/").join(base);
    if base != "system" && fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir()) {
        root
    } else {
        Path::new("/mnt").join(base)
    }
}

fn super_device() -> PathBuf {
    Path::new(BY_NAME).join("super")
}

fn block_devices(md: &Metadata, super_dev: &Path) -> Result<Vec<(u32, u32)>> {
    md.block_devices
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if i == 0 {
                devnum(super_dev)
            } else {
                devnum(Path::new(BY_NAME).join(&d.partition_name))
            }
        })
        .collect()
}

pub(crate) fn targets(p: &Partition, devices: &[(u32, u32)]) -> Vec<dm::Target> {
    p.extents
        .iter()
        .map(|e| match *e {
            Extent::Linear {
                sectors,
                device,
                sector,
            } => dm::Target::Linear {
                sectors,
                device: devices[device],
                offset: sector,
            },
            Extent::Zero { sectors } => dm::Target::Zero { sectors },
        })
        .collect()
}

fn bytes(p: &Partition) -> u64 {
    p.sectors() * 512
}

fn map_and_mount(p: &Partition, devices: &[(u32, u32)], slot: Slot) -> Result<Mounted> {
    let device = dm::create(&p.name, &targets(p, devices), true)?;
    let mount_point = mount_point(base(p, slot));
    let mounted = (|| -> Result<String> {
        fs::create_dir_all(&mount_point)
            .with_context(|| format!("create {}", mount_point.display()))?;
        Ok(mount::mount_ro_over(&device, &mount_point)
            .with_context(|| format!("mount {}", p.name))?
            .to_string())
    })();
    match mounted {
        Ok(filesystem) => Ok(Mounted {
            partition: p.name.clone(),
            device,
            mount_point,
            filesystem,
        }),
        Err(e) => Err(match dm::remove(&p.name) {
            Ok(()) => e,
            Err(r) => e.context(format!("removing {} afterwards failed too: {r:#}", p.name)),
        }),
    }
}

fn slot_partitions(md: &Metadata, slot: Slot) -> Vec<&Partition> {
    md.partitions
        .iter()
        .filter(|p| {
            p.name.ends_with(slot.suffix())
                && !p.extents.is_empty()
                && p.attributes & ATTR_DISABLED == 0
        })
        .collect()
}

fn base(p: &Partition, slot: Slot) -> &str {
    &p.name[..p.name.len() - slot.suffix().len()]
}

fn ensure_no_snapshot() -> Result<()> {
    let state = snapshot_state()?;
    ensure!(
        state == SnapshotState::None,
        "an update snapshot is outstanding ({state:?})"
    );
    Ok(())
}

pub fn mount_partitions(slot: Slot) -> Result<Mounts> {
    let metadata = Path::new(METADATA);
    if !mount::is_mount_point(metadata)? {
        mount::mount_ro(&Path::new(BY_NAME).join("metadata"), metadata)?;
    }
    let super_dev = super_device();
    let md = skyward_lp::read(&super_dev, slot.number())?;
    let devices = block_devices(&md, &super_dev)?;
    let snaps = Snapshots::lock(true)?;
    let through = match &snaps {
        Some(s) if s.needed(slot)? => Some(s),
        _ => None,
    };

    let shown = mounted_partitions(slot)?;
    let mut mounts = Mounts {
        partitions: Vec::new(),
        damaged: md.damaged.clone(),
    };
    for p in slot_partitions(&md, slot) {
        if let Some(m) = shown.iter().find(|m| m.partition == p.name) {
            mounts.partitions.push(m.clone());
            continue;
        }
        let mounted = match through
            .map(|s| Ok::<_, anyhow::Error>((s, s.live(p)?)))
            .transpose()?
        {
            Some((s, Some(status))) => mount_snapshot(s, &md, &devices, p, &status, slot)?,
            _ => map_and_mount(p, &devices, slot)?,
        };
        mounts.partitions.push(mounted);
    }
    Ok(mounts)
}

pub fn start_merge(slot: Slot, tell: &dyn Fn(MergeStatus) -> Result<()>) -> Result<()> {
    let md = skyward_lp::read(&super_device(), slot.number())?;
    let snaps = Snapshots::lock(true)?.context("no update was ever applied")?;
    snapshots::initiate(&snaps, slot, &md, tell)
}

pub fn snapshots_mapped(slot: Slot) -> Result<bool> {
    let md = skyward_lp::read(&super_device(), slot.number())?;
    let Some(snaps) = Snapshots::lock(false)? else {
        return Ok(false);
    };
    if !snaps.needed(slot)? {
        return Ok(false);
    }
    let mut any = false;
    for p in slot_partitions(&md, slot) {
        if snaps.live(p)?.is_some() {
            if !snapshots::is_snapshot(&p.name)? {
                return Ok(false);
            }
            any = true;
        }
    }
    Ok(any)
}

pub fn check_merge(slot: Slot, tell: &dyn Fn(MergeStatus) -> Result<()>) -> Result<Merge> {
    let super_dev = super_device();
    let md = skyward_lp::read(&super_dev, slot.number())?;
    let devices = block_devices(&md, &super_dev)?;
    let snaps = Snapshots::lock(true)?.context("no update was ever applied")?;
    snapshots::check(&snaps, slot, &md, &devices, tell)
}

fn mount_snapshot(
    snaps: &Snapshots,
    md: &Metadata,
    devices: &[(u32, u32)],
    p: &Partition,
    status: &SnapshotStatus,
    slot: Slot,
) -> Result<Mounted> {
    let device = snapshots::map_snapshot(snaps, md, devices, p, status)?;
    mount_mapped(p, device, slot)
}

fn mount_mapped(p: &Partition, device: PathBuf, slot: Slot) -> Result<Mounted> {
    let mount_point = mount_point(base(p, slot));
    let mounted = (|| -> Result<String> {
        fs::create_dir_all(&mount_point)
            .with_context(|| format!("create {}", mount_point.display()))?;
        Ok(mount::mount_ro_over(&device, &mount_point)
            .with_context(|| format!("mount {}", p.name))?
            .to_string())
    })();
    match mounted {
        Ok(filesystem) => Ok(Mounted {
            partition: p.name.clone(),
            device,
            mount_point,
            filesystem,
        }),
        Err(e) => Err(match snapshots::unmap_snapshot(&p.name) {
            Ok(()) => e,
            Err(r) => e.context(format!(
                "taking {} apart afterwards failed too: {r:#}",
                p.name
            )),
        }),
    }
}

pub fn slot_bases(slot: Slot) -> Result<Vec<String>> {
    let md = skyward_lp::read(&super_device(), slot.number())?;
    Ok(slot_partitions(&md, slot)
        .into_iter()
        .map(|p| base(p, slot).to_string())
        .collect())
}

pub fn slot_sizes(slot: Slot) -> Result<Vec<(String, u64)>> {
    let md = skyward_lp::read(&super_device(), slot.number())?;
    Ok(slot_partitions(&md, slot)
        .into_iter()
        .map(|p| (base(p, slot).to_string(), bytes(p)))
        .collect())
}

#[derive(Debug)]
pub struct Whole {
    pub name: String,
    pub device: PathBuf,
    pub size: u64,
}

pub fn map_whole(slot: Slot, base_name: &str, name: &str, readonly: bool) -> Result<Whole> {
    ensure_no_snapshot()?;
    let super_dev = super_device();
    let md = skyward_lp::read(&super_dev, slot.number())?;
    let devices = block_devices(&md, &super_dev)?;
    let full = format!("{base_name}{}", slot.suffix());
    let p = slot_partitions(&md, slot)
        .into_iter()
        .find(|p| p.name == full)
        .with_context(|| format!("super holds no {full}"))?;
    let device = dm::create(name, &targets(p, &devices), readonly)?;
    Ok(Whole {
        name: name.into(),
        device,
        size: bytes(p),
    })
}

pub fn unmap_whole(whole: &Whole) -> Result<()> {
    dm::remove(&whole.name)
}

pub fn slot_names(slot: Slot) -> Result<Vec<String>> {
    let md = skyward_lp::read(&super_device(), slot.number())?;
    Ok(md
        .partitions
        .iter()
        .filter_map(|p| p.name.strip_suffix(slot.suffix()))
        .map(str::to_string)
        .collect())
}

#[derive(Debug)]
pub struct Remade {
    pub name: String,
    pub device: PathBuf,
    pub size: u64,

    held: Option<Vec<dm::Target>>,
}

pub fn can_remake(slot: Slot, base_name: &str, bytes: u64) -> Result<()> {
    ensure_no_snapshot()?;
    let mut md = skyward_lp::read(&super_device(), slot.number())?;
    md.resize(&format!("{base_name}{}", slot.suffix()), bytes)
}

pub fn remake(slot: Slot, base_name: &str, bytes: u64) -> Result<Remade> {
    ensure_no_snapshot()?;
    remake_on(&super_device(), slot, base_name, bytes)
}

fn remake_on(super_dev: &Path, slot: Slot, base_name: &str, bytes: u64) -> Result<Remade> {
    let mut md = skyward_lp::read(super_dev, slot.number())?;
    let name = format!("{base_name}{}", slot.suffix());
    let mapped = dm::status(&name)?;
    if let Some(device) = mapped {
        let points = mount::points_of(device)?;
        ensure!(
            points.is_empty(),
            "{name} is mounted on {}, and is written only once it is off",
            points[0].display()
        );
    }
    let before = md
        .partition(&name)
        .with_context(|| format!("super holds no {name}"))?
        .extents
        .clone();
    md.resize(&name, bytes)?;
    let p = md.partition(&name).expect("resizing keeps the partition");
    if p.extents != before {
        skyward_lp::write(super_dev, &md, &[Slot::A.number(), Slot::B.number()])?;
    }
    let table = targets(p, &block_devices(&md, super_dev)?);
    let (device, held) = match mapped {
        None => (dm::create(&name, &table, false)?, None),
        Some((_, minor)) => {
            dm::reload(&name, &table, false)?;
            (PathBuf::from(format!("/dev/block/dm-{minor}")), Some(table))
        }
    };
    Ok(Remade {
        name,
        device,
        size: p.bytes(),
        held,
    })
}

pub fn settle(remade: &Remade) -> Result<()> {
    match &remade.held {
        None => dm::remove(&remade.name),
        Some(table) => dm::reload(&remade.name, table, true),
    }
}

#[derive(Debug, Default)]
pub struct SlotMaps {
    made: Vec<String>,
    opened: Vec<(String, Vec<dm::Target>)>,
}

pub fn map_slot(slot: Slot) -> Result<SlotMaps> {
    ensure_no_snapshot()?;
    let super_dev = super_device();
    let md = skyward_lp::read(&super_dev, slot.number())?;
    let devices = block_devices(&md, &super_dev)?;
    let mut maps = SlotMaps::default();
    for p in slot_partitions(&md, slot) {
        if let Err(e) = map_writable(p, targets(p, &devices), &mut maps) {
            return Err(match unmap_slot(&maps) {
                Ok(()) => e,
                Err(r) => e.context(format!("undoing what was mapped before failed too: {r:#}")),
            });
        }
    }
    Ok(maps)
}

fn map_writable(p: &Partition, table: Vec<dm::Target>, maps: &mut SlotMaps) -> Result<()> {
    if dm::status(&p.name)?.is_none() {
        dm::create(&p.name, &table, false)?;
        maps.made.push(p.name.clone());
    } else if dm::readonly(&p.name)? {
        dm::reload(&p.name, &table, false)?;
        maps.opened.push((p.name.clone(), table));
    }
    Ok(())
}

pub fn unmap_slot(maps: &SlotMaps) -> Result<()> {
    for name in &maps.made {
        dm::remove(name)?;
    }
    for (name, table) in &maps.opened {
        dm::reload(name, table, true)?;
    }
    Ok(())
}

pub fn mount_one(slot: Slot, base_name: &str) -> Result<Mounted> {
    let super_dev = super_device();
    let md = skyward_lp::read(&super_dev, slot.number())?;
    let devices = block_devices(&md, &super_dev)?;
    let name = format!("{base_name}{}", slot.suffix());
    let p = slot_partitions(&md, slot)
        .into_iter()
        .find(|p| p.name == name)
        .with_context(|| format!("super holds no {name}"))?;
    let snaps = Snapshots::lock(true)?;
    let status = match &snaps {
        Some(s) if s.needed(slot)? => s.live(p)?.map(|status| (s, status)),
        _ => None,
    };
    match status {
        Some(_) if dm::status(&name)?.is_some() => {
            mount_mapped(p, Path::new("/dev/block").join(dm_node(&name)?), slot)
        }
        Some((s, status)) => mount_snapshot(s, &md, &devices, p, &status, slot),
        None => map_and_mount(p, &devices, slot),
    }
}

fn dm_node(name: &str) -> Result<String> {
    let (_, minor) = dm::status(name)?.with_context(|| format!("{name} is not mapped"))?;
    Ok(format!("dm-{minor}"))
}

fn unmap(name: &str, point: &Path) -> Result<()> {
    let Some(dev) = dm::status(name)? else {
        return Ok(());
    };
    if mount::visible(point)?.is_some_and(|v| v.device == dev) {
        mount::umount_over(point)?;
    }
    snapshots::unmap_snapshot(name)
}

pub fn unmount_one(slot: Slot, base_name: &str) -> Result<()> {
    let name = format!("{base_name}{}", slot.suffix());
    let point = mount_point(base_name);
    if !snapshots::is_snapshot(&name)? {
        return unmap(&name, &point);
    }
    let dev = dm::status(&name)?.with_context(|| format!("{name} is not mapped"))?;
    if mount::visible(&point)?.is_some_and(|v| v.device == dev) {
        mount::umount_over(&point)?;
    }
    Ok(())
}

pub fn mounted_partitions(slot: Slot) -> Result<Vec<Mounted>> {
    let mut found = Vec::new();
    for entry in fs::read_dir("/sys/block").context("read /sys/block")? {
        let entry = entry?;
        let node = entry.file_name().to_string_lossy().into_owned();
        let Some(minor) = node.strip_prefix("dm-") else {
            continue;
        };
        let name_file = entry.path().join("dm/name");
        let name = fs::read_to_string(&name_file)
            .with_context(|| format!("read {}", name_file.display()))?;
        let name = name.trim();
        let Some(base) = name.strip_suffix(slot.suffix()) else {
            continue;
        };
        let device = Path::new("/dev/block").join(&node);
        let mount_point = mount_point(base);
        let Some(shown) = mount::visible(&mount_point)? else {
            continue;
        };
        if shown.device != devnum(&device)? {
            continue;
        }
        let m = Mounted {
            partition: name.to_string(),
            device,
            mount_point,
            filesystem: shown.filesystem,
        };
        found.push((minor.parse::<u32>()?, m));
    }
    found.sort_by_key(|(minor, _)| *minor);
    Ok(found.into_iter().map(|(_, m)| m).collect())
}

pub fn release_partitions(slot: Slot, busy: &[PathBuf]) -> Result<()> {
    for m in mounted_partitions(slot)?.into_iter().rev() {
        if busy.contains(&m.mount_point) {
            mount::umount_detach_over(&m.mount_point)?;
        } else {
            mount::umount_over(&m.mount_point)?;
            snapshots::unmap_snapshot(&m.partition)?;
        }
    }
    Ok(())
}

pub fn unmount_partitions(slot: Slot) -> Result<()> {
    let md = skyward_lp::read(&super_device(), slot.number())?;
    for p in slot_partitions(&md, slot).into_iter().rev() {
        unmap(&p.name, &mount_point(base(p, slot)))?;
    }
    let metadata = Path::new(METADATA);
    let metadata_dev = devnum(Path::new(BY_NAME).join("metadata"))?;
    if mount::visible(metadata)?.is_some_and(|v| v.device == metadata_dev) {
        mount::umount(metadata)?;
    }
    Ok(())
}

#[cfg(all(test, target_os = "android"))]
mod tests {
    use super::*;
    use crate::current_slot;
    use std::io::{Read, Seek, SeekFrom, Write};

    fn run(program: &str, args: &[&str]) -> String {
        let out = std::process::Command::new(program)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{program} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn read_at(device: &Path, at: u64, len: usize) -> Vec<u8> {
        let mut file = fs::File::open(device).unwrap();
        skyward_block::drop_cache(&file).unwrap();
        file.seek(SeekFrom::Start(at)).unwrap();
        let mut buf = vec![0u8; len];
        file.read_exact(&mut buf).unwrap();
        buf
    }

    fn image(len: usize, seed: u8) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8 ^ seed).collect()
    }

    fn write_whole(device: &Path, data: &[u8]) {
        let mut file = fs::OpenOptions::new().write(true).open(device).unwrap();
        file.write_all(data).unwrap();
        file.sync_all().unwrap();
    }

    #[test]
    fn on_the_phone_a_logical_partition_takes_the_size_of_an_image_and_is_mapped_for_it() {
        let slot = current_slot().unwrap().expect("an A/B phone");
        let real = super_device();
        let md = skyward_lp::read(&real, slot.number()).unwrap();
        let head = read_at(
            &real,
            0,
            (md.block_devices[0].first_logical_sector * 512) as usize,
        );
        let file = std::env::temp_dir().join(format!("skyward-super-{}.img", std::process::id()));
        let mut copy = fs::File::create(&file).unwrap();
        copy.write_all(&head).unwrap();
        copy.set_len(md.block_devices[0].size).unwrap();
        drop(copy);
        let device = PathBuf::from(run(
            "/system/bin/losetup",
            &["-f", "--show", file.to_str().unwrap()],
        ));

        let mut md = skyward_lp::read(&device, slot.number()).unwrap();
        let taken = md
            .partitions
            .iter()
            .position(|p| p.name == format!("vendor_dlkm{}", slot.suffix()))
            .expect("super lists vendor_dlkm");
        let name = format!("scratch{}", slot.suffix());
        md.partitions[taken].name = name.clone();
        skyward_lp::write(&device, &md, &[slot.number()]).unwrap();
        let was = md.partitions[taken].bytes();

        let small = image(8 << 20, 0x5a);
        let remade = remake_on(&device, slot, "scratch", small.len() as u64 - 100).unwrap();
        assert_eq!(
            (remade.name.as_str(), remade.size),
            (name.as_str(), 8 << 20)
        );
        assert_eq!(skyward_block::size_bytes(&remade.device).unwrap(), 8 << 20);
        write_whole(&remade.device, &small);
        let Extent::Linear { sector, .. } = md.partitions[taken].extents[0] else {
            panic!("its first extent lies on super")
        };
        assert_eq!(
            read_at(&device, sector * 512, small.len()),
            small,
            "what is written to it lies where its first extent is"
        );
        settle(&remade).unwrap();
        assert!(
            dm::status(&name).unwrap().is_none(),
            "a mapping made for the image goes with it"
        );
        for number in [0, 1] {
            let written = skyward_lp::read(&device, number).unwrap();
            assert_eq!(
                written.partition(&name).unwrap().bytes(),
                8 << 20,
                "both slots read the new size"
            );
        }

        let before = skyward_lp::read(&device, slot.number()).unwrap();
        let p = before.partition(&name).unwrap();
        let held = dm::create(
            &name,
            &targets(p, &block_devices(&before, &device).unwrap()),
            true,
        )
        .unwrap();
        let large = image(24 << 20, 0xa5);
        assert!(was >= 24 << 20, "the room it gave up holds it again");
        let remade = remake_on(&device, slot, "scratch", large.len() as u64).unwrap();
        assert_eq!(remade.device, held);
        assert_eq!(skyward_block::size_bytes(&held).unwrap(), 24 << 20);
        write_whole(&held, &large);
        assert_eq!(read_at(&held, 0, large.len()), large);
        settle(&remade).unwrap();
        assert!(
            dm::readonly(&name).unwrap(),
            "it is read-only as it was found"
        );
        assert_eq!(read_at(&held, 0, large.len()), large);

        let unchanged = skyward_lp::read(&device, slot.number()).unwrap();
        dm::remove(&name).unwrap();
        let err = remake_on(&device, slot, "scratch", md.block_devices[0].size).unwrap_err();
        assert!(
            format!("{err:#}").contains("too few free") || format!("{err:#}").contains("its group"),
            "{err:#}"
        );
        assert_eq!(skyward_lp::read(&device, slot.number()).unwrap(), unchanged);
        assert!(dm::status(&name).unwrap().is_none());

        run("/system/bin/losetup", &["-d", device.to_str().unwrap()]);
        fs::remove_file(&file).unwrap();
    }
}
