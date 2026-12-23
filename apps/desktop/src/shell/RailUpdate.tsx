import { useEffect, useRef, useState } from "react";
import type { Locale } from "../copy";
import { railUpdateKind } from "./railUpdateModel";
import { updateCopy } from "./updateCopy";
import { createUpdateConfirmFlow, updateView } from "./updateModel";
import type { UpdateStatusSnapshot } from "./updateStatusStore";

export type RailUpdater = UpdateStatusSnapshot & { install: () => Promise<void> };

/** A button on the right rail that appears only while a newer version is known. It never starts anything by itself. */
export function RailUpdate({ updater, locale, onDetails }: { updater: RailUpdater; locale: Locale; onDetails: () => void }) {
  const text = updateCopy(locale);
  const kind = railUpdateKind(updater.reply);
  const view = updateView(updater.reply, locale);
  const [open, setOpen] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const confirmation = useRef(createUpdateConfirmFlow());
  const root = useRef<HTMLDivElement | null>(null);
  const trigger = useRef<HTMLButtonElement | null>(null);

  const close = () => {
    confirmation.current.cancel();
    setConfirming(false);
    setOpen(false);
  };

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (event.target instanceof Node && !root.current?.contains(event.target)) close();
    };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open]);

  useEffect(() => {
    if (view.canInstall) return;
    confirmation.current.cancel();
    setConfirming(false);
  }, [view.canInstall]);

  if (kind === null) return null;
  const busy = updater.pending !== null;
  const progress = updater.reply?.download_progress ?? null;
  const label = `${text.railButton}: ${view.headline}`;

  return (
    <div ref={root} className="shell-rail-update" onKeyDown={(event) => {
      if (event.key === "Escape" && open) { close(); trigger.current?.focus(); }
    }}>
      <button ref={trigger} type="button" className="shell-rail-update-trigger" data-kind={kind}
        aria-label={label} title={label} aria-haspopup="dialog" aria-expanded={open}
        onClick={() => { if (open) close(); else setOpen(true); }}>
        {kind === "downloading" && progress !== null ? <span aria-hidden="true">{progress}%</span> : (
          <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
            {kind === "ready" || kind === "installing"
              ? <><path d="M20 12a8 8 0 1 1-2.5-5.8" /><path d="M20 4v5h-5" /></>
              : <><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></>}
          </svg>
        )}
      </button>
      {open && <div className="shell-rail-update-panel" role="dialog" aria-label={text.label}>
        <strong>{view.headline}</strong>
        <small>{text.currentVersion}: {updater.reply?.current_version}</small>
        {view.detail && <p>{view.detail}</p>}
        {updater.error && <p role="alert">{text.requestFailed}</p>}
        <div className="shell-rail-update-actions">
          {view.canDownload && <button type="button" disabled={busy || !updater.download}
            onClick={() => { void updater.download?.(); }}>{text.download}</button>}
          {view.canInstall && !confirming && <button type="button" disabled={busy}
            onClick={() => { confirmation.current.begin(); setConfirming(true); }}>{text.install}</button>}
          {view.canInstall && confirming && <>
            <span>{text.confirmInstall(updater.reply?.available?.version ?? "")}</span>
            <button type="button" disabled={busy} onClick={() => {
              setConfirming(false);
              void confirmation.current.confirm(updater.install);
            }}>{text.confirm}</button>
            <button type="button" onClick={() => { confirmation.current.cancel(); setConfirming(false); }}>{text.cancel}</button>
          </>}
          <button type="button" onClick={() => { close(); onDetails(); }}>{text.details}</button>
        </div>
      </div>}
    </div>
  );
}
