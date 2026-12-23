//! LAB-004 release gate (DEC-LAB-GATE): the release path has no reference to the full match
//! recorder. Source evidence only; a `cargo check` without the `lab` feature is the compiler's
//! half of the same claim.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const LAB_CFG: &str = r#"#[cfg(feature = "lab")]"#;
const MODULE_USE: &str = "match_recorder::";

const COMMANDS: [&str; 3] = [
    "lab_match_recorder_status",
    "lab_match_recorder_set",
    "lab_match_recorder_open_folder",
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

/// Byte ranges of the item or statement that directly follows each `lab` cfg attribute: up to its
/// `;`, or to the brace that closes its first block. (Same rule as the LAB-003 gate.)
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
fn the_module_is_compiled_only_with_the_lab_feature() {
    let declaration = format!(
        "{LAB_CFG}\n#[path = \"lab_match_recorder/mod.rs\"]\npub(crate) mod match_recorder;"
    );
    assert_eq!(src("lab.rs").matches(&declaration).count(), 1);
    let mut files = Vec::new();
    rust_files(&crate_root().join("src"), &mut files);
    let declarations = files
        .iter()
        .flat_map(|path| {
            read(path)
                .lines()
                .map(str::trim)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|line| {
            line.starts_with("#[path = \"lab_match_recorder")
                || (line.ends_with("mod match_recorder;")
                    && ["mod ", "pub"].iter().any(|start| line.starts_with(start)))
        })
        .count();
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
        if relative.starts_with("lab_match_recorder") {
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
    let expected: BTreeSet<String> = ["intake.rs", "lab.rs", "lib.rs"].map(String::from).into();
    assert_eq!(users, expected, "a new caller needs a place in this list");
}

#[test]
fn the_release_handler_list_and_the_demo_stubs_never_reach_the_recorder() {
    let lib = src("lib.rs");
    let gated = lib
        .find("#[cfg(any(feature = \"demo\", feature = \"lab\", debug_assertions))]\n    let builder = builder.invoke_handler")
        .expect("development/demo handler list");
    let release = lib
        .find("#[cfg(not(any(feature = \"demo\", feature = \"lab\", debug_assertions)))]\n    let builder = builder.invoke_handler")
        .expect("release handler list");
    let lab = src("lab.rs");
    let stubs = code(
        &lab[lab
            .find("#[cfg(all(feature = \"demo\", not(any(feature = \"lab\", debug_assertions))))]\npub mod dev {")
            .expect("demo-only stub module")..],
    );
    for command in COMMANDS {
        assert!(lib[gated..release].contains(&format!("lab::dev::{command},")));
        assert!(
            stubs.contains(&format!("pub fn {command}(")),
            "stub {command}"
        );
        assert!(
            !lib[release..].contains(command),
            "{command} in the release list"
        );
    }
    assert!(!stubs.contains(MODULE_USE));
}
