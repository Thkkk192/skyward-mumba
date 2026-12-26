use crate::Refusal;
use crate::package::{Metadata, Phone};
use crate::signature::{self, Verdict};
use anyhow::{Context, Result};
use std::io::{Cursor, Read};
use zip::ZipArchive;

const METADATA: &str = "META-INF/com/android/metadata";

const LIST: &str = "recovery.wipe";
const ON_PHONE: &str = "/etc/recovery.wipe";

const RELEASE_KEYS: &str = "release-keys";

const BRICK: &str = "BRICK";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wipe {
    Partitions(Vec<String>),

    Refused(Refusal),
}

pub fn read(bytes: Vec<u8>, phone: &Phone, tags: &str) -> Result<Wipe> {
    let certificates = std::fs::File::open(signature::CERTIFICATES)
        .with_context(|| format!("open {}", signature::CERTIFICATES))?;
    let keys = signature::keys(std::io::BufReader::new(certificates))
        .with_context(|| format!("read {}", signature::CERTIFICATES))?;
    let size = bytes.len() as u64;
    let verdict = signature::verify(Cursor::new(&bytes), size, &keys, |_, _| true)
        .context("check the wipe package's signature")?;
    match verdict {
        Verdict::Signed => {}
        Verdict::Unsigned => return Ok(Wipe::Refused(Refusal::Unsigned)),
        Verdict::Unverified => return Ok(Wipe::Refused(Refusal::Unverified)),
        Verdict::Stopped => {
            unreachable!("the check of a package already in memory is never stopped")
        }
    }
    let mut zip =
        ZipArchive::new(Cursor::new(&bytes)).context("read the wipe package's zip directory")?;
    let metadata = Metadata::parse(&text(&mut zip, METADATA)?);
    if let Err(refusal) = check(&metadata, phone, tags) {
        return Ok(Wipe::Refused(refusal));
    }
    let listed = match zip.index_for_name(LIST) {
        Some(_) => text(&mut zip, LIST)?,

        None => std::fs::read_to_string(ON_PHONE).with_context(|| format!("read {ON_PHONE}"))?,
    };
    Ok(Wipe::Partitions(partitions(&listed)))
}

fn check(metadata: &Metadata, phone: &Phone, tags: &str) -> Result<(), Refusal> {
    let kind = metadata.get("ota-type").unwrap_or_default();
    if kind != BRICK {
        return Err(Refusal::NotBrick(kind.to_string()));
    }
    let devices = metadata.get("pre-device").unwrap_or_default();
    if !devices.split('|').any(|name| name.trim() == phone.device) {
        return Err(Refusal::OtherDevice(devices.to_string()));
    }
    match metadata.get("serialno") {
        Some(serials) => {
            if !serials
                .split('|')
                .any(|serial| serial.trim() == phone.serial)
            {
                return Err(Refusal::OtherSerial);
            }
        }
        None if tags.trim() == RELEASE_KEYS => return Err(Refusal::NoSerial),
        None => {}
    }
    Ok(())
}

fn partitions(listed: &str) -> Vec<String> {
    listed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

fn text<R: Read + std::io::Seek>(zip: &mut ZipArchive<R>, name: &str) -> Result<String> {
    let mut entry = zip.by_name(name).with_context(|| format!("open {name}"))?;
    let mut s = String::new();
    entry
        .read_to_string(&mut s)
        .with_context(|| format!("read {name}"))?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone() -> Phone {
        Phone {
            device: "ishtar".into(),
            serial: "2674dc3e".into(),
            installed: None,
        }
    }

    fn metadata(lines: &[&str]) -> Metadata {
        Metadata::parse(&lines.join("\n"))
    }

    #[test]
    fn a_package_for_this_phone_erases_it() {
        let m = metadata(&[
            "ota-type=BRICK",
            "pre-device=ishtar",
            "serialno=2674dc3e|1234abcd",
        ]);
        assert_eq!(check(&m, &phone(), "release-keys"), Ok(()));
    }

    #[test]
    fn a_package_of_another_kind_or_for_another_phone_is_refused() {
        let update = metadata(&["ota-type=AB", "pre-device=ishtar"]);
        assert_eq!(
            check(&update, &phone(), "release-keys"),
            Err(Refusal::NotBrick("AB".into()))
        );
        let other = metadata(&["ota-type=BRICK", "pre-device=aurora|dagger"]);
        assert_eq!(
            check(&other, &phone(), "test-keys"),
            Err(Refusal::OtherDevice("aurora|dagger".into()))
        );
        let serials = metadata(&["ota-type=BRICK", "pre-device=ishtar", "serialno=1234abcd"]);
        assert_eq!(
            check(&serials, &phone(), "test-keys"),
            Err(Refusal::OtherSerial)
        );
    }

    #[test]
    fn a_package_that_names_no_phone_erases_only_one_off_its_makers_keys() {
        let m = metadata(&["ota-type=BRICK", "pre-device=ishtar"]);
        assert_eq!(check(&m, &phone(), "release-keys"), Err(Refusal::NoSerial));
        assert_eq!(check(&m, &phone(), "dev-keys"), Ok(()));
    }

    #[test]
    fn the_partitions_are_read_a_line_each() {
        let listed =
            "# the ones to erase\n/dev/block/by-name/userdata\n\n  /dev/block/by-name/metadata  \n";
        assert_eq!(
            partitions(listed),
            ["/dev/block/by-name/userdata", "/dev/block/by-name/metadata"]
        );
        assert!(partitions("# nothing\n\n").is_empty());
    }
}
