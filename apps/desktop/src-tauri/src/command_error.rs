//! The error type of Tauri commands.
//!
//! Wire format: a command error reaches the renderer as one plain JSON string, exactly what a
//! `Result<_, String>` command sent before. The renderer readers depend on that shape:
//! `packs.ts` accepts only a whole string that matches `^[A-Z][A-Z0-9_]{1,63}$`, `settings.ts`
//! compares the trimmed string, and the analytics provider model searches for lowercase codes.
//! So a `CommandError` never adds a prefix, a suffix, a field or a code-plus-detail form.
//!
//! The type exists so that one place owns that wire format (the tests below pin it) and so that
//! a later move to a structured payload is a change to this file, not to every command
//! signature. Commands are migrated one module at a time: a module in `MIGRATED_MODULES` must
//! not declare a `#[tauri::command]` that returns `Result<_, String>` again.

use std::fmt;

use serde::Serialize;

/// Result of a Tauri command.
pub(crate) type CommandResult<T> = Result<T, CommandError>;

/// A closed error code (or, for older commands, the exact string they returned before).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct CommandError(String);

impl CommandError {
    /// The code exactly as the renderer receives it.
    #[cfg(test)]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for CommandError {
    fn from(code: String) -> Self {
        Self(code)
    }
}

impl From<&str> for CommandError {
    fn from(code: &str) -> Self {
        Self(code.to_owned())
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The ratchet for one migrated module. The account modules call it from their own tests, because only account
/// code may name an account module (CORE-003 isolation).
#[cfg(test)]
pub(crate) fn assert_no_string_error_commands(file: &str, source: &str) {
    let mut commands = 0;
    for chunk in source.split("#[tauri::command").skip(1) {
        commands += 1;
        let signature = chunk.split('{').next().unwrap_or("");
        assert!(
            !signature.contains(", String>"),
            "{file}: a #[tauri::command] returns Result<_, String>; use CommandResult"
        );
    }
    assert!(
        commands > 0,
        "{file} is listed as migrated but declares no #[tauri::command]"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Source files whose commands already return `CommandResult`. Add a file here when it is migrated.
    const MIGRATED_MODULES: &[(&str, &str)] = &[
        ("enemy_timers.rs", include_str!("enemy_timers.rs")),
        ("orb/host.rs", include_str!("orb/host.rs")),
        ("capture_host.rs", include_str!("capture_host.rs")),
        ("lab.rs", include_str!("lab.rs")),
        ("commands.rs", include_str!("commands.rs")),
        ("ptt_hotkey.rs", include_str!("ptt_hotkey.rs")),
        ("booster.rs", include_str!("booster.rs")),
        ("post_game_replay.rs", include_str!("post_game_replay.rs")),
        ("risk_test_cue.rs", include_str!("risk_test_cue.rs")),
        ("show_hotkey.rs", include_str!("show_hotkey.rs")),
    ];

    /// Evidence class: synthetic. The renderer must keep receiving the bare string.
    #[test]
    fn serializes_as_the_plain_string_the_renderer_already_reads() {
        let error = CommandError::from("WINDOW_NOT_ALLOWED");
        assert_eq!(
            serde_json::to_string(&error).unwrap(),
            "\"WINDOW_NOT_ALLOWED\""
        );
        let lower = CommandError::from("window_not_allowed".to_owned());
        assert_eq!(
            serde_json::to_string(&lower).unwrap(),
            "\"window_not_allowed\""
        );
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            serde_json::json!("WINDOW_NOT_ALLOWED")
        );
    }

    #[test]
    fn displays_and_exposes_the_same_text() {
        let error = CommandError::from("TIMER_STATE_UNAVAILABLE");
        assert_eq!(error.to_string(), "TIMER_STATE_UNAVAILABLE");
        assert_eq!(error.as_str(), "TIMER_STATE_UNAVAILABLE");
    }

    /// A command body that still builds a `String` error keeps compiling through `?`.
    #[test]
    fn question_mark_converts_string_and_str_errors() {
        fn from_string() -> CommandResult<()> {
            let inner: Result<(), String> = Err("A_CODE".to_owned());
            inner?;
            Ok(())
        }
        fn from_str() -> CommandResult<()> {
            let inner: Result<(), &'static str> = Err("B_CODE");
            inner?;
            Ok(())
        }
        assert_eq!(from_string().unwrap_err().as_str(), "A_CODE");
        assert_eq!(from_str().unwrap_err().as_str(), "B_CODE");
    }

    /// Ratchet: a migrated module must not go back to `Result<_, String>` commands.
    #[test]
    fn migrated_modules_have_no_string_error_commands() {
        for (file, source) in MIGRATED_MODULES {
            assert_no_string_error_commands(file, source);
        }
    }
}
