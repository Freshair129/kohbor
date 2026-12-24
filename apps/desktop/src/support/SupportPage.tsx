import { useState } from "react";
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
import "./support.css";

/** Stage A: write, review and copy. The page sends nothing; the user sends the copied text by e-mail. */
export function SupportPage({ locale, onBack }: { locale: "th" | "en"; onBack?: () => void }) {
  const text = SUPPORT_COPY[locale];
  const [draft, setDraft] = useState<SupportDraft>(emptyDraft);
  const [report, setReport] = useState<SupportReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [buildFailed, setBuildFailed] = useState(false);
  const [copied, setCopied] = useState<boolean | null>(null);
  const change = (patch: Partial<SupportDraft>) => setDraft((current) => ({ ...current, ...patch }));
  const warnings = findSensitive(draft.title, draft.body);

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

  const copyReport = async () => {
    if (report === null) return;
    try {
      await navigator.clipboard.writeText(report.text);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  const restart = () => {
    setDraft(emptyDraft());
    setReport(null);
    setCopied(null);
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
      {report === null ? (
        <form className="support-form" onSubmit={(event) => { event.preventDefault(); if (canPreview(draft) && !busy) void preview(); }}>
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
          {warningList}
          {buildFailed && <p className="support-warning" role="alert">{text.buildFailed}</p>}
          <div className="support-actions">
            <button type="submit" className="support-primary" disabled={busy || !canPreview(draft)}>{text.preview}</button>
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
            <button type="button" onClick={() => { setReport(null); setCopied(null); }}>{text.edit}</button>
            <button type="button" onClick={restart}>{text.newReport}</button>
          </div>
          {copied !== null && <p className="support-note" role="status">{copied ? text.copied : text.copyFailed}</p>}
        </section>
      )}
    </div>
  );
}
