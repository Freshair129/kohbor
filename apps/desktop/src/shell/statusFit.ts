import { useLayoutEffect, useRef } from "react";

/**
 * What the one-row Live header gives up, in order, until the status chips fit (DEC-LIVE-RESPONSIVE-20261216):
 * chip details first, then chip labels one at a time, then every chip becomes a dot with its tooltip.
 * The space the chips need changes with the locale, the values and the Lab chip, so the line is measured
 * rather than switched at fixed widths. header.css styles one `data-fit` token per step.
 */
export const STATUS_FIT_STEPS = ["detail", "evidence", "capture", "age", "phase", "gsi", "dot"] as const;
export type StatusFitStep = (typeof STATUS_FIT_STEPS)[number];

export function fitStatusSteps(apply: (steps: readonly StatusFitStep[]) => void, overflows: () => boolean): StatusFitStep[] {
  let steps: StatusFitStep[] = [];
  apply(steps);
  for (const step of STATUS_FIT_STEPS) {
    if (!overflows()) break;
    steps = [...steps, step];
    apply(steps);
  }
  return steps;
}

function fitStatusLine(line: HTMLElement): void {
  fitStatusSteps(
    (steps) => line.setAttribute("data-fit", steps.join(" ")),
    () => line.scrollWidth > line.clientWidth + 1,
  );
}

export function useStatusFit() {
  const ref = useRef<HTMLDivElement>(null);
  // Every render: a page switch changes the styles without changing the line's width.
  useLayoutEffect(() => { if (ref.current) fitStatusLine(ref.current); });
  useLayoutEffect(() => {
    const line = ref.current;
    if (!line) return;
    const refit = () => fitStatusLine(line);
    const resize = new ResizeObserver(refit);
    resize.observe(line);
    // The Lab chip is loaded and updated on its own, without rendering the status line again.
    const content = new MutationObserver(refit);
    content.observe(line, { childList: true, characterData: true, subtree: true });
    void document.fonts?.ready.then(refit);
    return () => { resize.disconnect(); content.disconnect(); };
  }, []);
  return ref;
}
