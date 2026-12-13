import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { dialogKeyAction, escapeStep, isBackdropClick, wrapFocusIndex } from "./dialogModel";
import { buildDialogEscapePayload, logUiState, shouldLogEscapeTransition } from "../logs/frontend";
import "./dialog.css";

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Modal dialog with a visible close button, Esc, click-outside, a focus trap and focus
 * restoration to the element that opened it. It lives in the normal DOM tree (fixed layer),
 * so it can never trap the user without an exit.
 */
export function Dialog({ title, closeLabel, onClose, children, className, inlineOpen, onCollapseInline }: {
  title: string;
  closeLabel: string;
  onClose: () => void;
  children: ReactNode;
  className?: string;
  /** UI-006: an inline detail inside this dialog is open; Escape collapses it before closing the dialog. */
  inlineOpen?: boolean;
  onCollapseInline?: () => void;
}) {
  const titleId = useId();
  const panel = useRef<HTMLDivElement | null>(null);
  const backdrop = useRef<HTMLDivElement | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const inlineRef = useRef({ open: inlineOpen === true, collapse: onCollapseInline });
  inlineRef.current = { open: inlineOpen === true && onCollapseInline !== undefined, collapse: onCollapseInline };
  const escapeLogStep = useRef<{ step: "inline_closed" | "dialog_closed"; timer: number } | null>(null);
  const previousInlineOpen = useRef(inlineOpen === true);
  const clearEscapeLog = () => {
    const pending = escapeLogStep.current;
    if (pending !== null) window.clearTimeout(pending.timer);
    escapeLogStep.current = null;
  };
  const markEscapeLogStep = (step: "inline_closed" | "dialog_closed") => {
    clearEscapeLog();
    try {
      const timer = window.setTimeout(() => {
        if (escapeLogStep.current?.step === step) escapeLogStep.current = null;
      }, 0);
      escapeLogStep.current = { step, timer };
    } catch { escapeLogStep.current = null; }
  };

  useLayoutEffect(() => {
    const currentInlineOpen = inlineOpen === true;
    const pendingStep = escapeLogStep.current?.step ?? null;
    if (previousInlineOpen.current && !currentInlineOpen && pendingStep === "inline_closed"
      && shouldLogEscapeTransition(pendingStep, true)) {
      try {
        const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        logUiState("dialog_escape_step", buildDialogEscapePayload({
          step: "inline_closed", surface_open: true, focus_restored: false,
          focus_visible: active?.matches(":focus-visible") ?? false,
        }));
      } catch { /* Focus inspection cannot interfere with the close transition. */ }
      clearEscapeLog();
    }
    previousInlineOpen.current = currentInlineOpen;
  }, [inlineOpen]);

  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    panel.current?.querySelector<HTMLElement>(".dialog-close")?.focus();
    const onKey = (event: KeyboardEvent) => {
      const action = dialogKeyAction(event.key, event.shiftKey);
      if (action === null) return;
      if (action === "close") {
        event.preventDefault();
        event.stopPropagation();
        if (escapeStep(inlineRef.current.open) === "collapse-inline") {
          markEscapeLogStep("inline_closed");
          inlineRef.current.collapse?.();
        } else {
          markEscapeLogStep("dialog_closed");
          closeRef.current();
        }
        return;
      }
      const items = Array.from(panel.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? []);
      const next = wrapFocusIndex(action, items.indexOf(document.activeElement as HTMLElement), items.length);
      if (next !== null) {
        event.preventDefault();
        items[next]?.focus();
      }
    };
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("keydown", onKey, true);
      if (opener?.isConnected) opener.focus();
      const pendingStep = escapeLogStep.current?.step ?? null;
      if (pendingStep === "dialog_closed" && shouldLogEscapeTransition(pendingStep, true)) {
        try {
          const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
          logUiState("dialog_escape_step", buildDialogEscapePayload({
            step: "dialog_closed", surface_open: false,
            focus_restored: opener !== null && active === opener,
            focus_visible: active?.matches(":focus-visible") ?? false,
          }));
        } catch { /* Focus inspection cannot interfere with the close transition. */ }
      }
      clearEscapeLog();
    };
  }, []);

  return (
    <div
      className="dialog-backdrop"
      ref={backdrop}
      onMouseDown={(event) => { if (isBackdropClick(event.target, backdrop.current)) closeRef.current(); }}
    >
      <div className={`dialog-panel${className ? ` ${className}` : ""}`} role="dialog" aria-modal="true" aria-labelledby={titleId} ref={panel}>
        <header className="dialog-head">
          <h2 id={titleId}>{title}</h2>
          <button type="button" className="dialog-close" onClick={() => closeRef.current()} aria-label={closeLabel}>✕ {closeLabel}</button>
        </header>
        <div className="dialog-body">{children}</div>
      </div>
    </div>
  );
}

/** A trigger button that opens a {@link Dialog}; focus returns to the button on close. */
export function DialogButton({ label, title, closeLabel, className, children, inlineOpen, onCollapseInline }: {
  label: string;
  title?: string;
  closeLabel: string;
  className?: string;
  children: ReactNode;
  inlineOpen?: boolean;
  onCollapseInline?: () => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="dialog-trigger" aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(true)}>{label}</button>
      {open && <Dialog title={title ?? label} closeLabel={closeLabel} className={className} onClose={() => setOpen(false)}
        inlineOpen={inlineOpen} onCollapseInline={onCollapseInline}>{children}</Dialog>}
    </>
  );
}
