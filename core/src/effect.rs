//! Audio effect DSP (audio in, audio out). No plugin-framework or host
//! types, so it can be tested with `cargo test` and measured with
//! `cargo xtask probe` without a DAW.
//!
//! Audio-thread rules for everything called from `process` and `reset`:
//! no allocation, no locks, no file or network I/O, no logging. Allocate in
//! `AudioSide::new` (the plugin calls it from `initialize`, which knows the
//! sample rate and the largest block size).

/// Per-channel DSP state. Anything with memory (filter history, delay
/// lines, envelopes) lives here, so left and right never share state.
#[derive(Default, Clone)]
pub struct ChannelState {}

impl ChannelState {
    /// Forget all history (filter memory, delay contents, envelopes) so no
    /// old tail plays after Live stops, jumps or starts an export. Runs on
    /// the audio thread: clear in place (e.g. `buf.fill(0.0)`), never
    /// replace a buffer with a new one.
    pub fn reset(&mut self) {}

    /// One sample. Pass-through placeholder: replace with your DSP.
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        x
    }
}

/// Everything the audio thread owns. The plugin holds one of these.
pub struct AudioSide {
    sample_rate: f32,
    channels: Vec<ChannelState>,
}

impl AudioSide {
    /// Allocates. Call from `initialize`, never from `process`.
    pub fn new(sample_rate: f32, num_channels: usize) -> Self {
        Self {
            sample_rate,
            channels: vec![ChannelState::default(); num_channels],
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Clear every channel's history. Called from the plugin's `reset`.
    pub fn reset(&mut self) {
        for c in &mut self.channels {
            c.reset();
        }
    }

    /// One block, channel by channel. `gain` holds one (smoothed) value per
    /// sample and is at least as long as the block.
    pub fn process(&mut self, channels: &mut [&mut [f32]], gain: &[f32]) {
        for (state, samples) in self.channels.iter_mut().zip(channels.iter_mut()) {
            for (x, g) in samples.iter_mut().zip(gain) {
                *x = state.process(*x) * g;
            }
        }
    }
}

/// Run `input` through `audio` on `channels` identical channels, in blocks
/// of `block` samples with a constant gain. Returns one Vec per channel.
pub fn process_in_blocks(
    audio: &mut AudioSide,
    input: &[f32],
    channels: usize,
    block: usize,
    gain: f32,
) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = (0..channels).map(|_| input.to_vec()).collect();
    let gains = vec![gain; block];
    let mut start = 0;
    while start < input.len() {
        let end = (start + block).min(input.len());
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|c| &mut c[start..end]).collect();
        audio.process(&mut slices, &gains[..end - start]);
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{signal, stats};

    const SR: f32 = 48_000.0;

    #[test]
    fn applies_gain_per_sample_to_every_channel() {
        let mut audio = AudioSide::new(SR, 2);
        let mut l = [0.5f32; 4];
        let mut r = [-0.25f32; 4];
        let gain = [1.0, 0.5, 0.0, 2.0];
        audio.process(&mut [&mut l[..], &mut r[..]], &gain);
        assert_eq!(l, [0.5, 0.25, 0.0, 1.0]);
        assert_eq!(r, [-0.25, -0.125, 0.0, -0.5]);
    }

    // The tests below are the template's safety net. Keep them passing as
    // the DSP grows; they catch the bugs that are hardest to hear.

    #[test]
    fn reset_then_process_matches_a_fresh_instance() {
        // Catches a `reset` that forgets some of the state's memory.
        let input = signal::noise(4_096, 1);
        let run = |a: &mut AudioSide| process_in_blocks(a, &input, 2, 256, 1.0);
        let mut used = AudioSide::new(SR, 2);
        run(&mut used);
        used.reset();
        assert_eq!(run(&mut used), run(&mut AudioSide::new(SR, 2)));
    }

    #[test]
    fn output_does_not_depend_on_block_size() {
        // Live's block size changes with the buffer setting and during
        // automation; the sound must not. Catches state kept per block
        // instead of per sample.
        let input = signal::noise(4_096, 2);
        let reference = process_in_blocks(&mut AudioSide::new(SR, 2), &input, 2, 4_096, 1.0);
        for block in [1, 7, 64, 333, 512] {
            let out = process_in_blocks(&mut AudioSide::new(SR, 2), &input, 2, block, 1.0);
            assert_eq!(out, reference, "block size {block} changed the output");
        }
    }

    #[test]
    fn output_stays_finite_and_bounded() {
        // A NaN or a blow-up can silence a whole Live set. Loud input, all
        // standard signals.
        for (name, input) in signal::standard_set(SR, 48_000) {
            let loud: Vec<f32> = input.iter().map(|x| x * 4.0).collect();
            let out = process_in_blocks(&mut AudioSide::new(SR, 2), &loud, 2, 256, 1.0);
            for ch in &out {
                let s = stats(ch);
                assert!(!s.has_non_finite, "{name}: NaN or infinity in the output");
                assert!(
                    s.peak < 100.0,
                    "{name}: output peak {} looks like a blow-up",
                    s.peak
                );
            }
        }
    }

    #[test]
    fn mono_input_leaves_the_second_state_unused() {
        let mut audio = AudioSide::new(44_100.0, 2);
        let mut m = [1.0f32; 3];
        audio.process(&mut [&mut m[..]], &[1.0; 3]);
        assert_eq!(m, [1.0; 3]);
    }
}
