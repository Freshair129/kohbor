// Last-seen enemy marks on the Live minimap (UI-027, DEC-MINIMAP-LAST-SEEN-20261206).
//
// Pure model. The host tracker (crates/kohbor-gsi/src/last_seen.rs) owns the rules: roster, visibility, game-clock age,
// fade steps, removal and the world-to-image transform. This module only validates what the host publishes and turns it
// into drawable marks. Nothing here is written to storage except the on/off boolean; no position or age is persisted.
//
// Fixed before testing (owner decision): fade steps at 15 s and 30 s, removal at 60 s, default on.

// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { displayHeroName } from "../deck/heroName.ts";

export const LAST_SEEN_PREF_KEY = "kohbor.live.last-seen-enemies";
export const LAST_SEEN_PREF_EVENT = "kohbor:last-seen-enemies";
export const LAST_SEEN_DEFAULT_ENABLED = true;
/** A read model older than this (wall time since it was received) is not drawn; the host re-sends it every second. */
export const LAST_SEEN_RECEIVED_MAX_MS = 2_000;
export const LAST_SEEN_POLL_MS = 1_000;
export const LAST_SEEN_MAX_AGE_S = 60;

export type LastSeenAvailability =
  | "fresh" | "setting_off" | "not_in_progress" | "stale_source" | "own_team_unknown" | "clock_untrusted" | "minimap_unknown";

const AVAILABILITY: readonly string[] = [
  "fresh", "setting_off", "not_in_progress", "stale_source", "own_team_unknown", "clock_untrusted", "minimap_unknown",
];

export interface LastSeenMark {
  unitname: string;
  /** Fraction of the map image, 0 to 1, x to the right. */
  x: number;
  /** Fraction of the map image, 0 to 1, y downwards. */
  y: number;
  /** Whole game seconds since the hero was last listed by the game. */
  age_s: number;
  fade: 0 | 1 | 2;
  ambiguous: boolean;
}

export interface LastSeenReadModel {
  availability: LastSeenAvailability;
  game_clock_s: number | null;
  calibration: { id: string; patch: string; map_build: string | null; verified: boolean } | null;
  marks: LastSeenMark[];
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : null;
}

function exactKeys(value: Record<string, unknown>, allowed: readonly string[]): boolean {
  const keys = Object.keys(value);
  return keys.length === allowed.length && keys.every(key => allowed.includes(key));
}

const UNITNAME = /^npc_dota_hero_[a-z0-9_]{1,50}$/;

/** Strict parse of the host read model. Anything unexpected is `null`, which draws nothing. */
export function parseLastSeenReadModel(value: unknown): LastSeenReadModel | null {
  const root = record(value);
  if (!root || !exactKeys(root, ["schema_version", "availability", "game_clock_s", "calibration", "marks"])
    || root.schema_version !== 1 || typeof root.availability !== "string" || !AVAILABILITY.includes(root.availability)) return null;
  const clock = root.game_clock_s;
  if (clock !== null && (typeof clock !== "number" || !Number.isSafeInteger(clock))) return null;
  let calibration: LastSeenReadModel["calibration"] = null;
  if (root.calibration !== null) {
    const raw = record(root.calibration);
    if (!raw || !exactKeys(raw, ["id", "patch", "map_build", "verified"]) || typeof raw.id !== "string"
      || typeof raw.patch !== "string" || (raw.map_build !== null && typeof raw.map_build !== "string")
      || typeof raw.verified !== "boolean") return null;
    calibration = { id: raw.id, patch: raw.patch, map_build: raw.map_build as string | null, verified: raw.verified };
  }
  if (!Array.isArray(root.marks) || root.marks.length > 5) return null;
  const marks: LastSeenMark[] = [];
  const seen = new Set<string>();
  for (const item of root.marks) {
    const mark = record(item);
    if (!mark || !exactKeys(mark, ["unitname", "x", "y", "age_s", "fade", "ambiguous"])
      || typeof mark.unitname !== "string" || !UNITNAME.test(mark.unitname) || seen.has(mark.unitname)
      || typeof mark.x !== "number" || !(mark.x >= 0 && mark.x <= 1)
      || typeof mark.y !== "number" || !(mark.y >= 0 && mark.y <= 1)
      || typeof mark.age_s !== "number" || !Number.isSafeInteger(mark.age_s) || mark.age_s < 0 || mark.age_s >= LAST_SEEN_MAX_AGE_S
      || (mark.fade !== 0 && mark.fade !== 1 && mark.fade !== 2)
      || typeof mark.ambiguous !== "boolean") return null;
    seen.add(mark.unitname);
    marks.push({ unitname: mark.unitname, x: mark.x, y: mark.y, age_s: mark.age_s, fade: mark.fade, ambiguous: mark.ambiguous });
  }
  return {
    availability: root.availability as LastSeenAvailability,
    game_clock_s: clock as number | null,
    calibration,
    marks,
  };
}

export interface ReceivedLastSeen { model: LastSeenReadModel; receivedAtMs: number }

export interface LastSeenInput {
  enabled: boolean;
  received: ReceivedLastSeen | null;
  nowMs: number;
  /** Hero portrait lookup from the per-build dataset (dotaIcon("hero", unitname)); null when the dataset lacks the hero. */
  portrait: (unitname: string) => string | null;
}

export interface LastSeenMarkView {
  key: string;
  unitname: string;
  left: string;
  top: string;
  fade: 0 | 1 | 2;
  ambiguous: boolean;
  ageText: string;
  portrait: string | null;
  chip: string;
  label: string;
  title: string;
}

/** Whole seconds with the Thai unit, e.g. "12 วิ". */
export function ageText(ageSeconds: number, locale: "th" | "en"): string {
  return `${ageSeconds} ${locale === "th" ? "วิ" : "s"}`;
}

/** Kohbor's own short-name chip: initials of a multi-word name, else its first three letters. */
export function shortNameChip(unitname: string): string {
  const name = displayHeroName(unitname)?.name ?? unitname;
  const words = name.replace(/[^A-Za-z0-9' -]/g, "").split(/[\s-]+/).filter(Boolean);
  if (words.length >= 2) return words.slice(0, 3).map(word => word.charAt(0)).join("").toUpperCase();
  const single = (words[0] ?? name).replace(/[^A-Za-z0-9]/g, "");
  return single.slice(0, 3).toUpperCase() || "?";
}

function percent(fraction: number): string {
  return `${Math.round(fraction * 10_000) / 100}%`;
}

export const lastSeenCopy = (locale: "th" | "en") => locale === "th" ? {
  setting: "แสดงตำแหน่งศัตรูล่าสุดบนแผนที่",
  settingHelp: "แสดงจุดที่เห็นศัตรูครั้งล่าสุดบนแผนที่ย่อ พร้อมเวลาในเกม ไม่ใช่ตำแหน่งปัจจุบัน ข้อมูลอยู่ในหน่วยความจำเฉพาะแมตช์นี้และไม่ถูกบันทึก",
  legend: "ตำแหน่งล่าสุดที่เห็น (ไม่ใช่ตำแหน่งปัจจุบัน)",
  layer: "ตำแหน่งศัตรูล่าสุดที่เห็น",
  markLabel: (hero: string, age: string, ambiguous: boolean) =>
    `${hero} · เห็นล่าสุดเมื่อ ${age}${ambiguous ? " · ตำแหน่งไม่แน่ชัด (อาจเป็นภาพลวง)" : ""}`,
} : {
  setting: "Show last-seen enemy positions on the map",
  settingHelp: "Marks where each enemy was last listed by the game, with its game-time age. It is not a current position. Kept in memory for this match only and never saved.",
  legend: "Last seen, not the current position",
  layer: "Last-seen enemy positions",
  markLabel: (hero: string, age: string, ambiguous: boolean) =>
    `${hero} · last seen ${age} ago${ambiguous ? " · position uncertain (possible illusion)" : ""}`,
};

/**
 * What to draw now. Marks are drawn only while the setting is on, the host says the data is fresh and a recent read model
 * has arrived. Ages come from the game clock in the host; nothing here counts wall time into an age.
 */
export function deriveLastSeenMarks(input: LastSeenInput, locale: "th" | "en"): LastSeenMarkView[] {
  const { enabled, received, nowMs, portrait } = input;
  if (!enabled || !received) return [];
  if (received.model.availability !== "fresh") return [];
  // A tick that was taken a few milliseconds before the read model arrived counts as no time elapsed.
  if (!Number.isFinite(nowMs) || nowMs - received.receivedAtMs > LAST_SEEN_RECEIVED_MAX_MS) return [];
  const text = lastSeenCopy(locale);
  return received.model.marks.map(mark => {
    const age = ageText(mark.age_s, locale);
    const hero = displayHeroName(mark.unitname)?.name ?? mark.unitname;
    const label = text.markLabel(hero, age, mark.ambiguous);
    return {
      key: mark.unitname,
      unitname: mark.unitname,
      left: percent(mark.x),
      top: percent(mark.y),
      fade: mark.fade,
      ambiguous: mark.ambiguous,
      ageText: age,
      portrait: portrait(mark.unitname),
      chip: shortNameChip(mark.unitname),
      label,
      title: label,
    };
  });
}

// ---- The on/off setting: one boolean, per device, like the other Live display preferences ----

export function readLastSeenEnabled(storage: Pick<Storage, "getItem"> | null | undefined): boolean {
  try {
    const raw = storage?.getItem(LAST_SEEN_PREF_KEY);
    if (raw === "0") return false;
    if (raw === "1") return true;
  } catch { /* A blocked store falls back to the default. */ }
  return LAST_SEEN_DEFAULT_ENABLED;
}

export function writeLastSeenEnabled(storage: Pick<Storage, "setItem"> | null | undefined, enabled: boolean): boolean {
  try { storage?.setItem(LAST_SEEN_PREF_KEY, enabled ? "1" : "0"); } catch { /* The in-memory choice still applies. */ }
  return enabled;
}
