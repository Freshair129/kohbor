import { useEffect, useRef, useState } from "react";
import { onboardingCopy, reason, type Locale } from "../copy";
import type { useDotaLauncher } from "../steam/hooks";
import { deriveLaunchView, type SteamStatus } from "../steam/model";
import { useExitMotion } from "./exitMotion";
import { ModeNote } from "./ModeNote";
import { Presence } from "./Presence";
import type { ChecklistScreen, ChecklistStep, RunEvent } from "./onboardingModel";
import { displayStepCurrent, noteApplies, stepperStates } from "./setupChecklistModel";
import { Stepper } from "./Stepper";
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
  const noteCurrent = displayStepCurrent(step, screen, noteSeen);
  const noteOpen = noteCurrent || (noteApplies(step) && noteReopened);
  const exit = useExitMotion<HTMLElement>();

  // A compact checklist opens once by itself for the unread note; focus does not move.
  const autoOpened = useRef(false);
  useEffect(() => {
    if (!compact || autoOpened.current || !noteCurrent) return;
    autoOpened.current = true;
    setExpanded(true);
  }, [compact, noteCurrent]);

  // One polite message per completed step, nothing on polling.
  const [announcement, setAnnouncement] = useState("");
  const previousStep = useRef(step);
  useEffect(() => {
    const before = previousStep.current;
    previousStep.current = step;
    if (before === step || before === "unknown" || step === "unknown") return;
    const order = (value: 1 | 2 | 3 | "done") => (value === "done" ? 4 : value);
    // Host steps 1, 2 and 3 are stepper entries 1, 2 and 4; the display mode entry never completes.
    const completed = [0, 1, 3][order(step) - 2] ?? 0;
    if (order(step) > order(before)) setAnnouncement(`✓ ${text.checklist.steps[completed]}`);
  }, [step, text]);

  // If the pressed button disappeared, keep focus in the checklist.
  const hadFocus = useRef(false);
  useEffect(() => {
    if (hadFocus.current && document.activeElement === document.body) heading.current?.focus();
  }, [screen]);

  const open = !compact || expanded;
  const close = () => setExpanded(false);
  return (
    <aside ref={(element) => { root.current = element; exit(element); }} className="setup-checklist" data-compact={compact || undefined} data-open={open || undefined}
      aria-label={text.checklist.title}
      onFocus={() => { hadFocus.current = true; }}
      onBlur={(event) => { if (event.relatedTarget && !root.current?.contains(event.relatedTarget as Node)) hadFocus.current = false; }}
      onKeyDown={(event) => { if (event.key === "Escape" && compact && expanded) { event.stopPropagation(); close(); } }}>
      <span className="setup-sr" role="status">{announcement}</span>
      {compact && <ChecklistBar {...props} noteCurrent={noteCurrent} onGotIt={onNoteSeen}
        expanded={expanded} onToggle={() => setExpanded((value) => !value)} />}
      {open && (
        <ChecklistBody {...props} headingRef={heading} noteOpen={noteOpen} noteCurrent={noteCurrent}
          onOpenNote={() => setNoteReopened(true)}
          onGotIt={() => { setNoteReopened(false); if (noteCurrent) onNoteSeen(); }}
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
  return { actions: actions[screen] };
}

function ChecklistBar(props: SetupChecklistProps & { noteCurrent: boolean; onGotIt: () => void; expanded: boolean; onToggle: () => void }) {
  const { locale, screen, noteCurrent, onGotIt, expanded, onToggle } = props;
  const text = onboardingCopy[locale];
  const { actions } = useActions(props);
  // While the display mode step is open, the bar offers to move past it, not the host's action.
  const primary: Action | undefined = expanded ? undefined : noteCurrent ? { label: text.mode.continue, run: onGotIt, primary: true }
    // Replacing the file rotates the token: only the open panel, which shows the warning, offers it.
    : screen === "conflict" ? undefined : actions[0];
  return (
    <div className="setup-check-bar">
      <strong>{text.checklist.title}</strong>
      <span>{noteCurrent ? text.checklist.steps[2] : screen === "unknown" ? "—" : text[screen].title}</span>
      {primary && <button type="button" className={primary.primary ? "primary" : undefined} disabled={primary.disabled} onClick={primary.run}>{primary.label}</button>}
      <button type="button" aria-expanded={expanded} onClick={onToggle}>{expanded ? text.checklist.hide : text.checklist.open}</button>
    </div>
  );
}

export function ChecklistBody(props: SetupChecklistProps & {
  headingRef?: React.Ref<HTMLHeadingElement>;
  noteOpen: boolean;
  noteCurrent: boolean;
  onOpenNote: () => void;
  onGotIt: () => void;
}) {
  const { locale, step, screen, failure, noteSeen, headingRef, noteOpen, noteCurrent, onOpenNote, onGotIt, onHide } = props;
  const exit = useExitMotion<HTMLDivElement>();
  const text = onboardingCopy[locale];
  const { actions } = useActions(props);
  return (
    <div className="setup-check-body" ref={exit}>
      <header>
        <h2 tabIndex={-1} ref={headingRef}>{text.checklist.title}</h2>
        <button type="button" className="setup-link" onClick={onHide}>{text.checklist.hide}</button>
      </header>
      <Stepper direction="column" label={text.checklist.title} steps={text.checklist.steps}
        states={stepperStates(step, noteSeen, noteCurrent)} stateText={text.checklist.state} />
      {noteApplies(step) && !noteOpen && <ModeNote locale={locale} open={false} onOpen={onOpenNote} onGotIt={onGotIt} />}
      {/* While the display mode step is current it takes the place of the host's screen; read early or
          again, it sits above that screen. */}
      {noteOpen && <Presence key="mode"><ModeNote locale={locale} open asStep={noteCurrent} onOpen={onOpenNote} onGotIt={onGotIt} /></Presence>}
      {!noteCurrent && (
        <Presence key={screen}>
          <div className="setup-check-screen">
            {screen === "unknown" ? <p>—</p> : (
              <>
                <strong>{text[screen].title}</strong>
                <p>{text[screen].body}</p>
              </>
            )}
            <div className="setup-check-actions">
              {actions.map((action) => (
                <button key={action.label} type="button" className={action.primary ? "primary" : undefined}
                  disabled={action.disabled} onClick={action.run}>{action.label}</button>
              ))}
            </div>
          </div>
        </Presence>
      )}
      {failure !== null && failure !== "GSI_CONFIG_CONFLICT" && <p className="setup-check-failure" role="alert">{reason(failure, locale)}</p>}
    </div>
  );
}
