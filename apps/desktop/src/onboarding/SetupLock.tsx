import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { onboardingCopy, reason, type Locale } from "../copy";
import type { RunEvent, LockScreen } from "./onboardingModel";
import type { OnboardingLeave } from "./onboardingStorage";
import { useExitMotion } from "./exitMotion";
import { Presence } from "./Presence";
import { stepperStates } from "./setupChecklistModel";
import { inertAround, lockKey } from "./setupLockModel";
import { Stepper } from "./Stepper";
import "./setupLock.css";

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

interface Action { label: string; run: () => void; primary?: boolean; quiet?: boolean; disabled?: boolean }

/**
 * The first-use setup step (SPEC-D): it covers the control window's content until the GSI file is
 * installed or the player leaves it. It is not a `Dialog`: Esc never closes it and there is no backdrop.
 */
export function SetupLock({ locale, screen, failure, onInstall, onLeave, send, onLocale, localeDisabled, renderSupport }: {
  locale: Locale;
  screen: LockScreen;
  failure: string | null;
  onInstall: (replace: boolean) => void;
  onLeave: (leave: OnboardingLeave) => void;
  send: (event: RunEvent) => void;
  onLocale: (locale: Locale) => void;
  localeDisabled: boolean;
  renderSupport: (back: () => void) => ReactNode;
}) {
  const [report, setReport] = useState(false);
  const root = useRef<HTMLDivElement | null>(null);
  const heading = useRef<HTMLHeadingElement | null>(null);
  const reporting = useRef(report);
  reporting.current = report;
  const exit = useExitMotion<HTMLDivElement>();

  useEffect(() => {
    const element = root.current;
    const app = element?.closest<HTMLElement>(".app");
    const restore = element && app ? inertAround(element, app) : null;
    return () => {
      restore?.();
      // Leaving the step lands on the page heading.
      window.setTimeout(() => document.getElementById("shell-page-heading")?.focus(), 0);
    };
  }, []);

  useLayoutEffect(() => {
    heading.current?.focus();
  }, [screen, report]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && reporting.current) return;
      const items = Array.from(root.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? []);
      const result = lockKey(event.key, event.shiftKey, items.indexOf(document.activeElement as HTMLElement), items.length);
      if (result === null) return;
      event.preventDefault();
      if (result.type === "escape") send({ type: "escape_key" });
      else items[result.index]?.focus();
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => document.removeEventListener("keydown", onKeyDown, true);
  }, [send]);

  return (
    <div className="setup-lock" ref={(element) => { root.current = element; exit(element); }} role="dialog" aria-modal="true" aria-labelledby="setup-lock-title" data-setup-lock="">
      {report ? (
        <div className="setup-lock-report">{renderSupport(() => setReport(false))}</div>
      ) : (
        <SetupLockBody locale={locale} screen={screen} failure={failure} headingRef={heading} onInstall={onInstall}
          onLeave={onLeave} send={send} onReport={() => setReport(true)} onLocale={onLocale} localeDisabled={localeDisabled} />
      )}
    </div>
  );
}

export function SetupLockBody({ locale, screen, failure, headingRef, onInstall, onLeave, send, onReport, onLocale, localeDisabled }: {
  locale: Locale;
  screen: LockScreen;
  failure: string | null;
  headingRef?: React.Ref<HTMLHeadingElement>;
  onInstall: (replace: boolean) => void;
  onLeave: (leave: OnboardingLeave) => void;
  send: (event: RunEvent) => void;
  onReport: () => void;
  onLocale: (locale: Locale) => void;
  localeDisabled: boolean;
}) {
  const text = onboardingCopy[locale];
  const install = () => onInstall(false);
  const openLeave = () => send({ type: "leave_pressed" });
  const busy = screen === "busy";
  const actions: Record<LockScreen, Action[]> = {
    welcome: [{ label: text.welcome.install, run: install, primary: true }, { label: text.welcome.leave, run: openLeave, quiet: true }],
    resume: [{ label: text.resume.install, run: install, primary: true }, { label: text.resume.leave, run: openLeave, quiet: true }],
    busy: [{ label: text.busy.busy, run: () => {}, primary: true, disabled: true }],
    notfound: [{ label: text.notfound.retry, run: install, primary: true }, { label: text.notfound.withoutDota, run: () => onLeave("no_dota"), quiet: true }],
    nosteam: [{ label: text.nosteam.retry, run: install, primary: true }, { label: text.nosteam.withoutDota, run: () => onLeave("no_dota"), quiet: true }],
    multiple: [{ label: text.multiple.retry, run: install, primary: true }, { label: text.multiple.leave, run: openLeave, quiet: true }],
    write: [{ label: text.write.retry, run: install, primary: true }, { label: text.write.leave, run: openLeave, quiet: true }],
    port: [{ label: text.port.retry, run: install, primary: true }, { label: text.port.leave, run: openLeave, quiet: true }],
    secret: [{ label: text.secret.continue, run: () => onLeave("later"), primary: true }, { label: text.secret.report, run: onReport }],
    conflict: [{ label: text.conflict.replace, run: () => onInstall(true) }, { label: text.conflict.keep, run: () => onLeave("later"), quiet: true }],
    escape: [
      { label: text.escape.back, run: () => send({ type: "back_pressed" }), primary: true },
      { label: text.escape.later, run: () => onLeave("later") },
      { label: text.escape.noDota, run: () => onLeave("no_dota") },
    ],
  };
  const problem = !["welcome", "resume", "busy", "escape"].includes(screen);
  return (
    <div className="setup-lock-card">
      <Stepper direction="row" label={text.checklist.title} steps={text.checklist.steps}
        states={stepperStates(1, false, false)} stateText={text.checklist.state} />
      <div role={problem ? "alert" : busy ? "status" : undefined}>
        <Presence key={screen}>
        <h2 id="setup-lock-title" tabIndex={-1} ref={headingRef}>{text[screen].title}</h2>
        <p>{text[screen].body}</p>
        {failure !== null && <p className="setup-lock-failure">{reason(failure, locale)}</p>}
        </Presence>
      </div>
      {busy && <span className="setup-lock-busy" aria-hidden="true" />}
      <div className="setup-lock-actions">
        {actions[screen].map((action) => (
          <button key={action.label} type="button" className={action.primary ? "primary" : action.quiet ? "setup-link" : undefined}
            disabled={action.disabled} aria-busy={action.disabled || undefined} onClick={action.run}>{action.label}</button>
        ))}
      </div>
      <div className="setup-lock-foot">
        <select aria-label="ภาษา / Language" value={locale} disabled={localeDisabled || busy}
          onChange={(event) => onLocale(event.currentTarget.value as Locale)}>
          <option value="th">ไทย</option>
          <option value="en">English</option>
        </select>
        {screen !== "secret" && <button type="button" className="setup-link" disabled={busy} onClick={onReport}>{text.secret.report}</button>}
      </div>
    </div>
  );
}
