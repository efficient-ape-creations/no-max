//! Probe for the instrument: plays standard note sequences through
//! `instrument::Synth` and measures level, pitch, release and voices.

use super::{fmt_db, Flags};
use crate::instrument::{note_hz, render_sequence, Note, Synth, VOICES};
use crate::testing::stats;
use crate::wav;

/// This kind's entry in the probe tool.
pub const PROBE: super::Probe = ("instrument", run, USAGE);

const USAGE: &str = "\
instrument options:
  --gain-db N         the Gain parameter (default 0)
  --write-dir DIR     write each sequence's result as a WAV
  --sr N              sample rate (default 48000)
  --block N           block size (default 256)";

/// name, events, a single note whose pitch to check, time of the last note-off.
type Case = (&'static str, Vec<(usize, Note)>, Option<u8>, Option<f32>);

fn on(at: f32, sr: f32, note: u8) -> (usize, Note) {
    (
        (at * sr) as usize,
        Note::On {
            note,
            velocity: 1.0,
        },
    )
}

fn off(at: f32, sr: f32, note: u8) -> (usize, Note) {
    ((at * sr) as usize, Note::Off { note })
}

/// Frequency from upward zero crossings (meaningful for single notes).
fn pitch(x: &[f32], sr: f32) -> f32 {
    let ups: Vec<usize> = (1..x.len())
        .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
        .collect();
    match (ups.first(), ups.last()) {
        (Some(a), Some(b)) if ups.len() > 1 => (ups.len() - 1) as f32 * sr / (b - a) as f32,
        _ => 0.0,
    }
}

/// Prints the table. Ok(true) means a problem was found.
pub fn run(args: &[String]) -> Result<bool, String> {
    let f = Flags::parse(args, &["--gain-db", "--write-dir", "--sr", "--block"])?;
    let sr = f.num("--sr", 48_000.0)?;
    let block = f.num("--block", 256.0)?.max(1.0) as usize;
    let gain_db = f.num("--gain-db", 0.0)?;
    let gain = 10f32.powf(gain_db / 20.0);
    let len = (sr * 3.0) as usize;

    let chord: Vec<_> = [60, 64, 67]
        .iter()
        .map(|&n| on(0.0, sr, n))
        .chain([60, 64, 67].iter().map(|&n| off(1.0, sr, n)))
        .collect();
    let repeats: Vec<_> = (0..16)
        .flat_map(|i| {
            let t = i as f32 * 0.125;
            [on(t, sr, 72), off(t + 0.06, sr, 72)]
        })
        .collect();
    let steal: Vec<_> = (0..VOICES as u8 + 4)
        .map(|i| on(i as f32 * 0.01, sr, 48 + i * 2))
        .collect();
    let cases: Vec<Case> = vec![
        (
            "A4 1 s",
            vec![on(0.0, sr, 69), off(1.0, sr, 69)],
            Some(69),
            Some(1.0),
        ),
        ("C major", chord, None, Some(1.0)),
        ("16th repeats", repeats, None, Some(1.935)),
        ("12 notes held", steal, None, None),
    ];

    println!("gain {gain_db:+.1} dB, block {block}, {sr} Hz, 3 s per sequence");
    println!(
        "{:<14} {:>7} {:>7} {:>9} {:>9} {:>9} {:>7}  finite",
        "sequence", "peak", "rms", "pitch", "expected", "release", "voices"
    );
    println!(
        "{:<14} {:>7} {:>7} {:>9} {:>9} {:>9} {:>7}",
        "", "dBFS", "dBFS", "Hz", "Hz", "ms", "at end"
    );

    let mut problem = false;
    for (name, events, note, last_off) in cases {
        let mut synth = Synth::new(sr);
        let out = render_sequence(&mut synth, &events, len, block, gain);
        let s = stats(&out);
        let (measured, expected) = match note {
            Some(n) => (
                format!("{:.1}", pitch(&out[(sr * 0.1) as usize..sr as usize], sr)),
                format!("{:.1}", note_hz(n)),
            ),
            None => ("-".into(), "-".into()),
        };
        let release = match (last_off, s.last_sound) {
            (Some(t), Some(l)) => format!("{:.0}", (l as f32 / sr - t).max(0.0) * 1000.0),
            (Some(_), None) => "0".into(),
            _ => "-".into(),
        };
        problem |= s.has_non_finite || s.peak > 1.0;
        println!(
            "{:<14} {} {} {:>9} {:>9} {:>9} {:>7}  {}",
            name,
            fmt_db(s.peak),
            fmt_db(s.rms),
            measured,
            expected,
            release,
            synth.active_voices(),
            if s.has_non_finite { "NO" } else { "yes" }
        );
        if let Some(dir) = f.path("--write-dir") {
            let path = dir.join(format!("{}.wav", name.replace(' ', "_")));
            wav::write(&path, sr as u32, &[out])
                .map_err(|e| format!("can't write {}: {e}", path.display()))?;
            println!("{:<14} wrote {}", "", path.display());
        }
    }
    if problem {
        println!("(a peak above 0 dBFS or a NaN counts as a problem)");
    }
    Ok(problem)
}
