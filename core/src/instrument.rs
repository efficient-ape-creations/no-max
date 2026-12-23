//! Instrument DSP (MIDI notes in, audio out): a small polyphonic sine synth
//! with an attack/release envelope. Replace the sound; keep the structure
//! (fixed voice pool, sample-accurate note handling, `reset`).
//!
//! Audio-thread rules apply to everything here except `render_sequence`,
//! which is for tests and the probe.

use std::f32::consts::TAU;
use std::ops::Range;

/// How many notes can sound at once. The pool is fixed so nothing is
/// allocated while playing; the oldest note is stolen when it's full.
pub const VOICES: usize = 8;
const ATTACK_S: f32 = 0.005;
const RELEASE_S: f32 = 0.2;
/// Per-voice level, so even every voice at full velocity stays at or
/// below 0 dBFS. Raise it if your sound has its own limiting.
const HEADROOM: f32 = 1.0 / VOICES as f32;

/// A note event, already separated from the plugin framework's types.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Note {
    On { note: u8, velocity: f32 },
    Off { note: u8 },
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    held: bool,
    note: u8,
    velocity: f32,
    phase: f32,
    step: f32,
    level: f32,
    age: u64,
}

pub struct Synth {
    sample_rate: f32,
    voices: [Voice; VOICES],
    attack_step: f32,
    release_step: f32,
    clock: u64,
}

/// Equal-tempered frequency of a MIDI note (A4 = 69 = 440 Hz).
pub fn note_hz(note: u8) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

impl Synth {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            voices: [Voice::default(); VOICES],
            attack_step: 1.0 / (ATTACK_S * sample_rate),
            release_step: 1.0 / (RELEASE_S * sample_rate),
            clock: 0,
        }
    }

    /// Silence everything at once (Live: stop, jump, before export).
    pub fn reset(&mut self) {
        self.voices = [Voice::default(); VOICES];
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    pub fn handle(&mut self, event: Note) {
        match event {
            Note::On { note, velocity } if velocity > 0.0 => self.note_on(note, velocity),
            Note::On { note, .. } | Note::Off { note } => {
                for v in self
                    .voices
                    .iter_mut()
                    .filter(|v| v.active && v.held && v.note == note)
                {
                    v.held = false;
                }
            }
        }
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.clock += 1;
        // Same note again: retrigger its voice. Else a free voice, else the oldest.
        let i = self
            .voices
            .iter()
            .position(|v| v.active && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .unwrap_or_else(|| {
                let oldest = self.voices.iter().enumerate().min_by_key(|(_, v)| v.age);
                oldest.map_or(0, |(i, _)| i)
            });
        let v = &mut self.voices[i];
        let restart = !v.active || v.note != note;
        *v = Voice {
            active: true,
            held: true,
            note,
            velocity: velocity.clamp(0.0, 1.0),
            phase: if restart { 0.0 } else { v.phase },
            step: note_hz(note) / self.sample_rate,
            level: if restart { 0.0 } else { v.level },
            age: self.clock,
        };
    }

    /// Write samples `range` of every channel (overwriting what's there).
    /// `gain` is indexed like the channels. The plugin calls this between
    /// note events so each note starts on its exact sample.
    pub fn render(&mut self, channels: &mut [&mut [f32]], range: Range<usize>, gain: &[f32]) {
        let (attack, release) = (self.attack_step, self.release_step);
        for i in range {
            let mut sum = 0.0;
            for v in self.voices.iter_mut().filter(|v| v.active) {
                if v.held {
                    v.level = (v.level + attack).min(1.0);
                } else {
                    v.level -= release;
                    if v.level <= 0.0 {
                        v.active = false;
                        continue;
                    }
                }
                sum += (TAU * v.phase).sin() * v.level * v.velocity * HEADROOM;
                v.phase += v.step;
                if v.phase >= 1.0 {
                    v.phase -= 1.0;
                }
            }
            let out = sum * gain[i];
            for ch in channels.iter_mut() {
                ch[i] = out;
            }
        }
    }
}

/// Play `events` (sample position, note) into one channel of `len` samples,
/// in blocks of `block`, the way the plugin does. For tests and the probe.
pub fn render_sequence(
    synth: &mut Synth,
    events: &[(usize, Note)],
    len: usize,
    block: usize,
    gain: f32,
) -> Vec<f32> {
    let mut out = vec![0.0; len];
    let gains = vec![gain; len];
    let mut next = 0;
    let mut start = 0;
    while start < len {
        let end = (start + block).min(len);
        let mut pos = start;
        while next < events.len() && events[next].0 < end {
            let at = events[next].0.max(pos);
            synth.render(&mut [&mut out[..]], pos..at, &gains);
            synth.handle(events[next].1);
            pos = at;
            next += 1;
        }
        synth.render(&mut [&mut out[..]], pos..end, &gains);
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::stats;

    const SR: f32 = 48_000.0;

    fn on(at: usize, note: u8) -> (usize, Note) {
        (
            at,
            Note::On {
                note,
                velocity: 1.0,
            },
        )
    }

    fn off(at: usize, note: u8) -> (usize, Note) {
        (at, Note::Off { note })
    }

    /// Frequency from upward zero crossings.
    fn pitch(x: &[f32]) -> f32 {
        let ups: Vec<usize> = (1..x.len())
            .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
            .collect();
        match (ups.first(), ups.last()) {
            (Some(a), Some(b)) if ups.len() > 1 => (ups.len() - 1) as f32 * SR / (b - a) as f32,
            _ => 0.0,
        }
    }

    #[test]
    fn a_note_plays_its_pitch() {
        let out = render_sequence(&mut Synth::new(SR), &[on(0, 69)], 48_000, 256, 1.0);
        assert!(
            (pitch(&out[4_800..]) - 440.0).abs() < 1.0,
            "pitch {}",
            pitch(&out[4_800..])
        );
    }

    #[test]
    fn note_off_releases_to_silence_and_frees_the_voice() {
        let mut s = Synth::new(SR);
        let out = render_sequence(&mut s, &[on(0, 60), off(4_800, 60)], 48_000, 256, 1.0);
        let release_samples = (RELEASE_S * SR) as usize;
        let last = stats(&out).last_sound.unwrap();
        assert!(
            last <= 4_800 + release_samples,
            "still sounding at sample {last}"
        );
        assert_eq!(s.active_voices(), 0);
    }

    #[test]
    fn output_does_not_depend_on_block_size() {
        let events = [
            on(0, 60),
            on(1_000, 64),
            off(9_999, 60),
            on(10_001, 67),
            off(30_000, 64),
        ];
        let reference = render_sequence(&mut Synth::new(SR), &events, 48_000, 48_000, 1.0);
        for block in [1, 7, 64, 333, 512] {
            let out = render_sequence(&mut Synth::new(SR), &events, 48_000, block, 1.0);
            assert_eq!(out, reference, "block size {block} changed the output");
        }
    }

    #[test]
    fn reset_silences_everything() {
        let mut s = Synth::new(SR);
        render_sequence(&mut s, &[on(0, 60), on(0, 64)], 4_800, 256, 1.0);
        s.reset();
        let out = render_sequence(&mut s, &[], 4_800, 256, 1.0);
        assert_eq!(stats(&out).peak, 0.0);
        assert_eq!(s.active_voices(), 0);
    }

    #[test]
    fn a_full_pool_steals_and_stays_bounded() {
        let events: Vec<_> = (0..12).map(|i| on(i * 10, 48 + i as u8 * 3)).collect();
        let mut s = Synth::new(SR);
        let out = render_sequence(&mut s, &events, 48_000, 256, 1.0);
        assert_eq!(s.active_voices(), VOICES);
        let st = stats(&out);
        assert!(!st.has_non_finite);
        assert!(
            st.peak <= VOICES as f32 * HEADROOM + 1e-3,
            "peak {}",
            st.peak
        );
    }
}
