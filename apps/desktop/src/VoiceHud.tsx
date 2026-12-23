import { useEffect, useMemo, useRef, useState } from "react";
import type { Locale } from "./copy";
import { voiceInvoke } from "./runtime";
import {
  BUDGET_MS, budgetRows, clampLevel, createVoiceHudController, DEFAULT_PTT_KEY, deriveTurn, dockChip, dockExpanded, dockHidden,
  eventLogRows, failureLine, formatMs, formatSeconds, isBusy, pollIntervalMs, resultView, sameAsClosed, STEP_IDS, VOICE_HUD_COPY,
  type DockTone, type PipelineStep, type TurnView, type VoiceLive,
} from "./voiceHudModel";
import { createVoiceController, VOICE_COPY, type LastTurn, type VoiceStatus } from "./voiceModel";
import "./voiceHud.css";

/** The status the player closed the dock on; kept so it stays closed after a restart. */
const CLOSED_KEY = "kohbor.voiceDock.closed";

function readClosed(): DockTone | null {
  try { return window.localStorage.getItem(CLOSED_KEY) as DockTone | null; } catch { return null; }
}

function writeClosed(tone: DockTone | null): void {
  try {
    if (tone === null) window.localStorage.removeItem(CLOSED_KEY); else window.localStorage.setItem(CLOSED_KEY, tone);
  } catch { /* storage refused: the dock stays closed for this run only */ }
}

const WAITING_STEPS: PipelineStep[] = STEP_IDS.map((id) => ({ id, state: "waiting", ms: null, over: false }));

/**
 * Always-on voice agent dock (bottom right, every page). It only reads: it never opens a microphone
 * and never changes consent. A press of the push-to-talk key shows here within a poll tick.
 */
export function VoiceHud({ locale, onOpenSettings }: { locale: Locale; onOpenSettings: () => void }) {
  const hud = useMemo(() => createVoiceHudController(voiceInvoke), []);
  const settings = useMemo(() => createVoiceController(voiceInvoke), []);
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const [live, setLive] = useState<VoiceLive | null>(null);
  const [lastTurn, setLastTurn] = useState<LastTurn | null>(null);
  const [binding, setBinding] = useState(DEFAULT_PTT_KEY);
  const [pinned, setPinned] = useState(false);
  const [dismissedTurn, setDismissedTurn] = useState<number | null>(null);
  const [endedAt, setEndedAt] = useState<{ turn: number; at: number } | null>(null);
  const [now, setNow] = useState(() => performance.now());
  const [closed, setClosed] = useState<DockTone | null>(readClosed);
  const seeded = useRef<number | null>(null);
  const latest = useRef({ status, live, expanded: false });

  const turn: TurnView | null = live ? deriveTurn(live) : null;
  const busy = live ? isBusy(live.state) : false;

  // Which turn ended and when, so the result stays up for a while. A turn already in the ring when the
  // window opens is history: it does not pop the panel open.
  useEffect(() => {
    if (!live) return;
    if (seeded.current === null) { seeded.current = busy ? live.turn - 1 : live.turn; if (!busy) return; }
    if (turn && turn.end !== null && !turn.active && seeded.current !== live.turn && endedAt?.turn !== live.turn) {
      setEndedAt({ turn: live.turn, at: performance.now() });
    }
  }, [live, turn, busy, endedAt]);

  const sinceEndMs = !busy && endedAt && live && endedAt.turn === live.turn ? now - endedAt.at : null;
  const dismissed = live !== null && dismissedTurn === live.turn;
  const expanded = dockExpanded({ busy, sinceEndMs, pinned, dismissed });
  latest.current = { status, live, expanded };

  // A new turn clears an earlier collapse; the panel opens for it again.
  useEffect(() => {
    if (live && dismissedTurn !== null && live.turn !== dismissedTurn) setDismissedTurn(null);
  }, [live, dismissedTurn]);

  // The key binding is read once (and refreshed when the key registration changes).
  useEffect(() => {
    let active = true;
    void settings.load().then((next) => { if (active && next.ptt?.binding) setBinding(next.ptt.binding); });
    return () => { active = false; };
  }, [settings, status?.ptt_registered]);

  // Polling: fast while a press is possible or a turn runs, slow otherwise, none while the window is hidden.
  useEffect(() => {
    let active = true;
    let timer: number | undefined;
    const tick = async () => {
      timer = undefined;
      const visible = document.visibilityState === "visible";
      if (visible) {
        const [nextStatus, nextLive, turnText] = await Promise.all([
          hud.loadStatus(), hud.loadLive(), latest.current.expanded ? hud.loadLastTurn() : Promise.resolve(null),
        ]);
        if (!active) return;
        setStatus(nextStatus);
        setLive(nextLive);
        setLastTurn(turnText);
        setNow(performance.now());
      }
      if (!active) return;
      const wait = pollIntervalMs({ visible, status: latest.current.status, live: latest.current.live });
      // Hidden: check again when the window shows (visibilitychange), plus a slow safety re-check.
      timer = window.setTimeout(() => void tick(), wait ?? 1_000);
    };
    const onVisible = () => {
      if (document.visibilityState === "visible" && timer !== undefined) { window.clearTimeout(timer); void tick(); }
    };
    document.addEventListener("visibilitychange", onVisible);
    void tick();
    return () => { active = false; if (timer !== undefined) window.clearTimeout(timer); document.removeEventListener("visibilitychange", onVisible); };
  }, [hud]);

  const tone = dockChip(status, locale, binding).tone;
  const hidden = dockHidden({ closed, tone, busy, expanded });

  // Another status than the one it was closed on: forget the choice, so the dock is back for good.
  useEffect(() => {
    if (closed !== null && !busy && !sameAsClosed(closed, tone)) { setClosed(null); writeClosed(null); }
  }, [closed, tone, busy]);

  if (hidden) return null;

  return (
    <VoiceHudView locale={locale} status={status} live={live} lastTurn={lastTurn} binding={binding} expanded={expanded}
      onExpand={() => { setPinned(true); setDismissedTurn(null); }}
      onCollapse={() => { setPinned(false); setDismissedTurn(live?.turn ?? 0); }}
      onOpenSettings={onOpenSettings}
      // Closing also collapses this turn, or a lingering result would keep the dock up.
      onClose={() => { setPinned(false); setDismissedTurn(live?.turn ?? 0); setClosed(tone); writeClosed(tone); }} />
  );
}

export interface VoiceHudViewProps {
  locale: Locale;
  status: VoiceStatus | null;
  live: VoiceLive | null;
  lastTurn: LastTurn | null;
  binding: string;
  expanded: boolean;
  onExpand: () => void;
  onCollapse: () => void;
  onOpenSettings: () => void;
  onClose: () => void;
}

/** The dock as pure markup of its inputs (rendered by tests and by the mock page with fixed data). */
export function VoiceHudView({ locale, status, live, lastTurn, binding, expanded, onExpand, onCollapse, onOpenSettings, onClose }: VoiceHudViewProps) {
  const copy = VOICE_HUD_COPY[locale];
  const busy = live ? isBusy(live.state) : false;
  const turn: TurnView | null = live ? deriveTurn(live) : null;
  const chip = dockChip(status, locale, binding);
  const headline = busy && live ? VOICE_COPY[locale].chipBusy[live.state as keyof typeof VOICE_COPY.th.chipBusy] ?? chip.text : chip.text;
  const tone = busy ? "busy" : chip.tone;
  // No close while a turn runs: the dock is what shows that the microphone is open.
  const close = tone === "busy" ? null : (
    <button type="button" className="voice-hud-close" aria-label={copy.close} title={copy.close} onClick={onClose}>×</button>
  );

  if (!expanded) {
    return (
      <div className="voice-hud" data-expanded="false" data-tone={tone} role="region" aria-label={copy.region}>
        <button type="button" className="voice-hud-chip" onClick={onExpand} title={headline} aria-label={`${copy.expand}: ${headline}`}>
          <span className="voice-hud-dot" aria-hidden="true" />
          <span className="voice-hud-chip-text">{headline}</span>
          <kbd>{binding}</kbd>
        </button>
        {close}
        {chip.needsSettings && (
          <button type="button" className="voice-hud-link" onClick={onOpenSettings}>{copy.openSettings}</button>
        )}
      </div>
    );
  }

  const steps = turn ? turn.steps : WAITING_STEPS;
  const failure = turn ? failureLine(turn, locale) : null;
  const result = resultView(lastTurn, locale);
  const rows = turn && !turn.active ? budgetRows(turn) : [];
  const level = live && live.state === "listening" ? clampLevel(live.live_mic_level) : 0;
  const log = live ? eventLogRows(live.events, locale) : [];

  return (
    <div className="voice-hud" data-expanded="true" data-tone={tone} role="region" aria-label={copy.region}>
      <header className="voice-hud-head">
        <span className="voice-hud-dot" aria-hidden="true" />
        <div className="voice-hud-headline">
          <strong>{copy.title} · {headline}</strong>
          {chip.hint && <small>{chip.hint}</small>}
        </div>
        <kbd title={copy.keyHint}>{binding}</kbd>
        <button type="button" className="voice-hud-fold" aria-label={copy.collapse} title={copy.collapse}
          onClick={onCollapse}>v</button>
        {close}
      </header>
      {chip.needsSettings && (
        <button type="button" className="voice-hud-link" onClick={onOpenSettings}>{copy.openSettings}</button>
      )}

      <ol className="voice-hud-steps" aria-live="off">
        {steps.map((step) => (
          <li key={step.id} data-step={step.id} data-state={step.state} data-over={step.over || undefined}>
            <span className="voice-hud-mark" aria-hidden="true" />
            <span className="voice-hud-step-name">{copy.steps[step.id]}</span>
            <span className="voice-hud-step-state">{copy.stepStates[step.state]}</span>
            <span className="voice-hud-ms">{step.state === "waiting" ? "" : step.id === "listen" && step.state === "active" ? copy.listenSeconds(formatSeconds(step.ms ?? 0)) : formatMs(step.ms)}</span>
            {step.id === "listen" && (step.state === "active" || (live?.state === "listening" && step.state !== "waiting")) && (
              <div className="voice-hud-meter" role="meter" aria-label={copy.micLevel} aria-valuemin={0} aria-valuemax={100} aria-valuenow={level}>
                <span style={{ width: `${level}%` }} />
              </div>
            )}
          </li>
        ))}
      </ol>
      {turn && (
        <p className="voice-hud-mic" data-open={!turn.micClosed || undefined}>
          {turn.micClosed ? copy.micClosed : copy.micOpen}
          {turn.end && ` · ${copy.ends[turn.end]}`}
        </p>
      )}
      {failure && (
        <p className="voice-hud-failure" role="alert">{copy.failureWhere} {failure.stage} {failure.reason}</p>
      )}

      {turn && !turn.active && (
        <section className="voice-hud-result" aria-label={copy.resultTitle}>
          {rows.length > 0 && (
            <table className="voice-hud-budgets">
              <caption>{copy.budgetTitle} · {copy.totalLabel} {formatMs(turn.totalMs)} / {formatMs(BUDGET_MS.turnCap)}</caption>
              <tbody>
                {rows.map((row) => (
                  <tr key={row.id} data-status={row.status}>
                    <th scope="row">{copy.budgetNames[row.id]}</th>
                    <td>{formatMs(row.ms)} / {formatMs(row.limit)}</td>
                    <td>{row.status === "ok" ? copy.budgetOk : row.status === "over" ? copy.budgetOver : copy.budgetPending}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {lastTurn ? (
            <div className="voice-hud-demo" data-voice-hud-text="">
              <strong>{copy.resultTitle}</strong>
              {result.micLine && <span>{result.micLine}</span>}
              {result.heard && <span>{VOICE_COPY[locale].lastTurnHeard}: {result.heard}</span>}
              <span>{VOICE_COPY[locale].lastTurnAnswer}: {result.answer ?? VOICE_COPY[locale].lastTurnPending}</span>
            </div>
          ) : (
            <small className="voice-hud-note">{copy.outsideDemo}</small>
          )}
        </section>
      )}

      <section className="voice-hud-providers" aria-label={copy.providersTitle}>
        <span title={copy.providers.stt}>{copy.providers.stt} <b data-v={status?.stt_model ?? "cold"}>{copy.model[status?.stt_model ?? "cold"]}</b></span>
        <span title={copy.providers.tts}>{copy.providers.tts} <b data-v={status?.tts_model ?? "cold"}>{copy.model[status?.tts_model ?? "cold"]}</b></span>
        <span>{copy.providers.answer} <b data-v={status?.answer ?? "unavailable"}>{copy.answerState[status?.answer ?? "unavailable"]}</b></span>
        <span title={copy.gameDataWhy}>{copy.providers.game} <b data-v={live?.game_data ?? "unknown"}>{copy.gameData[live?.game_data ?? "unknown"]}</b></span>
      </section>

      <section className="voice-hud-log" aria-label={copy.logTitle}>
        <h3>{copy.logTitle}</h3>
        {log.length === 0 ? <p>{copy.logEmpty}</p> : (
          <ul>
            {log.map((row) => (
              <li key={row.key} data-tone={row.tone}>
                <span className="voice-hud-log-ago">{row.ago}</span>
                <span>{row.label}</span>
                <span className="voice-hud-log-t">{row.inTurn ?? ""}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
