import { useEffect, useRef, useState } from "react";
import { onboardingCopy, reason, type Locale } from "../copy";
import type { useDotaLauncher } from "../steam/hooks";
import { deriveLaunchView, type SteamStatus } from "../steam/model";
import { ModeNote } from "./ModeNote";
import type { ChecklistScreen, ChecklistStep, RunEvent } from "./onboardingModel";
import { noteApplies, stepState } from "./setupChecklistModel";
import "./setupChecklist.css";

export interface SetupChecklistProps {
  locale: Locale;
  step: ChecklistStep;
  screen: ChecklistScreen;
  busy: boolean;
  failure: string | null;
  noteSeen: boolean;
  steamStatus: SteamStatus | null;
  launch: ReturnType<typeof useDotaLauncher>;
  onInstall: (replace: boolean) => void;
  onHide: () => void;
  onDone: () => void;
  onReport: () => void;
  onNoteSeen: () => void;
  send: (event: RunEvent) => void;
}

interface Action { label: string; run: () => void; primary?: boolean; disabled?: boolean }

/** The non-blocking checklist beside the page (SPEC-D §3). Every step completes from host facts only. */
export function SetupChecklist({ compact, ...props }: SetupChecklistProps & { compact: boolean }) {
  const { locale, step, screen, noteSeen, onNoteSeen, onHide } = props;
  const text = onboardingCopy[locale];
  const heading = useRef<HTMLHeadingElement | null>(null);
  const root = useRef<HTMLElement | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [noteReopened, setNoteReopened] = useState(false);
  const noteOpen = noteApplies(step) && (!noteSeen || noteReopened);

  // A compact checklist opens once by itself for the unread note; focus does not move.
  const autoOpened = useRef(false);
  useEffect(() => {
    if (!compact || autoOpened.current || noteSeen || !noteApplies(step)) return;
    autoOpened.current = true;
    setExpanded(true);
  }, [compact, noteSeen, step]);

  // One polite message per completed step, nothing on polling.
  const [announcement, setAnnouncement] = useState("");
  const previousStep = useRef(step);
  useEffect(() => {
    const before = previousStep.current;
    previousStep.current = step;
    if (before === step || before === "unknown" || step === "unknown") return;
    const order = (value: 1 | 2 | 3 | "done") => (value === "done" ? 4 : value);
    const completed = order(step) - 1;
    if (order(step) > order(before)) setAnnouncement(`✓ ${text.checklist.steps[completed - 1]}`);
  }, [step, text]);

  // If the pressed button disappeared, keep focus in the checklist.
  const hadFocus = useRef(false);
  useEffect(() => {
    if (hadFocus.current && document.activeElement === document.body) heading.current?.focus();
  }, [screen]);

  const open = !compact || expanded;
  const close = () => setExpanded(false);
  return (
    <aside ref={root} className="setup-checklist" data-compact={compact || undefined} data-open={open || undefined}
      aria-label={text.checklist.title}
      onFocus={() => { hadFocus.current = true; }}
      onBlur={(event) => { if (event.relatedTarget && !root.current?.contains(event.relatedTarget as Node)) hadFocus.current = false; }}
      onKeyDown={(event) => { if (event.key === "Escape" && compact && expanded) { event.stopPropagation(); close(); } }}>
      <span className="setup-sr" role="status">{announcement}</span>
      {compact && <ChecklistBar {...props} expanded={expanded} onToggle={() => setExpanded((value) => !value)} />}
      {open && (
        <ChecklistBody {...props} headingRef={heading} noteOpen={noteOpen}
          onOpenNote={() => setNoteReopened(true)}
          onGotIt={() => { setNoteReopened(false); onNoteSeen(); }}
          onHide={compact ? close : onHide} />
      )}
    </aside>
  );
}

function useActions({ locale, screen, busy, steamStatus, launch, onInstall, onHide, onDone, onReport, send }: SetupChecklistProps) {
  const text = onboardingCopy[locale];
  const launchView = deriveLaunchView(steamStatus, launch.state.pending || launch.state.awaitingStatus, locale);
  const start = { disabled: !launchView.enabled, run: () => { void launch.controller.launch(steamStatus); } };
  const install = (replace: boolean) => () => onInstall(replace);
  const actions: Record<ChecklistScreen, Action[]> = {
    install: [{ label: text.install.install, run: install(false), primary: true, disabled: busy }],
    conflict: [
      { label: text.conflict.replace, run: install(true), disabled: busy },
      { label: text.conflict.keep, run: onHide, disabled: busy },
    ],
    closed: [{ label: text.closed.start, run: start.run, primary: true, disabled: start.disabled }, { label: text.closed.useFirst, run: onHide }],
    running: [{ label: text.running.useFirst, run: onHide }],
    unknownDota: [],
    waiting: [{ label: text.waiting.noData, run: () => send({ type: "no_data_pressed" }) }],
    nodata: [{ label: text.nodata.reinstall, run: install(false), disabled: busy }, { label: text.nodata.report, run: onReport }],
    rejected: [{ label: text.rejected.reinstall, run: install(false), disabled: busy }, { label: text.rejected.report, run: onReport }],
    received: [{ label: text.received.done, run: onDone, primary: true }],
    hostlost: [{ label: text.hostlost.report, run: onReport }],
    unknown: [],
  };
  return { actions: actions[screen], start };
}

function ChecklistBar(props: SetupChecklistProps & { expanded: boolean; onToggle: () => void }) {
  const { locale, screen, expanded, onToggle } = props;
  const text = onboardingCopy[locale];
  const { actions } = useActions(props);
  const primary = expanded ? undefined : actions[0];
  return (
    <div className="setup-check-bar">
      <strong>{text.checklist.title}</strong>
      <span>{screen === "unknown" ? "—" : text[screen].title}</span>
      {primary && <button type="button" disabled={primary.disabled} onClick={primary.run}>{primary.label}</button>}
      <button type="button" aria-expanded={expanded} onClick={onToggle}>{expanded ? text.checklist.hide : text.checklist.open}</button>
    </div>
  );
}

export function ChecklistBody(props: SetupChecklistProps & {
  headingRef?: React.Ref<HTMLHeadingElement>;
  noteOpen: boolean;
  onOpenNote: () => void;
  onGotIt: () => void;
}) {
  const { locale, step, screen, failure, headingRef, noteOpen, onOpenNote, onGotIt, onHide } = props;
  const text = onboardingCopy[locale];
  const { actions, start } = useActions(props);
  // While the note offers Start Dota 2, the step below does not repeat it.
  const noteStarts = noteOpen && screen === "closed";
  const shown = noteStarts ? actions.filter((action) => action.label !== text.closed.start) : actions;
  const marks = { done: "✓", current: "●", todo: "○", unknown: "—" } as const;
  return (
    <div className="setup-check-body">
      <header>
        <h2 tabIndex={-1} ref={headingRef}>{text.checklist.title}</h2>
        <button type="button" className="setup-link" onClick={onHide}>{text.checklist.hide}</button>
      </header>
      {noteOpen && typeof step === "number" ? (
        <p className="setup-check-next">{text.checklist.next(step, text.checklist.steps.length)}</p>
      ) : (
        <ol className="setup-check-steps">
          {text.checklist.steps.map((label, index) => {
            const state = stepState(step, (index + 1) as 1 | 2 | 3);
            return (
              <li key={label} data-state={state} aria-current={state === "current" ? "step" : undefined}>
                <span aria-hidden="true">{marks[state]}</span> {label}
                <span className="setup-sr">: {text.checklist.state[state]}</span>
              </li>
            );
          })}
        </ol>
      )}
      {noteApplies(step) && (
        <ModeNote locale={locale} open={noteOpen} onOpen={onOpenNote} onGotIt={onGotIt} start={noteStarts ? start : undefined} />
      )}
      <div className="setup-check-screen">
        {screen === "unknown" ? <p>—</p> : (
          <>
            <strong>{text[screen].title}</strong>
            <p>{text[screen].body}</p>
          </>
        )}
        {failure !== null && failure !== "GSI_CONFIG_CONFLICT" && <p className="setup-check-failure" role="alert">{reason(failure, locale)}</p>}
        <div className="setup-check-actions">
          {shown.map((action) => (
            <button key={action.label} type="button" className={action.primary ? "setup-primary" : undefined}
              disabled={action.disabled} onClick={action.run}>{action.label}</button>
          ))}
        </div>
      </div>
    </div>
  );
}
