//! Last-seen enemy marks (UI-027, DEC-MINIMAP-LAST-SEEN-20261206).
//!
//! A pure, memory-only tracker. For every enemy hero that the latest admitted GSI `minimap` block
//! no longer lists, but that an earlier block listed, it keeps the last listed position and the
//! game clock of that payload. Nothing here touches the disk, a log, the network or the clock of
//! the machine: ages are differences of `map.clock_time`, never wall time.
//!
//! Fields read from a payload: `minimap.<object>.{unitname, team, xpos, ypos}` for objects whose
//! `unitname` starts with `npc_dota_hero` (the typed reader is `observed::heroes_from_block`); the caller supplies the admitted phase, own team,
//! `map.clock_time` and `map.matchid`. No other field is read.
//!
//! Fixed rules (owner decision, not tuned after a result): roster of the five most-seen enemy
//! names; per-payload `team` is not trusted; fade steps at 15 s and 30 s; removal at 60 s.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crate::admission::Team;

/// Age (game seconds) from which a mark is drawn with the first fade step.
pub const FADE_STEP_1_S: i64 = 15;
/// Age (game seconds) from which a mark is drawn with the second fade step.
pub const FADE_STEP_2_S: i64 = 30;
/// Age (game seconds) at which a mark is removed.
pub const EXPIRE_S: i64 = 60;
/// Number of enemy heroes in the roster.
pub const ROSTER_SIZE: usize = 5;

const MAX_TRACKED_NAMES: usize = 64;
const TEAM_RADIANT: i64 = 2;
const TEAM_DIRE: i64 = 3;

pub use crate::observed::{heroes_from_block, HeroObject};

/// Facts of one admitted payload that the tracker needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation<'a> {
    /// The admitted phase is GAME_IN_PROGRESS.
    pub in_progress: bool,
    /// `player.team_name`; `None` when unknown.
    pub own_team: Option<Team>,
    /// `map.clock_time`; `None` when absent or invalid.
    pub clock: Option<i64>,
    /// `map.matchid`; `None` when absent.
    pub match_id: Option<&'a str>,
    /// Hero objects of the `minimap` block; `None` when the block is unknown.
    pub heroes: Option<Vec<HeroObject>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Sighting {
    x: i64,
    y: i64,
    clock: i64,
    ambiguous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClockHold {
    None,
    /// The latest payload had no usable clock.
    Missing,
    /// The clock went backwards; wait for it to move forward again.
    Backward,
}

/// Why the view is empty, or `Fresh` when marks may be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewState {
    Fresh,
    /// The setting is off.
    Off,
    /// The admitted phase is not GAME_IN_PROGRESS (or nothing is admitted).
    NotInProgress,
    /// The latest admitted payload is older than the freshness limit.
    Stale,
    OwnTeamUnknown,
    /// The game clock is missing, went backwards or has not moved forward since.
    ClockUntrusted,
    /// The latest payload carried no `minimap` block.
    MinimapUnknown,
}

impl ViewState {
    pub fn code(self) -> &'static str {
        match self {
            ViewState::Fresh => "fresh",
            ViewState::Off => "setting_off",
            ViewState::NotInProgress => "not_in_progress",
            ViewState::Stale => "stale_source",
            ViewState::OwnTeamUnknown => "own_team_unknown",
            ViewState::ClockUntrusted => "clock_untrusted",
            ViewState::MinimapUnknown => "minimap_unknown",
        }
    }
}

/// Fade step of a mark: 0 below 15 s, 1 from 15 s, 2 from 30 s.
pub fn fade_step(age_s: i64) -> u8 {
    if age_s >= FADE_STEP_2_S {
        2
    } else if age_s >= FADE_STEP_1_S {
        1
    } else {
        0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub unitname: String,
    pub x: i64,
    pub y: i64,
    pub age_s: i64,
    pub fade: u8,
    pub ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub state: ViewState,
    pub clock: Option<i64>,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone)]
pub struct LastSeenTracker {
    enabled: bool,
    in_progress: bool,
    own_team: Option<Team>,
    match_id: Option<String>,
    clock: Option<i64>,
    hold: ClockHold,
    minimap_known: bool,
    /// Payloads in which the name had an enemy-team object / an own-team object.
    enemy_seen: BTreeMap<String, u64>,
    ally_seen: BTreeMap<String, u64>,
    first_seen: BTreeMap<String, u64>,
    last: BTreeMap<String, Sighting>,
    visible_now: BTreeSet<String>,
    next_order: u64,
}

impl Default for LastSeenTracker {
    fn default() -> Self {
        Self {
            enabled: true,
            in_progress: false,
            own_team: None,
            match_id: None,
            clock: None,
            hold: ClockHold::None,
            minimap_known: false,
            enemy_seen: BTreeMap::new(),
            ally_seen: BTreeMap::new(),
            first_seen: BTreeMap::new(),
            last: BTreeMap::new(),
            visible_now: BTreeSet::new(),
            next_order: 0,
        }
    }
}

impl LastSeenTracker {
    /// The setting. Turning it off clears everything at once and the tracker then ignores payloads.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.reset();
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Forget everything about the current match (match end, session end, new match, source loss).
    pub fn reset(&mut self) {
        let enabled = self.enabled;
        *self = Self::default();
        self.enabled = enabled;
    }

    /// The top bar reads this hero dead (VISION-005): its mark is removed. A hero whose life state is
    /// unknown is simply not passed here, so its mark stays.
    pub fn mark_dead(&mut self, unitname: &str) {
        self.last.remove(unitname);
    }

    /// Feed one admitted payload.
    pub fn observe(&mut self, observation: &Observation<'_>) {
        if !self.enabled {
            return;
        }
        if !observation.in_progress {
            self.reset();
            return;
        }
        self.in_progress = true;
        if let (Some(previous), Some(next)) = (self.match_id.as_deref(), observation.match_id) {
            if previous != next {
                self.reset();
                self.in_progress = true;
            }
        }
        if let Some(id) = observation.match_id {
            self.match_id = Some(id.to_owned());
        }
        if let (Some(previous), Some(next)) = (self.own_team, observation.own_team) {
            if previous != next {
                self.reset();
                self.in_progress = true;
                self.match_id = observation.match_id.map(str::to_owned);
            }
        }
        self.own_team = observation.own_team;
        self.advance_clock(observation.clock);
        self.minimap_known = observation.heroes.is_some();
        let (Some(own_team), Some(clock), Some(heroes)) =
            (self.own_team, self.clock, observation.heroes.as_deref())
        else {
            self.visible_now.clear();
            return;
        };
        if self.hold == ClockHold::Missing {
            self.visible_now.clear();
            return;
        }
        self.record(own_team, clock, heroes);
        self.prune(clock);
    }

    fn advance_clock(&mut self, clock: Option<i64>) {
        let Some(new) = clock else {
            self.hold = ClockHold::Missing;
            return;
        };
        match self.clock {
            Some(previous) if new < previous => {
                self.hold = ClockHold::Backward;
                // A sighting stamped after the new clock cannot have a valid age any more.
                self.last.retain(|_, sighting| sighting.clock <= new);
            }
            Some(previous) if new > previous => self.hold = ClockHold::None,
            Some(_) => {
                if self.hold == ClockHold::Missing {
                    self.hold = ClockHold::None;
                }
            }
            None => self.hold = ClockHold::None,
        }
        self.clock = Some(new);
    }

    fn record(&mut self, own_team: Team, clock: i64, heroes: &[HeroObject]) {
        let (own_value, enemy_value) = match own_team {
            Team::Radiant => (TEAM_RADIANT, TEAM_DIRE),
            Team::Dire => (TEAM_DIRE, TEAM_RADIANT),
        };
        let mut enemy_objects: BTreeMap<&str, Vec<&HeroObject>> = BTreeMap::new();
        let mut ally_names: BTreeSet<&str> = BTreeSet::new();
        for hero in heroes {
            if hero.team == enemy_value {
                enemy_objects.entry(&hero.unitname).or_default().push(hero);
            } else if hero.team == own_value {
                ally_names.insert(&hero.unitname);
            }
        }
        // Per-payload `team` is not trusted: a name listed in the latest payload under any team value is
        // visible now, so a flickering team tag cannot keep an old mark on screen.
        self.visible_now = heroes.iter().map(|hero| hero.unitname.clone()).collect();
        for name in ally_names {
            if let Some(count) = self.counter(name, false) {
                *count += 1;
            }
        }
        for (name, objects) in enemy_objects {
            let Some(count) = self.counter(name, true) else {
                self.visible_now.remove(name);
                continue;
            };
            *count += 1;
            let reference = self.last.get(name).map(|sighting| (sighting.x, sighting.y));
            // Several objects of one name are illusions or clones: the one nearest to the previous
            // sighting, else the first listed, and the mark is flagged ambiguous.
            let chosen = match reference {
                Some((rx, ry)) if objects.len() > 1 => objects
                    .iter()
                    .min_by_key(|o| (o.x - rx).pow(2) + (o.y - ry).pow(2))
                    .copied(),
                _ => objects.first().copied(),
            };
            if let Some(hero) = chosen {
                self.last.insert(
                    name.to_owned(),
                    Sighting {
                        x: hero.x,
                        y: hero.y,
                        clock,
                        ambiguous: objects.len() > 1,
                    },
                );
            }
        }
    }

    /// The seen counter of a name, registering the name on first sight. `None` when the bound on
    /// tracked names is reached and the name is new.
    fn counter(&mut self, name: &str, enemy: bool) -> Option<&mut u64> {
        if !self.first_seen.contains_key(name) {
            if self.first_seen.len() >= MAX_TRACKED_NAMES {
                return None;
            }
            self.first_seen.insert(name.to_owned(), self.next_order);
            self.next_order += 1;
        }
        let map = if enemy {
            &mut self.enemy_seen
        } else {
            &mut self.ally_seen
        };
        Some(map.entry(name.to_owned()).or_insert(0))
    }

    fn prune(&mut self, clock: i64) {
        self.last.retain(|_, s| {
            let age = clock - s.clock;
            (0..EXPIRE_S).contains(&age)
        });
    }

    /// The five most-seen enemy names, most seen first. A name seen at least as often with an
    /// own-team value as with an enemy value is not an enemy (team flicker).
    pub fn roster(&self) -> Vec<String> {
        let mut candidates: Vec<(&String, u64, u64)> = self
            .enemy_seen
            .iter()
            .filter(|(name, enemy)| **enemy > self.ally_seen.get(*name).copied().unwrap_or(0))
            .map(|(name, enemy)| {
                (
                    name,
                    *enemy,
                    self.first_seen.get(name).copied().unwrap_or(u64::MAX),
                )
            })
            .collect();
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
        candidates
            .into_iter()
            .take(ROSTER_SIZE)
            .map(|(name, _, _)| name.clone())
            .collect()
    }

    /// What may be drawn now. `source_fresh` is true only while the latest admitted payload is
    /// within the freshness limit (the caller owns the monotonic clock).
    pub fn view(&self, source_fresh: bool) -> View {
        let state = if !self.enabled {
            ViewState::Off
        } else if !self.in_progress {
            ViewState::NotInProgress
        } else if !source_fresh {
            ViewState::Stale
        } else if self.own_team.is_none() {
            ViewState::OwnTeamUnknown
        } else if self.hold != ClockHold::None || self.clock.is_none() {
            ViewState::ClockUntrusted
        } else if !self.minimap_known {
            ViewState::MinimapUnknown
        } else {
            ViewState::Fresh
        };
        let clock = self.clock;
        let mut marks = Vec::new();
        if let (ViewState::Fresh, Some(now)) = (state, clock) {
            for name in self.roster() {
                if self.visible_now.contains(&name) {
                    continue;
                }
                let Some(sighting) = self.last.get(&name) else {
                    continue;
                };
                let age = now - sighting.clock;
                if !(0..EXPIRE_S).contains(&age) {
                    continue;
                }
                marks.push(Mark {
                    unitname: name,
                    x: sighting.x,
                    y: sighting.y,
                    age_s: age,
                    fade: fade_step(age),
                    ambiguous: sighting.ambiguous,
                });
            }
        }
        View {
            state,
            clock: if state == ViewState::Fresh {
                clock
            } else {
                None
            },
            marks,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Calibration: GSI world units to the captured minimap image
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    pub id: String,
    pub map_build: Option<String>,
    pub patch: String,
    pub map_size: f64,
    pub x_scale: f64,
    pub x_offset: f64,
    pub y_scale: f64,
    pub y_offset: f64,
    /// False until the AC-5 transform error has been measured on Windows.
    pub verified: bool,
}

impl Calibration {
    /// Image fraction (x to the right, y downwards, both in 0..=1) of a world point, or `None` when
    /// the point lies outside the calibrated map image.
    pub fn project(&self, world_x: i64, world_y: i64) -> Option<(f64, f64)> {
        let x = (self.x_scale * world_x as f64 + self.x_offset) / self.map_size;
        let y = (self.y_scale * world_y as f64 + self.y_offset) / self.map_size;
        ((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)).then_some((x, y))
    }

    fn from_record(record: &Value) -> Option<Self> {
        let pair = |key: &str| {
            let v = record.get(key)?;
            Some((v.get("scale")?.as_f64()?, v.get("offset")?.as_f64()?))
        };
        let (x_scale, x_offset) = pair("x")?;
        let (y_scale, y_offset) = pair("y")?;
        let map_size = record.get("map_size")?.as_f64()?;
        (map_size > 0.0).then_some(())?;
        Some(Self {
            id: record.get("id")?.as_str()?.to_owned(),
            map_build: record
                .get("map_build")
                .and_then(Value::as_str)
                .map(str::to_owned),
            patch: record.get("patch")?.as_str()?.to_owned(),
            map_size,
            x_scale,
            x_offset,
            y_scale,
            y_offset,
            verified: record.get("verified")?.as_bool()?,
        })
    }
}

/// The calibration record file, shared with the AC-5 tool.
pub const CALIBRATION_JSON: &str = include_str!("last_seen_calibration.json");

/// The active calibration record; `None` if the embedded file is malformed (the feature then draws
/// nothing, it never falls back to an invented transform).
pub fn active_calibration() -> Option<&'static Calibration> {
    static CALIBRATION: OnceLock<Option<Calibration>> = OnceLock::new();
    CALIBRATION
        .get_or_init(|| {
            let file: Value = serde_json::from_str(CALIBRATION_JSON).ok()?;
            let active = file.get("active")?.as_str()?;
            file.get("records")?
                .as_array()?
                .iter()
                .find(|record| record.get("id").and_then(Value::as_str) == Some(active))
                .and_then(Calibration::from_record)
        })
        .as_ref()
}

/// The read model published to the UI: image-space marks only, no world coordinates.
pub fn read_model(view: &View, calibration: Option<&Calibration>) -> Value {
    let marks: Vec<Value> = match calibration {
        Some(calibration) => view
            .marks
            .iter()
            .filter_map(|mark| {
                let (x, y) = calibration.project(mark.x, mark.y)?;
                Some(json!({
                    "unitname": mark.unitname,
                    "x": (x * 10_000.0).round() / 10_000.0,
                    "y": (y * 10_000.0).round() / 10_000.0,
                    "age_s": mark.age_s,
                    "fade": mark.fade,
                    "ambiguous": mark.ambiguous,
                }))
            })
            .collect(),
        None => Vec::new(),
    };
    json!({
        "schema_version": 1,
        "availability": view.state.code(),
        "game_clock_s": view.clock,
        "calibration": calibration.map(|c| json!({
            "id": c.id,
            "patch": c.patch,
            "map_build": c.map_build,
            "verified": c.verified,
        })),
        "marks": marks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATCH: &str = "m1";

    fn hero(name: &str, team: i64, x: i64, y: i64) -> HeroObject {
        HeroObject {
            unitname: format!("npc_dota_hero_{name}"),
            team,
            x,
            y,
        }
    }

    fn name(short: &str) -> String {
        format!("npc_dota_hero_{short}")
    }

    fn obs(clock: i64, heroes: Vec<HeroObject>) -> Observation<'static> {
        Observation {
            in_progress: true,
            own_team: Some(Team::Radiant),
            clock: Some(clock),
            match_id: Some(MATCH),
            heroes: Some(heroes),
        }
    }

    /// Five enemies listed once, then none: all five are in the roster and not visible.
    fn five_seen(tracker: &mut LastSeenTracker, clock: i64) {
        let heroes = ["axe", "bane", "lion", "pudge", "sven"]
            .iter()
            .enumerate()
            .map(|(i, n)| hero(n, 3, 1000 + 100 * i as i64, -2000))
            .collect();
        tracker.observe(&obs(clock, heroes));
    }

    fn names(view: &View) -> Vec<String> {
        view.marks.iter().map(|m| m.unitname.clone()).collect()
    }

    #[test]
    fn a_hero_that_disappears_keeps_its_last_position_and_a_visible_hero_has_no_mark() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        let visible = t.view(true);
        assert_eq!(visible.state, ViewState::Fresh);
        assert!(visible.marks.is_empty(), "visible heroes get no mark");

        t.observe(&obs(105, vec![hero("axe", 3, 1500, -2100)]));
        let view = t.view(true);
        assert_eq!(view.marks.len(), 4);
        assert!(!names(&view).contains(&name("axe")), "axe is visible now");
        let bane = view
            .marks
            .iter()
            .find(|m| m.unitname == name("bane"))
            .unwrap();
        assert_eq!(
            (bane.x, bane.y, bane.age_s, bane.ambiguous),
            (1100, -2000, 5, false)
        );

        // Visible again: the mark goes and the new position is the next last-seen.
        t.observe(&obs(110, vec![hero("bane", 3, 2000, -1900)]));
        let view = t.view(true);
        assert!(!names(&view).contains(&name("bane")));
        t.observe(&obs(112, vec![]));
        let bane = t
            .view(true)
            .marks
            .into_iter()
            .find(|m| m.unitname == name("bane"))
            .unwrap();
        assert_eq!((bane.x, bane.y, bane.age_s), (2000, -1900, 2));
    }

    #[test]
    fn a_roster_enemy_listed_under_the_own_team_value_is_visible_and_has_no_mark() {
        let mut t = LastSeenTracker::default();
        for clock in [190, 195, 200] {
            five_seen(&mut t, clock);
        }
        // Team flicker: axe is listed again, tagged with the own-team value (2 for a Radiant player).
        t.observe(&obs(230, vec![hero("axe", 2, 1000, -2000)]));
        let view = t.view(true);
        assert_eq!(view.state, ViewState::Fresh);
        assert!(
            !names(&view).contains(&name("axe")),
            "a hero listed in the latest payload under any team value is visible now"
        );
        assert_eq!(view.marks.len(), 4, "the other four keep their marks");
    }

    #[test]
    fn age_is_the_game_clock_difference_in_whole_seconds() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 1000);
        t.observe(&obs(1007, vec![]));
        assert_eq!(t.view(true).marks[0].age_s, 7);
        // The same clock again (a paused game) does not age a mark.
        t.observe(&obs(1007, vec![]));
        assert_eq!(t.view(true).marks[0].age_s, 7);
        t.observe(&obs(1031, vec![]));
        assert_eq!(t.view(true).marks[0].age_s, 31);
    }

    #[test]
    fn fade_steps_at_15_and_30_seconds_and_removal_at_60() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 0);
        let mut at = |clock: i64| {
            t.observe(&obs(clock, vec![]));
            t.view(true).marks.first().map(|m| (m.age_s, m.fade))
        };
        assert_eq!(at(14), Some((14, 0)));
        assert_eq!(at(15), Some((15, 1)));
        assert_eq!(at(29), Some((29, 1)));
        assert_eq!(at(30), Some((30, 2)));
        assert_eq!(at(59), Some((59, 2)));
        assert_eq!(at(60), None, "removed at 60 s");
        assert_eq!(at(61), None);
        assert_eq!(
            t.last.len(),
            0,
            "an expired sighting is dropped from memory"
        );
    }

    #[test]
    fn stale_source_hides_every_mark_and_fresh_brings_them_back() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 10);
        t.observe(&obs(12, vec![]));
        let stale = t.view(false);
        assert_eq!(stale.state, ViewState::Stale);
        assert!(stale.marks.is_empty() && stale.clock.is_none());
        assert_eq!(t.view(true).marks.len(), 5);
    }

    #[test]
    fn a_backward_clock_hides_all_marks_until_the_clock_moves_forward() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(110, vec![]));
        assert_eq!(t.view(true).marks.len(), 5);
        t.observe(&obs(105, vec![]));
        let hidden = t.view(true);
        assert_eq!(hidden.state, ViewState::ClockUntrusted);
        assert!(hidden.marks.is_empty());
        t.observe(&obs(105, vec![]));
        assert_eq!(
            t.view(true).state,
            ViewState::ClockUntrusted,
            "equal is not forward"
        );
        t.observe(&obs(106, vec![]));
        let back = t.view(true);
        assert_eq!(back.state, ViewState::Fresh);
        assert_eq!(back.marks.len(), 5);
        assert_eq!(back.marks[0].age_s, 6);
    }

    #[test]
    fn a_backward_clock_drops_sightings_stamped_in_the_future() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(110, vec![hero("axe", 3, 5, 5)]));
        t.observe(&obs(90, vec![]));
        t.observe(&obs(91, vec![]));
        let view = t.view(true);
        assert!(
            view.marks.is_empty(),
            "nothing seen at or before 90 remains"
        );
    }

    #[test]
    fn a_missing_clock_hides_all_marks_and_records_nothing() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        let mut o = obs(101, vec![hero("axe", 3, 9, 9)]);
        o.clock = None;
        t.observe(&o);
        let view = t.view(true);
        assert_eq!(view.state, ViewState::ClockUntrusted);
        assert!(view.marks.is_empty());
        t.observe(&obs(102, vec![]));
        let axe = t
            .view(true)
            .marks
            .into_iter()
            .find(|m| m.unitname == name("axe"))
            .unwrap();
        assert_eq!(
            (axe.x, axe.age_s),
            (1000, 2),
            "the position without a clock was not recorded"
        );
    }

    #[test]
    fn roster_is_the_five_most_seen_enemy_names_and_ignores_team_noise() {
        let mut t = LastSeenTracker::default();
        // Six enemy names; "juggernaut" is seen least.
        for clock in 0..10 {
            let mut heroes: Vec<HeroObject> = ["axe", "bane", "lion", "pudge", "sven"]
                .iter()
                .map(|n| hero(n, 3, 100, 100))
                .collect();
            if clock == 0 {
                heroes.push(hero("juggernaut", 3, 100, 100));
            }
            // Own-team hero with a flickering team value in two payloads.
            heroes.push(hero("drow_ranger", if clock < 2 { 3 } else { 2 }, 0, 0));
            t.observe(&obs(clock, heroes));
        }
        let roster = t.roster();
        assert_eq!(roster.len(), 5);
        assert!(!roster.contains(&name("juggernaut")));
        assert!(
            !roster.contains(&name("drow_ranger")),
            "an own-team hero seen mostly with team 2 is not an enemy"
        );
        assert!(roster.contains(&name("axe")));
    }

    #[test]
    fn a_name_outside_the_roster_never_gets_a_mark() {
        let mut t = LastSeenTracker::default();
        for clock in 0..5 {
            t.observe(&obs(
                clock,
                ["axe", "bane", "lion", "pudge", "sven"]
                    .iter()
                    .map(|n| hero(n, 3, 1, 1))
                    .collect(),
            ));
        }
        t.observe(&obs(5, vec![hero("tiny", 3, 7, 7)]));
        t.observe(&obs(6, vec![]));
        assert!(!names(&t.view(true)).contains(&name("tiny")));
    }

    #[test]
    fn illusions_give_the_most_recent_nearest_position_and_flag_ambiguous() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100); // axe at (1000, -2000)
        t.observe(&obs(
            101,
            vec![hero("axe", 3, 5000, 5000), hero("axe", 3, 1010, -2010)],
        ));
        t.observe(&obs(103, vec![]));
        let axe = t
            .view(true)
            .marks
            .into_iter()
            .find(|m| m.unitname == name("axe"))
            .unwrap();
        assert!(axe.ambiguous);
        assert_eq!((axe.x, axe.y, axe.age_s), (1010, -2010, 2));
        // A later single-object sighting is unambiguous again.
        t.observe(&obs(104, vec![hero("axe", 3, 1020, -2020)]));
        t.observe(&obs(105, vec![]));
        let axe = t
            .view(true)
            .marks
            .into_iter()
            .find(|m| m.unitname == name("axe"))
            .unwrap();
        assert!(!axe.ambiguous);
    }

    #[test]
    fn a_hero_with_only_an_illusion_object_visible_is_visible_and_gets_no_mark() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(
            102,
            vec![hero("axe", 3, 5000, 5000), hero("axe", 3, 5100, 5000)],
        ));
        assert!(!names(&t.view(true)).contains(&name("axe")));
    }

    #[test]
    fn dead_removes_the_mark_and_unknown_life_keeps_it() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(103, vec![]));
        // Unknown life state: nothing is passed, the mark stays.
        assert_eq!(t.view(true).marks.len(), 5);
        t.mark_dead(&name("lion"));
        let view = t.view(true);
        assert_eq!(view.marks.len(), 4);
        assert!(!names(&view).contains(&name("lion")));
        // Seen again later: the mark can return.
        t.observe(&obs(110, vec![hero("lion", 3, 7, 8)]));
        t.observe(&obs(112, vec![]));
        assert!(names(&t.view(true)).contains(&name("lion")));
    }

    #[test]
    fn only_game_in_progress_with_a_known_own_team_draws_marks() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(101, vec![]));
        assert_eq!(t.view(true).marks.len(), 5);

        let mut unknown_team = obs(102, vec![hero("axe", 3, 1, 1)]);
        unknown_team.own_team = None;
        t.observe(&unknown_team);
        let view = t.view(true);
        assert_eq!(view.state, ViewState::OwnTeamUnknown);
        assert!(view.marks.is_empty());

        // Another phase ends the match data.
        let mut pregame = obs(103, vec![]);
        pregame.in_progress = false;
        t.observe(&pregame);
        let view = t.view(true);
        assert_eq!(view.state, ViewState::NotInProgress);
        assert!(view.marks.is_empty());
        t.observe(&obs(104, vec![]));
        assert!(
            t.view(true).marks.is_empty(),
            "nothing is remembered across the phase change"
        );
    }

    #[test]
    fn a_new_match_id_or_a_reset_forgets_everything() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(101, vec![]));
        let mut next = obs(102, vec![]);
        next.match_id = Some("m2");
        t.observe(&next);
        assert!(t.view(true).marks.is_empty());
        assert!(t.roster().is_empty());

        five_seen(&mut t, 200);
        t.observe(&obs(201, vec![]));
        assert_eq!(t.view(true).marks.len(), 5);
        t.reset();
        assert!(t.view(true).marks.is_empty());
    }

    #[test]
    fn the_setting_off_clears_at_once_and_ignores_payloads_until_turned_on() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(101, vec![]));
        assert_eq!(t.view(true).marks.len(), 5);
        t.set_enabled(false);
        let off = t.view(true);
        assert_eq!(off.state, ViewState::Off);
        assert!(off.marks.is_empty());
        five_seen(&mut t, 102);
        t.observe(&obs(103, vec![]));
        assert!(
            t.view(true).marks.is_empty(),
            "nothing is recorded while off"
        );
        t.set_enabled(true);
        assert!(
            t.view(true).marks.is_empty(),
            "turning on starts from nothing"
        );
        five_seen(&mut t, 110);
        t.observe(&obs(111, vec![]));
        assert_eq!(t.view(true).marks.len(), 5);
    }

    #[test]
    fn a_payload_without_a_minimap_block_is_unknown_not_nobody_visible() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        let mut missing = obs(101, vec![]);
        missing.heroes = None;
        t.observe(&missing);
        let view = t.view(true);
        assert_eq!(view.state, ViewState::MinimapUnknown);
        assert!(view.marks.is_empty());
        t.observe(&obs(102, vec![]));
        assert_eq!(t.view(true).marks.len(), 5);
    }

    #[test]
    fn tracked_names_are_bounded() {
        let mut t = LastSeenTracker::default();
        let heroes: Vec<HeroObject> = (0..200).map(|i| hero(&format!("h{i}"), 3, 1, 1)).collect();
        t.observe(&obs(1, heroes));
        assert!(t.first_seen.len() <= MAX_TRACKED_NAMES);
    }

    #[test]
    fn block_reader_uses_only_hero_objects_and_their_four_fields() {
        let block = json!({
            "o0": {"unitname": "npc_dota_hero_axe", "team": 3, "xpos": -100, "ypos": 200,
                   "name": "secret", "image": "x", "yaw": 5, "visionrange": 1, "remainingtime": 9},
            "o10": {"unitname": "npc_dota_creep_goodguys_melee", "team": 2, "xpos": 1, "ypos": 1},
            "o2": {"unitname": "npc_dota_hero_bane", "team": 2, "xpos": 5, "ypos": 6},
            "o3": {"unitname": "npc_dota_hero_lion", "team": 3, "xpos": "7", "ypos": 6},
            "o4": {"unitname": "npc_dota_hero_Evil", "team": 3, "xpos": 7, "ypos": 6},
            "o5": {"unitname": "npc_dota_hero_far", "team": 3, "xpos": 99999, "ypos": 6},
            "o6": "text",
        });
        let heroes = heroes_from_block(Some(&block)).unwrap();
        assert_eq!(heroes.len(), 2);
        assert_eq!(heroes[0], hero("axe", 3, -100, 200));
        assert_eq!(
            heroes[1],
            hero("bane", 2, 5, 6),
            "objects are ordered by index, o2 before o10"
        );
        assert_eq!(heroes_from_block(None), None);
        assert_eq!(heroes_from_block(Some(&json!([]))), None);
        assert_eq!(heroes_from_block(Some(&json!({}))), Some(vec![]));
    }

    #[test]
    fn calibration_projects_into_the_image_and_drops_points_outside() {
        let c = active_calibration().expect("embedded record parses");
        assert!(
            !c.verified,
            "the captured-minimap record is not bound to a committed AC-5 result yet"
        );
        assert_eq!(c.patch, "7.42");
        assert_eq!(c.map_build, None);
        // Registered from terrain onto the captured 1080p minimap crop: 0.057143 per world unit
        // on 1024 px (17.5 world units per px), offsets 511.82 and 511.98.
        let (x, y) = c.project(0, 0).unwrap();
        assert!((x - 511.82 / 1024.0).abs() < 1e-6 && (y - 511.98 / 1024.0).abs() < 1e-6);
        let (x, y) = c.project(5932, -4643).unwrap();
        assert!(
            (x * 280.0 - 233.0).abs() < 1.0 && (y * 280.0 - 212.0).abs() < 1.0,
            "a measured own-hero position lands within 1 px of its icon in the 280 px crop"
        );
        // The minimap shows less than the overview's +-9472 square: its corners fall outside.
        assert!(c.project(-9472, 9472).is_none());
        assert!(c.project(9471, -9471).is_none());
        assert!(c.project(-20_000, 0).is_none());
        assert!(c.project(0, 20_000).is_none());
        // y grows downwards while the world y grows upwards.
        assert!(c.project(0, 5000).unwrap().1 < c.project(0, -5000).unwrap().1);
    }

    #[test]
    fn read_model_carries_image_space_marks_only() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 100);
        t.observe(&obs(104, vec![]));
        let model = read_model(&t.view(true), active_calibration());
        assert_eq!(model["schema_version"], 1);
        assert_eq!(model["availability"], "fresh");
        assert_eq!(model["game_clock_s"], 104);
        assert_eq!(model["calibration"]["verified"], false);
        let marks = model["marks"].as_array().unwrap();
        assert_eq!(marks.len(), 5);
        for mark in marks {
            let keys: BTreeSet<&str> = mark
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(
                keys,
                BTreeSet::from(["unitname", "x", "y", "age_s", "fade", "ambiguous"])
            );
            assert!((0.0..=1.0).contains(&mark["x"].as_f64().unwrap()));
        }
        let text = model.to_string();
        assert!(!text.contains("xpos") && !text.contains("world"));
    }

    #[test]
    fn a_point_outside_the_calibrated_image_is_not_published() {
        let mut t = LastSeenTracker::default();
        let mut heroes: Vec<HeroObject> = ["axe", "bane", "lion", "pudge", "sven"]
            .iter()
            .map(|n| hero(n, 3, 0, 0))
            .collect();
        heroes[0] = hero("axe", 3, 19_999, 19_999);
        t.observe(&obs(1, heroes));
        t.observe(&obs(2, vec![]));
        let view = t.view(true);
        assert_eq!(view.marks.len(), 5);
        let model = read_model(&view, active_calibration());
        assert_eq!(model["marks"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn without_a_calibration_nothing_is_published() {
        let mut t = LastSeenTracker::default();
        five_seen(&mut t, 1);
        t.observe(&obs(2, vec![]));
        let model = read_model(&t.view(true), None);
        assert!(model["marks"].as_array().unwrap().is_empty());
        assert!(model["calibration"].is_null());
    }

    #[test]
    fn the_enemy_side_follows_the_own_team() {
        let mut t = LastSeenTracker::default();
        let mut o = obs(1, vec![hero("axe", 2, 1, 1)]);
        o.own_team = Some(Team::Dire);
        t.observe(&o);
        let mut o = obs(2, vec![]);
        o.own_team = Some(Team::Dire);
        t.observe(&o);
        assert_eq!(
            names(&t.view(true)),
            vec![name("axe")],
            "team 2 is the enemy of a dire player"
        );
    }

    #[test]
    fn the_tracker_source_has_no_disk_log_network_or_wall_clock_access() {
        let source = include_str!("last_seen.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        for forbidden in [
            "std::fs",
            "std::net",
            "std::io",
            "std::process",
            "std::time",
            "Instant",
            "SystemTime",
            "println!",
            "eprintln!",
            "log_info",
            "log_warn",
            "log_error",
            "tracing",
            "serde::Serialize",
            "derive(Serialize",
            "write(",
        ] {
            assert!(
                !production.contains(forbidden),
                "last_seen.rs must not use {forbidden}"
            );
        }
        let reader = include_str!("observed.rs");
        let heroes = reader.split("// ---- minimap hero objects").nth(1).unwrap();
        for forbidden in [
            "\"name\"",
            "\"image\"",
            "\"yaw\"",
            "\"visionrange\"",
            "\"eventduration\"",
            "\"remainingtime\"",
        ] {
            assert!(
                !heroes.contains(forbidden),
                "the minimap reader must not read {forbidden}"
            );
        }
    }
}
