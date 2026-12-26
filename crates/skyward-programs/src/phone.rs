use crate::description::{self, Described, Kind};
use crate::script::{self, Action, Program};
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const PARTITIONS: [&str; 3] = ["system_ext", "vendor", "odm"];

const HARDWARE_SCRIPT: &str = "/vendor/etc/init/hw/init.${ro.hardware}.rc";

const FROM_BOOTLOADER: [(&str, &str, Option<&str>); 6] = [
    ("ro.serialno", "ro.boot.serialno", None),
    ("ro.bootmode", "ro.boot.mode", Some("unknown")),
    ("ro.baseband", "ro.boot.baseband", Some("unknown")),
    ("ro.bootloader", "ro.boot.bootloader", Some("unknown")),
    ("ro.hardware", "ro.boot.hardware", Some("unknown")),
    ("ro.revision", "ro.boot.revision", Some("0")),
];

const SCRIPTS: &str = "etc/init";
const DESCRIPTIONS: &str = "etc/vintf";

pub(crate) const DESCRIBING: [(&str, &str); 2] = [
    ("vendor", "ro.boot.product.vendor.sku"),
    ("odm", "ro.boot.product.hardware.sku"),
];

pub(crate) const STARTING: [&str; 11] = [
    "early-init",
    "init",
    "late-init",
    "early-fs",
    "fs",
    "post-fs",
    "late-fs",
    "post-fs-data",
    "zygote-start",
    "early-boot",
    "boot",
];

const SET_FOR_GOOD: &str = "ro.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    pub name: String,

    pub mounted: PathBuf,

    pub at: PathBuf,
}

impl Partition {
    pub fn mounted(name: &str, mounted: impl Into<PathBuf>) -> Partition {
        let mounted = mounted.into();
        Partition {
            name: name.into(),
            at: mounted.clone(),
            mounted,
        }
    }
}

pub fn partition_of<'p, 'a>(
    partitions: impl IntoIterator<Item = &'p str> + Clone,
    path: &'a str,
) -> Option<(&'p str, &'a str)> {
    let mut rest = path.strip_prefix('/')?;
    let named = |top: &str| partitions.clone().into_iter().find(|name| *name == top);
    loop {
        let (top, within) = rest.split_once('/').unwrap_or((rest, ""));
        let under = within.split('/').next().unwrap_or_default();
        if (top == SYSTEM || named(top).is_some()) && named(under).is_some() {
            rest = within;
            continue;
        }
        return Some((named(top)?, within));
    }
}

const SYSTEM: &str = "system";

pub fn expand(text: &str, property: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let end = at + rest[at..].find('}')?;
        let inside = &rest[at + 2..end];
        let (name, default) = match inside.split_once(":-") {
            Some((name, default)) => (name, Some(default)),
            None => (inside, None),
        };
        out.push_str(&property(name).or(default.map(str::to_string))?);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub described: Described,

    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happens {
    Yes,
    No,

    Maybe,
}

#[derive(Debug, Clone)]
pub struct Phone {
    pub partitions: Vec<Partition>,

    pub properties: HashMap<String, String>,

    pub bundle: Option<PathBuf>,

    pub programs: Vec<Program>,
    pub actions: Vec<Action>,
    pub services: Vec<Service>,
}

impl Phone {
    pub fn read(
        partitions: Vec<Partition>,
        mut properties: HashMap<String, String>,
        bundle: Option<&Path>,
    ) -> Result<Phone> {
        for (name, from, otherwise) in FROM_BOOTLOADER {
            match properties
                .get(from)
                .cloned()
                .or(otherwise.map(str::to_string))
            {
                Some(value) => properties.insert(name.to_string(), value),
                None => properties.remove(name),
            };
        }
        let mut phone = Phone {
            partitions,
            properties,
            bundle: bundle.map(Path::to_path_buf),
            programs: Vec::new(),
            actions: Vec::new(),
            services: Vec::new(),
        };
        phone.read_scripts()?;
        phone.read_descriptions()?;
        Ok(phone)
    }

    fn within<'a>(&self, path: &'a str) -> Option<(&Partition, &'a str)> {
        let (name, within) = partition_of(self.partitions.iter().map(|p| p.name.as_str()), path)?;
        let partition = self.partitions.iter().find(|p| p.name == name)?;
        Some((partition, within))
    }

    pub fn carries(&self, program: &Program) -> bool {
        self.locate(&program.path)
            .is_some_and(|file| file.symlink_metadata().is_ok())
    }

    pub fn told_of(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for service in self
            .services
            .iter()
            .filter(|s| s.described.kind == Kind::Aidl)
        {
            let name = service.described.name();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    pub fn locate(&self, path: &str) -> Option<PathBuf> {
        self.within(path)
            .map(|(partition, within)| partition.at.join(within))
    }

    pub fn started_from(&self, path: &str) -> String {
        match self.within(path) {
            Some((partition, within)) => partition
                .mounted
                .join(within)
                .to_string_lossy()
                .into_owned(),
            None => path.to_string(),
        }
    }

    pub fn expand(&self, text: &str) -> Option<String> {
        expand(text, |name| self.properties.get(name).cloned())
    }

    pub fn holds(&self, triggers: &[String]) -> Happens {
        let mut all = Happens::Yes;
        for trigger in triggers {
            let one = match trigger
                .strip_prefix("property:")
                .map(|p| p.split_once('=').unwrap_or((p, "")))
            {
                None => match STARTING.contains(&trigger.as_str()) {
                    true => Happens::Yes,
                    false => Happens::No,
                },
                Some((name, value)) => match self.properties.get(name) {
                    Some(has) if value == "*" || has == value => Happens::Yes,
                    Some(_) => Happens::No,
                    None if name.starts_with(SET_FOR_GOOD) => Happens::No,
                    None => Happens::Maybe,
                },
            };
            match one {
                Happens::No => return Happens::No,
                Happens::Maybe => all = Happens::Maybe,
                Happens::Yes => {}
            }
        }
        all
    }

    pub fn runs(&self, program: &Program) -> Happens {
        if !self.carries(program) {
            return Happens::No;
        }
        let told = |commands: &[&str]| -> Happens {
            let mut told = Happens::No;
            for action in &self.actions {
                if !action.commands.iter().any(|c| {
                    c.len() == 2 && commands.contains(&c[0].as_str()) && c[1] == program.name
                }) {
                    continue;
                }
                match self.holds(&action.triggers) {
                    Happens::Yes => return Happens::Yes,
                    Happens::Maybe => told = Happens::Maybe,
                    Happens::No => {}
                }
            }
            told
        };
        match program.disabled {
            true if !program.interfaces.is_empty() => Happens::Yes,
            true => told(&["start", "enable"]),
            false => match told(&["stop"]) {
                Happens::Yes => Happens::No,
                Happens::Maybe => Happens::Maybe,
                Happens::No => Happens::Yes,
            },
        }
    }

    fn read_scripts(&mut self) -> Result<()> {
        let mut waiting: VecDeque<String> = VecDeque::new();
        waiting.extend(self.expand(HARDWARE_SCRIPT));
        for partition in &self.partitions {
            let folder = format!("/{}/{SCRIPTS}", partition.name);
            waiting.extend(self.scripts_in(&folder)?);
        }
        let mut read = HashSet::new();
        while let Some(path) = waiting.pop_front() {
            if !read.insert(path.clone()) {
                continue;
            }
            let Some(file) = self.locate(&path) else {
                continue;
            };
            if file.is_dir() {
                waiting.extend(self.scripts_in(&path)?);
                continue;
            }
            let text = match fs::read_to_string(&file) {
                Ok(text) => text,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e).with_context(|| format!("read {}", file.display())),
            };
            let script = script::read(&text).with_context(|| format!("read {path}"))?;
            waiting.extend(
                script
                    .imports
                    .iter()
                    .filter_map(|import| self.expand(import)),
            );
            self.actions.extend(script.actions);
            for mut program in script.programs {
                program.script = path.clone();
                match self.programs.iter_mut().find(|p| p.name == program.name) {
                    Some(earlier) if program.overrides => *earlier = program,
                    Some(_) => {}
                    None => self.programs.push(program),
                }
            }
        }
        Ok(())
    }

    fn scripts_in(&self, folder: &str) -> Result<Vec<String>> {
        let names = match self.locate(folder) {
            Some(at) => files_in(&at, "rc")?,
            None => Vec::new(),
        };
        Ok(names
            .into_iter()
            .map(|name| format!("{folder}/{name}"))
            .collect())
    }

    pub fn put_in_place(&self) -> HashMap<String, String> {
        let mut put = HashMap::new();
        for action in self
            .actions
            .iter()
            .filter(|a| self.holds(&a.triggers) == Happens::Yes)
        {
            for command in &action.commands {
                if let [mount, _, from, onto, options @ ..] = &command[..]
                    && mount == "mount"
                    && options.iter().any(|o| o == "bind")
                {
                    put.insert(onto.clone(), from.clone());
                }
            }
        }
        put
    }

    fn read_descriptions(&mut self) -> Result<()> {
        let put = self.put_in_place();
        for (name, build) in DESCRIBING {
            let Some(partition) = self.partitions.iter().find(|p| p.name == name) else {
                continue;
            };
            let folder = partition.at.join(DESCRIPTIONS);
            let mut files = Vec::new();
            let main = match self.properties.get(build) {
                Some(build) if !build.is_empty() => format!("manifest_{build}.xml"),
                _ => "manifest.xml".to_string(),
            };
            if folder.join(&main).is_file() {
                files.push(main);
            }
            files.extend(
                files_in(&folder.join("manifest"), "xml")?
                    .into_iter()
                    .map(|file| format!("manifest/{file}")),
            );
            for file in files {
                let named = format!("/{name}/{DESCRIPTIONS}/{file}");
                let in_its_place = put.get(&named).cloned();
                let at = match &in_its_place {
                    Some(other) => self.locate(other).with_context(|| format!("{other}, which the phone puts in the place of {named}, is on no partition read"))?,
                    None => folder.join(&file),
                };
                let text =
                    fs::read_to_string(&at).with_context(|| format!("read {}", at.display()))?;
                for described in description::read(&text).with_context(|| {
                    format!("read {}", in_its_place.as_deref().unwrap_or(&named))
                })? {
                    self.services.push(Service {
                        described,
                        file: named.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

fn files_in(folder: &Path, extension: &str) -> Result<Vec<String>> {
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("list {}", folder.display())),
    };
    let mut names = Vec::new();
    for entry in listing {
        let entry = entry.with_context(|| format!("list {}", folder.display()))?;
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|e| e == extension) {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_on_the_partition_named_at_its_top_or_linked_under_system() {
        let on = |path| partition_of(PARTITIONS, path);
        assert_eq!(
            on("/vendor/bin/hw/android.hardware.boot-service.qti"),
            Some(("vendor", "bin/hw/android.hardware.boot-service.qti"))
        );
        assert_eq!(on("/odm/etc/init"), Some(("odm", "etc/init")));
        assert_eq!(
            on("/system/system_ext/bin/hwservicemanager"),
            Some(("system_ext", "bin/hwservicemanager")),
            "the installed system links to it"
        );
        assert_eq!(on("/system/vendor/bin/sh"), Some(("vendor", "bin/sh")));
        assert_eq!(
            on("/vendor/odm/bin/init.mi.factory_id.sh"),
            Some(("odm", "bin/init.mi.factory_id.sh")),
            "the vendor partition links to it"
        );
        assert_eq!(on("/system/vendor/odm/etc"), Some(("odm", "etc")));
        assert_eq!(on("/vendor"), Some(("vendor", "")));
        assert_eq!(
            on("/system/bin/sh"),
            None,
            "the installed system's own partition is not read"
        );
        assert_eq!(
            on("/vendor_dlkm/lib/modules"),
            None,
            "a longer name is another partition"
        );
        assert_eq!(on("vendor/bin/sh"), None, "a path from nowhere is on none");
    }

    #[test]
    fn a_phone_expands_the_properties_it_has_and_falls_back_where_a_script_says_how() {
        let properties = [
            ("ro.boot.hardware", "qcom"),
            ("ro.boot.product.vendor.sku", "sun"),
        ]
        .map(|(name, value)| (name.to_string(), value.to_string()));
        let phone = Phone::read(Vec::new(), properties.into_iter().collect(), None).unwrap();
        assert_eq!(
            phone
                .expand("/vendor/etc/init/hw/init.${ro.hardware}.rc")
                .as_deref(),
            Some("/vendor/etc/init/hw/init.qcom.rc"),
            "init makes it of the bootloader's"
        );
        assert_eq!(
            phone
                .expand("init.${ro.boot.product.vendor.sku}.${ro.boot.mode:-normal}.rc")
                .as_deref(),
            Some("init.sun.normal.rc")
        );
        assert_eq!(
            phone.expand("init.${ro.boot.hwc}.rc"),
            None,
            "a property the phone does not have, and nothing to put in its place"
        );
        let triggers = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            phone.holds(&triggers(&[
                "boot",
                "property:ro.boot.product.vendor.sku=sun"
            ])),
            Happens::Yes
        );
        assert_eq!(
            phone.holds(&triggers(&[
                "boot",
                "property:ro.boot.product.vendor.sku=kera"
            ])),
            Happens::No
        );
        assert_eq!(
            phone.holds(&triggers(&["property:ro.boot.hwc=CN"])),
            Happens::No,
            "one set for good as the phone starts, and not set"
        );
        assert_eq!(
            phone.holds(&triggers(&["init", "property:vendor.ese.strongbox=NXP"])),
            Happens::Maybe,
            "one a program may set while it runs"
        );
        assert_eq!(
            phone.holds(&triggers(&[
                "property:sys.boot_completed=1",
                "property:ro.boot.hwc=CN"
            ])),
            Happens::No
        );
        assert_eq!(
            phone.holds(&triggers(&["charger"])),
            Happens::No,
            "nothing that happens as every phone starts"
        );
    }
}
