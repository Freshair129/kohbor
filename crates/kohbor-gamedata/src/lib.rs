//! Game-data delivery checks (UPDATE-006, UPDATE-007).
//!
//! The native host fetches, per build, one signed manifest and the files it names from one
//! fixed public origin. This crate is the part of that route that decides what may be used:
//! it parses a manifest strictly, rebuilds its signed body, verifies the signature and checks
//! every delivered file. It has no network, no file system and no clock, so every rule here is
//! tested with in-memory bytes.
//!
//! Sources: `contracts/game-data-manifest.schema.json` (the wire contract and the signed-body
//! rule), `contracts/requirements.json` UPDATE-006 and UPDATE-007 (limits and failure
//! behaviour), `docs/security/SECURITY-PRIVACY.md` "Kohbor game data delivery".
//!
//! Order of [`verify_manifest`]: size cap, JSON, signature, strict contract, requested build,
//! sequence. Nothing of a manifest is trusted before its signature verifies, and a manifest is
//! accepted or rejected whole.
//!
//! What the signature covers is the signed body, not the bytes on the wire: white space,
//! member order, string escapes and a repeated member name (the last one is read) may differ
//! between two transport forms of one manifest. A host identifies a manifest by
//! [`Manifest::body_sha256`], never by a hash of the fetched bytes.
//!
//! What this crate cannot see: an old manifest that is served for ever, or served again after
//! the host lost its cache, still verifies. The sequence only stops a step back from what the
//! host holds.
//!
//! Keys: the caller passes the trusted [`DataKey`]s. This crate compiles in no key. A host
//! that holds no key rejects every manifest with [`Reject::NoKey`].
//!
//! [`sync`] runs one delivery round over a transport and a store that the host supplies.

pub mod sync;

use minisign_verify::{Error as MinisignError, PublicKey, Signature};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// `schema` of the only manifest version this crate accepts.
pub const SCHEMA: &str = "kohbor.game-data-manifest/1";
/// Cap of a manifest body (UPDATE-006, UPDATE-007).
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// Cap of one cooldown table (UPDATE-006).
pub const MAX_NUMBERS_BYTES: u64 = 256 * 1024;
/// Cap of the text file (UPDATE-007).
pub const MAX_TEXT_BYTES: u64 = 1024 * 1024;
/// Cap of one image (UPDATE-007).
pub const MAX_IMAGE_BYTES: u64 = 512 * 1024;
/// Most files one manifest may name (UPDATE-007).
pub const MAX_FILES: usize = 256;
/// Most bytes all files of one manifest may declare together (UPDATE-007).
pub const MAX_BUILD_BYTES: u64 = 8 * 1024 * 1024;

const MIN_BUILD: u64 = 1;
const MAX_BUILD: u64 = 999_999;
const MAX_SEQUENCE: u64 = 2_147_483_647;
const MAX_UNIT_ID_CHARS: usize = 96;
const MAX_MINISIG_BYTES: usize = 1024;
const MAX_DEPTH: usize = 6;
const IMAGE_PREFIX: &str = "images/";
const IMAGE_SUFFIX: &str = "__portrait_landscape.png";
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Why a manifest or a file was refused. [`Reject::code`] is the stable outcome code for logs
/// and for the reason the user sees; it never carries a URL, a file name or file content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// The manifest body is larger than [`MAX_MANIFEST_BYTES`].
    ManifestTooLarge,
    /// The manifest is not JSON, or not a JSON object.
    NotJson,
    /// A value outside the signed-body rule: a float, a negative number, a boolean, null, a
    /// string with a character outside the allowed ASCII set, or nesting that is too deep.
    BodyForm,
    /// The `signature` member is missing or not in the contract's form.
    SignatureForm,
    /// The host holds no data key.
    NoKey,
    /// The signature names a key the host does not hold.
    UnknownKey,
    /// The signature does not verify, or is a legacy (not prehashed) signature.
    BadSignature,
    /// A member is missing, unknown or of the wrong type or range.
    Contract,
    /// A file entry breaks the contract: name, kind, hash form or size cap.
    FileEntry,
    /// Two files share one name.
    DuplicateFile,
    /// The files declare more than [`MAX_BUILD_BYTES`] together.
    TotalTooLarge,
    /// The manifest is for another build than the one requested.
    OtherBuild,
    /// The sequence is lower than the one the host has cached.
    LowerSequence,
    /// The sequence equals the cached one but the signed body differs. A publisher never
    /// reuses a sequence, so the cached manifest stays.
    SequenceReused,
    /// A delivered file has another length than its entry declares.
    FileSize,
    /// A delivered file has another SHA-256 than its entry declares.
    FileHash,
    /// A text or table file is not a JSON object.
    FileNotJson,
    /// A text or table file is for another build.
    FileOtherBuild,
    /// An image is not a PNG.
    NotPng,
}

impl Reject {
    /// Stable outcome code.
    pub fn code(self) -> &'static str {
        match self {
            Self::ManifestTooLarge => "manifest_too_large",
            Self::NotJson => "manifest_not_json",
            Self::BodyForm => "manifest_body_form",
            Self::SignatureForm => "signature_form",
            Self::NoKey => "no_data_key",
            Self::UnknownKey => "unknown_key",
            Self::BadSignature => "bad_signature",
            Self::Contract => "manifest_contract",
            Self::FileEntry => "file_entry",
            Self::DuplicateFile => "duplicate_file",
            Self::TotalTooLarge => "total_too_large",
            Self::OtherBuild => "other_build",
            Self::LowerSequence => "lower_sequence",
            Self::SequenceReused => "sequence_reused",
            Self::FileSize => "file_size",
            Self::FileHash => "file_hash",
            Self::FileNotJson => "file_not_json",
            Self::FileOtherBuild => "file_other_build",
            Self::NotPng => "not_png",
        }
    }
}

impl std::fmt::Display for Reject {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Reject {}

/// A trusted minisign public key for game data. It is separate from the release-signing key
/// (owner decision, DEC-GAMEDATA-TEXT-IMAGES-20261221).
pub struct DataKey(PublicKey);

impl DataKey {
    /// Reads the Base64 line of a minisign public key file. `None` when it is not one.
    pub fn from_base64(public_key: &str) -> Option<Self> {
        PublicKey::from_base64(public_key.trim()).ok().map(Self)
    }
}

/// What a file is, and so which cap and which content check apply to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A cooldown table, `cooldowns-b<build>.numbers.json` (UPDATE-006).
    Numbers,
    /// The names and descriptions of the Game Data page, `gamedata-b<build>.text.json`.
    Text,
    /// One portrait, `images/<unit id>__portrait_landscape.png`.
    Image,
}

impl FileKind {
    fn parse(kind: &str) -> Option<Self> {
        match kind {
            "numbers" => Some(Self::Numbers),
            "text" => Some(Self::Text),
            "image" => Some(Self::Image),
            _ => None,
        }
    }

    /// The most bytes one file of this kind may have.
    pub fn max_bytes(self) -> u64 {
        match self {
            Self::Numbers => MAX_NUMBERS_BYTES,
            Self::Text => MAX_TEXT_BYTES,
            Self::Image => MAX_IMAGE_BYTES,
        }
    }
}

/// One file a verified manifest names. Entries come from [`verify_manifest`]; an entry built
/// by hand has passed none of the name, kind and cap rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    /// The name below the build's folder; already checked against the contract's patterns.
    pub name: String,
    pub kind: FileKind,
    pub sha256: [u8; 32],
    pub bytes: u64,
}

impl ManifestFile {
    /// The unit id of an image entry, `None` for the other kinds.
    pub fn unit_id(&self) -> Option<&str> {
        (self.kind == FileKind::Image)
            .then(|| image_unit_id(&self.name))
            .flatten()
    }
}

/// A manifest whose signature verified and whose every member met the contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub build: u32,
    pub sequence: u32,
    /// Informational; no decision is made from it.
    pub published_at: String,
    pub files: Vec<ManifestFile>,
    /// SHA-256 of the signed body: the identity of this manifest.
    pub body_sha256: [u8; 32],
}

/// What the host remembers of the manifest it already holds for a build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cached {
    pub sequence: u32,
    pub body_sha256: [u8; 32],
}

impl From<&Manifest> for Cached {
    fn from(manifest: &Manifest) -> Self {
        Self {
            sequence: manifest.sequence,
            body_sha256: manifest.body_sha256,
        }
    }
}

impl Manifest {
    /// The files of one kind, in manifest order.
    pub fn files_of(&self, kind: FileKind) -> impl Iterator<Item = &ManifestFile> {
        self.files.iter().filter(move |file| file.kind == kind)
    }
}

/// Verifies a fetched manifest. `requested_build` is the build the host asked for; `cached`
/// describes the manifest the host already holds for that build, if any.
pub fn verify_manifest(
    bytes: &[u8],
    requested_build: u32,
    cached: Option<&Cached>,
    keys: &[DataKey],
) -> Result<Manifest, Reject> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(Reject::ManifestTooLarge);
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Reject::NotJson)?;
    let Value::Object(mut members) = value else {
        return Err(Reject::NotJson);
    };

    let signature = read_signature(members.remove("signature"))?;
    let body = signed_body(&members)?;
    verify_signature(&body, &signature, keys)?;

    let manifest = read_manifest(&members, sha256(&body))?;
    if manifest.build != requested_build {
        return Err(Reject::OtherBuild);
    }
    if let Some(cached) = cached {
        if manifest.sequence < cached.sequence {
            return Err(Reject::LowerSequence);
        }
        if manifest.sequence == cached.sequence && manifest.body_sha256 != cached.body_sha256 {
            return Err(Reject::SequenceReused);
        }
    }
    Ok(manifest)
}

/// The bytes a manifest's signature covers: the members without `signature`, as UTF-8 JSON
/// with the members of every object sorted by name, array order kept, no whitespace and
/// integers in plain decimal. The signing tool must produce the same bytes.
pub fn signed_body(members: &Map<String, Value>) -> Result<Vec<u8>, Reject> {
    let mut out = Vec::with_capacity(1024);
    write_object(members, &mut out, 0)?;
    Ok(out)
}

/// Checks one delivered file against its entry: length, then SHA-256, then content by kind.
/// `build` is the build of the verified manifest the entry came from. The caller reads at most
/// `entry.bytes` plus one byte from the transport, so an oversized body is cut off there and
/// fails the length check here.
pub fn check_file(entry: &ManifestFile, build: u32, bytes: &[u8]) -> Result<(), Reject> {
    if u64::try_from(bytes.len()).ok() != Some(entry.bytes) {
        return Err(Reject::FileSize);
    }
    if sha256(bytes) != entry.sha256 {
        return Err(Reject::FileHash);
    }
    match entry.kind {
        FileKind::Image => {
            if !bytes.starts_with(&PNG_MAGIC) {
                return Err(Reject::NotPng);
            }
        }
        FileKind::Text | FileKind::Numbers => {
            let value: Value = serde_json::from_slice(bytes).map_err(|_| Reject::FileNotJson)?;
            let object = value.as_object().ok_or(Reject::FileNotJson)?;
            if object.get("build").and_then(Value::as_u64) != Some(u64::from(build)) {
                return Err(Reject::FileOtherBuild);
            }
        }
    }
    Ok(())
}

/// SHA-256 of `bytes`.
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

// ---------------------------------------------------------------------------------------------
// Signed body

fn body_string(text: &str) -> bool {
    text.bytes()
        .all(|byte| (0x20..=0x7E).contains(&byte) && byte != b'"' && byte != b'\\')
}

fn write_string(text: &str, out: &mut Vec<u8>) -> Result<(), Reject> {
    if !body_string(text) {
        return Err(Reject::BodyForm);
    }
    out.push(b'"');
    out.extend_from_slice(text.as_bytes());
    out.push(b'"');
    Ok(())
}

fn write_object(
    members: &Map<String, Value>,
    out: &mut Vec<u8>,
    depth: usize,
) -> Result<(), Reject> {
    if depth > MAX_DEPTH {
        return Err(Reject::BodyForm);
    }
    let mut names: Vec<&String> = members.keys().collect();
    names.sort_unstable();
    out.push(b'{');
    for (index, name) in names.into_iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_string(name, out)?;
        out.push(b':');
        write_value(&members[name.as_str()], out, depth + 1)?;
    }
    out.push(b'}');
    Ok(())
}

fn write_value(value: &Value, out: &mut Vec<u8>, depth: usize) -> Result<(), Reject> {
    if depth > MAX_DEPTH {
        return Err(Reject::BodyForm);
    }
    match value {
        Value::String(text) => write_string(text, out),
        Value::Number(number) => {
            let integer = number.as_u64().ok_or(Reject::BodyForm)?;
            out.extend_from_slice(integer.to_string().as_bytes());
            Ok(())
        }
        Value::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_value(item, out, depth + 1)?;
            }
            out.push(b']');
            Ok(())
        }
        Value::Object(members) => write_object(members, out, depth),
        Value::Null | Value::Bool(_) => Err(Reject::BodyForm),
    }
}

// ---------------------------------------------------------------------------------------------
// Signature

fn read_signature(member: Option<Value>) -> Result<Signature, Reject> {
    let Some(Value::Object(signature)) = member else {
        return Err(Reject::SignatureForm);
    };
    if signature.len() != 2 || signature.get("format").and_then(Value::as_str) != Some("minisign") {
        return Err(Reject::SignatureForm);
    }
    let minisig = signature
        .get("minisig")
        .and_then(Value::as_str)
        .filter(|text| text.len() <= MAX_MINISIG_BYTES && minisig_form(text))
        .ok_or(Reject::SignatureForm)?;
    Signature::decode(minisig).map_err(|_| Reject::SignatureForm)
}

/// The contract's pattern for `signature.minisig`: four lines joined by line feeds, with an
/// optional last line feed.
fn minisig_form(text: &str) -> bool {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let lines: Vec<&str> = text.split('\n').collect();
    let [untrusted, signature, trusted, global] = lines.as_slice() else {
        return false;
    };
    comment(untrusted, "untrusted comment: ")
        && base64_line(signature, 99, "=")
        && comment(trusted, "trusted comment: ")
        && base64_line(global, 86, "==")
}

fn comment(line: &str, prefix: &str) -> bool {
    line.strip_prefix(prefix).is_some_and(|rest| {
        rest.len() <= 200 && rest.bytes().all(|byte| (0x20..=0x7E).contains(&byte))
    })
}

fn base64_line(line: &str, chars: usize, padding: &str) -> bool {
    line.strip_suffix(padding).is_some_and(|data| {
        data.len() == chars
            && data
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/')
    })
}

fn verify_signature(body: &[u8], signature: &Signature, keys: &[DataKey]) -> Result<(), Reject> {
    if keys.is_empty() {
        return Err(Reject::NoKey);
    }
    let mut outcome = Reject::UnknownKey;
    for key in keys {
        match key.0.verify(body, signature, false) {
            Ok(()) => return Ok(()),
            Err(MinisignError::UnexpectedKeyId) => {}
            Err(_) => outcome = Reject::BadSignature,
        }
    }
    Err(outcome)
}

// ---------------------------------------------------------------------------------------------
// Contract

fn integer(members: &Map<String, Value>, name: &str, min: u64, max: u64) -> Option<u64> {
    members
        .get(name)
        .and_then(Value::as_u64)
        .filter(|value| (min..=max).contains(value))
}

fn read_manifest(members: &Map<String, Value>, body_sha256: [u8; 32]) -> Result<Manifest, Reject> {
    const MEMBERS: [&str; 5] = ["build", "files", "published_at", "schema", "sequence"];
    if members.len() != MEMBERS.len() || !MEMBERS.iter().all(|name| members.contains_key(*name)) {
        return Err(Reject::Contract);
    }
    if members.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        return Err(Reject::Contract);
    }
    let build = integer(members, "build", MIN_BUILD, MAX_BUILD).ok_or(Reject::Contract)?;
    let sequence = integer(members, "sequence", 1, MAX_SEQUENCE).ok_or(Reject::Contract)?;
    let published_at = members
        .get("published_at")
        .and_then(Value::as_str)
        .filter(|text| utc_form(text))
        .ok_or(Reject::Contract)?;
    let entries = members
        .get("files")
        .and_then(Value::as_array)
        .filter(|entries| (1..=MAX_FILES).contains(&entries.len()))
        .ok_or(Reject::Contract)?;

    let mut files: Vec<ManifestFile> = Vec::with_capacity(entries.len());
    let mut total: u64 = 0;
    for entry in entries {
        let file = read_file(entry, build)?;
        if files.iter().any(|seen| seen.name == file.name) {
            return Err(Reject::DuplicateFile);
        }
        total += file.bytes;
        files.push(file);
    }
    if total > MAX_BUILD_BYTES {
        return Err(Reject::TotalTooLarge);
    }

    Ok(Manifest {
        // Both ranges fit u32: checked by `integer` above.
        build: build as u32,
        sequence: sequence as u32,
        published_at: published_at.to_owned(),
        files,
        body_sha256,
    })
}

fn read_file(entry: &Value, build: u64) -> Result<ManifestFile, Reject> {
    let entry = entry.as_object().ok_or(Reject::FileEntry)?;
    if entry.len() != 4 {
        return Err(Reject::FileEntry);
    }
    let kind = entry
        .get("kind")
        .and_then(Value::as_str)
        .and_then(FileKind::parse)
        .ok_or(Reject::FileEntry)?;
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| name_form(name, kind, build))
        .ok_or(Reject::FileEntry)?;
    let sha256 = entry
        .get("sha256")
        .and_then(Value::as_str)
        .and_then(hex32)
        .ok_or(Reject::FileEntry)?;
    let bytes = integer(entry, "bytes", 1, kind.max_bytes()).ok_or(Reject::FileEntry)?;
    Ok(ManifestFile {
        name: name.to_owned(),
        kind,
        sha256,
        bytes,
    })
}

/// A file name must be the one name its kind allows for the manifest's own build, so a
/// manifest cannot name a file of another build or a path outside its folder.
fn name_form(name: &str, kind: FileKind, build: u64) -> bool {
    match kind {
        FileKind::Numbers => name == format!("cooldowns-b{build}.numbers.json"),
        FileKind::Text => name == format!("gamedata-b{build}.text.json"),
        FileKind::Image => image_unit_id(name).is_some(),
    }
}

fn image_unit_id(name: &str) -> Option<&str> {
    name.strip_prefix(IMAGE_PREFIX)?
        .strip_suffix(IMAGE_SUFFIX)
        .filter(|unit_id| {
            !unit_id.is_empty()
                && unit_id.len() <= MAX_UNIT_ID_CHARS
                && unit_id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        })
}

fn hex32(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, pair) in bytes.chunks_exact(2).enumerate() {
        out[index] = hex_nibble(pair[0])? << 4 | hex_nibble(pair[1])?;
    }
    Some(out)
}

/// Lower-case hexadecimal only, as the contract states.
fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ` by form only; the value is informational.
fn utc_form(text: &str) -> bool {
    const FORM: &[u8; 20] = b"dddd-dd-ddTdd:dd:ddZ";
    let bytes = text.as_bytes();
    bytes.len() == FORM.len()
        && bytes
            .iter()
            .zip(FORM.iter())
            .all(|(byte, form)| match form {
                b'd' => byte.is_ascii_digit(),
                other => byte == other,
            })
}
