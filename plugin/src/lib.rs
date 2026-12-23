//! The VST3 plugins in this bundle. The template has one of each kind;
//! `cargo xtask rename --kind <kind>` keeps one and deletes the others.
//! Each module is a thin wrapper: parameters, the editor, and calls into
//! the core crate, where the DSP lives.

mod effect; // kind: effect
mod instrument; // kind: instrument
mod midi; // kind: midi

nih_plug::nih_export_vst3!(
    effect::BlankDevice,
    instrument::BlankInstrument,
    midi::BlankMidi
);
