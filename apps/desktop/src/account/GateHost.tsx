import { useEffect, useState, type ReactNode } from "react";
import type { AccountPort } from "./accountView";
import { GATE_POLL_MS, GATE_VALIDITY_DAYS, gateCopy, gateExplainsFailure, gateNotice, resolveGateScreen, type GateLocale } from "./gate";
import { GateScreen } from "./GateScreen";
import { useAccountSnapshot } from "./useAccount";
import "./account.css";

const G10_KEY = "kohbor.gate.g10.acknowledged";

function g10Acknowledged(): boolean {
  try {
    return typeof localStorage === "undefined" ? true : localStorage.getItem(G10_KEY) === "1";
  } catch {
    return true;
  }
}

function acknowledgeG10(): void {
  try {
    if (typeof localStorage !== "undefined") localStorage.setItem(G10_KEY, "1");
  } catch { /* A storage failure only means the notice shows once more. */ }
}

/**
 * Required-sign-in gate for the control window. With no `gate` on the account snapshot (flag off, or
 * a non-native port) this renders `children` unchanged: no wrapper element, no timer, no storage.
 * With a gate that is not open it replaces the shell with a gate screen. The native side stays the
 * authority: this only reflects it, and polls for transitions while a gate exists.
 */
export function GateHost({ port, locale, onLocaleChange, localeSaveFailed = false, reportLabel, renderSupport, children }: {
  port: AccountPort;
  locale: GateLocale;
  onLocaleChange?: (locale: GateLocale) => void;
  localeSaveFailed?: boolean;
  /** The problem-report form and its link; it works without signing in. Absent hides the link. */
  reportLabel?: string;
  renderSupport?: (back: () => void) => ReactNode;
  children?: ReactNode;
}) {
  const snapshot = useAccountSnapshot(port);
  const gate = snapshot.gate;
  const present = gate !== undefined;
  const [g10Seen, setG10Seen] = useState(g10Acknowledged);
  const [reporting, setReporting] = useState(false);

  useEffect(() => {
    if (!present) return undefined;
    const handoff = snapshot.state === "browser_handoff" || snapshot.state === "signing_in";
    if (handoff) return undefined;
    const timer = window.setInterval(() => { void port.refreshStatus?.(); }, GATE_POLL_MS);
    return () => window.clearInterval(timer);
  }, [port, present, snapshot.state]);

  const screen = present ? resolveGateScreen(gate, { state: snapshot.state, requestFailed: snapshot.requestFailed }) : null;
  const compact = screen !== null;
  useEffect(() => {
    if (present) port.setLoginWindow?.(compact);
  }, [port, present, compact]);

  if (!present) return <>{children}</>;

  if (screen !== null && reporting && renderSupport) {
    return (
      <main className="gate-support">
        <button type="button" className="gate-close" aria-label={gateCopy(locale, "form.close")}
          onClick={() => port.closeWindow?.()}>✕</button>
        {renderSupport(() => setReporting(false))}
      </main>
    );
  }

  if (screen !== null) {
    const dismiss = () => { acknowledgeG10(); setG10Seen(true); };
    return (
      <GateScreen
        screen={screen}
        locale={locale}
        onLocaleChange={onLocaleChange}
        validityDays={GATE_VALIDITY_DAYS}
        g10={screen === "G1" && !g10Seen ? "guest" : null}
        onSignIn={() => { dismiss(); void port.signIn(); }}
        onRetry={() => { void port.retryConnection(); }}
        onCancel={() => { void port.cancelHandoff(); }}
        onClose={() => port.closeWindow?.()}
        onDrag={() => port.dragWindow?.()}
        report={renderSupport && reportLabel ? { label: reportLabel, open: () => setReporting(true) } : undefined}
        failure={snapshot.failure}
        notice={localeSaveFailed ? gateCopy(locale, "form.language_failed")
          : gateExplainsFailure(screen, snapshot.failure) ? null
          : snapshot.notice === "cancelled" || snapshot.requestFailed ? gateCopy(locale, "form.failed") : null}
      />
    );
  }

  const notice = gateNotice(gate, locale);
  const showSignedInG10 = !g10Seen && gate.state === "open";
  return (
    <>
      {(notice !== null || showSignedInG10) && (
        <div className="gate-notices">
          {notice !== null && <p className="gate-notice" role="status" data-gate-notice={notice.id}>{notice.text}</p>}
          {showSignedInG10 && (
            <p className="gate-notice" role="status" data-gate-notice="G10">
              <strong>{gateCopy(locale, "g10.title")}</strong>{" "}{gateCopy(locale, "g10.body.signed_in")}{" "}
              <button type="button" onClick={() => { acknowledgeG10(); setG10Seen(true); }}>{gateCopy(locale, "g10.dismiss")}</button>
            </p>
          )}
        </div>
      )}
      {children}
    </>
  );
}
