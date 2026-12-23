//! The saved switch `lab/match-recorder.json`. Missing or unreadable means off.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Load {
    pub(crate) enabled: bool,
    pub(crate) problem: Option<&'static str>,
}

pub(crate) fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("lab").join("match-recorder.json")
}

/// Holds `matches/<capture_id>/`; created by the first recording, never by reading the switch.
pub(crate) fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("lab").join("match-recorder")
}

pub(crate) fn load(data_dir: &Path) -> Load {
    let off = |problem| Load {
        enabled: false,
        problem,
    };
    match fs::read(path(data_dir)) {
        Ok(bytes) => match serde_json::from_slice::<Saved>(&bytes) {
            Ok(saved) => Load {
                enabled: saved.enabled,
                problem: None,
            },
            Err(_) => off(Some("config_invalid")),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => off(None),
        Err(_) => off(Some("config_read_failed")),
    }
}

pub(crate) fn save(data_dir: &Path, enabled: bool) -> io::Result<()> {
    let target = path(data_dir);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(&Saved { enabled }).map_err(io::Error::other)?;
    crate::atomic::write(&target, &bytes)
}
