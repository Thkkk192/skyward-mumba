use anyhow::{Result, anyhow, bail};

pub const PERSIST: &str = "/dev/block/by-name/persist";

pub const MOUNT: &str = "/skyward/persist";

pub const OFFSET: &str = "time/ats_2";

pub const RTC: &str = "/sys/class/rtc/rtc0/since_epoch";

pub fn offset(bytes: &[u8]) -> Result<u64> {
    let raw: [u8; 8] = bytes
        .try_into()
        .map_err(|_| anyhow!("an offset is 8 bytes, this one is {}", bytes.len()))?;
    match u64::from_le_bytes(raw) {
        0 => bail!("the time daemon has stored no offset yet"),
        ms => Ok(ms),
    }
}

pub fn wall(rtc_s: u64, offset_ms: u64) -> u64 {
    rtc_s * 1000 + offset_ms
}

#[cfg(target_os = "android")]
pub fn set_from_rtc() -> Result<u64> {
    use anyhow::Context;
    use std::fs;
    use std::path::Path;

    let read = match skyward_block::mount::points_of(skyward_block::devnum(PERSIST)?)?.first() {
        Some(at) => fs::read(at.join(OFFSET)).with_context(|| format!("read persist's {OFFSET}")),
        None => {
            let mount = Path::new(MOUNT);
            fs::create_dir_all(mount).with_context(|| format!("make {}", mount.display()))?;
            skyward_block::mount::mount_ro(Path::new(PERSIST), mount)?;
            let read =
                fs::read(mount.join(OFFSET)).with_context(|| format!("read persist's {OFFSET}"));
            skyward_block::mount::umount(mount)?;
            read
        }
    };
    let offset_ms = offset(&read?)?;
    let rtc = fs::read_to_string(RTC).with_context(|| format!("read {RTC}"))?;
    let rtc_s: u64 = rtc
        .trim()
        .parse()
        .with_context(|| format!("{RTC} holds {rtc:?}"))?;
    let now = wall(rtc_s, offset_ms);
    let ts = libc::timespec {
        tv_sec: (now / 1000) as libc::time_t,
        tv_nsec: ((now % 1000) * 1_000_000) as libc::c_long,
    };
    if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &ts) } != 0 {
        return Err(std::io::Error::last_os_error()).context("set the system clock");
    }
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_and_the_rtc_make_the_time() {
        let held = 1_791_968_239_417u64.to_le_bytes();
        let now = wall(411_912, offset(&held).unwrap());
        assert!(
            now / 1000 >= 1_792_380_150 && now / 1000 <= 1_792_380_152,
            "{now}"
        );
    }

    #[test]
    fn an_offset_never_stored_or_cut_short_is_refused() {
        assert!(offset(&[0; 8]).is_err());
        assert!(offset(&[1, 2, 3]).is_err());
    }
}
