//! Project commands, run as `cargo xtask <command>`. Every command works
//! out the plugin's name from `plugin/Cargo.toml`, so none of them change
//! when the plugin is renamed.
//!
//!   check                 every check, one OK/FAIL line each; exit 1 on any FAIL
//!   build                 build the release .vst3 into target/bundled
//!   probe [options]       measure the DSP without a DAW (see core/src/bin/probe.rs)
//!   rename "Name" --kind effect|instrument|midi [--vendor "Vendor"]
//!                         turn the template into a new plugin of one kind
//!   bundle ...            nih-plug's own bundler (used by `build`)

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const TEMPLATE_SNAKE: &str = "blank_device";
const TEMPLATE_DISPLAY: &str = "Blank Device";
const PLACEHOLDER_VENDOR: &str = "Your Name";

/// The kinds of plugin the template carries: name, Rust type, display name,
/// VST3 class ID. Each kind's code lives in `core/src/<kind>.rs`,
/// `core/src/probe/<kind>.rs` and `plugin/src/<kind>.rs`, and lines tagged
/// `// kind: <kind>` hook it in.
const KINDS: &[(&str, &str, &str, &str)] = &[
    ("effect", "BlankDevice", "Blank Device", "BlankDevice00001"),
    (
        "instrument",
        "BlankInstrument",
        "Blank Instrument",
        "BlankInstrument1",
    ),
    ("midi", "BlankMidi", "Blank MIDI", "BlankMidi0000001"),
];

fn kind_files(kind: &str) -> [String; 3] {
    [
        format!("core/src/{kind}.rs"),
        format!("core/src/probe/{kind}.rs"),
        format!("plugin/src/{kind}.rs"),
    ]
}

/// Every file that can carry the plugin's name: the manifests, the lock
/// file, bundler.toml and all Rust source in core/ and plugin/.
fn named_files() -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "rs") {
                out.push(path.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut files: Vec<String> = [
        "Cargo.lock",
        "bundler.toml",
        "core/Cargo.toml",
        "plugin/Cargo.toml",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    walk(Path::new("core/src"), &mut files);
    walk(Path::new("plugin/src"), &mut files);
    files.sort();
    files
}

fn main() -> ExitCode {
    let root = workspace_root();
    if let Err(e) = std::env::set_current_dir(&root) {
        eprintln!("xtask: can't enter {}: {e}", root.display());
        return ExitCode::FAILURE;
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let command = if args.is_empty() {
        String::new()
    } else {
        args.remove(0)
    };
    let result = match command.as_str() {
        "check" => check(),
        "build" => build(),
        "probe" => probe(&args),
        "rename" => rename(&args),
        "" | "help" | "-h" | "--help" => {
            println!("{}", HELP);
            Ok(())
        }
        _ => {
            // Anything else goes to nih-plug's bundler (e.g. `bundle`).
            let mut all = vec![command];
            all.extend(args);
            nih_plug_xtask::main_with_args("cargo xtask", all).map_err(|e| e.to_string())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("xtask: {e}");
            }
            ExitCode::FAILURE
        }
    }
}

const HELP: &str = "\
cargo xtask check                       run every check (fmt, clippy, tests, probe, bundle, names)
cargo xtask build                       build the release .vst3 into target/bundled
cargo xtask probe [options]             measure the DSP without a DAW; --help for options
cargo xtask rename \"Name\" --kind effect|instrument|midi [--vendor \"Vendor\"]
                                        turn the template into a new plugin of one kind
cargo xtask bundle <package> [--release]
                                        nih-plug's bundler";

fn workspace_root() -> PathBuf {
    // xtask/ sits directly under the workspace root.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask has a parent folder")
        .to_path_buf()
}

/// The `name = "..."` value from a Cargo.toml's [package] section.
fn package_name(manifest: &str) -> Result<String, String> {
    let text = fs::read_to_string(manifest).map_err(|e| format!("can't read {manifest}: {e}"))?;
    text.lines()
        .map(str::trim)
        .find_map(|l| {
            l.strip_prefix("name")
                .map(str::trim)
                .and_then(|r| r.strip_prefix('='))
        })
        .map(|v| v.trim().trim_matches('"').to_string())
        .ok_or_else(|| format!("no package name in {manifest}"))
}

fn plugin_package() -> Result<String, String> {
    package_name("plugin/Cargo.toml")
}

fn core_package() -> Result<String, String> {
    package_name("core/Cargo.toml")
}

/// The display name, from bundler.toml (`name = "..."`).
fn display_name() -> Result<String, String> {
    package_name("bundler.toml")
}

fn cargo(args: &[&str]) -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.args(args);
    c
}

// ---------------------------------------------------------------- build

fn build() -> Result<(), String> {
    let pkg = plugin_package()?;
    nih_plug_xtask::main_with_args("cargo xtask", ["bundle".into(), pkg, "--release".into()])
        .map_err(|e| e.to_string())?;
    println!("Built: target\\bundled\\{}.vst3", display_name()?);
    println!("Install: quit Live, then run install.cmd as administrator.");
    Ok(())
}

// ---------------------------------------------------------------- probe

fn probe(args: &[String]) -> Result<(), String> {
    let core = core_package()?;
    let mut c = cargo(&[
        "run",
        "--quiet",
        "--release",
        "-p",
        &core,
        "--bin",
        "probe",
        "--",
    ]);
    c.args(args);
    let status = c.status().map_err(|e| format!("can't run cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(String::new())
    }
}

// ---------------------------------------------------------------- check

enum Outcome {
    Ok,
    Warn(String),
    Fail(String),
}

fn run_step(cmd: &mut Command) -> Outcome {
    match cmd.output() {
        Ok(out) if out.status.success() => Outcome::Ok,
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            Outcome::Fail(text)
        }
        Err(e) => Outcome::Fail(format!("can't run: {e}")),
    }
}

/// A check: its name, the command to rerun it alone, and how to run it.
type Step = (&'static str, &'static str, Box<dyn Fn() -> Outcome>);

fn check() -> Result<(), String> {
    let pkg = plugin_package()?;
    let core = core_package()?;
    let renamed = pkg != TEMPLATE_SNAKE;

    let steps: Vec<Step> = vec![
        (
            "format",
            "cargo fmt --all",
            Box::new(|| run_step(&mut cargo(&["fmt", "--all", "--", "--check"]))),
        ),
        (
            "clippy",
            "cargo clippy --workspace --all-targets --release -- -D warnings",
            Box::new(|| {
                run_step(&mut cargo(&[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--release",
                    "--",
                    "-D",
                    "warnings",
                ]))
            }),
        ),
        (
            "tests",
            "cargo test --workspace --release",
            Box::new(|| run_step(&mut cargo(&["test", "--workspace", "--release"]))),
        ),
        (
            "probe",
            "cargo xtask probe",
            Box::new({
                let core = core.clone();
                move || {
                    run_step(&mut cargo(&[
                        "run",
                        "--quiet",
                        "--release",
                        "-p",
                        &core,
                        "--bin",
                        "probe",
                    ]))
                }
            }),
        ),
        (
            "bundle",
            "cargo xtask build",
            Box::new({
                let pkg = pkg.clone();
                move || {
                    run_step(&mut cargo(&[
                        "run",
                        "--quiet",
                        "--release",
                        "-p",
                        "xtask",
                        "--",
                        "bundle",
                        &pkg,
                        "--release",
                    ]))
                }
            }),
        ),
        (
            "names",
            "cargo xtask rename",
            Box::new(move || check_names(renamed)),
        ),
    ];

    let (mut fails, mut warns) = (0, 0);
    for (name, fix, step) in &steps {
        match step() {
            Outcome::Ok => println!("[ OK ] {name}"),
            Outcome::Warn(note) => {
                warns += 1;
                println!("[WARN] {name}: {note}");
            }
            Outcome::Fail(text) => {
                fails += 1;
                println!("[FAIL] {name}  (see output below; rerun alone: {fix})");
                // Drop cargo's progress lines; keep the errors.
                let lines: Vec<&str> = text
                    .lines()
                    .filter(|l| {
                        let l = l.trim_start();
                        ![
                            "Compiling ",
                            "Checking ",
                            "Downloaded ",
                            "Downloading ",
                            "Finished ",
                            "Running ",
                        ]
                        .iter()
                        .any(|p| l.starts_with(p))
                    })
                    .collect();
                let start = lines.len().saturating_sub(60);
                for l in &lines[start..] {
                    println!("       {l}");
                }
            }
        }
    }
    println!(
        "check: {} OK, {warns} WARN, {fails} FAIL",
        steps.len() - fails - warns
    );
    if fails > 0 {
        Err(String::new())
    } else {
        Ok(())
    }
}

/// Before a rename: every kind is present. After: no template names,
/// class IDs or kind tags left behind.
fn check_names(renamed: bool) -> Outcome {
    let mut problems = Vec::new();
    let mut vendor_placeholder = false;
    if !renamed {
        for (kind, ..) in KINDS {
            for f in kind_files(kind) {
                if !Path::new(&f).exists() {
                    problems.push(format!("{f} is missing from the template"));
                }
            }
        }
    }
    let mut needles: Vec<&str> = vec![TEMPLATE_SNAKE, TEMPLATE_DISPLAY, "// kind:"];
    for (_, ty, display, id) in KINDS {
        needles.extend([*ty, *display, *id]);
    }
    for file in named_files() {
        let Ok(text) = fs::read_to_string(&file) else {
            problems.push(format!("can't read {file}"));
            continue;
        };
        if text.contains(&format!("\"{PLACEHOLDER_VENDOR}\"")) {
            vendor_placeholder = true;
        }
        if !renamed {
            continue;
        }
        for needle in &needles {
            if let Some(n) = text.lines().position(|l| l.contains(needle)) {
                problems.push(format!("{file}:{} still says '{needle}'", n + 1));
            }
        }
    }
    if !problems.is_empty() {
        return Outcome::Fail(problems.join("\n"));
    }
    match (renamed, vendor_placeholder) {
        (false, _) => Outcome::Warn(
            "still the template; start a plugin with `cargo xtask rename \"Name\" --kind effect|instrument|midi`".into(),
        ),
        (true, true) => Outcome::Warn(format!("VENDOR is still \"{PLACEHOLDER_VENDOR}\" in plugin/src")),
        (true, false) => Outcome::Ok,
    }
}

// ---------------------------------------------------------------- rename

struct Names {
    display: String,
    snake: String,
    pascal: String,
}

fn names_from(display: &str) -> Result<Names, String> {
    let display = display.split_whitespace().collect::<Vec<_>>().join(" ");
    let ok = !display.is_empty()
        && display.len() <= 40
        && display.starts_with(|c: char| c.is_ascii_alphabetic())
        && display
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ' ');
    if !ok {
        return Err(format!(
            "'{display}' won't work as a plugin name: use 1-40 ASCII letters, digits and spaces, starting with a letter"
        ));
    }
    let words: Vec<&str> = display.split(' ').collect();
    let snake = words
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_");
    let pascal = words
        .iter()
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<String>();
    Ok(Names {
        display,
        snake,
        pascal,
    })
}

/// 16 random ASCII letters and digits. Generated here rather than by an
/// AI agent, because "random" IDs an agent writes tend to repeat across
/// users, and two plugins with one ID clash in Live.
fn random_class_id() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut out = String::new();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for i in 0..16u64 {
        let mut h = RandomState::new().build_hasher(); // keys seeded by the OS
        h.write_u128(nanos);
        h.write_u64(i);
        h.write_u32(std::process::id());
        out.push(ALPHABET[(h.finish() % ALPHABET.len() as u64) as usize] as char);
    }
    out
}

/// Keep lines tagged with `kind`, without the tag; drop lines tagged with
/// any other kind.
fn keep_kind(text: &str, kind: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line.find("// kind: ") {
            Some(at) => {
                let tag = line[at + "// kind: ".len()..].trim();
                if tag == kind {
                    out.push_str(line[..at].trim_end());
                    out.push('\n');
                }
            }
            None => out.push_str(line),
        }
    }
    out
}

const RENAME_USAGE: &str =
    "usage: cargo xtask rename \"Plugin Name\" --kind effect|instrument|midi [--vendor \"Vendor\"]";

fn rename(args: &[String]) -> Result<(), String> {
    let (mut display, mut kind, mut vendor) = (None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--vendor" => vendor = Some(it.next().ok_or("--vendor needs a value")?.clone()),
            "--kind" => kind = Some(it.next().ok_or("--kind needs a value")?.clone()),
            _ if display.is_none() => display = Some(a.clone()),
            _ => {
                return Err(format!(
                    "unexpected argument '{a}' (quote a name with spaces)\n{RENAME_USAGE}"
                ))
            }
        }
    }
    let display = display.ok_or(RENAME_USAGE)?;
    let kind = kind.ok_or_else(|| {
        format!(
            "say which kind of plugin with --kind:\n  effect      audio in, audio out (EQ, delay, distortion)\n  instrument  MIDI notes in, audio out (synth, sampler)\n  midi        MIDI in, MIDI out (arpeggiator, chord, transpose)\n{RENAME_USAGE}"
        )
    })?;
    let &(_, kind_type, kind_display, kind_id) = KINDS
        .iter()
        .find(|k| k.0 == kind)
        .ok_or_else(|| format!("unknown kind '{kind}'\n{RENAME_USAGE}"))?;
    let n = names_from(&display)?;
    if n.snake == TEMPLATE_SNAKE || KINDS.iter().any(|k| k.1 == n.pascal) {
        return Err("pick a name other than the template's".into());
    }
    let current = plugin_package()?;
    if current != TEMPLATE_SNAKE {
        return Err(format!(
            "this copy is already the plugin '{current}'. Rename works once, on a fresh copy of the template"
        ));
    }
    if let Some(v) = &vendor {
        if v.is_empty() || v.contains('"') || v.contains('\\') {
            return Err("the vendor name can't be empty or contain quotes or backslashes".into());
        }
    }

    let others: Vec<&str> = KINDS.iter().map(|k| k.0).filter(|k| *k != kind).collect();
    let doomed: Vec<String> = others.iter().flat_map(|k| kind_files(k)).collect();
    let class_id = random_class_id();
    let swaps: Vec<(&str, &str)> = vec![
        (kind_id, &class_id),
        (kind_type, &n.pascal),
        (kind_display, &n.display),
        (TEMPLATE_SNAKE, &n.snake),
        (TEMPLATE_DISPLAY, &n.display),
    ];

    // Work everything out first, then write, so an error leaves the
    // project untouched.
    let mut changed = Vec::new();
    for file in named_files().into_iter().filter(|f| !doomed.contains(f)) {
        let before = fs::read_to_string(&file).map_err(|e| format!("can't read {file}: {e}"))?;
        let mut after = match file.as_str() {
            "plugin/src/lib.rs" => format!(
                "//! The VST3 plugin in this bundle. `{kind}.rs` is a thin wrapper: parameters,\n//! the editor, and calls into the core crate, where the DSP lives.\n\nmod {kind};\n\nnih_plug::nih_export_vst3!({kind}::{kind_type});\n"
            ),
            "core/src/lib.rs" => format!(
                "//! The plugin's sound: all DSP, with no plugin-framework or host types, so\n//! it can be tested with `cargo test` and measured with `cargo xtask probe`\n//! without a DAW.\n//!\n//! Audio-thread rules for everything the plugin calls from `process` and\n//! `reset`: no allocation, no locks, no file or network I/O, no logging.\n\npub mod {kind};\npub mod probe;\npub mod testing;\npub mod wav;\n"
            ),
            f if f.ends_with(".rs") => keep_kind(&before, &kind),
            _ => before.clone(),
        };
        for (from, to) in &swaps {
            after = after.replace(from, to);
        }
        if let Some(v) = &vendor {
            after = after.replace(&format!("\"{PLACEHOLDER_VENDOR}\""), &format!("\"{v}\""));
        }
        if after != before {
            changed.push((file, after));
        }
    }
    for (file, text) in &changed {
        fs::write(file, text).map_err(|e| format!("can't write {file}: {e}"))?;
        println!("updated {file}");
    }
    for file in &doomed {
        fs::remove_file(file).map_err(|e| format!("can't remove {file}: {e}"))?;
        println!("removed {file}");
    }

    // Longer or shorter names change line lengths; keep `check` green.
    let _ = cargo(&["fmt", "--all"]).status();

    println!();
    println!(
        "Renamed to \"{}\" ({kind} plugin; crates {} and {}_core, type {}).",
        n.display, n.snake, n.snake, n.pascal
    );
    println!("VST3 class ID: {class_id}. Keep it forever once you release.");
    if vendor.is_none() {
        println!("VENDOR is still \"{PLACEHOLDER_VENDOR}\" in plugin/src/{kind}.rs.");
    }
    println!(
        "Next: describe the plugin in SPEC.md, rewrite README.md for it, then `cargo xtask check`."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_derived_from_the_display_name() {
        let n = names_from("  tape  Echo 2 ").unwrap();
        assert_eq!(
            (n.display.as_str(), n.snake.as_str(), n.pascal.as_str()),
            ("tape Echo 2", "tape_echo_2", "TapeEcho2")
        );
        assert!(names_from("2 Fast").is_err());
        assert!(names_from("Tape-Echo").is_err());
        assert!(names_from("").is_err());
    }

    #[test]
    fn keep_kind_keeps_one_kind_and_strips_its_tag() {
        let src = "a\nmod effect; // kind: effect\nmod midi; // kind: midi\nb\n";
        assert_eq!(keep_kind(src, "midi"), "a\nmod midi;\nb\n");
    }

    #[test]
    fn class_ids_are_16_alphanumerics_and_differ() {
        let a = random_class_id();
        let b = random_class_id();
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, b);
    }
}
