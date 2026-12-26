use anyhow::{Context, Result, ensure};
use skyward_config::Strength;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

const CLICK: Duration = Duration::from_millis(60);
const TICKS: Duration = Duration::from_millis(40);

const TICKS_STRENGTH: f32 = 0.415;

pub struct Haptics {
    path: PathBuf,

    top: u32,

    vmax_path: PathBuf,
    vmax: u32,
    strength: Strength,

    playing: Arc<AtomicU64>,
}

impl Haptics {
    pub fn open(cfg: &skyward_config::Haptics) -> Result<Haptics> {
        let path = PathBuf::from(&cfg.led);
        let top = read_number(&path.with_file_name("max_brightness"))?;
        ensure!(
            top > 0,
            "{} says the motor's brightness goes to 0",
            path.with_file_name("max_brightness").display()
        );
        let vmax_path = path.with_file_name("vmax_mv");
        let vmax = read_number(&vmax_path)?;
        ensure!(
            vmax > 0,
            "{} says the motor's voltage goes to 0 mV",
            vmax_path.display()
        );
        eprintln!(
            "haptics {}: at most {top}, voltage {vmax} mV",
            path.display()
        );
        Ok(Haptics {
            path,
            top,
            vmax_path,
            vmax,
            strength: cfg.strength,
            playing: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn click(&mut self, position: f32) -> Result<Duration> {
        self.start(CLICK, share(&self.strength, position))
    }

    pub fn ticks(&mut self) -> Result<Duration> {
        self.start(TICKS, TICKS_STRENGTH)
    }

    fn start(&mut self, length: Duration, share: f32) -> Result<Duration> {
        let share = share.clamp(0.0, 1.0);
        let voltage = (self.vmax as f32 * (0.5 + 0.5 * share)).round() as u32;
        fs::write(&self.vmax_path, voltage.to_string())
            .with_context(|| format!("set the motor's voltage at {}", self.vmax_path.display()))?;
        let raw = ((share * self.top as f32).round() as u32).max(1);
        fs::write(&self.path, raw.to_string())
            .with_context(|| format!("light {}", self.path.display()))?;
        let seq = self.playing.fetch_add(1, Ordering::Relaxed) + 1;
        let path = self.path.clone();
        let playing = self.playing.clone();
        thread::Builder::new()
            .name("haptic".into())
            .spawn(move || {
                thread::sleep(length);
                if playing.load(Ordering::Relaxed) == seq {
                    let _ = fs::write(&path, "0");
                }
            })
            .context("start the haptic timer")?;
        Ok(length)
    }

    pub fn off(&self) -> Result<()> {
        self.playing.fetch_add(1, Ordering::Relaxed);
        fs::write(&self.path, "0").with_context(|| format!("put out {}", self.path.display()))
    }
}

impl Drop for Haptics {
    fn drop(&mut self) {
        let _ = self.off();
    }
}

fn read_number(path: &std::path::Path) -> Result<u32> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    text.trim()
        .parse()
        .with_context(|| format!("{} holds {text:?}", path.display()))
}

fn share(strength: &Strength, position: f32) -> f32 {
    strength.lightest * (strength.strongest / strength.lightest).powf(position.clamp(0.0, 1.0))
}

pub fn probe(cfg: &skyward_config::Haptics, position: f32, ticks: bool) -> Result<()> {
    let mut haptics = Haptics::open(cfg)?;
    let (what, strength, length) = if ticks {
        ("ticks", TICKS_STRENGTH, haptics.ticks()?)
    } else {
        (
            "click",
            share(&cfg.strength, position),
            haptics.click(position)?,
        )
    };
    thread::sleep(length);

    haptics.off()?;
    println!(
        "played the {what} at {strength:.3} of the full strength, {} ms long",
        length.as_millis()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_spans_the_strengths_each_step_the_same_factor() {
        let s = Strength {
            lightest: 0.25,
            strongest: 1.0,
        };
        assert_eq!((share(&s, 0.0), share(&s, 1.0)), (0.25, 1.0));
        assert!((share(&s, 0.5) - 0.5).abs() < 1e-6);
        assert!((share(&s, 0.25) / share(&s, 0.0) - share(&s, 1.0) / share(&s, 0.75)).abs() < 1e-6);
        assert_eq!((share(&s, -1.0), share(&s, 2.0)), (0.25, 1.0));
    }
}
