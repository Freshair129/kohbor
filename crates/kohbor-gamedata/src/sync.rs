//! One delivery round for one build and one purpose (UPDATE-006, UPDATE-007).
//!
//! A round asks the origin for the build's manifest, verifies it, and then asks for every
//! wanted file the host does not already hold. The host supplies the two things this crate
//! does not have: an [`Origin`] (its HTTPS transport to the one fixed origin) and a [`Shelf`]
//! (what it holds, in the installer folder and in its cache). Tests script both, so no rule
//! here needs a network or a disk.
//!
//! A purpose is one build with one list of wanted file kinds: the cooldown table of the
//! installed Dota build (UPDATE-006), or the text and images of the app's dataset build
//! (UPDATE-007). Each purpose has its own held manifest, also when the two builds are equal.
//!
//! Rules a round keeps:
//!
//! - A host without a data key sends nothing: every manifest would be refused.
//! - What is requested depends only on the build, the verified manifest and the shelf. Nothing
//!   the user opens or does reaches this module.
//! - A failure that concerns one file (missing at the origin, too large, a failed check) does
//!   not end the round: the other files are still requested. A failure of the route (network,
//!   deadline, another HTTP status, the shelf) ends it, so an outage is not met with up to 256
//!   more requests.
//! - Files that were verified and kept stay on the shelf whatever happens later, so the next
//!   round asks only for the rest.
//! - A manifest replaces the held one only when every wanted file of it is on the shelf: a
//!   round that fails leaves the set the host was using whole. A host that holds no manifest
//!   for the purpose yet keeps the verified one even when files are missing, so the files it
//!   did get are used and the others show their placeholder.
//! - The sequence never steps back from the newest manifest the host has verified, kept or
//!   not ([`Known::seen`]).
//!
//! The host decides when a round runs (at start with one retry, on a user action, never in a
//! draft, a pre-game or a match for UPDATE-007, never with the switch off) and turns a
//! [`Request`] into a URL under its compile-time origin. It logs [`Stop::code`] and the counts
//! only: `Debug` of a [`Request`] or a [`Round`] prints file names.

use crate::{
    check_file, name_form, verify_manifest, Cached, DataKey, FileKind, Manifest, ManifestFile,
    Reject, MAX_BUILD, MAX_MANIFEST_BYTES, MIN_BUILD,
};

/// The path prefix of this delivery layout below the origin's fixed bucket prefix.
const LAYOUT: &str = "v1";
const MANIFEST_NAME: &str = "manifest.json";

/// The only two things a host asks the origin for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request<'a> {
    /// The signed manifest of a build.
    Manifest { build: u32 },
    /// One file a verified manifest of that build names.
    File { build: u32, file: &'a ManifestFile },
}

impl Request<'_> {
    /// The object path below the origin's fixed bucket prefix: `v1/b<build>/manifest.json` or
    /// `v1/b<build>/<file name>`. It carries the build number and, for a file, the name from
    /// the manifest, and nothing else. `None` when the build is out of range or the name is
    /// not in the contract's form for that build; the host then sends nothing.
    pub fn path(&self) -> Option<String> {
        let (build, name) = match self {
            Self::Manifest { build } => (*build, MANIFEST_NAME),
            Self::File { build, file } => {
                name_form(&file.name, file.kind, u64::from(*build)).then_some(())?;
                (*build, file.name.as_str())
            }
        };
        (MIN_BUILD..=MAX_BUILD)
            .contains(&u64::from(build))
            .then(|| format!("{LAYOUT}/b{build}/{name}"))
    }

    /// The most bytes the transport may read for this request: the manifest cap, or the size
    /// the manifest declares for the file (never above the cap of its kind).
    pub fn max_bytes(&self) -> u64 {
        match self {
            Self::Manifest { .. } => MAX_MANIFEST_BYTES as u64,
            Self::File { file, .. } => file.bytes.min(file.kind.max_bytes()),
        }
    }
}

/// Why the origin gave no body. No URL, status text or body travels with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchFailure {
    /// No connection, a TLS failure or a broken response.
    Network,
    /// The request passed its deadline.
    Timeout,
    /// HTTP 404: the origin has no such object.
    NotFound,
    /// Any other HTTP status that is not a success, a redirect included.
    Http,
    /// The body is larger than [`Request::max_bytes`].
    TooLarge,
    /// The host did not send the request.
    NotSent,
}

/// The host's transport to the one fixed origin.
pub trait Origin {
    /// One GET for `request`, reading at most [`Request::max_bytes`] bytes.
    fn get(&mut self, request: &Request<'_>) -> Result<Vec<u8>, FetchFailure>;
}

/// The shelf could not keep something. The reason stays in the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShelfFailure;

/// What the host holds for one build: verified files, and one verified manifest per purpose.
pub trait Shelf {
    /// Whether verified bytes for this entry are already held: a file kept through
    /// [`Shelf::keep_file`] for an entry of the same kind and SHA-256, or bytes from the
    /// installer folder that passed [`check_file`] for this entry. A hash alone is not enough:
    /// the same bytes under another kind were never checked as this kind. A file kept earlier
    /// in a round is held for the rest of it.
    fn holds(&self, file: &ManifestFile) -> bool;
    /// Keeps a file that passed [`check_file`] for `file`. It must not replace the bytes of
    /// another entry: text and table names repeat from one publish to the next.
    fn keep_file(&mut self, file: &ManifestFile, bytes: &[u8]) -> Result<(), ShelfFailure>;
    /// Makes `manifest` the one held for the purpose `wanted`, and no other purpose. `bytes`
    /// is its transport form, signature included; the host reads it back only through
    /// [`verify_manifest`].
    fn keep_manifest(
        &mut self,
        manifest: &Manifest,
        wanted: &[FileKind],
        bytes: &[u8],
    ) -> Result<(), ShelfFailure>;
}

/// What the host knows of the manifests of one purpose before a round.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Known {
    /// The manifest the host holds and uses, if any.
    pub held: Option<Cached>,
    /// The newest manifest the host has verified, when a round ended before it could be kept
    /// ([`Stopped::seen`]). It only raises the sequence floor.
    pub seen: Option<Cached>,
}

impl Known {
    /// The manifest a fetched one may not step back from.
    fn floor(&self) -> Option<Cached> {
        match (self.held, self.seen) {
            (Some(held), Some(seen)) if seen.sequence > held.sequence => Some(seen),
            (held, seen) => held.or(seen),
        }
    }
}

/// A round that ended with every wanted file of the manifest on the shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    /// The verified manifest the host now holds for the purpose.
    pub manifest: Manifest,
    /// `false` when the host already held this manifest.
    pub new_manifest: bool,
    /// Files fetched, verified and kept in this round.
    pub fetched_files: u32,
    /// Their bytes together.
    pub fetched_bytes: u64,
}

/// Where a round stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The manifest request failed.
    Manifest(FetchFailure),
    /// A file request failed.
    File(FetchFailure),
    /// The manifest or a file failed a check.
    Rejected(Reject),
    /// The shelf could not keep a file or the manifest.
    Shelf,
}

impl Stop {
    /// Whether the round goes on to the other files after this failure.
    fn concerns_one_file(self) -> bool {
        matches!(
            self,
            Self::File(FetchFailure::NotFound | FetchFailure::TooLarge) | Self::Rejected(_)
        )
    }

    /// Stable outcome code for logs and for the reason the user sees.
    pub fn code(self) -> &'static str {
        match self {
            Self::Manifest(FetchFailure::NotFound) => "manifest_missing",
            Self::File(FetchFailure::NotFound) => "file_missing",
            Self::Manifest(failure) | Self::File(failure) => match failure {
                FetchFailure::Network => "network",
                FetchFailure::Timeout => "timeout",
                FetchFailure::NotFound | FetchFailure::Http => "http_error",
                FetchFailure::TooLarge => "too_large",
                FetchFailure::NotSent => "not_sent",
            },
            Self::Rejected(reject) => reject.code(),
            Self::Shelf => "store_failed",
        }
    }
}

/// A round that did not end with every wanted file on the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped {
    /// The first failure of the round.
    pub stop: Stop,
    /// Files fetched, verified and kept in this round. They stay on the shelf.
    pub fetched_files: u32,
    /// Their bytes together.
    pub fetched_bytes: u64,
    /// Files that failed in this round before it ended.
    pub failed_files: u32,
    /// The manifest of this round when it verified. The host passes it as [`Known::seen`] to
    /// later rounds.
    pub seen: Option<Cached>,
    /// `true` when the host held no manifest for the purpose and now holds this one, with
    /// files missing.
    pub kept_manifest: bool,
}

impl std::fmt::Display for Stopped {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.stop.code())
    }
}

impl std::error::Error for Stopped {}

/// Whether every file of the `wanted` kinds that `manifest` names is on the shelf.
pub fn complete(manifest: &Manifest, wanted: &[FileKind], shelf: &dyn Shelf) -> bool {
    manifest
        .files
        .iter()
        .filter(|file| wanted.contains(&file.kind))
        .all(|file| shelf.holds(file))
}

/// Runs one round for the purpose `build` and `wanted`: the file kinds this host uses from the
/// manifest. Files of other kinds are never requested.
pub fn sync(
    build: u32,
    wanted: &[FileKind],
    keys: &[DataKey],
    known: Known,
    origin: &mut dyn Origin,
    shelf: &mut dyn Shelf,
) -> Result<Round, Stopped> {
    let before_manifest = |stop| Stopped {
        stop,
        fetched_files: 0,
        fetched_bytes: 0,
        failed_files: 0,
        seen: None,
        kept_manifest: false,
    };
    if keys.is_empty() {
        return Err(before_manifest(Stop::Rejected(Reject::NoKey)));
    }
    let request = Request::Manifest { build };
    if request.path().is_none() {
        return Err(before_manifest(Stop::Manifest(FetchFailure::NotSent)));
    }
    let manifest_bytes = origin
        .get(&request)
        .map_err(|failure| before_manifest(Stop::Manifest(failure)))?;
    let manifest = verify_manifest(&manifest_bytes, build, known.floor().as_ref(), keys)
        .map_err(|reject| before_manifest(Stop::Rejected(reject)))?;

    let mut fetched_files = 0u32;
    let mut fetched_bytes = 0u64;
    let mut failed_files = 0u32;
    let mut first_stop = None;
    for file in &manifest.files {
        if !wanted.contains(&file.kind) || shelf.holds(file) {
            continue;
        }
        match fetch_file(build, file, origin, shelf) {
            Ok(()) => {
                fetched_files += 1;
                fetched_bytes += file.bytes;
            }
            Err(stop) => {
                failed_files += 1;
                first_stop.get_or_insert(stop);
                if !stop.concerns_one_file() {
                    break;
                }
            }
        }
    }

    let is_held = known
        .held
        .is_some_and(|held| held.body_sha256 == manifest.body_sha256);
    let mut kept_manifest = false;
    if !is_held && (first_stop.is_none() || known.held.is_none()) {
        match shelf.keep_manifest(&manifest, wanted, &manifest_bytes) {
            Ok(()) => kept_manifest = true,
            Err(ShelfFailure) => {
                first_stop.get_or_insert(Stop::Shelf);
            }
        }
    }
    match first_stop {
        None => Ok(Round {
            manifest,
            new_manifest: kept_manifest,
            fetched_files,
            fetched_bytes,
        }),
        Some(stop) => Err(Stopped {
            stop,
            fetched_files,
            fetched_bytes,
            failed_files,
            seen: Some(Cached::from(&manifest)),
            kept_manifest,
        }),
    }
}

/// Fetches, checks and keeps one file of a verified manifest.
fn fetch_file(
    build: u32,
    file: &ManifestFile,
    origin: &mut dyn Origin,
    shelf: &mut dyn Shelf,
) -> Result<(), Stop> {
    let request = Request::File { build, file };
    if request.path().is_none() {
        return Err(Stop::File(FetchFailure::NotSent));
    }
    let bytes = origin.get(&request).map_err(Stop::File)?;
    check_file(file, build, &bytes).map_err(Stop::Rejected)?;
    shelf
        .keep_file(file, &bytes)
        .map_err(|ShelfFailure| Stop::Shelf)
}
