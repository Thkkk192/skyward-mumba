use crate::encryption::{self, Encryption, key_dir, target};
use crate::gatekeeper::Gatekeeper;
use crate::keymint::KeyMint;
use crate::keystore::{StoredKey, Unwrap};
use crate::token::Token;
use crate::user::Bound;
use crate::weaver::Weaver;
use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_block::fsck::Checked;
use skyward_block::fstab::Entry;
use skyward_block::{dm, mount};
use std::path::{Path, PathBuf};

pub const MOUNT: &str = "/data";
pub const MAPPED: &str = "userdata";

pub const SHARED_STORAGE: &str = "/data/media";
pub const SDCARD: &str = "/sdcard";

const OWNER: u32 = 0;

pub fn storage_key(service: &KeyMint, entry: &Entry, encryption: &Encryption) -> Result<Vec<u8>> {
    hardware_key(service, &key_dir(entry)?, encryption.wrapped)
}

fn hardware_key(service: &KeyMint, dir: &Path, wrapped: bool) -> Result<Vec<u8>> {
    let stored =
        StoredKey::load(dir).with_context(|| format!("read the key in {}", dir.display()))?;
    let key = stored
        .unwrap(Unwrap::Hardware(service))
        .with_context(|| format!("unwrap the key in {}", dir.display()))?;
    match wrapped {
        true => service
            .ephemeral_storage_key(&key)
            .with_context(|| format!("make the key in {} usable now", dir.display())),
        false => Ok(key),
    }
}

fn table() -> Result<Vec<Entry>> {
    let entries = skyward_block::fstab::read(MOUNT)?;
    anyhow::ensure!(
        !entries.is_empty(),
        "the phone's own table says nothing about {MOUNT}"
    );
    Ok(entries)
}

pub fn keyed() -> Result<bool> {
    let entries = table()?;
    Ok(encryption::whole(&entries)?.is_some() || encryption::files(&entries))
}

fn key_service<'a, 'b>(keys: Option<&'a KeyMint<'b>>) -> Result<&'a KeyMint<'b>> {
    keys.context("the phone's table has its data partition encrypted, and the key service was not reached for it")
}

pub struct Opened {
    pub mapped: PathBuf,
    pub filesystem: String,

    pub checked: Option<Checked>,
}

fn open(keys: Option<&KeyMint>, entries: &[Entry]) -> Result<Opened> {
    let reached = reach(keys, entries)?;
    let mounted = (|| -> Result<(Option<Checked>, String)> {
        let holds = skyward_block::probe::filesystem(&reached.device)?;
        let entry = entries
            .iter()
            .find(|e| holds.as_ref() == Some(&e.filesystem))
            .unwrap_or(&entries[0]);
        let checked = match entry.extras.iter().any(|e| e == "check") {
            true => Some(skyward_block::fsck::check(
                &reached.device,
                &entry.filesystem,
            )?),
            false => None,
        };
        std::fs::create_dir_all(MOUNT).with_context(|| format!("make {MOUNT}"))?;
        mount::mount(
            &reached.device,
            Path::new(MOUNT),
            &entry.filesystem,
            &entry.options,
        )?;
        Ok((checked, entry.filesystem.clone()))
    })();
    match mounted {
        Ok((checked, filesystem)) => Ok(Opened {
            mapped: reached.device,
            filesystem,
            checked,
        }),
        Err(e) => match reached.close() {
            Ok(()) => Err(e),
            Err(r) => Err(e.context(format!("removing {MAPPED} afterwards failed too: {r:#}"))),
        },
    }
}

pub struct Reached {
    pub device: PathBuf,

    mapped: bool,
}

impl Reached {
    pub fn close(self) -> Result<()> {
        match self.mapped {
            true => dm::remove(MAPPED),
            false => Ok(()),
        }
    }
}

fn reach(keys: Option<&KeyMint>, entries: &[Entry]) -> Result<Reached> {
    let device = skyward_block::fstab::device(&entries[0])?;
    let Some((entry, encryption)) = encryption::whole(entries)? else {
        return Ok(Reached {
            device: PathBuf::from(device),
            mapped: false,
        });
    };
    let key = storage_key(key_service(keys)?, entry, &encryption)?;
    let sectors = skyward_block::size_bytes(&device)? / 512;
    let mapped = dm::create(
        MAPPED,
        &[target(&device, sectors, &key, &encryption)],
        false,
    )?;
    Ok(Reached {
        device: mapped,
        mapped: true,
    })
}

pub fn reach_unmounted(keys: Option<&KeyMint>) -> Result<Reached> {
    anyhow::ensure!(
        !mount::is_mount_point(Path::new(MOUNT))? && dm::status(MAPPED)?.is_none(),
        "the data partition is open"
    );
    reach(keys, &table()?)
}

fn show_owner_storage() -> Result<()> {
    let at = Path::new(SDCARD);
    if mount::is_mount_point(at)? {
        return Ok(());
    }
    mount::bind(&Path::new(SHARED_STORAGE).join(OWNER.to_string()), at)
}

pub fn close() -> Result<()> {
    for at in [SDCARD, MOUNT] {
        if mount::is_mount_point(Path::new(at))? {
            mount::umount(Path::new(at))?;
        }
    }
    if dm::status(MAPPED)?.is_some() {
        dm::remove(MAPPED)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub user: u32,
    pub lock: i32,
    pub made_up: bool,
    pub why: Option<String>,
}

pub struct Opening {
    pub mounted: Option<Opened>,

    pub closed: Vec<Closed>,
}

pub fn open_without_credential(keys: Option<&KeyMint>) -> Result<Opening> {
    let entries = table()?;
    let mounted = match mount::is_mount_point(Path::new(MOUNT))? {
        true => None,
        false => Some(open(keys, &entries)?),
    };

    if !encryption::files(&entries) {
        if Path::new(SHARED_STORAGE).join(OWNER.to_string()).is_dir() {
            show_owner_storage()?;
        }
        return Ok(Opening {
            mounted,
            closed: Vec::new(),
        });
    }
    let service = key_service(keys)?;
    open_shared(service)?;
    let mut closed = Vec::new();
    let mut owner = Note::default();
    for user in open_users(service)? {
        let protector = protector(user)?;
        match protector.lock {
            None => {
                let note = open_user_files(service, user, None, None)?;
                if user == OWNER {
                    owner = note;
                }
            }
            Some(lock) => closed.push(Closed {
                user,
                lock: lock.kind,
                made_up: made_up(user, &protector.id),
                why: None,
            }),
        }
    }
    Ok(Opening {
        mounted,
        closed: open_made_up(service, closed, &owner),
    })
}

pub fn unlock(
    service: &KeyMint,
    closed: &[Closed],
    user: u32,
    credential: &[u8],
) -> Result<Vec<Closed>> {
    let note = open_user_files(service, user, Some(credential), None)?;
    let rest = closed.iter().filter(|c| c.user != user).cloned().collect();
    Ok(match user == OWNER {
        true => open_made_up(service, rest, &note),
        false => rest,
    })
}

fn open_made_up(service: &KeyMint, closed: Vec<Closed>, owner: &Note) -> Vec<Closed> {
    let Some(token) = &owner.token else {
        return closed
            .into_iter()
            .map(|c| match c.made_up {
                true => Closed {
                    why: owner.refused.clone(),
                    ..c
                },
                false => c,
            })
            .collect();
    };
    closed
        .into_iter()
        .filter_map(|c| match c.made_up {
            false => Some(c),
            true => match open_user_files(service, c.user, None, Some(token)) {
                Ok(_) => None,
                Err(e) => Some(Closed {
                    why: Some(format!("{e:#}")),
                    ..c
                }),
            },
        })
        .collect()
}

fn made_up(user: u32, id: &str) -> bool {
    made_up_record(user, id).is_some()
}

const SHARED_KEY: &str = "/data/unencrypted/key";
const SHARED_NAME: &str = "/data/unencrypted/ref";
const FILE_MODE: &str = "/data/unencrypted/mode";

const USER_KEYS: &str = "/data/misc/vold/user_keys";

fn open_shared(service: &KeyMint) -> Result<[u8; crate::fscrypt::NAME_BYTES]> {
    let mode = std::fs::read_to_string(FILE_MODE).with_context(|| format!("read {FILE_MODE}"))?;
    let wrapped = crate::fscrypt::hardware_wrapped(mode.trim());
    let raw = hardware_key(service, Path::new(SHARED_KEY), wrapped)?;
    let name = crate::fscrypt::add_key(Path::new(MOUNT), &raw, wrapped)?;
    let recorded = crate::fscrypt::recorded_name(Path::new(SHARED_NAME))?;
    if name != recorded {
        anyhow::bail!("the key in {SHARED_KEY} is not the one {SHARED_NAME} names");
    }
    Ok(name)
}

fn users() -> Result<Vec<u32>> {
    let dir = Path::new(USER_KEYS).join("de");
    let mut users = Vec::new();
    for entry in std::fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
        let path = entry
            .with_context(|| format!("read {}", dir.display()))?
            .path();
        let Some(user) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        users.push(user);
    }
    users.sort_unstable();
    Ok(users)
}

fn open_users(service: &KeyMint) -> Result<Vec<u32>> {
    let mode = std::fs::read_to_string(FILE_MODE).with_context(|| format!("read {FILE_MODE}"))?;
    let wrapped = crate::fscrypt::hardware_wrapped(mode.trim());
    let users = users()?;
    for user in &users {
        let dir = Path::new(USER_KEYS).join("de").join(user.to_string());
        let raw = hardware_key(service, &dir, wrapped)?;
        crate::fscrypt::add_key(Path::new(MOUNT), &raw, wrapped)?;
    }
    Ok(users)
}

const PROTECTORS: &str = "/data/system_de";

fn protector(user: u32) -> Result<crate::user::Protector> {
    let dir = blobs(user);
    let mut ids = Vec::new();
    for entry in std::fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
        let path = entry
            .with_context(|| format!("read {}", dir.display()))?
            .path();
        if path.extension().is_some_and(|e| e == "spblob")
            && let Some(id) = path.file_stem().and_then(|s| s.to_str())
        {
            ids.push(id.to_string());
        }
    }
    let id = match crate::locksettings::current_protector(
        Path::new(crate::locksettings::DATABASE),
        user,
    )? {
        Some(recorded) => {
            anyhow::ensure!(
                ids.contains(&recorded),
                "the phone keeps user {user}'s secret behind the blob {recorded}, which is not among the {} in {}",
                ids.len(),
                dir.display()
            );
            recorded
        }

        None => match &ids[..] {
            [only] => only.clone(),
            _ => anyhow::bail!(
                "{} holds {} of the user's blobs, and the phone records none of them as the one the user's own credential opens",
                dir.display(),
                ids.len()
            ),
        },
    };

    let recorded = dir.join(format!("{id}.pwd"));
    let lock = match recorded.exists() {
        true => Some(crate::user::Lock::of(
            &std::fs::read(&recorded).with_context(|| format!("read {}", recorded.display()))?,
        )?),
        false => None,
    };

    let slot = dir.join(format!("{id}.weaver"));
    let bound = match slot.exists() {
        true => Bound::Weaver(crate::user::weaver_slot(
            &std::fs::read(&slot).with_context(|| format!("read {}", slot.display()))?,
        )?),
        false => Bound::Secdiscardable(
            std::fs::read(dir.join(format!("{id}.secdis")))
                .with_context(|| format!("read what the blob in {} is bound to", dir.display()))?,
        ),
    };
    Ok(crate::user::Protector {
        blob: std::fs::read(dir.join(format!("{id}.spblob")))
            .with_context(|| format!("read the blob in {}", dir.display()))?,
        bound,
        id,
        lock,
    })
}

const TYPED_SLOT: u32 = 100_000;

const BLOBS: &str = "spblob";
const SECRET_HANDLE: &str = "0000000000000000.handle";

fn blobs(user: u32) -> PathBuf {
    Path::new(PROTECTORS).join(user.to_string()).join(BLOBS)
}

const MADE_UP: &str = "/data/system/users";
const MADE_UP_FILE: &str = "gatekeeper.profile.key";

const MADE_UP_KEY: &str = "profile_key_name_decrypt_";

const MADE_UP_BESIDE_BLOB: &str = "profile_pwd";

fn made_up_record(user: u32, id: &str) -> Option<(PathBuf, String)> {
    let android = Path::new(MADE_UP).join(user.to_string()).join(MADE_UP_FILE);
    if android.is_file() {
        return Some((android, format!("{MADE_UP_KEY}{user}")));
    }
    let hyperos = blobs(user).join(format!("{id}.{MADE_UP_BESIDE_BLOB}"));
    hyperos
        .is_file()
        .then(|| (hyperos, format!("{MADE_UP_KEY}{user}.{id}")))
}

fn made_up_credential(
    service: &KeyMint,
    user: u32,
    id: &str,
    owner: Option<&Token>,
) -> Result<Option<Vec<u8>>> {
    let Some((file, alias)) = made_up_record(user, id) else {
        return Ok(None);
    };
    let stored = std::fs::read(&file).with_context(|| format!("read {}", file.display()))?;
    if stored.len() < NONCE_BYTES + TAG_BYTES {
        anyhow::bail!(
            "{} is {} bytes, too few to hold a credential",
            file.display(),
            stored.len()
        );
    }
    let (nonce, body) = stored.split_at(NONCE_BYTES);
    let held = crate::keystore2::key_blob(Path::new(crate::keystore2::DATABASE), &alias)?;
    let credential = service.gcm_decrypt(&held, &[], nonce, body, owner).with_context(|| {
        format!("open the credential the phone made up for user {user}, which is kept behind the owner's own")
    })?;
    Ok(Some(credential))
}

const NONCE_BYTES: usize = 12;
const TAG_BYTES: usize = 16;

fn open_user_files(
    service: &KeyMint,
    user: u32,
    credential: Option<&[u8]>,
    owner: Option<&Token>,
) -> Result<Note> {
    let protector = protector(user)?;
    let stretched = match &protector.lock {
        Some(lock) => {
            let typed = match made_up_credential(service, user, &protector.id, owner)? {
                Some(made_up) => made_up,
                None => credential
                    .with_context(|| format!("user {user} has set a screen lock, and their files do not open without it"))?
                    .to_vec(),
            };
            lock.stretched(&typed).context("stretch the credential")?
        }
        None => crate::user::stretched_without_credential(),
    };
    let (secret, note) = match (&protector.bound, &protector.lock) {
        (Bound::Weaver(slot), _) => {
            let binder = Binder::open()?;
            let weaver = Weaver::open(&binder)?;
            let key = crate::user::weaver_key(&stretched, weaver.config()?.key_bytes)?;
            let value = weaver.read(*slot, &key)?;
            (
                crate::user::weaver_protector_secret(&stretched, &value),
                None,
            )
        }

        (Bound::Secdiscardable(secdiscardable), Some(lock)) => {
            let (binder, hardware) = (Binder::open()?, Binder::hardware()?);
            let note = Gatekeeper::open(&binder, &hardware)?.verify(
                TYPED_SLOT + user,
                &lock.enrolled,
                &crate::user::gatekeeper_password(&stretched),
            )?;
            (
                crate::user::protector_secret(&stretched, secdiscardable),
                Some(note),
            )
        }
        (Bound::Secdiscardable(secdiscardable), None) => (
            crate::user::protector_secret(&stretched, secdiscardable),
            None,
        ),
    };
    let held = crate::keystore2::key_blob(
        Path::new(crate::keystore2::DATABASE),
        &protector.key_alias(),
    )?;
    let content = crate::user::content(&protector.blob)?;
    if content.len() < NONCE_BYTES + TAG_BYTES {
        anyhow::bail!("the user's blob is too short to hold anything");
    }
    let (nonce, body) = content.split_at(NONCE_BYTES);
    let inner = service
        .gcm_decrypt(&held, &[], nonce, body, note.as_ref())
        .context("open what the secure world holds the user's blob closed with")?;
    let synthetic_password = crate::user::open_inner(&secret, &inner)?;
    let file_secret = crate::user::file_secret(&synthetic_password);

    let mode = std::fs::read_to_string(FILE_MODE).with_context(|| format!("read {FILE_MODE}"))?;
    let wrapped = crate::fscrypt::hardware_wrapped(mode.trim());
    let dir = Path::new(USER_KEYS)
        .join("ce")
        .join(user.to_string())
        .join("current");
    let stored =
        StoredKey::load(&dir).with_context(|| format!("read the key in {}", dir.display()))?;
    let raw = stored
        .unwrap(Unwrap::<KeyMint>::Secret(&file_secret))
        .with_context(|| format!("unwrap the key in {}", dir.display()))?;
    let raw = match wrapped {
        true => service
            .ephemeral_storage_key(&raw)
            .with_context(|| format!("make the key in {} usable now", dir.display()))?,
        false => raw,
    };
    crate::fscrypt::add_key(Path::new(MOUNT), &raw, wrapped)?;
    if user == OWNER {
        show_owner_storage()?;
    }
    secret_note(user, &synthetic_password)
}

#[derive(Debug, Default)]
struct Note {
    token: Option<Token>,

    refused: Option<String>,
}

fn secret_note(user: u32, synthetic_password: &[u8]) -> Result<Note> {
    let handle = blobs(user).join(SECRET_HANDLE);
    if !handle.is_file() {
        return Ok(Note::default());
    }
    let enrolled = std::fs::read(&handle).with_context(|| format!("read {}", handle.display()))?;
    let (binder, hardware) = (Binder::open()?, Binder::hardware()?);
    let password = crate::user::secret_gatekeeper_password(synthetic_password);
    let asked = Gatekeeper::open(&binder, &hardware)
        .and_then(|gatekeeper| gatekeeper.verify(user, &enrolled, &password))
        .with_context(|| {
            format!("have the secure world check the secret behind user {user}'s credential")
        });
    Ok(match asked {
        Ok(token) => Note {
            token: Some(token),
            refused: None,
        },
        Err(e) => Note {
            token: None,
            refused: Some(format!("{e:#}")),
        },
    })
}
