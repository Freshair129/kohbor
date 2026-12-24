//! Announcer packs shipped with the app (DEC-BUILTIN-PACKS-20261130).
//!
//! The package files are installer resources (`resources/builtin-packs/`, not in git); the
//! list that pins their exact bytes is compiled in from the tracked `manifest.json`. On start
//! each listed pack that is not installed is installed through `Store::install`, the same
//! path and integrity checks as a file the player picks: nothing here bypasses validation
//! or grants publisher authority (the record stays `local_import`; "built-in" is a host label
//! derived from the pinned container hash).
//!
//! The host remembers every built-in pack it has seen installed in a small state file. A
//! pack that was seen and is no longer installed was removed by the player and is never
//! reinstalled. A rejected pack is not remembered, so it is retried on each start and is
//! rejected again by the store's stored request result (same request id).
//!
//! Once, on a new install or the first start after an update from an older version, every
//! built-in pack is equipped. The state file records it, and the player's choices are never
//! overridden afterwards.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use kohbor_pack::store::{
    ActivationPolicy, ActivationState, InstallRequest, LoadoutDesired, LoadoutStatus, NoHook,
    Status, Store, MAX_EQUIPPED_PACKS,
};
use serde_json::{json, Value};

const MANIFEST_JSON: &str = include_str!("../../resources/builtin-packs/manifest.json");
pub const STATE_FILE_NAME: &str = "builtin-packs.json";
const STATE_SCHEMA: &str = "1.0.0";
const PROFILE_ID: &str = "default";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinPack {
    pub file: String,
    pub package_id: String,
    pub revision: u64,
    pub container_sha256: String,
}

/// Parse a built-in manifest. Strict: any malformed entry makes the whole list empty.
pub fn parse_manifest(text: &str) -> Option<Vec<BuiltinPack>> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value.get("schema_version")?.as_str()? != "1.0.0" {
        return None;
    }
    let mut packs = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in value.get("packs")?.as_array()? {
        let file = entry.get("file")?.as_str()?;
        let package_id = entry.get("package_id")?.as_str()?;
        let revision = entry.get("revision")?.as_u64()?;
        let sha = entry.get("container_sha256")?.as_str()?;
        let file_ok = !file.is_empty()
            && file.len() <= 128
            && file
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
            && !file.starts_with('.');
        let sha_ok = sha.len() == 64
            && sha
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        if !file_ok || !sha_ok || package_id.is_empty() || revision == 0 || !seen.insert(sha) {
            return None;
        }
        packs.push(BuiltinPack {
            file: file.to_owned(),
            package_id: package_id.to_owned(),
            revision,
            container_sha256: sha.to_owned(),
        });
    }
    Some(packs)
}

/// The compiled-in list (empty if the tracked manifest were malformed; a unit test keeps it valid).
pub fn shipped() -> &'static [BuiltinPack] {
    static PACKS: OnceLock<Vec<BuiltinPack>> = OnceLock::new();
    PACKS.get_or_init(|| parse_manifest(MANIFEST_JSON).unwrap_or_default())
}

/// True when an installed container is byte-for-byte one of the shipped packs.
pub fn is_builtin(container_sha256: &str) -> bool {
    shipped()
        .iter()
        .any(|pack| pack.container_sha256 == container_sha256)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackOutcome {
    Installed(String),
    AlreadyInstalled,
    RemovedByPlayer,
    FileMissing,
    Rejected(String),
    Failed,
}

impl PackOutcome {
    fn code(&self) -> String {
        match self {
            Self::Installed(_) => "installed".to_owned(),
            Self::AlreadyInstalled => "already_installed".to_owned(),
            Self::RemovedByPlayer => "removed_by_player".to_owned(),
            Self::FileMissing => "file_missing".to_owned(),
            Self::Rejected(reason) => format!("rejected:{reason}"),
            Self::Failed => "failed".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncReport {
    /// The resource folder is absent; nothing was read or written.
    FolderMissing,
    /// The state file exists but cannot be read; nothing is installed so a removal is never undone.
    StateUnreadable,
    Done {
        packs: Vec<(String, PackOutcome)>,
        activated: Option<String>,
    },
}

#[derive(Debug, Default)]
struct State {
    /// (package_id, container_sha256) of every built-in pack seen installed.
    offered: BTreeSet<(String, String)>,
    /// The default loadout was equipped; optional in the file, absent means not yet.
    default_loadout_applied: bool,
}

fn read_state(path: &Path) -> Result<State, ()> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
        Err(_) => return Err(()),
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| ())?;
    if value.get("schema_version").and_then(Value::as_str) != Some(STATE_SCHEMA) {
        return Err(());
    }
    let mut state = State {
        default_loadout_applied: value
            .get("default_loadout_applied")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        ..State::default()
    };
    for entry in value.get("offered").and_then(Value::as_array).ok_or(())? {
        let package_id = entry.get("package_id").and_then(Value::as_str).ok_or(())?;
        let sha = entry
            .get("container_sha256")
            .and_then(Value::as_str)
            .ok_or(())?;
        state
            .offered
            .insert((package_id.to_owned(), sha.to_owned()));
    }
    Ok(state)
}

fn write_state(path: &Path, state: &State) -> std::io::Result<()> {
    let offered: Vec<Value> = state
        .offered
        .iter()
        .map(|(package_id, sha)| json!({"package_id": package_id, "container_sha256": sha}))
        .collect();
    let bytes = serde_json::to_vec_pretty(&json!({
        "schema_version": STATE_SCHEMA,
        "offered": offered,
        "default_loadout_applied": state.default_loadout_applied,
    }))
    .map_err(std::io::Error::other)?;
    crate::atomic::write(path, &bytes)
}

fn request_id(pack: &BuiltinPack) -> String {
    format!("req_builtin_{}", &pack.container_sha256[..32])
}

/// Install the missing built-in packs. `dir` is `<resource dir>/builtin-packs` (None when the
/// resource directory itself is unknown). Activates the first newly installed built-in pack only
/// when no pack is active (first activation is never deferred, EVENT-AUDIO-SPEC 7.1).
pub fn sync(
    store: &mut Store<NoHook>,
    packs: &[BuiltinPack],
    dir: Option<&Path>,
    state_path: &Path,
    activation: &ActivationState,
) -> SyncReport {
    let Some(dir) = dir.filter(|dir| dir.is_dir()) else {
        return SyncReport::FolderMissing;
    };
    let Ok(mut state) = read_state(state_path) else {
        return SyncReport::StateUnreadable;
    };
    let mut changed = false;
    let mut outcomes = Vec::new();
    let mut newly_installed = Vec::new();
    for pack in packs {
        let records = store.records();
        let present = records.iter().any(|record| {
            record.container_sha256 == pack.container_sha256
                || (record.package_id == pack.package_id && record.revision >= pack.revision)
        });
        let key = (pack.package_id.clone(), pack.container_sha256.clone());
        let outcome = if present {
            changed |= state.offered.insert(key);
            PackOutcome::AlreadyInstalled
        } else if state
            .offered
            .iter()
            .any(|(package_id, _)| package_id == &pack.package_id)
        {
            PackOutcome::RemovedByPlayer
        } else {
            let source: PathBuf = dir.join(&pack.file);
            if !source.is_file() {
                PackOutcome::FileMissing
            } else {
                let request = InstallRequest {
                    request_id: request_id(pack),
                    profile_id: PROFILE_ID.to_owned(),
                    source_path: source,
                    expected_container_sha256: pack.container_sha256.clone(),
                    project_binding: None,
                    activation_policy: ActivationPolicy::Never,
                };
                match store.install(&request) {
                    Ok(result) if result.status != Status::Rejected => match result.record {
                        Some(record) => {
                            changed |= state.offered.insert(key);
                            newly_installed.push(record.install_id.clone());
                            PackOutcome::Installed(record.install_id)
                        }
                        None => PackOutcome::Failed,
                    },
                    Ok(result) => {
                        PackOutcome::Rejected(result.reason.unwrap_or_else(|| "UNKNOWN".to_owned()))
                    }
                    Err(_) => PackOutcome::Failed,
                }
            }
        };
        outcomes.push((pack.package_id.clone(), outcome));
    }
    let had_active = store.active().is_some();
    let complete = outcomes.iter().all(|(_, outcome)| {
        matches!(
            outcome,
            PackOutcome::Installed(_)
                | PackOutcome::AlreadyInstalled
                | PackOutcome::RemovedByPlayer
        )
    });
    let mut activated = None;
    if complete && !state.default_loadout_applied && equip_default(store, packs, activation) {
        state.default_loadout_applied = true;
        changed = true;
        if !had_active {
            activated = store.active().map(|active| active.install_id);
        }
    }
    if changed {
        if let Err(error) = write_state(state_path, &state) {
            crate::log_warn!(
                "audio",
                "builtin_packs_state_unwritten",
                "built-in pack state could not be saved",
                reason = error.kind().to_string(),
            );
        }
    }
    // With an incomplete set the default loadout waits, but the app still needs a voice.
    if store.active().is_none() {
        if let Some(install_id) = newly_installed.first() {
            let request = format!("req_builtin_activate_{}", install_id);
            if let Ok(result) = store.activate(
                &request,
                install_id,
                ActivationPolicy::NowIfIdle,
                activation,
            ) {
                if result.status == Status::Active {
                    activated = Some(install_id.clone());
                }
            }
        }
    }
    SyncReport::Done {
        packs: outcomes,
        activated,
    }
}

/// Equip every installed built-in pack in manifest order, then what the player had
/// equipped while slots remain. Event locks and match consistency stay as they are.
/// True when the store took the loadout, at once or deferred until the match ends.
fn equip_default(
    store: &mut Store<NoHook>,
    packs: &[BuiltinPack],
    activation: &ActivationState,
) -> bool {
    let current = store
        .pending_loadout()
        .unwrap_or_else(|| store.loadout())
        .clone();
    let records = store.records();
    let mut chosen: Vec<(String, String)> = packs
        .iter()
        .filter_map(|pack| {
            let equipped = current
                .equipped
                .iter()
                .find(|equipped| equipped.package_id == pack.package_id);
            let install_id = match equipped {
                Some(equipped) => equipped.install_id.clone(),
                None => records
                    .iter()
                    .filter(|record| record.package_id == pack.package_id)
                    .max_by_key(|record| record.revision)?
                    .install_id
                    .clone(),
            };
            Some((pack.package_id.clone(), install_id))
        })
        .collect();
    if chosen.is_empty() {
        return false;
    }
    for equipped in &current.equipped {
        if !chosen.iter().any(|(id, _)| id == &equipped.package_id) {
            chosen.push((equipped.package_id.clone(), equipped.install_id.clone()));
        }
    }
    chosen.truncate(MAX_EQUIPPED_PACKS);
    let desired = LoadoutDesired {
        install_ids: chosen
            .into_iter()
            .map(|(_, install_id)| install_id)
            .collect(),
        event_locks: current.event_locks,
        match_consistency: current.match_consistency,
    };
    matches!(
        store.set_loadout(
            "req_builtin_default_loadout",
            &desired,
            ActivationPolicy::NowIfIdle,
            activation,
        ),
        Ok(result) if result.status != LoadoutStatus::Rejected
    )
}

/// Log one line per pack (and one for a skipped run) without paths.
pub fn log_report(report: &SyncReport) {
    match report {
        SyncReport::FolderMissing => crate::log_info!(
            "audio",
            "builtin_packs_skipped",
            "built-in announcer packs are not bundled with this build",
            reason = "RESOURCE_FOLDER_MISSING",
        ),
        SyncReport::StateUnreadable => crate::log_warn!(
            "audio",
            "builtin_packs_skipped",
            "built-in pack state is unreadable; nothing installed so a removal is not undone",
            reason = "STATE_UNREADABLE",
        ),
        SyncReport::Done { packs, activated } => {
            for (package_id, outcome) in packs {
                crate::log_info!(
                    "audio",
                    "builtin_pack",
                    "built-in announcer pack checked",
                    package_id = package_id.clone(),
                    outcome = outcome.code(),
                );
            }
            if let Some(install_id) = activated {
                crate::log_info!(
                    "audio",
                    "builtin_pack_activated",
                    "no pack was active, so a built-in pack was activated",
                    install_id = install_id.clone(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::prewarm::test_support::{catalog, package, BindingSpec, Package, TempDir};
    use kohbor_pack::Limits;

    fn fixture(temp: &TempDir, package_id: &str) -> Package {
        package(
            temp,
            package_id,
            &[BindingSpec {
                event_id: "first_blood",
                tier: None,
                samples: 480,
                visual: false,
                visual_tail_ms: 0,
            }],
        )
    }

    struct World {
        _temp: TempDir,
        store: Store<NoHook>,
        dir: PathBuf,
        state: PathBuf,
        packs: Vec<BuiltinPack>,
    }

    /// Two synthetic packs copied byte-for-byte into a resource folder.
    fn world(label: &str) -> World {
        let temp = TempDir::new(label);
        let dir = temp.path().join("builtin-packs");
        std::fs::create_dir_all(&dir).unwrap();
        let mut packs = Vec::new();
        for id in ["builtin-test-a", "builtin-test-b"] {
            let source = TempDir::new(&format!("{label}-{id}"));
            let built = fixture(&source, id);
            let file = format!("{id}-r1.zip");
            std::fs::copy(&built.package_path, dir.join(&file)).unwrap();
            packs.push(BuiltinPack {
                file,
                package_id: id.to_owned(),
                revision: 1,
                container_sha256: built.digest.clone(),
            });
        }
        let store = Store::open(&temp.path().join("media"), catalog(), Limits::default()).unwrap();
        let state = temp.path().join(STATE_FILE_NAME);
        World {
            _temp: temp,
            store,
            dir,
            state,
            packs,
        }
    }

    fn run(world: &mut World) -> SyncReport {
        sync(
            &mut world.store,
            &world.packs,
            Some(&world.dir),
            &world.state,
            &ActivationState::default(),
        )
    }

    fn outcomes(report: &SyncReport) -> Vec<PackOutcome> {
        match report {
            SyncReport::Done { packs, .. } => packs.iter().map(|(_, o)| o.clone()).collect(),
            other => panic!("unexpected report {other:?}"),
        }
    }

    #[test]
    fn shipped_manifest_is_valid_and_lists_the_three_owner_packs() {
        let packs = parse_manifest(MANIFEST_JSON).expect("tracked manifest parses");
        let ids: Vec<_> = packs.iter().map(|pack| pack.package_id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "kohbor-banner-lab-vrzo-th",
                "kohbor-banner-lab-nakom",
                "kohbor-banner-lab-sniper-ult"
            ]
        );
        assert!(is_builtin(&packs[0].container_sha256));
        assert!(!is_builtin(&"0".repeat(64)));
    }

    #[test]
    fn installs_missing_packs_and_activates_the_first_when_none_is_active() {
        let mut world = world("builtin-install");
        let report = run(&mut world);
        let outcome = outcomes(&report);
        assert!(matches!(outcome[0], PackOutcome::Installed(_)));
        assert!(matches!(outcome[1], PackOutcome::Installed(_)));
        let records = world.store.records();
        assert_eq!(records.len(), 2);
        assert!(records
            .iter()
            .all(|record| record.authority_class.as_str() == "local_import"));
        let SyncReport::Done { activated, .. } = report else {
            unreachable!()
        };
        let active = world.store.active().expect("first built-in pack is active");
        assert_eq!(Some(active.install_id), activated);
        assert_eq!(active.package_id, "builtin-test-a");
    }

    #[test]
    fn skips_installed_packs_and_does_not_change_the_active_pack() {
        let mut world = world("builtin-skip");
        run(&mut world);
        let first_active = world.store.active().unwrap().install_id;
        let report = run(&mut world);
        assert_eq!(
            outcomes(&report),
            [PackOutcome::AlreadyInstalled, PackOutcome::AlreadyInstalled]
        );
        assert_eq!(world.store.records().len(), 2);
        assert_eq!(world.store.active().unwrap().install_id, first_active);
        let SyncReport::Done { activated, .. } = report else {
            unreachable!()
        };
        assert_eq!(activated, None);
    }

    #[test]
    fn upgrade_keeps_a_player_pack_equipped_after_the_built_ins() {
        let mut world = world("builtin-keep-active");
        let other_dir = TempDir::new("builtin-other");
        let other = fixture(&other_dir, "player-pack");
        let installed =
            crate::media::prewarm::test_support::install(&mut world.store, &other, "req-player-1");
        let id = installed.record.unwrap().install_id;
        crate::media::prewarm::test_support::activate(&mut world.store, "req-player-act", &id);
        run(&mut world);
        assert_eq!(
            equipped(&world),
            ["builtin-test-a", "builtin-test-b", "player-pack"]
        );
    }

    fn equipped(world: &World) -> Vec<String> {
        world
            .store
            .loadout()
            .equipped
            .iter()
            .map(|pack| pack.package_id.clone())
            .collect()
    }

    #[test]
    fn fresh_install_equips_every_built_in_pack_in_manifest_order() {
        let mut world = world("builtin-fresh-loadout");
        run(&mut world);
        assert_eq!(equipped(&world), ["builtin-test-a", "builtin-test-b"]);
    }

    #[test]
    fn upgrade_with_one_active_built_in_equips_the_others_once() {
        let mut world = world("builtin-upgrade");
        run(&mut world);
        // What an older version left behind: one pack active, no record of a default loadout.
        let first = world.store.loadout().equipped[0].install_id.clone();
        crate::media::prewarm::test_support::activate(&mut world.store, "req-old-single", &first);
        let mut state = read_state(&world.state).unwrap();
        state.default_loadout_applied = false;
        write_state(&world.state, &state).unwrap();
        assert_eq!(equipped(&world), ["builtin-test-a"]);
        run(&mut world);
        assert_eq!(equipped(&world), ["builtin-test-a", "builtin-test-b"]);
    }

    #[test]
    fn a_later_start_does_not_undo_the_player_choice() {
        let mut world = world("builtin-once");
        run(&mut world);
        let second = world.store.loadout().equipped[1].install_id.clone();
        crate::media::prewarm::test_support::activate(&mut world.store, "req-player-one", &second);
        run(&mut world);
        assert_eq!(equipped(&world), ["builtin-test-b"]);
    }

    #[test]
    fn an_incomplete_set_is_not_recorded_as_applied() {
        let mut world = world("builtin-incomplete");
        let file = world.dir.join(&world.packs[1].file);
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        run(&mut world);
        assert_eq!(equipped(&world), ["builtin-test-a"]);
        std::fs::write(&file, bytes).unwrap();
        run(&mut world);
        assert_eq!(equipped(&world), ["builtin-test-a", "builtin-test-b"]);
    }

    #[test]
    fn respects_a_pack_the_player_removed() {
        let mut world = world("builtin-removed");
        run(&mut world);
        let removable = world
            .store
            .records()
            .into_iter()
            .find(|record| record.package_id == "builtin-test-b")
            .unwrap();
        // The player takes it out of the loadout first: an equipped pack cannot be removed.
        let kept = world.store.loadout().equipped[0].install_id.clone();
        crate::media::prewarm::test_support::activate(&mut world.store, "req-player-keep", &kept);
        world
            .store
            .uninstall(&removable.install_id)
            .expect("inactive pack can be removed");
        let report = run(&mut world);
        assert_eq!(
            outcomes(&report),
            [PackOutcome::AlreadyInstalled, PackOutcome::RemovedByPlayer]
        );
        assert!(world
            .store
            .records()
            .iter()
            .all(|record| record.package_id != "builtin-test-b"));
        // Still respected after another restart.
        assert_eq!(outcomes(&run(&mut world))[1], PackOutcome::RemovedByPlayer);
    }

    #[test]
    fn missing_folder_is_a_no_op() {
        let mut world = world("builtin-nofolder");
        let missing = world.dir.join("absent");
        let report = sync(
            &mut world.store,
            &world.packs,
            Some(&missing),
            &world.state,
            &ActivationState::default(),
        );
        assert_eq!(report, SyncReport::FolderMissing);
        let none = sync(
            &mut world.store,
            &world.packs,
            None,
            &world.state,
            &ActivationState::default(),
        );
        assert_eq!(none, SyncReport::FolderMissing);
        assert!(world.store.records().is_empty());
        assert!(
            !world.state.exists(),
            "no state is written without the folder"
        );
    }

    #[test]
    fn missing_file_is_reported_and_others_still_install() {
        let mut world = world("builtin-nofile");
        std::fs::remove_file(world.dir.join(&world.packs[0].file)).unwrap();
        let report = run(&mut world);
        let outcome = outcomes(&report);
        assert_eq!(outcome[0], PackOutcome::FileMissing);
        assert!(matches!(outcome[1], PackOutcome::Installed(_)));
    }

    #[test]
    fn rejected_pack_stays_rejected_and_is_not_remembered() {
        let mut world = world("builtin-rejected");
        // Alter one byte: the pinned hash no longer matches, so the store rejects it.
        let path = world.dir.join(&world.packs[0].file);
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        std::fs::write(&path, bytes).unwrap();
        for _ in 0..2 {
            let report = run(&mut world);
            let outcome = outcomes(&report);
            assert!(
                matches!(&outcome[0], PackOutcome::Rejected(_)),
                "{outcome:?}"
            );
            assert!(world
                .store
                .records()
                .iter()
                .all(|record| record.package_id != "builtin-test-a"));
        }
        let state = read_state(&world.state).unwrap();
        assert!(state.offered.iter().all(|(id, _)| id != "builtin-test-a"));
    }

    #[test]
    fn unreadable_state_installs_nothing() {
        let mut world = world("builtin-badstate");
        std::fs::write(&world.state, b"{not json").unwrap();
        assert_eq!(run(&mut world), SyncReport::StateUnreadable);
        assert!(world.store.records().is_empty());
    }

    #[test]
    fn manifest_parser_rejects_unsafe_entries() {
        let bad_file = r#"{"schema_version":"1.0.0","packs":[{"file":"../x.zip","package_id":"a","revision":1,"container_sha256":"00000000000000000000000000000000000000000000000000000000000000aa"}]}"#;
        assert_eq!(parse_manifest(bad_file), None);
        let bad_sha = r#"{"schema_version":"1.0.0","packs":[{"file":"x.zip","package_id":"a","revision":1,"container_sha256":"XYZ"}]}"#;
        assert_eq!(parse_manifest(bad_sha), None);
    }
}
