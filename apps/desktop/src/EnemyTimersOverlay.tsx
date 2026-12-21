import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { MouseEvent, ReactElement } from "react";
import { cellBadge, cellTitle, clickAction, contextAction, estimateMarker, nextLevel, slotPresentation, timerCell } from "./enemyTimersModel.mjs";

export type EnemyTimerAbility = "ult" | "bkb";
export type EnemyLevelSource = "manual" | "scoreboard" | "default";
export type EnemyTimerRow = { slot: number; heroId: string | null; ult_icon?: string | null; ult: number | null; bkb: number | null; level: number; level_source?: EnemyLevelSource };
export type RunningTimer = { slot: number; kind: EnemyTimerAbility; remaining_s: number; state: "running" | "estimated_ready"; source?: "tap" | "user_reported" };

function TimerGlyph({ kind }: { kind: EnemyTimerAbility }) {
  const paths: Record<EnemyTimerAbility, string> = {
    ult: "M9 1.5 11.2 6.8 17 7.3 12.6 11.1 14 16.8 9 13.8 4 16.8 5.4 11.1 1 7.3 6.8 6.8Z",
    bkb: "M9 1 15.5 3.4 14.8 10.8 9 16.8 3.2 10.8 2.5 3.4Z",
  };
  return <svg aria-hidden="true" viewBox="0 0 18 18" width="15" height="15" focusable="false"><path d={paths[kind]} fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" /></svg>;
}

const iconCache = new Map<string, string | null>();

/** Game icon read from the installed Dota files by the host; falls back to the drawn glyph when unavailable. */
function GameIcon({ kind, id, fallback }: { kind: "ability" | "item"; id: string | null | undefined; fallback: ReactElement }) {
  const key = id ? `${kind}:${id}` : "";
  const [src, setSrc] = useState<string | null>(key ? iconCache.get(key) ?? null : null);
  useEffect(() => {
    if (!key || !id) return;
    if (iconCache.has(key)) { setSrc(iconCache.get(key) ?? null); return; }
    let stopped = false;
    invoke<{ mime: string; base64: string } | null>("timer_icon", { kind, id }).then((icon) => {
      const url = icon ? `data:${icon.mime};base64,${icon.base64}` : null;
      iconCache.set(key, url);
      if (!stopped) setSrc(url);
    }).catch(() => { iconCache.set(key, null); });
    return () => { stopped = true; };
  }, [key, kind, id]);
  return src ? <img className="enemy-timer-art" src={src} alt="" draggable={false} /> : fallback;
}

export type CooldownEstimate = { estimated?: boolean; tableBuild?: number | null; installedBuild?: number | null; tableSource?: string | null };

export function EnemyTimersOverlay({ rows, timers, estimate, onStart, onSetLevel, onReset }: {
  rows: EnemyTimerRow[]; timers: RunningTimer[]; estimate?: CooldownEstimate; onStart: (slot: number, kind: EnemyTimerAbility, level?: number) => void;
  onSetLevel: (slot: number, level: number) => void; onReset: (slot: number, kind: EnemyTimerAbility) => void;
}) {
  const marker = estimateMarker(estimate ?? {});
  return <main className={`enemy-timers-strip${marker ? " is-estimated" : ""}`} aria-label={marker ? `ตัวจับเวลาศัตรู · ${marker.title}` : "ตัวจับเวลาศัตรู"} onContextMenu={(event) => event.preventDefault()}>
    {Array.from({ length: 5 }, (_, index) => rows.find((item) => item.slot === index) ?? { slot: index, heroId: null, ult: null, bkb: null, ult_icon: null, level: 1, level_source: "default" as const }).map((row) => {
      const slot = slotPresentation(row);
      // An unknown hero keeps its column (same geometry) but renders flat: no buttons, no hover, a "?" marker.
      if (!slot.known) return <section className={slot.className} key={row.slot} aria-label={slot.label}><span className="enemy-timer-unknown" aria-hidden="true">{slot.marker}</span></section>;
      return <section className={slot.className} key={row.slot} aria-label={slot.label}>
      {(["ult", "bkb"] as const).map((kind) => {
        const cooldown = row[kind];
        const timer = timers.find((item) => item.slot === row.slot && item.kind === kind) ?? null;
        const cell = timerCell({ cooldown, timer });
        const info = { kind, cell, level: row.level, source: row.level_source, estimatedFromBuild: marker ? estimate?.tableBuild : null, timerSource: timer?.source, tableSource: estimate?.tableSource };
        const title = cellTitle(info);
        // Left click starts only an idle or expired timer. A running timer ignores it; right click cancels it.
        return <button className={`enemy-timer-icon is-${cell.state}`} key={kind} type="button" disabled={!cell.enabled}
          aria-label={`${kind.toUpperCase()} ศัตรู ${row.slot + 1}: ${title}`} title={title}
          onContextMenu={(event) => {
            event.preventDefault();
            const action = contextAction({ kind, cell });
            if (action === "reset") onReset(row.slot, kind);
            else if (action === "cycle-level") onSetLevel(row.slot, nextLevel(row.level));
          }}
          onClick={() => { if (clickAction(cell) === "start") onStart(row.slot, kind, kind === "ult" ? row.level : undefined); }}>
          <span aria-hidden="true" className="enemy-timer-art-wrap"><GameIcon kind={kind === "ult" ? "ability" : "item"} id={kind === "ult" ? row.ult_icon : "black_king_bar"} fallback={<TimerGlyph kind={kind} />} /></span>
          <small>{cellBadge(info)}</small>
        </button>;
      })}
    </section>;
    })}
  </main>;
}
