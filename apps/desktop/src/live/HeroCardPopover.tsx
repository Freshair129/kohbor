import { useEffect, useRef, type JSX, type ReactNode } from "react";
import type { Rect } from "./secondMonitorLayout";
import "./heroCard.css";

export function handleHeroCardPopoverKeyDown(event: Pick<KeyboardEvent, "key">, onClose: () => void): void {
  if (event.key === "Escape") onClose();
}

export function shouldCloseHeroCardPopoverOnPointerDown(
  popover: Pick<HTMLElement, "contains">,
  target: EventTarget | null,
): boolean {
  return target === null || !popover.contains(target as Node);
}

export function handleHeroCardPopoverRectChange(previous: Rect, next: Rect, onClose: () => void): void {
  if (previous.x !== next.x || previous.y !== next.y || previous.w !== next.w || previous.h !== next.h) onClose();
}

/** A positioned, accessible host for the same full hero card used in the Live field. */
export function HeroCardPopover({ rect, label, onClose, children }: {
  rect: Rect; label: string; onClose: () => void; children: ReactNode;
}): JSX.Element {
  const dialogRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  const previousRectRef = useRef(rect);
  onCloseRef.current = onClose;

  useEffect(() => {
    const dialog = dialogRef.current;
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const onKeyDown = (event: KeyboardEvent) => handleHeroCardPopoverKeyDown(event, () => onCloseRef.current());
    const onPointerDown = (event: PointerEvent) => {
      if (dialog && shouldCloseHeroCardPopoverOnPointerDown(dialog, event.target)) onCloseRef.current();
    };
    document.addEventListener("keydown", onKeyDown);
    document.addEventListener("pointerdown", onPointerDown);
    dialog?.focus();
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("pointerdown", onPointerDown);
      if (previousFocus?.isConnected) previousFocus.focus();
    };
  }, []);

  useEffect(() => {
    const previous = previousRectRef.current;
    previousRectRef.current = rect;
    handleHeroCardPopoverRectChange(previous, rect, () => onCloseRef.current());
  }, [rect.x, rect.y, rect.w, rect.h]);

  return <div ref={dialogRef} className="lhc-popover" role="dialog" aria-label={label} tabIndex={-1}
    style={{ left: `${rect.x}px`, top: `${rect.y}px`, width: `${rect.w}px`, height: `${rect.h}px` }}>
    {children}
  </div>;
}
