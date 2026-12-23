//! `cargo xtask probe`: measure what the DSP does, without a DAW. One
//! module per kind of plugin; each prints a table of numbers and reports
//! whether it found a problem. When the plugin gets a new parameter, add a
//! flag for it in its kind's probe so it can be measured too.
//!
//! Not for the audio thread: allocating here is fine.

pub mod effect; // kind: effect
pub mod instrument; // kind: instrument
pub mod midi; // kind: midi

use crate::testing::db;

/// A kind's probe: its name, the function that runs it (`Ok(true)` = a
/// problem was found), and its usage text.
pub type Probe = (
    &'static str,
    fn(&[String]) -> Result<bool, String>,
    &'static str,
);
use std::collections::HashMap;
use std::path::PathBuf;

/// `--name value` pairs, checked against the flags a probe knows.
pub struct Flags(HashMap<String, String>);

impl Flags {
    pub fn parse(args: &[String], known: &[&str]) -> Result<Self, String> {
        let mut map = HashMap::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if !known.contains(&a.as_str()) {
                return Err(format!("unknown option '{a}'"));
            }
            let v = it.next().ok_or_else(|| format!("{a} needs a value"))?;
            map.insert(a.clone(), v.clone());
        }
        Ok(Self(map))
    }

    pub fn num(&self, name: &str, default: f32) -> Result<f32, String> {
        match self.0.get(name) {
            None => Ok(default),
            Some(s) => s
                .parse()
                .map_err(|_| format!("{name}: '{s}' is not a number")),
        }
    }

    pub fn path(&self, name: &str) -> Option<PathBuf> {
        self.0.get(name).map(PathBuf::from)
    }
}

/// dBFS in a 7-wide column, silence as -inf.
pub fn fmt_db(x: f32) -> String {
    let d = db(x);
    if d.is_finite() {
        format!("{d:7.1}")
    } else {
        "   -inf".to_string()
    }
}
