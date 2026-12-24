// Presentation rules of the setup checklist and the display mode note, free of React.
import type { ChecklistScreen, ChecklistStep } from "./onboardingModel.ts";

export const CHECKLIST_WIDTH = 318;
/** Below this room for the page, the checklist is one bar (SPEC-D §2). */
export const PAGE_MIN_WIDTH = 900;

export const isCompact = (shellWidth: number) => shellWidth - CHECKLIST_WIDTH < PAGE_MIN_WIDTH;

/** `noted`: the player read the advice. It is not `done`: Kohbor cannot check the display mode. */
export type StepState = "done" | "current" | "todo" | "unknown" | "noted";

/**
 * The stepper shows four steps: install, open Dota 2, set the display mode inside Dota 2, load a
 * match. The host knows nothing about the third one, so it is advice and holds nothing back.
 */
export function stepperStates(step: ChecklistStep, noteRead: boolean, noteOpen: boolean): StepState[] {
  if (step === "unknown") return ["unknown", "unknown", "unknown", "unknown"];
  if (step === 1) return ["current", "todo", "todo", "todo"];
  const read: StepState = noteRead ? "noted" : "todo";
  if (step === "done") return ["done", "done", read, "done"];
  // Dota 2 is not open yet: the advice can be read, but it is not the current step.
  if (step === 2) return ["done", "current", read, "todo"];
  return noteOpen ? ["done", "done", "current", "todo"] : ["done", "done", read, "current"];
}

/** The note can be read at steps 2 and 3, never in the install step or the lock. */
export function noteApplies(step: ChecklistStep): boolean {
  return step === 2 || step === 3;
}

/** The display mode step is current once Dota 2 has been seen running and no data has come yet. */
export function displayStepCurrent(step: ChecklistStep, screen: ChecklistScreen, noteRead: boolean): boolean {
  return step === 3 && screen === "waiting" && !noteRead;
}

export function showsSetupAction(screen: ChecklistScreen): boolean {
  return screen === "install" || screen === "conflict" || screen === "closed";
}
