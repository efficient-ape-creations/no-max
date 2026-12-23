# Agent guide

You are working on an Ableton Live plugin (VST3, Windows) written in Rust
with nih-plug, made from the NO-Max template. This file tells you how the
project is organised and how to work in it. Read it fully at the start of
every session.

## Start of every session

1. Read `SPEC.md`: what this plugin is meant to do, its parameters, and the
   decisions already made. Don't reopen a decision in its log without
   asking the human.
2. Run `cargo xtask check`. It prints one OK/WARN/FAIL line per check. If
   something already fails, say so before changing anything.
3. If the names check says "still the template" and the human wants a new
   plugin, start with "Making a new plugin" below.

## Kinds of plugin

The template holds three blank plugins, one per kind. After
`cargo xtask rename`, a project holds exactly one.

| Kind | In → out | Template plugin | Core module | Probe measures |
|---|---|---|---|---|
| `effect` | audio → audio | Blank Device (Gain) | `core/src/effect.rs`: `ChannelState`, `AudioSide` | levels, gain change, DC, latency, tail, NaN |
| `instrument` | MIDI → audio | Blank Instrument (8-voice sine, Gain) | `core/src/instrument.rs`: `Synth`, `Note` | level, pitch, release time, voices, NaN |
| `midi` | MIDI → MIDI | Blank MIDI (Transpose) | `core/src/midi.rs`: `Transposer` | notes in/out, dropped, hanging notes |

In the template, lines ending in `// kind: <kind>` hook each kind in;
`rename` keeps the chosen kind's lines and deletes the rest. Don't add or
edit those tags by hand.

## Where things are

| Path | What it holds | Notes |
|---|---|---|
| `SPEC.md` | What the plugin does, parameters, acceptance numbers, decision log | Update it when a decision is made |
| `core/src/<kind>.rs` | The DSP or MIDI logic, with its tests | Most of your work goes here |
| `core/src/testing.rs` | Test signals (`signal::*`), `stats`, `db` | Use these in tests |
| `core/src/wav.rs` | WAV read/write for the probe | Not for the audio thread |
| `core/src/probe/<kind>.rs` | The kind's `cargo xtask probe` table | Add a flag per new parameter |
| `plugin/src/<kind>.rs` | nih-plug wrapper: parameters, editor (egui), `process` calls the core | Keep it thin: no DSP here |
| `plugin/src/lib.rs` | Which plugin(s) the bundle exports | |
| `xtask/src/main.rs` | `check`, `build`, `probe`, `rename` | Change only to improve the tooling |
| `bundler.toml` | The bundle's display name | Set by `rename` |
| `setup.cmd` | Installs Git, C++ build tools and Rust, then runs the check | For the human |
| `install.cmd` | Copies built plugins into the system VST3 folder (asks for admin) | The human runs it, with Live closed |
| `THIRD_PARTY.md` | Every shipped dependency and its licence | Update when dependencies change |
| `rust-toolchain.toml`, `Cargo.lock` | Pinned toolchain (1.86) and dependency versions | Don't change casually |
| `.github/workflows/check.yml` | Runs `cargo xtask check` on every push and pull request | |

## Commands (these exist; don't invent others)

| What | Command |
|---|---|
| Everything (format, clippy, tests, probe, bundle, names) | `cargo xtask check` |
| Format the code | `cargo fmt --all` |
| Tests only | `cargo test --workspace --release` |
| Measure | `cargo xtask probe` (in the template: `--kind <kind>` to pick one; `--help` for options) |
| Effect: measure a recording, write the result | `cargo xtask probe --in in.wav --out target/probe/out.wav` |
| Write the results as WAVs (effect, instrument) | `cargo xtask probe --write-dir target/probe` |
| Build the plugin | `cargo xtask build` (output: `target\bundled\<Name>.vst3`) |
| Start a new plugin | `cargo xtask rename "Plugin Name" --kind effect\|instrument\|midi --vendor "Vendor"` |

`check` must end with `0 FAIL` before you say anything is done. A WARN is
information, not a failure.

## Making a new plugin

1. Agree the kind with the human (table above). The human copies the
   template into a new folder. There, run
   `cargo xtask rename "Plugin Name" --kind <kind> --vendor "Vendor"`. It
   renames the crates, types and bundle, removes the other kinds, and
   writes a random VST3 class ID. Don't rename by hand or invent class IDs.
2. Write `SPEC.md` with the human: what it does for a musician, the
   parameters, and numbers that say it works. Ask about anything unclear
   before writing code.
3. Build the logic in `core/src/<kind>.rs` with tests. Prefer tests that
   measure (level, pitch, timing, note counts) over exact-sample
   comparisons. Keep the template's safety-net tests passing.
4. Run `cargo xtask probe` and report the numbers to the human, compared
   with SPEC.md's targets. For anything that depends on how it sounds,
   write WAVs (`--write-dir target/probe`) and ask the human to listen,
   saying exactly what to listen for.
5. Only then wire parameters and the editor in `plugin/src/<kind>.rs`.
6. `cargo xtask check`, then `cargo xtask build`. Ask the human to close
   Live and run `install.cmd`, then try it. Give them a short checklist:
   which track, what to play, what they should hear, which knobs to move.
7. Rewrite `README.md` for the plugin (what it does, how to use it in
   Live). Keep the compatibility and licence sections.

## What you can't do, and what to do instead

- **You can't hear.** Use probe numbers and tests for everything
  measurable. For the rest, give the human WAVs and a specific question
  ("does the 1 kHz file click at 0.5 s?"), not "how does it sound?".
- **You can't run Live.** The human installs and tries the plugin. Live's
  log is `%APPDATA%\Ableton\Live <version>\Preferences\Log.txt`; ask the
  human for the lines about the plugin if it doesn't load.
- **You can't see the editor.** Describe the layout you built and ask for a
  screenshot if the look matters.

## Audio-thread rules (`process`, `reset`, and everything they call)

- No allocation (`Vec::push` past capacity, `vec!`, `String`, `Box::new`,
  `format!`), no locks, no file or network I/O, no logging, no panics on
  bad input. Allocate in `initialize` (or a constructor it calls).
- Debug builds abort with a message if `process` allocates
  (`assert_process_allocs`). Build without `--release` now and then
  (`cargo xtask bundle <crate name>`) and have the human load it in Live.
- Effects: per-channel state lives in `ChannelState`; never share DSP
  state between channels.
- Anything with memory must be cleared in `reset`, in place. Tests check
  that a reset instance matches a fresh one (effect) or goes silent
  (instrument).
- Output must not depend on block size; each kind has a test for it.
- Instruments: handle each note on its exact sample (render up to the
  event, apply it, carry on), as `plugin/src/instrument.rs` does.
- MIDI effects: remember what every held note was turned into, so its
  note-off matches even if a knob moved. `reset` can't send MIDI; set a
  flag and release held notes at the start of the next `process`.
- Slow work (analysis, files, models) goes to a worker thread, connected to
  the audio thread by lock-free ring buffers of fixed-size messages (for
  example the `rtrb` crate; adding it needs the human's OK, see below).

## Facts about Ableton Live that matter here

- Every edition from Live 10.1 on (Lite, Intro, Standard, Suite) loads
  VST3 plugins. Max for Live is what the cheaper editions lack; these
  plugins don't need it. Windows only; no Mac builds.
- Live may call `initialize` again when the sample rate (44.1 to 192 kHz)
  or buffer size changes, and calls `reset` on stop, start, jumps and
  before export. Block sizes vary from call to call.
- Live finds new plugins when it starts. A plugin can't be replaced while
  Live is running (the DLL is locked).
- **Things that must never change after a release:** the VST3 class ID
  (saved sets lose the plugin) and each parameter's `#[id = "..."]` (saved
  automation and settings break). New parameters get new IDs; removed ones
  are retired, never reused.
- If the DSP adds latency (lookahead, FFT), report it with
  `context.set_latency_samples(n)` so Live can compensate.
- Live has no slot for third-party MIDI effects. A `midi` plugin loads like
  an instrument on a MIDI track; a second MIDI track with an instrument
  sets "MIDI From" to the first track (choosing the plugin in the menu
  below it) and Monitor to "In". Walk the human through this.
- Sidechain: add an `aux_input_ports` entry to the audio layout; Live shows
  it as a sidechain input. Confirm routing with the human in Live.

## Recipe: add a parameter

1. `plugin/src/<kind>.rs`: a field in the params struct with a new,
   permanent `#[id]`, a range, a default, a smoother for anything audible,
   a unit.
2. `core/`: take the value as a per-sample slice (like `gain`) or a plain
   value per block or per event, never by reading plugin types.
3. `core/src/probe/<kind>.rs`: a `--<name>` flag.
4. A test for what the parameter does, and an entry in SPEC.md's table.

## Dependencies

Ask the human before adding a crate. A new crate must build with Rust 1.86
(the pinned toolchain), have a GPLv3-compatible licence (MIT, Apache-2.0,
BSD, ISC, Zlib, MPL-2.0 and GPL are fine), and be added to
`THIRD_PARTY.md`. Never change the nih-plug git dependency or bump the
toolchain unless the human asks; `Cargo.lock` is known to build.

## Done means

- `cargo xtask check` ends with `0 FAIL`, and you show that output.
- New logic has tests, and SPEC.md's targets are met or the gap is reported.
- You say whether it was tried in Live. "Builds" is not "works".
- SPEC.md's decision log has any decision made in the session.

## Don't

- Don't put DSP in `plugin/`, or plugin types in `core/`.
- Don't hand-edit names, kind tags or the class ID; use `cargo xtask rename`.
- Don't remove or weaken the template's tests to make a change pass.
- Don't write personal paths, names or tokens into files that get shared.
