//! Validates every evidence receipt (`*.receipt.json`) against `contracts/evidence.schema.json`.
//!
//! Scans the repository (skipping build output, dependencies and VCS folders) plus, when set,
//! every directory in `KOHBOR_RECEIPTS_DIR` (a platform path list, e.g. receipts written to the
//! coordination ledger outside the repository). Source-class check only: a receipt that
//! validates is well-formed, not accepted.
//!
//!   cargo test -p kohbor-desktop --test evidence_receipts
//!   KOHBOR_RECEIPTS_DIR=F:\kohbor-coord\evidence cargo test -p kohbor-desktop --test evidence_receipts

use std::path::{Path, PathBuf};

const SKIPPED_DIRS: &[&str] = &[".git", "target", "node_modules", "dist", ".pnpm-store"];
const RECEIPT_SUFFIX: &str = ".receipt.json";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn validator() -> jsonschema::Validator {
    let schema: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../contracts/evidence.schema.json"
    )))
    .expect("evidence schema is JSON");
    jsonschema::validator_for(&schema).expect("evidence schema compiles")
}

/// Collects receipts under `dir`. Symlinks and junctions are not followed, so a shared
/// `node_modules` junction or a link to another checkout is never scanned.
fn collect_receipts(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let path = entry.path();
        if file_type.is_dir() {
            if !SKIPPED_DIRS.contains(&name.as_ref()) {
                collect_receipts(&path, out)?;
            }
        } else if file_type.is_file() && name.ends_with(RECEIPT_SUFFIX) {
            out.push(path);
        }
    }
    Ok(())
}

/// Returns one message per schema violation, or a parse error; empty when the receipt is valid.
fn receipt_errors(validator: &jsonschema::Validator, path: &Path) -> Vec<String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => return vec![format!("unreadable: {error}")],
    };
    let receipt: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => return vec![format!("not JSON: {error}")],
    };
    validator
        .iter_errors(&receipt)
        .map(|error| {
            let at = error.instance_path().to_string();
            format!("{error} at {}", if at.is_empty() { "/" } else { &at })
        })
        .collect()
}

fn validate_all(paths: &[PathBuf]) -> Vec<String> {
    let validator = validator();
    paths
        .iter()
        .flat_map(|path| {
            receipt_errors(&validator, path)
                .into_iter()
                .map(move |error| format!("{}: {error}", path.display()))
        })
        .collect()
}

#[test]
fn every_repository_receipt_matches_the_evidence_schema() {
    let mut receipts = Vec::new();
    collect_receipts(&repo_root(), &mut receipts).expect("scan repository");
    receipts.sort();
    // Not vacuous: the repository carries registered receipts today.
    assert!(
        receipts.iter().any(|path| path.ends_with(
            "docs/delivery/evidence/objective-timers-live/owner-live-9c96013.receipt.json"
        )),
        "expected the registered live receipt among {receipts:?}"
    );
    let failures = validate_all(&receipts);
    assert!(
        failures.is_empty(),
        "{} of {} receipts fail contracts/evidence.schema.json:\n{}",
        failures.len(),
        receipts.len(),
        failures.join("\n")
    );
}

#[test]
fn receipts_in_kohbor_receipts_dir_match_the_evidence_schema() {
    let Some(dirs) = std::env::var_os("KOHBOR_RECEIPTS_DIR") else {
        return;
    };
    let mut receipts = Vec::new();
    for dir in std::env::split_paths(&dirs) {
        collect_receipts(&dir, &mut receipts)
            .unwrap_or_else(|error| panic!("scan {}: {error}", dir.display()));
    }
    receipts.sort();
    assert!(
        !receipts.is_empty(),
        "KOHBOR_RECEIPTS_DIR is set but holds no *{RECEIPT_SUFFIX} file"
    );
    let failures = validate_all(&receipts);
    assert!(
        failures.is_empty(),
        "{} receipt errors:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_validator_rejects_a_pass_without_its_binding_fields() {
    let validator = validator();
    let broken = serde_json::json!({
        "schema_version": "1.0.0",
        "spec_version": "0.3.6",
        "requirement_ids": ["UI-003"],
        "evidence_class": "synthetic",
        "status": "PASS"
    });
    assert!(
        !validator.is_valid(&broken),
        "a PASS with no revision, artifact hash or raw evidence must not validate"
    );
}
