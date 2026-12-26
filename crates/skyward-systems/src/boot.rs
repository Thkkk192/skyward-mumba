use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use skyward_block::area::Area;
use skyward_bootimg::{BootImage, Ramdisk, lz4_legacy};

pub const START: &str = "skyward/system.toml";

pub const INIT: &str = "init";

pub const MAP: &str = "skyward/map";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub id: String,
    pub filesystem: String,
    pub init: String,
    pub root: Area,
}

impl Start {
    pub fn parse(text: &str) -> Result<Start> {
        toml::from_str(text).context("read what the system starts with")
    }
}

fn archive(at: &str, program: &[u8], start: &Start) -> Result<Vec<u8>> {
    let mut rd = Ramdisk {
        entries: Vec::new(),
    };
    rd.add(at, 0o750, program.to_vec())?;
    rd.add(
        START,
        0o644,
        toml::to_string(start)
            .context("write what the system starts with")?
            .into_bytes(),
    )?;
    Ok(lz4_legacy(&rd.archive()?))
}

pub fn init_boot(template: &[u8], program: &[u8], start: &Start) -> Result<Vec<u8>> {
    let mut image = BootImage::parse(template).context("read the phone's init_boot image")?;
    ensure!(
        image.kernel.is_empty(),
        "the phone's init_boot image holds a kernel"
    );
    image.ramdisk = archive(INIT, program, start)?;
    image.to_bytes()
}

pub fn with_start(own: &[u8], program: &[u8], start: &Start) -> Result<(Vec<u8>, u64)> {
    let mut image = BootImage::parse(own).context("read the system's init_boot image")?;
    let own_ramdisk = image.ramdisk.len() as u64;
    image
        .ramdisk
        .extend_from_slice(&archive(MAP, program, start)?);
    Ok((image.to_bytes()?, own_ramdisk))
}

const LZ4_LEGACY: [u8; 4] = [0x02, 0x21, 0x4c, 0x18];

pub fn starts_from_data(image: &[u8]) -> bool {
    let Ok(image) = BootImage::parse(image) else {
        return false;
    };
    let mut before = image.ramdisk.len();
    while let Some(at) = image.ramdisk[..before]
        .windows(LZ4_LEGACY.len())
        .rposition(|opening| opening == LZ4_LEGACY)
    {
        if Ramdisk::decode(&image.ramdisk[at..]).is_ok_and(|archive| archive.find(START).is_some())
        {
            return true;
        }
        before = at;
    }
    false
}

pub fn with_program(
    image: &[u8],
    own_ramdisk: Option<u64>,
    program: &[u8],
    start: &Start,
) -> Result<Vec<u8>> {
    let mut image = BootImage::parse(image).context("read the other system's init_boot image")?;
    let (kept, at) = match own_ramdisk {
        Some(bytes) => (bytes, MAP),
        None => (0, INIT),
    };
    ensure!(
        kept <= image.ramdisk.len() as u64,
        "the other system's own ramdisk of {kept} bytes is longer than the {} its init_boot image holds",
        image.ramdisk.len()
    );
    image.ramdisk.truncate(kept as usize);
    image
        .ramdisk
        .extend_from_slice(&archive(at, program, start)?);
    image.to_bytes()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::tests::area;
    use abootimg_oxide::{HeaderV3, OsVersionPatch};

    pub fn template(ramdisk: &[u8]) -> Vec<u8> {
        let header = HeaderV3 {
            kernel_size: 0,
            ramdisk_size: ramdisk.len() as u32,
            osversionpatch: OsVersionPatch(0),
            cmdline: Box::new([0; 1536]),
            v4_signature_size: Some(0),
        };
        let mut image = BootImage {
            header,
            kernel: Vec::new(),
            ramdisk: ramdisk.to_vec(),
        }
        .to_bytes()
        .unwrap();
        image.resize(1 << 20, 0);
        image
    }

    pub fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        assert_eq!(
            bytes[..4],
            [0x02, 0x21, 0x4c, 0x18],
            "LZ4 in the legacy framing, as the vendor ramdisk is"
        );
        Ramdisk::decode(bytes)
            .unwrap()
            .entries
            .into_iter()
            .map(|e| (e.name, e.data))
            .collect()
    }

    pub fn start() -> Start {
        Start {
            id: "test".into(),
            filesystem: "ext4".into(),
            init: "/sbin/init".into(),
            root: area("/data/skyward/systems/test", 1 << 20),
        }
    }

    #[test]
    fn the_new_ramdisk_starts_the_program_with_what_it_starts_beside_it() {
        let image = init_boot(&template(b"stock"), b"program", &start()).unwrap();
        let back = BootImage::parse(&image).unwrap();
        assert_eq!(back.header.header_version(), 4);
        assert!(back.kernel.is_empty());
        let found = entries(&back.ramdisk);
        let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, [INIT, "skyward", START]);
        assert_eq!(found[0].1, b"program");
        assert_eq!(
            Start::parse(std::str::from_utf8(&found[2].1).unwrap()).unwrap(),
            start()
        );
    }

    #[test]
    fn a_systems_own_ramdisk_keeps_its_own_first_program() {
        let own = template(b"its own archive");
        let (image, own_ramdisk) = with_start(&own, b"program", &start()).unwrap();
        assert_eq!(own_ramdisk, b"its own archive".len() as u64);
        let back = BootImage::parse(&image).unwrap();
        let (theirs, ours) = back.ramdisk.split_at(b"its own archive".len());
        assert_eq!(theirs, b"its own archive", "its archive first");
        let names: Vec<String> = entries(ours).into_iter().map(|(n, _)| n).collect();
        assert_eq!(
            names,
            ["skyward", MAP, START],
            "and no first program of Skyward's"
        );
    }

    #[test]
    fn an_image_that_starts_a_system_from_the_data_partition_is_told_from_any_other() {
        let mut ours = init_boot(&template(b"stock"), b"program", &start()).unwrap();

        ours.resize(1 << 20, 0);
        assert!(starts_from_data(&ours));

        let its_own = lz4_legacy(
            &Ramdisk {
                entries: Vec::new(),
            }
            .archive()
            .unwrap(),
        );
        let (after_its_own, _) = with_start(&template(&its_own), b"program", &start()).unwrap();
        assert!(starts_from_data(&after_its_own));
        assert!(
            !starts_from_data(&template(&its_own)),
            "the installed system's own image"
        );
        assert!(
            !starts_from_data(&template(b"stock")),
            "a ramdisk that is no archive"
        );
        assert!(!starts_from_data(&vec![0u8; 1 << 20]), "a partition erased");
        assert!(!starts_from_data(b""));
    }

    #[test]
    fn an_image_made_again_carries_the_new_program_and_nothing_of_the_old() {
        let mut made = init_boot(&template(b"stock"), b"old program", &start()).unwrap();

        made.resize(made.len() + 8192, 0);
        let again = BootImage::parse(&with_program(&made, None, b"new program", &start()).unwrap())
            .unwrap();
        assert_eq!(
            (again.header.header_version(), again.kernel.len()),
            (4, 0),
            "still an init_boot image"
        );
        let found = entries(&again.ramdisk);
        assert_eq!(
            found.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            [INIT, "skyward", START]
        );
        assert_eq!(found[0].1, b"new program");
        assert_eq!(
            Start::parse(std::str::from_utf8(&found[2].1).unwrap()).unwrap(),
            start()
        );
    }

    #[test]
    fn a_systems_own_ramdisk_is_kept_when_its_image_is_made_again() {
        let (made, own_ramdisk) =
            with_start(&template(b"its own archive"), b"old program", &start()).unwrap();
        let again =
            BootImage::parse(&with_program(&made, Some(own_ramdisk), b"new", &start()).unwrap())
                .unwrap();
        let (theirs, ours) = again.ramdisk.split_at(own_ramdisk as usize);
        assert_eq!(theirs, b"its own archive");
        let found = entries(ours);
        assert_eq!(
            found.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            ["skyward", MAP, START]
        );
        assert_eq!(found[1].1, b"new");
        assert!(
            with_program(&made, Some(1 << 20), b"new", &start()).is_err(),
            "an own ramdisk longer than the image's"
        );
    }
}
