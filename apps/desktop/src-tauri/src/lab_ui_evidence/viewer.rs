use super::model::{
    Agreement, ArtifactRole, FieldKind, LayoutMode, RendererReportState, RendererStateRecord,
    RunRecord, SetRecord,
};
use std::collections::BTreeSet;

pub(crate) const VIEWER_FILE_NAME: &str = "index.html";

const PRIVACY_FOOTER: &str =
    "Unredacted local debug images. Diagnostic only: not acceptance evidence for any class.";

#[derive(Clone, Debug)]
pub(crate) struct ViewerRun {
    pub(crate) run: RunRecord,
    pub(crate) run_folder_name: String,
    pub(crate) closed: ViewerRunEnd,
    /// Number of `flap_suppressed` index lines in this run; the caller fills this from the index.
    pub(crate) flap_suppressed_events: u64,
    pub(crate) sets: Vec<ViewerSet>,
}

#[derive(Clone, Debug)]
pub(crate) struct ViewerSet {
    pub(crate) folder: String,
    pub(crate) record: SetRecord,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ViewerRunEnd {
    Closed,
    EndUnknown,
}

pub(crate) fn render_viewer(runs: &[ViewerRun]) -> String {
    let phases = runs
        .iter()
        .flat_map(|run| run.sets.iter())
        .map(|set| {
            set.record
                .state
                .host
                .phase
                .as_ref()
                .map(|phase| phase.as_str())
                .map_or("unknown", std::convert::identity)
                .to_owned()
        })
        .collect::<BTreeSet<_>>();
    let triggers = runs
        .iter()
        .flat_map(|run| run.sets.iter())
        .flat_map(|set| set.record.triggers.iter())
        .map(|trigger| trigger.kind.as_str().to_owned())
        .collect::<BTreeSet<_>>();
    let run_ids = runs
        .iter()
        .map(|run| run.run.run_id.to_string())
        .collect::<BTreeSet<_>>();

    let mut sections = runs
        .iter()
        .map(|run| RenderedRun {
            started_unix_ms: run.run.started_unix_ms,
            run_id: run.run.run_id.to_string(),
            html: render_run_section(run),
        })
        .collect::<Vec<_>>();
    sections.sort_by(|left, right| {
        right
            .started_unix_ms
            .cmp(&left.started_unix_ms)
            .then_with(|| left.run_id.cmp(&right.run_id))
            .then_with(|| left.html.cmp(&right.html))
    });

    let mut html = String::from(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">\n<title>Kohbor local UI evidence</title>\n<style>\nbody{font:16px system-ui,sans-serif;line-height:1.45;margin:0 auto;padding:1rem;max-width:90rem;color:#17212b;background:#f4f6f8}h1,h2,h3{line-height:1.2}section.run,.filters,.empty{background:#fff;border:1px solid #ccd4dc;border-radius:.6rem;padding:1rem;margin:1rem 0}.run-meta{display:grid;grid-template-columns:repeat(auto-fit,minmax(12rem,1fr));gap:.5rem 1rem}.run-meta div{min-width:0}.run-meta dt{font-weight:700}.run-meta dd{margin:0;overflow-wrap:anywhere}.switches{overflow-wrap:anywhere}.set-row{border-top:1px solid #dce2e8;padding:1rem 0}.set-meta{display:flex;flex-wrap:wrap;gap:.35rem 1.1rem}.chips{display:flex;flex-wrap:wrap;gap:.35rem;margin:.5rem 0}.chip{border:1px solid #806500;background:#fff4c2;border-radius:1rem;padding:.1rem .6rem;font-size:.85rem}.images{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,19rem),1fr));gap:.75rem;margin-top:.75rem}.image-card{margin:0;background:#202a33;color:#fff;border-radius:.35rem;padding:.5rem;min-width:0}.image-card img{display:block;width:100%;max-height:68vh;object-fit:contain;background:#111}.image-card figcaption{padding:.25rem}.image-missing{display:flex;flex-direction:column;justify-content:center;min-height:10rem;background:#d5d9dd;color:#222;padding:1rem;overflow-wrap:anywhere}.privacy-note{font-size:.85rem;color:#3c4853;border-top:1px solid #ccd4dc;padding-top:.7rem}label{display:inline-flex;flex-direction:column;margin:.25rem .7rem .25rem 0}select{font:inherit;padding:.25rem}code{overflow-wrap:anywhere}[hidden]{display:none!important}@media(max-width:42rem){body{padding:.5rem}.images{grid-template-columns:1fr}}\n</style>\n</head>\n<body>\n<h1>Kohbor local UI evidence</h1>\n",
    );
    html.push_str("<div class=\"filters\" aria-label=\"Filter evidence sets\">\n");
    render_filter(&mut html, "phase", "Phase", "all phases", &phases);
    render_filter(&mut html, "trigger", "Trigger", "all triggers", &triggers);
    render_filter(&mut html, "run", "Run", "all runs", &run_ids);
    html.push_str("</div>\n");

    if sections.is_empty() {
        html.push_str("<p class=\"empty\">no runs</p>\n");
    } else {
        for section in sections {
            html.push_str(&section.html);
        }
    }

    html.push_str(&format!(
        "<footer class=\"privacy-note\">{}</footer>\n",
        escape_html(PRIVACY_FOOTER)
    ));
    html.push_str(
        "<script>\n(function(){\nfunction selected(name){var control=document.querySelector('[data-filter=\"'+name+'\"]');if(!control){return '';}var option=control.options[control.selectedIndex];return option?option.dataset.value||'':'';}\nfunction apply(){var phase=selected('phase');var trigger=selected('trigger');var run=selected('run');var rows=document.querySelectorAll('[data-viewer-set]');for(var i=0;i<rows.length;i++){var row=rows[i];var triggers='|'+(row.dataset.triggers||'')+'|';row.hidden=(phase&&row.dataset.phase!==phase)||(trigger&&triggers.indexOf('|'+trigger+'|')<0)||(run&&row.dataset.run!==run);}\nvar sections=document.querySelectorAll('[data-viewer-run]');for(var j=0;j<sections.length;j++){var section=sections[j];var sectionRows=section.querySelectorAll('[data-viewer-set]');var visible=sectionRows.length===0&&!phase&&!trigger;for(var k=0;k<sectionRows.length;k++){if(!sectionRows[k].hidden){visible=true;}}section.hidden=(run&&section.dataset.run!==run)||!visible;} }\nvar controls=document.querySelectorAll('[data-filter]');for(var n=0;n<controls.length;n++){controls[n].addEventListener('change',apply);}apply();\n})();\n</script>\n</body>\n</html>\n",
    );
    html
}

struct RenderedRun {
    started_unix_ms: u64,
    run_id: String,
    html: String,
}

fn render_filter(
    html: &mut String,
    name: &str,
    label: &str,
    all_label: &str,
    values: &BTreeSet<String>,
) {
    html.push_str(&format!(
        "<label>{}<select data-filter=\"{}\"><option data-value=\"\">{}</option>",
        escape_html(label),
        escape_html(name),
        escape_html(all_label)
    ));
    for value in values {
        html.push_str(&format!(
            "<option data-value=\"{}\">{}</option>",
            escape_html(value),
            escape_html(value)
        ));
    }
    html.push_str("</select></label>\n");
}

fn render_run_section(viewer_run: &ViewerRun) -> String {
    let run = &viewer_run.run;
    let run_id = run.run_id.to_string();
    let run_id_html = escape_html(&run_id);
    let build_sha = run
        .build
        .git_sha_short
        .as_ref()
        .filter(|value| is_short_sha(value.as_str()))
        .map(String::as_str)
        .map_or("unknown", std::convert::identity);
    let exe_sha = exe_hash_label(run);
    let dirty = run
        .build
        .git_dirty
        .as_ref()
        .map(|value| if *value { "yes" } else { "no" })
        .map_or("unknown", std::convert::identity);
    let mut sets = viewer_run
        .sets
        .iter()
        .map(|set| (set.record.seq, render_set_row(&run_id, viewer_run, set)))
        .collect::<Vec<_>>();
    sets.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));

    let mut html = format!(
        "<section class=\"run\" data-viewer-run data-run=\"{}\">\n<h2>Run <code>{}</code></h2>\n<dl class=\"run-meta\">\n<div><dt>Started (UTC)</dt><dd>{}</dd></div>\n<div><dt>Build SHA</dt><dd>{}</dd></div>\n<div><dt>Dirty</dt><dd>{}</dd></div>\n<div><dt>Executable SHA-256 (first 12 hex)</dt><dd>{}</dd></div>\n<div><dt>Run state</dt><dd>{}</dd></div>\n</dl>\n<p class=\"switches\"><strong>Lab switches:</strong> {}</p>\n",
        run_id_html,
        run_id_html,
        escape_html(non_empty_or_unknown(&run.started_at_utc)),
        escape_html(build_sha),
        escape_html(dirty),
        escape_html(&exe_sha),
        match viewer_run.closed {
            ViewerRunEnd::Closed => "closed",
            ViewerRunEnd::EndUnknown => "end unknown",
        },
        render_switches(run)
    );
    if viewer_run.flap_suppressed_events > 0 {
        html.push_str(&format!(
            "<div class=\"chips\" aria-label=\"Run flags\"><span class=\"chip\">flap suppressed ×{}</span></div>\n",
            viewer_run.flap_suppressed_events
        ));
    }
    for (_, set_html) in sets {
        html.push_str(&set_html);
    }
    html.push_str(&format!(
        "<p class=\"privacy-note\">{}</p>\n</section>\n",
        escape_html(PRIVACY_FOOTER)
    ));
    html
}

fn render_switches(run: &RunRecord) -> String {
    let switches = &run.switches;
    let env = &switches.env;
    let values = [
        format!(
            "ui_evidence_enabled_by={}",
            switches.ui_evidence_enabled_by.as_str()
        ),
        nullable_switch("KOHBOR_LAB", env.kohbor_lab.as_ref()),
        nullable_switch(
            "KOHBOR_LAB_DEBUG_CLIPS",
            env.kohbor_lab_debug_clips.as_ref(),
        ),
        nullable_switch(
            "KOHBOR_LAB_UI_EVIDENCE",
            env.kohbor_lab_ui_evidence.as_ref(),
        ),
        nullable_switch("KOHBOR_DEMO", env.kohbor_demo.as_ref()),
        nullable_switch("KOHBOR_CAPTURE", env.kohbor_capture.as_ref()),
        nullable_switch(
            "KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE",
            env.kohbor_hide_overlays_from_capture.as_ref(),
        ),
        format!(
            "minimap_recorder_enabled={}",
            nullable_bool(switches.minimap_recorder_enabled.as_ref())
        ),
        format!("debug_clips_enabled={}", switches.debug_clips_enabled),
    ];
    values
        .iter()
        .map(|value| escape_html(value))
        .collect::<Vec<_>>()
        .join("; ")
}

fn nullable_switch(name: &str, value: Option<&String>) -> String {
    format!("{name}={}", value.map_or("unknown", String::as_str))
}

fn nullable_bool(value: Option<&bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "unknown",
    }
}

fn render_set_row(run_id: &str, viewer_run: &ViewerRun, viewer_set: &ViewerSet) -> String {
    let record = &viewer_set.record;
    let phase = record
        .state
        .host
        .phase
        .as_ref()
        .map(|value| value.as_str())
        .map_or("unknown", std::convert::identity);
    let trigger_names = record
        .triggers
        .iter()
        .map(|trigger| trigger.kind.as_str())
        .collect::<Vec<_>>();
    let trigger_data = trigger_names.join("|");
    let trigger_text = if trigger_names.is_empty() {
        "unknown".to_owned()
    } else {
        trigger_names.join(", ")
    };
    let headline = headline_label(&record.state.renderer);
    let layout = layout_label(&record.state.renderer);
    let run_id_html = escape_html(run_id);
    let mut html = format!(
        "<article class=\"set-row\" data-viewer-set data-run=\"{}\" data-seq=\"{}\" data-phase=\"{}\" data-triggers=\"{}\">\n<h3>Sequence {}</h3>\n<div class=\"set-meta\"><span>Time (UTC): {}</span><span>Triggers: {}</span><span>Host phase: {}</span><span>Idle headline: {}</span><span>Layout: {}</span><span>Topology: {}</span></div>\n",
        run_id_html,
        record.seq,
        escape_html(phase),
        escape_html(&trigger_data),
        record.seq,
        escape_html(non_empty_or_unknown(&record.captured_at_utc)),
        escape_html(&trigger_text),
        escape_html(phase),
        escape_html(&headline),
        escape_html(&layout),
        escape_html(record.topology.class.as_str())
    );
    render_chips(&mut html, record);
    html.push_str("<div class=\"images\">\n");
    for role in image_roles(record) {
        render_image(&mut html, role, viewer_run, viewer_set);
    }
    html.push_str("</div>\n</article>\n");
    html
}

fn headline_label(renderer: &RendererStateRecord) -> String {
    match renderer.idle_headline.as_ref() {
        Some(headline) => headline.as_str().to_owned(),
        None if renderer.report_state == RendererReportState::Never => {
            "unknown (renderer report never)".to_owned()
        }
        None => "unknown".to_owned(),
    }
}

fn layout_label(renderer: &RendererStateRecord) -> String {
    let Some(mode) = renderer.layout_mode.as_ref() else {
        return if renderer.report_state == RendererReportState::Never {
            "unknown (renderer report never)".to_owned()
        } else {
            "unknown".to_owned()
        };
    };
    let is_field_layout =
        mode == &LayoutMode::Field || renderer.field_kind.as_ref() == Some(&FieldKind::Field);
    if is_field_layout {
        let arrangement = renderer
            .arrangement
            .as_ref()
            .map(|value| value.as_str())
            .map_or("unknown", std::convert::identity);
        let card_form = renderer
            .card_form
            .as_ref()
            .map(|value| value.as_str())
            .map_or("unknown", std::convert::identity);
        format!("{}:{arrangement}:{card_form}", mode.as_str())
    } else {
        mode.as_str().to_owned()
    }
}

fn render_chips(html: &mut String, record: &SetRecord) {
    let mut chips = Vec::new();
    if record.state.renderer.report_state == RendererReportState::Stale {
        chips.push("renderer report stale");
    }
    if record.state.agreement.phase == Agreement::Disagree
        || record.state.agreement.geometry == Agreement::Disagree
    {
        chips.push("state disagreement");
    }
    if record.timing.skew_exceeded {
        chips.push("skew exceeded");
    }
    if chips.is_empty() {
        return;
    }
    html.push_str("<div class=\"chips\" aria-label=\"Record flags\">\n");
    for chip in chips {
        html.push_str(&format!(
            "<span class=\"chip\">{}</span>",
            escape_html(chip)
        ));
    }
    html.push_str("\n</div>\n");
}

fn image_roles(record: &SetRecord) -> Vec<ArtifactRole> {
    use ArtifactRole::{DotaMonitor, KohborMonitor, KohborView, SharedMonitor};
    match record.topology.class {
        super::model::TopologyClass::TwoMonitorSplit
        | super::model::TopologyClass::KohborOnly
        | super::model::TopologyClass::DotaOnly => {
            vec![DotaMonitor, KohborMonitor, KohborView]
        }
        super::model::TopologyClass::SingleMonitorShared
        | super::model::TopologyClass::MultiMonitorSame => vec![SharedMonitor, KohborView],
        super::model::TopologyClass::Neither => {
            vec![DotaMonitor, KohborMonitor, SharedMonitor, KohborView]
        }
        super::model::TopologyClass::Unknown => {
            [DotaMonitor, KohborMonitor, SharedMonitor, KohborView]
                .into_iter()
                .filter(|role| {
                    record
                        .artifacts
                        .iter()
                        .any(|artifact| artifact.role == *role)
                        || record
                            .unavailable
                            .iter()
                            .any(|unavailable| unavailable.target == role.as_str())
                })
                .collect()
        }
    }
}

fn render_image(
    html: &mut String,
    role: ArtifactRole,
    viewer_run: &ViewerRun,
    viewer_set: &ViewerSet,
) {
    let label = role_label(role);
    if let Some(artifact) = viewer_set
        .record
        .artifacts
        .iter()
        .find(|artifact| artifact.role == role)
    {
        if !is_safe_path_segment(&viewer_run.run_folder_name)
            || !is_safe_path_segment(&viewer_set.folder)
            || !is_safe_path_segment(&viewer_set.record.folder)
            || !is_safe_path_segment(&artifact.file)
        {
            render_missing_image(html, label, "unsafe file name");
            return;
        }
        let src = format!(
            "runs/{}/sets/{}/{}",
            percent_encode_segment(&viewer_run.run_folder_name),
            percent_encode_segment(&viewer_set.folder),
            percent_encode_segment(&artifact.file)
        );
        html.push_str(&format!(
            "<figure class=\"image-card\"><figcaption>{}</figcaption><img src=\"{}\" alt=\"{}\" loading=\"lazy\"></figure>\n",
            escape_html(label),
            escape_html(&src),
            escape_html(label)
        ));
        return;
    }

    let unavailable = viewer_set
        .record
        .unavailable
        .iter()
        .find(|unavailable| unavailable.target == role.as_str());
    match unavailable {
        Some(unavailable) => {
            let detail = unavailable
                .detail
                .as_ref()
                .map(String::as_str)
                .map(non_empty_or_unknown)
                .map_or("unknown", std::convert::identity);
            render_missing_image(
                html,
                label,
                &format!("{}: {detail}", unavailable.reason.as_str()),
            );
        }
        None => render_missing_image(html, label, "unknown: unknown"),
    }
}

fn render_missing_image(html: &mut String, role_label: &str, reason: &str) {
    html.push_str(&format!(
        "<figure class=\"image-card\"><figcaption>{}</figcaption><div class=\"image-missing\" role=\"img\" aria-label=\"{}\"><strong>{}</strong><span>{}</span></div></figure>\n",
        escape_html(role_label),
        escape_html(reason),
        escape_html(role_label),
        escape_html(reason)
    ));
}

fn role_label(role: ArtifactRole) -> &'static str {
    match role {
        ArtifactRole::DotaMonitor => "Dota monitor",
        ArtifactRole::KohborMonitor => "Kohbor monitor",
        ArtifactRole::SharedMonitor => "Shared monitor",
        ArtifactRole::KohborView => "Kohbor view",
    }
}

fn is_safe_path_segment(value: &str) -> bool {
    if value.is_empty()
        || value == "."
        || value.contains("..")
        || value.ends_with('.')
        || value.ends_with(' ')
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
    {
        return false;
    }

    let Some(stem) = value.split('.').next() else {
        return false;
    };
    let stem = stem.to_ascii_lowercase();
    let stem_bytes = stem.as_bytes();
    let numbered_device = stem_bytes.len() == 4
        && (&stem_bytes[..3] == b"com" || &stem_bytes[..3] == b"lpt")
        && (b'1'..=b'9').contains(&stem_bytes[3]);
    !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul") && !numbered_device
}

fn percent_encode_segment(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn short_exe_hash(value: Option<&String>) -> &str {
    let Some(hash) = value else {
        return "unknown";
    };
    if hash.len() == 64
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        match hash.get(..12) {
            Some(prefix) => prefix,
            None => "unknown",
        }
    } else {
        "unknown"
    }
}

fn exe_hash_label(run: &RunRecord) -> String {
    let short = short_exe_hash(run.build.exe_sha256.as_ref());
    if short == "unknown" && run.build.exe_sha256_state == super::model::ExeSha256State::Unreadable
    {
        "unknown (unreadable)".to_owned()
    } else {
        short.to_owned()
    }
}

fn is_short_sha(value: &str) -> bool {
    value.len() == 9
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn non_empty_or_unknown(value: &str) -> &str {
    if value.is_empty() {
        "unknown"
    } else {
        value
    }
}

fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::{render_viewer, ViewerRun, ViewerRunEnd, ViewerSet, VIEWER_FILE_NAME};
    use crate::lab::ui_evidence::ids::RunId;
    use crate::lab::ui_evidence::model::{
        Agreement, BuildFeatures, BuildProfile, BuildRecord, ConfigRecord, ExeSha256State,
        LogRecord, MachineRecord, Nullable, PriorRunRecord, RunRecord, SetRecord,
        SwitchEnvironment, SwitchesRecord, Topology, TopologyClass, UiEvidenceEnabledBy,
        EVIDENCE_TEXT, REDACTION_TEXT,
    };
    use std::collections::BTreeMap;

    const FOOTER_TEXT: &str =
        "Unredacted local debug images. Diagnostic only: not acceptance evidence for any class.";

    fn fixture_set(name: &str) -> SetRecord {
        let json = match name {
            "set-manual-capture.json" => {
                include_str!("fixtures/set-manual-capture.json")
            }
            "set-one-monitor-draft-exclusive-fullscreen.json" => {
                include_str!("fixtures/set-one-monitor-draft-exclusive-fullscreen.json")
            }
            "set-two-monitor-idle-board.json" => {
                include_str!("fixtures/set-two-monitor-idle-board.json")
            }
            _ => panic!("unknown viewer fixture"),
        };
        let mut value: serde_json::Value =
            serde_json::from_str(json).expect("viewer fixture parses as JSON");
        let _ = value
            .as_object_mut()
            .expect("viewer fixture is an object")
            .remove("$comment");
        serde_json::from_value(value).expect("viewer fixture parses as a set")
    }

    fn run_for(set: &SetRecord, started_unix_ms: u64) -> RunRecord {
        let run_id = set.run_id.clone();
        let git_sha_short = run_id.build_sha_short().map(str::to_owned);
        let git_dirty = match git_sha_short.as_ref() {
            Some(_) => Nullable::some(run_id.is_dirty()),
            None => Nullable::none(),
        };
        RunRecord {
            schema: "kohbor-lab-ui-evidence-run/1".to_owned(),
            schema_version: 1,
            run_id,
            run_kind: "app_launch".to_owned(),
            started_at_utc: "2026-12-20T06:19:58.204Z".to_owned(),
            started_unix_ms,
            build: BuildRecord {
                app_version: "0.1.0".to_owned(),
                git_sha_short: git_sha_short.map_or_else(Nullable::none, Nullable::some),
                git_dirty,
                source_revision_full: Nullable::none(),
                build_date: Nullable::none(),
                profile: BuildProfile::Debug,
                features: BuildFeatures {
                    lab: true,
                    demo: false,
                },
                exe_sha256: Nullable::some("abcdef0123456789".repeat(4)),
                exe_sha256_state: ExeSha256State::Hashed,
                exe_bytes: Nullable::some(1),
            },
            machine: MachineRecord {
                machine_tag: Nullable::none(),
                os_build: Nullable::none(),
            },
            log: LogRecord {
                first_log_file: Nullable::none(),
            },
            switches: SwitchesRecord {
                ui_evidence_enabled_by: UiEvidenceEnabledBy::SavedSetting,
                env: SwitchEnvironment {
                    kohbor_lab: Nullable::some("1".to_owned()),
                    kohbor_lab_debug_clips: Nullable::none(),
                    kohbor_lab_ui_evidence: Nullable::some("1".to_owned()),
                    kohbor_demo: Nullable::none(),
                    kohbor_capture: Nullable::none(),
                    kohbor_hide_overlays_from_capture: Nullable::none(),
                },
                minimap_recorder_enabled: Nullable::none(),
                debug_clips_enabled: false,
            },
            config: ConfigRecord {
                triggers: BTreeMap::new(),
                total_cap_bytes: 1,
                run_cap_bytes: 1,
                run_auto_sets: 0,
                run_manual_sets: 0,
                min_spacing_ms: 0,
                skew_limit_ms: 100,
            },
            topology_at_start: Topology {
                class: TopologyClass::Unknown,
                monitor_count: Nullable::none(),
                monitors: Vec::new(),
                topology_seq: 1,
                changed_since_run_start: false,
            },
            prior_run: PriorRunRecord {
                run_id: Nullable::none(),
                closed: Nullable::none(),
            },
            redaction: REDACTION_TEXT.to_owned(),
            privacy: "local only".to_owned(),
            evidence: EVIDENCE_TEXT.to_owned(),
        }
    }

    fn viewer_run(set: SetRecord, folder: &str, started_unix_ms: u64) -> ViewerRun {
        let run = run_for(&set, started_unix_ms);
        ViewerRun {
            run,
            run_folder_name: folder.to_owned(),
            closed: ViewerRunEnd::Closed,
            flap_suppressed_events: 0,
            sets: vec![ViewerSet {
                folder: set.folder.clone(),
                record: set,
            }],
        }
    }

    fn set_html(html: &str, seq: u32) -> &str {
        let start = html
            .find(&format!("data-seq=\"{seq}\""))
            .expect("set row exists");
        let rest = &html[start..];
        let end = rest.find("</article>").expect("set row closes") + "</article>".len();
        &rest[..end]
    }

    fn run_section_position(html: &str, run_id: &str) -> usize {
        html.find(&format!(
            "<section class=\"run\" data-viewer-run data-run=\"{run_id}\""
        ))
        .expect("run section exists")
    }

    fn assert_complete_page_structure(html: &str, expected_run_sections: usize) {
        assert!(html.contains("</body>"));
        assert!(html.contains("</html>"));
        let open_sections = html.matches("<section ").count();
        assert_eq!(open_sections, html.matches("</section>").count());
        assert_eq!(
            html.matches("<section class=\"run\"").count(),
            expected_run_sections
        );
    }

    #[test]
    fn renders_fixture_roles_in_order_and_marks_missing_images() {
        let two_monitor = fixture_set("set-two-monitor-idle-board.json");
        let manual = fixture_set("set-manual-capture.json");
        let one_monitor = fixture_set("set-one-monitor-draft-exclusive-fullscreen.json");
        let mut two_run = viewer_run(two_monitor, "run-two", 20);
        two_run.sets.push(ViewerSet {
            folder: manual.folder.clone(),
            record: manual,
        });
        let one_run = viewer_run(one_monitor, "run-one", 30);

        let html = render_viewer(&[two_run, one_run]);
        assert_eq!(html.matches(FOOTER_TEXT).count(), 3);
        let two_row = set_html(&html, 7);
        let dota = two_row
            .find("runs/run-two/sets/e0007_062411Z_idle-headline-changed/e0007.dota-monitor.png")
            .expect("two-monitor Dota image is linked");
        let kohbor = two_row
            .find("runs/run-two/sets/e0007_062411Z_idle-headline-changed/e0007.kohbor-monitor.png")
            .expect("two-monitor Kohbor image is linked");
        let view = two_row
            .find("runs/run-two/sets/e0007_062411Z_idle-headline-changed/e0007.kohbor-view.png")
            .expect("two-monitor Kohbor view is linked");
        assert!(dota < kohbor && kohbor < view);
        assert!(two_row.contains("idle_headline_changed"));
        assert!(two_row.contains("Time (UTC): 2026-12-20T06:24:11.412Z"));
        assert!(two_row.contains("Host phase: none"));
        assert!(two_row.contains("Idle headline: ready"));
        assert!(two_row.contains("Layout: idle"));
        assert!(two_row.contains("Topology: two_monitor_split"));

        let one_row = set_html(&html, 3);
        assert!(one_row.contains("Shared monitor"));
        assert!(one_row.contains("class=\"image-missing\""));
        assert!(one_row.contains("dota_exclusive_fullscreen"));
        assert!(one_row.contains("Kohbor view"));
        assert!(one_row.contains("phase_changed"));
        assert!(one_row.contains("live_layout_changed"));
        assert!(one_row.contains("Host phase: draft"));
        assert!(one_row.contains("Layout: field:columns:row"));
        assert!(one_row.contains("Idle headline: unknown"));
        assert!(one_row.contains("Topology: single_monitor_shared"));
        assert!(!one_row.contains("e0003.dota-monitor.png"));
        assert!(!one_row.contains("e0003.kohbor-monitor.png"));

        let manual_row = set_html(&html, 31);
        let manual_dota = manual_row
            .find("e0031.dota-monitor.png")
            .expect("manual Dota image is linked");
        let manual_kohbor = manual_row
            .find("e0031.kohbor-monitor.png")
            .expect("manual Kohbor monitor image is linked");
        let manual_view = manual_row
            .find("e0031.kohbor-view.png")
            .expect("manual Kohbor view is linked");
        assert!(manual_dota < manual_kohbor && manual_kohbor < manual_view);
        assert!(manual_row.contains("Triggers: manual"));
        assert!(manual_row.contains("Host phase: live"));
        assert!(manual_row.contains("Layout: pinned:unknown:row"));
        assert!(manual_row.contains("Topology: two_monitor_split"));
        assert!(manual_row.contains("renderer report stale"));
        assert!(html.contains("Build SHA</dt><dd>7c1a92fc6"));
        assert!(html.contains("Dirty</dt><dd>no"));
        assert!(html.contains("Executable SHA-256 (first 12 hex)</dt><dd>abcdef012345"));
        assert!(html.contains("KOHBOR_LAB=1"));
    }

    #[test]
    fn escapes_untrusted_text_and_refuses_unsafe_path_segments() {
        let hostile = "\"><img src=x onerror=alert(1)> '<script>雪 & text</script>";
        let long_hostile = "<".repeat(10_000);
        let mut one_monitor = fixture_set("set-one-monitor-draft-exclusive-fullscreen.json");
        one_monitor.unavailable[0].detail = Nullable::some(hostile.to_owned());
        let mut run = viewer_run(one_monitor, "run-safe", 10);
        run.run.switches.env.kohbor_lab = Nullable::some(hostile.to_owned());
        run.sets[0].record.triggers[0].detail.insert(
            "unprinted hostile detail".to_owned(),
            serde_json::json!(hostile),
        );
        let html = render_viewer(&[run]);
        assert!(!html.contains(hostile));
        assert!(html.contains("&quot;&gt;&lt;img src=x onerror=alert(1)&gt; &#39;&lt;script&gt;雪 &amp; text&lt;/script&gt;"));
        assert!(html.contains(&format!(
            "aria-label=\"dota_exclusive_fullscreen: {}\"",
            super::escape_html(hostile)
        )));
        assert!(html.contains("dota_exclusive_fullscreen"));

        let mut long_record = fixture_set("set-one-monitor-draft-exclusive-fullscreen.json");
        long_record.unavailable[0].detail = Nullable::some(long_hostile.clone());
        let mut long_run = viewer_run(long_record, "run-long", 10);
        long_run.run.switches.env.kohbor_lab = Nullable::some(long_hostile.clone());
        let html = render_viewer(&[long_run]);
        assert!(!html.contains(&long_hostile));
        assert!(html.contains(&"&lt;".repeat(10_000)));

        let unsafe_segments = [
            ("../run", "safe-set", "safe.png"),
            ("run-safe", "one/two", "safe.png"),
            ("run-safe", "C:unsafe-set", "safe.png"),
            ("https://unsafe-run", "safe-set", "safe.png"),
            ("run-safe", "safe-set", "../outside.png"),
            ("run-safe", "safe-set", "C:outside.png"),
            ("run-safe", "safe-set", "https://host/image.png"),
            ("run-safe", "safe-set", "<script>unsafe</script>.png"),
        ];
        for (run_folder, set_folder, file_name) in unsafe_segments {
            let mut record = fixture_set("set-two-monitor-idle-board.json");
            record.folder = set_folder.to_owned();
            for artifact in &mut record.artifacts {
                artifact.file = file_name.to_owned();
            }
            let mut viewer = viewer_run(record, run_folder, 10);
            viewer.sets[0].folder = set_folder.to_owned();
            let html = render_viewer(&[viewer]);
            assert!(html.contains("unsafe file name"));
            assert!(!html.contains("src=\"runs/"));
            assert!(!html.contains(run_folder));
            assert!(!html.contains(set_folder));
            assert!(!html.contains(file_name));
        }
    }

    #[test]
    fn escapes_hostile_run_and_set_timestamps_without_breaking_the_page() {
        let long_hostile = "<".repeat(10_000);
        let long_escaped = "&lt;".repeat(10_000);
        let hostile_values = [
            (
                "<script>alert(1)</script>".to_owned(),
                "&lt;script&gt;alert(1)&lt;/script&gt;".to_owned(),
            ),
            (
                "\"><img src=x onerror=1>".to_owned(),
                "&quot;&gt;&lt;img src=x onerror=1&gt;".to_owned(),
            ),
            ("'".to_owned(), "&#39;".to_owned()),
            ("&".to_owned(), "&amp;".to_owned()),
            (long_hostile, long_escaped),
        ];

        for (hostile, escaped) in hostile_values {
            let mut run = viewer_run(
                fixture_set("set-two-monitor-idle-board.json"),
                "run-timestamp-hostile",
                10,
            );
            let second_set = fixture_set("set-manual-capture.json");
            run.sets.push(ViewerSet {
                folder: second_set.folder.clone(),
                record: second_set,
            });
            run.run.started_at_utc = hostile.clone();
            for set in &mut run.sets {
                set.record.captured_at_utc = hostile.clone();
            }

            let html = render_viewer(&[run]);
            let escaped_start = format!("<div><dt>Started (UTC)</dt><dd>{escaped}</dd></div>");
            let raw_start = format!("<div><dt>Started (UTC)</dt><dd>{hostile}</dd></div>");
            assert!(html.contains(&escaped_start));
            assert!(!html.contains(&raw_start));
            let escaped_capture = format!("Time (UTC): {escaped}</span>");
            let raw_capture = format!("Time (UTC): {hostile}</span>");
            assert_eq!(html.matches(&escaped_capture).count(), 2);
            assert!(!html.contains(&raw_capture));
            assert_eq!(html.matches("<script>").count(), 1);
            assert_eq!(html.matches("</script>").count(), 1);
            assert_complete_page_structure(&html, 1);
        }
    }

    #[test]
    fn renders_null_values_as_unknown() {
        let mut set = fixture_set("set-two-monitor-idle-board.json");
        set.state.host.phase = Nullable::none();
        set.state.renderer.idle_headline = Nullable::none();
        set.state.renderer.layout_mode = Nullable::none();
        let set_run = viewer_run(set, "run-unknown-set", 20);
        let mut no_sha_run = viewer_run(
            fixture_set("set-two-monitor-idle-board.json"),
            "run-unknown-build",
            10,
        );
        no_sha_run.run.run_id = RunId::parse("20261220T061958Z-uie-nosha-k3f9q").unwrap();
        no_sha_run.run.build.git_sha_short = Nullable::none();
        no_sha_run.run.build.git_dirty = Nullable::none();
        no_sha_run.run.build.exe_sha256 = Nullable::none();
        no_sha_run.run.build.exe_sha256_state = ExeSha256State::Unreadable;
        no_sha_run.sets.clear();

        let html = render_viewer(&[set_run, no_sha_run]);
        assert!(html.contains("Build SHA</dt><dd>unknown"));
        assert!(html.contains("Executable SHA-256 (first 12 hex)</dt><dd>unknown"));
        assert!(html.contains("Dirty</dt><dd>unknown"));
        assert!(html.contains("Host phase: unknown"));
        assert!(html.contains("Idle headline: unknown"));
        assert!(html.contains("Layout: unknown"));
    }

    #[test]
    fn distinguishes_unknown_switch_values_from_explicit_empty_values() {
        let mut unknown_run = viewer_run(
            fixture_set("set-two-monitor-idle-board.json"),
            "run-unknown-switch",
            10,
        );
        unknown_run.run.switches.env.kohbor_lab = Nullable::none();
        let unknown_html = render_viewer(&[unknown_run]);
        assert!(unknown_html.contains("KOHBOR_LAB=unknown"));

        let mut empty_run = viewer_run(
            fixture_set("set-two-monitor-idle-board.json"),
            "run-empty-switch",
            10,
        );
        empty_run.run.switches.env.kohbor_lab = Nullable::some(String::new());
        let empty_html = render_viewer(&[empty_run]);
        assert!(empty_html.contains("KOHBOR_LAB="));
        assert!(!empty_html.contains("KOHBOR_LAB=unknown"));
    }

    #[test]
    fn sorts_runs_and_sets_and_is_deterministic_for_reordered_input() {
        let first_set = fixture_set("set-two-monitor-idle-board.json");
        let manual_set = fixture_set("set-manual-capture.json");
        let second_set = fixture_set("set-one-monitor-draft-exclusive-fullscreen.json");
        let mut first_run = viewer_run(manual_set, "run-first", 20);
        first_run.sets.push(ViewerSet {
            folder: first_set.folder.clone(),
            record: first_set,
        });
        let mut second_run = viewer_run(second_set, "run-second", 30);

        let newest_first = render_viewer(&[first_run.clone(), second_run.clone()]);
        let newest_second = render_viewer(&[second_run.clone(), first_run.clone()]);
        assert_eq!(newest_first, newest_second);
        assert!(
            run_section_position(&newest_first, &second_run.run.run_id.to_string())
                < run_section_position(&newest_first, &first_run.run.run_id.to_string())
        );
        assert!(
            newest_first.find("data-seq=\"7\"").unwrap()
                < newest_first.find("data-seq=\"31\"").unwrap()
        );
        assert_eq!(
            newest_first,
            render_viewer(&[first_run.clone(), second_run.clone()])
        );

        first_run.run.started_unix_ms = 40;
        second_run.run.started_unix_ms = 40;
        let tie_sorted = render_viewer(&[second_run.clone(), first_run.clone()]);
        let first_id = first_run.run.run_id.to_string();
        let second_id = second_run.run.run_id.to_string();
        if first_id < second_id {
            assert!(
                run_section_position(&tie_sorted, &first_id)
                    < run_section_position(&tie_sorted, &second_id)
            );
        } else {
            assert!(
                run_section_position(&tie_sorted, &second_id)
                    < run_section_position(&tie_sorted, &first_id)
            );
        }
    }

    #[test]
    fn emits_only_flagged_chips_and_a_local_csp_document() {
        let mut unflagged = fixture_set("set-two-monitor-idle-board.json");
        let unflagged_html = render_viewer(&[viewer_run(unflagged.clone(), "run-clear", 10)]);
        assert!(!unflagged_html.contains("renderer report stale"));
        assert!(!unflagged_html.contains("state disagreement"));
        assert!(!unflagged_html.contains("skew exceeded"));
        assert!(!unflagged_html.contains("flap suppressed"));

        unflagged.state.renderer.report_state =
            crate::lab::ui_evidence::model::RendererReportState::Stale;
        unflagged.state.agreement.phase = Agreement::Disagree;
        unflagged.timing.skew_exceeded = true;
        let flagged_html = render_viewer(&[viewer_run(unflagged, "run-flagged", 10)]);
        assert!(flagged_html.contains("renderer report stale"));
        assert!(flagged_html.contains("state disagreement"));
        assert!(flagged_html.contains("skew exceeded"));

        let mut end_unknown = viewer_run(
            fixture_set("set-two-monitor-idle-board.json"),
            "run-end-unknown",
            10,
        );
        end_unknown.closed = ViewerRunEnd::EndUnknown;
        assert!(render_viewer(&[end_unknown]).contains("end unknown"));

        assert_eq!(VIEWER_FILE_NAME, "index.html");
        let csp_content = "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";
        let csp_meta =
            format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{csp_content}\">");
        assert_eq!(flagged_html.matches(&csp_meta).count(), 1);
        assert!(flagged_html.contains("dataset.value"));
        assert!(flagged_html.contains("row.dataset.phase"));
        assert!(!flagged_html.contains("innerHTML"));
        assert!(!flagged_html.contains("http://"));
        assert!(!flagged_html.contains("https://"));
        assert!(!flagged_html.contains("//"));
        assert!(!flagged_html.contains("<link"));
        assert!(!flagged_html.contains("src=\"http"));
        assert!(!flagged_html.contains("@import"));
        assert_eq!(flagged_html.matches(FOOTER_TEXT).count(), 2);

        let (_, script_tail) = flagged_html
            .split_once("<script>\n")
            .expect("inline script starts");
        let (inline_script, _) = script_tail
            .split_once("\n</script>")
            .expect("inline script closes");
        for forbidden in [
            "fetch",
            "XMLHttpRequest",
            "eval",
            "innerHTML",
            "document.write",
            "location",
            "import(",
            "http",
        ] {
            assert!(!inline_script.contains(forbidden));
        }
    }

    #[test]
    fn renders_flap_suppressed_count_only_when_positive() {
        let set = fixture_set("set-two-monitor-idle-board.json");
        let zero_count = viewer_run(set.clone(), "run-no-flap", 10);
        assert_eq!(zero_count.flap_suppressed_events, 0);
        assert!(!render_viewer(&[zero_count]).contains("flap suppressed"));

        let mut positive_count = viewer_run(set, "run-flap", 10);
        positive_count.flap_suppressed_events = 3;
        let html = render_viewer(&[positive_count]);
        assert!(html.contains("flap suppressed ×3"));
    }

    #[test]
    fn empty_runs_still_render_a_page_and_footer() {
        let html = render_viewer(&[]);
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("no runs"));
        assert_eq!(html.matches(FOOTER_TEXT).count(), 1);
        assert_complete_page_structure(&html, 0);

        let one_run_html = render_viewer(&[viewer_run(
            fixture_set("set-two-monitor-idle-board.json"),
            "run-single-page-check",
            10,
        )]);
        assert_complete_page_structure(&one_run_html, 1);
    }
}
