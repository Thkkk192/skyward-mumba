use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

pub mod ramdisk {

    pub const CONFIG: &str = "skyward/device.toml";

    pub const FONT: &str = "skyward/MiSansVF.ttf";

    pub const MONO: &str = "skyward/KirkMono-Regular.ttf";

    pub const MONO_LICENSE: &str = "skyward/KirkMono-OFL.txt";

    pub const FONT_LICENSE: &str = "skyward/MiSans-LICENSE.txt";

    pub const LICENSE: &str = "skyward/LICENSE";

    pub const RECOVERY: &str = "system/bin/recovery";

    pub const SYSTEM_INIT: &str = "skyward/system-init";

    pub const COMMANDS: [&str; 5] = [
        "system/bin/7za",
        "system/bin/avbctl",
        "system/bin/resetprop",
        "system/bin/unzip",
        "system/bin/zstd",
    ];

    pub const PROP_DEFAULT: &str = "prop.default";

    pub const TASK_PROFILES: &str = "system/etc/task_profiles.json";

    pub const MTP_RC: &str = "system/etc/init/skyward-mtp.rc";

    pub fn in_recovery() -> bool {
        std::path::Path::new("/").join(CONFIG).exists()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceConfig {
    pub device: Device,
    #[serde(default)]
    pub display: Display,
    #[serde(default)]
    pub modules: Modules,
    #[serde(default)]
    pub touch: Touch,
    #[serde(default)]
    pub partitions: Partitions,

    #[serde(default)]
    pub firmware: Option<FirmwarePartition>,
    #[serde(default, rename = "service")]
    pub services: Vec<Service>,

    #[serde(default)]
    pub haptics: Option<Haptics>,

    #[serde(default)]
    pub logd: Option<Logd>,

    #[serde(default)]
    pub libraries: Option<Libraries>,

    #[serde(default)]
    pub owners: Vec<Owners>,
    #[serde(default)]
    pub wipe: Wipe,
    #[serde(default)]
    pub backup: Backup,

    #[serde(default)]
    pub stock: Option<Stock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Stock {
    pub version: String,

    pub package: String,

    pub recovery: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Write {
    pub path: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FirmwarePartition {
    pub partition: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Backup {
    #[serde(default)]
    pub efs: Vec<String>,

    #[serde(default)]
    pub data_skipped: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Wipe {
    #[serde(default)]
    pub logs: Vec<String>,
}

const DATA: &str = "/data";

fn from_the_top(path: &Path) -> bool {
    path.has_root()
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Haptics {
    pub led: String,
    pub strength: Strength,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Strength {
    pub lightest: f32,
    pub strongest: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Logd {
    pub libraries: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Libraries {
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Owners {
    pub user: String,
    pub group: String,

    pub mode: u32,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Names {
    pub hans: String,
    pub hant: String,
    pub en: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Device {
    pub codename: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_true")]
    pub ab: bool,

    #[serde(default)]
    pub soc: Option<Names>,

    #[serde(default = "default_os_version_prop")]
    pub os_version_prop: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Display {
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub density: u32,

    #[serde(default)]
    pub diagonal: Option<f32>,

    #[serde(default)]
    pub corner_radius: u32,

    #[serde(default)]
    pub stays_on: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Modules {
    #[serde(default = "default_module_sources")]
    pub sources: Vec<String>,

    #[serde(default)]
    pub load: Vec<String>,
}

impl Default for Modules {
    fn default() -> Self {
        Self {
            sources: default_module_sources(),
            load: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Touch {
    #[serde(default)]
    pub writes: Vec<Write>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Partitions {
    #[serde(default)]
    pub mounted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Service {
    pub path: String,

    #[serde(default)]
    pub args: Vec<String>,

    #[serde(default)]
    pub libraries: Vec<String>,

    #[serde(default)]
    pub oneshot: bool,

    #[serde(default)]
    pub ready_property: Option<String>,

    #[serde(default)]
    pub ready_service: Option<String>,

    #[serde(default)]
    pub registers: Vec<String>,

    #[serde(default)]
    pub ready_hardware_service: Option<String>,

    #[serde(default)]
    pub when: Option<Property>,

    #[serde(default)]
    pub user: Option<String>,

    #[serde(default)]
    pub groups: Vec<String>,

    #[serde(default)]
    pub capabilities: Vec<String>,
}

const CAPABILITIES: [&str; 41] = [
    "CHOWN",
    "DAC_OVERRIDE",
    "DAC_READ_SEARCH",
    "FOWNER",
    "FSETID",
    "KILL",
    "SETGID",
    "SETUID",
    "SETPCAP",
    "LINUX_IMMUTABLE",
    "NET_BIND_SERVICE",
    "NET_BROADCAST",
    "NET_ADMIN",
    "NET_RAW",
    "IPC_LOCK",
    "IPC_OWNER",
    "SYS_MODULE",
    "SYS_RAWIO",
    "SYS_CHROOT",
    "SYS_PTRACE",
    "SYS_PACCT",
    "SYS_ADMIN",
    "SYS_BOOT",
    "SYS_NICE",
    "SYS_RESOURCE",
    "SYS_TIME",
    "SYS_TTY_CONFIG",
    "MKNOD",
    "LEASE",
    "AUDIT_WRITE",
    "AUDIT_CONTROL",
    "SETFCAP",
    "MAC_OVERRIDE",
    "MAC_ADMIN",
    "SYSLOG",
    "WAKE_ALARM",
    "BLOCK_SUSPEND",
    "AUDIT_READ",
    "PERFMON",
    "BPF",
    "CHECKPOINT_RESTORE",
];

pub fn capability(name: &str) -> Option<u32> {
    CAPABILITIES
        .iter()
        .position(|c| *c == name)
        .map(|n| n as u32)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Property {
    pub property: String,
    pub value: String,
}

impl Service {
    pub fn uses(&self, dir: &Path) -> bool {
        Path::new(&self.path).starts_with(dir)
            || self.libraries.iter().any(|l| Path::new(l).starts_with(dir))
    }

    pub fn runs_on(&self, props: &HashMap<String, String>) -> bool {
        self.when
            .as_ref()
            .is_none_or(|p| props.get(&p.property) == Some(&p.value))
    }
}

fn default_true() -> bool {
    true
}

fn default_os_version_prop() -> String {
    "ro.build.display.id".into()
}

fn default_module_sources() -> Vec<String> {
    vec!["vendor_boot".into(), "vendor_dlkm".into(), "vendor".into()]
}

pub fn codename(text: &str) -> Result<String> {
    #[derive(Deserialize)]
    struct Named {
        device: NamedDevice,
    }
    #[derive(Deserialize)]
    struct NamedDevice {
        codename: String,
    }
    let named: Named = toml::from_str(text).context("parse device config")?;
    Ok(named.device.codename)
}

impl DeviceConfig {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref();
        let text =
            std::fs::read_to_string(p).with_context(|| format!("read config {}", p.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let cfg: DeviceConfig = toml::from_str(text).context("parse device config")?;
        for log in &cfg.wipe.logs {
            let path = Path::new(log);
            let plain = path.components().all(|c| {
                matches!(
                    c,
                    std::path::Component::RootDir | std::path::Component::Normal(_)
                )
            });
            ensure!(
                from_the_top(path) && plain && path.starts_with(DATA) && path != Path::new(DATA),
                "[wipe] logs: {log} is not a folder inside {DATA}"
            );
        }
        for name in &cfg.backup.efs {
            ensure!(
                !name.is_empty() && !name.contains('/'),
                "[backup] efs: {name} is not a partition's name"
            );
        }
        if let Some(firmware) = &cfg.firmware {
            let name = &firmware.partition;
            ensure!(
                !name.is_empty() && !name.contains('/'),
                "[firmware] partition: {name} is not a partition's name"
            );
        }
        for name in &cfg.partitions.mounted {
            ensure!(
                !name.is_empty() && !name.contains('/'),
                "[partitions] mounted: {name} is not a partition's name"
            );
        }
        for s in cfg.services.iter().filter(|s| s.oneshot) {
            let waits = s.ready_property.is_some()
                || s.ready_service.is_some()
                || s.ready_hardware_service.is_some();
            ensure!(
                !waits && s.registers.is_empty(),
                "[[service]] {}: a program run once is ready when it ends, and registers nothing",
                s.path
            );
        }
        for s in &cfg.services {
            ensure!(
                s.user.is_none() || !s.groups.is_empty(),
                "[[service]] {}: a program given a user is given its group too",
                s.path
            );
            for name in s.user.iter().chain(&s.groups) {
                ensure!(
                    !name.is_empty() && !name.contains(char::is_whitespace),
                    "[[service]] {}: {name:?} is not an account's name",
                    s.path
                );
            }
            for name in &s.capabilities {
                ensure!(
                    capability(name).is_some(),
                    "[[service]] {}: {name} is not a capability init knows",
                    s.path
                );
            }
        }
        for folder in &cfg.backup.data_skipped {
            let path = Path::new(folder);
            let plain = path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            ensure!(
                plain && !folder.is_empty(),
                "[backup] data_skipped: {folder} is not a path from the top of {DATA}"
            );
        }
        if let Some(haptics) = &cfg.haptics {
            ensure!(
                from_the_top(Path::new(&haptics.led)),
                "[haptics] led: {} is not an absolute path",
                haptics.led
            );
            let Strength {
                lightest,
                strongest,
            } = haptics.strength;
            ensure!(
                0.0 < lightest && lightest < strongest && strongest <= 1.0,
                "[haptics] strength: {lightest} and {strongest} are not shares rising from above 0 to at most 1"
            );
        }
        if let Some(logd) = &cfg.logd {
            for library in &logd.libraries {
                let path = Path::new(library);
                let plain = path.components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::RootDir | std::path::Component::Normal(_)
                    )
                });
                ensure!(
                    from_the_top(path) && plain && path.file_name().is_some(),
                    "[logd] libraries: {library} is not an absolute path to a file"
                );
            }
        }
        if let Some(libraries) = &cfg.libraries {
            for library in &libraries.paths {
                let path = Path::new(library);
                let plain = path.components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::RootDir | std::path::Component::Normal(_)
                    )
                });
                ensure!(
                    from_the_top(path) && plain && path.file_name().is_some(),
                    "[libraries] paths: {library} is not an absolute path to a file"
                );
            }
        }
        for owners in &cfg.owners {
            for name in [&owners.user, &owners.group] {
                ensure!(
                    !name.is_empty() && !name.contains(char::is_whitespace),
                    "[[owners]] {name:?} is not an account's name"
                );
            }
            ensure!(
                owners.mode <= 0o7777,
                "[[owners]] mode {:o} is not a file's mode",
                owners.mode
            );
            ensure!(
                !owners.paths.is_empty(),
                "[[owners]] for {}:{} names no file",
                owners.user,
                owners.group
            );
            for file in &owners.paths {
                let path = Path::new(file);
                let plain = path.components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::RootDir | std::path::Component::Normal(_)
                    )
                });
                ensure!(
                    from_the_top(path) && plain && path.file_name().is_some(),
                    "[[owners]] paths: {file} is not an absolute path to a file"
                );
            }
        }
        if let Some(stock) = &cfg.stock {
            let name = stock.package.rsplit('/').next().unwrap_or_default();
            ensure!(
                stock.package.starts_with("https://")
                    && name.ends_with(".zip")
                    && name.contains(&stock.version)
                    && !stock.version.is_empty(),
                "[stock] package: {} is not an HTTPS address of the full package of {}",
                stock.package,
                stock.version
            );
            ensure!(
                stock.recovery.len() == 64
                    && stock
                        .recovery
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "[stock] recovery: {} is not a SHA-256 in lowercase hex",
                stock.recovery
            );
        }
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_sit_beside_the_recovery_service_binary() {
        let folder = |path: &str| Path::new(path).parent().map(Path::to_path_buf);
        for command in ramdisk::COMMANDS {
            assert_eq!(folder(command), folder(ramdisk::RECOVERY), "{command}");
        }
    }

    #[test]
    fn parses_minimal() {
        let cfg = DeviceConfig::parse("[device]\ncodename = \"x\"\n").unwrap();
        assert_eq!(cfg.device.codename, "x");
        assert!(cfg.device.ab);
        assert_eq!(cfg.device.os_version_prop, "ro.build.display.id");
        assert_eq!(cfg.modules.sources, default_module_sources());
        assert!(cfg.modules.load.is_empty());
        assert_eq!(cfg.firmware, None, "a phone may have no firmware partition");
        assert_eq!(cfg.logd, None);
    }

    #[test]
    fn parses_mumba() {
        let cfg = DeviceConfig::parse(include_str!("../../../devices/mumba.toml")).unwrap();
        assert_eq!(cfg.device.codename, "mumba");
        assert_eq!(cfg.device.brand, "Motorola");
        assert_eq!(
            cfg.device.model, "XT2537-4",
            "the regulatory model; moto g100s is only the marketing name"
        );
        assert!(cfg.device.ab);
        let soc = cfg.device.soc.expect("the SoC is named");
        assert_eq!(
            (soc.hans.as_str(), soc.en.as_str()),
            ("高通骁龙 6s Gen 4", "Qualcomm Snapdragon 6s Gen 4")
        );
        assert_eq!(
            (cfg.display.width, cfg.display.height, cfg.display.density),
            (1080, 2400, 390)
        );
        assert_eq!(cfg.display.diagonal, Some(6.72));
        assert_eq!(cfg.display.corner_radius, 100);
        assert!(
            cfg.display.stays_on,
            "the LCD keeps its display on while dark"
        );
        assert_eq!(
            cfg.modules.sources,
            ["vendor_boot", "vendor_dlkm", "vendor", "system_dlkm"]
        );
        assert_eq!(
            cfg.modules.load,
            [
                "chipone_tddi_v3_mmi",
                "ilitek_v4_mmi",
                "qseecom_dlkm",
                "ktd3136_bl"
            ]
        );
        let haptics = cfg.haptics.expect("the LED class vibrator");
        assert_eq!(haptics.led, "/sys/class/leds/vibrator/brightness");
        assert_eq!(
            haptics.strength,
            Strength {
                lightest: 0.25,
                strongest: 0.75
            }
        );
        assert_eq!(
            cfg.firmware,
            Some(FirmwarePartition {
                partition: "modem".into()
            })
        );
        assert_eq!(cfg.partitions.mounted, ["persist"]);
        assert_eq!(
            cfg.backup.efs,
            [
                "modemst1",
                "modemst2",
                "fsg_a",
                "fsg_b",
                "fsc",
                "persist",
                "prodpersist"
            ]
        );
        assert!(
            cfg.backup
                .data_skipped
                .contains(&"vendor/.face".to_string())
        );
        assert!(cfg.wipe.logs.contains(&"/data/vendor/qms_logs".to_string()));
        assert!(
            cfg.services.is_empty(),
            "Moto's key programs are read from the phone's own partitions"
        );
        assert!(cfg.stock.is_none());
        assert_eq!(cfg.logd, None);
        assert!(cfg.libraries.is_none());
        assert!(cfg.owners.is_empty());
    }

    #[test]
    fn a_haptics_motor_is_an_absolute_led_path_and_strengths_rise() {
        let with = |body: &str| {
            DeviceConfig::parse(&format!("[device]\ncodename = \"x\"\n[haptics]\n{body}\n"))
        };
        let led = "led = \"/sys/class/leds/vibrator/brightness\"";
        let strength = "strength = { lightest = 0.25, strongest = 0.75 }";
        assert!(with(&format!("{led}\n{strength}")).is_ok());
        assert!(
            with(&format!("led = \"sys/led\"\n{strength}")).is_err(),
            "a file named from nowhere"
        );
        assert!(with(led).is_err(), "a slider needs its strengths");
        assert!(
            with(&format!("resonance = \"/sys/x\"\n{strength}")).is_err(),
            "Xiaomi force-feedback config is gone"
        );
        assert!(
            with(&format!("{led}\nclick = 0\n{strength}")).is_err(),
            "Xiaomi waveform config is gone"
        );
        assert!(with(&format!("{led}\nscale_samples = true\n{strength}")).is_err());
        for (lightest, strongest) in [(0.0, 0.5), (0.5, 0.5), (0.5, 0.25), (0.25, 1.5)] {
            let s = format!(
                "{led}\nstrength = {{ lightest = {lightest:?}, strongest = {strongest:?} }}"
            );
            assert!(with(&s).is_err(), "{lightest} to {strongest} is refused");
        }
    }

    #[test]
    fn a_library_for_logd_is_an_absolute_path_to_a_file() {
        let with = |library: &str| {
            DeviceConfig::parse(&format!(
                "[device]\ncodename = \"x\"\n[logd]\nlibraries = [\"{library}\"]\n"
            ))
        };
        assert!(with("/mnt/system/system/lib64/libcap.so").is_ok());
        for bad in ["lib64/libcap.so", "/", "/mnt/system/../lib64/libcap.so", ""] {
            assert!(with(bad).is_err(), "{bad} is refused");
        }
    }

    #[test]
    fn a_library_for_the_keys_is_an_absolute_path_to_a_file() {
        let with = |library: &str| {
            DeviceConfig::parse(&format!(
                "[device]\ncodename = \"x\"\n[libraries]\npaths = [\"{library}\"]\n"
            ))
        };
        assert!(with("/vendor/lib64/hw/libqtigatekeeper.so").is_ok());
        for bad in [
            "vendor/lib64/hw/libqtigatekeeper.so",
            "/",
            "/vendor/../lib64/x.so",
            "",
        ] {
            assert!(with(bad).is_err(), "{bad} is refused");
        }
    }

    #[test]
    fn files_handed_over_name_their_accounts_a_mode_and_absolute_paths() {
        let with = |body: &str| {
            DeviceConfig::parse(&format!("[device]\ncodename = \"x\"\n[[owners]]\n{body}\n"))
        };
        let ok =
            with("user = \"system\"\ngroup = \"system\"\nmode = 0o664\npaths = [\"/dev/xyz\"]")
                .unwrap();
        assert_eq!(
            ok.owners,
            [Owners {
                user: "system".into(),
                group: "system".into(),
                mode: 0o664,
                paths: vec!["/dev/xyz".into()]
            }]
        );
        assert!(
            with("user = \"system\"\ngroup = \"system\"\nmode = 0o664\npaths = []").is_err(),
            "no file"
        );
        assert!(
            with("user = \"sys tem\"\ngroup = \"system\"\nmode = 0o664\npaths = [\"/dev/a\"]")
                .is_err()
        );
        assert!(
            with("user = \"system\"\ngroup = \"system\"\nmode = 0o17777\npaths = [\"/dev/a\"]")
                .is_err(),
            "not a file's mode"
        );
        for bad in ["dev/a", "/", "/sys/../dev/a"] {
            assert!(
                with(&format!(
                    "user = \"system\"\ngroup = \"system\"\nmode = 0o664\npaths = [\"{bad}\"]"
                ))
                .is_err(),
                "{bad} is refused"
            );
        }
        assert!(
            DeviceConfig::parse("[device]\ncodename = \"x\"\n")
                .unwrap()
                .owners
                .is_empty()
        );
    }

    #[test]
    fn a_program_runs_only_where_the_property_has_its_value() {
        let base = "[device]\ncodename = \"x\"\n[[service]]\npath = \"/vendor/bin/a\"\n";
        let only = DeviceConfig::parse(&format!(
            "{base}when = {{ property = \"ro.sku\", value = \"p\" }}\n"
        ))
        .unwrap();
        let always = DeviceConfig::parse(base).unwrap();
        let props = |v: Option<&str>| -> HashMap<String, String> {
            v.map(|v| ("ro.sku".to_string(), v.to_string()))
                .into_iter()
                .collect()
        };
        for (value, runs) in [(Some("p"), true), (Some("q"), false), (None, false)] {
            assert_eq!(
                only.services[0].runs_on(&props(value)),
                runs,
                "with ro.sku {value:?}"
            );
            assert!(always.services[0].runs_on(&props(value)));
        }
    }

    #[test]
    fn a_program_run_once_waits_for_nothing_and_registers_nothing() {
        let base = "[device]\ncodename = \"x\"\n[[service]]\npath = \"/vendor/bin/sh\"\nargs = [\"/vendor/bin/a.sh\"]\noneshot = true\n";
        let once = DeviceConfig::parse(base).unwrap();
        assert!(once.services[0].oneshot);
        assert_eq!(once.services[0].args, ["/vendor/bin/a.sh"]);
        assert!(DeviceConfig::parse(&format!("{base}ready_property = \"vendor.a\"\n")).is_err());
        assert!(DeviceConfig::parse(&format!("{base}ready_service = \"a.IA/default\"\n")).is_err());
        assert!(DeviceConfig::parse(&format!("{base}registers = [\"a.IB/default\"]\n")).is_err());
        let kept = DeviceConfig::parse(
            "[device]\ncodename = \"x\"\n[[service]]\npath = \"/vendor/bin/a\"\n",
        )
        .unwrap();
        assert!(!kept.services[0].oneshot && kept.services[0].args.is_empty());
    }

    #[test]
    fn a_program_runs_as_its_user_in_its_groups_keeping_named_capabilities() {
        let base = "[device]\ncodename = \"x\"\n[[service]]\npath = \"/vendor/bin/a\"\n";
        let root = DeviceConfig::parse(base).unwrap();
        let s = &root.services[0];
        assert_eq!(
            (s.user.as_ref(), s.groups.len(), s.capabilities.len()),
            (None, 0, 0)
        );
        let named = DeviceConfig::parse(&format!("{base}user = \"system\"\ngroups = [\"system\", \"drmrpc\"]\ncapabilities = [\"WAKE_ALARM\"]\n")).unwrap();
        let s = &named.services[0];
        assert_eq!(
            (s.user.as_deref(), &s.groups[..], &s.capabilities[..]),
            (
                Some("system"),
                &["system".to_string(), "drmrpc".to_string()][..],
                &["WAKE_ALARM".to_string()][..]
            )
        );
        assert!(
            DeviceConfig::parse(&format!("{base}user = \"system\"\n")).is_err(),
            "a user without its group"
        );
        assert!(
            DeviceConfig::parse(&format!(
                "{base}user = \"system\"\ngroups = [\"system\"]\ncapabilities = [\"WAKE\"]\n"
            ))
            .is_err()
        );
        assert!(
            DeviceConfig::parse(&format!(
                "{base}user = \"sys tem\"\ngroups = [\"system\"]\n"
            ))
            .is_err()
        );
        assert_eq!(
            [
                capability("CHOWN"),
                capability("SETPCAP"),
                capability("WAKE_ALARM"),
                capability("BLOCK_SUSPEND"),
                capability("CHECKPOINT_RESTORE"),
                capability("CAP_CHOWN")
            ],
            [Some(0), Some(8), Some(35), Some(36), Some(40), None]
        );
    }

    #[test]
    fn a_stock_build_is_a_full_package_over_https_and_a_sha_256() {
        let ok = "[device]\ncodename = \"x\"\n[stock]\nversion = \"OS1.0.1.0.XXXCNXM\"\npackage = \"https://d.example/OS1.0.1.0.XXXCNXM/x-ota_full-OS1.0.1.0.XXXCNXM-user-16.0-0123456789.zip\"\n";
        let hash = "faa425b10231a0cfe2d74ff34f344f032ee2d891ea5e9420bf4e67cd86d622a7";
        assert!(DeviceConfig::parse(&format!("{ok}recovery = \"{hash}\"\n")).is_ok());
        assert!(
            DeviceConfig::parse(&format!("{ok}recovery = \"{}\"\n", hash.to_uppercase())).is_err(),
            "in lowercase"
        );
        assert!(
            DeviceConfig::parse(&format!("{ok}recovery = \"{}\"\n", &hash[1..])).is_err(),
            "too short"
        );
        let plain = ok.replace("https://", "http://");
        assert!(
            DeviceConfig::parse(&format!("{plain}recovery = \"{hash}\"\n")).is_err(),
            "over plain HTTP"
        );
        let other = ok.replace("version = \"OS1.0.1.0", "version = \"OS1.0.2.0");
        assert!(
            DeviceConfig::parse(&format!("{other}recovery = \"{hash}\"\n")).is_err(),
            "the package of another build"
        );
        assert_eq!(
            DeviceConfig::parse("[device]\ncodename = \"x\"\n")
                .unwrap()
                .stock,
            None
        );
    }

    #[test]
    fn the_firmware_partition_is_named_plainly() {
        let base = "[device]\ncodename = \"x\"\n[firmware]\n";
        assert!(DeviceConfig::parse(&format!("{base}partition = \"modem\"\n")).is_ok());
        assert!(DeviceConfig::parse(&format!("{base}partition = \"by-name/modem\"\n")).is_err());
        assert!(DeviceConfig::parse(&format!("{base}partition = \"\"\n")).is_err());
    }

    #[test]
    fn a_partition_mounted_as_the_phone_mounts_it_is_named_plainly() {
        let with = |name: &str| {
            DeviceConfig::parse(&format!(
                "[device]\ncodename = \"x\"\n[partitions]\nmounted = [\"{name}\"]\n"
            ))
        };
        assert_eq!(with("persist").unwrap().partitions.mounted, ["persist"]);
        assert!(with("by-name/persist").is_err());
        assert!(with("").is_err());
        assert!(
            DeviceConfig::parse("[device]\ncodename = \"x\"\n")
                .unwrap()
                .partitions
                .mounted
                .is_empty()
        );
    }

    #[test]
    fn the_phone_is_read_from_a_configuration_this_build_cannot_read_whole() {
        assert_eq!(
            codename(include_str!("../../../devices/mumba.toml")).unwrap(),
            "mumba"
        );
        let later = "[device]\ncodename = \"x\"\nab = \"no longer a switch\"\n[display]\nwidth = \"wide\"\n[aurora]\nnew = 1\n";
        assert!(DeviceConfig::parse(later).is_err());
        assert_eq!(codename(later).unwrap(), "x");
        assert!(
            codename("[display]\nwidth = 1440\n").is_err(),
            "a configuration that names no phone"
        );
    }

    #[test]
    fn what_a_backup_takes_in_is_named_plainly() {
        let base = "[device]\ncodename = \"x\"\n";
        assert!(
            DeviceConfig::parse(&format!("{base}[backup]\nefs = [\"by-name/fsg\"]\n")).is_err()
        );
        assert!(
            DeviceConfig::parse(&format!(
                "{base}[backup]\ndata_skipped = [\"/data/vendor\"]\n"
            ))
            .is_err()
        );
        assert!(
            DeviceConfig::parse(&format!(
                "{base}[backup]\ndata_skipped = [\"vendor/../system\"]\n"
            ))
            .is_err()
        );
        assert!(
            DeviceConfig::parse(&format!(
                "{base}[backup]\ndata_skipped = [\"vendor_de/*/fpdata\"]\n"
            ))
            .is_ok()
        );
    }

    #[test]
    fn the_phones_own_logs_are_folders_inside_the_data_partition() {
        let cfg = DeviceConfig::parse(include_str!("../../../devices/mumba.toml")).unwrap();
        assert!(cfg.wipe.logs.contains(&"/data/vendor/qms_logs".to_string()));
        assert!(
            DeviceConfig::parse("[device]\ncodename = \"x\"\n")
                .unwrap()
                .wipe
                .logs
                .is_empty()
        );
        for bad in [
            "/data",
            "/data/",
            "/metadata/logs",
            "data/log",
            "/data/../system",
        ] {
            let text = format!("[device]\ncodename = \"x\"\n[wipe]\nlogs = [\"{bad}\"]\n");
            assert!(DeviceConfig::parse(&text).is_err(), "{bad} is refused");
        }
    }

    #[test]
    fn services_use_the_partitions_they_run_from() {
        let cfg = DeviceConfig::parse(
            "[device]\ncodename = \"x\"\n[[service]]\npath = \"/odm/bin/a\"\nlibraries = [\"/odm/lib64\"]\n[[service]]\npath = \"/vendor/bin/b\"\nlibraries = [\"/vendor/lib64\"]\n",
        )
        .unwrap();
        let [odm, vendor] = &cfg.services[..] else {
            panic!("two programs")
        };
        assert!(odm.uses(Path::new("/odm")));
        assert!(
            !odm.uses(Path::new("/odm_dlkm")),
            "a longer name is another partition"
        );
        assert!(!vendor.uses(Path::new("/odm")));
        assert!(vendor.uses(Path::new("/vendor")));
    }
}
