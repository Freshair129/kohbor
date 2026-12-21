//! What the host holds of the Game Data text and image set for the app's dataset build
//! (UPDATE-007): the set shipped in the installer and the files delivery verified and cached.
//! The same store, opened for [`Purpose::Numbers`], holds the cooldown table of the installed
//! Dota build (UPDATE-006): its own manifest and state file, no installer folder, and the same
//! content-addressed `files/` folder.
//!
//! - **Installer** (`<resource dir>/gamedata/b<build>/`): read-only. Each file is read once at
//!   start, within the cap of its kind, and passes the content check of its kind before it
//!   counts. The set is complete when the text file is valid for the build and every portrait it
//!   marks `known` is present with the SHA-256 it records.
//! - **Cache** (`<app data>/gamedata-cache/b<build>/`): `files/<sha256>.<kind>` holds one
//!   verified file under its content hash, so a file of a later publish never replaces one that
//!   is in use; its modification time is its fetch time. `manifest.text-images.json` is the
//!   signed manifest in use, read back only through [`kohbor_gamedata::verify_manifest`], and
//!   `state.text-images.json` records when it was kept and the newest manifest seen.
//!
//! Nothing here is executed, and nothing here sends a request. A cached file is hashed again on
//! every read; one that no longer matches is dropped from the inventory, so the next delivery
//! round asks for it again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use kohbor_gamedata::sync::{complete, Known, Shelf, ShelfFailure};
use kohbor_gamedata::{
    check_file, sha256, verify_manifest, Cached, DataKey, FileKind, Manifest, ManifestFile,
    MAX_FILES, MAX_MANIFEST_BYTES,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The file kinds of UPDATE-007.
pub(crate) const TEXT_AND_IMAGES: [FileKind; 2] = [FileKind::Text, FileKind::Image];
/// The file kind of UPDATE-006.
pub(crate) const NUMBERS: [FileKind; 1] = [FileKind::Numbers];

const CACHE_DIR: &str = "gamedata-cache";
const FILES_DIR: &str = "files";
const IMAGE_SUFFIX: &str = "__portrait_landscape.png";
/// Directory entries looked at in one folder. The limit of one build is 256 files; the cache may
/// also hold files of earlier publishes.
const MAX_SCANNED: usize = 4 * MAX_FILES;

type Held = (&'static str, [u8; 32]);

/// What a store is for. Each purpose has its own held manifest and state file, also when the
/// build is the same, as [`kohbor_gamedata::sync`] requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Text and portraits of the dataset build (UPDATE-007).
    TextImages,
    /// The cooldown table of the installed Dota build (UPDATE-006).
    Numbers,
}

impl Purpose {
    pub(crate) fn wanted(self) -> &'static [FileKind] {
        match self {
            Self::TextImages => &TEXT_AND_IMAGES,
            Self::Numbers => &NUMBERS,
        }
    }

    fn manifest_file(self) -> &'static str {
        match self {
            Self::TextImages => "manifest.text-images.json",
            Self::Numbers => "manifest.numbers.json",
        }
    }

    fn state_file(self) -> &'static str {
        match self {
            Self::TextImages => "state.text-images.json",
            Self::Numbers => "state.numbers.json",
        }
    }
}

fn tag(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Numbers => "numbers",
        FileKind::Text => "text",
        FileKind::Image => "image",
    }
}

fn hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn read_bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    std::fs::read(path).ok()
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Unit ids are game identifiers such as `npc_dota_neutral_alpha_wolf`.
pub(crate) fn valid_unit_id(unit_id: &str) -> bool {
    !unit_id.is_empty()
        && unit_id.len() <= 96
        && unit_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn text_name(build: u32) -> String {
    format!("gamedata-b{build}.text.json")
}

fn numbers_name(build: u32) -> String {
    format!("cooldowns-b{build}.numbers.json")
}

fn image_name(unit_id: &str) -> String {
    format!("images/{unit_id}{IMAGE_SUFFIX}")
}

/// Runs the content check of `kind` on bytes read from disk, under an entry made from the bytes
/// themselves. Returns their SHA-256 when they pass.
fn checked(name: String, kind: FileKind, build: u32, bytes: &[u8]) -> Option<[u8; 32]> {
    let entry = ManifestFile {
        name,
        kind,
        sha256: sha256(bytes),
        bytes: u64::try_from(bytes.len()).ok()?,
    };
    check_file(&entry, build, bytes).ok()?;
    Some(entry.sha256)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeenState {
    sequence: u32,
    body_sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateFile {
    schema_version: u8,
    /// When the manifest in use was kept (Unix seconds).
    fetched_at: Option<u64>,
    /// The newest manifest verified, kept or not. It only raises the sequence floor.
    seen: Option<SeenState>,
}

/// Where the text and image set the page shows comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetState {
    /// The installer carries the whole set.
    Installer,
    /// The cache holds a verified manifest and every file it names.
    Cache,
    /// A verified manifest is held and some of its files are missing.
    Partial,
    /// Neither source has a usable set. The installer may still hold some files.
    None,
}

impl SetState {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Installer => "installer",
            Self::Cache => "cache",
            Self::Partial => "partial",
            Self::None => "none",
        }
    }

    pub(crate) fn is_complete(self) -> bool {
        matches!(self, Self::Installer | Self::Cache)
    }
}

struct Inner {
    /// Verified installer files by manifest name, with their kind and hash. A manifest entry is
    /// held by the installer only under its own name, because the page reads the installer by
    /// name: the same bytes under another unit's name would never be shown for this one.
    installer: HashMap<String, Held>,
    installer_complete: bool,
    /// Verified cache files by kind and hash.
    cached: HashSet<Held>,
    held: Option<Manifest>,
    fetched_at: Option<u64>,
    seen: Option<Cached>,
    /// Hashes of the files this run fetched, verified and kept. A held file that is not here was
    /// kept by an earlier run.
    kept_this_run: HashSet<[u8; 32]>,
}

pub(crate) struct Store {
    purpose: Purpose,
    build: u32,
    cache_dir: PathBuf,
    inner: Mutex<Inner>,
}

impl Store {
    /// Reads the installer set and the cache of `build`. `keys` verify the cached manifest; with
    /// no key nothing cached is usable.
    pub(crate) fn open(
        build: u32,
        resource_dir: Option<&Path>,
        data_dir: &Path,
        keys: &[DataKey],
    ) -> Self {
        Self::open_purpose(Purpose::TextImages, build, resource_dir, data_dir, keys)
    }

    /// The store of the cooldown table of the installed build. The tables bundled in the app are
    /// not files of this store: they are compiled in and chosen by `enemy_timers`.
    pub(crate) fn open_numbers(build: u32, data_dir: &Path, keys: &[DataKey]) -> Self {
        Self::open_purpose(Purpose::Numbers, build, None, data_dir, keys)
    }

    fn open_purpose(
        purpose: Purpose,
        build: u32,
        resource_dir: Option<&Path>,
        data_dir: &Path,
        keys: &[DataKey],
    ) -> Self {
        let cache_dir = data_dir.join(CACHE_DIR).join(format!("b{build}"));
        let (installer, installer_complete) = resource_dir
            .map(|dir| scan_installer(&dir.join("gamedata").join(format!("b{build}")), build))
            .unwrap_or_default();
        let cached = scan_cache(&cache_dir.join(FILES_DIR));
        let held = read_bounded(
            &cache_dir.join(purpose.manifest_file()),
            MAX_MANIFEST_BYTES as u64,
        )
        .and_then(|bytes| verify_manifest(&bytes, build, None, keys).ok());
        let state = read_bounded(&cache_dir.join(purpose.state_file()), 4096)
            .and_then(|bytes| serde_json::from_slice::<StateFile>(&bytes).ok())
            .filter(|state| state.schema_version == 1);
        let fetched_at = state.as_ref().and_then(|state| state.fetched_at);
        let seen = state.and_then(|state| state.seen).and_then(|seen| {
            Some(Cached {
                sequence: seen.sequence,
                body_sha256: unhex(&seen.body_sha256)?,
            })
        });
        Self {
            purpose,
            build,
            cache_dir,
            inner: Mutex::new(Inner {
                installer,
                installer_complete,
                cached,
                fetched_at: held.as_ref().and(fetched_at),
                held,
                seen,
                kept_this_run: HashSet::new(),
            }),
        }
    }

    pub(crate) fn build(&self) -> u32 {
        self.build
    }

    pub(crate) fn purpose(&self) -> Purpose {
        self.purpose
    }

    pub(crate) fn set_state(&self) -> SetState {
        let inner = lock(&self.inner);
        if inner.installer_complete {
            return SetState::Installer;
        }
        match &inner.held {
            Some(manifest) if complete(manifest, self.purpose.wanted(), &View(&inner)) => {
                SetState::Cache
            }
            Some(_) => SetState::Partial,
            None => SetState::None,
        }
    }

    /// When the manifest in use was kept, if one is held.
    pub(crate) fn fetched_at(&self) -> Option<u64> {
        lock(&self.inner).fetched_at
    }

    /// What a delivery round starts from.
    pub(crate) fn known(&self) -> Known {
        let inner = lock(&self.inner);
        Known {
            held: inner.held.as_ref().map(Cached::from),
            seen: inner.seen,
        }
    }

    /// Remembers the newest manifest a round verified and could not keep.
    pub(crate) fn note_seen(&self, seen: Cached) {
        let fetched_at = {
            let mut inner = lock(&self.inner);
            if inner
                .seen
                .is_some_and(|known| known.sequence >= seen.sequence)
            {
                return;
            }
            inner.seen = Some(seen);
            inner.fetched_at
        };
        // Written after the lock is released, so a page read never waits on the disk. A failed
        // write only loses the floor after a restart; the held manifest still bounds it.
        let _ = self.write_state(fetched_at, Some(seen));
    }

    fn write_state(&self, fetched_at: Option<u64>, seen: Option<Cached>) -> std::io::Result<()> {
        let state = StateFile {
            schema_version: 1,
            fetched_at,
            seen: seen.map(|seen| SeenState {
                sequence: seen.sequence,
                body_sha256: hex(&seen.body_sha256),
            }),
        };
        let bytes = serde_json::to_vec(&state).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        crate::atomic::write(&self.cache_dir.join(self.purpose.state_file()), &bytes)
    }

    fn file_path(&self, kind: FileKind, hash: &[u8; 32]) -> PathBuf {
        self.cache_dir
            .join(FILES_DIR)
            .join(format!("{}.{}", hex(hash), tag(kind)))
    }

    /// The cached file of the entry called `name` in the manifest in use, hashed again.
    fn cached_file(&self, name: &str) -> Option<Vec<u8>> {
        let entry = {
            let inner = lock(&self.inner);
            let entry = inner
                .held
                .as_ref()?
                .files
                .iter()
                .find(|file| file.name == name)?;
            if !inner.cached.contains(&(tag(entry.kind), entry.sha256)) {
                return None;
            }
            entry.clone()
        };
        let bytes = read_bounded(&self.file_path(entry.kind, &entry.sha256), entry.bytes);
        match bytes {
            Some(bytes) if check_file(&entry, self.build, &bytes).is_ok() => Some(bytes),
            _ => {
                lock(&self.inner)
                    .cached
                    .remove(&(tag(entry.kind), entry.sha256));
                None
            }
        }
    }

    /// The text file of the cached set, when delivery verified one.
    pub(crate) fn cached_text(&self) -> Option<String> {
        String::from_utf8(self.cached_file(&text_name(self.build))?).ok()
    }

    /// One unit's portrait of the cached set, when delivery verified one.
    pub(crate) fn cached_image(&self, unit_id: &str) -> Option<Vec<u8>> {
        valid_unit_id(unit_id)
            .then(|| self.cached_file(&image_name(unit_id)))
            .flatten()
    }

    /// The cooldown table of the manifest in use, hashed and checked again, with whether this
    /// run fetched it (`true`) or an earlier run did (`false`). Only a store opened for
    /// [`Purpose::Numbers`] has one.
    pub(crate) fn cached_numbers(&self) -> Option<CachedNumbers> {
        if self.purpose != Purpose::Numbers {
            return None;
        }
        let bytes = self.cached_file(&numbers_name(self.build))?;
        let hash = sha256(&bytes);
        let delivered = lock(&self.inner).kept_this_run.contains(&hash);
        Some(CachedNumbers {
            bytes,
            sha256: hash,
            delivered,
        })
    }
}

/// A verified cooldown table read from the cache.
pub(crate) struct CachedNumbers {
    pub(crate) bytes: Vec<u8>,
    pub(crate) sha256: [u8; 32],
    /// This run fetched it; otherwise an earlier run did.
    pub(crate) delivered: bool,
}

/// A read-only view for [`complete`].
struct View<'a>(&'a Inner);

impl Shelf for View<'_> {
    fn holds(&self, file: &ManifestFile) -> bool {
        let key = (tag(file.kind), file.sha256);
        self.0.installer.get(&file.name) == Some(&key) || self.0.cached.contains(&key)
    }

    fn keep_file(&mut self, _file: &ManifestFile, _bytes: &[u8]) -> Result<(), ShelfFailure> {
        Err(ShelfFailure)
    }

    fn keep_manifest(
        &mut self,
        _manifest: &Manifest,
        _wanted: &[FileKind],
        _bytes: &[u8],
    ) -> Result<(), ShelfFailure> {
        Err(ShelfFailure)
    }
}

/// The store as a delivery round sees it. Each call takes the lock for its own duration only,
/// so the page reads while a round runs.
pub(crate) struct RoundShelf<'a>(pub(crate) &'a Store);

impl Shelf for RoundShelf<'_> {
    fn holds(&self, file: &ManifestFile) -> bool {
        View(&lock(&self.0.inner)).holds(file)
    }

    fn keep_file(&mut self, file: &ManifestFile, bytes: &[u8]) -> Result<(), ShelfFailure> {
        let path = self.0.file_path(file.kind, &file.sha256);
        let parent = path.parent().ok_or(ShelfFailure)?;
        std::fs::create_dir_all(parent).map_err(|_| ShelfFailure)?;
        crate::atomic::write(&path, bytes).map_err(|_| ShelfFailure)?;
        let mut inner = lock(&self.0.inner);
        inner.cached.insert((tag(file.kind), file.sha256));
        inner.kept_this_run.insert(file.sha256);
        Ok(())
    }

    fn keep_manifest(
        &mut self,
        manifest: &Manifest,
        wanted: &[FileKind],
        bytes: &[u8],
    ) -> Result<(), ShelfFailure> {
        if wanted != self.0.purpose.wanted() || manifest.build != self.0.build {
            return Err(ShelfFailure);
        }
        let fetched_at = now_unix();
        let kept = Cached::from(manifest);
        std::fs::create_dir_all(&self.0.cache_dir).map_err(|_| ShelfFailure)?;
        crate::atomic::write(
            &self.0.cache_dir.join(self.0.purpose.manifest_file()),
            bytes,
        )
        .map_err(|_| ShelfFailure)?;
        let seen = {
            let mut inner = lock(&self.0.inner);
            let seen = match inner.seen {
                Some(seen) if seen.sequence > kept.sequence => seen,
                _ => kept,
            };
            inner.held = Some(manifest.clone());
            inner.fetched_at = Some(fetched_at);
            inner.seen = Some(seen);
            seen
        };
        // The manifest file is the record; a failed state write only loses the fetch time.
        let _ = self.0.write_state(Some(fetched_at), Some(seen));
        Ok(())
    }
}

/// Reads the installer set: its verified files, and whether it is complete.
fn scan_installer(dir: &Path, build: u32) -> (HashMap<String, Held>, bool) {
    let mut held = HashMap::new();
    let text = read_bounded(&dir.join(text_name(build)), FileKind::Text.max_bytes())
        .filter(|bytes| checked(text_name(build), FileKind::Text, build, bytes).is_some());
    let mut portraits: HashMap<String, [u8; 32]> = HashMap::new();
    if let Ok(entries) = std::fs::read_dir(dir.join("images")) {
        for entry in entries.flatten().take(MAX_SCANNED) {
            let name = entry.file_name();
            let Some(unit_id) = name.to_str().and_then(|n| n.strip_suffix(IMAGE_SUFFIX)) else {
                continue;
            };
            if !valid_unit_id(unit_id) {
                continue;
            }
            let hash = read_bounded(&entry.path(), FileKind::Image.max_bytes())
                .and_then(|bytes| checked(image_name(unit_id), FileKind::Image, build, &bytes));
            if let Some(hash) = hash {
                held.insert(image_name(unit_id), (tag(FileKind::Image), hash));
                portraits.insert(unit_id.to_owned(), hash);
            }
        }
    }
    let Some(text) = text else {
        return (held, false);
    };
    held.insert(text_name(build), (tag(FileKind::Text), sha256(&text)));
    (held, installer_set_is_complete(&text, &portraits))
}

/// Whether every portrait the text file marks `known` is present with the SHA-256 it records.
/// A text file without an image index names no portrait, and an entry that is `known` without a
/// hash cannot be checked, so neither is a complete set.
fn installer_set_is_complete(text: &[u8], portraits: &HashMap<String, [u8; 32]>) -> bool {
    let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(text) else {
        return false;
    };
    let Some(Value::Object(images)) = root.get("images") else {
        return false;
    };
    images.iter().all(|(unit_id, slots)| {
        let Some(portrait) = slots.get("portrait_landscape") else {
            return true;
        };
        if portrait.get("st").and_then(Value::as_str) != Some("known") {
            return true;
        }
        portrait
            .get("sha256")
            .and_then(Value::as_str)
            .and_then(unhex)
            .is_some_and(|expected| portraits.get(unit_id) == Some(&expected))
    })
}

/// Reads the cache folder: files named `<sha256>.<kind>` whose bytes hash to their name.
fn scan_cache(dir: &Path) -> HashSet<Held> {
    let mut held = HashSet::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return held;
    };
    for entry in entries.flatten().take(MAX_SCANNED) {
        let name = entry.file_name();
        let Some((hash, kind)) = name.to_str().and_then(|n| n.split_once('.')) else {
            continue;
        };
        let kind = match kind {
            "numbers" => FileKind::Numbers,
            "text" => FileKind::Text,
            "image" => FileKind::Image,
            _ => continue,
        };
        let Some(expected) = unhex(hash) else {
            continue;
        };
        let matches = read_bounded(&entry.path(), kind.max_bytes())
            .is_some_and(|bytes| sha256(&bytes) == expected);
        if matches {
            held.insert((tag(kind), expected));
        }
    }
    held
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\nsynthetic kobold";
    pub(crate) const PNG_2: &[u8] = b"\x89PNG\r\n\x1a\nsynthetic wolf";

    pub(crate) fn hex_of(hash: &[u8; 32]) -> String {
        hex(hash)
    }

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kohbor-gamedata-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes an installer set for build 6997 with two portraits the text file marks `known`.
    pub(crate) fn write_installer(resource_dir: &Path) -> PathBuf {
        let dir = resource_dir.join("gamedata").join("b6997");
        std::fs::create_dir_all(dir.join("images")).unwrap();
        let text = serde_json::json!({
            "build": 6997,
            "units": {},
            "images": {
                "npc_dota_neutral_kobold": {"portrait_landscape": {"st": "known", "sha256": hex(&sha256(PNG))}},
                "npc_dota_neutral_alpha_wolf": {"portrait_landscape": {"st": "known", "sha256": hex(&sha256(PNG_2))}},
                "npc_dota_neutral_ghost": {"any": {"st": "unknown", "v": null}},
            },
        });
        std::fs::write(dir.join("gamedata-b6997.text.json"), text.to_string()).unwrap();
        std::fs::write(
            dir.join("images")
                .join(format!("npc_dota_neutral_kobold{IMAGE_SUFFIX}")),
            PNG,
        )
        .unwrap();
        std::fs::write(
            dir.join("images")
                .join(format!("npc_dota_neutral_alpha_wolf{IMAGE_SUFFIX}")),
            PNG_2,
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_whole_installer_set_is_complete_and_holds_its_files() {
        let root = temp_dir("installer");
        write_installer(&root);
        let store = Store::open(6997, Some(&root), &root.join("data"), &[]);
        assert_eq!(store.set_state(), SetState::Installer);
        let entry = ManifestFile {
            name: image_name("npc_dota_neutral_kobold"),
            kind: FileKind::Image,
            sha256: sha256(PNG),
            bytes: PNG.len() as u64,
        };
        assert!(RoundShelf(&store).holds(&entry));
        // The same bytes under another unit's name are not what the page would read for it, and
        // under another kind they were never checked as that kind.
        let other_unit = ManifestFile {
            name: image_name("npc_dota_neutral_harpy_scout"),
            ..entry.clone()
        };
        assert!(!RoundShelf(&store).holds(&other_unit));
        let as_text = ManifestFile {
            kind: FileKind::Text,
            ..entry
        };
        assert!(!RoundShelf(&store).holds(&as_text));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_installer_set_with_a_missing_changed_or_unchecked_portrait_is_not_complete() {
        for case in [
            "missing",
            "changed",
            "not_png",
            "no_hash",
            "text_other_build",
            "no_text",
        ] {
            let root = temp_dir("installer-part");
            let dir = write_installer(&root);
            let wolf = dir
                .join("images")
                .join(format!("npc_dota_neutral_alpha_wolf{IMAGE_SUFFIX}"));
            let text = dir.join("gamedata-b6997.text.json");
            match case {
                "missing" => std::fs::remove_file(&wolf).unwrap(),
                "changed" => std::fs::write(&wolf, b"\x89PNG\r\n\x1a\nother bytes").unwrap(),
                "not_png" => std::fs::write(&wolf, b"GIF89a").unwrap(),
                "no_hash" => std::fs::write(
                    &text,
                    r#"{"build":6997,"images":{"npc_dota_neutral_kobold":{"portrait_landscape":{"st":"known"}}}}"#,
                )
                .unwrap(),
                "text_other_build" => std::fs::write(&text, r#"{"build":6998,"images":{}}"#).unwrap(),
                _ => std::fs::remove_file(&text).unwrap(),
            }
            let store = Store::open(6997, Some(&root), &root.join("data"), &[]);
            assert_eq!(store.set_state(), SetState::None, "{case}");
            let _ = std::fs::remove_dir_all(&root);
        }
        // No resource folder at all, and a folder for another build.
        let root = temp_dir("installer-none");
        assert_eq!(
            Store::open(6997, None, &root, &[]).set_state(),
            SetState::None
        );
        write_installer(&root);
        assert_eq!(
            Store::open(6998, Some(&root), &root, &[]).set_state(),
            SetState::None
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Evidence for a real set, not part of the gate: run with `KOHBOR_GAMEDATA_SET_ROOT` set to a
    /// folder that holds `gamedata/b<build>/` and `--ignored`. Prints counts only.
    #[test]
    #[ignore = "needs a real installer set on this machine"]
    fn a_real_installer_set_is_complete() {
        let root = PathBuf::from(std::env::var("KOHBOR_GAMEDATA_SET_ROOT").unwrap());
        let build = crate::gamedata_delivery::DATASET_BUILD;
        let started = std::time::Instant::now();
        let store = Store::open(build, Some(&root), &temp_dir("real-set"), &[]);
        let held = lock(&store.inner).installer.len();
        println!(
            "real set: build {build}, {held} verified files, state {}, opened in {} ms",
            store.set_state().code(),
            started.elapsed().as_millis()
        );
        assert_eq!(store.set_state(), SetState::Installer);
    }

    #[test]
    fn hex_round_trips_and_rejects_other_shapes() {
        let hash = sha256(b"x");
        assert_eq!(unhex(&hex(&hash)), Some(hash));
        for bad in ["", "zz", &"A".repeat(64), &"0".repeat(63), &"0".repeat(65)] {
            assert_eq!(unhex(bad), None, "{bad}");
        }
    }
}
