//! probe: measure what the DSP does, without a DAW.
//!
//! Run it with `cargo xtask probe [--kind <kind>] [options]`. With one kind
//! in the project (after `cargo xtask rename`), `--kind` isn't needed.
//! Without options, every kind runs its standard tests. Exit code 1 if any
//! probe found a problem, 2 for bad options.

use blank_device_core::probe::{self, Probe};
use std::process::ExitCode;

const KINDS: &[Probe] = &[
    probe::effect::PROBE,     // kind: effect
    probe::instrument::PROBE, // kind: instrument
    probe::midi::PROBE,       // kind: midi
];

fn usage() {
    eprintln!(
        "usage: probe [--kind {}] [options]",
        KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join("|")
    );
    for k in KINDS {
        eprintln!("{}", k.2);
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        usage();
        return ExitCode::SUCCESS;
    }
    let mut chosen: Vec<&Probe> = KINDS.iter().collect();
    if let Some(i) = args.iter().position(|a| a == "--kind") {
        let Some(name) = args.get(i + 1).cloned() else {
            usage();
            return ExitCode::from(2);
        };
        args.drain(i..i + 2);
        chosen.retain(|k| k.0 == name);
        if chosen.is_empty() {
            eprintln!("probe: no kind '{name}' in this project");
            usage();
            return ExitCode::from(2);
        }
    }
    if chosen.len() > 1 && !args.is_empty() {
        eprintln!("probe: options need --kind, because this project has several kinds");
        usage();
        return ExitCode::from(2);
    }

    let mut problem = false;
    for (i, (name, run, _)) in chosen.iter().enumerate() {
        if chosen.len() > 1 {
            if i > 0 {
                println!();
            }
            println!("== {name} ==");
        }
        match run(&args) {
            Ok(p) => problem |= p,
            Err(e) => {
                if !e.is_empty() {
                    eprintln!("probe: {e}");
                }
                usage();
                return ExitCode::from(2);
            }
        }
    }
    if problem {
        println!("PROBLEM: see the rows above");
        ExitCode::from(1)
    } else {
        println!("OK");
        ExitCode::SUCCESS
    }
}
