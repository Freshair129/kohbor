// Keyboard and focus rules of the locked setup step, free of React/DOM so they are tested.
// @ts-ignore Explicit source extensions support Node's TypeScript loader.
import { wrapFocusIndex } from "../shared/dialogModel.ts";

export type LockKey = { type: "escape" } | { type: "focus"; index: number } | null;

/** Tab stays inside the step; Esc opens or closes the leave screen (ignored while busy by the model). */
export function lockKey(key: string, shiftKey: boolean, activeIndex: number, count: number): LockKey {
  if (key === "Escape") return { type: "escape" };
  if (key !== "Tab") return null;
  // Focus on the heading (not in the list) enters the list at the matching end.
  if (activeIndex < 0) return count > 0 ? { type: "focus", index: shiftKey ? count - 1 : 0 } : null;
  const index = wrapFocusIndex(shiftKey ? "tab-backward" : "tab-forward", activeIndex, count);
  return index === null ? null : { type: "focus", index };
}

/** What `inertAround` needs of an element; every `HTMLElement` has it. */
export interface InertNode {
  inert: boolean;
  parentElement: object | null;
  children: ArrayLike<object>;
  classList: { contains(name: string): boolean };
}

/**
 * Make everything inside `root` inert except the step and its ancestors, and return the undo.
 * `keep` names layers that stay usable (the dev scenario switcher of the mock harness).
 */
export function inertAround(step: InertNode, root: InertNode, keep: readonly string[] = ["shell-dev-layer"]): () => void {
  const made: InertNode[] = [];
  for (let node = step; node !== root && node.parentElement; node = node.parentElement as InertNode) {
    for (const sibling of Array.from((node.parentElement as InertNode).children) as InertNode[]) {
      if (sibling === node || sibling.inert || keep.some((name) => sibling.classList.contains(name))) continue;
      sibling.inert = true;
      made.push(sibling);
    }
  }
  return () => {
    for (const node of made) node.inert = false;
  };
}
