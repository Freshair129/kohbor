import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { buildAgentOrbPayload, buildMapFieldPayload, createUiStateLogger, isUiLogHostSafe } from "../src/logs/frontend.ts";
import { liveCopy } from "../src/live/copy.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import {
  buildDamageLog,
  buildFarmSeries,
  buildKillTimeline,
  deriveAgentOrbMotion,
  deriveObjectiveTimerRows,
  deriveRoshanOverlay,
  canShowRoshanDeathControl,
  type LiveMatchSample,
} from "../src/live/pinnedPanelsModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { countdownLabel, deriveRoshanPitRuleFromTransitions, deriveRoshanPitStatus, formatCompactCountdown, formatRuneCountdown, parseObjectiveReadModel, parseObjectiveSchedule, ROSHAN_PIT_PROVENANCE, ROSHAN_PIT_RULE, ROSHAN_PIT_SPOTS, RUNE_SPOT_PROVENANCE, RUNE_SPOTS, spotLabels } from "../src/live/objectiveCountdownModel.ts";

const sample = (sequence: number, atMs: number, gameSeconds: number | null, hp: number | null,
  gpm: number | null = null, xpm: number | null = null, lastHits: number | null = null): LiveMatchSample =>
  ({ sequence, atMs, gameSeconds, hp, gpm, xpm, lastHits });

test("map field builder reports a short field enum and availability only", () => {
  const payload = buildMapFieldPayload({ field: "rosh_respawn", display_state: "available", source_state: "fresh" });
  assert.deepEqual(payload, { field: "rosh_respawn", display_state: "available", source_state: "fresh" });
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const logger = createUiStateLogger((command, args) => { calls.push({ command, args }); return Promise.resolve(); }, () => 0);
  logger("map_field_state_changed", payload); logger("map_field_state_changed", payload);
  logger("map_field_state_changed", buildMapFieldPayload({ ...payload, display_state: "unknown", source_state: "unknown" }));
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0]?.args, { level: "info", module: "ui", msg: "map.field",
    fields: { ...payload, ui_event: "map.field" } });
  assert.ok(isUiLogHostSafe(calls[0]?.args));
});

test("agent orb builder records its derived motion state once per change", () => {
  const motion = deriveAgentOrbMotion({ outputLevel: null, playbackActive: false, reducedMotion: false, visible: true });
  const payload = buildAgentOrbPayload({
    label_id: "audio_agent", motion: motion.motion, input_controls: false, listening: false, level_available: motion.level !== null,
  });
  assert.deepEqual(payload, { label_id: "audio_agent", motion: "idle", input_controls: false, listening: false, level_available: false });
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const logger = createUiStateLogger((command, args) => { calls.push({ command, args }); return Promise.resolve(); }, () => 0);
  logger("agent_orb_state_changed", payload); logger("agent_orb_state_changed", payload);
  logger("agent_orb_state_changed", buildAgentOrbPayload({ ...payload, motion: "listening" }));
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0]?.args, { level: "info", module: "ui", msg: "agent.orb",
    fields: { ...payload, ui_event: "agent.orb" } });
  assert.ok(isUiLogHostSafe(calls[0]?.args));
});

test("agent orb and map field call sites remain attached", () => {
  const agent = readFileSync(new URL("../src/live/AgentOrb.tsx", import.meta.url), "utf8");
  const panels = readFileSync(new URL("../src/live/PinnedPanels.tsx", import.meta.url), "utf8");
  assert.equal([...agent.matchAll(/logUiState\("agent_orb_state_changed"/g)].length, 1);
  assert.equal([...panels.matchAll(/logUiState\("map_field_state_changed"/g)].length, 1);
});

test("own-hero damage log merges drops within 500 ms, omits heals, and keeps unknown values unknown", () => {
  const samples = [
    sample(1, 0, 10, 500),
    sample(2, 100, 10, 490),
    sample(3, 450, 11, 480),
    sample(4, 800, 12, 520), // healing is kept for the sparkline, not listed as damage
    sample(5, 1_400, 13, 470),
    sample(6, 1_700, 14, null),
    sample(7, 2_000, null, 460),
  ];
  const rows = buildDamageLog(samples);
  assert.deepEqual(rows.map(row => [row.hpLost, row.hpAfter, row.gameSeconds]), [[50, 470, 13], [20, 480, 10]]);
  assert.equal(buildDamageLog([sample(1, 0, null, null)]).length, 0);
});

test("farm graph uses only known own samples and marks the last observed LH at or before 10:00", () => {
  const series = buildFarmSeries([
    sample(1, 0, 0, null, 80, 90, 0),
    sample(2, 1_000, 590, null, 240, 310, 54),
    sample(3, 2_000, 603, null, 250, 322, 57),
    sample(4, 3_000, 620, null, null, 330, null),
  ]);
  assert.deepEqual(series?.points.map(point => point.gameSeconds), [0, 590, 603, 620]);
  assert.deepEqual(series?.lhAt10, { gameSeconds: 600, lastHits: 54 });
  assert.deepEqual(series?.latest, { gpm: 250, xpm: 330, lastHits: 57 });
  assert.equal(buildFarmSeries([sample(1, 0, 620, null, null, null, null)])?.lhAt10, null);
  assert.equal(buildFarmSeries([sample(1, 0, 590, null, 200, 240, 50)])?.lhAt10, null, "no marker before the game clock passes 10:00");
});

test("kill timeline keeps the scoreboard's Radiant and Dire samples on game time", () => {
  const timeline = buildKillTimeline([
    { atMs: 1, gameSeconds: 30, radiant: 0, dire: 1 },
    { atMs: 2, gameSeconds: 90, radiant: 2, dire: 1 },
    { atMs: 3, radiant: 3, dire: 2 },
  ]);
  assert.deepEqual(timeline, [
    { gameSeconds: 30, radiant: 0, dire: 1 },
    { gameSeconds: 90, radiant: 2, dire: 1 },
  ]);
  assert.deepEqual(buildKillTimeline([]), []);
});

test("objective timers use the accepted ALERT-008 patch, GSI observations, unknown values, and ready state", () => {
  const schedule = parseObjectiveSchedule({
    schema_version: 1,
    rule_source: "ALERT-008",
    patch_version: "7.42",
    observed_clock_seconds: 450,
    upcoming: [
      { objective: "power_rune", occurrence_seconds: 480, lead_s: [30, 15] },
      { objective: "tormentor", occurrence_seconds: 900, lead_s: [] },
    ],
  });
  assert.ok(schedule);
  const mapFields = {
    clock_time: { value: 450, availability: "fresh" as const },
    daytime: { value: false, availability: "fresh" as const },
    nightstalker_night: { value: null, availability: "unknown" as const },
    roshan_state: { value: "alive", availability: "fresh" as const },
    roshan_respawn_seconds: { value: 42, availability: "fresh" as const },
  };
  const known = deriveObjectiveTimerRows(schedule, 1_000, 1_100, 450, mapFields, "fresh");
  assert.deepEqual(known.find(row => row.id === "power_rune"), { id: "power_rune", state: "countdown", text: "00:30", patchVersion: "7.42" });
  assert.deepEqual(known.find(row => row.id === "tormentor"), { id: "tormentor", state: "countdown", text: "07:30", patchVersion: "7.42" });
  assert.deepEqual(known.find(row => row.id === "lotus"), { id: "lotus", state: "unknown", text: "— ไม่ทราบ", patchVersion: null });
  assert.deepEqual(known.find(row => row.id === "day_night"), { id: "day_night", state: "observed", text: "กลางคืน · สลับ — ไม่ทราบ", patchVersion: null });
  assert.deepEqual(known.find(row => row.id === "roshan"), { id: "roshan", state: "countdown", text: "00:42", patchVersion: null });
  assert.deepEqual(known.find(row => row.id === "roshan_switch"), { id: "roshan_switch", state: "countdown", text: "ย้ายใน 8m", patchVersion: "7.42" });
  const justSpawned = parseObjectiveSchedule({ ...schedule, observed_clock_seconds: 482, upcoming: [
    { objective: "power_rune", occurrence_seconds: 600, last_occurrence_seconds: 480, lead_s: [] },
  ] });
  assert.deepEqual(deriveObjectiveTimerRows(justSpawned, 1_000, 1_100, 482, mapFields, "fresh").find(row => row.id === "power_rune"),
    { id: "power_rune", state: "spawned", text: "", patchVersion: "7.42" });
  assert.deepEqual(deriveObjectiveTimerRows(schedule, 1_000, 7_000, 450, mapFields, "fresh").find(row => row.id === "power_rune"),
    { id: "power_rune", state: "unknown", text: "— ไม่ทราบ", patchVersion: "7.42" }, "stale schedules become unknown while retaining the rule patch label");
  const fixturePitRule = {
    patchVersion: "fixture-only", patchVerified: true, cycleStartSeconds: 0,
    daySeconds: 300, nightSeconds: 300, activationSeconds: 300, preActivationPit: "x" as const,
    switchStartOffsetSeconds: 0.41, walkSeconds: 29.13, dayPit: "x" as const, nightPit: "y" as const,
    sampleCount: 8, replayCount: 3,
  };
  const boundaryFields = { ...mapFields,
    clock_time: { value: 299, availability: "fresh" as const },
    daytime: { value: true, availability: "fresh" as const },
  };
  assert.deepEqual(deriveObjectiveTimerRows(schedule, 1_000, 1_100, 299, boundaryFields, "fresh", "th", fixturePitRule).find(row => row.id === "roshan_switch"),
    { id: "roshan_switch", state: "countdown", text: "ย้ายใน 02", patchVersion: "fixture-only" });
  const movingFields = { ...boundaryFields,
    clock_time: { value: 300.5, availability: "fresh" as const },
    daytime: { value: false, availability: "fresh" as const },
  };
  assert.deepEqual(deriveObjectiveTimerRows(schedule, 1_000, 1_100, 300, movingFields, "fresh", "th", fixturePitRule).find(row => row.id === "roshan_switch"),
    { id: "roshan_switch", state: "moving", text: "กำลังย้าย 30 วิ", patchVersion: "fixture-only" });
  const staleDaytimeFields = { ...boundaryFields, daytime: { value: null, availability: "stale" as const } };
  assert.deepEqual(deriveObjectiveTimerRows(schedule, 1_000, 1_100, 299, staleDaytimeFields, "fresh", "th", fixturePitRule).find(row => row.id === "roshan_switch"),
    { id: "roshan_switch", state: "unknown", text: "— ไม่ทราบ", patchVersion: null }, "stale GSI daytime never advances a switch timer");
  const unknown = deriveObjectiveTimerRows(schedule, 1_000, 1_100, 450, null, "fresh");
  assert.deepEqual(unknown.find(row => row.id === "day_night"), { id: "day_night", state: "unknown", text: "— ไม่ทราบ", patchVersion: null });
  assert.deepEqual(unknown.find(row => row.id === "roshan"), { id: "roshan", state: "unknown", text: "— ไม่ทราบ", patchVersion: null });
  assert.deepEqual(unknown.find(row => row.id === "roshan_switch"), { id: "roshan_switch", state: "unknown", text: "— ไม่ทราบ", patchVersion: null });
  assert.ok(deriveObjectiveTimerRows(schedule, 1_000, 1_100, 450, mapFields, "stale").every(row => row.state === "unknown"));
  assert.deepEqual(countdownLabel({ objective: "power_rune", occurrence_seconds: 480, last_occurrence_seconds: 480, lead_s: [] }, 480),
    { objective: "power_rune", text: null, mode: "spawned", remaining: 0, patch_version: null, occurrence_seconds: 480 });
  assert.deepEqual(countdownLabel({ objective: "power_rune", occurrence_seconds: 600, last_occurrence_seconds: 480, lead_s: [] }, 483)?.mode, "spawned");
  assert.equal(countdownLabel({ objective: "power_rune", occurrence_seconds: 480, last_occurrence_seconds: 480, lead_s: [] }, 484), null,
    "the full-colour spawned pulse is brief and does not use wall-clock extrapolation");
});

test("map markers use replay-normalised coordinates with recorded patch/build provenance", () => {
  const labels = [
    { objective: "power_rune" as const, text: "60", mode: "seconds" as const, remaining: 60, patch_version: "7.42" },
    { objective: "bounty_rune" as const, text: "55", mode: "seconds" as const, remaining: 55, patch_version: "7.42", occurrence_seconds: 0 },
  ];
  const shared = spotLabels(labels).find(spot => spot.x === RUNE_SPOTS.power_rune[0].x && spot.y === RUNE_SPOTS.power_rune[0].y);
  assert.deepEqual([RUNE_SPOTS.power_rune[0].x, RUNE_SPOTS.power_rune[0].y], [0.41342905405405406, 0.44130067567567566]);
  assert.deepEqual(shared?.labels.map(label => label.objective), ["bounty_rune"], "co-located runes show only the next one to spawn");
  assert.deepEqual(RUNE_SPOTS.bounty_rune.map(({ x, y }) => [x, y]), [
    [0.41342905405405406, 0.44130067567567566], [0.4474239864864865, 0.2661000844594595],
    [0.5314083614864865, 0.7459881756756757], [0.5622888513513513, 0.5641891891891891],
  ]);
  assert.deepEqual(RUNE_SPOTS.bounty_rune.map(spot => (spot as unknown as { world: { x: number; y: number } }).world),
    [{ x: -1640, y: 1112 }, { x: -996, y: 4431 }, { x: 595, y: -4660 }, { x: 1180, y: -1216 }],
    "world positions are the unchanged replay rune-event coordinates");
  for (const spot of RUNE_SPOTS.power_rune) {
    const { world } = spot as unknown as { world: { x: number; y: number } };
    assert.deepEqual([spot.x, spot.y], [(world.x + 9472) / 18.5 / 1024, (9472 - world.y) / 18.5 / 1024], "official 7.42 overview calibration");
  }
  assert.equal(RUNE_SPOTS.wisdom_rune.length, 0);
  assert.equal(RUNE_SPOTS.lotus.length, 0);
  assert.deepEqual([RUNE_SPOT_PROVENANCE.patch, RUNE_SPOT_PROVENANCE.gameBuild, RUNE_SPOT_PROVENANCE.gameBuilds, RUNE_SPOT_PROVENANCE.replayBundles],
    ["7.42", null, [6996, 6997, 6998, 6999], 10]);
  assert.deepEqual(spotLabels(labels, { power_rune: [{ x: 1.2, y: -0.1 }] }, true), []);
  assert.deepEqual(spotLabels(labels, RUNE_SPOTS, false), []);
});

test("objective read-model parser preserves direct GSI day/night and Roshan fields while unknown stays null", () => {
  const parsed = parseObjectiveReadModel({
    schema_version: 1,
    availability: "fresh",
    source: { generation: 1, sequence: 5, age_ms: 25 },
    schedule: { schema_version: 1, rule_source: "ALERT-008", patch_version: "7.42", observed_clock_seconds: 90,
      upcoming: [{ objective: "power_rune", occurrence_seconds: 360, lead_s: [] }] },
    map: {
      clock_time: { value: 90, availability: "fresh" }, daytime: { value: false, availability: "fresh" },
      nightstalker_night: { value: null, availability: "unknown" }, roshan_state: { value: "alive", availability: "fresh" },
      roshan_respawn_seconds: { value: 42, availability: "fresh" },
    },
  });
  assert.equal(parsed?.schedule.rule_source, "ALERT-008");
  assert.deepEqual(parsed?.map.daytime, { value: false, availability: "fresh" });
  assert.deepEqual(parsed?.map.roshan_respawn_seconds, { value: 42, availability: "fresh" });
  assert.equal(parseObjectiveReadModel({ ...parsed, map: { ...parsed?.map, daytime: { value: "night", availability: "fresh" } } }), null);
});

test("Roshan pit remains unknown without an admitted pit field or verified rule", () => {
  assert.deepEqual(deriveRoshanOverlay(null), { state: "unknown", text: "— ไม่ทราบ", changed: false });
  assert.deepEqual(deriveRoshanOverlay({ source: "patch-rule", patchVerified: false, pit: "radiant", changed: true }),
    { state: "unknown", text: "— ไม่ทราบ", changed: false });
  const known = deriveRoshanOverlay({ source: "gsi", patchVerified: true, pit: "dire", changed: true });
  assert.deepEqual(known, { state: "known", text: "Dire", changed: true });
  assert.equal(canShowRoshanDeathControl(null), false);
  assert.equal(canShowRoshanDeathControl({ minSeconds: 480, maxSeconds: 660, patchVerified: false }), false);
  assert.equal(canShowRoshanDeathControl({ minSeconds: 480, maxSeconds: 660, patchVerified: true }), true);
});

test("Roshan pit rule derives from a real 7.42 bundle day/night series and transition fixture", () => {
  // Fixture: local replay bundle 9114356891 (patch 7.42, build 6999, schema 3.3): meta.daynight and its six complete k=rosh transitions.
  const dayNight = [
    { timeSeconds: -90, phase: "night" as const }, { timeSeconds: 0.1, phase: "day" as const },
    { timeSeconds: 300.1, phase: "night" as const }, { timeSeconds: 600.1, phase: "day" as const },
    { timeSeconds: 900.1, phase: "night" as const }, { timeSeconds: 1_200.1, phase: "day" as const },
    { timeSeconds: 1_500.1, phase: "night" as const }, { timeSeconds: 1_800.1, phase: "day" as const },
    { timeSeconds: 2_100.2, phase: "night" as const }, { timeSeconds: 2_400.2, phase: "day" as const },
    { timeSeconds: 2_700.2, phase: "night" as const }, { timeSeconds: 3_000.2, phase: "day" as const },
    { timeSeconds: 3_300.3, phase: "night" as const },
  ];
  const transitions = [
    { fromPit: "x" as const, toPit: "y" as const, startSeconds: 900.81, arrivalSeconds: 929.58 },
    { fromPit: "y" as const, toPit: "x" as const, startSeconds: 1_200.59, arrivalSeconds: 1_229.68 },
    { fromPit: "x" as const, toPit: "y" as const, startSeconds: 1_500.85, arrivalSeconds: 1_529.33 },
    { fromPit: "y" as const, toPit: "x" as const, startSeconds: 1_800.57, arrivalSeconds: 1_829.66 },
    { fromPit: "x" as const, toPit: "y" as const, startSeconds: 2_100.85, arrivalSeconds: 2_129.33 },
    { fromPit: "y" as const, toPit: "x" as const, startSeconds: 3_000.67, arrivalSeconds: 3_029.75 },
  ];
  const derived = deriveRoshanPitRuleFromTransitions({ patchVersion: "7.42", replayCount: 1, dayNight, transitions });
  assert.ok(derived);
  assert.deepEqual(derived && {
    activationSeconds: derived.activationSeconds, dayPit: derived.dayPit, nightPit: derived.nightPit,
    switchStartOffsetSeconds: derived.switchStartOffsetSeconds, walkSeconds: derived.walkSeconds,
    sampleCount: derived.sampleCount, replayCount: derived.replayCount,
  }, { activationSeconds: 900, dayPit: "x", nightPit: "y", switchStartOffsetSeconds: 0.57, walkSeconds: 28.93, sampleCount: 6, replayCount: 1 });
  const contradiction = transitions.map((transition, index) => index === 0 ? { ...transition, toPit: "x" as const } : transition);
  assert.equal(deriveRoshanPitRuleFromTransitions({ patchVersion: "7.42", replayCount: 1, dayNight, transitions: contradiction }), null);
  // Pooled constants: 10 local 7.42 bundles, 55 complete transitions (see MINIMAP-RUNE-ROSHAN-OVERLAY.md).
  assert.deepEqual([ROSHAN_PIT_RULE.patchVersion, ROSHAN_PIT_RULE.dayPit, ROSHAN_PIT_RULE.nightPit, ROSHAN_PIT_RULE.activationSeconds,
    ROSHAN_PIT_PROVENANCE.transitionCount, ROSHAN_PIT_PROVENANCE.replayCount, ROSHAN_PIT_PROVENANCE.gameBuild, ROSHAN_PIT_PROVENANCE.gameBuilds],
  ["7.42", "x", "y", 900, 55, 10, null, [6996, 6997, 6998, 6999]]);
  assert.deepEqual([ROSHAN_PIT_RULE.switchStartOffsetSeconds, ROSHAN_PIT_RULE.walkSeconds], [0.49, 28.97]);
  assert.deepEqual([ROSHAN_PIT_PROVENANCE.walkSecondsRange, ROSHAN_PIT_PROVENANCE.switchStartOffsetSecondsRange], [[26.83, 30.99], [-0.73, 0.75]]);
});

test("Roshan rule matching accepts a start up to 20 s before an edge and rejects one beyond it", () => {
  // Synthetic timing only (not measured data): exercises the nearest-edge window, not a replay result.
  const dayNight = [
    { timeSeconds: -90, phase: "night" as const }, { timeSeconds: 0, phase: "day" as const },
    { timeSeconds: 900, phase: "night" as const }, { timeSeconds: 1_200, phase: "day" as const },
    { timeSeconds: 1_500, phase: "night" as const },
  ];
  const make = (earlyStart: number) => [
    { fromPit: "x" as const, toPit: "y" as const, startSeconds: 900.5, arrivalSeconds: 929.5 },
    { fromPit: "y" as const, toPit: "x" as const, startSeconds: 1_200.5, arrivalSeconds: 1_229.5 },
    { fromPit: "x" as const, toPit: "y" as const, startSeconds: earlyStart, arrivalSeconds: earlyStart + 45 },
  ];
  const inside = deriveRoshanPitRuleFromTransitions({ patchVersion: "7.42", replayCount: 1, dayNight, transitions: make(1_482) });
  assert.ok(inside, "an 18 s early start still joins its edge");
  assert.equal(inside?.sampleCount, 3);
  assert.equal(deriveRoshanPitRuleFromTransitions({ patchVersion: "7.42", replayCount: 1, dayNight, transitions: make(1_470) }), null,
    "a 30 s early start is outside the 20 s window");
});

test("Roshan countdown uses two-character rune timing and measured walk seconds across switch boundaries", () => {
  assert.equal(formatCompactCountdown(120), "2m");
  assert.equal(formatCompactCountdown(59), "59");
  assert.equal(formatCompactCountdown(1), "01");
  assert.equal(formatRuneCountdown(120), "120", "the rune map label is plain seconds");
  assert.deepEqual(deriveRoshanPitStatus(899.9, true, ROSHAN_PIT_RULE), {
    state: "countdown", pit: "x", targetPit: "y", secondsUntilSwitch: 0.5900000000000318,
    patchVersion: "7.42", sampleCount: 55, replayCount: 10,
  });
  assert.equal(deriveRoshanPitStatus(900.6, false, ROSHAN_PIT_RULE).state, "moving");
  const moving = deriveRoshanPitStatus(900.6, false, ROSHAN_PIT_RULE);
  assert.equal(moving.state === "moving" ? Math.ceil(moving.secondsRemaining) : null, 29);
  const after = deriveRoshanPitStatus(930, false, ROSHAN_PIT_RULE);
  assert.equal(after.state, "countdown");
  assert.equal(after.pit, "y");
  assert.equal(deriveRoshanPitStatus(900.6, null, ROSHAN_PIT_RULE).state, "unknown");
  assert.equal(deriveRoshanPitStatus(900.6, true, ROSHAN_PIT_RULE).state, "unknown", "contradictory daytime stays unknown");
});

test("Roshan patch mismatch copy names the schedule label and replay source", () => {
  assert.equal(liveCopy("th").pinnedPanels.roshanMeasured("7.42", 55), "วัดจากรีเพลย์ 7.42 · n=55");
  assert.equal(liveCopy("th").pinnedPanels.roshanPatchMismatch("7.42", "7.41f"),
    "ป้ายแพตช์กฎ ALERT-008 7.42 ต่างจากรีเพลย์ 7.41f; GSI ไม่มีแพตช์เกมสด");
  assert.equal(liveCopy("en").pinnedPanels.roshanPatchMismatch("7.42", "7.41f"),
    "ALERT-008 rule label 7.42 differs from replay patch 7.41f; live game patch is not exposed by GSI.");
  assert.deepEqual([ROSHAN_PIT_SPOTS.x.worldX, ROSHAN_PIT_SPOTS.x.worldY], [-3192, 2392]);
  assert.deepEqual([ROSHAN_PIT_SPOTS.y.worldX, ROSHAN_PIT_SPOTS.y.worldY], [2864, -2768]);
});

test("agent orb reports real output level when supplied, playback activity when no meter exists, and respects reduced motion", () => {
  assert.deepEqual(deriveAgentOrbMotion({ outputLevel: 0.42, playbackActive: true, reducedMotion: false, visible: true }),
    { source: "level", level: 0.42, motion: "playing", animate: true });
  assert.deepEqual(deriveAgentOrbMotion({ outputLevel: null, playbackActive: true, reducedMotion: false, visible: true }),
    { source: "playback", level: null, motion: "playing", animate: true });
  assert.deepEqual(deriveAgentOrbMotion({ outputLevel: 0.8, playbackActive: true, reducedMotion: true, visible: true }),
    { source: "level", level: 0.8, motion: "static", animate: false });
  assert.equal(deriveAgentOrbMotion({ outputLevel: null, playbackActive: true, reducedMotion: false, visible: false }).animate, false);
});

test("river spots carry the bounty timer only for the 0:00 spawn", () => {
  const isRiver = (spot: { x: number; y: number }) => RUNE_SPOTS.power_rune.some(power => power.x === spot.x && power.y === spot.y);
  const bounty = (occurrence: number | undefined) => ({ objective: "bounty_rune" as const, text: "4m", mode: "countdown" as const, remaining: 200, patch_version: "7.42",
    ...(occurrence === undefined ? {} : { occurrence_seconds: occurrence }) });
  const power = { objective: "power_rune" as const, text: "2m", mode: "countdown" as const, remaining: 100, patch_version: "7.42", occurrence_seconds: 360 };

  assert.equal(spotLabels([{ ...bounty(0), remaining: 55, text: "55" }]).length, 4, "before 0:00 all four spots count down to the opening bounty");

  const later = spotLabels([bounty(240), power]);
  const laterBounty = later.filter(spot => spot.labels.some(label => label.objective === "bounty_rune"));
  assert.equal(laterBounty.length, 2, "after 0:00 the bounty timer stays on the two jungle spots");
  assert.ok(laterBounty.every(spot => !isRiver(spot)));
  for (const spot of later.filter(isRiver)) {
    assert.deepEqual(spot.labels.map(label => label.objective), ["power_rune"], "river spots show only the power rune timer");
  }

  assert.ok(spotLabels([bounty(undefined)]).every(spot => !isRiver(spot)), "an unknown occurrence does not claim a river bounty");

  const spawnedLater = countdownLabel({ objective: "bounty_rune", occurrence_seconds: 480, last_occurrence_seconds: 240, lead_s: [] }, 242);
  assert.equal(spawnedLater?.occurrence_seconds, 240);
  assert.ok(spotLabels(spawnedLater ? [spawnedLater] : []).every(spot => !isRiver(spot)));
  const spawnedOpening = countdownLabel({ objective: "bounty_rune", occurrence_seconds: 180, last_occurrence_seconds: 0, lead_s: [] }, 2);
  assert.equal(spotLabels(spawnedOpening ? [spawnedOpening] : []).length, 4, "the brief 0:00 spawned pulse shows at all four spots");
});

test("one rune timer per map spot: the sooner one shows, then the next after it passes; other spots are unaffected", () => {
  const mk = (objective: "power_rune" | "bounty_rune", remaining: number, occurrence: number) => ({
    objective, text: String(remaining), mode: "countdown" as const, remaining, patch_version: "7.42", occurrence_seconds: occurrence });
  const river = RUNE_SPOTS.power_rune[0];
  const atRiver = (labels: ReturnType<typeof mk>[]) =>
    spotLabels(labels).find(spot => spot.x === river.x && spot.y === river.y)?.labels.map(label => `${label.objective}:${label.remaining}`);
  assert.deepEqual(atRiver([mk("power_rune", 381, 480), mk("bounty_rune", 21, 0)]), ["bounty_rune:21"], "bounty due first hides the later power timer");
  assert.deepEqual(atRiver([mk("power_rune", 381, 480), { ...mk("bounty_rune", 0, 0), text: null, mode: "spawned" as never }]), ["bounty_rune:0"], "a spawned pulse stays the single label");
  assert.deepEqual(atRiver([mk("power_rune", 360, 480)]), ["power_rune:360"], "after the bounty passes the power timer begins");
  assert.deepEqual(atRiver([mk("power_rune", 30, 120), mk("bounty_rune", 30, 120)]), ["power_rune:30"], "ties break by power, bounty, wisdom, lotus order");
  const all = spotLabels([mk("power_rune", 381, 480), mk("bounty_rune", 21, 0)]);
  assert.ok(all.every(spot => spot.labels.length === 1), "never two numbers on one spot");
  const jungle = RUNE_SPOTS.bounty_rune.find(b => !RUNE_SPOTS.power_rune.some(p => p.x === b.x && p.y === b.y))!;
  assert.deepEqual(all.find(spot => spot.x === jungle.x && spot.y === jungle.y)?.labels.map(l => l.objective), ["bounty_rune"], "a spot with a single rune is unaffected");
});
