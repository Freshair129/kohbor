//! The opt-in diagnostics of a support report: a closed allow-list, built by the host.
//!
//! Every value is checked against `docs/data/support-ticket-fields.json`; a value that is not listed is
//! `unknown`, a log module or event that is not listed is `other`. Log message text and log fields are never
//! read, and renderer log lines are not counted.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::logging::{Level, LogEntry};

use super::spec;

/// The event name `log_frontend` gives every renderer line; those are not host errors.
const RENDERER_EVENT: &str = "frontend";

pub(crate) struct ErrorRow {
    pub module: String,
    pub event: String,
    pub count: u32,
    pub last_minute: String,
}

pub(crate) struct Diagnostics {
    pub commit: String,
    pub channel: String,
    pub windows_build: String,
    pub game_phase: String,
    pub gsi: String,
    pub capture: String,
    pub update: String,
    pub recent_errors: Vec<ErrorRow>,
}

impl Diagnostics {
    /// The object a ticket carries: the same closed field list as the copied text.
    pub(crate) fn to_json(&self) -> Value {
        let recent: Vec<Value> = self
            .recent_errors
            .iter()
            .map(|row| {
                json!({ "module": row.module, "event": row.event, "count": row.count, "last_minute": row.last_minute })
            })
            .collect();
        json!({
            "commit": self.commit,
            "channel": self.channel,
            "windows_build": self.windows_build,
            "game_phase": self.game_phase,
            "gsi": self.gsi,
            "capture": self.capture,
            "update": self.update,
            "recent_errors": recent,
        })
    }
}

/// What the host knows, before the allow-list is applied. `None` means not known.
#[derive(Default)]
pub(crate) struct Facts<'a> {
    pub commit: Option<&'a str>,
    pub channel: Option<&'a str>,
    pub windows_build: Option<u32>,
    pub game_phase: Option<&'a str>,
    pub gsi: Option<&'a str>,
    pub capture: Option<&'a str>,
    pub update: Option<&'a str>,
}

fn unknown() -> String {
    "unknown".to_owned()
}

fn listed(value: Option<&str>, allowed: &[String]) -> String {
    value
        .filter(|value| allowed.iter().any(|entry| entry == value))
        .map_or_else(unknown, str::to_owned)
}

/// A short commit id, optionally marked `-dirty`.
fn commit(value: Option<&str>) -> String {
    value
        .filter(|value| {
            let id = value.strip_suffix("-dirty").unwrap_or(value);
            (7..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map_or_else(unknown, str::to_owned)
}

/// `2026-12-24T10:31:05.000Z` to `2026-12-24T10:31Z`.
fn minute(timestamp: &str) -> String {
    let shape = b"0000-00-00T00:00";
    let matches = timestamp.len() >= shape.len()
        && timestamp.bytes().zip(shape).all(|(found, wanted)| {
            if *wanted == b'0' {
                found.is_ascii_digit()
            } else {
                found == *wanted
            }
        });
    match timestamp.get(..shape.len()) {
        Some(head) if matches => format!("{head}Z"),
        _ => unknown(),
    }
}

/// Host warnings and errors grouped by listed module and event, newest first.
fn recent_errors(entries: &[LogEntry]) -> Vec<ErrorRow> {
    let limits = &spec().recent_errors;
    let name = |value: &str, allowed: &[String]| {
        if allowed.iter().any(|entry| entry == value) {
            value.to_owned()
        } else {
            "other".to_owned()
        }
    };
    // (module, event) to (count, newest sequence number, its minute)
    let mut groups: HashMap<(String, String), (u32, u64, String)> = HashMap::new();
    for entry in entries {
        if !matches!(entry.level, Level::Error | Level::Warn) || entry.event == RENDERER_EVENT {
            continue;
        }
        let key = (
            name(&entry.module, &limits.modules),
            name(&entry.event, &limits.events),
        );
        let group = groups.entry(key).or_insert((0, 0, unknown()));
        group.0 = group.0.saturating_add(1);
        if entry.seq >= group.1 {
            group.1 = entry.seq;
            group.2 = minute(&entry.ts);
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|group| std::cmp::Reverse(group.1 .1));
    groups
        .into_iter()
        .take(limits.max_rows)
        .map(|((module, event), (count, _, last_minute))| ErrorRow {
            module,
            event,
            count,
            last_minute,
        })
        .collect()
}

pub(crate) fn collect(facts: &Facts<'_>, entries: &[LogEntry]) -> Diagnostics {
    let spec = spec();
    Diagnostics {
        commit: commit(facts.commit),
        channel: listed(facts.channel, &spec.channel),
        windows_build: facts
            .windows_build
            .filter(|build| (10_000..=99_999).contains(build))
            .map_or_else(unknown, |build| build.to_string()),
        game_phase: listed(facts.game_phase, &spec.game_phase),
        gsi: listed(facts.gsi, &spec.gsi),
        capture: listed(facts.capture, &spec.capture),
        update: listed(facts.update, &spec.update),
        recent_errors: recent_errors(entries),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::{collect_test_logs, Fields};
    use crate::support::report::{build, Draft};

    const PRIVATE: [&str; 6] = [
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2ln",
        "76561198000000001",
        "SomePlayerName",
        "8012345678",
        r"C:\Users\somchai\secret.txt",
        "somchai@example.com",
    ];

    #[test]
    fn private_values_in_the_log_never_reach_the_report() {
        let entries = collect_test_logs(|| {
            for value in PRIVATE {
                let fields = Fields::from_iter([(value.to_owned(), json!(value))]);
                // As message and field, then as a module and event name.
                crate::logging::emit(Level::Error, "audio", "device_lost", value, fields.clone());
                crate::logging::emit(Level::Warn, value, value, value, fields);
            }
        });
        assert_eq!(entries.len(), PRIVATE.len() * 2);
        let draft = Draft {
            kind: "bug".into(),
            area: "unsure".into(),
            title: "Title".into(),
            body: "Nothing private here.".into(),
            locale: "th".into(),
            include_diagnostics: true,
            report_ref: None,
        };
        let facts = Facts {
            commit: Some(PRIVATE[4]),
            channel: Some(PRIVATE[2]),
            gsi: Some(PRIVATE[0]),
            capture: Some(PRIVATE[3]),
            update: Some(PRIVATE[5]),
            game_phase: Some(PRIVATE[1]),
            windows_build: None,
        };
        let (_, text) = build(&draft, "1.0.0", || collect(&facts, &entries)).expect("valid draft");
        for value in PRIVATE {
            assert!(!text.contains(value), "{value}");
        }
        assert!(text.contains("- audio/device_lost count=6 "));
        assert!(text.contains("- other/other count=6 "));
    }

    #[test]
    fn unlisted_or_missing_facts_are_unknown() {
        let diagnostics = collect(&Facts::default(), &[]);
        for value in [
            diagnostics.commit,
            diagnostics.channel,
            diagnostics.windows_build,
            diagnostics.game_phase,
            diagnostics.gsi,
            diagnostics.capture,
            diagnostics.update,
        ] {
            assert_eq!(value, "unknown");
        }
        assert_eq!(commit(Some("abc123def-dirty")), "abc123def-dirty");
        assert_eq!(minute("2026-12-24T10:31:05.000Z"), "2026-12-24T10:31Z");
        assert_eq!(minute("yesterday"), "unknown");
    }

    #[test]
    fn only_host_warnings_and_errors_count_and_at_most_twenty_rows_are_kept() {
        let entries = collect_test_logs(|| {
            let log = |level, module: &str, event: &str| {
                crate::logging::emit(level, module, event, "text", Fields::new());
            };
            log(Level::Info, "audio", "device_lost");
            log(Level::Error, "audio", RENDERER_EVENT);
            for event in spec().recent_errors.events.iter().take(25) {
                log(Level::Warn, "audio", event);
            }
        });
        let rows = recent_errors(&entries);
        assert_eq!(rows.len(), 20);
        assert_eq!(rows[0].event, spec().recent_errors.events[24]);
    }
}
