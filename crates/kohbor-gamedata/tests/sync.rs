//! Synthetic tests of the delivery round (UPDATE-006, UPDATE-007).
//!
//! The origin and the shelf are scripted in memory. The signed manifests and file bodies come
//! from `tests/vectors/manifest-vectors.json` (TEST keys, trusted by nothing). No test touches
//! the network or the file system.

use std::collections::HashMap;

use kohbor_gamedata::sync::{
    complete, sync, FetchFailure, Known, Origin, Request, Round, Shelf, ShelfFailure, Stop, Stopped,
};
use kohbor_gamedata::{
    sha256, verify_manifest, Cached, DataKey, FileKind, Manifest, ManifestFile, Reject,
    MAX_IMAGE_BYTES, MAX_MANIFEST_BYTES,
};
use serde_json::Value;

const VECTORS: &str = include_str!("vectors/manifest-vectors.json");
const BUILD: u32 = 6997;
const MANIFEST: &str = "v1/b6997/manifest.json";
const TEXT: &str = "v1/b6997/gamedata-b6997.text.json";
const NUMBERS: &str = "v1/b6997/cooldowns-b6997.numbers.json";
const KOBOLD: &str = "v1/b6997/images/npc_dota_neutral_kobold__portrait_landscape.png";
const ALPHA_WOLF: &str = "v1/b6997/images/npc_dota_neutral_alpha_wolf__portrait_landscape.png";
const TEXT_AND_IMAGES: [FileKind; 2] = [FileKind::Text, FileKind::Image];

fn vectors() -> Value {
    serde_json::from_str(VECTORS).expect("vectors are JSON")
}

fn test_keys(vectors: &Value) -> Vec<DataKey> {
    vec![DataKey::from_base64(vectors["test_public_key"].as_str().unwrap()).expect("test key")]
}

fn case_manifest(vectors: &Value, name: &str) -> Vec<u8> {
    vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == name)
        .unwrap_or_else(|| panic!("no case {name}"))["manifest"]
        .as_str()
        .unwrap()
        .as_bytes()
        .to_vec()
}

/// File bodies of a vector section by object path: JSON files as text, images as hex.
fn bodies(files: &Value) -> HashMap<String, Vec<u8>> {
    files
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, body)| {
            let body = body.as_str().unwrap();
            let bytes = if name.ends_with(".png") {
                (0..body.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&body[at..at + 2], 16).unwrap())
                    .collect()
            } else {
                body.as_bytes().to_vec()
            };
            (format!("v1/b{BUILD}/{name}"), bytes)
        })
        .collect()
}

/// An origin that answers from a script and records every path it was asked for.
struct Scripted {
    manifest: Result<Vec<u8>, FetchFailure>,
    files: HashMap<String, Vec<u8>>,
    failing: HashMap<&'static str, FetchFailure>,
    asked: Vec<String>,
}

impl Scripted {
    fn publish(section: &Value, manifest: Vec<u8>) -> Self {
        Self {
            manifest: Ok(manifest),
            files: bodies(&section["files"]),
            failing: HashMap::new(),
            asked: Vec::new(),
        }
    }

    /// The first publish of the vectors: sequence 5.
    fn base(vectors: &Value) -> Self {
        Self::publish(vectors, case_manifest(vectors, "valid"))
    }

    /// A later publish of the same build: sequence 6.
    fn next(vectors: &Value) -> Self {
        let section = &vectors["next"];
        Self::publish(
            section,
            section["manifest"].as_str().unwrap().as_bytes().to_vec(),
        )
    }

    /// A publish whose files match their size and hash and fail their content check: sequence 7.
    fn broken(vectors: &Value) -> Self {
        let section = &vectors["broken"];
        Self::publish(
            section,
            section["manifest"].as_str().unwrap().as_bytes().to_vec(),
        )
    }
}

impl Origin for Scripted {
    fn get(&mut self, request: &Request<'_>) -> Result<Vec<u8>, FetchFailure> {
        let path = request
            .path()
            .expect("the round builds valid requests only");
        self.asked.push(path.clone());
        if let Some(failure) = self.failing.get(path.as_str()) {
            return Err(*failure);
        }
        match request {
            Request::Manifest { .. } => self.manifest.clone(),
            Request::File { .. } => self.files.get(&path).cloned().ok_or(FetchFailure::NotFound),
        }
    }
}

/// A shelf in memory: files by kind and SHA-256, and one held manifest per purpose.
#[derive(Default)]
struct Memory {
    files: Vec<(FileKind, [u8; 32])>,
    manifests: Vec<(Vec<FileKind>, Manifest, Vec<u8>)>,
    refuse_files: bool,
    refuse_manifest: bool,
}

impl Memory {
    fn manifest(&self, wanted: &[FileKind]) -> Option<&(Vec<FileKind>, Manifest, Vec<u8>)> {
        self.manifests
            .iter()
            .find(|(purpose, _, _)| purpose == wanted)
    }

    fn held(&self, wanted: &[FileKind]) -> Option<Cached> {
        self.manifest(wanted)
            .map(|(_, manifest, _)| Cached::from(manifest))
    }

    fn holding(kind: FileKind, bytes: &[u8]) -> Self {
        Self {
            files: vec![(kind, sha256(bytes))],
            ..Self::default()
        }
    }

    fn is_empty(&self) -> bool {
        self.files.is_empty() && self.manifests.is_empty()
    }
}

impl Shelf for Memory {
    fn holds(&self, file: &ManifestFile) -> bool {
        self.files.contains(&(file.kind, file.sha256))
    }

    fn keep_file(&mut self, file: &ManifestFile, bytes: &[u8]) -> Result<(), ShelfFailure> {
        if self.refuse_files {
            return Err(ShelfFailure);
        }
        assert_eq!(
            sha256(bytes),
            file.sha256,
            "only verified bytes reach the shelf"
        );
        self.files.push((file.kind, file.sha256));
        Ok(())
    }

    fn keep_manifest(
        &mut self,
        manifest: &Manifest,
        wanted: &[FileKind],
        bytes: &[u8],
    ) -> Result<(), ShelfFailure> {
        if self.refuse_manifest {
            return Err(ShelfFailure);
        }
        self.manifests.retain(|(purpose, _, _)| purpose != wanted);
        self.manifests
            .push((wanted.to_vec(), manifest.clone(), bytes.to_vec()));
        Ok(())
    }
}

/// One round with what the shelf holds for the purpose and nothing seen beyond it.
fn round(
    wanted: &[FileKind],
    keys: &[DataKey],
    origin: &mut Scripted,
    shelf: &mut Memory,
) -> Result<Round, Stopped> {
    let known = Known {
        held: shelf.held(wanted),
        seen: None,
    };
    sync(BUILD, wanted, keys, known, origin, shelf)
}

fn stop(result: Result<Round, Stopped>) -> Stopped {
    result.expect_err("the round does not complete")
}

#[test]
fn a_first_round_fetches_the_manifest_and_every_wanted_file() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut origin = Scripted::base(&vectors);
    let mut shelf = Memory::default();

    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).expect("a full round");

    assert_eq!(origin.asked, [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
    assert!(done.new_manifest);
    assert_eq!((done.fetched_files, done.fetched_bytes), (3, 75));
    assert_eq!(done.manifest.sequence, 5);
    let (_, held, transport_form) = shelf
        .manifest(&TEXT_AND_IMAGES)
        .expect("the manifest is kept");
    assert_eq!(held, &done.manifest);
    assert_eq!(transport_form, &case_manifest(&vectors, "valid"));
    assert_eq!(
        verify_manifest(transport_form, BUILD, None, &keys).as_ref(),
        Ok(held),
        "the kept bytes verify again"
    );
    assert!(complete(&done.manifest, &TEXT_AND_IMAGES, &shelf));
    assert!(!complete(&done.manifest, &[FileKind::Numbers], &shelf));
}

#[test]
fn a_round_with_everything_held_asks_for_the_manifest_only() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut shelf = Memory::default();
    round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::base(&vectors),
        &mut shelf,
    )
    .unwrap();
    shelf.refuse_manifest = true;

    let mut origin = Scripted::base(&vectors);
    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).expect("nothing to do");
    assert_eq!(origin.asked, [MANIFEST]);
    assert!(
        !done.new_manifest,
        "the held manifest is not kept a second time"
    );
    assert_eq!((done.fetched_files, done.fetched_bytes), (0, 0));

    // The same manifest in another transport form is still the held one.
    let value: Value = serde_json::from_slice(&case_manifest(&vectors, "valid")).unwrap();
    let mut origin = Scripted::base(&vectors);
    origin.manifest = Ok(serde_json::to_vec(&value).unwrap());
    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).expect("the same manifest");
    assert!(!done.new_manifest);
    assert_eq!(origin.asked, [MANIFEST]);
}

#[test]
fn a_file_the_host_already_holds_is_not_requested() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let kobold = bodies(&vectors["files"])[KOBOLD].clone();
    // As when the installer folder carries that portrait.
    let mut shelf = Memory::holding(FileKind::Image, &kobold);
    let mut origin = Scripted::base(&vectors);

    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).unwrap();

    assert_eq!(origin.asked, [MANIFEST, TEXT, ALPHA_WOLF]);
    assert_eq!((done.fetched_files, done.fetched_bytes), (2, 50));
    assert!(complete(&done.manifest, &TEXT_AND_IMAGES, &shelf));
}

#[test]
fn the_same_bytes_held_under_another_kind_do_not_count() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let kobold = bodies(&vectors["files"])[KOBOLD].clone();
    let mut shelf = Memory::holding(FileKind::Text, &kobold);
    let mut origin = Scripted::base(&vectors);

    round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).unwrap();

    assert_eq!(origin.asked, [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
}

#[test]
fn the_wanted_kinds_select_what_is_requested() {
    let vectors = vectors();
    let keys = test_keys(&vectors);

    let mut origin = Scripted::base(&vectors);
    let done = round(
        &[FileKind::Numbers],
        &keys,
        &mut origin,
        &mut Memory::default(),
    )
    .unwrap();
    assert_eq!(origin.asked, [MANIFEST, NUMBERS]);
    assert_eq!((done.fetched_files, done.fetched_bytes), (1, 26));

    let mut origin = Scripted::base(&vectors);
    let mut shelf = Memory::default();
    let done = round(&[], &keys, &mut origin, &mut shelf).unwrap();
    assert_eq!(origin.asked, [MANIFEST]);
    assert_eq!(done.fetched_files, 0);
    assert!(shelf.files.is_empty());

    // A file of a kind that is not wanted may be missing at the origin.
    let mut origin = Scripted::base(&vectors);
    origin.files.remove(NUMBERS);
    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut Memory::default());
    assert_eq!(done.map(|done| done.fetched_files), Ok(3));
}

#[test]
fn each_purpose_has_its_own_held_manifest() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut shelf = Memory::default();
    let first = round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::base(&vectors),
        &mut shelf,
    )
    .unwrap();

    // The table purpose of the same build moves on to a later publish.
    let mut origin = Scripted::next(&vectors);
    let tables = round(&[FileKind::Numbers], &keys, &mut origin, &mut shelf).unwrap();
    assert_eq!(origin.asked, [MANIFEST, NUMBERS]);
    assert_eq!(tables.manifest.sequence, 6);
    assert_eq!(
        shelf.held(&[FileKind::Numbers]).map(|held| held.sequence),
        Some(6)
    );

    // The text and image purpose still holds its complete set of the first publish.
    let (_, held, _) = shelf.manifest(&TEXT_AND_IMAGES).unwrap();
    assert_eq!(held, &first.manifest);
    assert!(complete(held, &TEXT_AND_IMAGES, &shelf));

    // Its own round then moves it on.
    let mut origin = Scripted::next(&vectors);
    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).unwrap();
    assert_eq!(origin.asked, [MANIFEST, TEXT, ALPHA_WOLF]);
    assert!(done.new_manifest);
    assert_eq!(shelf.manifests.len(), 2);
}

#[test]
fn a_later_publish_fetches_only_what_the_host_does_not_hold() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut shelf = Memory::default();
    round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::base(&vectors),
        &mut shelf,
    )
    .unwrap();

    let mut origin = Scripted::next(&vectors);
    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).expect("the next publish");

    // The kobold portrait is unchanged, and the new harpy scout entry has its bytes.
    assert_eq!(origin.asked, [MANIFEST, TEXT, ALPHA_WOLF]);
    assert!(done.new_manifest);
    assert_eq!(done.manifest.sequence, 6);
    assert_eq!(done.manifest.files_of(FileKind::Image).count(), 3);
    assert_eq!(done.fetched_files, 2);
    assert_eq!(
        shelf.held(&TEXT_AND_IMAGES).map(|held| held.sequence),
        Some(6)
    );
    assert!(complete(&done.manifest, &TEXT_AND_IMAGES, &shelf));
}

#[test]
fn two_entries_with_the_same_bytes_are_requested_once() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut origin = Scripted::next(&vectors);
    let mut shelf = Memory::default();

    let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).unwrap();

    // The harpy scout portrait has the bytes of the kobold portrait fetched just before it.
    assert_eq!(origin.asked, [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
    assert_eq!(done.fetched_files, 3);
    assert!(complete(&done.manifest, &TEXT_AND_IMAGES, &shelf));
}

#[test]
fn a_host_without_a_key_sends_nothing() {
    let vectors = vectors();
    let mut origin = Scripted::base(&vectors);
    let mut shelf = Memory::default();

    let stopped = stop(round(&TEXT_AND_IMAGES, &[], &mut origin, &mut shelf));

    assert_eq!(stopped.stop, Stop::Rejected(Reject::NoKey));
    assert_eq!(stopped.stop.code(), "no_data_key");
    assert!(origin.asked.is_empty());
    assert!(shelf.is_empty());
}

#[test]
fn a_build_out_of_range_sends_nothing() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    for build in [0, 1_000_000, u32::MAX] {
        let mut origin = Scripted::base(&vectors);
        let mut shelf = Memory::default();
        let stopped = stop(sync(
            build,
            &TEXT_AND_IMAGES,
            &keys,
            Known::default(),
            &mut origin,
            &mut shelf,
        ));
        assert_eq!(
            stopped.stop,
            Stop::Manifest(FetchFailure::NotSent),
            "{build}"
        );
        assert!(origin.asked.is_empty(), "{build}");
    }
}

#[test]
fn a_failed_manifest_request_ends_the_round_with_its_code() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    for (failure, code) in [
        (FetchFailure::Network, "network"),
        (FetchFailure::Timeout, "timeout"),
        (FetchFailure::NotFound, "manifest_missing"),
        (FetchFailure::Http, "http_error"),
        (FetchFailure::TooLarge, "too_large"),
        (FetchFailure::NotSent, "not_sent"),
    ] {
        let mut origin = Scripted::base(&vectors);
        origin.manifest = Err(failure);
        let mut shelf = Memory::default();

        let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));

        assert_eq!(stopped.stop, Stop::Manifest(failure));
        assert_eq!(stopped.stop.code(), code);
        assert_eq!(stopped.to_string(), code);
        assert_eq!(stopped.seen, None, "{code}");
        assert_eq!(origin.asked, [MANIFEST], "{code}");
        assert!(shelf.is_empty(), "{code}");
    }
}

#[test]
fn a_refused_manifest_requests_no_file() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let other_key =
        vec![DataKey::from_base64(vectors["other_test_public_key"].as_str().unwrap()).unwrap()];
    let base = verify_manifest(&case_manifest(&vectors, "valid"), BUILD, None, &keys).unwrap();
    let held = |cached| Known {
        held: Some(cached),
        seen: None,
    };
    let newer = Cached {
        sequence: base.sequence + 1,
        ..Cached::from(&base)
    };
    let another_body = Cached {
        body_sha256: [7; 32],
        ..Cached::from(&base)
    };
    let mut too_large = case_manifest(&vectors, "valid");
    too_large.resize(MAX_MANIFEST_BYTES + 1, b' ');
    let valid = || case_manifest(&vectors, "valid");
    let wrong_key = case_manifest(&vectors, "signed_by_wrong_key_with_known_id");

    type Refusal<'a> = (&'a str, Vec<u8>, u32, &'a [DataKey], Known);
    let refusals: [Refusal<'_>; 6] = [
        ("unknown_key", valid(), BUILD, &other_key, Known::default()),
        ("bad_signature", wrong_key, BUILD, &keys, Known::default()),
        ("other_build", valid(), BUILD + 1, &keys, Known::default()),
        ("lower_sequence", valid(), BUILD, &keys, held(newer)),
        ("sequence_reused", valid(), BUILD, &keys, held(another_body)),
        (
            "manifest_too_large",
            too_large,
            BUILD,
            &keys,
            Known::default(),
        ),
    ];
    for (code, manifest, build, keys, known) in refusals {
        let mut origin = Scripted::base(&vectors);
        origin.manifest = Ok(manifest);
        let mut shelf = Memory::default();

        let stopped = stop(sync(
            build,
            &TEXT_AND_IMAGES,
            keys,
            known,
            &mut origin,
            &mut shelf,
        ));

        assert_eq!(stopped.stop.code(), code);
        assert!(matches!(stopped.stop, Stop::Rejected(_)), "{code}");
        assert_eq!(stopped.seen, None, "{code}");
        assert_eq!(origin.asked.len(), 1, "{code}");
        assert!(shelf.is_empty(), "{code}");
    }
}

#[test]
fn a_failure_of_the_route_ends_the_round_and_the_next_round_asks_for_the_rest() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    for (failure, code) in [
        (FetchFailure::Network, "network"),
        (FetchFailure::Timeout, "timeout"),
        (FetchFailure::Http, "http_error"),
        (FetchFailure::NotSent, "not_sent"),
    ] {
        let mut shelf = Memory::default();
        let mut origin = Scripted::base(&vectors);
        origin.failing.insert(KOBOLD, failure);

        let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));

        assert_eq!(stopped.stop, Stop::File(failure));
        assert_eq!(stopped.stop.code(), code);
        assert_eq!(
            (stopped.fetched_files, stopped.fetched_bytes),
            (1, 25),
            "{code}"
        );
        assert_eq!(stopped.failed_files, 1, "{code}");
        assert_eq!(
            origin.asked,
            [MANIFEST, TEXT, KOBOLD],
            "{code}: nothing is asked after it"
        );
        assert_eq!(shelf.files.len(), 1, "{code}: the verified text file stays");
        // The host held nothing, so the verified manifest is kept and its text is usable.
        assert!(stopped.kept_manifest, "{code}");
        let (_, held, _) = shelf.manifest(&TEXT_AND_IMAGES).unwrap();
        assert_eq!(stopped.seen, Some(Cached::from(held)), "{code}");
        assert!(!complete(held, &TEXT_AND_IMAGES, &shelf), "{code}");

        let mut origin = Scripted::base(&vectors);
        let done = round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf).expect("the retry");
        assert_eq!(origin.asked, [MANIFEST, KOBOLD, ALPHA_WOLF], "{code}");
        assert_eq!(done.fetched_files, 2, "{code}");
        assert!(!done.new_manifest, "{code}: it was already the held one");
        assert!(complete(&done.manifest, &TEXT_AND_IMAGES, &shelf), "{code}");
    }
}

#[test]
fn a_failure_of_one_file_does_not_end_the_round() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let good = bodies(&vectors["files"])[KOBOLD].clone();
    let mut same_length = good.clone();
    *same_length.last_mut().unwrap() ^= 1;
    let mut longer = good.clone();
    longer.push(0);

    type Change = fn(&mut Scripted, Vec<u8>);
    let cases: [(&str, Vec<u8>, Change); 5] = [
        ("file_hash", same_length, |origin, body| {
            origin.files.insert(KOBOLD.to_owned(), body);
        }),
        ("file_size", longer, |origin, body| {
            origin.files.insert(KOBOLD.to_owned(), body);
        }),
        ("file_size", Vec::new(), |origin, body| {
            origin.files.insert(KOBOLD.to_owned(), body);
        }),
        ("file_missing", Vec::new(), |origin, _| {
            origin.files.remove(KOBOLD);
        }),
        ("too_large", Vec::new(), |origin, _| {
            origin.failing.insert(KOBOLD, FetchFailure::TooLarge);
        }),
    ];
    for (code, body, change) in cases {
        let mut origin = Scripted::base(&vectors);
        change(&mut origin, body.clone());
        let mut shelf = Memory::default();

        let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));

        assert_eq!(stopped.stop.code(), code);
        assert_eq!(origin.asked, [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF], "{code}");
        assert_eq!(
            (stopped.fetched_files, stopped.failed_files),
            (2, 1),
            "{code}"
        );
        assert_eq!(shelf.files.len(), 2, "{code}: the failed file is not kept");
        assert!(
            !shelf.files.contains(&(FileKind::Image, sha256(&body))),
            "{code}"
        );
        assert!(
            !shelf.files.contains(&(FileKind::Image, sha256(&good))),
            "{code}"
        );
        assert!(
            stopped.kept_manifest,
            "{code}: a first set is kept with a file missing"
        );
    }
}

#[test]
fn files_that_match_their_hash_and_fail_their_content_check_are_not_kept() {
    let vectors = vectors();
    let keys = test_keys(&vectors);

    let mut origin = Scripted::broken(&vectors);
    let mut shelf = Memory::default();
    let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));
    assert_eq!(
        stopped.stop,
        Stop::Rejected(Reject::FileOtherBuild),
        "the first failure"
    );
    assert_eq!((stopped.fetched_files, stopped.failed_files), (1, 2));
    assert_eq!(origin.asked, [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
    assert_eq!(shelf.files.len(), 1, "only the sound portrait is kept");
    assert_eq!(shelf.files[0].0, FileKind::Image);

    let mut origin = Scripted::broken(&vectors);
    origin.files.remove(TEXT);
    let stopped = stop(round(
        &[FileKind::Image],
        &keys,
        &mut origin,
        &mut Memory::default(),
    ));
    assert_eq!(stopped.stop, Stop::Rejected(Reject::NotPng));

    let mut origin = Scripted::broken(&vectors);
    let mut shelf = Memory::default();
    let stopped = stop(round(&[FileKind::Numbers], &keys, &mut origin, &mut shelf));
    assert_eq!(stopped.stop, Stop::Rejected(Reject::FileNotJson));
    assert!(shelf.files.is_empty());
}

#[test]
fn a_later_publish_that_fails_leaves_the_held_set_whole() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut shelf = Memory::default();
    let first = round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::base(&vectors),
        &mut shelf,
    )
    .unwrap();

    for failure in [FetchFailure::Timeout, FetchFailure::NotFound] {
        let mut origin = Scripted::next(&vectors);
        origin.failing.insert(ALPHA_WOLF, failure);
        let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));

        assert_eq!(stopped.stop, Stop::File(failure));
        assert!(!stopped.kept_manifest);
        assert_eq!(stopped.seen.map(|seen| seen.sequence), Some(6));
        let (_, held, _) = shelf.manifest(&TEXT_AND_IMAGES).unwrap();
        assert_eq!(
            held, &first.manifest,
            "the held manifest is still the first one"
        );
        assert!(
            complete(held, &TEXT_AND_IMAGES, &shelf),
            "and every file of it is there"
        );
    }
    // The new text file was verified and kept in the first of the two rounds, beside the old one.
    assert_eq!(
        shelf
            .files
            .iter()
            .filter(|(kind, _)| *kind == FileKind::Text)
            .count(),
        2
    );
}

#[test]
fn the_sequence_does_not_step_back_from_a_manifest_the_host_has_verified() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let mut shelf = Memory::default();
    round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::base(&vectors),
        &mut shelf,
    )
    .unwrap();
    let held = shelf.held(&TEXT_AND_IMAGES);

    // The broken publish (sequence 7) verifies and cannot be completed.
    let stopped = stop(round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::broken(&vectors),
        &mut shelf,
    ));
    let seen = stopped.seen;
    assert_eq!(seen.map(|seen| seen.sequence), Some(7));
    assert!(!stopped.kept_manifest);

    // The origin then serves the withdrawn sequence 6: refused, and nothing of it is requested.
    let mut origin = Scripted::next(&vectors);
    let known = Known { held, seen };
    let stopped = stop(sync(
        BUILD,
        &TEXT_AND_IMAGES,
        &keys,
        known,
        &mut origin,
        &mut shelf,
    ));
    assert_eq!(stopped.stop, Stop::Rejected(Reject::LowerSequence));
    assert_eq!(origin.asked, [MANIFEST]);
    assert_eq!(shelf.held(&TEXT_AND_IMAGES), held);

    // Without the seen manifest the same host would have moved to sequence 6.
    let mut origin = Scripted::next(&vectors);
    let known = Known { held, seen: None };
    let done = sync(
        BUILD,
        &TEXT_AND_IMAGES,
        &keys,
        known,
        &mut origin,
        &mut Memory::default(),
    );
    assert_eq!(done.map(|done| done.manifest.sequence), Ok(6));

    // A seen manifest older than the held one changes nothing: the held one is the floor.
    let mut origin = Scripted::base(&vectors);
    let known = Known {
        held,
        seen: Some(Cached {
            sequence: 1,
            body_sha256: [9; 32],
        }),
    };
    let done = sync(
        BUILD,
        &TEXT_AND_IMAGES,
        &keys,
        known,
        &mut origin,
        &mut shelf,
    );
    assert_eq!(done.map(|done| done.new_manifest), Ok(false));
}

#[test]
fn a_shelf_that_cannot_keep_stops_the_round() {
    let vectors = vectors();
    let keys = test_keys(&vectors);

    let mut origin = Scripted::base(&vectors);
    let mut shelf = Memory {
        refuse_files: true,
        ..Memory::default()
    };
    let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));
    assert_eq!(stopped.stop, Stop::Shelf);
    assert_eq!(stopped.stop.code(), "store_failed");
    assert_eq!(stopped.fetched_files, 0);
    assert_eq!(
        origin.asked,
        [MANIFEST, TEXT],
        "the round ends at the first file"
    );

    let mut origin = Scripted::base(&vectors);
    let mut shelf = Memory {
        refuse_manifest: true,
        ..Memory::default()
    };
    let stopped = stop(round(&TEXT_AND_IMAGES, &keys, &mut origin, &mut shelf));
    assert_eq!(stopped.stop, Stop::Shelf);
    assert_eq!((stopped.fetched_files, stopped.fetched_bytes), (3, 75));
    assert!(!stopped.kept_manifest);
    assert!(shelf.manifests.is_empty());

    // A held manifest stays when the next one cannot be kept.
    let mut shelf = Memory::default();
    round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::base(&vectors),
        &mut shelf,
    )
    .unwrap();
    shelf.refuse_manifest = true;
    let stopped = stop(round(
        &TEXT_AND_IMAGES,
        &keys,
        &mut Scripted::next(&vectors),
        &mut shelf,
    ));
    assert_eq!(stopped.stop, Stop::Shelf);
    assert_eq!(
        shelf.held(&TEXT_AND_IMAGES).map(|held| held.sequence),
        Some(5)
    );
}

#[test]
fn a_request_path_carries_the_build_and_the_manifest_name_only() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let manifest = verify_manifest(&case_manifest(&vectors, "valid"), BUILD, None, &keys).unwrap();

    assert_eq!(
        Request::Manifest { build: BUILD }.path().as_deref(),
        Some(MANIFEST)
    );
    assert_eq!(
        Request::Manifest { build: 1 }.path().as_deref(),
        Some("v1/b1/manifest.json")
    );
    assert_eq!(Request::Manifest { build: 0 }.path(), None);
    assert_eq!(Request::Manifest { build: 1_000_000 }.path(), None);
    assert_eq!(
        Request::Manifest { build: BUILD }.max_bytes(),
        MAX_MANIFEST_BYTES as u64
    );

    let paths: Vec<String> = manifest
        .files
        .iter()
        .map(|file| {
            Request::File { build: BUILD, file }
                .path()
                .expect("a verified name")
        })
        .collect();
    assert_eq!(paths, [TEXT, KOBOLD, ALPHA_WOLF, NUMBERS]);
    for path in &paths {
        assert!(
            path.bytes().all(|byte| byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'_' | b'-' | b'.' | b'/')),
            "{path}"
        );
        assert!(!path.contains(".."), "{path}");
    }
    // The transport reads no more than the manifest declares for the file.
    let caps: Vec<u64> = manifest
        .files
        .iter()
        .map(|file| Request::File { build: BUILD, file }.max_bytes())
        .collect();
    assert_eq!(caps, [25, 25, 25, 26]);

    // A name of another build, and entries built by hand, give no path.
    let text = &manifest.files[0];
    assert_eq!(
        Request::File {
            build: BUILD + 1,
            file: text
        }
        .path(),
        None
    );
    assert_eq!(
        Request::File {
            build: 0,
            file: &manifest.files[1]
        }
        .path(),
        None
    );
    for (name, kind) in [
        ("../manifest.json", FileKind::Text),
        ("images/../x__portrait_landscape.png", FileKind::Image),
        ("images/a/b__portrait_landscape.png", FileKind::Image),
        ("images/Kobold__portrait_landscape.png", FileKind::Image),
        ("gamedata-b6997.text.json?x=1", FileKind::Text),
        ("cooldowns-b6997.numbers.json", FileKind::Text),
        ("", FileKind::Numbers),
    ] {
        let file = ManifestFile {
            name: name.to_owned(),
            kind,
            sha256: [0; 32],
            bytes: u64::MAX,
        };
        let request = Request::File {
            build: BUILD,
            file: &file,
        };
        assert_eq!(request.path(), None, "{name}");
        assert!(
            request.max_bytes() <= MAX_IMAGE_BYTES.max(1024 * 1024),
            "{name}"
        );
    }
}
