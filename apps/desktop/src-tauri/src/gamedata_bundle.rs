//! Read-only access to the Kohbor game dataset's text + images bundle shipped as Tauri resources
//! (`resources/gamedata/b<build>/`, mapped to `<resource dir>/gamedata/`). Local files only; no
//! network. A file the installer does not carry is read from the set that delivery verified and
//! cached, when there is one ([`crate::gamedata_delivery`], UPDATE-007). With neither, the
//! command returns `None` and the UI shows its placeholder state with a reason.

use std::path::{Path, PathBuf};

use base64::Engine;
use serde::Serialize;
use tauri::Manager;

/// Upper bounds keep a damaged or unexpected file from being loaded whole into memory.
const MAX_TEXT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Serialize)]
pub(crate) struct DatasetImage {
    mime: &'static str,
    base64: String,
}

fn valid_build(build: u32) -> bool {
    (1..=999_999).contains(&build)
}

/// Unit ids are game identifiers such as `npc_dota_neutral_alpha_wolf`.
fn valid_unit_id(unit_id: &str) -> bool {
    !unit_id.is_empty()
        && unit_id.len() <= 96
        && unit_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn bundle_dir(resource_dir: &Path, build: u32) -> PathBuf {
    resource_dir.join("gamedata").join(format!("b{build}"))
}

fn text_path(resource_dir: &Path, build: u32) -> Option<PathBuf> {
    valid_build(build)
        .then(|| bundle_dir(resource_dir, build).join(format!("gamedata-b{build}.text.json")))
}

fn image_path(resource_dir: &Path, build: u32, unit_id: &str) -> Option<PathBuf> {
    (valid_build(build) && valid_unit_id(unit_id)).then(|| {
        bundle_dir(resource_dir, build)
            .join("images")
            .join(format!("{unit_id}__portrait_landscape.png"))
    })
}

fn read_bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    std::fs::read(path).ok()
}

fn read_text(resource_dir: &Path, build: u32) -> Option<String> {
    String::from_utf8(read_bounded(
        &text_path(resource_dir, build)?,
        MAX_TEXT_BYTES,
    )?)
    .ok()
}

fn read_image(resource_dir: &Path, build: u32, unit_id: &str) -> Option<DatasetImage> {
    png(read_bounded(
        &image_path(resource_dir, build, unit_id)?,
        MAX_IMAGE_BYTES,
    )?)
}

/// PNG bytes as the renderer gets them: base64 for a `data:` URL, never a path or a host URL.
fn png(bytes: Vec<u8>) -> Option<DatasetImage> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    Some(DatasetImage {
        mime: "image/png",
        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// The dataset's text bundle (names, descriptions, notes, labels) as JSON text, or `None` when absent.
#[tauri::command(rename_all = "snake_case")]
pub(crate) async fn gamedata_text(app: tauri::AppHandle, build: u32) -> Option<String> {
    let resource_dir = app.path().resource_dir().ok();
    let delivery = crate::gamedata_delivery::service(&app);
    tauri::async_runtime::spawn_blocking(move || {
        resource_dir
            .and_then(|dir| read_text(&dir, build))
            .or_else(|| delivery?.cached_text(build))
    })
    .await
    .ok()
    .flatten()
}

/// One unit's landscape portrait from the dataset's image bundle, or `None` when absent.
#[tauri::command(rename_all = "snake_case")]
pub(crate) async fn gamedata_image(
    app: tauri::AppHandle,
    build: u32,
    unit_id: String,
) -> Option<DatasetImage> {
    let resource_dir = app.path().resource_dir().ok();
    let delivery = crate::gamedata_delivery::service(&app);
    tauri::async_runtime::spawn_blocking(move || {
        resource_dir
            .and_then(|dir| read_image(&dir, build, &unit_id))
            .or_else(|| png(delivery?.cached_image(build, &unit_id)?))
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_ids_and_builds() {
        let root = Path::new("res");
        assert!(image_path(root, 6997, "npc_dota_neutral_alpha_wolf").is_some());
        for bad in ["", "../x", "a/b", "a\\b", "A", "npc dota", "x.png"] {
            assert!(image_path(root, 6997, bad).is_none(), "{bad}");
        }
        assert!(text_path(root, 0).is_none());
        assert_eq!(
            text_path(root, 6997).unwrap(),
            root.join("gamedata")
                .join("b6997")
                .join("gamedata-b6997.text.json")
        );
    }

    #[test]
    fn missing_bundle_is_none() {
        let root = std::env::temp_dir().join("kohbor-gamedata-bundle-test-missing");
        assert!(read_text(&root, 6997).is_none());
        assert!(read_image(&root, 6997, "npc_dota_neutral_kobold").is_none());
    }

    #[test]
    fn reads_text_and_png_only() {
        let root = std::env::temp_dir().join(format!(
            "kohbor-gamedata-bundle-test-{}",
            std::process::id()
        ));
        let dir = bundle_dir(&root, 6997);
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("gamedata-b6997.text.json"), "{\"build\":6997}").unwrap();
        std::fs::write(
            dir.join("images")
                .join("npc_dota_neutral_kobold__portrait_landscape.png"),
            b"\x89PNG\r\n\x1a\nrest",
        )
        .unwrap();
        std::fs::write(
            dir.join("images")
                .join("npc_dota_neutral_ghost__portrait_landscape.png"),
            b"not a png",
        )
        .unwrap();
        assert_eq!(read_text(&root, 6997).as_deref(), Some("{\"build\":6997}"));
        assert!(read_image(&root, 6997, "npc_dota_neutral_kobold").is_some());
        assert!(read_image(&root, 6997, "npc_dota_neutral_ghost").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
