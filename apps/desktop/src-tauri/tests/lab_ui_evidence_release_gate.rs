//! LAB-003 release gate (DEC-LAB-GATE): the release path has no reference to the
//! UI evidence feature (design section 6, W10).
//!
//! Source scan in the style of `crates/kohbor-lab/tests/release_gate.rs`. It is
//! source evidence only; a `cargo check` without the `lab` feature is the
//! compiler's half of the same claim.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const LAB_CFG: &str = r#"#[cfg(feature = "lab")]"#;
const MODULE_USE: &str = "ui_evidence::";

const COMMANDS: [&str; 7] = [
    "lab_ui_evidence_status",
    "lab_ui_evidence_report",
    "lab_ui_evidence_set",
    "lab_ui_evidence_capture_now",
    "lab_ui_evidence_open_folder",
    "lab_ui_evidence_open_viewer",
    "lab_ui_evidence_delete_run",
];

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

fn src(name: &str) -> String {
    read(&crate_root().join("src").join(name))
}

/// Source text without whole-line comments, so prose about the feature is not a reference.
fn code(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}

/// Byte ranges of the item or statement that directly follows each `lab` cfg
/// attribute: up to its `;`, or to the brace that closes its first block.
fn lab_gated_spans(text: &str) -> Vec<(usize, usize)> {
    text.match_indices(LAB_CFG)
        .map(|(start, _)| {
            let body = start + LAB_CFG.len();
            let (mut braces, mut others, mut end) = (0_i32, 0_i32, text.len());
            for (offset, character) in text[body..].char_indices() {
                match character {
                    '{' => braces += 1,
                    '}' => braces -= 1,
                    '(' | '[' => others += 1,
                    ')' | ']' => others -= 1,
                    _ => {}
                }
                let outside = braces == 0 && others == 0;
                if outside && (character == ';' || character == '}') {
                    end = body + offset;
                    break;
                }
            }
            (start, end)
        })
        .collect()
}

#[test]
fn the_span_rule_covers_only_the_gated_item() {
    let text = "#[cfg(feature = \"lab\")]\nif a {\n    x::ui_evidence::one();\n}\nx::ui_evidence::two();\n\
                #[cfg(feature = \"lab\")]\ny::ui_evidence::three(a, [b; 2]);\ny::ui_evidence::four();\n";
    let spans = lab_gated_spans(text);
    let gated: Vec<bool> = text
        .match_indices(MODULE_USE)
        .map(|(at, _)| spans.iter().any(|&(from, to)| from < at && at < to))
        .collect();
    assert_eq!(gated, [true, false, true, false]);
}

#[test]
fn the_module_is_compiled_only_with_the_lab_feature() {
    let declaration =
        format!("{LAB_CFG}\n#[path = \"lab_ui_evidence/mod.rs\"]\npub(crate) mod ui_evidence;");
    assert_eq!(src("lab.rs").matches(&declaration).count(), 1);

    let root = crate_root().join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    // Declaration and attribute lines only: other scan tests quote these names as strings.
    let declarations: usize = files
        .iter()
        .map(|path| {
            read(path)
                .lines()
                .map(str::trim)
                .filter(|line| {
                    line.starts_with("#[path = \"lab_ui_evidence")
                        || (line.ends_with("mod ui_evidence;")
                            && ["mod ", "pub"].iter().any(|start| line.starts_with(start)))
                })
                .count()
        })
        .sum();
    assert_eq!(declarations, 2, "one module declaration and its one path");
}

#[test]
fn every_use_of_the_module_is_behind_the_lab_feature() {
    let root = crate_root().join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let mut users = BTreeSet::new();
    for path in files {
        let relative = path.strip_prefix(&root).unwrap();
        if relative.starts_with("lab_ui_evidence") {
            continue;
        }
        let name = relative.to_string_lossy().replace('\\', "/");
        let text = code(&read(&path));
        let spans = lab_gated_spans(&text);
        for (at, _) in text.match_indices(MODULE_USE) {
            users.insert(name.clone());
            assert!(
                spans.iter().any(|&(from, to)| from < at && at < to),
                "{name}: not behind the lab feature: {}",
                text[at..].lines().next().unwrap_or_default()
            );
        }
    }
    let expected: BTreeSet<String> = ["intake.rs", "lab.rs"].map(String::from).into();
    assert_eq!(users, expected, "a new caller needs a place in this list");
}

#[test]
fn the_release_handler_list_has_no_evidence_command() {
    let lib = src("lib.rs");
    let gated = lib
        .find("#[cfg(any(feature = \"demo\", feature = \"lab\", debug_assertions))]\n    let builder = builder.invoke_handler")
        .expect("development/demo handler list");
    let release = lib
        .find("#[cfg(not(any(feature = \"demo\", feature = \"lab\", debug_assertions)))]\n    let builder = builder.invoke_handler")
        .expect("release handler list");
    for command in COMMANDS {
        assert!(
            lib[gated..release].contains(&format!("lab::dev::{command},")),
            "{command} is registered for Lab builds"
        );
    }
    assert!(!lib[release..].contains("lab_ui_evidence"));
}

#[test]
fn the_demo_stubs_never_touch_the_module() {
    let lab = src("lab.rs");
    let stub_start = lab
        .find("#[cfg(all(feature = \"demo\", not(any(feature = \"lab\", debug_assertions))))]\npub mod dev {")
        .expect("demo-only stub module");
    let stubs = code(&lab[stub_start..]);
    assert!(!stubs.contains(MODULE_USE));
    for command in COMMANDS {
        assert!(
            stubs.contains(&format!("pub fn {command}(")),
            "stub {command}"
        );
    }
}

#[test]
fn no_other_feature_switches_lab_on() {
    let manifest = read(&crate_root().join("Cargo.toml"));
    let features = manifest
        .split("\n[features]\n")
        .nth(1)
        .expect("features table")
        .split("\n[")
        .next()
        .unwrap();
    for line in features.lines().filter(|line| !line.starts_with('#')) {
        let Some((name, values)) = line.split_once('=') else {
            continue;
        };
        assert!(
            name.trim() == "lab" || !values.contains("\"lab\""),
            "feature {name} enables lab"
        );
    }
}

/// Kohbor-side evidence images are taken only because no other player's name can be on a
/// Kohbor window (design decision item 8, option b). If player names get built, this fails:
/// give `player_names_displayed` in `lab_ui_evidence/host.rs` a real value first.
#[test]
fn no_other_players_name_can_reach_a_kohbor_window() {
    let roster = code(&src("draft_roster.rs"));
    assert_eq!(
        roster
            .matches("player_name: RosterField::unknown(\"draft_bar_5c\", \"not_built\"),")
            .count(),
        1
    );

    let mut files = Vec::new();
    rust_files(&crate_root().join("src"), &mut files);
    for path in &files {
        assert!(
            !code(&read(path)).contains(".player_name = "),
            "{}: assigns a player name",
            path.display()
        );
    }

    // The draft board is the only view that can draw a name, and only from these props.
    let mut views = vec![crate_root().join("..").join("src")];
    while let Some(dir) = views.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                views.push(path);
            } else if path.extension().is_some_and(|extension| extension == "tsx") {
                let text = read(&path);
                assert!(
                    !text.contains("playerNames={") && !text.contains("showPlayerNames={"),
                    "{}: passes player names to the draft board",
                    path.display()
                );
            }
        }
    }

    assert!(src("lab_ui_evidence/host.rs").contains("player_names_displayed: Some(false),"));
}
