//! Probe for the MIDI effect: plays standard note sequences through
//! `midi::Transposer` and checks what comes out, including hanging notes.

use super::Flags;
use crate::midi::Transposer;

/// This kind's entry in the probe tool.
pub const PROBE: super::Probe = ("midi", run, USAGE);

const USAGE: &str = "\
midi options:
  --transpose N       the Transpose parameter in semitones (default 0)";

#[derive(Clone, Copy)]
enum Ev {
    On(u8, u8),
    Off(u8, u8),
    /// The Transpose knob moves while notes are held.
    Knob(i32),
    /// Live stops: the plugin releases everything still sounding.
    Stop,
}

/// Prints the table. Ok(true) means a problem was found (a hanging note).
pub fn run(args: &[String]) -> Result<bool, String> {
    let f = Flags::parse(args, &["--transpose"])?;
    let semis = f.num("--transpose", 0.0)? as i32;
    use Ev::*;
    let cases: Vec<(&str, Vec<Ev>)> = vec![
        ("one note", vec![On(0, 60), Off(0, 60)]),
        (
            "chord",
            vec![
                On(0, 60),
                On(0, 64),
                On(0, 67),
                Off(0, 64),
                Off(0, 60),
                Off(0, 67),
            ],
        ),
        (
            "knob moves",
            vec![
                On(0, 60),
                Knob(semis + 5),
                On(0, 62),
                Off(0, 60),
                Off(0, 62),
            ],
        ),
        (
            "edges 0/127",
            vec![On(0, 0), On(0, 127), Off(0, 0), Off(0, 127)],
        ),
        (
            "two channels",
            vec![On(0, 60), On(9, 36), Off(9, 36), Off(0, 60)],
        ),
        ("stop held", vec![On(0, 60), On(0, 64), Stop]),
    ];

    println!("transpose {semis:+} semitones");
    println!(
        "{:<14} {:>6} {:>6} {:>7} {:>8}  first notes out",
        "sequence", "in", "out", "dropped", "hanging"
    );
    let mut problem = false;
    for (name, events) in cases {
        let mut t = Transposer::new();
        let mut knob = semis;
        let (mut n_in, mut n_out, mut dropped) = (0, 0, 0);
        let mut sounding: Vec<(u8, u8)> = Vec::new();
        let mut shown: Vec<String> = Vec::new();
        for e in events {
            match e {
                On(c, n) => {
                    n_in += 1;
                    let r = t.note_on(c, n, knob);
                    if let Some(old) = r.release_first {
                        sounding.retain(|&s| s != (c, old));
                    }
                    match r.play {
                        Some(o) => {
                            n_out += 1;
                            sounding.push((c, o));
                            shown.push(format!("{n}->{o}"));
                        }
                        None => dropped += 1,
                    }
                }
                Off(c, n) => {
                    n_in += 1;
                    if let Some(o) = t.note_off(c, n) {
                        n_out += 1;
                        sounding.retain(|&s| s != (c, o));
                    }
                }
                Knob(v) => knob = v,
                Stop => t.release_all(|c, o| sounding.retain(|&s| s != (c, o))),
            }
        }
        let hanging = sounding.len();
        problem |= hanging > 0;
        shown.truncate(4);
        println!(
            "{:<14} {:>6} {:>6} {:>7} {:>8}  {}",
            name,
            n_in,
            n_out,
            dropped,
            hanging,
            shown.join(" ")
        );
    }
    if problem {
        println!("(a hanging note means some instrument would keep playing it)");
    }
    Ok(problem)
}
