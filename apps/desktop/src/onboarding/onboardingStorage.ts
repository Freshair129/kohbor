// What the first-use GSI setup remembers on this PC. No page number and no time are stored: every
// step completes from host facts only. Nothing here is sent anywhere.
// @ts-ignore Explicit source extensions support Node's TypeScript loader.
import { GSI_FIRST_RUN_STORAGE_KEY } from "../shell/gsiSetupModel.ts";

export const ONBOARDING_STORAGE_KEY = "kohbor.onboarding";

export type OnboardingLeave = "later" | "no_dota";

export interface OnboardingState {
  v: 1;
  /** The setup step was shown, or an install succeeded. */
  started: boolean;
  /** The player had answered "Later" to the earlier GSI dialog. */
  legacy: boolean;
  leave: OnboardingLeave | null;
  hidden: boolean;
  done: boolean;
  /** Folds the display mode note; completes no step. */
  mode_note_seen: boolean;
}

/** The stored state at the start of a run: `null` is a new player, `unreadable` allows no lock. */
export type StoredOnboarding = OnboardingState | null | "unreadable";

export type OnboardingStore = Pick<Storage, "getItem" | "setItem">;

export const NEW_ONBOARDING: OnboardingState = {
  v: 1,
  started: false,
  legacy: false,
  leave: null,
  hidden: false,
  done: false,
  mode_note_seen: false,
};

export function parseOnboarding(text: string): OnboardingState | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null) return null;
  const state = value as Record<string, unknown>;
  const flags = ["started", "legacy", "hidden", "done", "mode_note_seen"] as const;
  const leave = state.leave;
  if (state.v !== 1 || !flags.every((flag) => typeof state[flag] === "boolean")) return null;
  if (leave !== null && leave !== "later" && leave !== "no_dota") return null;
  return {
    v: 1,
    started: state.started as boolean,
    legacy: state.legacy as boolean,
    leave,
    hidden: state.hidden as boolean,
    done: state.done as boolean,
    mode_note_seen: state.mode_note_seen as boolean,
  };
}

/**
 * Read the state, or migrate the answer of the earlier first-run dialog when there is none yet.
 * Never writes, and never touches the old key, so an older version still works after a rollback.
 * Whether GSI is set up is not asked here: a migrated state shows nothing by itself.
 */
export function loadOnboarding(store: () => OnboardingStore): StoredOnboarding {
  try {
    const current = store().getItem(ONBOARDING_STORAGE_KEY);
    if (current !== null) return parseOnboarding(current) ?? "unreadable";
    return store().getItem(GSI_FIRST_RUN_STORAGE_KEY) === "declined"
      ? { ...NEW_ONBOARDING, legacy: true }
      : null;
  } catch {
    return "unreadable";
  }
}

/** `false` when storage refused; the caller keeps the state in memory for this run. */
export function saveOnboarding(store: () => OnboardingStore, state: OnboardingState): boolean {
  try {
    store().setItem(ONBOARDING_STORAGE_KEY, JSON.stringify(state));
    return true;
  } catch {
    return false;
  }
}

export const lockShown = (state: OnboardingState): OnboardingState => ({ ...state, started: true });

/** After a successful install from any surface. A player who already has data is not restarted. */
export function installSucceeded(state: OnboardingState, firstData: boolean): OnboardingState {
  return firstData ? state : { ...state, started: true, leave: null, done: false };
}

export const playerLeft = (state: OnboardingState, leave: OnboardingLeave): OnboardingState => ({
  ...state,
  started: true,
  leave,
});

export const checklistDone = (state: OnboardingState): OnboardingState => ({ ...state, done: true });

export const checklistHidden = (state: OnboardingState, hidden: boolean): OnboardingState => ({
  ...state,
  hidden,
});

export const modeNoteSeen = (state: OnboardingState): OnboardingState => ({ ...state, mode_note_seen: true });
