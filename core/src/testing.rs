//! Test signals and measurements shared by every kind's tests and the
//! `probe` tool. Not used by the plugin, so allocating here is fine.

/// Deterministic test signals (the same every run, so results can be
/// compared between runs).
pub mod signal {
    use std::f32::consts::TAU;

    pub fn silence(len: usize) -> Vec<f32> {
        vec![0.0; len]
    }

    /// A single 1.0 at sample 0. The output is the impulse response: it
    /// shows latency, ringing and tails.
    pub fn impulse(len: usize) -> Vec<f32> {
        let mut v = vec![0.0; len];
        if let Some(first) = v.first_mut() {
            *first = 1.0;
        }
        v
    }

    pub fn sine(sample_rate: f32, freq: f32, amp: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| amp * (TAU * freq * i as f32 / sample_rate).sin())
            .collect()
    }

    /// White noise in [-0.5, 0.5] from a fixed seed.
    pub fn noise(len: usize, seed: u32) -> Vec<f32> {
        let mut s = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453) | 1;
        (0..len)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                s as f32 / u32::MAX as f32 - 0.5
            })
            .collect()
    }

    /// A short decaying tone burst every half second: a stand-in for
    /// plucked or drum material, with onsets and silence between them.
    pub fn bursts(sample_rate: f32, len: usize) -> Vec<f32> {
        let period = (sample_rate * 0.5) as usize;
        (0..len)
            .map(|i| {
                let t = (i % period) as f32 / sample_rate;
                (TAU * 220.0 * t).sin() * (-t * 12.0).exp() * 0.8
            })
            .collect()
    }

    /// The signals `probe` and the bounds test run by default.
    pub fn standard_set(sample_rate: f32, len: usize) -> Vec<(&'static str, Vec<f32>)> {
        vec![
            ("silence", silence(len)),
            ("impulse", impulse(len)),
            ("sine 100 Hz", sine(sample_rate, 100.0, 0.5, len)),
            ("sine 1 kHz", sine(sample_rate, 1_000.0, 0.5, len)),
            ("sine 10 kHz", sine(sample_rate, 10_000.0, 0.5, len)),
            ("noise", noise(len, 7)),
            ("bursts", bursts(sample_rate, len)),
        ]
    }
}

/// Numbers that describe a signal, for tests and for `probe`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub peak: f32,
    pub rms: f32,
    /// Mean value; far from 0 means a DC offset.
    pub dc: f32,
    pub has_non_finite: bool,
    /// Index of the first sample above -60 dBFS, if any.
    pub first_sound: Option<usize>,
    /// Index of the last sample above -60 dBFS, if any.
    pub last_sound: Option<usize>,
}

pub fn stats(x: &[f32]) -> Stats {
    const FLOOR: f32 = 0.001; // -60 dBFS
    let finite = || x.iter().copied().filter(|v| v.is_finite());
    let n = x.len().max(1) as f32;
    Stats {
        peak: finite().fold(0.0, |m, v| m.max(v.abs())),
        rms: (finite().map(|v| v * v).sum::<f32>() / n).sqrt(),
        dc: finite().sum::<f32>() / n,
        has_non_finite: x.iter().any(|v| !v.is_finite()),
        first_sound: x.iter().position(|v| v.abs() > FLOOR),
        last_sound: x.iter().rposition(|v| v.abs() > FLOOR),
    }
}

/// Linear amplitude to dBFS, with silence shown as -inf.
pub fn db(x: f32) -> f32 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f32::NEG_INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_of_a_known_signal() {
        let s = stats(&[0.0, 0.5, -1.0, 0.5]);
        assert_eq!(s.peak, 1.0);
        assert_eq!(s.dc, 0.0);
        assert_eq!(s.first_sound, Some(1));
        assert_eq!(s.last_sound, Some(3));
        assert!(!s.has_non_finite);
        assert!(stats(&[f32::NAN]).has_non_finite);
    }

    #[test]
    fn noise_is_deterministic_and_centred() {
        assert_eq!(signal::noise(100, 3), signal::noise(100, 3));
        assert!(stats(&signal::noise(48_000, 3)).dc.abs() < 0.01);
    }
}
