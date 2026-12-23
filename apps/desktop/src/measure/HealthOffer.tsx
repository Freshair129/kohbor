import { useEffect, useState } from "react";
import { HEALTH_MEASURE_COPY, type Locale } from "../copy";
import { HealthConsentText, HealthSentLog } from "../settings/HealthMeasureSetting";
import { Dialog } from "../shared/Dialog";
import { healthClient, type HealthClient } from "./healthClient";
import { shouldOfferHealth, type HealthView } from "./healthModel.mjs";
import "../settings/healthMeasureSetting.css";
import "./healthOffer.css";

/** The consent version the offer was last shown for, on this PC. */
export const HEALTH_OFFER_STORAGE_KEY = "kohbor.health.offer.version";
const REFRESH_MS = 5000;

/** 0 when never shown; a store that cannot be read counts as already shown, so it never nags. */
export function readOfferedVersion(read: () => string | null): number {
  try {
    const value = Number(read() ?? 0);
    return Number.isSafeInteger(value) && value > 0 ? value : 0;
  } catch {
    return Number.MAX_SAFE_INTEGER;
  }
}

/**
 * The one-time offer (MEASURE-001): the whole consent text and two answers of equal weight. Closing the dialog
 * any way is the same as not turning it on; only the grant button grants.
 */
export function HealthOfferDialog({ view, locale, busy, failed, onGrant, onClose }: {
  view: HealthView;
  locale: Locale;
  busy: boolean;
  failed: boolean;
  onGrant: () => void;
  onClose: () => void;
}) {
  const text = HEALTH_MEASURE_COPY[locale];
  const [showLog, setShowLog] = useState(false);
  if (view.copy === null) return null;
  return (
    <Dialog title={view.copy.title} closeLabel={text.offerClose} onClose={onClose} className="health-offer-dialog">
      <div className="health-measure health-offer">
        <HealthConsentText view={view} locale={locale} />
        <p className="muted">{text.offerWhere}</p>
        <div className="health-measure-actions">
          <button type="button" aria-expanded={showLog} onClick={() => setShowLog((open) => !open)}>
            {showLog ? text.sentLogHide : view.copy.sentLogLink}
          </button>
        </div>
        {showLog && <HealthSentLog view={view} locale={locale} />}
        {failed && <p role="alert">{text.saveFailed}</p>}
        <div className="health-measure-actions health-offer-answers">
          <button type="button" disabled={busy} onClick={onClose}>{text.offerDecline}</button>
          <button type="button" disabled={busy} onClick={onGrant}>{text.grant}</button>
        </div>
      </div>
    </Dialog>
  );
}

/** Shows the offer when the player is signed in, nothing else is in the way and it was not shown before. */
export function HealthOffer({ locale, signedIn, blocked, client = healthClient }: {
  locale: Locale;
  signedIn: boolean;
  blocked: boolean;
  client?: HealthClient;
}) {
  const [view, setView] = useState<HealthView | null>(null);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (view !== null || !signedIn || blocked) return undefined;
    let alive = true;
    const look = () => client.get().then((next) => {
      if (!alive || next === null) return;
      const offeredVersion = readOfferedVersion(() => window.localStorage.getItem(HEALTH_OFFER_STORAGE_KEY));
      if (!shouldOfferHealth(next, { signedIn, blocked, offeredVersion })) return;
      // Never on top of another dialog; the next look tries again.
      if (document.querySelector('dialog[open], [aria-modal="true"]') !== null) return;
      // Shown counts as offered, so closing the app with it open does not bring it back.
      try { window.localStorage.setItem(HEALTH_OFFER_STORAGE_KEY, String(next.consentVersion)); } catch { return; }
      setView(next);
    }, () => undefined);
    void look();
    const timer = window.setInterval(look, REFRESH_MS);
    return () => { alive = false; window.clearInterval(timer); };
  }, [view, signedIn, blocked, client]);

  const [closed, setClosed] = useState(false);
  if (view === null || closed || !signedIn) return null;
  const grant = () => {
    setBusy(true);
    setFailed(false);
    client.grant()
      .then((next) => { if (next?.on) setClosed(true); else setFailed(true); })
      .catch(() => setFailed(true))
      .finally(() => setBusy(false));
  };
  return <HealthOfferDialog view={view} locale={locale} busy={busy} failed={failed} onGrant={grant} onClose={() => setClosed(true)} />;
}
