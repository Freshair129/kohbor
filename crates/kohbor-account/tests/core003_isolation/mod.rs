//! CORE-003 / AC-CORE-003, isolation clause (source and synthetic evidence only).
//!
//! Requirement text: "Account work runs on its own worker and is never awaited by
//! intake, overlay or alert paths." A runtime test cannot show a negative over
//! every future call path, so these tests pin the structural facts that make it
//! true today. They do not prove it under load and are not native or live
//! evidence. See `core_003_isolation_limits` for what stays unproved.

use std::fs;
use std::path::{Path, PathBuf};

fn desktop_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/src")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read source dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Code only: whole-line `//` comments (including docs) are dropped.
fn code(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

const ACCOUNT_TOKENS: &[&str] = &[
    "account_host",
    "account_supabase",
    "account_fake_native",
    "kohbor_account",
    "SupabaseAuth",
    "DesktopAccountHost",
    "AccountHost",
];

/// Account modules themselves, plus the two files that only wire and stop them.
fn is_account_side(rel: &str) -> bool {
    rel.starts_with("account_") || rel == "lib.rs" || rel == "commands.rs"
}

#[test]
fn core_003_intake_overlay_alert_sources_never_reference_account_host() {
    let root = desktop_src();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    // The protected paths named by the requirement must exist, or the scan is vacuous.
    for must in ["intake.rs", "overlay.rs", "risk_admission.rs"] {
        assert!(root.join(must).is_file(), "missing {must}");
    }
    assert!(root.join("audio").is_dir(), "missing audio/");
    let mut scanned = 0;
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        if is_account_side(&rel) {
            continue;
        }
        scanned += 1;
        let text = code(&path);
        for token in ACCOUNT_TOKENS {
            assert!(
                !text.contains(token),
                "{rel} references `{token}`: a non-account path reaches the account host"
            );
        }
    }
    assert!(scanned > 20, "scan too small ({scanned} files)");
}

#[test]
fn core_003_wiring_only_manages_account_state_and_never_hands_it_to_intake() {
    let lib = code(&desktop_src().join("lib.rs"));
    // lib.rs may construct and register account services, and nothing else.
    for (n, line) in lib.lines().enumerate() {
        let account_line =
            ACCOUNT_TOKENS.iter().any(|t| line.contains(t)) || line.contains("account_auth");
        if !account_line {
            continue;
        }
        let ok = line.contains("mod account_")
            || line.contains("app.manage(")
            || line.contains("account_supabase::account_")
            // Opens the small sign-in window at startup; the callee is account-side.
            || line.contains("account_supabase::start_as_login_window(")
            || line.contains("account_host::account_fake_native")
            || line.contains("SupabaseAuth::new(")
            || line.contains("start_refresh_loop")
            || line.contains("shutdown()")
            || line.contains("handle.state::<account_supabase::SupabaseAuth>()");
        assert!(
            ok,
            "lib.rs:{} passes account state elsewhere: {line}",
            n + 1
        );
    }
}

#[test]
fn core_003_account_commands_run_on_blocking_pool_not_the_caller() {
    let text = code(&desktop_src().join("account_supabase.rs"));
    for cmd in ["account_status", "account_sign_in", "account_sign_out"] {
        let at = text
            .find(&format!("fn {cmd}("))
            .unwrap_or_else(|| panic!("missing {cmd}"));
        let body = &text[at..];
        let end = body.find("\n}\n").expect("fn end");
        assert!(
            body[..end].contains("spawn_blocking"),
            "{cmd} does blocking account work on its caller"
        );
    }
    assert!(
        text.contains("thread::Builder::new()") && text.contains("refresh_thread_started"),
        "refresh loop is no longer a dedicated thread"
    );
}

#[test]
fn core_003_account_crate_has_no_dependency_on_local_game_paths() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let toml = fs::read_to_string(&manifest).unwrap();
    let deps = toml.split("[dependencies]").nth(1).unwrap_or("");
    let deps = deps.split("\n[").next().unwrap_or("");
    assert!(
        !deps
            .lines()
            .any(|l| !l.trim().is_empty() && !l.trim().starts_with('#')),
        "kohbor-account gained dependencies: {deps}"
    );
    let lib = code(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"));
    for forbidden in [
        "kohbor_gsi",
        "kohbor_audio",
        "kohbor_events",
        "intake",
        "overlay",
    ] {
        assert!(
            !lib.contains(forbidden),
            "account crate names `{forbidden}`"
        );
    }
    // And no sibling crate depends on the account crate.
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for entry in fs::read_dir(crates).unwrap() {
        let dir = entry.unwrap().path();
        if dir.file_name().is_some_and(|n| n == "kohbor-account") {
            continue;
        }
        if let Ok(t) = fs::read_to_string(dir.join("Cargo.toml")) {
            assert!(
                !t.contains("kohbor-account"),
                "{} depends on it",
                dir.display()
            );
        }
    }
}

#[test]
fn core_003_failed_revoke_then_switch_discards_late_reply_and_local_core_stays_live() {
    use crate::{Account, ContractHarness};
    let mut h = crate::support::driver::Harness::new_isolated();
    h.seed_signed_in_a();
    let core = h.local_core_snapshot();
    h.hold_friend_reply(Account::A, "late_a");
    // A request is pending in the account client; local core is still usable.
    assert!(h.local_core_probe());
    h.fail_revoke();
    h.switch_to_b();
    assert!(h.local_core_probe());
    h.release_friend_reply();
    assert!(!h.friends().contains(&"late_a"), "late A reply populated B");
    assert_eq!(h.local_core_snapshot(), core);
}

/// What this file cannot show (kept as a test so the gap is visible in the run).
#[test]
fn core_003_isolation_limits() {
    // Not shown: that no intake/overlay/alert thread would block on an account lock at
    // runtime. `DesktopAccountHost::with_operation` and `SupabaseAuth::operation` are
    // process-wide mutexes; today nothing outside the account modules takes them. A
    // runtime proof needs the intake/overlay/alert entry points to accept an injected
    // clock/probe and a harness that parks the account worker mid-operation; that is a
    // production seam (not added here: no failing test justifies changing behaviour).
}
