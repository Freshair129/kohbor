import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { SUPPORT_COPY } from "./copy";
import {
  BODY_CHARS,
  canPreview,
  charCount,
  emptyDraft,
  findSensitive,
  SUPPORT_AREAS,
  SUPPORT_TYPES,
  TITLE_CHARS,
  type SupportArea,
  type SupportDraft,
  type SupportReport,
  type SupportType,
} from "./supportModel";
import { ImagePicker, useAttachments } from "./ImagePicker";
import { MyTickets } from "./MyTickets";
import { SendReview } from "./SendReview";
import { ticketCode, type Outcome, type Review, type ReviewOutcome } from "./ticketModel";
import "./support.css";

/**
 * Write, review, then send or copy. Without a signed-in account (the sign-in screen) only copying is offered.
 * Nothing is sent before "Agree and send" on the review of that ticket.
 */
export function SupportPage({ locale, onBack, canSend = false, entry }: {
  locale: "th" | "en"; onBack?: () => void; canSend?: boolean;
  /** The tab the shell asks for; a new object switches to it and keeps the draft. */
  entry?: { view: "new" | "tickets" };
}) {
  const text = SUPPORT_COPY[locale];
  const tickets = text.tickets;
  const [view, setView] = useState(entry?.view ?? "new");
  useEffect(() => { if (entry) setView(entry.view); }, [entry]);
  const attachments = useAttachments();
  const [review, setReview] = useState<{ data: Review; images: string[] } | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [draft, setDraft] = useState<SupportDraft>(emptyDraft);
  const [report, setReport] = useState<SupportReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [buildFailed, setBuildFailed] = useState(false);
  const [copied, setCopied] = useState<boolean | null>(null);
  const change = (patch: Partial<SupportDraft>) => setDraft((current) => ({ ...current, ...patch }));
  const warnings = findSensitive(draft.title, draft.body);

  const reviewForSending = async () => {
    const images = attachments.items.flatMap((item) => (item.out ? [item.out] : []));
    setBusy(true);
    setFailure(null);
    setCopied(null);
    try {
      const result = await invoke<ReviewOutcome>("support_ticket_review", {
        draft: {
          type: draft.type, area: draft.area, title: draft.title, body: draft.body, locale,
          include_diagnostics: draft.includeDiagnostics, report_ref: draft.reportRef,
        },
        images: images.map((image) => ({ mime: image.mime, data_base64: image.dataUrl.slice(image.dataUrl.indexOf(",") + 1) })),
      });
      if (result.status === "ok") {
        setReview({ data: result.review, images: images.map((image) => image.dataUrl) });
        change({ reportRef: result.review.report_ref });
      } else setFailure(tickets.codes[ticketCode(result.code)]);
    } catch {
      setFailure(text.buildFailed);
    }
    setBusy(false);
  };

  const send = async (confirmed: boolean) => {
    if (review === null) return;
    setBusy(true);
    setFailure(null);
    try {
      const result = await invoke<Outcome>("support_ticket_send", { reportRef: review.data.report_ref, confirmed });
      if (result.status === "error") setFailure(tickets.codes[ticketCode(result.code)]);
      setOutcome(result.status === "error" ? null : result);
    } catch {
      setFailure(tickets.codes.unknown);
    }
    setBusy(false);
  };

  const preview = async () => {
    setBusy(true);
    setBuildFailed(false);
    setCopied(null);
    try {
      const built = await invoke<SupportReport | null>("support_report_build", {
        draft: {
          type: draft.type, area: draft.area, title: draft.title, body: draft.body, locale,
          include_diagnostics: draft.includeDiagnostics, report_ref: draft.reportRef,
        },
      });
      if (built === null) setBuildFailed(true);
      else {
        setReport(built);
        change({ reportRef: built.report_ref });
      }
    } catch {
      setBuildFailed(true);
    }
    setBusy(false);
  };

  const copyReport = async (value = report?.text) => {
    if (value === undefined) return;
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  const edit = () => {
    setReport(null);
    setReview(null);
    setOutcome(null);
    setFailure(null);
    setCopied(null);
  };
  // A new form: diagnostics unticked, no images, no reference.
  const restart = () => {
    edit();
    setDraft(emptyDraft());
    attachments.clear();
  };

  const warningList = warnings.length > 0 && (
    <div className="support-warning" role="status">
      <strong>{text.warningHeading}</strong>
      <ul>
        {warnings.map((item, index) => (
          <li key={index}>{text.fields[item.field]}, {text.line} {item.line}: {text.warningKinds[item.kind]} <code>{item.match}</code></li>
        ))}
      </ul>
    </div>
  );

  return (
    <div className="shell-screen support-page">
      <header className="support-heading">
        <h2>{text.heading}</h2>
        {onBack && <button type="button" onClick={onBack}>{text.back}</button>}
      </header>
      {canSend && (
        <div className="support-actions support-tabs">
          <button type="button" aria-pressed={view === "new"} onClick={() => setView("new")}>{tickets.newTab}</button>
          <button type="button" aria-pressed={view === "tickets"} onClick={() => setView("tickets")}>{tickets.mine}</button>
        </div>
      )}
      {canSend && view === "tickets" ? <MyTickets locale={locale} /> : canSend && review !== null ? (
        <section className="support-form" aria-label={tickets.reviewHeading}>
          <h3>{tickets.reviewHeading}</h3>
          <p className="support-ref">{text.reference}: <strong>{review.data.report_ref}</strong></p>
          {outcome === null && warningList}
          <SendReview locale={locale} review={review.data} images={review.images} />
          {failure && <p className="support-warning" role="alert">{failure}</p>}
          {outcome?.status === "confirm_needed" && (
            <div className="support-warning" role="alertdialog" aria-label={tickets.confirmQuestion}>
              <p>{tickets.confirmQuestion}</p>
              <div className="support-actions">
                <button type="button" className="support-primary" disabled={busy} onClick={() => { void send(true); }}>{tickets.confirmYes}</button>
                <button type="button" onClick={() => setOutcome(null)}>{tickets.cancel}</button>
              </div>
            </div>
          )}
          {outcome !== null && outcome.status !== "confirm_needed" && (
            <p className="support-note" role="status">
              {outcome.status === "sent" ? tickets.sent.replace("{ticket}", outcome.ticket_no)
                : outcome.status === "queued" ? (outcome.reason === "in_match" ? tickets.queuedMatch : tickets.sendFailed)
                : outcome.status === "refused" ? tickets.codes[ticketCode(outcome.code)]
                : outcome.status === "cancelled" ? tickets.cancelled[outcome.ticket_no ? "yes" : "maybe"].replace("{ticket}", outcome.ticket_no ?? "") : ""}
            </p>
          )}
          <div className="support-actions">
            {outcome === null || outcome.status === "confirm_needed" ? (
              <>
                <button type="button" className="support-primary" disabled={busy || outcome !== null} onClick={() => { void send(false); }}>{busy ? tickets.sending : tickets.agree}</button>
                <button type="button" disabled={busy} onClick={edit}>{text.edit}</button>
              </>
            ) : (
              <>
                <button type="button" className="support-primary" onClick={restart}>{text.newReport}</button>
                <button type="button" onClick={() => { restart(); setView("tickets"); }}>{tickets.mine}</button>
              </>
            )}
            <button type="button" onClick={() => { void copyReport(review.data.text); }}>{tickets.copyInstead}</button>
          </div>
          {review.images.length > 0 && <p className="support-note">{tickets.copyNoImages}</p>}
          {copied !== null && <p className="support-note" role="status">{copied ? text.copied : text.copyFailed}</p>}
        </section>
      ) : report === null ? (
        <form className="support-form"
          onPaste={(event) => {
            const images = Array.from(event.clipboardData.files).filter((file) => file.type.startsWith("image/"));
            if (canSend && images.length > 0) { event.preventDefault(); void attachments.add(images); }
          }}
          onSubmit={(event) => { event.preventDefault(); if (canPreview(draft) && !busy && (!canSend || attachments.ready)) void (canSend ? reviewForSending() : preview()); }}>
          <div className="support-pair">
            <label>{text.typeLabel}
              <select value={draft.type} onChange={(event) => change({ type: event.currentTarget.value as SupportType })}>
                {SUPPORT_TYPES.map((id) => <option key={id} value={id}>{text.types[id]}</option>)}
              </select>
            </label>
            <label>{text.areaLabel}
              <select value={draft.area} onChange={(event) => change({ area: event.currentTarget.value as SupportArea })}>
                {SUPPORT_AREAS.map((id) => <option key={id} value={id}>{text.areas[id]}</option>)}
              </select>
            </label>
          </div>
          <label>{text.titleLabel}
            <input type="text" value={draft.title} onChange={(event) => change({ title: event.currentTarget.value })}
              aria-invalid={charCount(draft.title.trim()) > TITLE_CHARS.max} />
          </label>
          <small className="support-count">{charCount(draft.title.trim())} / {TITLE_CHARS.min}–{TITLE_CHARS.max}</small>
          <label>{text.bodyLabel}
            <textarea rows={8} value={draft.body} placeholder={text.bodyHints[draft.type]}
              onChange={(event) => change({ body: event.currentTarget.value })}
              aria-invalid={charCount(draft.body.trim()) > BODY_CHARS.max} />
          </label>
          <small className="support-count">{charCount(draft.body.trim())} / {BODY_CHARS.min}–{BODY_CHARS.max}</small>
          <p className="support-note">{text.bodyWarning}</p>
          <label className="support-check">
            <input type="checkbox" checked={draft.includeDiagnostics}
              onChange={(event) => change({ includeDiagnostics: event.currentTarget.checked })} />
            <span>{text.diagnosticsLabel}</span>
          </label>
          <p className="support-note">{text.diagnosticsHelp}</p>
          {canSend && <ImagePicker locale={locale} attachments={attachments} />}
          {warningList}
          {failure && <p className="support-warning" role="alert">{failure}</p>}
          {buildFailed && <p className="support-warning" role="alert">{text.buildFailed}</p>}
          <div className="support-actions">
            <button type="submit" className="support-primary" disabled={busy || !canPreview(draft) || (canSend && !attachments.ready)}>{canSend ? tickets.review : text.preview}</button>
          </div>
        </form>
      ) : (
        <section className="support-form" aria-label={text.previewHeading}>
          <h3>{text.previewHeading}</h3>
          <p className="support-ref">{text.reference}: <strong>{report.report_ref}</strong></p>
          {warningList}
          <textarea className="support-preview" rows={14} readOnly value={report.text} aria-label={text.previewHeading} />
          <p className="support-note">{text.notSent}</p>
          <div className="support-actions">
            <button type="button" className="support-primary" onClick={() => { void copyReport(); }}>{text.copy}</button>
            <button type="button" onClick={edit}>{text.edit}</button>
            <button type="button" onClick={restart}>{text.newReport}</button>
          </div>
          {copied !== null && <p className="support-note" role="status">{copied ? text.copied : text.copyFailed}</p>}
        </section>
      )}
    </div>
  );
}
