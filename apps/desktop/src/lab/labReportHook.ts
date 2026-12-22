// Bridge between the Live and Deck components and the Lab-only UI evidence reporter (LAB-003).
// This module holds no Lab logic and imports no Lab runtime: it is a few lines of state. Only App.tsx, behind
// its own build-time Lab switch, marks the bundle as Lab and installs the sink that loads the reporter, so a
// release bundle never contains the reporter (DEC-LAB-GATE). Without the mark every call is a no-op.
import type { UiEvidenceRendererPatch } from "./uiEvidenceModel";

type Sink = (patch: UiEvidenceRendererPatch) => void;

let labBundle = false;
let sink: Sink | null = null;
let pending: UiEvidenceRendererPatch | null = null;

export function markLabBundle(): void {
  labBundle = true;
}

export function isLabBundle(): boolean {
  return labBundle;
}

export function setLabReportSink(next: Sink | null): void {
  sink = next;
  if (next !== null && pending !== null) {
    const queued = pending;
    pending = null;
    next(queued);
  }
}

export function reportLabSnapshot(patch: UiEvidenceRendererPatch): void {
  if (!labBundle) return;
  if (sink !== null) {
    sink(patch);
    return;
  }
  // Children report before App has loaded the runtime: keep the merged latest values until the sink arrives.
  pending = { ...pending, ...patch };
}
