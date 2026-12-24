// Presentation rules of the setup checklist and the display mode note, free of React.
import type { ChecklistScreen, ChecklistStep } from "./onboardingModel.ts";

export const CHECKLIST_WIDTH = 318;
/** Below this room for the page, the checklist is one bar (SPEC-D §2). */
export const PAGE_MIN_WIDTH = 900;

export const isCompact = (shellWidth: number) => shellWidth - CHECKLIST_WIDTH < PAGE_MIN_WIDTH;

export type StepState = "done" | "current" | "todo" | "unknown";

export function stepState(step: ChecklistStep, index: 1 | 2 | 3): StepState {
  if (step === "unknown") return "unknown";
  if (step === "done" || index < step) return "done";
  return index === step ? "current" : "todo";
}

/** The note sits above steps 2 and 3, never in the install step or the lock. */
export function noteApplies(step: ChecklistStep): boolean {
  return step === 2 || step === 3;
}

export function showsSetupAction(screen: ChecklistScreen): boolean {
  return screen === "install" || screen === "conflict" || screen === "closed";
}
