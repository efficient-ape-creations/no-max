//! Probe for the audio effect: standard test signals or a WAV recording
//! through `effect::AudioSide`, one row of numbers each.

use super::{fmt_db, Flags};
use crate::effect::{process_in_blocks, AudioSide};
use crate::testing::{db, signal, stats};
use crate::wav;
use std::path::PathBuf;

/// This kind's entry in the probe tool.
pub const PROBE: super::Probe = ("effect", run, USAGE);

const USAGE: &str = "\
effect options:
  --in FILE.wav       run a recording instead of the standard signals
  --out FILE.wav      with --in: write the processed result
  --write-dir DIR     with the standard signals: write each result as a WAV
  --gain-db N         the Gain parameter (default 0)
  --sr N              sample rate for the standard signals (default 48000)
  --block N           block size (default 256)";

struct Options {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    write_dir: Option<PathBuf>,
    gain_db: f32,
    sample_rate: f32,
    block: usize,
}

/// Prints the table. Ok(true) means a problem was found (NaN/infinity).
pub fn run(args: &[String]) -> Result<bool, String> {
    let f = Flags::parse(
        args,
        &[
            "--in",
            "--out",
            "--write-dir",
            "--gain-db",
            "--sr",
            "--block",
        ],
    )?;
    let o = Options {
        input: f.path("--in"),
        output: f.path("--out"),
        write_dir: f.path("--write-dir"),
        gain_db: f.num("--gain-db", 0.0)?,
        sample_rate: f.num("--sr", 48_000.0)?,
        block: f.num("--block", 256.0)?.max(1.0) as usize,
    };
    let gain = 10f32.powf(o.gain_db / 20.0);

    // Each case: name, sample rate, input channels.
    let cases: Vec<(String, f32, Vec<Vec<f32>>)> = match &o.input {
        Some(path) => match wav::read(path) {
            Ok(w) => vec![(path.display().to_string(), w.sample_rate as f32, w.channels)],
            Err(e) => {
                return Err(format!("can't read {}: {e}", path.display()));
            }
        },
        None => signal::standard_set(o.sample_rate, o.sample_rate as usize)
            .into_iter()
            .map(|(name, x)| (name.to_string(), o.sample_rate, vec![x]))
            .collect(),
    };

    println!(
        "gain {:+.1} dB, block {}, {} Hz (standard signals: 1 s each, then 2 s of silence)",
        o.gain_db, o.block, o.sample_rate
    );
    println!(
        "{:<14} {:>7} {:>7} {:>7} {:>7} {:>8} {:>9} {:>9}  finite",
        "signal", "in pk", "out pk", "out rms", "change", "dc", "latency", "tail"
    );
    println!(
        "{:<14} {:>7} {:>7} {:>7} {:>7} {:>8} {:>9} {:>9}",
        "", "dBFS", "dBFS", "dBFS", "dB", "", "samples", "ms"
    );

    let mut problem = false; // NaN or infinity anywhere
    for (name, sr, input) in cases {
        let len = input.first().map_or(0, |c| c.len());
        let tail_len = (sr * 2.0) as usize;
        let mut outs = Vec::new();
        for ch in &input {
            // One mono instance per channel, padded with silence to show the tail.
            let mut padded = ch.clone();
            padded.resize(len + tail_len, 0.0);
            let mut audio = AudioSide::new(sr, 1);
            outs.push(process_in_blocks(&mut audio, &padded, 1, o.block, gain).remove(0));
        }
        let in_s = stats(&input.concat());
        // Level columns compare the same stretch of time as the input; the
        // silence after it only counts for the tail and the NaN check.
        let out_signal: Vec<f32> = outs.iter().flat_map(|c| c[..len].iter().copied()).collect();
        let mut out_s = stats(&out_signal);
        out_s.has_non_finite = stats(&outs.concat()).has_non_finite;
        let latency = match (in_s.first_sound, stats(&outs[0]).first_sound) {
            (Some(a), Some(b)) => format!("{}", b as i64 - a as i64),
            _ => "-".to_string(),
        };
        let tail_ms = stats(&outs[0])
            .last_sound
            .filter(|&l| l >= len)
            .map_or("0".to_string(), |l| {
                format!("{:.0}", (l + 1 - len) as f32 * 1000.0 / sr)
            });
        let change = if in_s.rms > 0.0 && out_s.rms > 0.0 {
            format!("{:+7.1}", db(out_s.rms) - db(in_s.rms))
        } else {
            "      -".to_string()
        };
        let finite = if out_s.has_non_finite { "NO" } else { "yes" };
        problem |= out_s.has_non_finite;
        let short: String = name
            .chars()
            .rev()
            .take(14)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        println!(
            "{:<14} {} {} {} {} {:>8.4} {:>9} {:>9}  {}",
            short,
            fmt_db(in_s.peak),
            fmt_db(out_s.peak),
            fmt_db(out_s.rms),
            change,
            out_s.dc,
            latency,
            tail_ms,
            finite
        );

        let target = match (&o.input, &o.output, &o.write_dir) {
            (Some(_), Some(out), _) => Some(out.clone()),
            (None, _, Some(dir)) => Some(dir.join(format!("{}.wav", name.replace(' ', "_")))),
            _ => None,
        };
        if let Some(path) = target {
            match wav::write(&path, sr as u32, &outs) {
                Ok(()) => println!("{:<14} wrote {}", "", path.display()),
                Err(e) => return Err(format!("can't write {}: {e}", path.display())),
            }
        }
    }

    Ok(problem)
}
