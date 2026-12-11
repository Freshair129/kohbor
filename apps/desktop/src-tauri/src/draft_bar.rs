//! Geometry and local identity matching for the draft-bar view.
//!
//! Geometry is measured from one owner frame on 2026-11-21. It is supported only
//! for the exact 1920x1080, 100% output until another game patch is measured.

use kohbor_capture::Rect;
use kohbor_game_assets::{decode_vtex_c, hero_portrait_path, Image, Vpk};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt;
use std::time::{Duration, Instant};

pub const OUTPUT_WIDTH: u32 = 1920;
pub const OUTPUT_HEIGHT: u32 = 1080;
pub const SCALE_PERCENT: u32 = 100;
pub const SLOT_COUNT: usize = 10;

// Remeasured 2026-11-23 against two owner STRATEGY_TIME frames at 1920x1080 (a050ae8, 6195c3c)
// by searching the box that best matches the installed reference portraits. The first
// measurement (one 1919x1072 hero-selection frame with a manual (1, 8) correction) put the Dire
// slots 10 px left and the card art 2 px low, so the Dire boxes cut into the next card.
const STRIP_X: i32 = 209;
const STRIP_Y: i32 = 0;
const STRIP_WIDTH: u32 = 1504;
const STRIP_HEIGHT: u32 = 125;
const SLOT_WIDTH: u32 = 119;
const SLOT_HEIGHT: u32 = 68;
const SLOT_Y: i32 = 6;
const SLOT_STEP: i32 = 124;
const RADIANT_X0: i32 = 209;
const DIRE_X0: i32 = 1098;
const FEATURE_WIDTH: usize = 32;
const FEATURE_HEIGHT: usize = 18;
const TILE_COLUMNS: usize = 4;
const TILE_ROWS: usize = 3;
const MIN_VALID_TILES: usize = 8;
const MIN_SLOT_CONTRAST: f32 = 8.0;
const MIN_MATCH_CONFIDENCE: f32 = 0.82;
const MIN_MATCH_MARGIN: f32 = 0.08;

/// The accept thresholds (best score, margin to the runner-up), read-only for log diagnostics.
pub(crate) const fn accept_thresholds() -> (f32, f32) {
    (MIN_MATCH_CONFIDENCE, MIN_MATCH_MARGIN)
}
const SHIFT_SEARCH_PX: i32 = 2;
const ROSTER_PATH: &str = "scripts/npc/npc_heroes.txt";
const MAX_ROSTER_BYTES: usize = 8 * 1024 * 1024;
/// Root folder of the landscape hero images (default and cosmetic alternate portraits).
const HERO_IMAGE_DIR: &str = "panorama/images/heroes";
/// At most this many alternate portrait templates are built (installed 7022 files: 67).
const MAX_ALTERNATE_TEMPLATES: usize = 512;
const FRAME_FRESHNESS: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub reason: String,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for Unsupported {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftBarGeometry {
    /// Complete top-bar mirror, including the clock gap and player labels.
    pub strip_rect: Rect,
    /// The portrait image rectangles used for identity matching; labels are below these.
    pub slot_rects: [Rect; SLOT_COUNT],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchReason {
    Identified,
    EmptySlot,
    LowContrast,
    LowConfidence,
    ReferencesUnavailable,
    AwaitingFrame,
}

/// Dedicated deck projection. It deliberately contains neither names/ranks nor pixels.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DraftBarSlotView {
    pub slot: usize,
    pub team: &'static str,
    pub hero_id: Option<String>,
    pub confidence: f32,
    pub reason: MatchReason,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DraftBarDeckView {
    pub active: bool,
    pub slots: Vec<DraftBarSlotView>,
}

/// The control window receives one atomic snapshot. No event broadcasts carry this data.
#[derive(Serialize)]
struct DeckPacket<'a> {
    #[serde(flatten)]
    view: DraftBarDeckView,
    detail: Option<&'a str>,
    has_frame: bool,
    /// Per-slot profiles for this match while the draft bar is active; `null` otherwise.
    roster: Option<&'a crate::draft_roster::SlotRoster>,
}

fn reason_code(reason: MatchReason) -> &'static str {
    match reason {
        MatchReason::Identified => "identified",
        MatchReason::EmptySlot => "empty_slot",
        MatchReason::LowContrast => "low_contrast",
        MatchReason::LowConfidence => "low_confidence",
        MatchReason::ReferencesUnavailable => "references_unavailable",
        MatchReason::AwaitingFrame => "awaiting_frame",
    }
}

/// Reason vocabulary of the `draft_bar_scores` info log.
fn log_reason(reason: MatchReason) -> &'static str {
    match reason {
        MatchReason::Identified => "identified",
        MatchReason::EmptySlot => "empty",
        MatchReason::LowContrast => "low_contrast",
        MatchReason::LowConfidence => "low_confidence",
        MatchReason::ReferencesUnavailable => "no_references",
        MatchReason::AwaitingFrame => "awaiting_frame",
    }
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            elapsed.as_millis().min(u128::from(u64::MAX)) as u64
        })
}

#[derive(Default)]
pub(crate) struct DraftBarMemory {
    epoch: Option<u64>,
    active: bool,
    detail: Option<String>,
    matcher: Option<DraftBarMatcher>,
    pixels: Vec<u8>,
    frame_at: Option<Instant>,
    /// Per-slot profiles for the current match; kept across short withdrawals, cleared with the
    /// session (DEC-DRAFT-BAR revision 2).
    roster: crate::draft_roster::SlotRoster,
}

impl DraftBarMemory {
    pub(crate) fn session_epoch(&self) -> Option<u64> {
        self.epoch
    }

    pub fn observe(&mut self, epoch: Option<u64>, match_ended: bool, active: bool) {
        let epoch = if match_ended { None } else { epoch };
        if should_clear_session(self.epoch, epoch, match_ended) {
            self.withdraw(None);
            self.matcher = None;
            self.roster.clear();
        }
        self.epoch = epoch;
        self.active = active && epoch.is_some();
        if !self.active {
            self.withdraw(None);
            // The draft phase is over (or the bar is off): held heroes end with it (F3).
            if let Some(matcher) = &mut self.matcher {
                matcher.clear_held();
            }
        }
    }

    pub fn withdraw(&mut self, detail: Option<String>) {
        self.pixels.fill(0);
        self.pixels.clear();
        self.frame_at = None;
        self.detail = detail;
        if let Some(matcher) = &mut self.matcher {
            matcher.clear_slots();
        }
    }

    /// Log-safe summary: whether a frame is held, the withdraw reason, and how many slots are
    /// identified. Never returns hero names, pixels or confidences.
    pub(crate) fn log_summary(&self) -> (bool, Option<&str>, usize) {
        let identified = self.matcher.as_ref().map_or(0, |matcher| {
            matcher
                .deck_view(true)
                .slots
                .iter()
                .filter(|slot| slot.reason == MatchReason::Identified)
                .count()
        });
        (self.frame_at.is_some(), self.detail.as_deref(), identified)
    }

    /// Log-safe per-slot best score and top-1 margin in hundredths (0–100) with a reason code,
    /// slot order Radiant 0–4 then Dire 5–9. No hero names. `None` before references exist.
    pub(crate) fn slot_scores(&self) -> Option<Vec<(u8, u8, &'static str)>> {
        Some(self.matcher.as_ref()?.slot_diagnostics())
    }

    pub fn needs_references(&self) -> bool {
        self.active && self.matcher.is_none()
    }

    pub fn install_references(&mut self, matcher: DraftBarMatcher) {
        self.matcher = Some(matcher);
    }

    /// GSI own team and own hero key for `own_slot`; `None` when not admitted.
    pub(crate) fn set_own(
        &mut self,
        side: Option<crate::hero_stats::counters::Side>,
        hero: Option<String>,
    ) {
        self.roster.set_own(side, hero, unix_ms());
    }

    pub(crate) fn roster(&self) -> &crate::draft_roster::SlotRoster {
        &self.roster
    }

    #[cfg(test)]
    pub(crate) fn roster_mut(&mut self) -> &mut crate::draft_roster::SlotRoster {
        &mut self.roster
    }

    /// The session references when they are built (draft or scoreboard), for the scoreboard
    /// reader. `None` before references exist or when building them produced none.
    pub(crate) fn scoreboard_matcher(&self) -> Option<&DraftBarMatcher> {
        self.matcher
            .as_ref()
            .filter(|matcher| !matcher.references.is_empty())
    }

    /// References exist for this session (possibly empty when the game files were unreadable).
    pub(crate) fn has_matcher(&self) -> bool {
        self.matcher.is_some()
    }

    /// Install references built for the scoreboard reader, only for the session they were
    /// requested in and only when none exist yet (draft references are never replaced).
    pub(crate) fn install_scoreboard_references(
        &mut self,
        epoch: u64,
        matcher: DraftBarMatcher,
    ) -> bool {
        if self.epoch != Some(epoch) || self.matcher.is_some() {
            return false;
        }
        self.matcher = Some(matcher);
        true
    }

    /// Merge one scoreboard read into this session's roster. `None` (nothing merged) when the
    /// read belongs to another session epoch than the one this memory holds.
    pub(crate) fn observe_scoreboard(
        &mut self,
        epoch: u64,
        readings: &[Option<crate::scoreboard_reader::ScoreboardHero>],
    ) -> Option<crate::draft_roster::ScoreboardMerge> {
        if self.epoch != Some(epoch) {
            return None;
        }
        Some(self.roster.observe_scoreboard(readings, unix_ms()))
    }

    pub(crate) fn observe_topbar(&mut self, snapshot: &crate::topbar_cv::TopbarSnapshot) {
        self.roster.observe_topbar(snapshot);
    }

    pub(crate) fn clear_topbar(&mut self, reason: &'static str) {
        self.roster.clear_topbar(reason);
    }

    pub(crate) fn dead_enemy_hero_keys(
        &self,
        live_team: Option<crate::hero_stats::counters::Side>,
        now_ms: u64,
        session_epoch: u64,
    ) -> Vec<String> {
        self.roster
            .dead_enemy_hero_keys(live_team, now_ms, session_epoch)
    }

    /// Recorder projection contains only complete hero-ID lineups; player fields never leave
    /// this in-memory roster. Unknown side, missing heroes, duplicate heroes, and invalid IDs
    /// remain unknown for both teams.
    #[cfg(any(test, feature = "lab"))]
    pub(crate) fn recorder_lineups(
        &self,
        own_side: Option<crate::hero_stats::counters::Side>,
    ) -> (Option<Vec<String>>, Option<Vec<String>>) {
        let Some(own_side) = own_side else {
            return (None, None);
        };
        let (ally_name, enemy_name) = match own_side {
            crate::hero_stats::counters::Side::Radiant => ("radiant", "dire"),
            crate::hero_stats::counters::Side::Dire => ("dire", "radiant"),
        };
        (
            self.recorder_side_lineup(ally_name),
            self.recorder_side_lineup(enemy_name),
        )
    }

    #[cfg(any(test, feature = "lab"))]
    fn recorder_side_lineup(&self, side: &str) -> Option<Vec<String>> {
        let mut slots: Vec<_> = self
            .roster
            .slots
            .iter()
            .filter(|slot| slot.side == side)
            .collect();
        slots.sort_unstable_by_key(|slot| slot.index);
        if slots.len() != 5
            || slots
                .iter()
                .enumerate()
                .any(|(index, slot)| slot.index != index)
        {
            return None;
        }
        let mut unique = HashSet::with_capacity(5);
        // A hero held in two or more of the ten slots is unknown on both sides (2026-12-11).
        let duplicate_mask = crate::draft_roster::duplicate_hero_mask(&self.roster.slots);
        slots
            .into_iter()
            .map(|slot| {
                let hero_id = slot.hero.value.as_ref()?;
                if !hero_id.starts_with("npc_dota_hero_")
                    || duplicate_mask & (1 << slot.slot) != 0
                    || !unique.insert(hero_id)
                {
                    return None;
                }
                Some(hero_id.clone())
            })
            .collect()
    }

    /// Identify the strip and merge it into the roster. Only for frames of the hero-selection
    /// and strategy-time screens; see [`Self::accept_display_only`] for the team showcase.
    /// Returns the slots whose roster hero was set or replaced (log-only).
    pub fn accept(
        &mut self,
        pixels: &[u8],
        geometry: &DraftBarGeometry,
        at: Instant,
    ) -> Vec<crate::draft_roster::HeroChange> {
        let mut changes = Vec::new();
        if let Some(matcher) = &mut self.matcher {
            let width = geometry.strip_rect.width;
            matcher.identify_strip(
                pixels,
                width,
                geometry.strip_rect.height,
                width * 4,
                geometry,
            );
            let view = matcher.deck_view(true);
            let readings: Vec<crate::draft_roster::HeroReading<'_>> = view
                .slots
                .iter()
                .map(|slot| crate::draft_roster::HeroReading {
                    hero_id: slot.hero_id.as_deref(),
                    confidence: slot.confidence,
                    margin: matcher.effective_margin(slot.slot),
                    reason: reason_code(slot.reason),
                })
                .collect();
            changes = self.roster.observe_strip(
                &crate::draft_roster::StripPixels {
                    pixels,
                    width,
                    height: geometry.strip_rect.height,
                },
                geometry,
                &readings,
                &matcher.lane_icons,
                unix_ms(),
            );
        }
        self.keep_frame(pixels, at);
        changes
    }

    /// Team showcase (owner 2026-12-11): the frame is kept for the control-window strip, but it
    /// is neither scored nor merged. The 3D hero lineup is not the strip, so a confident match
    /// there would replace a held hero for the rest of the match. Held heroes, the last
    /// strategy-time readings and the roster stay as they were.
    pub fn accept_display_only(&mut self, pixels: &[u8], at: Instant) {
        self.keep_frame(pixels, at);
    }

    fn keep_frame(&mut self, pixels: &[u8], at: Instant) {
        self.pixels.resize(pixels.len(), 0);
        self.pixels.copy_from_slice(pixels);
        self.frame_at = Some(at);
        self.detail = None;
    }

    /// Binary control-window IPC only. Four little-endian bytes give the JSON
    /// metadata length, followed by metadata and optionally tight 1504x125 BGRA.
    pub fn packet(
        &self,
        admitted_epoch: Option<u64>,
        now: Instant,
        display_enabled: bool,
    ) -> Result<Vec<u8>, String> {
        let active = self.active && admitted_epoch.is_some() && self.epoch == admitted_epoch;
        let has_frame = active
            && display_enabled
            && self
                .frame_at
                .is_some_and(|at| now.saturating_duration_since(at) <= FRAME_FRESHNESS);
        let view = if has_frame {
            self.matcher.as_ref().map_or_else(
                || DraftBarMatcher::empty().deck_view(true),
                |matcher| matcher.deck_view(true),
            )
        } else {
            DraftBarMatcher::empty().deck_view(active)
        };
        let metadata = serde_json::to_vec(&DeckPacket {
            view,
            detail: self.detail.as_deref().filter(|_| active),
            has_frame,
            roster: active.then_some(&self.roster),
        })
        .map_err(|_| "draft bar response unavailable".to_owned())?;
        let pixels = if has_frame {
            self.pixels.as_slice()
        } else {
            &[]
        };
        let mut packet = Vec::with_capacity(4 + metadata.len() + pixels.len());
        packet.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
        packet.extend_from_slice(&metadata);
        packet.extend_from_slice(pixels);
        Ok(packet)
    }
}

impl Drop for DraftBarMemory {
    fn drop(&mut self) {
        self.withdraw(None);
    }
}

/// Aggregate-only cost/sample fields; no hero IDs, names, ranks, or images enter diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DraftBarDiagnostics {
    pub changed_slots: u8,
    pub identified_slots: u8,
    pub unknown_slots: u8,
    pub confidence_bins: [u8; 5],
    pub cycle_ms: f32,
}

/// At most this many roster ids without a reference image are kept for the info log.
pub const MAX_REPORTED_MISSING_IDS: usize = 8;

/// Reference build outcome for the info log: counts, a failure code, and the internal
/// `npc_dota_hero_*` ids (game data, never player data) of roster entries with no reference
/// image, bounded to `MAX_REPORTED_MISSING_IDS`. `missing` stays the full count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReferenceReport {
    pub roster: usize,
    pub built: usize,
    pub ycocg: usize,
    pub lane_icons: usize,
    pub missing: usize,
    pub missing_ids: Vec<String>,
    pub unreadable: usize,
    pub decode_failed: usize,
    pub failure: Option<&'static str>,
    /// Cosmetic alternate portraits built as extra templates of their hero (scoreboard only).
    pub alternates_added: usize,
    /// Distinct heroes with at least one alternate template.
    pub heroes_with_alternates: usize,
}

impl ReferenceReport {
    /// Every template the scoreboard reader scores: defaults plus alternates.
    pub fn templates(&self) -> usize {
        self.built + self.alternates_added
    }
}

impl ReferenceReport {
    /// Space-separated bounded list for one log field ("" when nothing is missing).
    pub fn missing_ids_field(&self) -> String {
        self.missing_ids.join(" ")
    }
}

/// One roster hero's reference image as found in the installed files.
enum ReferenceSource {
    Missing,
    Unreadable,
    Bytes(Vec<u8>),
}

struct ReferenceTemplate {
    hero_id: Vec<u8>,
    features: Vec<u8>,
}

struct CachedSlot {
    fingerprint: [u8; 32],
    result: SlotResult,
}

#[derive(Clone)]
struct SlotResult {
    hero_id: Option<Vec<u8>>,
    confidence: f32,
    /// Best score minus the runner-up (0 when no reference was scored). Log-only diagnostic.
    margin: f32,
    reason: MatchReason,
}

/// One classified box for readers outside the draft strip: an accepted hero id (only above both
/// thresholds and the contrast floor) or `None` with the reason.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoxReading {
    pub(crate) hero_id: Option<String>,
    pub(crate) confidence: f32,
    /// Best score minus the runner-up of the kept box (0 when nothing was scored). Log-only.
    pub(crate) margin: f32,
    pub(crate) reason: MatchReason,
}

struct BgraFrame<'a> {
    pixels: &'a [u8],
    width: u32,
    height: u32,
    stride: u32,
}

/// Which templates a box is scored against. The draft bar uses the default portraits only; the
/// scoreboard also scores the cosmetic alternate portraits, because the scoreboard shows the art
/// of the equipped cosmetic (fable weak-score report 2026-12-10, hypothesis 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TemplateSet {
    Defaults,
    WithAlternates,
}

/// Session-local references and changed-slot cache. Images and IDs are never serialized here.
pub struct DraftBarMatcher {
    references: Vec<ReferenceTemplate>,
    /// Cosmetic alternate portraits (`npc_dota_hero_<id>_alt1` and similar), each keyed by the
    /// SAME hero id as its default. Scored only for the scoreboard (`TemplateSet::WithAlternates`).
    alternates: Vec<ReferenceTemplate>,
    slots: [Option<CachedSlot>; SLOT_COUNT],
    /// F3 (owner, 2026-11-23): the last hero accepted for each slot in the current draft. It
    /// stands while later readings are unknown, is replaced only when another hero is accepted
    /// for that slot, and is cleared when the draft phase ends (`DraftBarMemory::observe`).
    held: [Option<SlotResult>; SLOT_COUNT],
    /// Lane role icons for the own-team labels (5e), built from the same installed files.
    lane_icons: crate::draft_roster::LaneIcons,
}

impl DraftBarMatcher {
    pub fn empty() -> Self {
        Self {
            references: Vec::new(),
            alternates: Vec::new(),
            slots: std::array::from_fn(|_| None),
            held: std::array::from_fn(|_| None),
            lane_icons: crate::draft_roster::LaneIcons::default(),
        }
    }

    /// Read the hero roster and root hero images from the user's VPK into memory once.
    /// The root `heroes/` images are the landscape reference family for the top bar. The report
    /// carries log-safe counts only (no paths, no hero names).
    pub fn from_vpk_with_report(vpk: &Vpk) -> (Self, ReferenceReport) {
        let mut matcher = Self::empty();
        let mut report = ReferenceReport::default();
        let Some(roster_entry) = vpk.find(ROSTER_PATH) else {
            report.failure = Some("roster_missing");
            return (matcher, report);
        };
        if roster_entry.encoded_len() > MAX_ROSTER_BYTES as u64 {
            report.failure = Some("roster_too_large");
            return (matcher, report);
        }
        let Ok(roster) = vpk.read(&roster_entry) else {
            report.failure = Some("roster_unreadable");
            return (matcher, report);
        };
        if roster.len() > MAX_ROSTER_BYTES {
            report.failure = Some("roster_too_large");
            return (matcher, report);
        }
        let heroes = parse_hero_ids(&roster);
        // Alternate portraits sit in the same root folder as the defaults. An unreadable listing
        // or no such file means no extra templates, never an error.
        let alternates = vpk
            .list_dir(HERO_IMAGE_DIR, "vtex_c")
            .map(|entries| {
                let roster: HashSet<&str> = heroes.iter().map(String::as_str).collect();
                entries
                    .into_iter()
                    .filter_map(|entry| {
                        let name = entry.path().rsplit('/').next()?;
                        let hero_id = alternate_hero_id(name, &roster)?;
                        Some((hero_id, entry))
                    })
                    .take(MAX_ALTERNATE_TEMPLATES)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        matcher.add_references(heroes, &mut report, |hero_id| {
            let Some(entry) = hero_portrait_path(hero_id)
                .into_iter()
                .next()
                .and_then(|path| vpk.find(&path))
            else {
                return ReferenceSource::Missing;
            };
            vpk.read(&entry)
                .map_or(ReferenceSource::Unreadable, ReferenceSource::Bytes)
        });
        matcher.add_alternates(alternates, &mut report, |entry| {
            vpk.read(entry)
                .map_or(ReferenceSource::Unreadable, ReferenceSource::Bytes)
        });
        matcher.lane_icons = crate::draft_roster::LaneIcons::from_vpk(vpk);
        report.lane_icons = matcher.lane_icons.len();
        (matcher, report)
    }

    /// Build the cosmetic alternate portraits as extra templates of their hero. An alternate that
    /// cannot be read or decoded is skipped (it only removes an extra template).
    fn add_alternates<T>(
        &mut self,
        alternates: Vec<(String, T)>,
        report: &mut ReferenceReport,
        mut source: impl FnMut(&T) -> ReferenceSource,
    ) {
        let mut heroes = HashSet::new();
        for (hero_id, handle) in alternates {
            let ReferenceSource::Bytes(bytes) = source(&handle) else {
                continue;
            };
            let Some(features) = decode_reference(&bytes).and_then(|image| rgba_features(&image))
            else {
                continue;
            };
            heroes.insert(hero_id.clone());
            self.alternates.push(ReferenceTemplate {
                hero_id: hero_id.into_bytes(),
                features,
            });
        }
        self.alternates
            .sort_by(|left, right| left.hero_id.cmp(&right.hero_id));
        report.alternates_added = self.alternates.len();
        report.heroes_with_alternates = heroes.len();
    }

    /// Build one reference per roster hero from `source`, counting every outcome in `report`.
    /// A hero with no image is counted and its id listed (bounded); it never affects the others.
    fn add_references(
        &mut self,
        heroes: Vec<String>,
        report: &mut ReferenceReport,
        mut source: impl FnMut(&str) -> ReferenceSource,
    ) {
        report.roster = heroes.len();
        for hero_id in heroes {
            let bytes = match source(&hero_id) {
                ReferenceSource::Missing => {
                    report.missing += 1;
                    if report.missing_ids.len() < MAX_REPORTED_MISSING_IDS {
                        report.missing_ids.push(hero_id);
                    }
                    continue;
                }
                ReferenceSource::Unreadable => {
                    report.unreadable += 1;
                    continue;
                }
                ReferenceSource::Bytes(bytes) => bytes,
            };
            if stored_as_ycocg(&bytes) {
                report.ycocg += 1;
            }
            let Some(image) = decode_reference(&bytes) else {
                report.decode_failed += 1;
                continue;
            };
            let Some(features) = rgba_features(&image) else {
                report.decode_failed += 1;
                continue;
            };
            self.references.push(ReferenceTemplate {
                hero_id: hero_id.into_bytes(),
                features,
            });
        }
        report.built = self.references.len();
        if report.built == 0 {
            report.failure = Some("no_reference_built");
        }
        self.references
            .sort_by(|left, right| left.hero_id.cmp(&right.hero_id));
    }

    #[cfg(test)]
    pub fn reference_count(&self) -> usize {
        self.references.len()
    }

    #[cfg(test)]
    pub fn alternate_count(&self) -> usize {
        self.alternates.len()
    }

    /// Match each slot in a captured strip. A slot is scored again only when its pixels change.
    pub fn identify_strip(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        geometry: &DraftBarGeometry,
    ) -> DraftBarDiagnostics {
        let started = std::time::Instant::now();
        let frame = BgraFrame {
            pixels,
            width,
            height,
            stride,
        };
        let mut changed_slots = 0_u8;
        for (index, rect) in geometry.slot_rects.iter().enumerate() {
            let local = Rect {
                x: rect.x - geometry.strip_rect.x,
                y: rect.y - geometry.strip_rect.y,
                ..*rect
            };
            if let Some(changed) = self.identify_slot(index, &frame, local) {
                changed_slots = changed_slots.saturating_add(u8::from(changed));
            }
        }
        let mut identified_slots = 0_u8;
        let mut confidence_bins = [0_u8; 5];
        for cached in self.slots.iter().flatten() {
            if cached.result.hero_id.is_some() {
                identified_slots = identified_slots.saturating_add(1);
            }
            let bin = ((cached.result.confidence.clamp(0.0, 0.999_999) * 5.0) as usize).min(4);
            confidence_bins[bin] = confidence_bins[bin].saturating_add(1);
        }
        DraftBarDiagnostics {
            changed_slots,
            identified_slots,
            unknown_slots: SLOT_COUNT as u8 - identified_slots,
            confidence_bins,
            cycle_ms: started.elapsed().as_secs_f32() * 1000.0,
        }
    }

    fn identify_slot(&mut self, slot: usize, frame: &BgraFrame<'_>, rect: Rect) -> Option<bool> {
        if slot >= SLOT_COUNT || !frame.contains(rect) {
            return None;
        }
        let fingerprint = frame.fingerprint(rect)?;
        if self.slots[slot]
            .as_ref()
            .is_some_and(|cached| cached.fingerprint == fingerprint)
        {
            return Some(false);
        }
        let result = if self.references.is_empty() {
            SlotResult::unknown(0.0, MatchReason::ReferencesUnavailable)
        } else {
            self.classify_with_shift_search(frame, rect)?
        };
        if result.hero_id.is_some() {
            if let Some(mut previous) = self.held[slot].replace(result.clone()) {
                if let Some(hero_id) = &mut previous.hero_id {
                    hero_id.fill(0);
                }
            }
        }
        self.slots[slot] = Some(CachedSlot {
            fingerprint,
            result,
        });
        Some(true)
    }

    /// Classify one portrait box of a BGRA frame with the draft thresholds and shift search,
    /// without the draft cache or hold. `None` when no references exist or the box is outside
    /// the frame. Used by the scoreboard reader (same constants, not copied). It also scores the
    /// cosmetic alternate portraits; the margin is taken against the best OTHER hero.
    pub(crate) fn classify_frame_box(
        &self,
        pixels: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        rect: Rect,
    ) -> Option<BoxReading> {
        if self.references.is_empty() {
            return None;
        }
        let frame = BgraFrame {
            pixels,
            width,
            height,
            stride,
        };
        if !frame.contains(rect) {
            return None;
        }
        let result =
            self.classify_with_shift_search_in(&frame, rect, TemplateSet::WithAlternates)?;
        Some(BoxReading {
            hero_id: result
                .hero_id
                .as_deref()
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(str::to_owned),
            confidence: result.confidence,
            margin: result.margin,
            reason: result.reason,
        })
    }

    /// No references were built (every box would abstain).
    pub(crate) fn is_empty(&self) -> bool {
        self.references.is_empty()
    }

    /// Score the nominal slot box and boxes shifted by up to `SHIFT_SEARCH_PX` in each direction
    /// and keep the best reading. The thresholds are unchanged: a hero is accepted only when the
    /// best box clears `MIN_MATCH_CONFIDENCE` and `MIN_MATCH_MARGIN`. This absorbs a small
    /// difference between the measured box and the live frame (the live Dire boxes scored about
    /// 0.08 below the same cards in a still screenshot).
    fn classify_with_shift_search(&self, frame: &BgraFrame<'_>, rect: Rect) -> Option<SlotResult> {
        self.classify_with_shift_search_in(frame, rect, TemplateSet::Defaults)
    }

    /// `classify_with_shift_search` over the chosen template set (the scoreboard adds alternates).
    fn classify_with_shift_search_in(
        &self,
        frame: &BgraFrame<'_>,
        rect: Rect,
        set: TemplateSet,
    ) -> Option<SlotResult> {
        let mut best: Option<SlotResult> = None;
        // A blank or flat nominal box stays blank or flat: shifting never rescues an empty slot.
        let nominal = self.classify(&frame.features(rect)?, set);
        if matches!(
            nominal.reason,
            MatchReason::EmptySlot | MatchReason::LowContrast
        ) {
            return Some(nominal);
        }
        for (dx, dy) in shift_offsets() {
            let shifted = Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                ..rect
            };
            if !frame.contains(shifted) {
                continue;
            }
            let Some(features) = frame.features(shifted) else {
                continue;
            };
            let result = self.classify(&features, set);
            let better = best.as_ref().is_none_or(|held| {
                (result.hero_id.is_some(), result.confidence)
                    > (held.hero_id.is_some(), held.confidence)
            });
            if better {
                best = Some(result);
            }
        }
        best
    }

    fn classify(&self, features: &[u8], set: TemplateSet) -> SlotResult {
        let contrast = grayscale_contrast(features);
        let mean = grayscale_mean(features);
        if mean < 14.0 && contrast < MIN_SLOT_CONTRAST {
            return SlotResult::unknown(0.0, MatchReason::EmptySlot);
        }
        if contrast < MIN_SLOT_CONTRAST {
            return SlotResult::unknown(0.0, MatchReason::LowContrast);
        }
        if set == TemplateSet::WithAlternates {
            return self.classify_with_alternates(features);
        }

        let mut scored = self
            .references
            .iter()
            .filter_map(|reference| {
                tile_similarity(&reference.features, features)
                    .map(|score| (score, reference.hero_id.as_slice()))
            })
            .collect::<Vec<_>>();
        scored.sort_by(|left, right| right.0.total_cmp(&left.0).then_with(|| left.1.cmp(right.1)));
        let Some((confidence, hero_id)) = scored.first().copied() else {
            return SlotResult::unknown(0.0, MatchReason::LowConfidence);
        };
        let runner_up = scored.get(1).map_or(0.0, |score| score.0);
        let margin = (confidence - runner_up).clamp(0.0, 1.0);
        if confidence < MIN_MATCH_CONFIDENCE || confidence - runner_up < MIN_MATCH_MARGIN {
            return SlotResult {
                margin,
                ..SlotResult::unknown(confidence, MatchReason::LowConfidence)
            };
        }
        SlotResult {
            hero_id: Some(hero_id.to_vec()),
            confidence: confidence.clamp(0.0, 1.0),
            margin,
            reason: MatchReason::Identified,
        }
    }

    /// Score every default and alternate template. The best template gives the score and the
    /// hero; the runner-up is the best template of ANY OTHER hero, so two templates of the same
    /// hero never reduce each other's margin. Ties break by hero id as in the default path.
    /// With one template per hero this equals the default path exactly. Thresholds unchanged.
    fn classify_with_alternates(&self, features: &[u8]) -> SlotResult {
        let mut scored = self
            .references
            .iter()
            .chain(self.alternates.iter())
            .filter_map(|reference| {
                tile_similarity(&reference.features, features)
                    .map(|score| (score, reference.hero_id.as_slice()))
            })
            .collect::<Vec<_>>();
        scored.sort_by(|left, right| right.0.total_cmp(&left.0).then_with(|| left.1.cmp(right.1)));
        let Some((confidence, hero_id)) = scored.first().copied() else {
            return SlotResult::unknown(0.0, MatchReason::LowConfidence);
        };
        let runner_up = scored
            .iter()
            .find(|(_, other)| *other != hero_id)
            .map_or(0.0, |score| score.0);
        let margin = (confidence - runner_up).clamp(0.0, 1.0);
        if confidence < MIN_MATCH_CONFIDENCE || confidence - runner_up < MIN_MATCH_MARGIN {
            return SlotResult {
                margin,
                ..SlotResult::unknown(confidence, MatchReason::LowConfidence)
            };
        }
        SlotResult {
            hero_id: Some(hero_id.to_vec()),
            confidence: confidence.clamp(0.0, 1.0),
            margin,
            reason: MatchReason::Identified,
        }
    }

    /// Return the sole JSON view for the control-window deck, with no raw pixels or player data.
    pub fn deck_view(&self, active: bool) -> DraftBarDeckView {
        let slots = (0..SLOT_COUNT)
            .map(|index| {
                let result = self.effective(index);
                DraftBarSlotView {
                    slot: index,
                    team: if index < 5 { "radiant" } else { "dire" },
                    hero_id: result
                        .and_then(|result| result.hero_id.as_deref())
                        .and_then(|bytes| std::str::from_utf8(bytes).ok())
                        .map(str::to_owned),
                    confidence: result.map_or(0.0, |result| result.confidence),
                    reason: result.map_or(MatchReason::AwaitingFrame, |result| result.reason),
                }
            })
            .collect();
        DraftBarDeckView { active, slots }
    }

    /// The slot result downstream consumers see: the live reading when it identifies a hero,
    /// otherwise the hero held for this draft, otherwise the live (unknown) reading.
    fn effective(&self, slot: usize) -> Option<&SlotResult> {
        let live = self.slots[slot].as_ref().map(|cached| &cached.result);
        if live.is_some_and(|result| result.hero_id.is_some()) {
            return live;
        }
        self.held[slot].as_ref().or(live)
    }

    /// Top-1 margin of the effective reading of `slot` (0 when none). Log-only.
    pub(crate) fn effective_margin(&self, slot: usize) -> f32 {
        self.effective(slot).map_or(0.0, |result| result.margin)
    }

    /// Log-safe per-slot diagnostics from the latest reading: best score and top-1 margin in
    /// hundredths, and a reason code (`held` when an earlier identification stands). No hero ID.
    pub(crate) fn slot_diagnostics(&self) -> Vec<(u8, u8, &'static str)> {
        let hundredths = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as u8;
        (0..SLOT_COUNT)
            .map(|slot| {
                let live = self.slots[slot].as_ref().map(|cached| &cached.result);
                let score = live.map_or(0, |result| hundredths(result.confidence));
                let margin = live.map_or(0, |result| hundredths(result.margin));
                let live_identified = live.is_some_and(|result| result.hero_id.is_some());
                let reason = if !live_identified && self.held[slot].is_some() {
                    "held"
                } else {
                    live.map_or("awaiting_frame", |result| log_reason(result.reason))
                };
                (score, margin, reason)
            })
            .collect()
    }

    /// End of the draft phase: forget the heroes held for this draft.
    pub(crate) fn clear_held(&mut self) {
        for held in &mut self.held {
            if let Some(mut result) = held.take() {
                if let Some(hero_id) = &mut result.hero_id {
                    hero_id.fill(0);
                }
            }
        }
    }

    /// Best-effort zeroing before a session transition or app exit.
    pub fn clear(&mut self) {
        for reference in self.references.iter_mut().chain(self.alternates.iter_mut()) {
            reference.hero_id.fill(0);
            reference.features.fill(0);
        }
        self.references.clear();
        self.alternates.clear();
        self.clear_slots();
        self.clear_held();
    }

    fn clear_slots(&mut self) {
        for cached in &mut self.slots {
            if let Some(mut cached) = cached.take() {
                cached.fingerprint.fill(0);
                if let Some(hero_id) = &mut cached.result.hero_id {
                    hero_id.fill(0);
                }
            }
        }
    }
}

/// The caller clears pixels/references when a session fence changes or post-game is admitted.
pub fn should_clear_session(
    previous_epoch: Option<u64>,
    next_epoch: Option<u64>,
    match_ended: bool,
) -> bool {
    match_ended || previous_epoch != next_epoch
}

impl Drop for DraftBarMatcher {
    fn drop(&mut self) {
        self.clear();
    }
}

impl SlotResult {
    fn unknown(confidence: f32, reason: MatchReason) -> Self {
        Self {
            hero_id: None,
            confidence: confidence.clamp(0.0, 1.0),
            margin: 0.0,
            reason,
        }
    }
}

/// The roster hero a root-folder alternate portrait belongs to: the file must be
/// `npc_dota_hero_<id>_<variant>_png.vtex_c` where `npc_dota_hero_<id>` is a roster hero (longest
/// match) and `<variant>` is a cosmetic portrait tag seen in the installed files: `alt`, `alt<N>`,
/// `persona<N>` or `carnival`. Default portraits, units and anything else return `None`.
fn alternate_hero_id(file_name: &str, roster: &HashSet<&str>) -> Option<String> {
    let stem = file_name
        .to_ascii_lowercase()
        .strip_suffix("_png.vtex_c")?
        .to_owned();
    if roster.contains(stem.as_str()) {
        return None;
    }
    let mut best: Option<&str> = None;
    for (at, _) in stem.match_indices('_') {
        let (hero, variant) = (&stem[..at], &stem[at + 1..]);
        if roster.contains(hero) && is_alternate_variant(variant) {
            best = Some(hero);
        }
    }
    best.map(str::to_owned)
}

fn is_alternate_variant(variant: &str) -> bool {
    let digits = |rest: &str| rest.len() <= 2 && rest.bytes().all(|byte| byte.is_ascii_digit());
    variant == "carnival"
        || variant.strip_prefix("alt").is_some_and(digits)
        || variant
            .strip_prefix("persona")
            .is_some_and(|rest| !rest.is_empty() && digits(rest))
}

fn parse_hero_ids(roster: &[u8]) -> Vec<String> {
    if roster.len() > MAX_ROSTER_BYTES {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(roster);
    let prefix = "npc_dota_hero_";
    let mut found = HashSet::new();
    let mut insert = |token: &str| {
        if let Some(suffix) = token.strip_prefix(prefix) {
            if (1..=64).contains(&suffix.len())
                && suffix
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            {
                found.insert(token.to_owned());
            }
        }
    };
    for line in text.lines() {
        let (code, _) = line.split_once("//").unwrap_or((line, ""));
        let code = code.trim_start();
        if let Some(include) = code.strip_prefix("#base ") {
            // The installed roster uses #base "…/npc_dota_hero_<id>.txt".
            if let Some(id) = include
                .split('"')
                .nth(1)
                .and_then(|path| path.rsplit(['/', '\\']).next())
                .and_then(|file| file.strip_suffix(".txt"))
            {
                insert(id);
            }
        } else {
            for token in code.split('"').skip(1).step_by(2) {
                insert(token);
            }
        }
    }
    let mut heroes = found.into_iter().collect::<Vec<_>>();
    heroes.sort();
    heroes
}

const YCOCG_MARKER: &[u8] = b"YCoCg Conv";
const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Whether a compiled texture was stored as scaled YCoCg in DXT5 (Source 2 "Image YCoCg
/// Conversion"). The landscape hero portraits are; their embedded-PNG siblings are not converted.
fn stored_as_ycocg(resource: &[u8]) -> bool {
    let Some(header) = resource.get(..4) else {
        return false;
    };
    let metadata_len = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let Some(metadata) = resource.get(..metadata_len) else {
        return false;
    };
    let payload = &resource[metadata_len..];
    !payload.starts_with(PNG_SIGNATURE)
        && metadata
            .windows(YCOCG_MARKER.len())
            .any(|window| window == YCOCG_MARKER)
}

/// Scaled YCoCg (Y in alpha, Co and Cg in red and green, scale in blue) to RGB.
fn ycocg_to_rgb(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let scale = f32::from(pixel[2] >> 3) + 1.0;
        let co = (f32::from(pixel[0]) - 128.0) / scale;
        let cg = (f32::from(pixel[1]) - 128.0) / scale;
        let y = f32::from(pixel[3]);
        pixel[0] = (y + co - cg).round().clamp(0.0, 255.0) as u8;
        pixel[1] = (y + cg).round().clamp(0.0, 255.0) as u8;
        pixel[2] = (y - co - cg).round().clamp(0.0, 255.0) as u8;
        pixel[3] = 255;
    }
}

/// Decode a reference portrait to straight RGBA. `decode_vtex_c` returns YCoCg-encoded DXT5
/// as raw channels, which made every reference unrecognisable (live test on 8d9f8c3: 0/10).
pub(crate) fn decode_reference(resource: &[u8]) -> Option<Image> {
    let mut image = decode_vtex_c(resource).ok()?;
    if stored_as_ycocg(resource) {
        ycocg_to_rgb(&mut image.rgba);
    }
    Some(image)
}

/// Percent of the card height compared, from the top. The live top bar overlays the rank banner,
/// medal and info icon on the lower part of every card; the reference art has none of them.
const CARD_TOP_PERCENT: usize = 58;

fn card_rows(height: usize) -> usize {
    (height * CARD_TOP_PERCENT / 100).max(1)
}

fn rgba_features(image: &Image) -> Option<Vec<u8>> {
    let expected = usize::try_from(image.width)
        .ok()?
        .checked_mul(usize::try_from(image.height).ok()?)?
        .checked_mul(4)?;
    if image.width == 0 || image.height == 0 || image.rgba.len() != expected {
        return None;
    }
    let width = image.width as usize;
    box_features(width, card_rows(image.height as usize), |x, y| {
        let source = (y * width + x) * 4;
        luminance(
            image.rgba[source],
            image.rgba[source + 1],
            image.rgba[source + 2],
        )
    })
}

/// Source span `[start, end)` that feeds target cell `target` of `target_len`; never empty.
fn box_span(target: usize, target_len: usize, source_len: usize) -> (usize, usize) {
    let start = (target * source_len / target_len).min(source_len - 1);
    let end = ((target + 1) * source_len / target_len).clamp(start + 1, source_len);
    (start, end)
}

/// Area-average (box filter) downsampling of the top `rows` of a `width`-wide luminance source
/// to the 32x18 feature grid. References and live slots use the same filter, so neither side
/// aliases differently from the other (owner decision F1, 2026-11-23).
fn box_features(width: usize, rows: usize, sample: impl Fn(usize, usize) -> u8) -> Option<Vec<u8>> {
    if width == 0 || rows == 0 {
        return None;
    }
    let mut output = vec![0; FEATURE_WIDTH * FEATURE_HEIGHT];
    for target_y in 0..FEATURE_HEIGHT {
        let (y0, y1) = box_span(target_y, FEATURE_HEIGHT, rows);
        for target_x in 0..FEATURE_WIDTH {
            let (x0, x1) = box_span(target_x, FEATURE_WIDTH, width);
            let mut sum = 0_u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += u32::from(sample(x, y));
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            output[target_y * FEATURE_WIDTH + target_x] = ((sum + count / 2) / count) as u8;
        }
    }
    Some(output)
}

impl BgraFrame<'_> {
    fn features(&self, rect: Rect) -> Option<Vec<u8>> {
        let (left, top, stride) = (rect.x as usize, rect.y as usize, self.stride as usize);
        box_features(
            rect.width as usize,
            card_rows(rect.height as usize),
            |x, y| {
                let source = (top + y) * stride + (left + x) * 4;
                luminance(
                    self.pixels[source + 2],
                    self.pixels[source + 1],
                    self.pixels[source],
                )
            },
        )
    }

    fn fingerprint(&self, rect: Rect) -> Option<[u8; 32]> {
        let mut hasher = Sha256::new();
        let row_bytes = usize::try_from(rect.width).ok()?.checked_mul(4)?;
        for row in rect.y as usize..(rect.y as usize).checked_add(rect.height as usize)? {
            let start = row
                .checked_mul(self.stride as usize)?
                .checked_add(rect.x as usize * 4)?;
            hasher.update(self.pixels.get(start..start.checked_add(row_bytes)?)?);
        }
        Some(hasher.finalize().into())
    }

    fn contains(&self, rect: Rect) -> bool {
        if rect.x < 0
            || rect.y < 0
            || rect.width == 0
            || rect.height == 0
            || self
                .width
                .checked_mul(4)
                .is_none_or(|row| self.stride < row)
        {
            return false;
        }
        let len = (self.height as usize).checked_mul(self.stride as usize);
        let right = (rect.x as u32).checked_add(rect.width);
        let bottom = (rect.y as u32).checked_add(rect.height);
        right.is_some_and(|right| right <= self.width)
            && bottom.is_some_and(|bottom| bottom <= self.height)
            && len == Some(self.pixels.len())
    }
}

fn tile_similarity(left: &[u8], right: &[u8]) -> Option<f32> {
    if left.len() != FEATURE_WIDTH * FEATURE_HEIGHT || right.len() != left.len() {
        return None;
    }
    let tile_width = FEATURE_WIDTH / TILE_COLUMNS;
    let tile_height = FEATURE_HEIGHT / TILE_ROWS;
    let mut scores = Vec::with_capacity(TILE_COLUMNS * TILE_ROWS);
    for tile_y in 0..TILE_ROWS {
        for tile_x in 0..TILE_COLUMNS {
            let mut left_values = Vec::with_capacity(tile_width * tile_height);
            let mut right_values = Vec::with_capacity(tile_width * tile_height);
            for y in tile_y * tile_height..(tile_y + 1) * tile_height {
                let row_start = y * FEATURE_WIDTH + tile_x * tile_width;
                left_values.extend_from_slice(&left[row_start..row_start + tile_width]);
                right_values.extend_from_slice(&right[row_start..row_start + tile_width]);
            }
            if let Some(score) = normalized_correlation(&left_values, &right_values) {
                scores.push(score);
            }
        }
    }
    if scores.len() < MIN_VALID_TILES {
        return None;
    }
    scores.sort_by(|a, b| b.total_cmp(a));
    let retained = scores.into_iter().take(MIN_VALID_TILES).collect::<Vec<_>>();
    Some(retained.iter().sum::<f32>() / retained.len() as f32)
}

fn normalized_correlation(left: &[u8], right: &[u8]) -> Option<f32> {
    if left.len() != right.len() || left.is_empty() {
        return None;
    }
    let left_mean = left.iter().map(|value| f32::from(*value)).sum::<f32>() / left.len() as f32;
    let right_mean = right.iter().map(|value| f32::from(*value)).sum::<f32>() / right.len() as f32;
    let mut covariance = 0.0;
    let mut left_variance = 0.0;
    let mut right_variance = 0.0;
    for (left, right) in left.iter().zip(right) {
        let left_delta = f32::from(*left) - left_mean;
        let right_delta = f32::from(*right) - right_mean;
        covariance += left_delta * right_delta;
        left_variance += left_delta * left_delta;
        right_variance += right_delta * right_delta;
    }
    if left_variance < 1.0 || right_variance < 1.0 {
        return None;
    }
    Some((covariance / (left_variance * right_variance).sqrt()).clamp(-1.0, 1.0))
}

fn grayscale_mean(features: &[u8]) -> f32 {
    features.iter().map(|value| f32::from(*value)).sum::<f32>() / features.len().max(1) as f32
}

fn grayscale_contrast(features: &[u8]) -> f32 {
    let mean = grayscale_mean(features);
    (features
        .iter()
        .map(|value| (f32::from(*value) - mean).powi(2))
        .sum::<f32>()
        / features.len().max(1) as f32)
        .sqrt()
}

#[cfg(test)]
fn resample_coordinate(target: usize, target_len: usize, source_len: usize) -> Option<usize> {
    if target_len == 0 || source_len == 0 {
        return None;
    }
    Some((((target * 2 + 1) * source_len) / (target_len * 2)).min(source_len - 1))
}

/// Nominal offset first, then the rest of the square, so ties keep the measured box.
fn shift_offsets() -> impl Iterator<Item = (i32, i32)> {
    std::iter::once((0, 0)).chain(
        (-SHIFT_SEARCH_PX..=SHIFT_SEARCH_PX)
            .flat_map(|dy| (-SHIFT_SEARCH_PX..=SHIFT_SEARCH_PX).map(move |dx| (dx, dy)))
            .filter(|offset| *offset != (0, 0)),
    )
}

fn luminance(red: u8, green: u8, blue: u8) -> u8 {
    ((u32::from(red) * 77 + u32::from(green) * 150 + u32::from(blue) * 29) >> 8) as u8
}

/// Return the measured owner-frame geometry for the only supported output/scale.
pub fn draft_bar_geometry(
    output_width: u32,
    output_height: u32,
    scale_percent: u32,
) -> Result<DraftBarGeometry, Unsupported> {
    if output_width != OUTPUT_WIDTH || output_height != OUTPUT_HEIGHT {
        return Err(Unsupported {
            reason: format!(
                "draft bar supports {OUTPUT_WIDTH}x{OUTPUT_HEIGHT} only; observed {output_width}x{output_height}"
            ),
        });
    }
    if scale_percent != SCALE_PERCENT {
        return Err(Unsupported {
            reason: format!(
                "draft bar supports {SCALE_PERCENT}% scale only; observed {scale_percent}%"
            ),
        });
    }

    let team_slots = |x0| -> [Rect; 5] {
        std::array::from_fn(|index| Rect {
            x: x0 + SLOT_STEP * index as i32,
            y: SLOT_Y,
            width: SLOT_WIDTH,
            height: SLOT_HEIGHT,
        })
    };
    let radiant = team_slots(RADIANT_X0);
    let dire = team_slots(DIRE_X0);
    let slot_rects: [Rect; SLOT_COUNT] = std::array::from_fn(|index| {
        if index < 5 {
            radiant[index]
        } else {
            dire[index - 5]
        }
    });
    let strip_rect = Rect {
        x: STRIP_X,
        y: STRIP_Y,
        width: STRIP_WIDTH,
        height: STRIP_HEIGHT,
    };
    if strip_rect.x < 0
        || strip_rect.y < 0
        || strip_rect.x as u32 + strip_rect.width > output_width
        || strip_rect.y as u32 + strip_rect.height > output_height
        || slot_rects.iter().any(|rect| {
            rect.x < strip_rect.x
                || rect.y < strip_rect.y
                || rect.x + rect.width as i32 > strip_rect.x + strip_rect.width as i32
                || rect.y + rect.height as i32 > strip_rect.y + strip_rect.height as i32
        })
    {
        return Err(Unsupported {
            reason: "measured draft-bar geometry falls outside the observed output".to_owned(),
        });
    }

    Ok(DraftBarGeometry {
        strip_rect,
        slot_rects,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A minimal 4x4 DXT1 compiled texture (same block layout as the kohbor-game-assets tests).
    fn tiny_dxt1_vtex() -> Vec<u8> {
        let (metadata_len, table_start, texture_start) = (124_usize, 16_usize, 96_usize);
        let mut resource = vec![0_u8; metadata_len];
        resource[..4].copy_from_slice(&(metadata_len as u32).to_le_bytes());
        resource[4..8].copy_from_slice(&0x0001_000c_u32.to_le_bytes());
        resource[8..12].copy_from_slice(&((table_start - 8) as u32).to_le_bytes());
        resource[12..16].copy_from_slice(&1_u32.to_le_bytes());
        resource[table_start..table_start + 4].copy_from_slice(b"DATA");
        resource[table_start + 4..table_start + 8]
            .copy_from_slice(&((texture_start - table_start - 4) as u32).to_le_bytes());
        resource[table_start + 8..table_start + 12].copy_from_slice(&28_u32.to_le_bytes());
        resource[texture_start..texture_start + 2].copy_from_slice(&1_u16.to_le_bytes());
        resource[texture_start + 20..texture_start + 22].copy_from_slice(&4_u16.to_le_bytes());
        resource[texture_start + 22..texture_start + 24].copy_from_slice(&4_u16.to_le_bytes());
        resource[texture_start + 24..texture_start + 26].copy_from_slice(&1_u16.to_le_bytes());
        resource[texture_start + 26] = 1;
        resource[texture_start + 27] = 1;
        resource.extend_from_slice(&[0x00, 0xf8, 0, 0, 0, 0, 0, 0]);
        resource
    }

    #[test]
    fn roster_hero_without_image_is_counted_and_listed_and_others_still_build() {
        // The installed 7022 roster lists two non-playable entries with no portrait
        // (npc_dota_hero_base, npc_dota_hero_target_dummy); every playable hero has one.
        let heroes = [
            "npc_dota_hero_base",
            "npc_dota_hero_bex",
            "npc_dota_hero_lion",
            "npc_dota_hero_target_dummy",
            "npc_dota_hero_tinker",
        ]
        .map(str::to_owned)
        .to_vec();
        let mut matcher = DraftBarMatcher::empty();
        let mut report = ReferenceReport::default();
        matcher.add_references(heroes, &mut report, |hero_id| match hero_id {
            "npc_dota_hero_base" | "npc_dota_hero_target_dummy" => ReferenceSource::Missing,
            "npc_dota_hero_tinker" => ReferenceSource::Unreadable,
            _ => ReferenceSource::Bytes(tiny_dxt1_vtex()),
        });
        assert_eq!(report.roster, 5);
        assert_eq!(report.built, 2, "bex and lion still build: {report:?}");
        assert_eq!(report.missing, 2);
        assert_eq!(report.unreadable, 1);
        assert_eq!(report.decode_failed, 0);
        assert_eq!(report.failure, None);
        assert_eq!(
            report.missing_ids_field(),
            "npc_dota_hero_base npc_dota_hero_target_dummy"
        );
        let built: Vec<_> = matcher
            .references
            .iter()
            .map(|reference| String::from_utf8_lossy(&reference.hero_id).into_owned())
            .collect();
        assert_eq!(built, ["npc_dota_hero_bex", "npc_dota_hero_lion"]);
    }

    #[test]
    fn missing_reference_ids_are_bounded_but_the_count_is_not() {
        let heroes: Vec<String> = (0..12).map(|n| format!("npc_dota_hero_h{n:02}")).collect();
        let mut matcher = DraftBarMatcher::empty();
        let mut report = ReferenceReport::default();
        matcher.add_references(heroes, &mut report, |_| ReferenceSource::Missing);
        assert_eq!(report.missing, 12);
        assert_eq!(report.missing_ids.len(), MAX_REPORTED_MISSING_IDS);
        assert_eq!(report.missing_ids[0], "npc_dota_hero_h00");
        assert_eq!(report.failure, Some("no_reference_built"));
        assert_eq!(ReferenceReport::default().missing_ids_field(), "");
    }

    fn feature_art(seed: u32) -> Vec<u8> {
        let mut state = seed.wrapping_add(1).wrapping_mul(0x9e37_79b9);
        let mut features = Vec::with_capacity(FEATURE_WIDTH * FEATURE_HEIGHT);
        for _ in 0..FEATURE_WIDTH * FEATURE_HEIGHT {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            features.push((state >> 24) as u8);
        }
        features
    }

    fn synthetic_medal_placeholder() -> Vec<u8> {
        let mut features = vec![22; FEATURE_WIDTH * FEATURE_HEIGHT];
        let center_x = (FEATURE_WIDTH as f32 - 1.0) / 2.0;
        let center_y = (FEATURE_HEIGHT as f32 - 1.0) / 2.0;
        for y in 0..FEATURE_HEIGHT {
            for x in 0..FEATURE_WIDTH {
                let dx = (x as f32 - center_x) / center_x;
                let dy = (y as f32 - center_y) / center_y;
                let radius = (dx * dx + dy * dy).sqrt();
                let value = if radius < 0.72 {
                    if radius > 0.58 {
                        224
                    } else if (x + y) % 5 == 0 {
                        172
                    } else {
                        86
                    }
                } else if x == 0 || x + 1 == FEATURE_WIDTH {
                    112
                } else {
                    22
                };
                features[y * FEATURE_WIDTH + x] = value;
            }
        }
        features
    }

    pub(crate) fn synthetic_matcher() -> DraftBarMatcher {
        let first = feature_art(1);
        let second = feature_art(2);
        DraftBarMatcher {
            references: vec![
                ReferenceTemplate {
                    hero_id: b"npc_dota_hero_synthetic_one".to_vec(),
                    features: first,
                },
                ReferenceTemplate {
                    hero_id: b"npc_dota_hero_synthetic_two".to_vec(),
                    features: second,
                },
            ],
            alternates: Vec::new(),
            slots: std::array::from_fn(|_| None),
            held: std::array::from_fn(|_| None),
            lane_icons: crate::draft_roster::LaneIcons::default(),
        }
    }

    fn blank_strip(geometry: &DraftBarGeometry, color: u8) -> Vec<u8> {
        vec![color; geometry.strip_rect.width as usize * geometry.strip_rect.height as usize * 4]
    }

    fn paint_features(
        strip: &mut [u8],
        geometry: &DraftBarGeometry,
        slot: usize,
        features: &[u8],
        dim: f32,
    ) {
        let rect = geometry.slot_rects[slot];
        let x = (rect.x - geometry.strip_rect.x) as usize;
        let y = (rect.y - geometry.strip_rect.y) as usize;
        let width = rect.width as usize;
        let height = rect.height as usize;
        let stride = geometry.strip_rect.width as usize * 4;
        // Like the live top bar: portrait art in the card top, a flat rank banner below it.
        let card = card_rows(height);
        for target_y in 0..height {
            for target_x in 0..width {
                let value = if target_y < card {
                    let feature_y = resample_coordinate(target_y, card, FEATURE_HEIGHT).unwrap();
                    let feature_x = resample_coordinate(target_x, width, FEATURE_WIDTH).unwrap();
                    (f32::from(features[feature_y * FEATURE_WIDTH + feature_x]) * dim)
                        .round()
                        .clamp(0.0, 255.0) as u8
                } else {
                    96
                };
                let offset = (y + target_y) * stride + (x + target_x) * 4;
                strip[offset] = value;
                strip[offset + 1] = value;
                strip[offset + 2] = value;
                strip[offset + 3] = 255;
            }
        }
    }

    /// Paint the synthetic reference art `seed` into `rect` of a BGRA frame the way a portrait
    /// shows it: art in the card top, a flat banner below. Seeds 1 and 2 match
    /// `synthetic_matcher`; any other seed is art no reference knows.
    pub(crate) fn paint_reference_art(pixels: &mut [u8], stride: usize, rect: Rect, seed: u32) {
        let features = feature_art(seed);
        let (x, y) = (rect.x as usize, rect.y as usize);
        let (width, height) = (rect.width as usize, rect.height as usize);
        let card = card_rows(height);
        for target_y in 0..height {
            for target_x in 0..width {
                let value = if target_y < card {
                    let feature_y = resample_coordinate(target_y, card, FEATURE_HEIGHT).unwrap();
                    let feature_x = resample_coordinate(target_x, width, FEATURE_WIDTH).unwrap();
                    features[feature_y * FEATURE_WIDTH + feature_x]
                } else {
                    96
                };
                let offset = (y + target_y) * stride + (x + target_x) * 4;
                pixels[offset..offset + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
    }

    pub(crate) fn synthetic_strip(geometry: &DraftBarGeometry) -> Vec<u8> {
        let mut strip = blank_strip(geometry, 0);
        paint_features(&mut strip, geometry, 0, &feature_art(1), 1.0);
        strip
    }

    #[test]
    fn owner_frame_geometry_matches_the_remeasured_strategy_time_boxes() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        assert_eq!(
            geometry.strip_rect,
            Rect {
                x: 209,
                y: 0,
                width: 1504,
                height: 125
            }
        );
        // The strip carries the colour bar (y 0-5, 5d) and our lane labels (y 104-123, 5e).
        assert!(geometry.strip_rect.y <= crate::draft_roster::COLOUR_Y);
        assert!(
            crate::draft_roster::LABEL_Y + crate::draft_roster::LABEL_HEIGHT as i32
                <= geometry.strip_rect.y + geometry.strip_rect.height as i32
        );
        assert_eq!(
            geometry.slot_rects[0],
            Rect {
                x: 209,
                y: 6,
                width: 119,
                height: 68
            }
        );
        assert_eq!(geometry.slot_rects[4].x, 705);
        // Regression, live test on 8d9f8c3: Dire started at 1088, 10 px left of the cards.
        assert_eq!(geometry.slot_rects[5].x, 1098);
        assert_eq!(geometry.slot_rects[9].x, 1594);
        let strip_right = geometry.strip_rect.x + geometry.strip_rect.width as i32;
        assert!(geometry
            .slot_rects
            .iter()
            .all(|slot| slot.x + slot.width as i32 <= strip_right));
    }

    #[test]
    fn unsupported_resolution_reports_the_observed_output() {
        assert!(draft_bar_geometry(1919, 1080, 100)
            .unwrap_err()
            .reason
            .contains("1919x1080"));
        assert!(draft_bar_geometry(1920, 1072, 100)
            .unwrap_err()
            .reason
            .contains("1920x1072"));
    }

    #[test]
    fn unsupported_scale_reports_the_observed_percent() {
        assert!(draft_bar_geometry(1920, 1080, 125)
            .unwrap_err()
            .reason
            .contains("125%"));
    }

    #[test]
    fn matcher_returns_only_hero_ids_above_both_conservative_thresholds() {
        let matcher = synthetic_matcher();
        let features = matcher.references[0].features.clone();
        let result = matcher.classify(&features, TemplateSet::Defaults);
        assert_eq!(result.reason, MatchReason::Identified);
        assert_eq!(
            result.hero_id.as_deref(),
            Some(b"npc_dota_hero_synthetic_one".as_slice())
        );
        assert!(result.confidence >= MIN_MATCH_CONFIDENCE);
    }

    #[test]
    fn low_margin_and_low_score_stay_unknown_whatever_the_other_threshold_says() {
        // Two near-identical references: a perfect score with almost no margin stays unknown.
        let art = feature_art(1);
        let mut twin = art.clone();
        twin[0] = twin[0].wrapping_add(3);
        let mut matcher = DraftBarMatcher::empty();
        matcher.references = vec![
            ReferenceTemplate {
                hero_id: b"npc_dota_hero_synthetic_one".to_vec(),
                features: art.clone(),
            },
            ReferenceTemplate {
                hero_id: b"npc_dota_hero_synthetic_twin".to_vec(),
                features: twin,
            },
        ];
        let result = matcher.classify(&art, TemplateSet::Defaults);
        assert!(result.confidence >= MIN_MATCH_CONFIDENCE);
        assert!(result.margin < MIN_MATCH_MARGIN);
        assert_eq!(result.hero_id, None);
        assert_eq!(result.reason, MatchReason::LowConfidence);

        // A wide margin never rescues a score under the floor (F2 was not approved).
        let matcher = synthetic_matcher();
        let other = feature_art(3);
        let mut rescued_below_floor = false;
        let mut saw_wide_margin_below_floor = false;
        for step in 0..=20_u32 {
            let blended: Vec<u8> = art
                .iter()
                .zip(&other)
                .map(|(a, b)| ((u32::from(*a) * (20 - step) + u32::from(*b) * step) / 20) as u8)
                .collect();
            let result = matcher.classify(&blended, TemplateSet::Defaults);
            if result.hero_id.is_some() {
                assert!(result.confidence >= MIN_MATCH_CONFIDENCE);
                assert!(result.margin >= MIN_MATCH_MARGIN);
            }
            if result.confidence < MIN_MATCH_CONFIDENCE && result.margin >= MIN_MATCH_MARGIN {
                saw_wide_margin_below_floor = true;
                rescued_below_floor |= result.hero_id.is_some();
            }
        }
        assert!(saw_wide_margin_below_floor, "the sweep covers the case");
        assert!(!rescued_below_floor);
    }

    #[test]
    fn box_filter_matches_the_same_art_across_source_sizes_better_than_point_sampling() {
        // Fine detail aliases differently under point sampling at two source sizes; area averages
        // agree. References are large landscape art, live slots are 119x68.
        let art = |u: f32, v: f32| -> u8 {
            let tau = std::f32::consts::TAU;
            let value = 128.0
                + 45.0 * (tau * 2.0 * u).sin()
                + 35.0 * (tau * 1.5 * v).cos()
                + 30.0 * (tau * 41.0 * u).sin() * (tau * 23.0 * v).cos();
            value.clamp(0.0, 255.0) as u8
        };
        let sample_at = |width: usize, height: usize| {
            move |x: usize, y: usize| {
                art(
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                )
            }
        };
        let point = |width: usize, height: usize| {
            let rows = card_rows(height);
            let sample = sample_at(width, height);
            let mut output = vec![0; FEATURE_WIDTH * FEATURE_HEIGHT];
            for y in 0..FEATURE_HEIGHT {
                for x in 0..FEATURE_WIDTH {
                    output[y * FEATURE_WIDTH + x] = sample(
                        resample_coordinate(x, FEATURE_WIDTH, width).unwrap(),
                        resample_coordinate(y, FEATURE_HEIGHT, rows).unwrap(),
                    );
                }
            }
            output
        };
        let boxed = |width: usize, height: usize| {
            box_features(width, card_rows(height), sample_at(width, height)).unwrap()
        };
        let box_score = tile_similarity(&boxed(256, 144), &boxed(119, 68)).unwrap();
        let point_score = tile_similarity(&point(256, 144), &point(119, 68)).unwrap();
        assert!(
            box_score > point_score,
            "box {box_score} vs point {point_score}"
        );
        assert!(box_score >= MIN_MATCH_CONFIDENCE, "box {box_score}");

        // A uniform source stays uniform and every cell reads at least one source pixel.
        assert!(box_features(119, 39, |_, _| 77)
            .unwrap()
            .iter()
            .all(|value| *value == 77));
        assert!(box_features(5, 3, |x, y| (x * 40 + y * 10) as u8).is_some());
        assert_eq!(box_features(0, 3, |_, _| 0), None);
    }

    fn strip_with(geometry: &DraftBarGeometry, slot0: Option<&[u8]>) -> Vec<u8> {
        let mut strip = blank_strip(geometry, 0);
        if let Some(features) = slot0 {
            paint_features(&mut strip, geometry, 0, features, 1.0);
        }
        strip
    }

    fn identify(matcher: &mut DraftBarMatcher, geometry: &DraftBarGeometry, strip: &[u8]) {
        matcher.identify_strip(
            strip,
            geometry.strip_rect.width,
            geometry.strip_rect.height,
            geometry.strip_rect.width * 4,
            geometry,
        );
    }

    #[test]
    fn a_slot_holds_its_hero_until_another_hero_is_accepted() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut matcher = synthetic_matcher();
        let slot0 = |matcher: &DraftBarMatcher| matcher.deck_view(true).slots[0].clone();

        identify(
            &mut matcher,
            &geometry,
            &strip_with(&geometry, Some(&feature_art(1))),
        );
        assert_eq!(
            slot0(&matcher).hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );

        // The portrait re-renders into something unreadable: the hero stands, logged as held.
        let mut unreadable = feature_art(1);
        for (index, value) in unreadable.iter_mut().enumerate() {
            *value = if index % 3 == 0 { 230 } else { 20 };
        }
        identify(
            &mut matcher,
            &geometry,
            &strip_with(&geometry, Some(&unreadable)),
        );
        assert_eq!(
            slot0(&matcher).hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(slot0(&matcher).reason, MatchReason::Identified);
        assert_eq!(matcher.slot_diagnostics()[0].2, "held");
        identify(&mut matcher, &geometry, &strip_with(&geometry, None));
        assert_eq!(
            slot0(&matcher).hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );

        // Another hero accepted for the slot replaces it (a swap), and is then held in turn.
        identify(
            &mut matcher,
            &geometry,
            &strip_with(&geometry, Some(&feature_art(2))),
        );
        assert_eq!(
            slot0(&matcher).hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_two")
        );
        assert_eq!(matcher.slot_diagnostics()[0].2, "identified");
        identify(&mut matcher, &geometry, &strip_with(&geometry, None));
        assert_eq!(
            slot0(&matcher).hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_two")
        );

        // Slots never identified stay unknown; nothing is guessed for them.
        assert!(matcher.deck_view(true).slots[1..]
            .iter()
            .all(|slot| slot.hero_id.is_none()));
        assert_eq!(matcher.slot_diagnostics()[1].2, "empty");
    }

    #[test]
    fn held_heroes_survive_withdrawals_in_the_draft_and_clear_when_the_draft_ends() {
        let start = Instant::now();
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let hero = |memory: &DraftBarMemory| {
            memory.matcher.as_ref().unwrap().deck_view(true).slots[0]
                .hero_id
                .clone()
        };
        let mut memory = DraftBarMemory::default();
        memory.observe(Some(4), false, true);
        memory.install_references(synthetic_matcher());
        memory.accept(
            &strip_with(&geometry, Some(&feature_art(1))),
            &geometry,
            start,
        );
        assert_eq!(
            hero(&memory).as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );

        // A short withdrawal inside the draft (visibility unconfirmed) keeps the hero.
        memory.withdraw(Some("draft_window_visibility_unconfirmed".to_owned()));
        memory.observe(Some(4), false, true);
        memory.accept(&strip_with(&geometry, None), &geometry, start);
        assert_eq!(
            hero(&memory).as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(memory.log_summary().2, 1);

        // The draft phase ends: the held hero goes, as the live reading did before.
        memory.observe(Some(4), false, false);
        assert_eq!(hero(&memory), None);
        assert_eq!(memory.log_summary().2, 0);
        memory.observe(Some(4), false, true);
        memory.accept(&strip_with(&geometry, None), &geometry, start);
        assert_eq!(hero(&memory), None);

        // A new session drops everything, as before.
        memory.accept(
            &strip_with(&geometry, Some(&feature_art(1))),
            &geometry,
            start,
        );
        memory.observe(Some(5), false, true);
        assert!(memory.matcher.is_none());
    }

    #[test]
    fn synthetic_ten_slot_composite_identifies_and_keeps_unknowns_unknown() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut strip = blank_strip(&geometry, 0);
        let first = feature_art(1);
        paint_features(&mut strip, &geometry, 0, &first, 1.0);
        let mut matcher = synthetic_matcher();
        let diagnostics = matcher.identify_strip(
            &strip,
            geometry.strip_rect.width,
            geometry.strip_rect.height,
            geometry.strip_rect.width * 4,
            &geometry,
        );
        assert_eq!(diagnostics.changed_slots, 10);
        let view = matcher.deck_view(true);
        assert_eq!(
            view.slots[0].hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(view.slots[0].reason, MatchReason::Identified);
        assert_eq!(view.slots[1].hero_id, None);
        assert_eq!(view.slots[1].reason, MatchReason::EmptySlot);
    }

    #[test]
    fn unchanged_slots_are_not_rematched_and_changed_pixels_are() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut strip = blank_strip(&geometry, 0);
        let first = feature_art(1);
        paint_features(&mut strip, &geometry, 0, &first, 1.0);
        let mut matcher = synthetic_matcher();
        assert_eq!(
            matcher
                .identify_strip(
                    &strip,
                    geometry.strip_rect.width,
                    geometry.strip_rect.height,
                    geometry.strip_rect.width * 4,
                    &geometry,
                )
                .changed_slots,
            10
        );
        assert_eq!(
            matcher
                .identify_strip(
                    &strip,
                    geometry.strip_rect.width,
                    geometry.strip_rect.height,
                    geometry.strip_rect.width * 4,
                    &geometry,
                )
                .changed_slots,
            0
        );
        let offset = ((geometry.slot_rects[0].y - geometry.strip_rect.y) as usize)
            * geometry.strip_rect.width as usize
            * 4
            + (geometry.slot_rects[0].x - geometry.strip_rect.x) as usize * 4;
        strip[offset] ^= 0xff;
        assert_eq!(
            matcher
                .identify_strip(
                    &strip,
                    geometry.strip_rect.width,
                    geometry.strip_rect.height,
                    geometry.strip_rect.width * 4,
                    &geometry,
                )
                .changed_slots,
            1
        );
    }

    #[test]
    fn blank_medal_heavy_overlay_and_low_contrast_do_not_produce_a_guess() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut matcher = synthetic_matcher();
        let blank = vec![96; FEATURE_WIDTH * FEATURE_HEIGHT];
        assert_eq!(
            matcher.classify(&blank, TemplateSet::Defaults).hero_id,
            None
        );

        let medal_placeholder = synthetic_medal_placeholder();
        assert_eq!(
            matcher
                .classify(&medal_placeholder, TemplateSet::Defaults)
                .hero_id,
            None
        );

        let mut heavily_covered = feature_art(1);
        for y in 0..FEATURE_HEIGHT * 2 / 3 {
            for x in 0..FEATURE_WIDTH {
                heavily_covered[y * FEATURE_WIDTH + x] = if y % 2 == 0 { 220 } else { 30 };
            }
        }
        assert_eq!(
            matcher
                .classify(&heavily_covered, TemplateSet::Defaults)
                .hero_id,
            None
        );

        let mut low_contrast_strip = blank_strip(&geometry, 0);
        let low_contrast = feature_art(1)
            .iter()
            .map(|value| (96_i16 + i16::from(*value % 3) - 1) as u8)
            .collect::<Vec<_>>();
        paint_features(&mut low_contrast_strip, &geometry, 0, &low_contrast, 1.0);
        let result = matcher.identify_strip(
            &low_contrast_strip,
            geometry.strip_rect.width,
            geometry.strip_rect.height,
            geometry.strip_rect.width * 4,
            &geometry,
        );
        assert_eq!(matcher.deck_view(true).slots[0].hero_id, None);
        assert_eq!(
            matcher.deck_view(true).slots[0].reason,
            MatchReason::LowContrast
        );
        assert!(result.changed_slots > 0);
    }

    #[test]
    fn normalized_tiles_tolerate_dimmed_locked_portraits() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut strip = blank_strip(&geometry, 0);
        let first = feature_art(1)
            .into_iter()
            .map(|value| (f32::from(value) * 0.45 + 12.0).round() as u8)
            .collect::<Vec<_>>();
        paint_features(&mut strip, &geometry, 0, &first, 1.0);
        let mut matcher = synthetic_matcher();
        matcher.identify_strip(
            &strip,
            geometry.strip_rect.width,
            geometry.strip_rect.height,
            geometry.strip_rect.width * 4,
            &geometry,
        );
        assert_eq!(
            matcher.deck_view(true).slots[0].reason,
            MatchReason::Identified
        );
    }

    #[test]
    fn covered_top_row_still_leaves_eight_matching_tiles() {
        let matcher = synthetic_matcher();
        let mut covered = feature_art(1);
        for (i, value) in covered[..FEATURE_WIDTH * (FEATURE_HEIGHT / TILE_ROWS)]
            .iter_mut()
            .enumerate()
        {
            *value = if i % 3 == 0 { 225 } else { 16 };
        }
        assert_eq!(
            matcher.classify(&covered, TemplateSet::Defaults).reason,
            MatchReason::Identified
        );
    }

    #[test]
    fn session_transition_and_match_end_clear_references_and_cached_hero_ids() {
        let mut matcher = synthetic_matcher();
        assert_eq!(matcher.reference_count(), 2);
        assert!(!should_clear_session(Some(7), Some(7), false));
        if should_clear_session(Some(7), Some(8), false) {
            matcher.clear();
        }
        assert_eq!(matcher.reference_count(), 0);
        assert_eq!(matcher.deck_view(false).slots[0].hero_id, None);

        let mut matcher = synthetic_matcher();
        if should_clear_session(Some(8), Some(8), true) {
            matcher.clear();
        }
        assert_eq!(matcher.reference_count(), 0);
    }

    #[test]
    fn deck_and_diagnostic_serialization_are_closed_to_private_raw_fields() {
        let matcher = synthetic_matcher();
        let deck = serde_json::to_value(matcher.deck_view(true)).unwrap();
        assert_eq!(
            deck.as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["active", "slots"]
        );
        let slot = deck["slots"][0].as_object().unwrap();
        assert_eq!(
            slot.keys().map(String::as_str).collect::<Vec<_>>(),
            ["confidence", "hero_id", "reason", "slot", "team"]
        );
        assert!(!deck.to_string().contains("player_name"));
        assert!(!deck.to_string().contains("rank"));
        assert!(!deck.to_string().contains("pixels"));

        let diagnostics = serde_json::to_value(DraftBarDiagnostics {
            changed_slots: 2,
            identified_slots: 1,
            unknown_slots: 9,
            confidence_bins: [2, 1, 0, 0, 0],
            cycle_ms: 0.75,
        })
        .unwrap();
        assert_eq!(
            diagnostics,
            serde_json::json!({
                "changed_slots": 2, "identified_slots": 1, "unknown_slots": 9,
                "confidence_bins": [2, 1, 0, 0, 0], "cycle_ms": 0.75
            })
        );
    }

    /// DEC-DRAFT-BAR revision 2: the roster rides in the control-window packet while active, stays
    /// within the deck's 16 KiB metadata cap, carries no player name, and is cleared with the
    /// session.
    #[test]
    fn packet_carries_the_match_roster_and_clears_it_with_the_session() {
        let start = Instant::now();
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let strip = synthetic_strip(&geometry);
        let mut memory = DraftBarMemory::default();
        memory.observe(Some(4), false, true);
        memory.install_references(synthetic_matcher());
        memory.set_own(
            Some(crate::hero_stats::counters::Side::Radiant),
            Some("npc_dota_hero_synthetic_one".to_owned()),
        );
        memory.accept(&strip, &geometry, start);
        assert_eq!(memory.roster().own_slot.value, Some(0));
        let packet = memory.packet(Some(4), start, true).unwrap();
        let json_len = u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize;
        assert!(json_len <= 16 * 1024, "metadata {json_len} bytes");
        let view: serde_json::Value = serde_json::from_slice(&packet[4..4 + json_len]).unwrap();
        let roster = &view["roster"];
        assert_eq!(roster["slots"].as_array().unwrap().len(), SLOT_COUNT);
        assert_eq!(roster["own_slot"]["value"], 0);
        assert_eq!(
            roster["slots"][0]["hero"]["value"],
            "npc_dota_hero_synthetic_one"
        );
        assert_eq!(
            roster["slots"][0]["player_name"]["value"],
            serde_json::Value::Null
        );
        assert_eq!(roster["slots"][0]["player_name"]["reason"], "not_built");
        // A short withdrawal keeps the roster; a new session clears it.
        memory.withdraw(Some("no_game_window".to_owned()));
        assert_eq!(memory.roster().counts().heroes, 1);
        let inactive = memory.packet(Some(5), start, true).unwrap();
        let inactive_len = u32::from_le_bytes(inactive[..4].try_into().unwrap()) as usize;
        let inactive_view: serde_json::Value =
            serde_json::from_slice(&inactive[4..4 + inactive_len]).unwrap();
        assert!(
            inactive_view["roster"].is_null(),
            "no roster outside the admitted session"
        );
        memory.observe(Some(5), false, true);
        assert_eq!(
            memory.roster().counts(),
            crate::draft_roster::RosterCounts::default()
        );
        memory.observe(None, true, false);
        assert_eq!(memory.roster().counts().heroes, 0);
    }

    #[test]
    fn recorder_lineups_return_only_complete_unique_hero_ids_by_ally_and_enemy_side() {
        let mut memory = DraftBarMemory::default();
        for (index, slot) in memory.roster.slots.iter_mut().enumerate() {
            slot.hero.value = Some(format!("npc_dota_hero_test_{index}"));
        }

        let (allies, enemies) =
            memory.recorder_lineups(Some(crate::hero_stats::counters::Side::Radiant));
        assert_eq!(
            allies,
            Some(
                (0..5)
                    .map(|index| format!("npc_dota_hero_test_{index}"))
                    .collect()
            )
        );
        assert_eq!(
            enemies,
            Some(
                (5..10)
                    .map(|index| format!("npc_dota_hero_test_{index}"))
                    .collect()
            )
        );

        memory.roster.slots[8].hero.value = None;
        let (allies, enemies) =
            memory.recorder_lineups(Some(crate::hero_stats::counters::Side::Radiant));
        assert_eq!(
            allies,
            Some(
                (0..5)
                    .map(|index| format!("npc_dota_hero_test_{index}"))
                    .collect()
            )
        );
        assert_eq!(enemies, None);
        assert!(!format!("{allies:?}{enemies:?}").contains("player_name"));
    }

    /// Owner 2026-12-11: a hero held in two or more of the ten slots, across teams, makes both
    /// lineups unknown; the roster memory keeps the hero.
    #[test]
    fn recorder_lineups_treat_a_hero_held_on_both_teams_as_unknown() {
        let mut memory = DraftBarMemory::default();
        for (index, slot) in memory.roster.slots.iter_mut().enumerate() {
            slot.hero.value = Some(format!("npc_dota_hero_test_{index}"));
        }
        memory.roster.slots[6].hero.value = Some("npc_dota_hero_test_2".to_owned());
        let (allies, enemies) =
            memory.recorder_lineups(Some(crate::hero_stats::counters::Side::Radiant));
        assert_eq!(allies, None);
        assert_eq!(enemies, None);
        assert_eq!(
            memory.roster.slots[2].hero.value.as_deref(),
            Some("npc_dota_hero_test_2")
        );
    }

    /// Owner 2026-12-11: a team-showcase frame is kept for the strip display but is not scored
    /// and does not change held heroes or the roster, even when it shows another known hero in
    /// the slot box. Evidence class: synthetic.
    #[test]
    fn showcase_frame_is_display_only_and_never_replaces_a_held_hero() {
        let start = Instant::now();
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut memory = DraftBarMemory::default();
        memory.observe(Some(4), false, true);
        memory.install_references(synthetic_matcher());
        let changes = memory.accept(&synthetic_strip(&geometry), &geometry, start);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].slot, 0);
        assert_eq!(changes[0].old_hero_id, None);
        assert_eq!(changes[0].new_hero_id, "npc_dota_hero_synthetic_one");
        assert!(changes[0].confidence >= MIN_MATCH_CONFIDENCE);
        assert!(changes[0].margin >= MIN_MATCH_MARGIN);

        // The showcase box shows art that confidently matches another hero.
        let mut showcase = blank_strip(&geometry, 0);
        paint_features(&mut showcase, &geometry, 0, &feature_art(2), 1.0);
        memory.accept_display_only(&showcase, start);
        assert_eq!(
            memory.roster().slots[0].hero.value.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        let view = memory.matcher.as_ref().unwrap().deck_view(true);
        assert_eq!(
            view.slots[0].hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        let (has_frame, detail, identified) = memory.log_summary();
        assert!(has_frame, "the showcase frame is kept for display");
        assert_eq!(detail, None);
        assert_eq!(identified, 1);

        // The same frame on a strip screen would replace the hero: the gate is what protects it.
        let changes = memory.accept(&showcase, &geometry, start);
        assert_eq!(changes.len(), 1);
        assert_eq!(
            changes[0].old_hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(changes[0].new_hero_id, "npc_dota_hero_synthetic_two");
        // An unchanged hero is not reported again.
        assert!(memory.accept(&showcase, &geometry, start).is_empty());
    }

    #[test]
    fn private_packet_withholds_pixels_and_ids_on_stale_fence_and_clears_at_lifecycle_edges() {
        let start = Instant::now();
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let strip = synthetic_strip(&geometry);
        let mut memory = DraftBarMemory::default();
        let assert_packet = |memory: &DraftBarMemory, epoch, now, enabled, expect_frame| {
            let packet = memory.packet(epoch, now, enabled).unwrap();
            let json_len = u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize;
            let (metadata, pixels) = packet[4..].split_at(json_len);
            let view: serde_json::Value = serde_json::from_slice(metadata).unwrap();
            assert_eq!(view["has_frame"], expect_frame);
            if expect_frame {
                assert_eq!(view["slots"][0]["hero_id"], "npc_dota_hero_synthetic_one");
                assert!(pixels == strip.as_slice());
            } else {
                assert!(view["slots"][0]["hero_id"].is_null());
                assert!(pixels.is_empty());
            }
        };
        memory.observe(Some(4), false, true);
        assert!(memory.needs_references());
        memory.install_references(synthetic_matcher());
        memory.accept(&strip, &geometry, start);
        assert_packet(&memory, Some(4), start, true, true);
        assert_packet(&memory, Some(5), start, true, false);
        assert_packet(&memory, Some(4), start, false, false);
        assert_packet(
            &memory,
            Some(4),
            start + Duration::from_secs(2),
            true,
            false,
        );
        memory.observe(Some(4), false, false);
        assert!(memory.pixels.is_empty());
        memory.observe(Some(4), false, true);
        assert!(!memory.needs_references());
        assert_packet(&memory, Some(4), start, true, false);
        memory.accept(&strip, &geometry, start);
        memory.observe(Some(5), false, true);
        assert!(memory.needs_references() && memory.pixels.is_empty());
        assert_packet(&memory, Some(5), start, true, false);
        memory.install_references(synthetic_matcher());
        memory.accept(&strip, &geometry, start);
        memory.observe(Some(5), true, false);
        assert!(memory.matcher.is_none() && memory.pixels.is_empty());
        assert_packet(&memory, Some(5), start, true, false);
    }

    #[test]
    fn hero_ids_are_discovered_from_a_bounded_roster_without_names() {
        let roster = br#"
            "npc_dota_hero_axe" { "Model" "npc_dota_hero_axe" }
            "npc_dota_hero_lion" { "Model" "npc_dota_hero_lion" }
            #base "npc_heroes/npc_dota_hero_mirana.txt"
            #base "npc_heroes/npc_dota_hero_bad-id.txt"
            // #base "npc_heroes/npc_dota_hero_ignored.txt"
        "#;
        assert_eq!(
            parse_hero_ids(roster),
            [
                "npc_dota_hero_axe",
                "npc_dota_hero_lion",
                "npc_dota_hero_mirana"
            ]
        );
        assert!(parse_hero_ids(&vec![b'a'; MAX_ROSTER_BYTES + 1]).is_empty());
    }

    #[test]
    fn scaled_ycocg_converts_back_to_rgb() {
        // RGB (200, 100, 50): Y 112.5, Co 75, Cg -12.5, stored at scale 1 (blue < 8).
        let mut pixel = [203_u8, 116, 0, 113];
        ycocg_to_rgb(&mut pixel);
        for (got, want) in pixel[..3].iter().zip([200_u8, 100, 50]) {
            assert!(got.abs_diff(want) <= 2, "{pixel:?}");
        }
        assert_eq!(pixel[3], 255);
        // Scale 2 (blue 8..15) stores chroma doubled: RGB (140, 120, 100) is Y 120, Co 20, Cg 0.
        let mut scaled = [128 + 40, 128, 8, 120];
        ycocg_to_rgb(&mut scaled);
        assert_eq!(&scaled[..3], &[140, 120, 100]);
    }

    /// Regression, live test on 8d9f8c3 (0/10 identified): the landscape portraits are DXT5
    /// with "Image YCoCg Conversion" and were matched as raw YCoCg channels.
    #[test]
    fn ycocg_marker_is_read_from_metadata_and_skips_embedded_png() {
        fn resource(marker: bool, png: bool) -> Vec<u8> {
            let mut bytes = vec![0_u8; 64];
            bytes[..4].copy_from_slice(&64_u32.to_le_bytes());
            if marker {
                bytes[20..30].copy_from_slice(b"YCoCg Conv");
            }
            if png {
                bytes.extend_from_slice(PNG_SIGNATURE);
            }
            bytes.extend_from_slice(&[0x0f, 0x18, 0x82, 0x94]);
            bytes
        }
        assert!(stored_as_ycocg(&resource(true, false)));
        assert!(
            !stored_as_ycocg(&resource(true, true)),
            "embedded PNG is already RGB"
        );
        assert!(!stored_as_ycocg(&resource(false, false)));
        let mut payload_only = resource(false, false);
        payload_only.extend_from_slice(b"YCoCg Conv");
        assert!(
            !stored_as_ycocg(&payload_only),
            "marker in pixel data does not count"
        );
        assert!(!stored_as_ycocg(&[1, 2]));
    }

    /// The rank banner, medal and info icon cover the lower part of each live card and are not
    /// in the reference art, so they must not change the features.
    #[test]
    fn features_ignore_the_rank_banner_below_the_card_top() {
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let strip = synthetic_strip(&geometry);
        let mut bannered = strip.clone();
        let slot = geometry.slot_rects[0];
        let stride = geometry.strip_rect.width as usize * 4;
        let local_y = (slot.y - geometry.strip_rect.y) as usize;
        let banner_from = local_y + card_rows(slot.height as usize);
        for y in banner_from..local_y + slot.height as usize {
            for x in 0..slot.width as usize {
                let at = y * stride + (slot.x - geometry.strip_rect.x) as usize * 4 + x * 4;
                bannered[at..at + 3].copy_from_slice(&[180, 140, 120]);
            }
        }
        let local = Rect {
            x: slot.x - geometry.strip_rect.x,
            y: slot.y - geometry.strip_rect.y,
            ..slot
        };
        let frame = |pixels: &[u8]| {
            BgraFrame {
                pixels,
                width: geometry.strip_rect.width,
                height: geometry.strip_rect.height,
                stride: geometry.strip_rect.width * 4,
            }
            .features(local)
            .unwrap()
        };
        assert_eq!(frame(&strip), frame(&bannered));
        assert_eq!(card_rows(68), 39);
    }

    /// Local-only (not run by default): score the owner's STRATEGY_TIME frames with the shipped
    /// geometry against references built from the installed game. `KOHBOR_5B_TOPS` lists raw
    /// 1920x130 BGRA top bands separated by `;`. They show player names and stay outside the repo.
    #[test]
    #[ignore]
    fn owner_frames_score_per_slot() {
        let Ok(paths) = std::env::var("KOHBOR_5B_TOPS") else {
            return;
        };
        let game = crate::intake::locate_game().expect("game located");
        let vpk = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")).expect("vpk");
        let (mut matcher, report) = DraftBarMatcher::from_vpk_with_report(&vpk);
        eprintln!("PROBE report={report:?}");
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        for (index, path) in paths.split(';').enumerate() {
            let band = std::fs::read(path).unwrap();
            let strip_rect = geometry.strip_rect;
            let mut strip =
                Vec::with_capacity(strip_rect.width as usize * strip_rect.height as usize * 4);
            for y in strip_rect.y as usize..(strip_rect.y as u32 + strip_rect.height) as usize {
                let start = (y * 1920 + strip_rect.x as usize) * 4;
                strip.extend_from_slice(&band[start..start + strip_rect.width as usize * 4]);
            }
            let frame = BgraFrame {
                pixels: &strip,
                width: strip_rect.width,
                height: strip_rect.height,
                stride: strip_rect.width * 4,
            };
            for (slot, rect) in geometry.slot_rects.iter().enumerate() {
                let local = Rect {
                    x: rect.x - strip_rect.x,
                    y: rect.y - strip_rect.y,
                    ..*rect
                };
                let features = frame.features(local).unwrap();
                let mut scored: Vec<(f32, String)> = matcher
                    .references
                    .iter()
                    .filter_map(|r| {
                        tile_similarity(&r.features, &features).map(|s| {
                            (
                                s,
                                String::from_utf8_lossy(&r.hero_id)
                                    .trim_start_matches("npc_dota_hero_")
                                    .to_owned(),
                            )
                        })
                    })
                    .collect();
                scored.sort_by(|a, b| b.0.total_cmp(&a.0));
                eprintln!(
                    "PROBE top frame={index} slot={slot} contrast={:.1} best={:.3}:{} second={:.3}:{} margin={:.3}",
                    grayscale_contrast(&features),
                    scored[0].0,
                    scored[0].1,
                    scored[1].0,
                    scored[1].1,
                    scored[0].0 - scored[1].0
                );
            }
            matcher.identify_strip(
                &strip,
                strip_rect.width,
                strip_rect.height,
                strip_rect.width * 4,
                &geometry,
            );
            let view = matcher.deck_view(true);
            for slot in &view.slots {
                eprintln!(
                    "PROBE frame={index} slot={} score={:.3} reason={:?} hero={:?}",
                    slot.slot, slot.confidence, slot.reason, slot.hero_id
                );
            }
            if let Ok(owns) = std::env::var("KOHBOR_5B_OWN") {
                let own = owns
                    .split(',')
                    .nth(index)
                    .map(|hero| format!("npc_dota_hero_{hero}"));
                let mut roster = crate::draft_roster::SlotRoster::default();
                roster.set_own(Some(crate::hero_stats::counters::Side::Dire), own, 1);
                let view = matcher.deck_view(true);
                let readings: Vec<crate::draft_roster::HeroReading<'_>> = view
                    .slots
                    .iter()
                    .map(|slot| crate::draft_roster::HeroReading {
                        hero_id: slot.hero_id.as_deref(),
                        confidence: slot.confidence,
                        margin: 0.0,
                        reason: reason_code(slot.reason),
                    })
                    .collect();
                roster.observe_strip(
                    &crate::draft_roster::StripPixels {
                        pixels: &strip,
                        width: strip_rect.width,
                        height: strip_rect.height,
                    },
                    &geometry,
                    &readings,
                    &matcher.lane_icons,
                    1,
                );
                for profile in &roster.slots {
                    eprintln!(
                        "PROBE roster frame={index} slot={} colour={:?} ({:.2}, {:?}) lane={:?} ({:.2}, {:?})",
                        profile.slot,
                        profile.player_colour.value.map(|c| c.name),
                        profile.player_colour.confidence,
                        profile.player_colour.reason,
                        profile.lane_role.value,
                        profile.lane_role.confidence,
                        profile.lane_role.reason
                    );
                }
                eprintln!(
                    "PROBE roster frame={index} own_slot={:?} reason={:?} counts={:?}",
                    roster.own_slot.value,
                    roster.own_slot.reason,
                    roster.counts()
                );
            }
            matcher.clear_slots();
            matcher.clear_held();
        }
    }

    include!("draft_bar_hero_ident_probe.inc");

    /// Local-only: dump decoded VPK images listed in `KOHBOR_VPK_DUMP_PATHS` (`;`-separated)
    /// into `KOHBOR_5B_DUMP` as raw RGBA named with their size.
    #[test]
    #[ignore]
    fn dump_vpk_images() {
        let (Ok(paths), Ok(dir)) = (
            std::env::var("KOHBOR_VPK_DUMP_PATHS"),
            std::env::var("KOHBOR_5B_DUMP"),
        ) else {
            return;
        };
        let game = crate::intake::locate_game().expect("game located");
        let vpk = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")).expect("vpk");
        for path in paths.split(';') {
            let raw = vpk.read(&vpk.find(path).expect(path)).unwrap();
            let image = decode_reference(&raw).unwrap();
            let name = path.rsplit('/').next().unwrap().replace(".vtex_c", "");
            std::fs::write(
                format!("{dir}/{name}-{}x{}.rgba", image.width, image.height),
                &image.rgba,
            )
            .unwrap();
            eprintln!(
                "PROBE dumped {name} {}x{} ycocg={}",
                image.width,
                image.height,
                stored_as_ycocg(&raw)
            );
        }
    }
    // -----------------------------------------------------------------------------------------
    // Alternate portrait templates (scoreboard only)
    // -----------------------------------------------------------------------------------------

    fn template(hero: &str, features: Vec<u8>) -> ReferenceTemplate {
        ReferenceTemplate {
            hero_id: hero.as_bytes().to_vec(),
            features,
        }
    }

    fn blend(base: &[u8], other: &[u8], other_percent: u32) -> Vec<u8> {
        base.iter()
            .zip(other)
            .map(|(a, b)| {
                ((u32::from(*a) * (100 - other_percent) + u32::from(*b) * other_percent) / 100)
                    as u8
            })
            .collect()
    }

    /// A frame holding one scoreboard-sized portrait box (86x52) painted with `seed`'s art.
    fn portrait_frame(seed: u32) -> (Vec<u8>, u32, u32, Rect) {
        let (width, height) = (100_u32, 64_u32);
        let rect = Rect {
            x: 6,
            y: 6,
            width: 86,
            height: 52,
        };
        let mut pixels = vec![0_u8; width as usize * height as usize * 4];
        paint_reference_art(&mut pixels, width as usize * 4, rect, seed);
        (pixels, width, height, rect)
    }

    #[test]
    fn alternate_file_names_key_to_their_roster_hero_only() {
        let roster: HashSet<&str> = [
            "npc_dota_hero_vengefulspirit",
            "npc_dota_hero_shadow",
            "npc_dota_hero_shadow_shaman",
            "npc_dota_hero_lone_druid",
        ]
        .into_iter()
        .collect();
        let key = |name: &str| alternate_hero_id(name, &roster);
        assert_eq!(
            key("npc_dota_hero_vengefulspirit_alt1_png.vtex_c").as_deref(),
            Some("npc_dota_hero_vengefulspirit")
        );
        assert_eq!(
            key("NPC_DOTA_HERO_VENGEFULSPIRIT_ALT_png.vtex_c").as_deref(),
            Some("npc_dota_hero_vengefulspirit")
        );
        assert_eq!(
            key("npc_dota_hero_shadow_shaman_persona1_png.vtex_c").as_deref(),
            Some("npc_dota_hero_shadow_shaman"),
            "longest roster prefix wins"
        );
        assert_eq!(
            key("npc_dota_hero_lone_druid_carnival_png.vtex_c").as_deref(),
            Some("npc_dota_hero_lone_druid")
        );
        // Defaults, units, unknown tags and other folders' files are not alternates.
        assert_eq!(key("npc_dota_hero_vengefulspirit_png.vtex_c"), None);
        assert_eq!(key("npc_dota_hero_shadow_shaman_png.vtex_c"), None);
        assert_eq!(key("npc_dota_hero_lone_druid_spirit_bear_png.vtex_c"), None);
        assert_eq!(key("npc_dota_hero_vengefulspirit_persona_png.vtex_c"), None);
        assert_eq!(key("npc_dota_hero_unknown_alt1_png.vtex_c"), None);
        assert_eq!(key("npc_dota_roshan_png.vtex_c"), None);
        assert_eq!(key("npc_dota_hero_vengefulspirit_alt1.png"), None);
    }

    #[test]
    fn alternates_are_counted_per_hero_and_absent_or_broken_ones_add_nothing() {
        let mut matcher = DraftBarMatcher::empty();
        let mut report = ReferenceReport::default();
        matcher.add_references(
            vec![
                "npc_dota_hero_bex".to_owned(),
                "npc_dota_hero_lion".to_owned(),
            ],
            &mut report,
            |_| ReferenceSource::Bytes(tiny_dxt1_vtex()),
        );
        // No alternate files installed: no extra template, no failure.
        matcher.add_alternates(Vec::<(String, u8)>::new(), &mut report, |_| {
            ReferenceSource::Missing
        });
        assert_eq!(
            (
                report.built,
                report.alternates_added,
                report.heroes_with_alternates
            ),
            (2, 0, 0)
        );
        assert_eq!(report.templates(), 2);
        assert_eq!(report.failure, None);

        let alternates = vec![
            ("npc_dota_hero_lion".to_owned(), 1_u8),
            ("npc_dota_hero_lion".to_owned(), 2),
            ("npc_dota_hero_bex".to_owned(), 3),
            ("npc_dota_hero_bex".to_owned(), 4),
        ];
        let mut matcher = DraftBarMatcher::empty();
        let mut report = ReferenceReport::default();
        matcher.add_references(
            vec![
                "npc_dota_hero_bex".to_owned(),
                "npc_dota_hero_lion".to_owned(),
            ],
            &mut report,
            |_| ReferenceSource::Bytes(tiny_dxt1_vtex()),
        );
        matcher.add_alternates(alternates, &mut report, |handle| match handle {
            3 => ReferenceSource::Unreadable,
            4 => ReferenceSource::Bytes(b"not a texture".to_vec()),
            _ => ReferenceSource::Bytes(tiny_dxt1_vtex()),
        });
        assert_eq!(matcher.reference_count(), 2);
        assert_eq!(matcher.alternate_count(), 2);
        assert_eq!(
            (
                report.built,
                report.alternates_added,
                report.heroes_with_alternates,
                report.templates()
            ),
            (2, 2, 1, 4)
        );
        assert_eq!(
            report.decode_failed, 0,
            "alternate failures never count as defaults"
        );
        matcher.clear();
        assert_eq!(matcher.alternate_count(), 0);
    }

    /// (1) The scoreboard shows the cosmetic art: the default does not match, the alternate does,
    /// and the hero is accepted under the unchanged thresholds. The draft path never uses it.
    #[test]
    fn scoreboard_accepts_a_hero_through_its_alternate_portrait() {
        let mut matcher = DraftBarMatcher::empty();
        matcher.references = vec![
            template("npc_dota_hero_a", feature_art(10)),
            template("npc_dota_hero_b", feature_art(20)),
        ];
        matcher.alternates = vec![template("npc_dota_hero_a", feature_art(11))];
        let (pixels, width, height, rect) = portrait_frame(11);

        let reading = matcher
            .classify_frame_box(&pixels, width, height, width * 4, rect)
            .unwrap();
        assert_eq!(reading.hero_id.as_deref(), Some("npc_dota_hero_a"));
        assert_eq!(reading.reason, MatchReason::Identified);
        assert!(reading.confidence >= MIN_MATCH_CONFIDENCE);
        assert!(reading.margin >= MIN_MATCH_MARGIN);

        // Same box without the alternate: abstains, as before this change.
        let frame = BgraFrame {
            pixels: &pixels,
            width,
            height,
            stride: width * 4,
        };
        let draft = matcher.classify_with_shift_search(&frame, rect).unwrap();
        assert_eq!(draft.hero_id, None);
        assert!(draft.confidence < MIN_MATCH_CONFIDENCE);
    }

    /// (2) Two templates of the same hero never reduce each other's margin: the runner-up is the
    /// best template of another hero.
    #[test]
    fn scoreboard_margin_ignores_templates_of_the_same_hero() {
        let art = feature_art(40);
        let mut matcher = DraftBarMatcher::empty();
        matcher.references = vec![
            template("npc_dota_hero_a", art.clone()),
            template("npc_dota_hero_b", feature_art(41)),
        ];
        matcher.alternates = vec![
            template("npc_dota_hero_a", art.clone()),
            template("npc_dota_hero_a", blend(&art, &feature_art(42), 5)),
        ];
        let result = matcher.classify(&art, TemplateSet::WithAlternates);
        assert_eq!(result.reason, MatchReason::Identified);
        assert_eq!(
            result.hero_id.as_deref(),
            Some(b"npc_dota_hero_a".as_slice())
        );
        assert!(result.confidence > 0.99);
        assert!(
            result.margin > 0.5,
            "margin is against hero b: {}",
            result.margin
        );
        // The same scores counted over all templates would give a zero margin.
        let duplicates = matcher
            .references
            .iter()
            .chain(&matcher.alternates)
            .filter(|template| template.hero_id == b"npc_dota_hero_a")
            .filter_map(|template| tile_similarity(&template.features, &art))
            .filter(|score| *score > 0.99)
            .count();
        assert!(duplicates >= 2);
    }

    /// (3) With no alternates, the scoreboard rule equals the default rule on every input, and
    /// draft-bar results are unchanged for the existing fixtures whether or not alternates exist.
    #[test]
    fn without_alternates_scoreboard_and_draft_results_are_unchanged() {
        let matcher = synthetic_matcher();
        let first = feature_art(1);
        let second = feature_art(2);
        let mut inputs = vec![first.clone(), second.clone(), feature_art(3)];
        for step in 0..=20_u32 {
            inputs.push(blend(&first, &feature_art(3), step * 5));
            inputs.push(blend(&first, &second, step * 5));
        }
        inputs.push(vec![0; FEATURE_WIDTH * FEATURE_HEIGHT]);
        inputs.push(vec![120; FEATURE_WIDTH * FEATURE_HEIGHT]);
        inputs.push(synthetic_medal_placeholder());
        for features in &inputs {
            let default = matcher.classify(features, TemplateSet::Defaults);
            let scoreboard = matcher.classify(features, TemplateSet::WithAlternates);
            assert_eq!(default.hero_id, scoreboard.hero_id);
            assert_eq!(default.reason, scoreboard.reason);
            assert_eq!(
                default.confidence.to_bits(),
                scoreboard.confidence.to_bits()
            );
            assert_eq!(default.margin.to_bits(), scoreboard.margin.to_bits());
        }

        // Draft bar: identical deck and diagnostics with and without alternates installed, even
        // when a slot shows exactly an alternate's art (the draft path never scores it).
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let mut strip = blank_strip(&geometry, 0);
        paint_features(&mut strip, &geometry, 0, &first, 1.0);
        paint_features(&mut strip, &geometry, 1, &second, 1.0);
        paint_features(&mut strip, &geometry, 2, &feature_art(3), 1.0);
        paint_features(&mut strip, &geometry, 3, &blend(&first, &second, 40), 1.0);
        paint_features(&mut strip, &geometry, 4, &first, 0.45);
        paint_features(
            &mut strip,
            &geometry,
            6,
            &synthetic_medal_placeholder(),
            1.0,
        );
        let mut plain = synthetic_matcher();
        let mut with_alternates = synthetic_matcher();
        with_alternates.alternates = vec![
            template("npc_dota_hero_synthetic_one", feature_art(3)),
            template("npc_dota_hero_synthetic_two", first.clone()),
        ];
        identify(&mut plain, &geometry, &strip);
        identify(&mut with_alternates, &geometry, &strip);
        assert_eq!(
            serde_json::to_value(plain.deck_view(true)).unwrap(),
            serde_json::to_value(with_alternates.deck_view(true)).unwrap()
        );
        assert_eq!(plain.slot_diagnostics(), with_alternates.slot_diagnostics());
        assert_eq!(plain.deck_view(true).slots[2].hero_id, None);
        assert_eq!(
            plain.deck_view(true).slots[0].hero_id.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
    }

    /// (4) A lookalike: the box resembles one hero's alternate and another hero's default about
    /// equally. The cross-hero margin still holds, so the reader abstains.
    #[test]
    fn scoreboard_lookalike_of_another_heros_alternate_still_abstains() {
        let shown = feature_art(30);
        let mut matcher = DraftBarMatcher::empty();
        matcher.references = vec![
            template("npc_dota_hero_a", feature_art(50)),
            template("npc_dota_hero_b", blend(&shown, &feature_art(32), 30)),
        ];
        matcher.alternates = vec![template(
            "npc_dota_hero_a",
            blend(&shown, &feature_art(31), 30),
        )];
        let result = matcher.classify(&shown, TemplateSet::WithAlternates);
        assert!(
            result.confidence >= MIN_MATCH_CONFIDENCE,
            "both lookalikes score high: {}",
            result.confidence
        );
        assert!(result.margin < MIN_MATCH_MARGIN, "margin {}", result.margin);
        assert_eq!(result.hero_id, None);
        assert_eq!(result.reason, MatchReason::LowConfidence);

        // Unrelated art (no template of the shown hero) abstains with alternates present.
        let unrelated = matcher.classify(&feature_art(60), TemplateSet::WithAlternates);
        assert_eq!(unrelated.hero_id, None);
    }
    /// Local-only: build references from the installed game and print counts and build time
    /// (no hero names, no paths). Reads the VPK read-only; nothing is written.
    #[test]
    #[ignore]
    fn installed_alternate_templates_report() {
        let Ok(game) = crate::intake::locate_game() else {
            eprintln!("ALT game not found");
            return;
        };
        let vpk = Vpk::open(game.join("game/dota/pak01_dir.vpk")).expect("vpk");
        let started = Instant::now();
        let listed = vpk
            .list_dir(HERO_IMAGE_DIR, "vtex_c")
            .map_or(0, |e| e.len());
        let list_ms = started.elapsed().as_millis();
        let roster_bytes = vpk
            .read(&vpk.find(ROSTER_PATH).expect("roster"))
            .expect("roster");
        let heroes = parse_hero_ids(&roster_bytes);
        let roster: HashSet<&str> = heroes.iter().map(String::as_str).collect();
        let candidates: Vec<_> = vpk
            .list_dir(HERO_IMAGE_DIR, "vtex_c")
            .unwrap()
            .into_iter()
            .filter_map(|entry| {
                let name = entry.path().rsplit('/').next()?.to_owned();
                Some((alternate_hero_id(&name, &roster)?, entry))
            })
            .collect();
        let started = Instant::now();
        let mut read_failed = 0;
        let mut decode_failed = 0;
        for (_, entry) in &candidates {
            match vpk.read(entry) {
                Err(_) => read_failed += 1,
                Ok(bytes) => {
                    if decode_reference(&bytes)
                        .and_then(|i| rgba_features(&i))
                        .is_none()
                    {
                        decode_failed += 1;
                    }
                }
            }
        }
        eprintln!(
            "ALT candidates={} read_failed={read_failed} decode_failed={decode_failed} alt_decode_ms={}",
            candidates.len(),
            started.elapsed().as_millis()
        );
        let started = Instant::now();
        let (matcher, report) = DraftBarMatcher::from_vpk_with_report(&vpk);
        eprintln!(
            "ALT listed={listed} list_ms={list_ms} build_ms={} built={} alternates_added={} heroes_with_alternates={} templates={} feature_bytes={}",
            started.elapsed().as_millis(),
            report.built,
            report.alternates_added,
            report.heroes_with_alternates,
            report.templates(),
            (matcher.reference_count() + matcher.alternate_count()) * FEATURE_WIDTH * FEATURE_HEIGHT
        );
    }
}
