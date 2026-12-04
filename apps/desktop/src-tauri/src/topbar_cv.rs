//! In-game top-bar reader core (DEC-TOPBAR-CV / VISION-TOPBAR-001; owner decisions of
//! 2026-11-22, 2026-11-23 and 2026-12-01, the last approving the respawn number read, option B).
//!
//! Pure logic only: no I/O, no network, no disk, no logging, no clock reads. The capture host
//! (not wired in this slice) crops the top band from the frame the minimap path already acquired,
//! passes it here with the provenance it owns (frame generation, session epoch, observation time,
//! GSI game clock) and writes the resulting snapshot into the host `SlotRoster`.
//!
//! What is read per slot:
//! - `life_state`: alive / dead / unknown from the portrait's weighted saturation against the
//!   slot's own recent alive baseline, N consecutive recomputations, a structural check, and the
//!   timer strip under the portrait (dead needs both a desaturated portrait and the strip).
//! - `respawn_s`: the on-screen countdown of a dead slot, read with digit templates that are
//!   built at runtime (never shipped game art) and admitted only when plausible against the
//!   previous read of the same death. Never computed from a respawn formula.
//!
//! Unknown is a real state and is never alive. A value is never carried forward as current.

use crate::draft_bar::{Unsupported, OUTPUT_HEIGHT, OUTPUT_WIDTH, SCALE_PERCENT, SLOT_COUNT};
use kohbor_capture::Rect;
use serde::Serialize;

// ---------------------------------------------------------------------------------------------
// (a) Measured live geometry.
//
// Evidence: desk measurement (System.Drawing pixel reads, not a native capture) of the owner's
// 1920x1080 frames in F:\kohbor-coord\runs\topbar-20261122\ (outside the repository): five Steam
// screenshots from 2026-10-16..19 (pre-7.42; 184707, 144110, 144117, 144123, 153246) and ten
// frames of the OBS recording of 2026-11-21 on patch 7.42 (t00030..t02100). The bar sat at the
// same pixels in all of them. Source: 2026-11-22-topbar-spec-proposal.md, sections "In-game
// top-bar geometry from the owner's Steam frames (measured)" and "7.42 confirmation". The timer
// centre per group (left start+35, right start+23) and the digit rows were re-measured by this
// slice on the same frames (dead slots 144110 L4 "18", t00090 L1 "31", t00600 R2 "50",
// t01500 R3 "3"). Valid for that patch and HUD setting only; a patch that moves the bar needs a
// new measurement.
// ---------------------------------------------------------------------------------------------

/// The band handed to this module: output pixels x 540..1380, y 0..64 (both groups, centre
/// block, timer strips). The capture host crops exactly this rectangle.
pub(crate) const BAND_X: i32 = 540;
pub(crate) const BAND_Y: i32 = 0;
pub(crate) const BAND_WIDTH: u32 = 840;
pub(crate) const BAND_HEIGHT: u32 = 64;
/// Slot pitch 62 px; left group starts 545 + 62k, right group 1069 + 62k (mirror about x 960).
const SLOT_PITCH: i32 = 62;
const LEFT_X0: i32 = 545;
const RIGHT_X0: i32 = 1069;
/// Life-state sampling box inside the portrait: x start+4 .. start+53, y 6 .. 29. It avoids the
/// player colour bar (y 0-3), the facet icon (lower outer corner, y 24-36) and the dot corner.
const PORTRAIT_X: i32 = 4;
const PORTRAIT_Y: i32 = 6;
const PORTRAIT_WIDTH: u32 = 50;
const PORTRAIT_HEIGHT: u32 = 24;
/// Player colour bar (y 0-3, saturated, stays coloured on a dead slot); rows 1-2 are sampled.
const COLOUR_BAR_Y: i32 = 1;
const COLOUR_BAR_HEIGHT: u32 = 2;
/// Timer strip under a dead portrait: a dark box about y 40-60 with white digits at y 47-58,
/// centred at start+35 in the left group and start+23 in the right group.
const LEFT_TIMER_CENTRE: i32 = 35;
const RIGHT_TIMER_CENTRE: i32 = 23;
const TIMER_HALF_WIDTH: i32 = 20;
const TIMER_Y: i32 = 44;
const TIMER_HEIGHT: u32 = 16;
/// Digit rows inside the strip (output y 47..=58).
const DIGIT_Y: i32 = 47;
pub(crate) const GLYPH_HEIGHT: usize = 12;
/// Glyph cell width; the widest observed digit is 8 px.
pub(crate) const GLYPH_WIDTH: usize = 9;

// ---------------------------------------------------------------------------------------------
// (b) Life-state thresholds, fixed before any accuracy run and never tuned after a failure.
//
// Feature: mean weighted saturation over the portrait box, defined as HSV saturation weighted by
// value, i.e. (max - min) / 255 per pixel. The proposal does not define "weighted saturation" and
// its absolute numbers (dead 0.039-0.082, dead with flame 0.111, alive >= 0.141) could not be
// reproduced exactly by this slice with any of five candidate definitions; this definition gave
// the same ordering and was chosen (see the slice report). The proposal's finding that holds for
// it too: dead-with-flame and pale-alive are too close for one global threshold, so the decision
// is per slot, as a ratio to the slot's own alive baseline.
// ---------------------------------------------------------------------------------------------

/// [P] Dead needs saturation <= 0.65 x the slot's alive baseline (re-measured dead ratios on the
/// owner frames: 0.10-0.55).
pub(crate) const DEAD_MAX_RATIO: f32 = 0.65;
/// [P] Alive needs saturation >= 0.75 x the baseline (re-measured alive ratios: 0.80-1.02).
/// Between the two is unknown.
pub(crate) const ALIVE_MIN_RATIO: f32 = 0.75;
/// [P] Before a slot has a baseline it can only become alive with saturation >= 0.12, above
/// every dead value seen (proposal: dead with flame 0.111 in its units; 0.087 in this feature).
/// Pale heroes below it stay unknown until the owner decides otherwise.
pub(crate) const BOOTSTRAP_ALIVE_MIN_SATURATION: f32 = 0.12;
/// [P] N consecutive real recomputations that agree before alive or dead is published.
pub(crate) const HYSTERESIS_FRAMES: u8 = 3;
/// Alive samples kept for the per-slot baseline (median).
const BASELINE_SAMPLES: usize = 9;
/// [P] Structural checks: the colour bar must be present and the portrait must not be a flat or
/// clipped fill (a covering panel, an unloaded slot).
pub(crate) const MIN_COLOUR_BAR_SATURATION: f32 = 0.25;
pub(crate) const MIN_PORTRAIT_LUMA_SD: f32 = 0.05;
pub(crate) const PORTRAIT_LUMA_RANGE: (f32, f32) = (0.06, 0.94);
/// Timer strip present: white pixels (min channel >= 170, spread <= 50) in the digit rows, some
/// in the lower digit rows 54-58, and none in rows 44-45 (lane-role labels and other text start
/// higher). HP/mana bars are saturated and never count as white.
const WHITE_MIN_CHANNEL: u8 = 170;
const WHITE_MAX_SPREAD: u8 = 50;
const MIN_STRIP_WHITE: usize = 15;
const MIN_STRIP_LOWER_WHITE: usize = 4;
const STRIP_LOWER_Y: i32 = 54;

// ---------------------------------------------------------------------------------------------
// Cheap change detection (owner-approved addition 2026-11-23, design note; measure, not tune).
// ---------------------------------------------------------------------------------------------

/// [P] Per-channel mean change (0..255) that counts as a change of the slot's pixels.
pub(crate) const SIGNATURE_EPSILON: f32 = 2.0;
/// [P] Every slot is recomputed at least this often even when its pixels look unchanged.
pub(crate) const FORCED_RECOMPUTE_MS: u64 = 1_000;

// ---------------------------------------------------------------------------------------------
// (c) Respawn number (option B).
// ---------------------------------------------------------------------------------------------

/// Luma (0..255) above which a column belongs to a digit glyph.
const GLYPH_LUMA: f32 = 140.0;
const MAX_DIGITS: usize = 3;
/// [P] Template match: best correlation and margin over the second-best digit.
pub(crate) const MIN_DIGIT_SCORE: f32 = 0.80;
pub(crate) const MIN_DIGIT_MARGIN: f32 = 0.08;
/// [P] A read above this is rejected as implausible.
pub(crate) const MAX_RESPAWN_S: u32 = 300;
/// [P] Plausibility: the previous read of the same death is at most 10 s of game clock old and
/// the new read equals previous - elapsed game seconds within 1 s (display rounding). A paused
/// game clock does not advance, so the read must hold.
pub(crate) const PLAUSIBILITY_MAX_GAP_S: i32 = 10;
pub(crate) const PLAUSIBILITY_TOLERANCE_S: i32 = 1;
/// [P] A derived countdown from the last admitted read is offered for at most 5 s of game clock
/// (the 5000 ms coverage rule of VISION-002), and only while the slot is observed dead.
pub(crate) const DERIVED_MAX_GAP_S: i32 = 5;

// ---------------------------------------------------------------------------------------------
// (e) GSI death cross-check.
// ---------------------------------------------------------------------------------------------

/// [P] Seconds of game clock within which a top-bar transition and a GSI death agree.
pub(crate) const DEATH_MATCH_WINDOW_S: i32 = 3;

// ---------------------------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotGeometry {
    /// Output x of the slot's first column.
    pub(crate) start_x: i32,
    pub(crate) portrait: Rect,
    pub(crate) colour_bar: Rect,
    pub(crate) timer: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TopbarGeometry {
    /// The band the host crops and passes as [`TopbarFrame`].
    pub(crate) band: Rect,
    /// Roster order: Radiant 0-4 (left group), Dire 5-9 (right group). Radiant left / Dire right
    /// is the expected game layout, confirmed only on the owner frames.
    pub(crate) slots: [SlotGeometry; SLOT_COUNT],
}

/// The measured geometry for the only supported output: 1920x1080 at 100 % (96 DPI).
pub(crate) fn topbar_geometry(
    output_width: u32,
    output_height: u32,
    scale_percent: u32,
) -> Result<TopbarGeometry, Unsupported> {
    if output_width != OUTPUT_WIDTH || output_height != OUTPUT_HEIGHT {
        return Err(Unsupported {
            reason: format!(
                "in-game top bar supports {OUTPUT_WIDTH}x{OUTPUT_HEIGHT} only; observed {output_width}x{output_height}"
            ),
        });
    }
    if scale_percent != SCALE_PERCENT {
        return Err(Unsupported {
            reason: format!(
                "in-game top bar supports {SCALE_PERCENT}% scale (96 DPI) only; observed {scale_percent}%"
            ),
        });
    }
    let band = Rect {
        x: BAND_X,
        y: BAND_Y,
        width: BAND_WIDTH,
        height: BAND_HEIGHT,
    };
    let slots: [SlotGeometry; SLOT_COUNT] = std::array::from_fn(|slot| {
        let (start_x, centre) = if slot < 5 {
            (LEFT_X0 + SLOT_PITCH * slot as i32, LEFT_TIMER_CENTRE)
        } else {
            (
                RIGHT_X0 + SLOT_PITCH * (slot - 5) as i32,
                RIGHT_TIMER_CENTRE,
            )
        };
        SlotGeometry {
            start_x,
            portrait: Rect {
                x: start_x + PORTRAIT_X,
                y: PORTRAIT_Y,
                width: PORTRAIT_WIDTH,
                height: PORTRAIT_HEIGHT,
            },
            colour_bar: Rect {
                x: start_x + PORTRAIT_X,
                y: COLOUR_BAR_Y,
                width: PORTRAIT_WIDTH,
                height: COLOUR_BAR_HEIGHT,
            },
            timer: Rect {
                x: start_x + centre - TIMER_HALF_WIDTH,
                y: TIMER_Y,
                width: (2 * TIMER_HALF_WIDTH + 1) as u32,
                height: TIMER_HEIGHT,
            },
        }
    });
    let inside = |rect: &Rect| {
        rect.x >= band.x
            && rect.y >= band.y
            && rect.x + rect.width as i32 <= band.x + band.width as i32
            && rect.y + rect.height as i32 <= band.y + band.height as i32
    };
    if !slots
        .iter()
        .all(|slot| inside(&slot.portrait) && inside(&slot.colour_bar) && inside(&slot.timer))
        || band.x as u32 + band.width > output_width
        || band.y as u32 + band.height > output_height
    {
        return Err(Unsupported {
            reason: "measured top-bar geometry falls outside the observed output".to_owned(),
        });
    }
    Ok(TopbarGeometry { band, slots })
}

// ---------------------------------------------------------------------------------------------
// Frame access
// ---------------------------------------------------------------------------------------------

/// A borrowed BGRA crop of exactly [`TopbarGeometry::band`].
pub(crate) struct TopbarFrame<'a> {
    pub(crate) pixels: &'a [u8],
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: u32,
}

impl TopbarFrame<'_> {
    /// RGB at output coordinates, or `None` outside the band.
    fn rgb(&self, band: &Rect, x: i32, y: i32) -> Option<[u8; 3]> {
        let (lx, ly) = (x - band.x, y - band.y);
        if lx < 0 || ly < 0 || lx as u32 >= self.width || ly as u32 >= self.height {
            return None;
        }
        let at = ly as usize * self.stride as usize + lx as usize * 4;
        let pixel = self.pixels.get(at..at + 4)?;
        Some([pixel[2], pixel[1], pixel[0]])
    }

    fn shape_ok(&self, band: &Rect) -> bool {
        self.width == band.width
            && self.height == band.height
            && self.stride >= self.width * 4
            && self.pixels.len()
                >= self.stride as usize * (self.height as usize - 1) + self.width as usize * 4
    }
}

fn weighted_saturation(rgb: [u8; 3]) -> f32 {
    let max = rgb.iter().copied().max().unwrap_or(0);
    let min = rgb.iter().copied().min().unwrap_or(0);
    f32::from(max - min) / 255.0
}

fn luma(rgb: [u8; 3]) -> f32 {
    0.299 * f32::from(rgb[0]) + 0.587 * f32::from(rgb[1]) + 0.114 * f32::from(rgb[2])
}

fn is_white(rgb: [u8; 3]) -> bool {
    let max = rgb.iter().copied().max().unwrap_or(0);
    let min = rgb.iter().copied().min().unwrap_or(0);
    min >= WHITE_MIN_CHANNEL && max - min <= WHITE_MAX_SPREAD
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SlotFeatures {
    saturation: f32,
    luma_mean: f32,
    luma_sd: f32,
    colour_bar_saturation: f32,
    strip_present: bool,
    /// Mean B, G, R of the portrait box then of the timer box (0..255).
    signature: [f32; 6],
}

fn slot_features(
    frame: &TopbarFrame<'_>,
    band: &Rect,
    slot: &SlotGeometry,
) -> Option<SlotFeatures> {
    let mut saturation = 0.0;
    let mut lumas = Vec::with_capacity((PORTRAIT_WIDTH * PORTRAIT_HEIGHT) as usize);
    let mut signature = [0.0_f32; 6];
    let rect = slot.portrait;
    for y in rect.y..rect.y + rect.height as i32 {
        for x in rect.x..rect.x + rect.width as i32 {
            let rgb = frame.rgb(band, x, y)?;
            saturation += weighted_saturation(rgb);
            lumas.push(luma(rgb) / 255.0);
            signature[0] += f32::from(rgb[2]);
            signature[1] += f32::from(rgb[1]);
            signature[2] += f32::from(rgb[0]);
        }
    }
    let n = lumas.len() as f32;
    saturation /= n;
    for value in &mut signature[..3] {
        *value /= n;
    }
    let luma_mean = lumas.iter().sum::<f32>() / n;
    let luma_sd = (lumas.iter().map(|v| (v - luma_mean).powi(2)).sum::<f32>() / n).sqrt();

    let bar = slot.colour_bar;
    let mut colour_bar_saturation = 0.0;
    for y in bar.y..bar.y + bar.height as i32 {
        for x in bar.x..bar.x + bar.width as i32 {
            colour_bar_saturation += weighted_saturation(frame.rgb(band, x, y)?);
        }
    }
    colour_bar_saturation /= (bar.width * bar.height) as f32;

    let timer = slot.timer;
    let (mut white, mut lower, mut above) = (0_usize, 0_usize, 0_usize);
    let mut timer_count = 0.0;
    for y in timer.y..timer.y + timer.height as i32 {
        for x in timer.x..timer.x + timer.width as i32 {
            let rgb = frame.rgb(band, x, y)?;
            signature[3] += f32::from(rgb[2]);
            signature[4] += f32::from(rgb[1]);
            signature[5] += f32::from(rgb[0]);
            timer_count += 1.0;
            if !is_white(rgb) {
                continue;
            }
            if y < DIGIT_Y - 1 {
                above += 1;
            } else if y < DIGIT_Y + GLYPH_HEIGHT as i32 {
                white += 1;
                if y >= STRIP_LOWER_Y {
                    lower += 1;
                }
            }
        }
    }
    for value in &mut signature[3..] {
        *value /= timer_count;
    }
    Some(SlotFeatures {
        saturation,
        luma_mean,
        luma_sd,
        colour_bar_saturation,
        strip_present: above == 0 && white >= MIN_STRIP_WHITE && lower >= MIN_STRIP_LOWER_WHITE,
        signature,
    })
}

// ---------------------------------------------------------------------------------------------
// Outputs
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LifeState {
    Alive,
    Dead,
}

/// Observed = read from a frame that passed the checks; derived = computed from an observation
/// (here only the countdown between respawn reads). Every consumer gets the class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ValueClass {
    Observed,
    Derived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RespawnValue {
    pub(crate) seconds: u32,
    pub(crate) class: ValueClass,
}

/// Per-slot result of one top-bar observation. `None` values are unknown with a reason.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SlotObservation {
    pub(crate) life_state: Option<LifeState>,
    pub(crate) life_reason: Option<&'static str>,
    pub(crate) life_confidence: f32,
    /// Game clock when the published life state began (cross-check use only).
    pub(crate) life_since_game_s: Option<i32>,
    /// Latest game clock at which this slot was published alive in this session.
    pub(crate) last_alive_game_s: Option<i32>,
    pub(crate) respawn: Option<RespawnValue>,
    pub(crate) respawn_reason: Option<&'static str>,
    pub(crate) respawn_confidence: f32,
    /// False when the change gate found the slot's pixels unchanged and kept the previous result.
    pub(crate) recomputed: bool,
}

impl SlotObservation {
    fn unknown(reason: &'static str) -> Self {
        Self {
            life_state: None,
            life_reason: Some(reason),
            life_confidence: 0.0,
            life_since_game_s: None,
            last_alive_game_s: None,
            respawn: None,
            respawn_reason: Some(reason),
            respawn_confidence: 0.0,
            recomputed: true,
        }
    }
}

/// One observation of all ten slots with its provenance.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TopbarSnapshot {
    pub(crate) session_epoch: u64,
    pub(crate) frame_generation: u64,
    pub(crate) observed_at_ms: u64,
    pub(crate) game_clock_s: Option<i32>,
    pub(crate) slots: [SlotObservation; SLOT_COUNT],
    /// Slots actually recomputed this frame (cost reporting; counts only).
    pub(crate) recomputed: usize,
}

/// Per-frame inputs the host owns. Gating (Live phase, fresh GSI, setting on, capture admitted)
/// is the host's job; it calls [`TopbarReader::observe`] only when every gate holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TopbarInput {
    pub(crate) session_epoch: u64,
    pub(crate) frame_generation: u64,
    pub(crate) observed_at_ms: u64,
    /// Admitted GSI `map.clock_time`; `None` when unknown (respawn reads are then unknown).
    pub(crate) game_clock_s: Option<i32>,
    /// Slots covered by our own overlay/orb, a game panel, a banner or a tooltip.
    pub(crate) occluded: [bool; SLOT_COUNT],
    /// Force a full recompute (output change, occlusion change, recalibration).
    pub(crate) force_recompute: bool,
}

// ---------------------------------------------------------------------------------------------
// Digit templates (built at runtime, never shipped)
// ---------------------------------------------------------------------------------------------

/// Where a template came from. Game art is never shipped or committed: templates come from the
/// user's own frames (labelled by the caller, e.g. the own hero's GSI respawn seconds while the
/// own slot shows its timer) or from the user's installed game font files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TemplateSource {
    UserFrames,
    GameFontFiles,
    #[cfg(test)]
    Synthetic,
}

#[derive(Clone, Debug, Default)]
struct DigitTemplate {
    sum: Vec<f32>,
    samples: u32,
}

/// In-memory digit templates, one averaged 9x12 luma cell (0..1) per digit.
#[derive(Clone, Debug, Default)]
pub(crate) struct DigitTemplates {
    digits: [Option<DigitTemplate>; 10],
    source: Option<TemplateSource>,
}

impl DigitTemplates {
    /// Add one glyph cell (row-major, `GLYPH_WIDTH x GLYPH_HEIGHT`, 0..1) for `digit`.
    pub(crate) fn insert(
        &mut self,
        digit: u8,
        cell: &[f32],
        source: TemplateSource,
    ) -> Result<(), &'static str> {
        if digit > 9 {
            return Err("not_a_digit");
        }
        if cell.len() != GLYPH_WIDTH * GLYPH_HEIGHT {
            return Err("cell_shape");
        }
        let template = self.digits[digit as usize].get_or_insert_with(|| DigitTemplate {
            sum: vec![0.0; GLYPH_WIDTH * GLYPH_HEIGHT],
            samples: 0,
        });
        for (sum, value) in template.sum.iter_mut().zip(cell) {
            *sum += value;
        }
        template.samples += 1;
        self.source = Some(source);
        Ok(())
    }

    /// Learn the glyphs of one slot's timer from a frame whose number is known (`label`).
    pub(crate) fn learn(
        &mut self,
        frame: &TopbarFrame<'_>,
        geometry: &TopbarGeometry,
        slot: usize,
        label: u32,
        source: TemplateSource,
    ) -> Result<(), &'static str> {
        let geometry_slot = geometry.slots.get(slot).ok_or("no_slot")?;
        let glyphs = segment_glyphs(frame, &geometry.band, geometry_slot)?;
        let digits: Vec<u8> = label.to_string().bytes().map(|b| b - b'0').collect();
        if digits.len() != glyphs.len() {
            return Err("glyph_count_mismatch");
        }
        for (digit, glyph) in digits.into_iter().zip(glyphs) {
            self.insert(digit, &glyph.cell(0), source)?;
        }
        Ok(())
    }

    /// Every digit 0-9 has a template; reads are refused until then.
    pub(crate) fn is_complete(&self) -> bool {
        self.digits.iter().all(Option::is_some)
    }

    pub(crate) fn source(&self) -> Option<TemplateSource> {
        self.source
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    fn cell(&self, digit: usize) -> Option<Vec<f32>> {
        let template = self.digits[digit].as_ref()?;
        let n = template.samples.max(1) as f32;
        Some(template.sum.iter().map(|v| v / n).collect())
    }
}

/// One segmented glyph: the slot's digit-row luma grid and the glyph's centre column in it.
struct Glyph {
    grid: std::rc::Rc<Vec<f32>>,
    grid_width: usize,
    centre: usize,
}

impl Glyph {
    /// The 9x12 cell centred on the glyph, shifted by `shift` columns (0 outside the grid).
    fn cell(&self, shift: i32) -> Vec<f32> {
        let half = (GLYPH_WIDTH / 2) as i32;
        let mut cell = Vec::with_capacity(GLYPH_WIDTH * GLYPH_HEIGHT);
        for row in 0..GLYPH_HEIGHT {
            for col in 0..GLYPH_WIDTH as i32 {
                let x = self.centre as i32 + shift - half + col;
                cell.push(if x < 0 || x as usize >= self.grid_width {
                    0.0
                } else {
                    self.grid[row * self.grid_width + x as usize]
                });
            }
        }
        cell
    }
}

fn segment_glyphs(
    frame: &TopbarFrame<'_>,
    band: &Rect,
    slot: &SlotGeometry,
) -> Result<Vec<Glyph>, &'static str> {
    let timer = slot.timer;
    let width = timer.width as usize;
    let mut grid = vec![0.0_f32; width * GLYPH_HEIGHT];
    let mut bright = vec![false; width];
    for row in 0..GLYPH_HEIGHT {
        for col in 0..width {
            let rgb = frame
                .rgb(band, timer.x + col as i32, DIGIT_Y + row as i32)
                .ok_or("outside_band")?;
            let value = luma(rgb);
            grid[row * width + col] = value / 255.0;
            if value >= GLYPH_LUMA {
                bright[col] = true;
            }
        }
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut col = 0;
    while col < width {
        if !bright[col] {
            col += 1;
            continue;
        }
        let start = col;
        while col < width && bright[col] {
            col += 1;
        }
        runs.push((start, col - 1));
    }
    // A lone bright column is noise, not a glyph.
    runs.retain(|(start, end)| end > start);
    if runs.is_empty() {
        return Err("no_digits");
    }
    if runs.len() > MAX_DIGITS {
        return Err("too_many_glyphs");
    }
    if runs
        .iter()
        .any(|(start, end)| end - start + 1 > GLYPH_WIDTH)
    {
        return Err("glyph_too_wide");
    }
    if runs.first().is_some_and(|run| run.0 == 0)
        || runs.last().is_some_and(|run| run.1 == width - 1)
    {
        return Err("glyph_cut_off");
    }
    let grid = std::rc::Rc::new(grid);
    Ok(runs
        .into_iter()
        .map(|(start, end)| Glyph {
            grid: grid.clone(),
            grid_width: width,
            centre: (start + end) / 2,
        })
        .collect())
}

fn correlation(left: &[f32], right: &[f32]) -> f32 {
    let n = left.len() as f32;
    let (ml, mr) = (left.iter().sum::<f32>() / n, right.iter().sum::<f32>() / n);
    let (mut cov, mut vl, mut vr) = (0.0, 0.0, 0.0);
    for (a, b) in left.iter().zip(right) {
        cov += (a - ml) * (b - mr);
        vl += (a - ml).powi(2);
        vr += (b - mr).powi(2);
    }
    if vl <= f32::EPSILON || vr <= f32::EPSILON {
        return 0.0;
    }
    cov / (vl * vr).sqrt()
}

/// Read a slot's countdown with the templates: (seconds, confidence) or an unknown reason.
fn read_number(
    frame: &TopbarFrame<'_>,
    band: &Rect,
    slot: &SlotGeometry,
    templates: &DigitTemplates,
) -> Result<(u32, f32), &'static str> {
    if !templates.is_complete() {
        return Err("templates_unavailable");
    }
    let cells: Vec<Vec<f32>> = (0..10).filter_map(|d| templates.cell(d)).collect();
    let glyphs = segment_glyphs(frame, band, slot)?;
    let mut value = 0_u32;
    let mut confidence = 1.0_f32;
    for glyph in &glyphs {
        let mut scores = [f32::MIN; 10];
        for shift in -1..=1 {
            let sample = glyph.cell(shift);
            for (digit, cell) in cells.iter().enumerate() {
                scores[digit] = scores[digit].max(correlation(&sample, cell));
            }
        }
        let mut ranked: Vec<(f32, usize)> = scores.iter().copied().zip(0..10).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (best, digit) = ranked[0];
        if best < MIN_DIGIT_SCORE || best - ranked[1].0 < MIN_DIGIT_MARGIN {
            return Err("low_confidence");
        }
        confidence = confidence.min(best);
        value = value * 10 + digit as u32;
    }
    if value > MAX_RESPAWN_S {
        return Err("out_of_range");
    }
    Ok((value, confidence))
}

// ---------------------------------------------------------------------------------------------
// Per-slot state
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Admitted {
    seconds: u32,
    clock: i32,
}

#[derive(Clone, Debug, Default)]
struct SlotState {
    baseline: Vec<f32>,
    pending: Option<(LifeState, u8)>,
    published: Option<LifeState>,
    since_game_s: Option<i32>,
    last_alive_game_s: Option<i32>,
    signature: Option<[f32; 6]>,
    last_recompute_ms: Option<u64>,
    occluded: bool,
    last: Option<SlotObservation>,
    /// Latest read of the current death (admitted or not) and the latest admitted read.
    candidate: Option<Admitted>,
    admitted: Option<(Admitted, f32)>,
}

impl SlotState {
    fn baseline(&self) -> Option<f32> {
        if self.baseline.is_empty() {
            return None;
        }
        let mut sorted = self.baseline.clone();
        sorted.sort_by(f32::total_cmp);
        Some(sorted[sorted.len() / 2])
    }

    fn push_baseline(&mut self, saturation: f32) {
        if self.baseline.len() == BASELINE_SAMPLES {
            self.baseline.remove(0);
        }
        self.baseline.push(saturation);
    }

    fn end_death(&mut self) {
        self.candidate = None;
        self.admitted = None;
    }

    /// Publish an unknown result: hysteresis and the respawn episode restart.
    fn publish_unknown(&mut self, reason: &'static str) -> SlotObservation {
        self.pending = None;
        self.published = None;
        self.since_game_s = None;
        self.end_death();
        let mut observation = SlotObservation::unknown(reason);
        observation.last_alive_game_s = self.last_alive_game_s;
        observation
    }
}

enum Candidate {
    Known(LifeState, f32),
    Unknown(&'static str),
}

fn classify(features: &SlotFeatures, baseline: Option<f32>) -> Candidate {
    if features.colour_bar_saturation < MIN_COLOUR_BAR_SATURATION {
        return Candidate::Unknown("colour_bar_missing");
    }
    if features.luma_sd < MIN_PORTRAIT_LUMA_SD {
        return Candidate::Unknown("flat_portrait");
    }
    if features.luma_mean < PORTRAIT_LUMA_RANGE.0 || features.luma_mean > PORTRAIT_LUMA_RANGE.1 {
        return Candidate::Unknown("portrait_out_of_range");
    }
    let Some(baseline) = baseline.filter(|b| *b > f32::EPSILON) else {
        return if !features.strip_present && features.saturation >= BOOTSTRAP_ALIVE_MIN_SATURATION {
            Candidate::Known(LifeState::Alive, 0.5)
        } else {
            Candidate::Unknown("no_baseline")
        };
    };
    let ratio = features.saturation / baseline;
    match (
        ratio <= DEAD_MAX_RATIO,
        ratio >= ALIVE_MIN_RATIO,
        features.strip_present,
    ) {
        (true, _, true) => Candidate::Known(
            LifeState::Dead,
            ((DEAD_MAX_RATIO - ratio) / DEAD_MAX_RATIO).clamp(0.0, 1.0),
        ),
        (_, true, false) => Candidate::Known(
            LifeState::Alive,
            ((ratio - ALIVE_MIN_RATIO) / (1.0 - ALIVE_MIN_RATIO)).clamp(0.0, 1.0),
        ),
        (true, _, false) => Candidate::Unknown("desaturated_without_timer"),
        (_, _, true) => Candidate::Unknown("timer_without_desaturation"),
        _ => Candidate::Unknown("between_thresholds"),
    }
}

// ---------------------------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------------------------

/// The stateful top-bar reader for one session. Holds no pixels between calls.
pub(crate) struct TopbarReader {
    geometry: TopbarGeometry,
    templates: DigitTemplates,
    epoch: Option<u64>,
    slots: [SlotState; SLOT_COUNT],
}

impl TopbarReader {
    pub(crate) fn new(geometry: TopbarGeometry) -> Self {
        Self {
            geometry,
            templates: DigitTemplates::default(),
            epoch: None,
            slots: Default::default(),
        }
    }

    pub(crate) fn geometry(&self) -> &TopbarGeometry {
        &self.geometry
    }

    pub(crate) fn templates(&self) -> &DigitTemplates {
        &self.templates
    }

    pub(crate) fn templates_mut(&mut self) -> &mut DigitTemplates {
        &mut self.templates
    }

    /// Forget all per-slot state (match end, session change, setting off). Templates are built
    /// from the user's frames or font files and are kept unless `drop_templates`.
    pub(crate) fn clear(&mut self, drop_templates: bool) {
        self.epoch = None;
        self.slots = Default::default();
        if drop_templates {
            self.templates.clear();
        }
    }

    /// Classify one band. Every slot is independent: a failure in one sets only that slot to
    /// unknown.
    pub(crate) fn observe(
        &mut self,
        frame: &TopbarFrame<'_>,
        input: &TopbarInput,
    ) -> TopbarSnapshot {
        if self.epoch != Some(input.session_epoch) {
            self.clear(false);
            self.epoch = Some(input.session_epoch);
        }
        let band = self.geometry.band;
        let shape_ok = frame.shape_ok(&band);
        let mut recomputed = 0;
        let slots: [SlotObservation; SLOT_COUNT] = std::array::from_fn(|index| {
            let geometry = self.geometry.slots[index];
            let state = &mut self.slots[index];
            if !shape_ok {
                state.last = None;
                state.signature = None;
                recomputed += 1;
                return state.publish_unknown("frame_shape");
            }
            if input.occluded[index] {
                let changed = !state.occluded;
                state.occluded = true;
                state.last = None;
                state.signature = None;
                if changed {
                    recomputed += 1;
                }
                return state.publish_unknown("occluded");
            }
            let occlusion_changed = state.occluded;
            state.occluded = false;
            let Some(features) = slot_features(frame, &band, &geometry) else {
                state.last = None;
                state.signature = None;
                recomputed += 1;
                return state.publish_unknown("outside_band");
            };
            // Change gate: unchanged pixels keep the previous result (refreshed provenance only).
            if let (Some(previous), Some(signature), Some(last_ms)) =
                (state.last, state.signature, state.last_recompute_ms)
            {
                let unchanged = signature
                    .iter()
                    .zip(features.signature)
                    .all(|(a, b)| (a - b).abs() <= SIGNATURE_EPSILON);
                if unchanged
                    && !input.force_recompute
                    && !occlusion_changed
                    && input.observed_at_ms.saturating_sub(last_ms) < FORCED_RECOMPUTE_MS
                {
                    return SlotObservation {
                        recomputed: false,
                        ..previous
                    };
                }
            }
            recomputed += 1;
            state.signature = Some(features.signature);
            state.last_recompute_ms = Some(input.observed_at_ms);
            let observation = Self::recompute(
                state,
                &features,
                frame,
                &band,
                &geometry,
                &self.templates,
                input,
            );
            state.last = Some(observation);
            observation
        });
        TopbarSnapshot {
            session_epoch: input.session_epoch,
            frame_generation: input.frame_generation,
            observed_at_ms: input.observed_at_ms,
            game_clock_s: input.game_clock_s,
            slots,
            recomputed,
        }
    }

    fn recompute(
        state: &mut SlotState,
        features: &SlotFeatures,
        frame: &TopbarFrame<'_>,
        band: &Rect,
        geometry: &SlotGeometry,
        templates: &DigitTemplates,
        input: &TopbarInput,
    ) -> SlotObservation {
        let (life, confidence) = match classify(features, state.baseline()) {
            Candidate::Unknown(reason) => return state.publish_unknown(reason),
            Candidate::Known(life, confidence) => (life, confidence),
        };
        if life == LifeState::Alive {
            state.push_baseline(features.saturation);
        }
        let count = match state.pending {
            Some((pending, count)) if pending == life => count.saturating_add(1),
            _ => 1,
        };
        state.pending = Some((life, count));
        if count < HYSTERESIS_FRAMES {
            state.published = None;
            state.since_game_s = None;
            state.end_death();
            let mut observation = SlotObservation::unknown("awaiting_agreement");
            observation.last_alive_game_s = state.last_alive_game_s;
            return observation;
        }
        if state.published != Some(life) {
            state.since_game_s = input.game_clock_s;
            state.end_death();
        }
        state.published = Some(life);
        if life == LifeState::Alive {
            state.end_death();
            if input.game_clock_s.is_some() {
                state.last_alive_game_s = input.game_clock_s;
            }
        }
        let mut observation = SlotObservation {
            life_state: Some(life),
            life_reason: None,
            life_confidence: confidence,
            life_since_game_s: state.since_game_s,
            last_alive_game_s: state.last_alive_game_s,
            respawn: None,
            respawn_reason: Some("not_dead"),
            respawn_confidence: 0.0,
            recomputed: true,
        };
        if life == LifeState::Dead {
            let (respawn, reason, confidence) =
                Self::respawn(state, frame, band, geometry, templates, input.game_clock_s);
            observation.respawn = respawn;
            observation.respawn_reason = reason;
            observation.respawn_confidence = confidence;
        }
        observation
    }

    /// Respawn read for a slot published dead this recompute.
    fn respawn(
        state: &mut SlotState,
        frame: &TopbarFrame<'_>,
        band: &Rect,
        geometry: &SlotGeometry,
        templates: &DigitTemplates,
        clock: Option<i32>,
    ) -> (Option<RespawnValue>, Option<&'static str>, f32) {
        let Some(clock) = clock else {
            state.end_death();
            return (None, Some("clock_unknown"), 0.0);
        };
        let read = read_number(frame, band, geometry, templates);
        let admitted = match read {
            Ok((value, confidence)) => {
                let previous = state.candidate;
                state.candidate = Some(Admitted {
                    seconds: value,
                    clock,
                });
                match previous {
                    Some(previous) => {
                        let elapsed = clock - previous.clock;
                        let expected = previous.seconds as i32 - elapsed;
                        if (0..=PLAUSIBILITY_MAX_GAP_S).contains(&elapsed)
                            && value <= previous.seconds
                            && (value as i32 - expected).abs() <= PLAUSIBILITY_TOLERANCE_S
                        {
                            Ok((value, confidence))
                        } else {
                            Err("implausible")
                        }
                    }
                    None => Err("awaiting_confirmation"),
                }
            }
            Err(reason) => Err(reason),
        };
        match admitted {
            Ok((seconds, confidence)) => {
                state.admitted = Some((Admitted { seconds, clock }, confidence));
                (
                    Some(RespawnValue {
                        seconds,
                        class: ValueClass::Observed,
                    }),
                    None,
                    confidence,
                )
            }
            Err(reason) => {
                // A derived countdown from the last admitted read, labelled as derived.
                if let Some((last, confidence)) = state.admitted {
                    let elapsed = clock - last.clock;
                    if (0..=DERIVED_MAX_GAP_S).contains(&elapsed) {
                        return (
                            Some(RespawnValue {
                                seconds: last.seconds.saturating_sub(elapsed as u32),
                                class: ValueClass::Derived,
                            }),
                            Some(reason),
                            confidence,
                        );
                    }
                }
                (None, Some(reason), 0.0)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// (e) Cross-check against deaths seen in the GSI events feed
// ---------------------------------------------------------------------------------------------

/// One death from the GSI events feed, already mapped by the caller to the roster slot
/// (Radiant 0-4, Dire 5-9). This module never reads the events block itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GsiDeath {
    pub(crate) slot: usize,
    pub(crate) game_time_s: i32,
}

/// The own hero's GSI facts. GSI is authoritative for the own hero; the top bar only counts a
/// disagreement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OwnHeroGsi {
    pub(crate) slot: usize,
    pub(crate) alive: Option<bool>,
}

/// Health signal counts only: no slots, heroes or times leave this struct.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DeathCrossCheck {
    pub(crate) consistent: u32,
    pub(crate) disagreements: u32,
    pub(crate) own_slot_disagreements: u32,
    /// Unknown slots, or transitions the feed or the observations do not cover.
    pub(crate) not_checkable: u32,
}

impl DeathCrossCheck {
    pub(crate) fn add(&mut self, other: DeathCrossCheck) {
        self.consistent += other.consistent;
        self.disagreements += other.disagreements;
        self.own_slot_disagreements += other.own_slot_disagreements;
        self.not_checkable += other.not_checkable;
    }
}

/// Compare each slot's observed life state with the deaths of the GSI events feed, which covers
/// game time from `feed_since_s`. A dead slot agrees when a feed death falls between the last
/// time it was seen alive and the time it was first published dead (each widened by
/// [`DEATH_MATCH_WINDOW_S`]); an alive slot disagrees when the feed has a death after it was
/// published alive and it was never seen dead. No respawn formula is used. The result is a
/// counted signal; it never changes the snapshot or the own hero's GSI state.
pub(crate) fn cross_check_deaths(
    snapshot: &TopbarSnapshot,
    deaths: &[GsiDeath],
    feed_since_s: i32,
    own: Option<OwnHeroGsi>,
) -> DeathCrossCheck {
    let mut report = DeathCrossCheck::default();
    let Some(now) = snapshot.game_clock_s else {
        report.not_checkable = SLOT_COUNT as u32;
        return report;
    };
    for (slot, observation) in snapshot.slots.iter().enumerate() {
        if let Some(own) = own.filter(|own| own.slot == slot) {
            if let (Some(state), Some(gsi_alive)) = (observation.life_state, own.alive) {
                if (state == LifeState::Alive) != gsi_alive {
                    report.own_slot_disagreements += 1;
                }
            }
        }
        let slot_deaths = deaths.iter().filter(|death| death.slot == slot);
        match (observation.life_state, observation.life_since_game_s) {
            (Some(LifeState::Dead), Some(since)) => {
                let Some(last_alive) = observation
                    .last_alive_game_s
                    .filter(|alive| since - alive <= DEATH_MATCH_WINDOW_S && *alive <= since)
                else {
                    report.not_checkable += 1;
                    continue;
                };
                if last_alive - DEATH_MATCH_WINDOW_S < feed_since_s {
                    report.not_checkable += 1;
                    continue;
                }
                let matched = slot_deaths.clone().any(|death| {
                    death.game_time_s >= last_alive - DEATH_MATCH_WINDOW_S
                        && death.game_time_s <= since + DEATH_MATCH_WINDOW_S
                });
                if matched {
                    report.consistent += 1;
                } else {
                    report.disagreements += 1;
                }
            }
            (Some(LifeState::Alive), Some(since)) => {
                let from = since.max(feed_since_s) + DEATH_MATCH_WINDOW_S;
                let missed = slot_deaths.clone().any(|death| {
                    death.game_time_s > from && death.game_time_s <= now - DEATH_MATCH_WINDOW_S
                });
                if missed {
                    report.disagreements += 1;
                } else {
                    report.consistent += 1;
                }
            }
            _ => report.not_checkable += 1,
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    const BG: [u8; 3] = [24, 22, 20];
    const ALIVE_A: [u8; 3] = [220, 80, 40];
    const ALIVE_B: [u8; 3] = [30, 40, 120];
    const DEAD_A: [u8; 3] = [130, 130, 130];
    const DEAD_B: [u8; 3] = [40, 40, 40];
    const BAR: [u8; 3] = [51, 117, 252];
    const DIGIT: [u8; 3] = [236, 236, 230];
    const STRIP_BG: [u8; 3] = [14, 12, 12];

    /// A synthetic 5x10 font drawn in code (not game art): rows of 5 bits, top to bottom.
    const FONT: [[u8; 10]; 10] = [
        [
            0b01110, 0b11011, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11011,
            0b01110,
        ],
        [
            0b00110, 0b01110, 0b11110, 0b00110, 0b00110, 0b00110, 0b00110, 0b00110, 0b00110,
            0b11111,
        ],
        [
            0b01110, 0b11011, 0b00011, 0b00011, 0b00110, 0b01100, 0b11000, 0b10000, 0b11111,
            0b11111,
        ],
        [
            0b11110, 0b00011, 0b00011, 0b00011, 0b01110, 0b00011, 0b00011, 0b00011, 0b00011,
            0b11110,
        ],
        [
            0b00010, 0b00110, 0b01110, 0b11010, 0b10010, 0b11111, 0b11111, 0b00010, 0b00010,
            0b00010,
        ],
        [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00011, 0b00001, 0b00001, 0b00001, 0b10011,
            0b11110,
        ],
        [
            0b00111, 0b01100, 0b11000, 0b10000, 0b11110, 0b10011, 0b10001, 0b10001, 0b11011,
            0b01110,
        ],
        [
            0b11111, 0b11111, 0b00011, 0b00010, 0b00110, 0b00100, 0b01100, 0b01000, 0b11000,
            0b10000,
        ],
        [
            0b01110, 0b11011, 0b10001, 0b11011, 0b01110, 0b11011, 0b10001, 0b10001, 0b11011,
            0b01110,
        ],
        [
            0b01110, 0b11011, 0b10001, 0b10001, 0b11011, 0b01111, 0b00001, 0b00011, 0b00110,
            0b11100,
        ],
    ];

    struct Band {
        pixels: Vec<u8>,
    }

    impl Band {
        fn new() -> Self {
            let mut pixels = vec![0_u8; (BAND_WIDTH * BAND_HEIGHT * 4) as usize];
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.copy_from_slice(&[BG[2], BG[1], BG[0], 255]);
            }
            Self { pixels }
        }

        fn set(&mut self, x: i32, y: i32, rgb: [u8; 3]) {
            let (lx, ly) = (x - BAND_X, y - BAND_Y);
            let at = (ly as usize * BAND_WIDTH as usize + lx as usize) * 4;
            self.pixels[at..at + 4].copy_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
        }

        fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: [u8; 3]) {
            for yy in y..y + h {
                for xx in x..x + w {
                    self.set(xx, yy, rgb);
                }
            }
        }

        fn portrait(&mut self, geometry: &TopbarGeometry, slot: usize, a: [u8; 3], b: [u8; 3]) {
            let start = geometry.slots[slot].start_x;
            for y in 0..40 {
                for x in start..start + 58 {
                    let rgb = if y < 4 {
                        BAR
                    } else if ((x / 3) + (y / 3)) % 2 == 0 {
                        a
                    } else {
                        b
                    };
                    self.set(x, y, rgb);
                }
            }
            // Clear any old strip.
            let timer = geometry.slots[slot].timer;
            self.fill(timer.x, 40, timer.width as i32, 22, BG);
        }

        fn alive(&mut self, geometry: &TopbarGeometry, slot: usize) {
            self.portrait(geometry, slot, ALIVE_A, ALIVE_B);
        }

        /// Grey portrait plus a dark timer box with `number` drawn in the synthetic font.
        fn dead(&mut self, geometry: &TopbarGeometry, slot: usize, number: u32) {
            self.portrait(geometry, slot, DEAD_A, DEAD_B);
            let timer = geometry.slots[slot].timer;
            let centre = timer.x + TIMER_HALF_WIDTH;
            self.fill(centre - 14, 40, 29, 21, STRIP_BG);
            let text = number.to_string();
            let glyphs = text.len() as i32;
            let total = glyphs * 5 + (glyphs - 1) * 3;
            let mut x0 = centre - total / 2;
            for ch in text.bytes() {
                let rows = FONT[(ch - b'0') as usize];
                for (row, bits) in rows.iter().enumerate() {
                    for col in 0..5 {
                        if bits & (1 << (4 - col)) != 0 {
                            self.set(x0 + col, DIGIT_Y + 1 + row as i32, DIGIT);
                        }
                    }
                }
                x0 += 8;
            }
        }

        fn frame(&self) -> TopbarFrame<'_> {
            TopbarFrame {
                pixels: &self.pixels,
                width: BAND_WIDTH,
                height: BAND_HEIGHT,
                stride: BAND_WIDTH * 4,
            }
        }
    }

    fn geometry() -> TopbarGeometry {
        topbar_geometry(1920, 1080, 100).unwrap()
    }

    fn all_alive() -> Band {
        let geometry = geometry();
        let mut band = Band::new();
        for slot in 0..SLOT_COUNT {
            band.alive(&geometry, slot);
        }
        band
    }

    fn input(generation: u64, at_ms: u64, clock: Option<i32>) -> TopbarInput {
        TopbarInput {
            session_epoch: 7,
            frame_generation: generation,
            observed_at_ms: at_ms,
            game_clock_s: clock,
            occluded: [false; SLOT_COUNT],
            force_recompute: false,
        }
    }

    /// Synthetic templates drawn in this test, inserted as `Synthetic` (no game art).
    fn synthetic_templates(reader: &mut TopbarReader) {
        let geometry = *reader.geometry();
        for digit in 0..10_u32 {
            let mut band = Band::new();
            band.dead(&geometry, 0, digit);
            reader
                .templates_mut()
                .learn(
                    &band.frame(),
                    &geometry,
                    0,
                    digit,
                    TemplateSource::Synthetic,
                )
                .unwrap();
        }
        assert!(reader.templates().is_complete());
    }

    /// Feed the same band `times` times, one forced recompute each (1 s apart).
    fn feed(
        reader: &mut TopbarReader,
        band: &Band,
        generation: &mut u64,
        at_ms: &mut u64,
        clock: Option<i32>,
        times: usize,
    ) -> TopbarSnapshot {
        let mut last = None;
        for _ in 0..times {
            *generation += 1;
            *at_ms += FORCED_RECOMPUTE_MS;
            last = Some(reader.observe(&band.frame(), &input(*generation, *at_ms, clock)));
        }
        last.unwrap()
    }

    #[test]
    fn geometry_is_measured_1080p_only_and_mirrored() {
        let geometry = geometry();
        assert_eq!(geometry.slots[0].start_x, 545);
        assert_eq!(geometry.slots[4].start_x, 793);
        assert_eq!(geometry.slots[5].start_x, 1069);
        assert_eq!(geometry.slots[9].start_x, 1317);
        for k in 0..5 {
            // Mirror about x = 960: left start + right end = 1920 - 1 (slot width 59 px).
            let left = geometry.slots[k].start_x;
            let right = geometry.slots[9 - k].start_x + 58;
            assert!((left + right - 1919).abs() <= 2, "slot {k}");
        }
        assert_eq!(geometry.slots[1].timer.x + TIMER_HALF_WIDTH, 607 + 35);
        assert_eq!(geometry.slots[6].timer.x + TIMER_HALF_WIDTH, 1131 + 23);
        assert_eq!(geometry.slots[0].portrait.y, 6);
        assert_eq!(geometry.slots[0].portrait.height, 24);
        assert!(topbar_geometry(2560, 1440, 100)
            .unwrap_err()
            .reason
            .contains("1920x1080"));
        assert!(topbar_geometry(1920, 1080, 125)
            .unwrap_err()
            .reason
            .contains("96 DPI"));
    }

    #[test]
    fn alive_needs_three_agreeing_recomputes_and_dead_needs_baseline_and_timer() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        let mut band = all_alive();
        let (mut generation, mut at) = (0, 0);
        let first = feed(&mut reader, &band, &mut generation, &mut at, Some(100), 1);
        assert!(first.slots.iter().all(|s| s.life_state.is_none()));
        assert_eq!(first.slots[0].life_reason, Some("awaiting_agreement"));
        let third = feed(&mut reader, &band, &mut generation, &mut at, Some(101), 2);
        assert!(third
            .slots
            .iter()
            .all(|s| s.life_state == Some(LifeState::Alive)));

        band.dead(&geometry, 2, 31);
        let one = feed(&mut reader, &band, &mut generation, &mut at, Some(102), 1);
        assert_eq!(one.slots[2].life_state, None, "one dead frame is not dead");
        assert_eq!(one.slots[3].life_state, Some(LifeState::Alive));
        let dead = feed(&mut reader, &band, &mut generation, &mut at, Some(104), 2);
        assert_eq!(dead.slots[2].life_state, Some(LifeState::Dead));
        assert_eq!(dead.slots[2].life_since_game_s, Some(104));
        assert_eq!(dead.slots[2].last_alive_game_s, Some(101));
        assert!(dead
            .slots
            .iter()
            .enumerate()
            .all(|(i, s)| i == 2 || s.life_state == Some(LifeState::Alive)));
    }

    #[test]
    fn desaturation_without_timer_or_timer_without_desaturation_is_unknown() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        let mut band = all_alive();
        let (mut generation, mut at) = (0, 0);
        feed(&mut reader, &band, &mut generation, &mut at, Some(1), 3);
        // Grey portrait, no strip.
        band.portrait(&geometry, 1, DEAD_A, DEAD_B);
        // Coloured portrait with a strip below it.
        band.dead(&geometry, 7, 12);
        band.portrait(&geometry, 7, ALIVE_A, ALIVE_B);
        let timer = geometry.slots[7].timer;
        let snapshot = {
            // portrait() cleared the strip; draw it again under the coloured portrait.
            let mut with_strip = Band::new();
            with_strip.dead(&geometry, 7, 12);
            for y in 40..62 {
                for x in timer.x..timer.x + timer.width as i32 {
                    let (lx, ly) = (x - BAND_X, y);
                    let at = (ly as usize * BAND_WIDTH as usize + lx as usize) * 4;
                    let pixel: [u8; 4] = with_strip.pixels[at..at + 4].try_into().unwrap();
                    band.set(x, y, [pixel[2], pixel[1], pixel[0]]);
                }
            }
            feed(&mut reader, &band, &mut generation, &mut at, Some(5), 3)
        };
        assert_eq!(snapshot.slots[1].life_state, None);
        assert_eq!(
            snapshot.slots[1].life_reason,
            Some("desaturated_without_timer")
        );
        assert_eq!(snapshot.slots[7].life_state, None);
        assert_eq!(
            snapshot.slots[7].life_reason,
            Some("timer_without_desaturation")
        );
    }

    #[test]
    fn no_baseline_pale_and_structural_failures_stay_unknown() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        let mut band = all_alive();
        // Dead from the first frame: no alive baseline yet.
        band.dead(&geometry, 0, 40);
        // Pale portrait below the bootstrap floor.
        band.portrait(&geometry, 1, [150, 140, 130], [60, 55, 50]);
        // Flat fill (a covering panel).
        band.fill(geometry.slots[2].start_x, 4, 58, 36, [90, 90, 90]);
        // Colour bar covered.
        band.fill(geometry.slots[3].start_x, 0, 58, 4, [60, 60, 60]);
        let (mut generation, mut at) = (0, 0);
        let snapshot = feed(&mut reader, &band, &mut generation, &mut at, Some(1), 4);
        assert_eq!(snapshot.slots[0].life_reason, Some("no_baseline"));
        assert_eq!(snapshot.slots[1].life_reason, Some("no_baseline"));
        assert_eq!(snapshot.slots[2].life_reason, Some("flat_portrait"));
        assert_eq!(snapshot.slots[3].life_reason, Some("colour_bar_missing"));
        assert!(snapshot.slots[..4].iter().all(|s| s.life_state.is_none()));
        assert!(snapshot.slots[4..]
            .iter()
            .all(|s| s.life_state == Some(LifeState::Alive)));
    }

    #[test]
    fn occlusion_shape_and_epoch_change_reset_to_unknown() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        let band = all_alive();
        let (mut generation, mut at) = (0, 0);
        feed(&mut reader, &band, &mut generation, &mut at, Some(1), 3);
        let mut occluded = input(10, at + 1000, Some(2));
        occluded.occluded[4] = true;
        let snapshot = reader.observe(&band.frame(), &occluded);
        assert_eq!(snapshot.slots[4].life_state, None);
        assert_eq!(snapshot.slots[4].life_reason, Some("occluded"));
        assert_eq!(snapshot.slots[3].life_state, Some(LifeState::Alive));
        // Uncovered again: hysteresis starts over, never the old value carried forward.
        let back = reader.observe(&band.frame(), &input(11, at + 1100, Some(2)));
        assert_eq!(back.slots[4].life_state, None);

        let short = TopbarFrame {
            pixels: &band.pixels[..100],
            width: BAND_WIDTH,
            height: BAND_HEIGHT,
            stride: BAND_WIDTH * 4,
        };
        let broken = reader.observe(&short, &input(12, at + 3000, Some(3)));
        assert!(broken
            .slots
            .iter()
            .all(|s| s.life_reason == Some("frame_shape")));

        feed(&mut reader, &band, &mut generation, &mut at, Some(4), 3);
        let mut next_epoch = input(99, at + 1000, Some(5));
        next_epoch.session_epoch = 8;
        let fresh = reader.observe(&band.frame(), &next_epoch);
        assert!(fresh.slots.iter().all(|s| s.life_state.is_none()));
        assert_eq!(fresh.session_epoch, 8);
    }

    #[test]
    fn change_gate_keeps_unchanged_slots_and_never_promotes_unknown() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        let mut band = all_alive();
        // First observation: every slot recomputed, all unknown (awaiting agreement).
        let first = reader.observe(&band.frame(), &input(1, 0, Some(1)));
        assert_eq!(first.recomputed, SLOT_COUNT);
        // 200 ms later, same pixels: nothing recomputed, nothing promoted.
        let same = reader.observe(&band.frame(), &input(2, 200, Some(1)));
        assert_eq!(same.recomputed, 0);
        assert!(same
            .slots
            .iter()
            .all(|s| !s.recomputed && s.life_state.is_none()));
        // Static screen: hysteresis advances only on forced recomputes (>= 1 s).
        let forced = reader.observe(&band.frame(), &input(3, 1_000, Some(2)));
        assert_eq!(forced.recomputed, SLOT_COUNT);
        assert!(forced.slots.iter().all(|s| s.life_state.is_none()));
        let alive = reader.observe(&band.frame(), &input(4, 2_000, Some(3)));
        assert!(alive
            .slots
            .iter()
            .all(|s| s.life_state == Some(LifeState::Alive)));
        // A timer box appearing under one slot always counts as a change.
        band.dead(&geometry, 6, 9);
        let changed = reader.observe(&band.frame(), &input(5, 2_100, Some(3)));
        assert_eq!(changed.recomputed, 1);
        assert!(changed.slots[6].recomputed);
        // Unchanged slots keep their result with the new frame's provenance.
        assert_eq!(changed.frame_generation, 5);
        assert_eq!(changed.slots[0].life_state, Some(LifeState::Alive));
    }

    #[test]
    fn digits_read_with_runtime_templates_and_admit_only_plausible_countdowns() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        let mut band = all_alive();
        let (mut generation, mut at) = (0, 0);
        feed(&mut reader, &band, &mut generation, &mut at, Some(100), 3);

        // Without templates a dead slot's number is unknown.
        band.dead(&geometry, 8, 47);
        let dead = feed(&mut reader, &band, &mut generation, &mut at, Some(103), 3);
        assert_eq!(dead.slots[8].life_state, Some(LifeState::Dead));
        assert_eq!(dead.slots[8].respawn, None);
        assert_eq!(dead.slots[8].respawn_reason, Some("templates_unavailable"));

        synthetic_templates(&mut reader);
        assert_eq!(reader.templates().source(), Some(TemplateSource::Synthetic));
        // First read of the death: not admitted until a second read agrees.
        let first = feed(&mut reader, &band, &mut generation, &mut at, Some(104), 1);
        assert_eq!(first.slots[8].respawn, None);
        assert_eq!(first.slots[8].respawn_reason, Some("awaiting_confirmation"));
        band.dead(&geometry, 8, 45);
        let second = feed(&mut reader, &band, &mut generation, &mut at, Some(106), 1);
        assert_eq!(
            second.slots[8].respawn,
            Some(RespawnValue {
                seconds: 45,
                class: ValueClass::Observed
            })
        );
        assert!(second.slots[8].respawn_confidence >= MIN_DIGIT_SCORE);
        // Paused clock: the number must hold.
        let paused = feed(&mut reader, &band, &mut generation, &mut at, Some(106), 1);
        assert_eq!(paused.slots[8].respawn.map(|r| r.seconds), Some(45));
        // An implausible jump is not admitted; a derived countdown is offered, labelled.
        band.dead(&geometry, 8, 90);
        let jump = feed(&mut reader, &band, &mut generation, &mut at, Some(108), 1);
        assert_eq!(jump.slots[8].respawn_reason, Some("implausible"));
        assert_eq!(
            jump.slots[8].respawn,
            Some(RespawnValue {
                seconds: 43,
                class: ValueClass::Derived
            })
        );
        // Past the derived window it is unknown, never the old value carried forward.
        band.dead(&geometry, 8, 7);
        let late = feed(&mut reader, &band, &mut generation, &mut at, Some(120), 1);
        assert_eq!(late.slots[8].respawn, None);
        assert_eq!(late.slots[8].respawn_reason, Some("implausible"));
        // The two last reads (7 at 120, 6 at 121) form a plausible pair.
        band.dead(&geometry, 8, 6);
        let again = feed(&mut reader, &band, &mut generation, &mut at, Some(121), 1);
        assert_eq!(
            again.slots[8].respawn.map(|r| (r.seconds, r.class)),
            Some((6, ValueClass::Observed))
        );
        // Alive slots never carry a number.
        assert!(again.slots[0].respawn.is_none());
        assert_eq!(again.slots[0].respawn_reason, Some("not_dead"));
    }

    #[test]
    fn respawn_needs_a_clock_and_a_dead_slot() {
        let geometry = geometry();
        let mut reader = TopbarReader::new(geometry);
        synthetic_templates(&mut reader);
        let mut band = all_alive();
        let (mut generation, mut at) = (0, 0);
        feed(&mut reader, &band, &mut generation, &mut at, None, 3);
        band.dead(&geometry, 3, 20);
        let snapshot = feed(&mut reader, &band, &mut generation, &mut at, None, 4);
        assert_eq!(snapshot.slots[3].life_state, Some(LifeState::Dead));
        assert_eq!(snapshot.slots[3].respawn_reason, Some("clock_unknown"));
        assert!(snapshot.slots[3].respawn.is_none());
    }

    #[test]
    fn template_store_rejects_bad_input_and_learns_only_matching_labels() {
        let geometry = geometry();
        let mut templates = DigitTemplates::default();
        assert_eq!(
            templates.insert(
                10,
                &[0.0; GLYPH_WIDTH * GLYPH_HEIGHT],
                TemplateSource::Synthetic
            ),
            Err("not_a_digit")
        );
        assert_eq!(
            templates.insert(1, &[0.0; 3], TemplateSource::Synthetic),
            Err("cell_shape")
        );
        let mut band = Band::new();
        band.dead(&geometry, 9, 52);
        assert_eq!(
            templates.learn(&band.frame(), &geometry, 9, 7, TemplateSource::UserFrames),
            Err("glyph_count_mismatch")
        );
        assert!(templates
            .learn(&band.frame(), &geometry, 9, 52, TemplateSource::UserFrames)
            .is_ok());
        assert!(!templates.is_complete());
        assert_eq!(templates.source(), Some(TemplateSource::UserFrames));
        templates.clear();
        assert!(templates.source().is_none());
    }

    type SlotSpec = (usize, Option<LifeState>, Option<i32>, Option<i32>);

    fn snapshot_with(slots: &[SlotSpec], now: i32) -> TopbarSnapshot {
        let mut base = [SlotObservation::unknown("awaiting_agreement"); SLOT_COUNT];
        for &(slot, life, since, last_alive) in slots {
            base[slot] = SlotObservation {
                life_state: life,
                life_reason: None,
                life_confidence: 1.0,
                life_since_game_s: since,
                last_alive_game_s: last_alive,
                respawn: None,
                respawn_reason: None,
                respawn_confidence: 0.0,
                recomputed: true,
            };
        }
        TopbarSnapshot {
            session_epoch: 1,
            frame_generation: 1,
            observed_at_ms: 1,
            game_clock_s: Some(now),
            slots: base,
            recomputed: 0,
        }
    }

    #[test]
    fn cross_check_counts_agreement_and_disagreement_without_overriding() {
        let snapshot = snapshot_with(
            &[
                // Dead at 500, last seen alive at 499; the feed has a death at 499.
                (0, Some(LifeState::Dead), Some(500), Some(499)),
                // Dead at 500 with no feed death: disagreement.
                (1, Some(LifeState::Dead), Some(500), Some(499)),
                // Alive since 400; the feed has a death at 450 it never showed: disagreement.
                (2, Some(LifeState::Alive), Some(400), Some(505)),
                // Alive since 400, death at 300 before that: consistent.
                (3, Some(LifeState::Alive), Some(400), Some(505)),
                // Dead, but last seen alive long before: cannot tell when it died.
                (4, Some(LifeState::Dead), Some(500), Some(200)),
                // Own slot: top bar alive, GSI says dead.
                (5, Some(LifeState::Alive), Some(10), Some(505)),
            ],
            505,
        );
        let deaths = [
            GsiDeath {
                slot: 0,
                game_time_s: 499,
            },
            GsiDeath {
                slot: 2,
                game_time_s: 450,
            },
            GsiDeath {
                slot: 3,
                game_time_s: 300,
            },
        ];
        let before = snapshot.clone();
        let report = cross_check_deaths(
            &snapshot,
            &deaths,
            0,
            Some(OwnHeroGsi {
                slot: 5,
                alive: Some(false),
            }),
        );
        assert_eq!(snapshot, before, "the snapshot is never changed");
        assert_eq!(report.consistent, 3); // slots 0, 3 and 5 (no feed death for 5)
        assert_eq!(report.disagreements, 2); // slots 1 and 2
        assert_eq!(report.own_slot_disagreements, 1);
        assert_eq!(report.not_checkable, 5); // slot 4 plus four unknown slots

        // A feed that started after the transitions cannot judge them, and a death before the
        // feed began is not held against an alive slot.
        let late_feed = cross_check_deaths(&snapshot, &deaths, 498, None);
        assert_eq!(late_feed.disagreements, 0);
        assert_eq!(late_feed.not_checkable, 7); // slots 0, 1, 4 plus four unknown slots
        let mut total = DeathCrossCheck::default();
        total.add(report);
        total.add(late_feed);
        assert_eq!(total.disagreements, 2);

        let mut no_clock = snapshot.clone();
        no_clock.game_clock_s = None;
        assert_eq!(
            cross_check_deaths(&no_clock, &deaths, 0, None).not_checkable,
            SLOT_COUNT as u32
        );
    }

    /// One entry of `KOHBOR_TOPBAR_FRAMES`: `match|path|truth`, where `path` is a raw BGRA top
    /// band 1920 px wide (at least 64 rows) and `truth` lists ten slot tokens (`A`, `D`, `Dnn`).
    struct OwnerFrame {
        group: String,
        name: String,
        band: Vec<u8>,
        truth: Vec<String>,
    }

    fn owner_frames() -> Option<Vec<OwnerFrame>> {
        let list = std::env::var("KOHBOR_TOPBAR_FRAMES").ok()?;
        Some(
            list.split(';')
                .filter(|entry| !entry.trim().is_empty())
                .map(|entry| {
                    let mut parts = entry.split('|');
                    let group = parts.next().unwrap().to_owned();
                    let path = parts.next().unwrap();
                    let truth: Vec<String> = parts
                        .next()
                        .unwrap()
                        .split(',')
                        .map(str::to_owned)
                        .collect();
                    assert_eq!(truth.len(), SLOT_COUNT);
                    let raw = std::fs::read(path).unwrap();
                    let rows = raw.len() / (1920 * 4);
                    assert!(rows >= BAND_HEIGHT as usize, "{path}: {rows} rows");
                    let mut band = Vec::with_capacity((BAND_WIDTH * BAND_HEIGHT * 4) as usize);
                    for y in 0..BAND_HEIGHT as usize {
                        let start = (y * 1920 + BAND_X as usize) * 4;
                        band.extend_from_slice(&raw[start..start + BAND_WIDTH as usize * 4]);
                    }
                    OwnerFrame {
                        group,
                        name: path.rsplit(['/', '\\']).next().unwrap().to_owned(),
                        band,
                        truth,
                    }
                })
                .collect(),
        )
    }

    fn frame_of(owner: &OwnerFrame) -> TopbarFrame<'_> {
        TopbarFrame {
            pixels: &owner.band,
            width: BAND_WIDTH,
            height: BAND_HEIGHT,
            stride: BAND_WIDTH * 4,
        }
    }

    /// Local-only (not run by default): life state on the owner's frames with the fixed
    /// thresholds. Frames are fed in order per match; each frame is recomputed
    /// `HYSTERESIS_FRAMES` times (a static frame stands in for consecutive frames). Prints raw
    /// per-slot results; fails on any alive read as dead or dead read as alive.
    #[test]
    #[ignore]
    fn owner_frames_life_state() {
        let Some(frames) = owner_frames() else {
            return;
        };
        let geometry = geometry();
        let mut readers: std::collections::HashMap<String, TopbarReader> = Default::default();
        let (mut correct, mut unknown, mut wrong) = (0, 0, 0);
        let mut at = 0_u64;
        for owner in &frames {
            let reader = readers
                .entry(owner.group.clone())
                .or_insert_with(|| TopbarReader::new(geometry));
            let mut snapshot = None;
            for _ in 0..HYSTERESIS_FRAMES {
                at += FORCED_RECOMPUTE_MS;
                snapshot = Some(reader.observe(&frame_of(owner), &input(at, at, None)));
            }
            let snapshot = snapshot.unwrap();
            for (slot, (observation, truth)) in snapshot.slots.iter().zip(&owner.truth).enumerate()
            {
                let geometry_slot = &geometry.slots[slot];
                let features =
                    slot_features(&frame_of(owner), &geometry.band, geometry_slot).unwrap();
                let expected = if truth.starts_with('D') {
                    LifeState::Dead
                } else {
                    LifeState::Alive
                };
                let verdict = match observation.life_state {
                    None => {
                        unknown += 1;
                        "unknown"
                    }
                    Some(state) if state == expected => {
                        correct += 1;
                        "ok"
                    }
                    Some(_) => {
                        wrong += 1;
                        "WRONG"
                    }
                };
                eprintln!(
                    "PROBE life {} slot={slot} truth={truth} read={:?} reason={:?} sat={:.3} baseline={:?} strip={} bar={:.3} luma={:.2}/{:.3} -> {verdict}",
                    owner.name,
                    observation.life_state,
                    observation.life_reason,
                    features.saturation,
                    reader.slots[slot].baseline().map(|b| (b * 1000.0).round() / 1000.0),
                    features.strip_present,
                    features.colour_bar_saturation,
                    features.luma_mean,
                    features.luma_sd,
                );
            }
        }
        eprintln!("PROBE life total correct={correct} unknown={unknown} wrong={wrong}");
        assert_eq!(wrong, 0, "a slot was read as the opposite life state");
    }

    /// Local-only: respawn digits on the owner's frames, leave one frame out. Templates are
    /// learned at runtime from the other frames' labelled dead slots (the user's own frames);
    /// each dead slot of the held-out frame is then read without the plausibility gate (single
    /// frames cannot form a countdown). Fails on any misread number.
    #[test]
    #[ignore]
    fn owner_frames_respawn_digits() {
        let Some(frames) = owner_frames() else {
            return;
        };
        let geometry = geometry();
        let (mut correct, mut unknown, mut wrong) = (0, 0, 0);
        for (held, owner) in frames.iter().enumerate() {
            let mut templates = DigitTemplates::default();
            let mut learned = 0;
            for (index, other) in frames.iter().enumerate() {
                if index == held {
                    continue;
                }
                for (slot, truth) in other.truth.iter().enumerate() {
                    let Some(label) = truth.strip_prefix('D').and_then(|n| n.parse::<u32>().ok())
                    else {
                        continue;
                    };
                    match templates.learn(
                        &frame_of(other),
                        &geometry,
                        slot,
                        label,
                        TemplateSource::UserFrames,
                    ) {
                        Ok(()) => learned += 1,
                        Err(reason) => eprintln!(
                            "PROBE learn-skip {} slot={slot} label={label} reason={reason}",
                            other.name
                        ),
                    }
                }
            }
            for (slot, truth) in owner.truth.iter().enumerate() {
                let Some(label) = truth.strip_prefix('D').and_then(|n| n.parse::<u32>().ok())
                else {
                    continue;
                };
                let read = read_number(
                    &frame_of(owner),
                    &geometry.band,
                    &geometry.slots[slot],
                    &templates,
                );
                let verdict = match read {
                    Ok((value, _)) if value == label => {
                        correct += 1;
                        "ok"
                    }
                    Ok(_) => {
                        wrong += 1;
                        "WRONG"
                    }
                    Err(_) => {
                        unknown += 1;
                        "unknown"
                    }
                };
                eprintln!(
                    "PROBE digits {} slot={slot} truth={label} read={read:?} learned={learned} complete={} -> {verdict}",
                    owner.name,
                    templates.is_complete()
                );
            }
        }
        eprintln!("PROBE digits total correct={correct} unknown={unknown} wrong={wrong}");
        assert_eq!(wrong, 0, "a respawn number was misread");
    }
}
