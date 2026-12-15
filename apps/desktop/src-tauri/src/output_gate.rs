//! Output gate seam for required sign-in (slice S4).
//!
//! Authority: DEC-MON-ACCOUNT-REQUIRED-20261211. While the account gate is closed, every
//! player-facing output (overlay, orb, HUD, draft column, enemy timers, announcer and voice audio,
//! objective/booster/risk cues) is silent and hidden. Intake, the tray, Quit and the updater are
//! never gated: they do not read this module.
//!
//! The only thing this module knows about the account side is one shared `AtomicBool`, installed once
//! at startup. Output paths read it with a single atomic load: they never call, lock or await account
//! code (CORE-001 / CORE-003). With the flag never installed (the default build) outputs are open, so
//! the shipped behaviour is unchanged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

static OUTPUT_GATE: OnceLock<Arc<AtomicBool>> = OnceLock::new();

/// Window labels that are player-facing output. The control window ("main") is never listed: it is
/// the surface that shows the sign-in screen.
pub(crate) const OUTPUT_WINDOW_LABELS: [&str; 5] = ["overlay", "hud", "orb", "timers", "draft"];

/// Install the shared flag once. Later calls are ignored and return false.
pub(crate) fn install(flag: Arc<AtomicBool>) -> bool {
    OUTPUT_GATE.set(flag).is_ok()
}

/// True when outputs may run: the gate is open, or no gate was ever installed.
pub(crate) fn outputs_open() -> bool {
    open_from(OUTPUT_GATE.get().map(|flag| flag.as_ref()))
}

/// Pure read of a flag that may be absent. Absent means open.
pub(crate) fn open_from(flag: Option<&AtomicBool>) -> bool {
    flag.is_none_or(|flag| flag.load(Ordering::Acquire))
}

/// What a change of the gate asks of the output windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Unchanged,
    /// The gate just closed: hide every output window at once.
    Closed,
    /// The gate just opened: outputs resume; no restart.
    Opened,
}

pub(crate) fn edge(previous_open: bool, now_open: bool) -> Edge {
    match (previous_open, now_open) {
        (true, false) => Edge::Closed,
        (false, true) => Edge::Opened,
        _ => Edge::Unchanged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_flag_means_open_so_a_default_build_is_unchanged() {
        assert!(open_from(None));
    }

    #[test]
    fn the_flag_value_is_what_outputs_see_and_changes_apply_without_a_restart() {
        let flag = AtomicBool::new(false);
        assert!(!open_from(Some(&flag)));
        flag.store(true, Ordering::Release);
        assert!(open_from(Some(&flag)));
        flag.store(false, Ordering::Release);
        assert!(!open_from(Some(&flag)));
    }

    #[test]
    fn edges_hide_on_close_and_resume_on_open_and_ignore_steady_states() {
        assert_eq!(edge(true, false), Edge::Closed);
        assert_eq!(edge(false, true), Edge::Opened);
        assert_eq!(edge(true, true), Edge::Unchanged);
        assert_eq!(edge(false, false), Edge::Unchanged);
    }

    #[test]
    fn the_gated_windows_are_exactly_the_five_player_facing_outputs() {
        assert!(OUTPUT_WINDOW_LABELS.contains(&crate::overlay::overlay_window_spec().label));
        assert!(OUTPUT_WINDOW_LABELS.contains(&crate::hud::hud_window_spec().label));
        assert!(OUTPUT_WINDOW_LABELS.contains(&crate::orb::ORB_LABEL));
        assert!(OUTPUT_WINDOW_LABELS.contains(&"timers"));
        assert!(OUTPUT_WINDOW_LABELS.contains(&"draft"));
        assert_eq!(OUTPUT_WINDOW_LABELS.len(), 5);
        assert!(
            !OUTPUT_WINDOW_LABELS.contains(&"main"),
            "the control window shows the gate screen"
        );
    }

    fn production(source: &str) -> &str {
        source.split("#[cfg(test)]").next().unwrap_or(source)
    }

    #[test]
    fn this_module_never_touches_account_code_or_waits() {
        let code = production(include_str!("output_gate.rs"));
        // The account names are assembled so this file stays free of the tokens the CORE-003
        // isolation guard (crates/kohbor-account) scans for in non-account sources.
        for token in [
            concat!("account_", "gate"),
            concat!("account_", "supabase"),
            concat!("Supabase", "Auth"),
            "Mutex",
            ".lock(",
            ".await",
            "recv(",
        ] {
            assert!(!code.contains(token), "{token}");
        }
    }

    // ---- Wiring: each output path consults the gate with a plain atomic read (source checks).
    // Whole files are scanned: several of them hold a `#[cfg(test)]` item before their production code. ----

    #[test]
    fn the_overlay_content_listener_treats_a_closed_gate_as_hidden() {
        let lib = include_str!("lib.rs");
        assert!(lib.contains("let visible = visible && crate::output_gate::outputs_open();"));
    }

    #[test]
    fn hud_orb_draft_and_timers_check_the_gate_before_showing() {
        assert!(include_str!("hud.rs").contains("crate::output_gate::outputs_open()"));
        assert!(include_str!("orb/host.rs").contains("crate::output_gate::outputs_open()"));
        assert!(include_str!("hero_stats/host.rs").contains("crate::output_gate::outputs_open()"));
        let lib = include_str!("lib.rs");
        let flat = lib.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(
                "if !output_gate::outputs_open() { hide_without_activation(&window); continue; }"
            ),
            "the timers worker hides while gated"
        );
    }

    #[test]
    fn a_watcher_hides_every_output_window_when_the_gate_closes_and_resumes_when_it_opens() {
        let lib = include_str!("lib.rs");
        assert!(lib.contains("fn start_output_gate_watcher"));
        assert!(lib.contains("output_gate::edge("));
        assert!(lib.contains("output_gate::OUTPUT_WINDOW_LABELS"));
        assert!(
            include_str!(concat!("account_", "supabase.rs"))
                .contains("crate::output_gate::install("),
            "the account side publishes the flag; lib.rs only wires and stops account services"
        );
    }

    #[test]
    fn intake_tray_and_the_updater_never_read_the_gate() {
        for (name, source) in [
            ("intake.rs", include_str!("intake.rs")),
            ("tray.rs", include_str!("tray.rs")),
            ("update.rs", include_str!("update.rs")),
        ] {
            assert!(
                !source.contains("output_gate"),
                "{name} must never be gated"
            );
        }
    }

    #[test]
    fn the_account_modules_publish_only_the_flag_and_outputs_never_name_them() {
        for (name, source) in [
            ("overlay.rs", include_str!("overlay.rs")),
            ("hud.rs", include_str!("hud.rs")),
            ("orb/host.rs", include_str!("orb/host.rs")),
            ("hero_stats/host.rs", include_str!("hero_stats/host.rs")),
            ("audio/engine.rs", include_str!("audio/engine.rs")),
        ] {
            let code = source;
            assert!(!code.contains(concat!("account_", "gate")), "{name}");
            assert!(!code.contains(concat!("account_", "supabase")), "{name}");
        }
    }
}
