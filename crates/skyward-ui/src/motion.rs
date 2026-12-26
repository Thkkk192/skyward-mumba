#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    start: u64,
    from: f32,
    velocity: f32,
    omega: f32,
}

impl Spring {
    pub fn new(start: u64, from: f32, velocity: f32, period: f32) -> Spring {
        Spring {
            start,
            from,
            velocity,
            omega: std::f32::consts::TAU / period,
        }
    }

    pub fn at(&self, now: u64) -> (f32, bool) {
        let t = now.saturating_sub(self.start) as f32 / 1000.0;
        let (x0, v0, w) = (self.from, self.velocity, self.omega);
        let x = (x0 + (v0 + w * x0) * t) * (-w * t).exp();

        let turn = if v0 + w * x0 != 0.0 {
            v0 / (w * (v0 + w * x0))
        } else {
            0.0
        };
        (x, t >= turn && x.abs() < 0.5)
    }
}

pub fn settle(ms: u64, period: f32) -> f32 {
    let (x, done) = Spring::new(0, 1.0, 0.0, period).at(ms);
    if done && x < 0.002 { 1.0 } else { 1.0 - x }
}

pub fn rubber(pull: f32, range: f32) -> f32 {
    let x = (pull.abs() / range).min(1.0);
    (x - x * x + x * x * x / 3.0) * range * pull.signum()
}

pub fn unrubber(offset: f32, range: f32) -> f32 {
    let d = offset.abs().min(range / 3.0);
    (range - range.powf(2.0 / 3.0) * (range - 3.0 * d).cbrt()) * offset.signum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_released_spring_comes_back_without_overshooting() {
        let s = Spring::new(0, 120.0, 0.0, 0.4);
        let mut last = 120.0;
        for ms in (0..1200).step_by(8) {
            let (x, _) = s.at(ms);
            assert!(x <= last && x >= 0.0, "{ms}: {x}");
            last = x;
        }
        assert!(s.at(1200).1, "settled");
        assert!(!s.at(100).1);
    }

    #[test]
    fn a_spring_thrown_out_swings_once_and_returns() {
        let s = Spring::new(0, 0.0, 3000.0, 0.4);
        let w = std::f32::consts::TAU / 0.4;
        let peak_ms = (1000.0 / w) as u64;
        let (peak, _) = s.at(peak_ms);
        assert!(
            (peak - 3000.0 / (w * std::f32::consts::E)).abs() < 1.0,
            "{peak}"
        );
        assert!(!s.at(2).1, "it has only just left");
        assert!(s.at(1500).1);
        assert!(s.at(1500).0 >= 0.0, "it never crosses back");
    }

    #[test]
    fn settling_runs_from_zero_to_one() {
        assert_eq!(settle(0, 0.3), 0.0);
        assert!(settle(150, 0.3) > 0.7);
        assert_eq!(settle(2000, 0.3), 1.0);
    }

    #[test]
    fn rubber_banding_resists_more_the_further_it_goes() {
        let range = 3200.0;
        assert!(
            (rubber(10.0, range) - 10.0).abs() < 0.1,
            "it starts at the finger's pace"
        );
        assert!(rubber(1600.0, range) < 1600.0 * 0.7);
        assert!(
            (rubber(10_000.0, range) - range / 3.0).abs() < 0.5,
            "a third of the screen at most"
        );
        assert!(
            rubber(-400.0, range) < 0.0,
            "pulling down goes the other way"
        );
        for pull in [0.0, 50.0, 400.0, -900.0, 2500.0] {
            assert!(
                (unrubber(rubber(pull, range), range) - pull).abs() < 0.5,
                "{pull}"
            );
        }
    }
}
