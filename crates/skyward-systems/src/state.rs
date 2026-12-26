use crate::boot::Start;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use skyward_block::area::Area;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub const PATH: &str = "/metadata/skyward/systems.toml";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub store: Option<Store>,

    pub saved: Option<Saved>,
    pub system: Option<System>,

    pub occupied: Option<String>,

    #[serde(default)]
    pub written: Option<Written>,

    pub switching: Option<Switching>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub boot: String,
    pub init_boot: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub area: Area,

    pub boot: u64,

    pub init_boot: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub entry: u32,
    pub boot: String,
    pub init_boot: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct System {
    pub id: String,
    pub name: String,
    pub version: String,

    pub filesystem: String,

    pub init: String,
    pub root: Area,
    pub set: Saved,

    pub own_ramdisk: Option<u64>,

    pub vendor_boot: String,
    pub dtbo: String,
}

impl System {
    pub fn start(&self) -> Start {
        Start {
            id: self.id.clone(),
            filesystem: self.filesystem.clone(),
            init: self.init.clone(),
            root: self.root.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switching {
    pub to: Who,

    pub slot: String,

    pub saved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Installed,

    Other,
}

impl Who {
    pub fn named(name: &str, state: &State) -> Option<Who> {
        match (name, &state.system) {
            ("installed", _) => Some(Who::Installed),
            (id, Some(system)) if system.id == id => Some(Who::Other),
            _ => None,
        }
    }
}

impl State {
    pub fn load(path: &Path) -> Result<State> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("read {}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("the state is kept in a folder")?;
        fs::create_dir_all(dir).with_context(|| format!("make {}", dir.display()))?;
        let text = toml::to_string(self).context("write the systems' state")?;
        let tmp = path.with_extension("toml.new");
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .with_context(|| format!("open {}", tmp.display()))?;
        f.write_all(text.as_bytes())
            .with_context(|| format!("write {}", tmp.display()))?;
        f.sync_all()
            .with_context(|| format!("sync {}", tmp.display()))?;
        fs::rename(&tmp, path)
            .with_context(|| format!("put {} in place of {}", tmp.display(), path.display()))?;
        File::open(dir)
            .and_then(|d| d.sync_all())
            .with_context(|| format!("sync {}", dir.display()))
    }

    pub fn occupant(&self, slot: &str) -> Who {
        match &self.occupied {
            Some(s) if s == slot => Who::Other,
            _ => Who::Installed,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn area(file: &str, size: u64) -> Area {
        Area {
            partition: "userdata".into(),
            file: file.into(),
            id: "00112233445566778899aabbccddeeff".into(),
            size,
            extents: vec![(1 << 20, size)],
        }
    }

    #[test]
    fn the_state_is_kept_whole_and_read_back_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("skyward/systems.toml");
        assert_eq!(
            State::load(&path).unwrap(),
            State::default(),
            "nothing kept, nothing installed"
        );
        let state = State {
            store: Some(Store {
                area: area("/data/skyward/systems/store", 4096 + 3 * 8192),
                boot: 4096,
                init_boot: 4096,
            }),
            saved: Some(Saved {
                entry: 1,
                boot: "aa".into(),
                init_boot: "bb".into(),
            }),
            system: Some(System {
                id: "test".into(),
                name: "Test".into(),
                version: "1".into(),
                filesystem: "ext4".into(),
                init: "/sbin/init".into(),
                root: area("/data/skyward/systems/test", 1 << 20),
                set: Saved {
                    entry: 2,
                    boot: "cc".into(),
                    init_boot: "dd".into(),
                },
                own_ramdisk: Some(4096),
                vendor_boot: "ee".into(),
                dtbo: "ff".into(),
            }),
            occupied: Some("_a".into()),
            written: Some(Written {
                boot: "cc".into(),
                init_boot: "11".into(),
            }),
            switching: Some(Switching {
                to: Who::Installed,
                slot: "_a".into(),
                saved: false,
            }),
        };
        state.save(&path).unwrap();
        assert_eq!(State::load(&path).unwrap(), state);

        let earlier = State {
            written: None,
            ..state.clone()
        };
        earlier.save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("written"));
        assert_eq!(State::load(&path).unwrap(), earlier);
        assert!(
            !path.with_extension("toml.new").exists(),
            "nothing left beside it"
        );
        assert_eq!(
            (state.occupant("_a"), state.occupant("_b")),
            (Who::Other, Who::Installed)
        );
        assert_eq!(Who::named("installed", &state), Some(Who::Installed));
        assert_eq!(Who::named("test", &state), Some(Who::Other));
        assert_eq!(Who::named("other", &state), None);
    }
}
