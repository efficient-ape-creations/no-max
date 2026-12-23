//! MIDI effect logic (MIDI in, MIDI out): transposes notes. Replace the
//! transformation; keep the bookkeeping that remembers what each held note
//! was turned into, so its note-off always matches even if the setting
//! changed in between. A note-off that doesn't match leaves a note hanging
//! in whatever instrument is listening.
//!
//! Audio-thread rules apply: fixed-size tables, no allocation.

const NOT_HELD: u8 = u8::MAX;

/// What to send for one incoming note-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NoteOnResult {
    /// The same key was still held: release what it produced earlier first.
    pub release_first: Option<u8>,
    /// The note to play, or `None` if the result falls outside 0..=127.
    pub play: Option<u8>,
}

/// Remembers, per MIDI channel and incoming note, which note was sent.
pub struct Transposer {
    sent: [[u8; 128]; 16],
}

impl Default for Transposer {
    fn default() -> Self {
        Self {
            sent: [[NOT_HELD; 128]; 16],
        }
    }
}

impl Transposer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn note_on(&mut self, channel: u8, note: u8, semitones: i32) -> NoteOnResult {
        let (c, n) = ((channel & 15) as usize, (note & 127) as usize);
        let previous = self.sent[c][n];
        let out = note as i32 + semitones;
        let play = (0..=127).contains(&out).then_some(out as u8);
        self.sent[c][n] = play.unwrap_or(NOT_HELD);
        NoteOnResult {
            release_first: (previous != NOT_HELD).then_some(previous),
            play,
        }
    }

    /// The note to release for this note-off, if one was sent.
    pub fn note_off(&mut self, channel: u8, note: u8) -> Option<u8> {
        let slot = &mut self.sent[(channel & 15) as usize][(note & 127) as usize];
        let out = *slot;
        *slot = NOT_HELD;
        (out != NOT_HELD).then_some(out)
    }

    /// Call `emit(channel, note)` for every note still sounding, and forget
    /// them. Used after Live stops or jumps, so nothing hangs.
    pub fn release_all(&mut self, mut emit: impl FnMut(u8, u8)) {
        for (c, row) in self.sent.iter_mut().enumerate() {
            for slot in row.iter_mut().filter(|s| **s != NOT_HELD) {
                emit(c as u8, *slot);
                *slot = NOT_HELD;
            }
        }
    }

    pub fn held_count(&self) -> usize {
        self.sent
            .iter()
            .flatten()
            .filter(|s| **s != NOT_HELD)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_semitones_passes_notes_through() {
        let mut t = Transposer::new();
        assert_eq!(t.note_on(0, 60, 0).play, Some(60));
        assert_eq!(t.note_off(0, 60), Some(60));
        assert_eq!(t.held_count(), 0);
    }

    #[test]
    fn note_off_matches_note_on_even_if_the_setting_changed() {
        let mut t = Transposer::new();
        assert_eq!(t.note_on(0, 60, 7).play, Some(67));
        // The knob moved to -5 while the key was held; the release must still be 67.
        let _ = t.note_on(0, 62, -5);
        assert_eq!(t.note_off(0, 60), Some(67));
        assert_eq!(t.note_off(0, 62), Some(57));
    }

    #[test]
    fn out_of_range_notes_are_dropped_cleanly() {
        let mut t = Transposer::new();
        assert_eq!(t.note_on(0, 120, 12).play, None);
        assert_eq!(t.note_off(0, 120), None);
        assert_eq!(t.note_on(0, 3, -12).play, None);
    }

    #[test]
    fn channels_are_kept_apart() {
        let mut t = Transposer::new();
        let _ = t.note_on(0, 60, 1);
        let _ = t.note_on(1, 60, 2);
        assert_eq!(t.note_off(1, 60), Some(62));
        assert_eq!(t.note_off(0, 60), Some(61));
    }

    #[test]
    fn a_repeated_key_releases_its_old_note_first() {
        let mut t = Transposer::new();
        let _ = t.note_on(0, 60, 0);
        let r = t.note_on(0, 60, 12);
        assert_eq!(
            r,
            NoteOnResult {
                release_first: Some(60),
                play: Some(72)
            }
        );
    }

    #[test]
    fn release_all_leaves_nothing_hanging() {
        let mut t = Transposer::new();
        let _ = t.note_on(0, 60, 0);
        let _ = t.note_on(9, 36, 2);
        let mut released = Vec::new();
        t.release_all(|c, n| released.push((c, n)));
        released.sort();
        assert_eq!(released, vec![(0, 60), (9, 38)]);
        assert_eq!(t.held_count(), 0);
    }
}
