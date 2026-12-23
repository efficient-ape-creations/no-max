# Spec: Blank Device

This file describes what the plugin should do and records the decisions
made along the way. Write it before the DSP, with the human, and keep it
current. The sections below are filled in for the template's effect (a
pass-through with a gain knob) as an example; replace them for your plugin.

## Kind

`effect` (audio in, audio out). Other kinds: `instrument` (MIDI in, audio
out), `midi` (MIDI in, MIDI out).

## In one line

A stereo or mono audio effect that passes sound through with adjustable
gain.

## For the musician

- Where it goes in Live: any audio track, return or the main track, as an
  audio effect.
- What they do with it: turn Gain up or down.
- What they should hear: the same sound, louder or quieter, with no clicks
  while the knob moves.

## Parameters

| Name | ID (permanent) | Range | Default | Unit | What it does |
|---|---|---|---|---|---|
| Gain | `gain` | -60 to +12 | 0 | dB | Output level, smoothed over 20 ms |

## Targets (how we know it works)

Each target should be checkable by a test or by `cargo xtask probe`.

| Target | Checked by |
|---|---|
| At 0 dB, output equals input | `cargo xtask probe` (change column +0.0) |
| At -6 dB, every signal drops by 6.0 dB | `cargo xtask probe --gain-db -6` |
| No latency, no tail | probe latency and tail columns are 0 |
| Same output at any block size | `output_does_not_depend_on_block_size` |
| No NaN or blow-up on loud input | `output_stays_finite_and_bounded` |

## Limits

- CPU: trivial.
- Latency: none.
- Not in scope: anything other than gain (it's a template).
- The template's instrument (8-voice sine synth, Gain) and MIDI effect
  (Transpose, -24 to +24 semitones) are minimal in the same way; their
  targets are in their tests and probes.

## Open questions

None.

## Decision log

Newest first. One line each: date, decision, why, who decided.

- 2026-12-20: Added instrument and MIDI kinds alongside the effect;
  `rename --kind` keeps one. The effect keeps its original class ID so
  existing Live sets still find it. (project owner, with Claude)
- 2026-12-20: Named the project NO-Max. (project owner)
- 2026-12-20: Template made public under GPLv3, because nih-plug's VST3
  bindings are GPLv3. (project owner)
- 2026-12-20: Added `cargo xtask check`, `probe` and `rename` so AI agents
  get one pass/fail command, numbers instead of ears, and real random
  class IDs. (project owner, with Claude)
