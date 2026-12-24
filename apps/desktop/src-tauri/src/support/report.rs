//! Checks a report draft and builds the exact text the user copies. Nothing is stored or sent here.

use std::fmt::Write as _;

use serde::Deserialize;

use super::diagnostics::Diagnostics;
use super::spec;

/// The form as the renderer sends it. An unknown field rejects the whole request.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Draft {
    #[serde(rename = "type")]
    pub kind: String,
    pub area: String,
    pub title: String,
    pub body: String,
    pub locale: String,
    pub include_diagnostics: bool,
    /// Kept while the same form is edited and previewed again.
    pub report_ref: Option<String>,
}

/// Line endings normalised, other control characters removed, ends trimmed.
pub(crate) fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| if c == '\r' { '\n' } else { c })
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .to_owned()
}

pub(crate) fn valid_ref(value: &str) -> bool {
    value
        .strip_prefix(spec().reference.prefix.as_str())
        .is_some_and(|code| {
            code.len() == spec().reference.length
                && code.chars().all(|c| spec().reference.alphabet.contains(c))
        })
}

/// `KBR-` and 6 Crockford base32 characters. `None` when Windows gives no random bytes.
pub(crate) fn new_ref() -> Option<String> {
    let mut bytes = vec![0_u8; spec().reference.length];
    getrandom::getrandom(&mut bytes).ok()?;
    let alphabet = spec().reference.alphabet.as_bytes();
    let code = bytes
        .iter()
        .map(|byte| char::from(alphabet[usize::from(*byte) % alphabet.len()]));
    Some(spec().reference.prefix.chars().chain(code).collect())
}

/// A draft that passed the closed list and the length limits, with its reference.
pub(crate) struct Checked {
    pub report_ref: String,
    pub title: String,
    pub body: String,
}

/// `None` when the draft is outside the closed list or the length limits.
pub(crate) fn check(draft: &Draft) -> Option<Checked> {
    let spec = spec();
    let title = clean(&draft.title).replace(['\n', '\t'], " ");
    let body = clean(&draft.body);
    if !spec.types.contains(&draft.kind)
        || !spec.areas.contains(&draft.area)
        || !spec.locales.contains(&draft.locale)
        || !spec.title_chars.holds(&title)
        || !spec.body_chars.holds(&body)
    {
        return None;
    }
    let report_ref = match &draft.report_ref {
        Some(existing) if valid_ref(existing) => existing.clone(),
        _ => new_ref()?,
    };
    Some(Checked {
        report_ref,
        title,
        body,
    })
}

/// The text the user copies.
pub(crate) fn text(
    draft: &Draft,
    checked: &Checked,
    app_version: &str,
    diagnostics: Option<&Diagnostics>,
) -> String {
    let Checked {
        report_ref,
        title,
        body,
    } = checked;
    let mut text = format!(
        "Kohbor report {report_ref}\ntype: {}\narea: {}\napp_version: {app_version}\nlocale: {}\ntitle: {title}\n\nbody:\n{body}\n",
        draft.kind, draft.area, draft.locale
    );
    if let Some(d) = diagnostics {
        let _ = write!(
            text,
            "\ndiagnostics:\ncommit: {}\nchannel: {}\nwindows_build: {}\ngame_phase: {}\ngsi: {}\ncapture: {}\nupdate: {}\n",
            d.commit, d.channel, d.windows_build, d.game_phase, d.gsi, d.capture, d.update
        );
        if d.recent_errors.is_empty() {
            text.push_str("recent_errors: none\n");
        } else {
            text.push_str("recent_errors:\n");
            for row in &d.recent_errors {
                let _ = writeln!(
                    text,
                    "- {}/{} count={} last_minute={}",
                    row.module, row.event, row.count, row.last_minute
                );
            }
        }
    }
    text
}

/// The reference and the report text. `diagnostics` is called only when the user ticked the box.
pub(crate) fn build(
    draft: &Draft,
    app_version: &str,
    diagnostics: impl FnOnce() -> Diagnostics,
) -> Option<(String, String)> {
    let checked = check(draft)?;
    let diagnostics = draft.include_diagnostics.then(diagnostics);
    let text = text(draft, &checked, app_version, diagnostics.as_ref());
    Some((checked.report_ref, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::diagnostics::ErrorRow;

    fn draft() -> Draft {
        Draft {
            kind: "bug".into(),
            area: "audio".into(),
            title: "No alert".into(),
            body: "The alert did not play.".into(),
            locale: "en".into(),
            include_diagnostics: false,
            report_ref: None,
        }
    }

    fn diagnostics() -> Diagnostics {
        Diagnostics {
            commit: "abc123def".into(),
            channel: "alpha".into(),
            windows_build: "26100".into(),
            game_phase: "idle".into(),
            gsi: "listening".into(),
            capture: "idle".into(),
            update: "unknown".into(),
            recent_errors: vec![ErrorRow {
                module: "audio".into(),
                event: "device_lost".into(),
                count: 2,
                last_minute: "2026-12-24T10:31Z".into(),
            }],
        }
    }

    #[test]
    fn reference_is_kbr_and_six_crockford_characters() {
        let first = new_ref().expect("random bytes");
        assert!(valid_ref(&first), "{first}");
        assert_eq!(first.len(), 10);
        for bad in [
            "KBR-ABCDE",
            "KBR-ABCDEFG",
            "KBR-ABCDEI",
            "KBT-ABCDEF",
            "KBR-abcdef",
        ] {
            assert!(!valid_ref(bad), "{bad}");
        }
    }

    #[test]
    fn unticked_report_has_no_diagnostics_field_and_never_collects_them() {
        let (report_ref, text) =
            build(&draft(), "1.2.3", || panic!("must not be collected")).expect("valid draft");
        assert_eq!(
            text,
            format!("Kohbor report {report_ref}\ntype: bug\narea: audio\napp_version: 1.2.3\nlocale: en\ntitle: No alert\n\nbody:\nThe alert did not play.\n")
        );
        for name in &spec().diagnostics_fields {
            assert!(!text.contains(&format!("{name}:")), "{name}");
        }
    }

    #[test]
    fn ticked_report_lists_every_diagnostics_field_of_the_closed_list_in_order() {
        let mut draft = draft();
        draft.include_diagnostics = true;
        draft.report_ref = Some("KBR-7K3M9Q".into());
        let (report_ref, text) = build(&draft, "1.2.3", diagnostics).expect("valid draft");
        assert_eq!(report_ref, "KBR-7K3M9Q");
        let section = text.split_once("\ndiagnostics:\n").expect("section").1;
        let names: Vec<_> = section
            .lines()
            .filter(|line| !line.starts_with("- "))
            .map(|line| line.split(':').next().unwrap_or_default())
            .collect();
        assert_eq!(names, spec().diagnostics_fields);
        assert!(section.ends_with("- audio/device_lost count=2 last_minute=2026-12-24T10:31Z\n"));
    }

    #[test]
    fn four_thousand_thai_characters_are_not_cut() {
        let mut draft = draft();
        draft.body = "ก".repeat(4000);
        let (_, text) = build(&draft, "1.2.3", diagnostics).expect("valid draft");
        assert!(text.contains(&draft.body));
        draft.body.push('ก');
        assert!(build(&draft, "1.2.3", diagnostics).is_none());
    }

    #[test]
    fn values_outside_the_closed_list_or_limits_are_refused() {
        let refused: [fn(&mut Draft); 5] = [
            |d| d.kind = "other".into(),
            |d| d.area = "governance".into(),
            |d| d.locale = "fr".into(),
            |d| d.title = "  ab ".into(),
            |d| d.body = "too short".into(),
        ];
        for change in refused {
            let mut draft = draft();
            change(&mut draft);
            assert!(build(&draft, "1.2.3", diagnostics).is_none());
        }
    }

    #[test]
    fn a_title_cannot_add_lines_and_line_endings_are_normalised() {
        let mut draft = draft();
        draft.title = "one\r\ntype: fake".into();
        draft.body = "first line\r\nsecond line\u{7}".into();
        let (_, text) = build(&draft, "1.2.3", diagnostics).expect("valid draft");
        assert!(text.contains("title: one type: fake\n"));
        assert!(text.ends_with("first line\nsecond line\n"));
    }

    #[test]
    fn a_malformed_reference_is_replaced() {
        let mut draft = draft();
        draft.report_ref = Some("KBR-x\ny".into());
        let (report_ref, _) = build(&draft, "1.2.3", diagnostics).expect("valid draft");
        assert!(valid_ref(&report_ref));
    }
}
