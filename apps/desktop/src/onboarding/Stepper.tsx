import type { StepState } from "./setupChecklistModel";
import "./stepper.css";

/** Numbered steps joined by a line that fills as they are passed. It never completes anything itself. */
export function Stepper({ direction, label, steps, states, stateText }: {
  direction: "row" | "column";
  label: string;
  steps: readonly string[];
  states: readonly StepState[];
  stateText: Record<StepState, string>;
}) {
  return (
    <ol className="setup-stepper" data-direction={direction} aria-label={label}>
      {steps.map((step, index) => {
        const state = states[index] ?? "unknown";
        return (
          <li key={step} data-state={state} aria-current={state === "current" ? "step" : undefined}>
            <span className="setup-step-mark" aria-hidden="true">
              {state === "done" ? <svg viewBox="0 0 16 16"><path d="M3.5 8.5l3 3 6-7" /></svg> : state === "unknown" ? "—" : index + 1}
            </span>
            <span className="setup-step-label">{step}</span>
            <span className="setup-sr">: {stateText[state]}</span>
          </li>
        );
      })}
    </ol>
  );
}
