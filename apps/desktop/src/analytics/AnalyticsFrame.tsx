import { useEffect, useRef, useState } from "react";
import type { Locale } from "../copy";
import { BUNDLED } from "../replay/bundledIcons";
import { iconResolver } from "../replay/matchBundle";
import {
  ANALYTICS_SECTIONS, MATCH_TABS, NOT_OPEN_EN, NOT_OPEN_TH, PERSPECTIVES, SOURCE_REPLAY_FILE, UNKNOWN_MARK, phasePresets,
  type MatchTabId, type Perspective, type SectionId,
} from "./matchPageModel.mjs";
import "./analyticsP01.css";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
const heroIcon = iconResolver(BUNDLED.icons);
export const notOpenText = (locale: Locale) => t(locale, `${NOT_OPEN_TH} / ${NOT_OPEN_EN}`, `${NOT_OPEN_EN} / ${NOT_OPEN_TH}`);
export const clockText = (seconds: number | null | undefined) => {
  if (typeof seconds !== "number" || !Number.isFinite(seconds) || seconds < 0) return UNKNOWN_MARK;
  const total = Math.floor(seconds);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
};

/** UI-028: one row with Home, Matches, Profile, Heroes and Visual Lab. An unbuilt section is disabled and says so. */
export function SectionBar({ locale, section, onSection }: { locale: Locale; section: SectionId; onSection: (id: SectionId) => void }) {
  return <nav className="a01-sections" aria-label={t(locale, "ส่วนของ Analytics", "Analytics sections")}>
    {ANALYTICS_SECTIONS.map(item => <button key={item.id} type="button" className="a01-section" data-section={item.id}
      aria-current={section === item.id ? "page" : undefined} aria-disabled={!item.built} data-not-open={!item.built}
      title={item.built ? undefined : notOpenText(locale)}
      aria-label={item.built ? t(locale, item.th, item.en) : `${t(locale, item.th, item.en)} — ${notOpenText(locale)}`}
      onClick={() => { if (item.built) onSection(item.id); }}>
      {t(locale, item.th, item.en)}
    </button>)}
    <span className="a01-privacy" role="note" title={t(locale, "Analytics อ่านรีเพลย์และประวัติในเครื่องเท่านั้น ไม่ส่งข้อมูลออก", "Analytics reads local replays and history only; nothing leaves the device")}>
      {t(locale, "เฉพาะในเครื่อง", "Local only")}
    </span>
  </nav>;
}

export function SourceBadge({ locale }: { locale: Locale }) {
  return <span className="a01-source" data-source={SOURCE_REPLAY_FILE.id}>{t(locale, SOURCE_REPLAY_FILE.th, SOURCE_REPLAY_FILE.en)}</span>;
}

/** Empty, parse and missing-field states: one reason, an optional hint on what the user can do, and at most one action. */
export function StateNote({ reason, hint, actionLabel, onAction }: { reason: string; hint?: string; actionLabel?: string; onAction?: () => void }) {
  return <div className="a01-state" role="status">
    <i className="a01-state-mark" aria-hidden="true">i</i>
    <p className="a01-state-text"><span>{reason}</span>{hint && <small>{hint}</small>}</p>
    {actionLabel && onAction && <button type="button" onClick={onAction}>{actionLabel}</button>}
  </div>;
}

/** UI-029: ten tabs in STRATZ order. Unbuilt tabs are disabled and open nothing. */
export function MatchTabBar({ locale, tab, onTab }: { locale: Locale; tab: MatchTabId; onTab: (id: MatchTabId) => void }) {
  const refs = useRef(new Map<string, HTMLButtonElement>());
  const move = (event: React.KeyboardEvent, index: number) => {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft" && event.key !== "Home" && event.key !== "End") return;
    event.preventDefault();
    const open = MATCH_TABS.map((item, i) => (item.built ? i : -1)).filter(i => i >= 0);
    const at = open.indexOf(index);
    const next = event.key === "Home" ? open[0]! : event.key === "End" ? open[open.length - 1]! : open[(at + (event.key === "ArrowRight" ? 1 : -1) + open.length) % open.length]!;
    refs.current.get(MATCH_TABS[next]!.id)?.focus();
  };
  return <div className="a01-tabs" role="tablist" aria-label={t(locale, "แท็บของแมตช์", "Match tabs")}>
    {MATCH_TABS.map((item, index) => <button key={item.id} type="button" role="tab" id={`a01-tab-${item.id}`}
      ref={element => { if (element) refs.current.set(item.id, element); }}
      aria-selected={tab === item.id} aria-disabled={!item.built} aria-controls="a01-tabpanel" tabIndex={tab === item.id ? 0 : -1}
      data-not-open={!item.built} title={item.built ? `${item.digit}` : notOpenText(locale)}
      aria-label={item.built ? t(locale, item.th, item.en) : `${t(locale, item.th, item.en)} — ${notOpenText(locale)}`}
      onKeyDown={event => move(event, index)} onClick={() => { if (item.built) onTab(item.id); }}>
      {t(locale, item.th, item.en)}
    </button>)}
  </div>;
}

export interface HeaderHero { id: string; hero: string; side: "radiant" | "dire"; slot: number }
export interface HeaderFacts {
  winner: "radiant" | "dire" | null;
  kills: { radiant: number | null; dire: number | null };
  durationSeconds: number | null;
  patch: string | null;
  dateText: string | null;
}

/** Header band: both teams' hero portraits, score, duration, patch, date and winner, with the own hero marked. */
export function MatchHeaderBand({ locale, heroes, facts, ownHeroId }: { locale: Locale; heroes: readonly HeaderHero[]; facts: HeaderFacts; ownHeroId: string | null }) {
  const team = (side: "radiant" | "dire") => heroes.filter(hero => hero.side === side).sort((a, b) => a.slot - b.slot);
  const score = (value: number | null) => (value === null ? UNKNOWN_MARK : String(value));
  const winnerText = facts.winner === "radiant" ? t(locale, "Radiant ชนะ", "Radiant won") : facts.winner === "dire" ? t(locale, "Dire ชนะ", "Dire won") : t(locale, "— ไม่ทราบผล", "— result unknown");
  const side = (name: "radiant" | "dire") => <div className="a01-header-team" data-side={name} aria-label={name === "radiant" ? "Radiant" : "Dire"}>
    {team(name).map(hero => <span key={hero.id} className="a01-portrait" data-own={hero.id === ownHeroId} title={`${hero.hero}${hero.id === ownHeroId ? ` · ${t(locale, "ฮีโร่ของฉัน", "my hero")}` : ""}`}>
      <img src={heroIcon("hero", hero.id.replace("npc_dota_hero_", ""))} alt={hero.hero} />
      {hero.id === ownHeroId && <i aria-hidden="true">★</i>}
    </span>)}
    {team(name).length === 0 && <span className="a01-unknown">{UNKNOWN_MARK}</span>}
  </div>;
  return <header className="a01-header" aria-label={t(locale, "สรุปแมตช์", "Match header")}>
    {side("radiant")}
    <div className="a01-header-facts">
      <strong className="a01-score"><span data-side="radiant">{score(facts.kills.radiant)}</span><span aria-hidden="true" className="a01-score-sep">:</span><span data-side="dire">{score(facts.kills.dire)}</span></strong>
      <span className="a01-meta">
        <span className="a01-meta-win" data-winner={facts.winner ?? "unknown"}>{winnerText}</span>
        <span>{clockText(facts.durationSeconds)}</span>
        <span>{facts.patch ?? t(locale, "ไม่ทราบแพตช์", "patch unknown")}</span>
        <span>{facts.dateText ?? UNKNOWN_MARK}</span>
      </span>
    </div>
    {side("dire")}
  </header>;
}

const PERSPECTIVE_TEXT: Record<Perspective, [string, string]> = {
  me: ["ฉัน", "Me"], my_team: ["ทีมฉัน", "My team"], enemy: ["ศัตรู", "Enemy"], all: ["ทั้งหมด", "All"],
};

/** One perspective and one selection of heroes (ten chips in two team rows) shared by every tab. */
export function PerspectiveBar({ locale, perspective, onPerspective, heroes, selected, onToggle, ownKnown }: {
  locale: Locale; perspective: Perspective; onPerspective: (value: Perspective) => void;
  heroes: readonly HeaderHero[]; selected: readonly string[]; onToggle: (id: string) => void; ownKnown: boolean;
}) {
  const sideName = (side: "radiant" | "dire") => (side === "radiant" ? "Radiant" : "Dire");
  const row = (side: "radiant" | "dire") => <div className="a01-chip-row" data-side={side} role="group" aria-label={sideName(side)}>
    <span className="a01-chip-label" aria-hidden="true">{sideName(side)}</span>
    {heroes.filter(hero => hero.side === side).sort((a, b) => a.slot - b.slot).map(hero => {
      const on = selected.includes(hero.id);
      return <button key={hero.id} type="button" className="a01-chip" aria-pressed={on} data-side={side} onClick={() => onToggle(hero.id)} title={hero.hero}>
        <span aria-hidden="true" className="a01-chip-shape" data-shape={side === "radiant" ? "ring" : "diamond"} />
        {hero.hero.replace("npc_dota_hero_", "")}
      </button>;
    })}
  </div>;
  return <div className="a01-perspective">
    <div className="a01-seg" role="group" aria-label={t(locale, "มุมมอง", "Perspective")}>
      {PERSPECTIVES.map(item => {
        const needsOwn = (item === "me" || item === "my_team" || item === "enemy") && !ownKnown;
        return <button key={item} type="button" aria-pressed={perspective === item} disabled={needsOwn}
          title={needsOwn ? t(locale, "ยังไม่ทราบฮีโร่ของฉันในแมตช์นี้", "Own hero unknown for this match") : undefined}
          onClick={() => onPerspective(item)}>{t(locale, PERSPECTIVE_TEXT[item][0], PERSPECTIVE_TEXT[item][1])}</button>;
      })}
    </div>
    <div className="a01-chips" aria-label={t(locale, "ฮีโร่ที่เลือก", "Selected heroes")}>{row("radiant")}{row("dire")}</div>
  </div>;
}

export interface ScrubberTick { time: number; kind: "kill" | "building" | "roshan" | "tormentor" | "rune"; label: string }

/** Scrubber anchored at the bottom: clock, play, range brush, phase presets and event ticks. */
export function MatchScrubber({ locale, start, end, time, onSeek, range, onRange, ticks }: {
  locale: Locale; start: number; end: number; time: number; onSeek: (seconds: number) => void;
  range: [number, number] | null; onRange: (range: [number, number] | null) => void; ticks: readonly ScrubberTick[];
}) {
  const [playing, setPlaying] = useState(false);
  const timeRef = useRef(time);
  timeRef.current = time;
  useEffect(() => {
    if (!playing) return undefined;
    const id = window.setInterval(() => {
      const next = timeRef.current + 10;
      if (next >= end) { onSeek(end); setPlaying(false); } else onSeek(next);
    }, 1000);
    return () => window.clearInterval(id);
  }, [playing, end, onSeek]);
  const span = Math.max(1, end - start);
  const pct = (seconds: number) => Math.max(0, Math.min(100, ((seconds - start) / span) * 100));
  const presets = phasePresets(end);
  const from = range?.[0] ?? start;
  const to = range?.[1] ?? end;
  const clampSeconds = (value: number) => Math.max(start, Math.min(end, value));
  return <footer className="a01-scrubber" aria-label={t(locale, "แถบเวลา", "Time scrubber")}>
    <button type="button" className="a01-play" aria-pressed={playing} onClick={() => setPlaying(on => !on)}>{playing ? t(locale, "หยุด", "Pause") : t(locale, "เล่น", "Play")}</button>
    <output className="a01-clock">{clockText(time)} / {clockText(end)}</output>
    <div className="a01-track">
      <input type="range" min={start} max={end} step={1} value={clampSeconds(time)} aria-label={t(locale, "เวลาในแมตช์", "Match time")}
        onChange={event => onSeek(Number(event.currentTarget.value))} />
      {range && <span className="a01-brush" style={{ left: `${pct(range[0])}%`, width: `${pct(range[1]) - pct(range[0])}%` }} aria-hidden="true" />}
      <div className="a01-ticks">{ticks.filter(tick => tick.time >= start && tick.time <= end).map((tick, index) => <button key={`${tick.kind}-${index}`} type="button"
        className="a01-tick" data-kind={tick.kind} style={{ left: `${pct(tick.time)}%` }} title={`${clockText(tick.time)} ${tick.label}`}
        aria-label={`${tick.label} ${clockText(tick.time)}`} onClick={() => onSeek(tick.time)}>{tick.kind === "kill" ? "†" : tick.kind === "building" ? "▣" : "◆"}</button>)}</div>
    </div>
    <div className="a01-brush-controls" role="group" aria-label={t(locale, "ช่วงเวลา", "Time range")}>
      <label>{t(locale, "จาก", "From")}<input type="number" min={0} max={Math.floor(end / 60)} value={Math.floor(from / 60)}
        onChange={event => { const next = clampSeconds(Number(event.currentTarget.value) * 60); onRange([next, Math.max(to, Math.min(end, next + 60))]); }} />m</label>
      <label>{t(locale, "ถึง", "To")}<input type="number" min={1} max={Math.ceil(end / 60)} value={Math.ceil(to / 60)}
        onChange={event => { const next = clampSeconds(Number(event.currentTarget.value) * 60); onRange([Math.min(from, Math.max(start, next - 60)), next]); }} />m</label>
      {presets.map(preset => {
        const bounds: [number, number] | null = preset.range ? [clampSeconds(preset.range.from), clampSeconds(preset.range.to ?? end)] : null;
        return <button key={preset.id} type="button" disabled={bounds === null || bounds[1] <= bounds[0]}
          aria-pressed={!!range && !!bounds && range[0] === bounds[0] && range[1] === bounds[1]}
          onClick={() => bounds && onRange(bounds)}>{t(locale, preset.th, preset.en)}</button>;
      })}
      <button type="button" disabled={!range} onClick={() => onRange(null)}>{t(locale, "ทั้งแมตช์", "Whole match")}</button>
    </div>
  </footer>;
}
