//! Offline check of a staged and signed game-data folder, with the same code the app runs.
//!
//!   cargo run -p kohbor-gamedata --example verify_publish --offline -- DIR BUILD PUBLIC_KEY
//!
//! `DIR` holds `manifest.json` and the files it names (the `v1/b<build>` folder that
//! `tools/gamedata/publish_set.py` writes). `PUBLIC_KEY` is the Base64 line of the minisign public key.
//! Exit code 0 only when the manifest verifies against that key and every named file passes
//! `check_file`. Reads files only; sends and writes nothing.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use kohbor_gamedata::{check_file, verify_manifest, DataKey};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, build, key] = args.as_slice() else {
        eprintln!("usage: verify_publish DIR BUILD PUBLIC_KEY");
        return ExitCode::from(2);
    };
    let Ok(build) = build.parse::<u32>() else {
        eprintln!("BUILD is not a number");
        return ExitCode::from(2);
    };
    let Some(key) = DataKey::from_base64(key) else {
        eprintln!("PUBLIC_KEY is not a minisign public key");
        return ExitCode::from(2);
    };
    let dir = PathBuf::from(dir);
    match run(&dir, build, key) {
        Ok(count) => {
            println!("OK: manifest verified for build {build}, {count} files checked");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("FAILED: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(dir: &Path, build: u32, key: DataKey) -> Result<usize, String> {
    let bytes = std::fs::read(dir.join("manifest.json"))
        .map_err(|error| format!("manifest.json: {error}"))?;
    let manifest = verify_manifest(&bytes, build, None, &[key])
        .map_err(|reject| format!("manifest rejected: {reject:?}"))?;
    for file in &manifest.files {
        let data = std::fs::read(dir.join(&file.name))
            .map_err(|error| format!("{}: {error}", file.name))?;
        check_file(file, manifest.build, &data)
            .map_err(|reject| format!("{}: {reject:?}", file.name))?;
    }
    Ok(manifest.files.len())
}
