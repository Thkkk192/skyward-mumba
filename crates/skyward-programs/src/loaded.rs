use anyhow::{Context, Result};
use object::Endianness;
use object::elf::{DT_NEEDED, DT_RUNPATH};
use object::read::elf::ElfFile64;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

pub const OWN_FOLDERS: [&str; 3] = ["/system/lib64", "/odm/lib64", "/vendor/lib64"];

const LOADER: &str = "ld-android.so";

const ORIGIN: &str = "ORIGIN";
const LIBRARIES: (&str, &str) = ("LIB", "lib64");

#[derive(Debug, Default, PartialEq, Eq)]
struct Asks {
    libraries: Vec<String>,
    folders: Vec<String>,
}

fn asks(file: &Path) -> Result<Asks> {
    let data = std::fs::read(file).with_context(|| format!("read {}", file.display()))?;
    let read = || -> object::Result<Asks> {
        let table = ElfFile64::<Endianness>::parse(data.as_slice())?.elf_dynamic_table()?;
        let mut asks = Asks::default();
        for entry in table.iter() {
            if entry.tag == DT_NEEDED {
                asks.libraries
                    .push(String::from_utf8_lossy(table.string(entry)?).into_owned());
            } else if entry.tag == DT_RUNPATH {
                let folders = String::from_utf8_lossy(table.string(entry)?).into_owned();
                asks.folders.extend(
                    folders
                        .split(':')
                        .filter(|folder| !folder.is_empty())
                        .map(str::to_string),
                );
            }
        }
        Ok(asks)
    };
    read().with_context(|| format!("read what {} asks its loader for", file.display()))
}

fn named_from(folder: &str, origin: &Path) -> PathBuf {
    let mut folder = folder.to_string();
    for (name, value) in [(ORIGIN, origin.to_string_lossy().as_ref()), LIBRARIES] {
        folder = folder
            .replace(&format!("${{{name}}}"), value)
            .replace(&format!("${name}"), value);
    }
    PathBuf::from(folder)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Beyond {
    pub elsewhere: Vec<PathBuf>,

    pub nowhere: Vec<String>,
}

pub fn beyond(
    program: &Path,
    loader: &[PathBuf],
    others: &[PathBuf],
    placed: &Path,
) -> Result<Beyond> {
    let mut out = Beyond::default();
    let mut asked: HashSet<String> = HashSet::from([LOADER.to_string()]);
    let origin = program
        .parent()
        .with_context(|| format!("{} is in no folder", program.display()))?;
    let mut loading = VecDeque::from([(program.to_path_buf(), origin.to_path_buf())]);
    let has = |folder: PathBuf, name: &str| Some(folder.join(name)).filter(|file| file.is_file());
    while let Some((file, origin)) = loading.pop_front() {
        let asks = asks(&file)?;
        for name in asks.libraries {
            if !asked.insert(name.clone()) {
                continue;
            }
            let named = asks
                .folders
                .iter()
                .map(|folder| named_from(folder, &origin));
            if let Some(found) = named
                .chain(loader.iter().cloned())
                .find_map(|folder| has(folder, &name))
            {
                let folder = found.parent().expect("a file in a folder").to_path_buf();
                loading.push_back((found, folder));
            } else if let Some(found) = others.iter().cloned().find_map(|folder| has(folder, &name))
            {
                out.elsewhere.push(found.clone());
                loading.push_back((found, placed.to_path_buf()));
            } else {
                out.nowhere.push(name);
            }
        }
    }
    Ok(out)
}
