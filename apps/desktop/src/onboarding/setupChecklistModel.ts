// Presentation rules of the setup checklist and the display mode note, free of React.
import type { ChecklistScreen, ChecklistStep } from "./onboardingModel.ts";

export const CHECKLIST_WIDTH = 318;
/** Below this room for the page, the checklist is one bar (SPEC-D §2). */
export const PAGE_MIN_WIDTH = 900;

export const isCompact = (shellWidth: number) => shellWidth - CHECKLIST_WIDTH < PAGE_MIN_WIDTH;

/** `noted`: the player read the advice. It is not `done`: Kohbor cannot check the display mode. */
export type StepState = "done" | "current" | "todo" | "unknown" | "noted";

/**
 * The stepper shows four steps: install, display mode, open Dota 2, load a match. The host knows
 * nothing about the second one, so it is advice between the first and the third.
 */
export function stepperStates(step: ChecklistStep, noteRead: boolean, noteOpen: boolean): StepState[] {
  if (step === "unknown") return ["unknown", "unknown", "unknown", "unknown"];
  if (step === 1) return ["current", "todo", "todo", "todo"];
  const display: StepState = noteOpen ? "current" : noteRead ? "noted" : "todo";
  if (step === "done") return ["done", display, "done", "done"];
  if (step === 2) return ["done", display, noteOpen ? "todo" : "current", "todo"];
  return ["done", display, "done", noteOpen ? "todo" : "current"];
}

/** The note sits above steps 2 and 3, never in the install step or the lock. */
export function noteApplies(step: ChecklistStep): boolean {
  return step === 2 || step === 3;
}

export function showsSetupAction(screen: ChecklistScreen): boolean {
  return screen === "install" || screen === "conflict" || screen === "closed";
}
