//! Synthetic tests of the game-data manifest checks (UPDATE-006, UPDATE-007).
//!
//! The signed manifests come from `tests/vectors/manifest-vectors.json`, written by
//! `tools/gamedata/manifest_test_vectors.py` with TEST keys derived from public seeds. The app
//! trusts none of those keys. No test touches the network or the file system.

use kohbor_gamedata::{
    check_file, sha256, signed_body, verify_manifest, Cached, DataKey, FileKind, Manifest,
    ManifestFile, Reject, MAX_MANIFEST_BYTES,
};
use serde_json::{json, Value};

const VECTORS: &str = include_str!("vectors/manifest-vectors.json");
const BUILD: u32 = 6997;

fn vectors() -> Value {
    serde_json::from_str(VECTORS).expect("vectors are JSON")
}

fn test_keys(vectors: &Value) -> Vec<DataKey> {
    vec![DataKey::from_base64(vectors["test_public_key"].as_str().unwrap()).expect("test key")]
}

fn case_manifest(vectors: &Value, name: &str) -> String {
    vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == name)
        .unwrap_or_else(|| panic!("no case {name}"))["manifest"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn valid(vectors: &Value) -> (String, Manifest) {
    let text = case_manifest(vectors, "valid");
    let manifest =
        verify_manifest(text.as_bytes(), BUILD, None, &test_keys(vectors)).expect("valid case");
    (text, manifest)
}

/// Re-serializes a manifest after a change to its JSON value, keeping its signature member.
fn changed(text: &str, change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut value: Value = serde_json::from_str(text).unwrap();
    change(&mut value);
    serde_json::to_vec(&value).unwrap()
}

fn outcome(bytes: &[u8], keys: &[DataKey]) -> Result<(), &'static str> {
    verify_manifest(bytes, BUILD, None, keys)
        .map(|_| ())
        .map_err(Reject::code)
}

#[test]
fn every_vector_case_has_its_expected_outcome() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let cases = vectors["cases"].as_array().unwrap();
    assert!(cases.len() >= 60, "the vector file lost cases");
    let base_body = sha256(vectors["valid_signed_body"].as_str().unwrap().as_bytes());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let requested = u32::try_from(case["requested_build"].as_u64().unwrap()).unwrap();
        // The cached manifest of these cases is the base one, whatever sequence a case gives it.
        let cached = case["cached_sequence"].as_u64().map(|sequence| Cached {
            sequence: u32::try_from(sequence).unwrap(),
            body_sha256: base_body,
        });
        let manifest = case["manifest"].as_str().unwrap();
        let got = verify_manifest(manifest.as_bytes(), requested, cached.as_ref(), &keys)
            .map(|_| "ok")
            .unwrap_or_else(Reject::code);
        assert_eq!(got, case["expect"].as_str().unwrap(), "case {name}");
    }
}

#[test]
fn a_valid_manifest_gives_its_members() {
    let vectors = vectors();
    let (_, manifest) = valid(&vectors);
    assert_eq!(manifest.build, BUILD);
    assert_eq!(manifest.sequence, 5);
    assert_eq!(manifest.published_at, "2026-12-21T00:00:00Z");
    assert_eq!(manifest.files.len(), 4);
    assert_eq!(manifest.files_of(FileKind::Text).count(), 1);
    assert_eq!(manifest.files_of(FileKind::Numbers).count(), 1);
    let units: Vec<&str> = manifest
        .files_of(FileKind::Image)
        .filter_map(ManifestFile::unit_id)
        .collect();
    assert_eq!(
        units,
        ["npc_dota_neutral_kobold", "npc_dota_neutral_alpha_wolf"]
    );
    assert_eq!(manifest.files[0].unit_id(), None);
    assert_eq!(manifest.files[0].bytes, 25);
    assert_eq!(
        manifest.body_sha256,
        sha256(vectors["valid_signed_body"].as_str().unwrap().as_bytes())
    );
}

#[test]
fn the_same_sequence_with_another_body_is_refused() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let (text, held) = valid(&vectors);
    let cached = Cached::from(&held);

    // The same manifest again, in another transport form, is the one the host holds.
    let compact = changed(&text, |_| {});
    assert_eq!(
        verify_manifest(&compact, BUILD, Some(&cached), &keys),
        Ok(held.clone())
    );

    // Another validly signed manifest of the same build and sequence is not.
    let other = case_manifest(&vectors, "valid_256_files");
    let fresh = verify_manifest(other.as_bytes(), BUILD, None, &keys).expect("valid alone");
    assert_eq!(fresh.sequence, held.sequence);
    assert_eq!(
        verify_manifest(other.as_bytes(), BUILD, Some(&cached), &keys),
        Err(Reject::SequenceReused)
    );

    // A higher sequence replaces it, a lower one does not, whatever the body.
    let lower = Cached {
        sequence: held.sequence - 1,
        ..cached
    };
    assert_eq!(
        verify_manifest(other.as_bytes(), BUILD, Some(&lower), &keys),
        Ok(fresh)
    );
    let higher = Cached {
        sequence: held.sequence + 1,
        ..cached
    };
    assert_eq!(
        verify_manifest(text.as_bytes(), BUILD, Some(&higher), &keys),
        Err(Reject::LowerSequence)
    );
}

/// Replaces one piece of the compact transport form, so a test can write JSON that
/// `serde_json` would never produce.
fn raw(text: &str, from: &str, to: &str) -> Vec<u8> {
    let compact = String::from_utf8(changed(text, |_| {})).unwrap();
    assert_eq!(compact.matches(from).count(), 1, "{from}");
    compact.replacen(from, to, 1).into_bytes()
}

#[test]
fn number_forms_other_than_a_plain_integer_are_refused() {
    let vectors = vectors();
    let (text, _) = valid(&vectors);
    let keys = test_keys(&vectors);
    for form in ["1e2", "5e0", "-0", "18446744073709551616", "5.0"] {
        let bytes = raw(&text, r#""sequence":5"#, &format!(r#""sequence":{form}"#));
        assert_eq!(outcome(&bytes, &keys), Err("manifest_body_form"), "{form}");
    }
    let bytes = raw(&text, r#""sequence":5"#, r#""sequence":05"#);
    assert_eq!(
        outcome(&bytes, &keys),
        Err("manifest_not_json"),
        "leading zero"
    );
}

#[test]
fn string_escapes_and_repeated_members_are_read_before_the_body_is_rebuilt() {
    let vectors = vectors();
    let (text, manifest) = valid(&vectors);
    let keys = test_keys(&vectors);
    let schema = r#""schema":"kohbor.game-data-manifest/1""#;

    // Two spellings of the same string give the same signed body.
    for spelling in [
        r#""schema":"kohbor.game-data-manifest\/1""#,
        r#""schema":"\u006bohbor.game-data-manifest/1""#,
        r#""sch\u0065ma":"kohbor.game-data-manifest/1""#,
    ] {
        let bytes = raw(&text, schema, spelling);
        assert_eq!(
            verify_manifest(&bytes, BUILD, None, &keys).as_ref(),
            Ok(&manifest),
            "{spelling}"
        );
    }
    // An escaped quote is still a quote.
    let bytes = raw(&text, schema, r#""schema":"kohbor\u0022""#);
    assert_eq!(outcome(&bytes, &keys), Err("manifest_body_form"));

    // Of a repeated member the last one is read, and the signature covers what is read.
    let bytes = raw(&text, r#""build":6997"#, r#""build":1,"build":6997"#);
    assert_eq!(verify_manifest(&bytes, BUILD, None, &keys), Ok(manifest));
    let bytes = raw(&text, r#""build":6997"#, r#""build":6997,"build":1"#);
    assert_eq!(outcome(&bytes, &keys), Err("bad_signature"));
}

#[test]
fn the_signed_body_is_the_one_the_signing_tool_wrote() {
    let vectors = vectors();
    let mut value: Value = serde_json::from_str(&case_manifest(&vectors, "valid")).unwrap();
    let members = value.as_object_mut().unwrap();
    members.remove("signature");
    let body = signed_body(members).unwrap();
    assert_eq!(
        String::from_utf8(body).unwrap(),
        vectors["valid_signed_body"].as_str().unwrap()
    );
}

#[test]
fn the_signed_body_sorts_members_and_keeps_array_order() {
    let value = json!({"b": [3, {"z": "x", "a": 0}, "y"], "a": 18446744073709551615u64, "": "~ !"});
    let body = signed_body(value.as_object().unwrap()).unwrap();
    assert_eq!(
        String::from_utf8(body).unwrap(),
        r#"{"":"~ !","a":18446744073709551615,"b":[3,{"a":0,"z":"x"},"y"]}"#
    );
}

#[test]
fn values_outside_the_signed_body_rule_are_refused_before_the_signature() {
    let vectors = vectors();
    let (text, _) = valid(&vectors);
    let keys = test_keys(&vectors);
    let changes: [(&str, Value); 9] = [
        ("float", json!(5.0)),
        ("fraction", json!(5.5)),
        ("negative", json!(-5)),
        ("null", Value::Null),
        ("boolean", json!(true)),
        ("quote", json!("a\"b")),
        ("backslash", json!("a\\b")),
        ("control character", json!("a\nb")),
        ("not ASCII", json!("ข้อมูล")),
    ];
    for (name, replacement) in changes {
        let bytes = changed(&text, |value| value["sequence"] = replacement);
        assert_eq!(outcome(&bytes, &keys), Err("manifest_body_form"), "{name}");
    }
    let bytes = changed(&text, |value| {
        value["ข"] = json!(1);
    });
    assert_eq!(
        outcome(&bytes, &keys),
        Err("manifest_body_form"),
        "member name"
    );
    let bytes = changed(&text, |value| {
        value["deep"] = json!([[[[[[[1]]]]]]]);
    });
    assert_eq!(outcome(&bytes, &keys), Err("manifest_body_form"), "nesting");
}

#[test]
fn any_change_to_a_signed_member_breaks_the_signature() {
    let vectors = vectors();
    let (text, _) = valid(&vectors);
    let keys = test_keys(&vectors);
    type Change = fn(&mut Value);
    let changes: [(&str, Change); 8] = [
        ("build", |value| value["build"] = json!(6998)),
        ("sequence", |value| value["sequence"] = json!(6)),
        ("published_at", |value| {
            value["published_at"] = json!("2026-12-22T00:00:00Z")
        }),
        ("file hash", |value| {
            value["files"][0]["sha256"] = json!("0".repeat(64));
        }),
        ("file size", |value| value["files"][1]["bytes"] = json!(26)),
        ("file order", |value| {
            value["files"].as_array_mut().unwrap().swap(1, 2);
        }),
        ("file removed", |value| {
            value["files"].as_array_mut().unwrap().pop();
        }),
        ("member added", |value| value["note"] = json!("x")),
    ];
    for (name, change) in changes {
        let bytes = changed(&text, change);
        assert_eq!(outcome(&bytes, &keys), Err("bad_signature"), "{name}");
    }
}

#[test]
fn whitespace_and_member_order_of_the_transport_form_do_not_matter() {
    let vectors = vectors();
    let (text, manifest) = valid(&vectors);
    let compact = changed(&text, |_| {});
    assert_ne!(compact, text.as_bytes());
    assert_eq!(
        verify_manifest(&compact, BUILD, None, &test_keys(&vectors)),
        Ok(manifest)
    );
}

#[test]
fn a_changed_signature_or_trusted_comment_is_refused() {
    let vectors = vectors();
    let (text, _) = valid(&vectors);
    let keys = test_keys(&vectors);

    let bytes = changed(&text, |value| {
        let minisig = value["signature"]["minisig"].as_str().unwrap();
        value["signature"]["minisig"] = json!(minisig.replace("sequence 5", "sequence 9"));
    });
    assert_eq!(
        outcome(&bytes, &keys),
        Err("bad_signature"),
        "trusted comment"
    );

    let other = case_manifest(&vectors, "valid_no_cache_first_sequence");
    let other: Value = serde_json::from_str(&other).unwrap();
    let bytes = changed(&text, |value| {
        value["signature"] = other["signature"].clone()
    });
    assert_eq!(
        outcome(&bytes, &keys),
        Err("bad_signature"),
        "signature of another manifest"
    );
}

#[test]
fn a_signature_member_outside_the_contract_is_refused() {
    let vectors = vectors();
    let (text, _) = valid(&vectors);
    let keys = test_keys(&vectors);
    let minisig = serde_json::from_str::<Value>(&text).unwrap()["signature"]["minisig"]
        .as_str()
        .unwrap()
        .to_owned();
    let lines: Vec<&str> = minisig.trim_end().split('\n').collect();
    let long_comment = format!("untrusted comment: {}", "x".repeat(900));
    let comment_201 = format!("untrusted comment: {}", "x".repeat(201));
    let comment_201 = [&comment_201, lines[1], lines[2], lines[3]].join("\n");
    let trusted_not_ascii = [lines[0], lines[1], "trusted comment: ข", lines[3]].join("\n");
    let trusted_control = [lines[0], lines[1], "trusted comment: a\tb", lines[3]].join("\n");
    let trusted_no_prefix = [lines[0], lines[1], "build 6997 sequence 5", lines[3]].join("\n");
    let url_safe = format!("-{}", &lines[1][1..]);
    let base64_url = [lines[0], &url_safe, lines[2], lines[3]].join("\n");
    let no_padding = [lines[0], lines[1].trim_end_matches('='), lines[2], lines[3]].join("\n");
    let global_no_padding =
        [lines[0], lines[1], lines[2], lines[3].trim_end_matches('=')].join("\n");
    let two_line_feeds = format!("{minisig}\n");
    let three_lines = lines[..3].join("\n");
    let five_lines = format!("{minisig}x\n");
    let carriage_returns = lines.join("\r\n");
    let no_prefix = minisig.replacen("untrusted comment: ", "", 1);
    let short_line = [lines[0], &lines[1][4..], lines[2], lines[3]].join("\n");
    let too_long = [&long_comment, lines[1], lines[2], lines[3]].join("\n");
    let signatures: Vec<(&str, Value)> = vec![
        ("null", Value::Null),
        ("a string", json!(minisig)),
        ("no format", json!({"minisig": minisig})),
        (
            "another format",
            json!({"format": "ed25519", "minisig": minisig}),
        ),
        (
            "an extra member",
            json!({"format": "minisign", "minisig": minisig, "key_id": "x"}),
        ),
        (
            "minisig not a string",
            json!({"format": "minisign", "minisig": 1}),
        ),
        (
            "three lines",
            json!({"format": "minisign", "minisig": three_lines}),
        ),
        (
            "five lines",
            json!({"format": "minisign", "minisig": five_lines}),
        ),
        (
            "carriage returns",
            json!({"format": "minisign", "minisig": carriage_returns}),
        ),
        (
            "no comment prefix",
            json!({"format": "minisign", "minisig": no_prefix}),
        ),
        (
            "short signature line",
            json!({"format": "minisign", "minisig": short_line}),
        ),
        (
            "too long",
            json!({"format": "minisign", "minisig": too_long}),
        ),
        (
            "a comment of 201 characters",
            json!({"format": "minisign", "minisig": comment_201}),
        ),
        (
            "a trusted comment outside ASCII",
            json!({"format": "minisign", "minisig": trusted_not_ascii}),
        ),
        (
            "a control character in a comment",
            json!({"format": "minisign", "minisig": trusted_control}),
        ),
        (
            "no trusted comment prefix",
            json!({"format": "minisign", "minisig": trusted_no_prefix}),
        ),
        (
            "URL-safe Base64",
            json!({"format": "minisign", "minisig": base64_url}),
        ),
        (
            "no padding on the signature line",
            json!({"format": "minisign", "minisig": no_padding}),
        ),
        (
            "no padding on the global line",
            json!({"format": "minisign", "minisig": global_no_padding}),
        ),
        (
            "two line feeds at the end",
            json!({"format": "minisign", "minisig": two_line_feeds}),
        ),
    ];
    for (name, signature) in signatures {
        let bytes = changed(&text, |value| value["signature"] = signature);
        assert_eq!(outcome(&bytes, &keys), Err("signature_form"), "{name}");
    }
    let bytes = changed(&text, |value| {
        value.as_object_mut().unwrap().remove("signature");
    });
    assert_eq!(outcome(&bytes, &keys), Err("signature_form"), "missing");

    // The signature member is read before the body is rebuilt.
    let bytes = changed(&text, |value| {
        value.as_object_mut().unwrap().remove("signature");
        value["sequence"] = json!(5.5);
    });
    assert_eq!(outcome(&bytes, &keys), Err("signature_form"), "order");

    // The last line feed is optional.
    let bytes = changed(&text, |value| {
        value["signature"]["minisig"] = json!(minisig.trim_end());
    });
    assert_eq!(outcome(&bytes, &keys), Ok(()), "no last line feed");
}

#[test]
fn a_host_without_a_key_accepts_nothing() {
    let vectors = vectors();
    let (text, manifest) = valid(&vectors);
    assert_eq!(outcome(text.as_bytes(), &[]), Err("no_data_key"));

    let other = DataKey::from_base64(vectors["other_test_public_key"].as_str().unwrap()).unwrap();
    assert_eq!(outcome(text.as_bytes(), &[other]), Err("unknown_key"));

    // A host may hold several keys (rotation): the one the signature names is used.
    let mut keys =
        vec![DataKey::from_base64(vectors["other_test_public_key"].as_str().unwrap()).unwrap()];
    keys.extend(test_keys(&vectors));
    assert_eq!(
        verify_manifest(text.as_bytes(), BUILD, None, &keys),
        Ok(manifest)
    );

    assert!(DataKey::from_base64("not a key").is_none());
    assert!(DataKey::from_base64("").is_none());
}

#[test]
fn a_body_that_is_too_large_or_not_a_json_object_is_refused() {
    let vectors = vectors();
    let keys = test_keys(&vectors);
    let (text, _) = valid(&vectors);

    let mut padded = text.clone().into_bytes();
    padded.resize(MAX_MANIFEST_BYTES, b' ');
    assert_eq!(outcome(&padded, &keys), Ok(()), "exactly at the cap");
    padded.push(b' ');
    assert_eq!(outcome(&padded, &keys), Err("manifest_too_large"));

    let bodies: [&[u8]; 7] = [b"", b"{", b"[]", b"\"x\"", b"1", b"null", b"\xff\xfe"];
    for body in bodies {
        assert_eq!(outcome(body, &keys), Err("manifest_not_json"), "{body:?}");
    }
    let mut trailing = text.into_bytes();
    trailing.extend_from_slice(b"{}");
    assert_eq!(
        outcome(&trailing, &keys),
        Err("manifest_not_json"),
        "trailing data"
    );
}

#[test]
fn delivered_files_are_checked_for_size_then_hash_then_content() {
    let vectors = vectors();
    let (_, manifest) = valid(&vectors);
    let files = vectors["files"].as_object().unwrap();
    for entry in &manifest.files {
        let stored = files[&entry.name].as_str().unwrap();
        let bytes = match entry.kind {
            FileKind::Image => (0..stored.len())
                .step_by(2)
                .map(|index| u8::from_str_radix(&stored[index..index + 2], 16).unwrap())
                .collect(),
            FileKind::Text | FileKind::Numbers => stored.as_bytes().to_vec(),
        };
        assert_eq!(
            check_file(entry, manifest.build, &bytes),
            Ok(()),
            "{}",
            entry.name
        );

        let mut longer = bytes.clone();
        longer.push(b' ');
        assert_eq!(
            check_file(entry, manifest.build, &longer),
            Err(Reject::FileSize)
        );
        assert_eq!(
            check_file(entry, manifest.build, &bytes[1..]),
            Err(Reject::FileSize)
        );

        let mut flipped = bytes.clone();
        flipped[bytes.len() - 1] ^= 1;
        assert_eq!(
            check_file(entry, manifest.build, &flipped),
            Err(Reject::FileHash)
        );
    }
}

fn entry_for(kind: FileKind, bytes: &[u8]) -> ManifestFile {
    ManifestFile {
        name: "synthetic".to_owned(),
        kind,
        sha256: sha256(bytes),
        bytes: bytes.len() as u64,
    }
}

#[test]
fn a_file_with_the_right_hash_and_the_wrong_content_is_refused() {
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
    assert_eq!(
        check_file(&entry_for(FileKind::Image, &png), BUILD, &png),
        Ok(())
    );

    let not_png: [&[u8]; 4] = [
        b"\xff\xd8\xff\xe0 a jpeg",
        b"GIF89a",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        &png[..7],
    ];
    for bytes in not_png {
        assert_eq!(
            check_file(&entry_for(FileKind::Image, bytes), BUILD, bytes),
            Err(Reject::NotPng)
        );
    }

    for kind in [FileKind::Text, FileKind::Numbers] {
        let good = br#"{"build":6997,"units":{}}"#;
        assert_eq!(check_file(&entry_for(kind, good), BUILD, good), Ok(()));

        let not_json: [&[u8]; 4] = [b"<html>", b"[6997]", b"6997", b"{\"build\":6997"];
        for bytes in not_json {
            assert_eq!(
                check_file(&entry_for(kind, bytes), BUILD, bytes),
                Err(Reject::FileNotJson)
            );
        }

        let other_build: [&[u8]; 5] = [
            br#"{"build":7041}"#,
            br#"{"build":"6997"}"#,
            br#"{"build":6997.0}"#,
            br#"{"build":null}"#,
            br#"{"units":{}}"#,
        ];
        for bytes in other_build {
            assert_eq!(
                check_file(&entry_for(kind, bytes), BUILD, bytes),
                Err(Reject::FileOtherBuild)
            );
        }
        // A file is checked against the build of its own manifest.
        assert_eq!(
            check_file(&entry_for(kind, good), 7041, good),
            Err(Reject::FileOtherBuild)
        );
    }
}

#[test]
fn every_reject_has_its_own_code() {
    let all = [
        Reject::ManifestTooLarge,
        Reject::NotJson,
        Reject::BodyForm,
        Reject::SignatureForm,
        Reject::NoKey,
        Reject::UnknownKey,
        Reject::BadSignature,
        Reject::Contract,
        Reject::FileEntry,
        Reject::DuplicateFile,
        Reject::TotalTooLarge,
        Reject::OtherBuild,
        Reject::LowerSequence,
        Reject::SequenceReused,
        Reject::FileSize,
        Reject::FileHash,
        Reject::FileNotJson,
        Reject::FileOtherBuild,
        Reject::NotPng,
    ];
    let mut codes: Vec<&str> = all.iter().map(|reject| reject.code()).collect();
    assert!(codes.iter().all(|code| {
        !code.is_empty()
            && code
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
    }));
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), all.len());
    assert_eq!(Reject::BadSignature.to_string(), "bad_signature");
}
