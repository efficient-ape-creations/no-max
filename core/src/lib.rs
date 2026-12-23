//! The plugin's sound: all DSP, with no plugin-framework or host types, so
//! it can be tested with `cargo test` and measured with `cargo xtask probe`
//! without a DAW.
//!
//! The template carries one module per kind of plugin. `cargo xtask rename
//! --kind <kind>` keeps the chosen one and deletes the others (every line
//! tagged `// kind: <other>` and that kind's files).
//!
//! Audio-thread rules for everything the plugin calls from `process` and
//! `reset`: no allocation, no locks, no file or network I/O, no logging.

pub mod effect; // kind: effect
pub mod instrument; // kind: instrument
pub mod midi; // kind: midi
pub mod probe;
pub mod testing;
pub mod wav;
