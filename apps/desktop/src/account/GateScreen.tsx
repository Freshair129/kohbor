import { useEffect, useRef } from "react";
import { gateCopy, gateWaitText, type GateFailure, type GateLocale, type GateScreenId } from "./gate";
import logoMark from "../assets/brand/kohbor-rail-mark.svg";
import "./account.css";

/** Each language is named in itself, so it can be found from either one. */
const LANGUAGES = [["en", "English"], ["th", "ไทย"]] as const;

/**
 * Required-sign-in gate screens G1-G3, G5-G7 (G4b, G8 and the signed-in G10 are quiet lines in the
 * shell, see GateHost). Presentational: every decision is made by `resolveGateScreen`. The Thai
 * wording is unreviewed (see gate.ts).
 */
export function GateScreen({ screen, locale, validityDays, onSignIn, onRetry, onCancel, onClose, onDrag, notice, failure, g10, onLocaleChange, report: onReport }: {
  screen: GateScreenId;
  locale: GateLocale;
  validityDays: number;
  onSignIn: () => void;
  onRetry: () => void;
  onCancel: () => void;
  onClose: () => void;
  onDrag: () => void;
  /** A short line when the last sign-in did not finish. */
  notice: string | null;
  /** Why the account service was not reached; G3 and G5 name it. */
  failure?: GateFailure;
  /** One-time "this version needs sign-in" notice for an existing guest tester, above G1. */
  g10: "guest" | null;
  /** Save another app language. Absent hides the language buttons. */
  onLocaleChange?: (locale: GateLocale) => void;
  /** Link to the problem report form. Absent hides it. */
  report?: { label: string; open: () => void };
}) {
  const t = (key: Parameters<typeof gateCopy>[1], values?: Record<string, string | number>) => gateCopy(locale, key, values);
  const heading = useRef<HTMLHeadingElement | null>(null);
  useEffect(() => { heading.current?.focus(); }, [screen]);

  const content = {
    G1: { title: t("g1.title"), body: t("g1.body"), live: false },
    G2: { title: t("g2.title"), body: t("g2.body"), live: true },
    G3: { ...gateWaitText("G3", locale, failure, validityDays), live: true },
    G5: { ...gateWaitText("G5", locale, failure, validityDays), live: true },
    G6: { title: t("g6.title"), body: t("g6.body"), live: true },
    G7: { title: t("g7.title"), body: t("g7.body"), live: true },
  }[screen];

  return (
    <main className="gate-screen" data-gate-screen={screen} aria-labelledby="gate-title"
      onMouseDown={(event) => { if (event.button === 0 && !(event.target as HTMLElement).closest("button, a, input")) onDrag(); }}>
      <button type="button" className="gate-close" aria-label={t("form.close")} onClick={onClose}>✕</button>
      <section className="gate-card">
        <div className="gate-brand"><img src={logoMark} alt="" width="64" height="64" /><span>Kohbor</span></div>
        {screen === "G1" && g10 !== null && (
          <div className="gate-g10">
            <p className="gate-g10-title">{t("g10.title")}</p>
            <p>{t("g10.body.guest")}</p>
          </div>
        )}
        {/* The sign-in screen is the logo and one button; its heading is for screen readers. */}
        <h1 id="gate-title" ref={heading} tabIndex={-1} className={screen === "G1" ? "sr-only" : undefined}>{content.title}</h1>
        {screen !== "G1" && (content.live
          ? <p className="gate-body" role="status">{content.body}</p>
          : <p className="gate-body">{content.body}</p>)}
        <div className="gate-actions">
          {(screen === "G1" || screen === "G6") && (
            <button type="button" className="gate-primary" onClick={onSignIn}>{t(screen === "G1" ? "g1.action" : "g6.action")}</button>
          )}
          {screen === "G2" && (
            <button type="button" className="gate-secondary" onClick={onCancel}>{t("g2.cancel")}</button>
          )}
          {/* The connection was fine, only the browser part was not finished: start it again. */}
          {screen === "G3" && (failure === "browser"
            ? <button type="button" className="gate-primary" onClick={onSignIn}>{t("g1.action")}</button>
            : <button type="button" className="gate-primary" onClick={onRetry}>{t("g3.action")}</button>)}
          {screen === "G5" && (
            <button type="button" className="gate-primary" onClick={onRetry}>{t("g5.action")}</button>
          )}
          {/* The service may refuse the saved sign-in for good, and then no retry helps. */}
          {screen === "G5" && (failure === "service" || failure === "browser") && (
            <button type="button" className="gate-secondary" onClick={onSignIn}>{t("g1.action")}</button>
          )}
          {screen === "G7" && (
            <>
              <button type="button" className="gate-primary" disabled aria-describedby="gate-reason">{t("g1.action")}</button>
              <p id="gate-reason" className="gate-reason">{t("g7.body")}</p>
            </>
          )}
        </div>
        {notice !== null && <p className="gate-reason" role="status">{notice}</p>}
        {onReport && <button type="button" className="gate-report" onClick={onReport.open}>{onReport.label}</button>}
        {onLocaleChange && (
          <div className="gate-language" role="group" aria-label={t("form.language")}>
            {LANGUAGES.map(([code, name]) => (
              <button key={code} type="button" lang={code} aria-pressed={code === locale} onClick={() => onLocaleChange(code)}>{name}</button>
            ))}
          </div>
        )}
      </section>
    </main>
  );
}
