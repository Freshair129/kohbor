//! The installed Dota build, read from disk at every call. `game_data::installed_game_build()` caches
//! its first read for the whole process, so the recorder does not use it.

use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DotaBuild {
    /// `read` when `steam.inf` gave client, server and source revision; otherwise `unavailable`.
    pub(crate) state: &'static str,
    pub(crate) client_version: Option<u64>,
    pub(crate) server_version: Option<u64>,
    pub(crate) source_revision: Option<u64>,
    pub(crate) version_date: Option<String>,
    pub(crate) version_time: Option<String>,
    pub(crate) steam_build_id: Option<u64>,
}

/// `game` is the install `intake::locate_game` resolved: `<library>/steamapps/common/<dir>`.
pub(crate) fn read(game: Option<&Path>) -> DotaBuild {
    let steam_inf = game
        .and_then(|game| fs::read_to_string(game.join("game/dota/steam.inf")).ok())
        .unwrap_or_default();
    let value = |key: &str| {
        steam_inf.lines().find_map(|line| {
            let text = line.trim().strip_prefix(key)?.strip_prefix('=')?.trim();
            (!text.is_empty() && text.len() <= 64).then(|| text.to_owned())
        })
    };
    let number = |key: &str| value(key).and_then(|text| text.parse::<u64>().ok());
    let client_version = number("ClientVersion");
    let server_version = number("ServerVersion");
    let source_revision = number("SourceRevision");
    let complete =
        client_version.is_some() && server_version.is_some() && source_revision.is_some();
    DotaBuild {
        state: if complete { "read" } else { "unavailable" },
        client_version,
        server_version,
        source_revision,
        version_date: value("VersionDate"),
        version_time: value("VersionTime"),
        steam_build_id: game.and_then(steam_build_id),
    }
}

/// Only the `"buildid"` line of the app manifest is looked at: other lines hold an account id.
fn steam_build_id(game: &Path) -> Option<u64> {
    let manifest = game.parent()?.parent()?.join("appmanifest_570.acf");
    BufReader::new(fs::File::open(manifest).ok()?)
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            line.trim()
                .strip_prefix("\"buildid\"")
                .map(|rest| rest.trim().trim_matches('"').parse::<u64>().ok())
        })
        .flatten()
}
