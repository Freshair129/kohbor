//! UI-027 AC-2: replay a recorded GSI capture (one JSON object per line, the payload under "body")
//! through the real last-seen tracker and print a summary.
//!
//! Usage: cargo run -p kohbor-gsi --example last_seen_replay -- <corpus.jsonl>
//!
//! Only these fields are read: `map.game_state`, `map.clock_time`, `map.matchid`,
//! `player.team_name`, `minimap.<object>.{unitname,team,xpos,ypos}`. The payload's `auth` field is
//! never read, printed or stored. The summary holds counts only: no position, no name list.

use kohbor_gsi::admission::Team;
use kohbor_gsi::last_seen::{
    active_calibration, heroes_from_block, LastSeenTracker, Observation, ViewState,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: last_seen_replay <corpus.jsonl>");
        std::process::exit(2);
    };
    let file = std::fs::File::open(&path).expect("open corpus");
    let reader = BufReader::with_capacity(1 << 20, file);
    let calibration = active_calibration();

    let mut tracker = LastSeenTracker::default();
    let mut lines = 0u64;
    let mut unparsable = 0u64;
    let mut in_progress = 0u64;
    let mut other_phase = 0u64;
    let mut matches: BTreeMap<String, u64> = BTreeMap::new();
    let mut state_counts: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut max_marks = 0usize;
    let mut payloads_with_marks = 0u64;
    let mut mark_samples = 0u64;
    let mut marks_on_visible_hero = 0u64;
    let mut marks_outside_image = 0u64;
    let mut ambiguous_samples = 0u64;
    let mut fade_samples = [0u64; 3];
    let mut age_buckets = [0u64; 12]; // 5 s wide: 0-4 .. 55-59
    let mut max_age = 0i64;
    let mut clock_backward = 0u64;
    let mut previous_clock: Option<i64> = None;
    let mut roster_sizes: BTreeMap<usize, u64> = BTreeMap::new();

    for line in reader.lines() {
        let Ok(line) = line else { break };
        lines += 1;
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            unparsable += 1;
            continue;
        };
        let Some(body) = record.get("body") else {
            unparsable += 1;
            continue;
        };
        let game_state = body.pointer("/map/game_state").and_then(Value::as_str);
        let is_live = game_state == Some("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS");
        if is_live {
            in_progress += 1;
        } else {
            other_phase += 1;
        }
        let own_team = match body.pointer("/player/team_name").and_then(Value::as_str) {
            Some("radiant") => Some(Team::Radiant),
            Some("dire") => Some(Team::Dire),
            _ => None,
        };
        let clock = body.pointer("/map/clock_time").and_then(Value::as_i64);
        let match_id = body.pointer("/map/matchid").and_then(Value::as_str);
        if let Some(id) = match_id {
            *matches.entry(id.to_owned()).or_insert(0) += 1;
        }
        if is_live {
            if let (Some(p), Some(c)) = (previous_clock, clock) {
                if c < p {
                    clock_backward += 1;
                }
            }
            previous_clock = clock;
        }
        let heroes = heroes_from_block(body.get("minimap"));
        // Independent visibility check straight from the payload, not from the tracker.
        let visible_raw: Vec<&str> = heroes
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|h| h.unitname.as_str())
            .collect();

        tracker.observe(&Observation {
            in_progress: is_live,
            own_team,
            clock,
            match_id: match_id.filter(|m| !m.is_empty() && *m != "0"),
            heroes: heroes.clone(),
        });
        if !is_live {
            continue;
        }
        let view = tracker.view(true);
        *state_counts.entry(view.state.code()).or_insert(0) += 1;
        if view.state != ViewState::Fresh {
            continue;
        }
        *roster_sizes.entry(tracker.roster().len()).or_insert(0) += 1;
        if !view.marks.is_empty() {
            payloads_with_marks += 1;
        }
        max_marks = max_marks.max(view.marks.len());
        for mark in &view.marks {
            mark_samples += 1;
            if visible_raw.contains(&mark.unitname.as_str()) {
                marks_on_visible_hero += 1;
            }
            if calibration.is_none_or(|c| c.project(mark.x, mark.y).is_none()) {
                marks_outside_image += 1;
            }
            if mark.ambiguous {
                ambiguous_samples += 1;
            }
            fade_samples[usize::from(mark.fade)] += 1;
            let bucket = (mark.age_s / 5).clamp(0, 11) as usize;
            age_buckets[bucket] += 1;
            max_age = max_age.max(mark.age_s);
        }
    }

    let age_distribution: Vec<Value> = age_buckets
        .iter()
        .enumerate()
        .map(|(i, n)| serde_json::json!({"age_s": format!("{}-{}", i * 5, i * 5 + 4), "mark_samples": n}))
        .collect();
    let summary = serde_json::json!({
        "corpus_lines": lines,
        "unparsable_lines": unparsable,
        "payloads_processed": lines - unparsable,
        "payloads_game_in_progress": in_progress,
        "payloads_other_phase": other_phase,
        "distinct_match_ids": matches.len(),
        "clock_backward_steps_in_progress": clock_backward,
        "view_state_counts_in_progress": state_counts,
        "roster_size_counts": roster_sizes.iter().map(|(k, v)| (k.to_string(), *v)).collect::<BTreeMap<_, _>>(),
        "max_simultaneous_marks": max_marks,
        "payloads_with_at_least_one_mark": payloads_with_marks,
        "mark_samples_total": mark_samples,
        "marks_drawn_for_a_visible_hero": marks_on_visible_hero,
        "marks_outside_calibrated_image": marks_outside_image,
        "ambiguous_mark_samples": ambiguous_samples,
        "fade_step_samples": {"step0_lt15s": fade_samples[0], "step1_15_29s": fade_samples[1], "step2_30_59s": fade_samples[2]},
        "max_mark_age_s": max_age,
        "age_distribution_5s_buckets": age_distribution,
        "calibration": calibration.map(|c| serde_json::json!({"id": c.id, "verified": c.verified})),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&summary).expect("summary")
    );
}
