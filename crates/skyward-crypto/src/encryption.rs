use anyhow::{Context, Result};
use skyward_block::dm::Target;
use skyward_block::fstab::Entry;
use std::path::{Path, PathBuf};

const KEY_DIR: &str = "key";

const CIPHERS: [(&str, &str); 2] = [
    ("aes-256-xts", "aes-xts-plain64"),
    ("adiantum", "xchacha12,aes-adiantum-plain64"),
];

const SECTORS_PER_UNIT: u64 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encryption {
    pub cipher: String,
    pub wrapped: bool,
}

impl Encryption {
    pub fn of(entry: &Entry) -> Result<Option<Encryption>> {
        let Some(said) = entry.extra("metadata_encryption") else {
            return Ok(None);
        };
        let (name, rest) = said.split_once(':').unwrap_or((said, ""));
        let cipher = CIPHERS
            .iter()
            .find_map(|(theirs, kernels)| (*theirs == name).then_some(*kernels))
            .with_context(|| format!("no cipher here is the {name} the phone names"))?;
        Ok(Some(Encryption {
            cipher: cipher.to_string(),
            wrapped: rest == "wrappedkey_v0",
        }))
    }
}

pub fn whole(entries: &[Entry]) -> Result<Option<(&Entry, Encryption)>> {
    for entry in entries {
        if let Some(encryption) = Encryption::of(entry)? {
            return Ok(Some((entry, encryption)));
        }
    }
    Ok(None)
}

pub fn files(entries: &[Entry]) -> bool {
    entries.iter().any(|e| e.extra("fileencryption").is_some())
}

pub fn made_afresh(entry: &Entry) -> bool {
    let formattable = entry.extras.iter().any(|e| e == "formattable");
    let key_kept =
        entry.extra("metadata_encryption").is_none() || entry.extra("keydirectory").is_some();
    formattable && key_kept
}

pub fn key_dir(entry: &Entry) -> Result<PathBuf> {
    let dir = entry
        .extra("keydirectory")
        .context("the phone says where the key for its data partition is not")?;
    Ok(Path::new(dir).join(KEY_DIR))
}

pub fn target(device: &str, sectors: u64, key: &[u8], encryption: &Encryption) -> Target {
    Target::DefaultKey {
        sectors: sectors - sectors % SECTORS_PER_UNIT,
        device: device.to_string(),
        cipher: encryption.cipher.clone(),
        key: hex::encode(key),
        wrapped: encryption.wrapped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(extras: &str) -> Entry {
        Entry {
            device: "/dev/block/bootdevice/by-name/userdata".into(),
            mount_point: "/data".into(),
            filesystem: "f2fs".into(),
            options: vec!["noatime".into(), "inlinecrypt".into()],
            extras: extras.split(',').map(str::to_string).collect(),
        }
    }

    #[test]
    fn the_phones_own_words_for_the_cipher_become_the_kernels() {
        let e = entry(
            "metadata_encryption=aes-256-xts:wrappedkey_v0,keydirectory=/metadata/vold/metadata_encryption",
        );
        assert_eq!(
            Encryption::of(&e).unwrap(),
            Some(Encryption {
                cipher: "aes-xts-plain64".into(),
                wrapped: true
            })
        );
        let plain = entry("metadata_encryption=adiantum");
        assert_eq!(
            Encryption::of(&plain).unwrap(),
            Some(Encryption {
                cipher: "xchacha12,aes-adiantum-plain64".into(),
                wrapped: false
            })
        );
    }

    #[test]
    fn an_entry_that_names_no_whole_encryption_says_nothing_of_it() {
        assert_eq!(Encryption::of(&entry("quota")).unwrap(), None);
        assert_eq!(
            Encryption::of(&entry("fileencryption=aes-256-xts:aes-256-cts:v2")).unwrap(),
            None
        );
    }

    #[test]
    fn a_cipher_or_a_key_the_phone_does_not_name_is_an_error() {
        assert!(Encryption::of(&entry("metadata_encryption=rot13")).is_err());
        assert!(whole(&[entry("quota"), entry("metadata_encryption=rot13")]).is_err());
        assert!(key_dir(&entry("quota")).is_err());
    }

    const STOCK: [&str; 2] = [
        "latemount,wait,check,formattable,fileencryption=aes-256-xts:aes-256-cts:v2,keydirectory=/metadata/vold/metadata_encryption,metadata_encryption=aes-256-xts:wrappedkey_v0,quota",
        "latemount,wait,keydirectory=/metadata/vold/metadata_encryption",
    ];

    const FILES_ONLY: &str =
        "latemount,wait,check,formattable,fileencryption=aes-256-xts:aes-256-cts:v2,quota";
    const PLAIN: &str = "latemount,wait,check,formattable,quota";

    #[test]
    fn a_table_is_read_for_both_ways_a_partition_is_encrypted() {
        let stock = STOCK.map(entry);
        let (said_in, encryption) = whole(&stock).unwrap().expect("encrypted whole");
        assert_eq!(said_in, &stock[0]);
        assert_eq!(
            encryption,
            Encryption {
                cipher: "aes-xts-plain64".into(),
                wrapped: true
            }
        );
        assert!(files(&stock));

        let turned = [entry(STOCK[1]), entry(STOCK[0])];
        assert_eq!(
            whole(&turned).unwrap().expect("encrypted whole").0,
            &turned[1],
            "whichever entry says so"
        );
        assert!(files(&turned));

        let files_only = [entry(FILES_ONLY)];
        assert_eq!(whole(&files_only).unwrap(), None);
        assert!(
            files(&files_only),
            "its files still open only under their keys"
        );

        let plain = [entry(PLAIN), entry("latemount,wait")];
        assert_eq!(whole(&plain).unwrap(), None);
        assert!(!files(&plain));
    }

    #[test]
    fn an_emptied_partition_is_made_afresh_where_the_table_lets_the_system() {
        assert!(made_afresh(&entry(STOCK[0])));
        assert!(
            made_afresh(&entry(FILES_ONLY)),
            "its keys are in the partition, and go and come with it"
        );
        assert!(made_afresh(&entry(PLAIN)));
        assert!(
            !made_afresh(&entry("latemount,wait,quota")),
            "not formattable"
        );
        assert!(
            !made_afresh(&entry(
                "latemount,wait,formattable,metadata_encryption=aes-256-xts:wrappedkey_v0"
            )),
            "encrypted whole with nowhere said for the key"
        );
    }

    #[test]
    fn the_key_is_in_a_directory_under_the_one_the_phone_names() {
        let e = entry("keydirectory=/metadata/vold/metadata_encryption");
        assert_eq!(
            key_dir(&e).unwrap(),
            Path::new("/metadata/vold/metadata_encryption/key")
        );
    }

    #[test]
    fn the_partition_is_mapped_in_whole_units_of_the_hardwares_reads() {
        let e = Encryption {
            cipher: "aes-xts-plain64".into(),
            wrapped: true,
        };
        let t = target(
            "/dev/block/by-name/userdata",
            969_825_751,
            &[0xAB, 0x01],
            &e,
        );
        let Target::DefaultKey {
            sectors,
            key,
            cipher,
            device,
            wrapped,
        } = t
        else {
            panic!("a decrypting target")
        };
        assert_eq!(sectors, 969_825_744, "a whole number of 4096-byte units");
        assert_eq!(key, "ab01");
        assert_eq!(cipher, "aes-xts-plain64");
        assert_eq!(device, "/dev/block/by-name/userdata");
        assert!(wrapped);
    }
}
