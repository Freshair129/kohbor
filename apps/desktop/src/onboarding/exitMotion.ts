// Exit motion for the tutorial surfaces. The real element leaves the tree at once, so the lock, focus
// and inert release with no delay; what fades out is a copy that cannot be read, focused or clicked.
import { useCallback, useLayoutEffect, useRef } from "react";

const EXIT_MS = 200;
let instant = false;

/** Set while a match runs or the host is lost: a surface then disappears without any fade. */
export function setExitInstant(value: boolean): void {
  instant = value;
}

function ghost(element: HTMLElement): () => void {
  const rect = element.getBoundingClientRect();
  const app = element.closest<HTMLElement>(".app");
  const parent = element.parentElement;
  // Content inside a surface keeps that surface's styles: the copy goes in a box-less stand-in for it.
  const scope = parent?.closest<HTMLElement>(".setup-checklist, .setup-lock, .setup-status-row");
  if (instant || !app || !parent || !rect.width || document.hidden
    || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return () => {};
  const copy = element.cloneNode(true) as HTMLElement;
  for (const node of [copy, ...copy.querySelectorAll<HTMLElement>("*")]) {
    for (const name of ["id", "role", "aria-modal", "aria-live", "aria-current", "data-setup-lock"]) node.removeAttribute(name);
  }
  const selects = element.querySelectorAll("select");
  copy.querySelectorAll("select").forEach((select, index) => { select.value = selects[index]?.value ?? ""; });
  copy.classList.add("setup-ghost");
  copy.setAttribute("aria-hidden", "true");
  copy.inert = true;
  Object.assign(copy.style, {
    position: "fixed", left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px`,
    margin: "0", pointerEvents: "none", boxSizing: "border-box", zIndex: "50",
  });
  return () => {
    // Still in place (a development double mount), or removed together with its parent: no copy.
    if (element.isConnected || !parent.isConnected) return;
    let added: HTMLElement = copy;
    if (scope) {
      added = document.createElement("div");
      added.className = `${scope.className} setup-ghost`;
      added.toggleAttribute("data-compact", scope.hasAttribute("data-compact"));
      Object.assign(added.style, { display: "contents", pointerEvents: "none" });
      added.setAttribute("aria-hidden", "true");
      added.inert = true;
      added.append(copy);
    }
    app.append(added);
    const gone = () => added.remove();
    copy.animate(
      [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(6px) scale(0.98)" }],
      { duration: EXIT_MS, easing: "cubic-bezier(0.4, 0, 1, 1)", fill: "forwards" },
    ).finished.then(gone, gone);
    // A page that stops painting never finishes an animation.
    window.setTimeout(gone, EXIT_MS * 3);
  };
}

/** A ref for an element that should fade out when it is removed. */
export function useExitMotion<T extends HTMLElement>(): (element: T | null) => void {
  const current = useRef<T | null>(null);
  useLayoutEffect(() => () => {
    if (current.current) queueMicrotask(ghost(current.current));
  }, []);
  return useCallback((element: T | null) => { if (element) current.current = element; }, []);
}
