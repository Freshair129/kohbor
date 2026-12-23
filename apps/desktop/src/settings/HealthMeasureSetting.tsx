import { useCallback, useEffect, useId, useState } from "react";
import { HEALTH_MEASURE_COPY, type Locale } from "../copy";
import { healthClient, type HealthClient } from "../measure/healthClient";
import { canGrant, healthState, sentLogRows, type HealthView } from "../measure/healthModel.mjs";
import "./healthMeasureSetting.css";

const REFRESH_MS = 5000;

interface PanelProps {
  view: HealthView;
  locale: Locale;
  busy: boolean;
  failed: boolean;
  showLog: boolean;
  onGrant: () => void;
  onRevoke: (deleteSent: boolean) => void;
  onToggleLog: () => void;
}

/** The consent text beside every place the switch is offered: all of it comes from the host. */
export function HealthConsentText({ view, locale }: { view: HealthView; locale: Locale }) {
  const text = HEALTH_MEASURE_COPY[locale];
  const copy = view.copy;
  if (copy === null) return null;
  const retention = view.retention;
  return (
    <>
      <p className="health-measure-draft" role="note">{copy.draftNotice}</p>
      {locale === "en" && <p className="muted">{text.englishNotice}</p>}
      <dl className="health-measure-terms">
        <div><dt>{copy.title}</dt><dd>{copy.why}</dd></div>
        <div><dt>{text.recipientLabel}</dt><dd>{copy.recipient} <code>{view.recipientHost}</code></dd></div>
        <div><dd>{copy.fields}</dd></div>
        <div><dd>{copy.never}</dd></div>
        <div><dd>{copy.stored}</dd></div>
        <div><dd>{copy.providerIp}</dd></div>
        {retention !== null && (
          <div>
            <dt>{text.retentionLabel} {retention.checkedOn}</dt>
            <dd>{text.retentionPlan(retention.plan, retention.platformLogDays)}{retention.dashboardInspected ? "" : ` · ${text.retentionNotDashboard}`}</dd>
          </div>
        )}
        <div><dd>{copy.retention}</dd></div>
        <div><dd>{copy.when}</dd></div>
        <div><dd>{copy.revoke}</dd></div>
        <div><dd>{copy.declining}</dd></div>
      </dl>
    </>
  );
}

/** The local sent-log, exactly as sent. */
export function HealthSentLog({ view, locale }: { view: HealthView; locale: Locale }) {
  const text = HEALTH_MEASURE_COPY[locale];
  const rows = sentLogRows(view);
  return (
    <>
      <p className="muted">{text.sentLogNote}</p>
      {rows.length === 0 ? <p className="muted">{text.sentLogEmpty}</p> : (
        <ul className="health-measure-log" aria-label={view.copy?.sentLogLink}>
          {rows.map((row, index) => <li key={`${row.time}-${index}`}><strong>{row.time} · {row.kind}</strong><br />{row.body}</li>)}
        </ul>
      )}
    </>
  );
}

/**
 * The P-HEALTH panel (MEASURE-001): default off; the consent text, field list, recipient and the provider-IP
 * sentence come from the host; one click grants, one click revokes (keep or delete). Presentational: the
 * container below owns the host calls.
 */
export function HealthMeasurePanel({ view, locale, busy, failed, showLog, onGrant, onRevoke, onToggleLog }: PanelProps) {
  const text = HEALTH_MEASURE_COPY[locale];
  const headingId = useId();
  const state = healthState(view);
  const copy = view.copy;
  if (state === "hidden" || copy === null) return null;
  return (
    <section className="settings-preferences-card health-measure" aria-labelledby={headingId}>
      <h3 id={headingId}>{text.section}</h3>
      <HealthConsentText view={view} locale={locale} />
      <p className="health-measure-status" role="status">
        {state === "on" ? text.statusOn : state === "delete_pending" ? text.statusDeletePending : text.statusOff}
      </p>
      {view.deleteFailed && <p role="alert">{text.deleteFailed}</p>}
      {state === "on" && <p className="muted">{text.queued(view.queued)}</p>}
      <div className="health-measure-actions">
        {canGrant(view) && <button type="button" disabled={busy} onClick={onGrant}>{text.grant}</button>}
        {state === "on" && (
          <>
            <button type="button" disabled={busy} onClick={() => onRevoke(false)}>{text.revokeKeep}</button>
            <button type="button" disabled={busy} onClick={() => onRevoke(true)}>{text.revokeDelete}</button>
          </>
        )}
        <button type="button" aria-expanded={showLog} onClick={onToggleLog}>{showLog ? text.sentLogHide : copy.sentLogLink}</button>
      </div>
      {showLog && <HealthSentLog view={view} locale={locale} />}
      {failed && <p role="alert">{text.saveFailed}</p>}
    </section>
  );
}

/** Settings section for P-HEALTH. Renders nothing until the host reports a visible switch (retention record present). */
export function HealthMeasureSetting({ locale, client = healthClient }: { locale: Locale; client?: HealthClient }) {
  const [view, setView] = useState<HealthView | null>(null);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [showLog, setShowLog] = useState(false);

  const refresh = useCallback(() => client.get().then(setView, () => undefined), [client]);

  useEffect(() => {
    let alive = true;
    const load = () => client.get().then((next) => { if (alive) setView(next); }, () => undefined);
    void load();
    const timer = window.setInterval(load, REFRESH_MS);
    return () => { alive = false; window.clearInterval(timer); };
  }, [client]);

  const run = (call: () => Promise<HealthView | null>) => {
    setBusy(true);
    call()
      .then((next) => { setView(next); setFailed(next === null); })
      .catch(() => { setFailed(true); void refresh(); })
      .finally(() => setBusy(false));
  };

  if (view === null) return null;
  return (
    <HealthMeasurePanel
      view={view}
      locale={locale}
      busy={busy}
      failed={failed}
      showLog={showLog}
      onGrant={() => run(() => client.grant())}
      onRevoke={(deleteSent) => run(() => client.revoke(deleteSent))}
      onToggleLog={() => setShowLog((open) => !open)}
    />
  );
}
