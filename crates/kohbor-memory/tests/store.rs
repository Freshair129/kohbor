use kohbor_memory::*;
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kohbor-memory-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

// ---- MEM-003 ----
#[test]
fn no_cutoff_file_admits_everything() {
    let s = MemoryStore::new(&dir("nocut"));
    assert_eq!(s.cutoff(), CutoffState::Absent);
    assert!(s.cutoff().admits(0));
}

#[test]
fn sources_at_or_before_cutoff_are_excluded_after_restart() {
    let d = dir("restart");
    MemoryStore::new(&d).forget(1000).unwrap();
    let s = MemoryStore::new(&d); // new process / restart
    assert_eq!(s.cutoff(), CutoffState::Value(1000));
    assert!(!s.cutoff().admits(999));
    assert!(!s.cutoff().admits(1000)); // same granularity: excluded
    assert!(s.cutoff().admits(1001));
}

#[test]
fn cutoff_cannot_move_backward() {
    let d = dir("mono");
    let s = MemoryStore::new(&d);
    assert_eq!(s.forget(500).unwrap(), 500);
    assert_eq!(s.forget(100).unwrap(), 500);
    assert_eq!(s.cutoff(), CutoffState::Value(500));
    assert_eq!(s.forget(500).unwrap(), 500);
    assert_eq!(s.forget(900).unwrap(), 900);
}

#[test]
fn corrupt_cutoff_fails_closed() {
    for (i, bad) in [
        &b""[..],
        b"garbage",
        b"{\"cutoff\":-1}",
        b"{\"cutoff\":\"x\"}",
        b"{\"cutoff\":5",
        b"{}",
        b"{\"cutoff\":1.5}",
    ]
    .iter()
    .enumerate()
    {
        let d = dir(&format!("corrupt{i}"));
        fs::write(d.join("forget-cutoff.json"), bad).unwrap();
        let s = MemoryStore::new(&d);
        assert_eq!(s.cutoff(), CutoffState::Corrupt, "case {i}");
        assert!(!s.cutoff().admits(0));
        assert!(!s.cutoff().admits(u64::MAX));
        // cannot advance (prior value unknown) and the marker is not overwritten
        assert_eq!(s.forget(10), Err(MemoryError::CutoffCorrupt));
        assert_eq!(fs::read(d.join("forget-cutoff.json")).unwrap(), *bad);
        // nothing is admitted or written
        assert_eq!(
            s.write_snapshot("fp", json!({})),
            Err(MemoryError::CutoffCorrupt)
        );
        assert_eq!(
            s.read_snapshot("fp"),
            SnapshotRead::Unavailable(Unavailable::CutoffCorrupt)
        );
    }
}

#[test]
fn forget_deletes_snapshot_only_after_cutoff_is_durable() {
    let d = dir("order");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"a": 1})).unwrap();
    s.forget(50).unwrap();
    assert!(!d.join("memory-snapshot.json").exists());
    assert_eq!(s.cutoff(), CutoffState::Value(50));
    assert_eq!(
        s.read_snapshot("fp"),
        SnapshotRead::Unavailable(Unavailable::Missing)
    );
}

#[test]
fn failed_cutoff_write_keeps_snapshot() {
    let d = dir("cutfail");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"a": 1})).unwrap();
    // make the cutoff path unwritable: a directory occupies it
    fs::create_dir_all(d.join("forget-cutoff.json").join("x")).unwrap();
    assert!(s.forget(5).is_err());
    assert!(d.join("memory-snapshot.json").exists());
}

#[test]
fn snapshot_built_before_a_newer_cutoff_is_not_admitted() {
    // cutoff advanced, snapshot deletion lost (crash between the two steps)
    let d = dir("behind");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"a": 1})).unwrap();
    let kept = fs::read(d.join("memory-snapshot.json")).unwrap();
    s.forget(77).unwrap();
    fs::write(d.join("memory-snapshot.json"), kept).unwrap(); // resurrect old file
    assert_eq!(
        s.read_snapshot("fp"),
        SnapshotRead::Unavailable(Unavailable::BehindCutoff)
    );
}

#[test]
fn snapshot_written_after_cutoff_is_admitted() {
    let d = dir("after");
    let s = MemoryStore::new(&d);
    s.forget(77).unwrap();
    s.write_snapshot("fp", json!({"a": 1})).unwrap();
    assert!(matches!(s.read_snapshot("fp"), SnapshotRead::Valid(_)));
}

// ---- MEM-002 ----
#[test]
fn snapshot_roundtrip_keeps_schema_fingerprint_and_unknown() {
    let d = dir("rt");
    let s = MemoryStore::new(&d);
    let payload = json!({"winrate": null, "death_cause": null, "games": 3});
    s.write_snapshot("fp-1", payload.clone()).unwrap();
    match s.read_snapshot("fp-1") {
        SnapshotRead::Valid(snap) => {
            assert_eq!(snap.schema_version, MemoryStore::SCHEMA_VERSION);
            assert_eq!(snap.source_fingerprint, "fp-1");
            assert_eq!(snap.payload, payload);
            assert!(snap.payload["winrate"].is_null()); // unknown stays unknown, no default 0
            assert!(snap.payload.get("death_cause").is_some());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn missing_snapshot_is_explicit_unavailable() {
    let s = MemoryStore::new(&dir("missing"));
    assert_eq!(
        s.read_snapshot("fp"),
        SnapshotRead::Unavailable(Unavailable::Missing)
    );
}

#[test]
fn fingerprint_mismatch_is_unavailable_not_stale_data() {
    let s = MemoryStore::new(&dir("fpm"));
    s.write_snapshot("old", json!({"a": 1})).unwrap();
    assert_eq!(
        s.read_snapshot("new"),
        SnapshotRead::Unavailable(Unavailable::FingerprintMismatch)
    );
}

#[test]
fn unknown_schema_version_is_unavailable() {
    let d = dir("schema");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"a": 1})).unwrap();
    let text = fs::read_to_string(d.join("memory-snapshot.json")).unwrap();
    let bumped = text.replace("\"schema_version\":1", "\"schema_version\":2");
    assert_ne!(text, bumped);
    fs::write(d.join("memory-snapshot.json"), bumped).unwrap();
    assert_eq!(
        s.read_snapshot("fp"),
        SnapshotRead::Unavailable(Unavailable::SchemaMismatch)
    );
}

#[test]
fn truncated_or_garbage_snapshot_is_never_admitted() {
    let d = dir("trunc");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"a": [1,2,3], "b": "xxxxxxxxxxxxxxxx"}))
        .unwrap();
    let full = fs::read(d.join("memory-snapshot.json")).unwrap();
    for cut in 0..full.len() {
        fs::write(d.join("memory-snapshot.json"), &full[..cut]).unwrap();
        assert_eq!(
            s.read_snapshot("fp"),
            SnapshotRead::Unavailable(Unavailable::Corrupt),
            "cut {cut}"
        );
    }
    fs::write(d.join("memory-snapshot.json"), b"not json").unwrap();
    assert_eq!(
        s.read_snapshot("fp"),
        SnapshotRead::Unavailable(Unavailable::Corrupt)
    );
}

#[test]
fn crash_mid_rebuild_leaves_prior_snapshot_and_ignores_partial_temp() {
    let d = dir("crash");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"games": 1})).unwrap();
    // a rebuild died after creating a partial temporary sibling
    fs::write(
        d.join("memory-snapshot.json.tmp"),
        b"{\"schema_version\":1,\"sour",
    )
    .unwrap();
    match s.read_snapshot("fp") {
        SnapshotRead::Valid(snap) => assert_eq!(snap.payload, json!({"games": 1})),
        other => panic!("{other:?}"),
    }
    // the next rebuild replaces the stale temporary and succeeds
    s.write_snapshot("fp", json!({"games": 2})).unwrap();
    assert!(!d.join("memory-snapshot.json.tmp").exists());
    match s.read_snapshot("fp") {
        SnapshotRead::Valid(snap) => assert_eq!(snap.payload, json!({"games": 2})),
        other => panic!("{other:?}"),
    }
}

#[test]
fn crash_with_no_prior_snapshot_is_unavailable() {
    let d = dir("crash0");
    fs::write(d.join("memory-snapshot.json.tmp"), b"{\"sche").unwrap();
    let s = MemoryStore::new(&d);
    assert_eq!(
        s.read_snapshot("fp"),
        SnapshotRead::Unavailable(Unavailable::Missing)
    );
}

#[test]
fn failed_replacement_keeps_prior_snapshot() {
    let d = dir("failrep");
    let s = MemoryStore::new(&d);
    s.write_snapshot("fp", json!({"games": 1})).unwrap();
    // the temporary path is occupied by a directory, so the write fails
    fs::remove_file(d.join("memory-snapshot.json.tmp")).ok();
    fs::create_dir_all(d.join("memory-snapshot.json.tmp")).unwrap();
    assert!(s.write_snapshot("fp", json!({"games": 2})).is_err());
    match s.read_snapshot("fp") {
        SnapshotRead::Valid(snap) => assert_eq!(snap.payload, json!({"games": 1})),
        other => panic!("{other:?}"),
    }
}
