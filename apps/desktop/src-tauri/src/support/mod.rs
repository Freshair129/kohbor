//! Support report, stage A: the host builds the text, the user copies it. No network, no storage.
//!
//! The closed field list has one home, `docs/data/support-ticket-fields.json`.

mod diagnostics;
mod report;

use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::Manager;

use crate::intake::{self, IntakeState};

#[derive(Deserialize)]
struct Reference {
    prefix: String,
    length: usize,
    alphabet: String,
}

#[derive(Deserialize)]
struct Chars {
    min: usize,
    max: usize,
}

impl Chars {
    fn holds(&self, text: &str) -> bool {
        (self.min..=self.max).contains(&text.chars().count())
    }
}

#[derive(Deserialize)]
struct RecentErrors {
    max_rows: usize,
    modules: Vec<String>,
    events: Vec<String>,
}

#[derive(Deserialize)]
struct Spec {
    reference: Reference,
    types: Vec<String>,
    areas: Vec<String>,
    title_chars: Chars,
    body_chars: Chars,
    locales: Vec<String>,
    #[cfg(test)]
    diagnostics_fields: Vec<String>,
    channel: Vec<String>,
    game_phase: Vec<String>,
    gsi: Vec<String>,
    capture: Vec<String>,
    update: Vec<String>,
    recent_errors: RecentErrors,
}

fn spec() -> &'static Spec {
    static SPEC: OnceLock<Spec> = OnceLock::new();
    SPEC.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../docs/data/support-ticket-fields.json"
        ))
        .expect("the embedded support field list is valid")
    })
}

/// Reads the states the app already keeps; a state that is not there stays unknown.
fn host_diagnostics(app: &tauri::AppHandle) -> diagnostics::Diagnostics {
    let version = crate::version::AppVersion::current();
    let state = app.try_state::<crate::AppState>();
    let (game_phase, gsi) = match state.as_ref() {
        Some(state) => {
            let shared = intake::lock(&state.runtime.shared);
            let phase =
                crate::measure::map_phase(&shared.state, shared.phase, shared.uptime_secs());
            let gsi = match shared.state {
                IntakeState::NotConfigured(_) => "not_configured",
                IntakeState::Unavailable(code) if spec().gsi.iter().any(|c| c == code) => code,
                IntakeState::Unavailable(_) => "unavailable",
                IntakeState::Listening => match shared.last_age_ms_at(std::time::Instant::now()) {
                    None => "listening",
                    Some(age) if age <= kohbor_gsi::FRESH_MAX_AGE_MS => "receiving",
                    Some(_) => "stale",
                },
            };
            (Some(crate::measure::phase_label(phase)), Some(gsi))
        }
        None => (None, None),
    };
    let update = state.as_ref().map(|state| state.updater.state_code());
    let capture = crate::capture_host::capture_status();
    let facts = diagnostics::Facts {
        commit: version.git_commit.as_deref(),
        channel: Some(crate::measure::channel().as_str()),
        windows_build: crate::measure::windows_build(),
        game_phase,
        gsi,
        capture: capture["phase"].as_str(),
        update,
    };
    diagnostics::collect(&facts, &crate::logging::entries())
}

/// The reference and the exact text to copy; `null` when the form is refused.
#[tauri::command]
pub(crate) fn support_report_build(
    webview: tauri::Webview,
    app: tauri::AppHandle,
    draft: report::Draft,
) -> Option<Value> {
    if webview.label() != "control" {
        return None;
    }
    report::build(&draft, env!("CARGO_PKG_VERSION"), || host_diagnostics(&app))
        .map(|(report_ref, text)| json!({ "report_ref": report_ref, "text": text }))
}
