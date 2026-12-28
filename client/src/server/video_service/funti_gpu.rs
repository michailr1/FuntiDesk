//! FUNTIDESK: compare two hardware paths on real frames of one display.
//! Switching restarts capture, so leave a healthy texture path alone.

use std::time::Duration;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Profile {
    pub adapter: i64,
    pub size: (usize, usize),
    pub hevc: bool,
    pub ram_encoder: String,
}

#[derive(Default)]
pub(super) struct Choice {
    profile: Option<Profile>,
    texture_p95: Option<Duration>,
    decided: bool,
    prefer_ram: bool,
}

impl Choice {
    pub(super) fn select(&mut self, profile: Profile) -> bool {
        if self.profile.as_ref() != Some(&profile) {
            *self = Self { profile: Some(profile), ..Self::default() };
        }
        self.prefer_ram
    }

    pub(super) fn measuring(&self) -> bool {
        self.profile.is_some() && !self.decided
    }

    // Only keep the transfer through system memory if p95 improves by 15%.
    pub(super) fn compare(&mut self, sample: Measurement) -> bool {
        if let Some(texture) = self.texture_p95 {
            self.decided = true;
            self.prefer_ram = sample.p95.as_micros() * 100 <= texture.as_micros() * 85;
            return !self.prefer_ram;
        }
        if sample.misses < SAMPLES / 4 {
            return false;
        }
        self.texture_p95 = Some(sample.p95);
        self.prefer_ram = true;
        true
    }
}

const SAMPLES: usize = 32;

pub(super) struct Measurement {
    pub p95: Duration,
    pub misses: usize,
}

#[derive(Default)]
pub(super) struct Probe {
    warmup: usize,
    samples: [Duration; SAMPLES],
    count: usize,
    misses: usize,
}

impl Probe {
    pub(super) fn record(&mut self, elapsed: Duration, budget: Duration) -> Option<Measurement> {
        if self.warmup < 4 {
            self.warmup += 1;
            return None;
        }
        self.samples[self.count] = elapsed;
        self.count += 1;
        if elapsed > budget {
            self.misses += 1;
        }
        if self.count < SAMPLES {
            return None;
        }
        self.samples.sort_unstable();
        self.count = 0;
        Some(Measurement {
            p95: self.samples[(SAMPLES * 95).div_ceil(100) - 1],
            misses: std::mem::take(&mut self.misses),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile { adapter: 7, size: (1920, 1080), hevc: false, ram_encoder: "gpu".into() }
    }

    fn sample(ms: u64, misses: usize) -> Measurement {
        Measurement { p95: Duration::from_millis(ms), misses }
    }

    #[test]
    fn ignores_warmup_and_isolated_spikes() {
        let mut probe = Probe::default();
        let budget = Duration::from_millis(16);
        for _ in 0..4 {
            assert!(probe.record(Duration::from_secs(1), budget).is_none());
        }
        for _ in 0..2 {
            for _ in 0..31 {
                assert!(probe.record(Duration::from_millis(6), budget).is_none());
            }
            let result = probe.record(Duration::from_millis(50), budget).unwrap();
            assert_eq!(result.p95, Duration::from_millis(6));
            assert_eq!(result.misses, 1);
        }
    }

    #[test]
    fn switches_only_for_sustained_overruns_and_keeps_a_clear_win() {
        let mut choice = Choice::default();
        assert!(!choice.select(profile()));
        assert!(!choice.compare(sample(20, 7)));
        assert!(choice.compare(sample(20, 8)));
        assert!(choice.select(profile()));
        assert!(!choice.compare(sample(17, 4)));
        assert!(choice.select(profile()));
        assert!(!choice.measuring());
        assert!(!choice.select(Profile { adapter: 8, ..profile() }));
        assert!(choice.measuring());
    }

    #[test]
    fn rolls_back_once_when_ram_does_not_help() {
        let mut choice = Choice::default();
        choice.select(profile());
        assert!(choice.compare(sample(20, 20)));
        assert!(choice.compare(sample(19, 16)));
        assert!(!choice.select(profile()));
        assert!(!choice.measuring());
        assert!(!choice.select(Profile { hevc: true, ..profile() }));
        assert!(choice.measuring());
    }
}
