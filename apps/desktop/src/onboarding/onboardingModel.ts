// Which first-use GSI setup surface to show. Pure: the view follows the host facts and the stored
// state; a step never completes from a click, a timer or a stored page number.
import type { RuntimeStatus } from "../types";
import type { GsiSetupFacts } from "./gsiFacts.ts";
import type { OnboardingState, StoredOnboarding } from "./onboardingStorage.ts";

export type LockScreen =
  | "welcome"
  | "resume"
  | "busy"
  | "notfound"
  | "nosteam"
  | "multiple"
  | "write"
  | "port"
  | "secret"
  | "conflict"
  | "escape";

export type ChecklistScreen =
  | "install"
  | "conflict"
  | "closed"
  | "running"
  | "unknownDota"
  | "waiting"
  | "nodata"
  | "rejected"
  | "received"
  | "unknown"
  | "hostlost";

export type ChecklistStep = 1 | 2 | 3 | "done" | "unknown";

export type OnboardingView =
  | { kind: "none" }
  /** `failure` is the code to explain when the screen's own text does not cover it. */
  | { kind: "lock"; screen: LockScreen; failure: string | null }
  | {
      kind: "checklist";
      step: ChecklistStep;
      screen: ChecklistScreen;
      hidden: boolean;
      busy: boolean;
      failure: string | null;
    };

/** The install attempt of this run. `succeeded` waits for the next runtime status to confirm it. */
export type InstallAttempt =
  | { kind: "idle" }
  | { kind: "running" }
  | { kind: "succeeded" }
  | { kind: "failed"; code: string };

/** What lives only as long as the renderer run. */
export interface OnboardingRun {
  /** The stored state as loaded at the start of the run; it decides the lock and `resume`. */
  atStart: StoredOnboarding;
  lockShown: boolean;
  /** The player left the lock in this run. */
  left: boolean;
  /** The host confirmed the install; a later listener fault does not bring the lock back. */
  confirmed: boolean;
  /** Opened from "Show setup steps again" on Status. */
  replay: boolean;
  escapeOpen: boolean;
  nodataOpen: boolean;
  attempt: InstallAttempt;
}

export interface OnboardingInput {
  status: RuntimeStatus | null;
  hostLost: boolean;
  /** `null` when the facts were not read: every fact is unknown. */
  facts: GsiSetupFacts | null;
  /** The current stored state, kept in memory when storage refuses a write. */
  stored: OnboardingState;
  run: OnboardingRun;
  /** Another modal is open; the lock waits for it before it first appears. */
  otherModalOpen: boolean;
}

/** A rejected token is worth naming this long after it happened. */
const RECENT_REJECTION_MS = 60_000;

export function newRun(atStart: StoredOnboarding): OnboardingRun {
  return {
    atStart,
    lockShown: false,
    left: false,
    confirmed: false,
    replay: false,
    escapeOpen: false,
    nodataOpen: false,
    attempt: { kind: "idle" },
  };
}

export type RunEvent =
  | { type: "lock_shown" }
  | { type: "install_pressed" }
  /** `null` is success; anything else is the command's error text. */
  | { type: "install_returned"; code: string | null }
  | { type: "leave_pressed" }
  | { type: "back_pressed" }
  | { type: "escape_key" }
  /** "Remind me next time", "No Dota 2 on this PC" or "Continue without Dota 2". */
  | { type: "left" }
  | { type: "replay" }
  /** The host listens with the owned file while the lock was up. */
  | { type: "confirmed" }
  /** "Done", or "Use Kohbor first": the checklist opened from Status closes. */
  | { type: "replay_closed" }
  | { type: "no_data_pressed" };

export function reduceRun(run: OnboardingRun, event: RunEvent): OnboardingRun {
  const busy = run.attempt.kind === "running" || run.attempt.kind === "succeeded";
  switch (event.type) {
    case "lock_shown":
      return run.lockShown ? run : { ...run, lockShown: true };
    case "install_pressed":
      // One attempt at a time.
      return run.attempt.kind === "running"
        ? run
        : { ...run, attempt: { kind: "running" }, escapeOpen: false, nodataOpen: false };
    case "install_returned":
      if (run.attempt.kind !== "running") return run;
      if (event.code === null) return { ...run, attempt: { kind: "succeeded" } };
      // The app is closing: nothing to report and nothing changed.
      if (event.code === "CANCELLED") return { ...run, attempt: { kind: "idle" } };
      return { ...run, attempt: { kind: "failed", code: event.code } };
    case "leave_pressed":
      return busy ? run : { ...run, escapeOpen: true };
    case "back_pressed":
      return { ...run, escapeOpen: false };
    case "escape_key":
      return busy ? run : { ...run, escapeOpen: !run.escapeOpen };
    case "left":
      return { ...run, left: true, escapeOpen: false, attempt: { kind: "idle" } };
    case "replay":
      return { ...run, replay: true };
    case "confirmed":
      return run.confirmed ? run : { ...run, confirmed: true, escapeOpen: false, attempt: { kind: "idle" } };
    case "replay_closed":
      return run.replay ? { ...run, replay: false } : run;
    case "no_data_pressed":
      return { ...run, nodataOpen: true };
  }
}

/** Never set up on this installation, as far as the host can say. Unknown is not "never". */
export function gsiNeverSetUp(status: RuntimeStatus, facts: GsiSetupFacts | null): boolean {
  const { state, reason } = status.intake;
  if (state === "not_configured") return true;
  // A failed install turns `not_configured` into `unavailable` without recording anything.
  return state === "unavailable" && facts?.config_file === "not_recorded" && reason !== "GSI_SECRET_UNAVAILABLE";
}

/** The listener is up with the owned file: the host's confirmation of an install. */
export function listening(status: RuntimeStatus): boolean {
  const { state } = status.intake;
  return state === "listening" || state === "receiving" || state === "stale";
}

function storedAllowsLock(atStart: StoredOnboarding): boolean {
  if (atStart === "unreadable") return false;
  if (atStart === null) return true;
  if (atStart.leave !== null) return atStart.leave === "later";
  // A player from the earlier dialog sees the lock once, then only the checklist.
  return !(atStart.legacy && atStart.started);
}

function lockOpen({ status, facts, run, otherModalOpen }: OnboardingInput & { status: RuntimeStatus }): boolean {
  if (run.left || run.confirmed) return false;
  if (!run.lockShown) return !otherModalOpen && gsiNeverSetUp(status, facts) && storedAllowsLock(run.atStart);
  // Once shown it ends only on the host's confirmation or the player leaving, so a failure stays
  // on screen even after the file was written (a port failure records the file first).
  const { kind } = run.attempt;
  return kind === "running" || kind === "failed" || !listening(status);
}

function lockView({ facts, run }: OnboardingInput): OnboardingView {
  const show = (screen: LockScreen, failure: string | null = null): OnboardingView => ({ kind: "lock", screen, failure });
  const { attempt, atStart } = run;
  if (attempt.kind === "running" || attempt.kind === "succeeded") return show("busy");
  if (run.escapeOpen) return show("escape");
  if (attempt.kind === "failed") {
    switch (attempt.code) {
      case "GSI_GAME_NOT_FOUND":
        if (facts?.game_lookup === "steam_missing") return show("nosteam");
        return show(facts?.game_lookup === "multiple" ? "multiple" : "notfound");
      case "GSI_CONFIG_WRITE_FAILED":
        return show("write");
      case "GSI_PORT_UNAVAILABLE":
      case "GSI_PORT_EXHAUSTED":
        return show("port");
      case "GSI_SECRET_UNAVAILABLE":
        return show("secret");
      case "GSI_CONFIG_CONFLICT":
        return show("conflict");
      default:
        return show("write", attempt.code);
    }
  }
  const interrupted = atStart !== null && atStart !== "unreadable" && atStart.started && !atStart.done;
  return show(interrupted ? "resume" : "welcome");
}

function checklistView({ status, facts, stored, run }: OnboardingInput & { status: RuntimeStatus }): OnboardingView {
  const failed = run.attempt.kind === "failed" ? run.attempt.code : null;
  const show = (step: ChecklistStep, screen: ChecklistScreen, failure: string | null = failed): OnboardingView => ({
    kind: "checklist",
    step,
    screen,
    hidden: stored.hidden,
    busy: run.attempt.kind === "running",
    failure,
  });
  const { state, reason } = status.intake;
  const hostFailure = state === "unavailable" ? reason : null;
  const conflict = failed === "GSI_CONFIG_CONFLICT" || hostFailure === "GSI_CONFIG_CONFLICT";
  const install = () => show(1, conflict ? "conflict" : "install", failed ?? hostFailure);

  if (facts === null) {
    return state === "not_configured" || state === "unavailable" ? install() : show("unknown", "unknown");
  }
  // Data that arrived once does not mean the game is heard now: a port or secret failure wins.
  if (facts.first_data && facts.config_file === "match" && state !== "unavailable" && state !== "not_configured") return show("done", "received");
  if (facts.config_file === "changed") return show(1, "conflict");
  if (facts.config_file === "absent" || facts.config_file === "not_recorded") return install();
  if (facts.config_file === "unknown") return show("unknown", "unknown");
  // The file is right but nothing listens for the game: step 1 is not done.
  if (state === "unavailable" || state === "not_configured") return install();
  if (!listening(status)) return show("unknown", "unknown");

  switch (facts.dota_start) {
    case "closed":
      return show(2, "closed");
    case "before_config":
      return show(2, "running");
    case "unknown":
      return show(2, "unknownDota");
    case "after_config": {
      const age = facts.auth_rejected_age_ms;
      if (age !== null && age <= RECENT_REJECTION_MS) return show(3, "rejected");
      return show(3, run.nodataOpen ? "nodata" : "waiting");
    }
  }
}

/** The lock is shown, or waits only for another modal: other first-run offers wait for it. */
export function lockPending(input: OnboardingInput): boolean {
  if (input.status === null || input.hostLost) return false;
  return onboardingView({ ...input, otherModalOpen: false }).kind === "lock";
}

/** The lock is up and the host now confirms the install: end it for this run. */
export function lockConfirmed({ status, run }: OnboardingInput): boolean {
  if (status === null || !run.lockShown || run.confirmed || run.left) return false;
  const { kind } = run.attempt;
  return kind !== "running" && kind !== "failed" && listening(status);
}

/** First match wins. The sign-in gate replaces the shell, so it is not asked here. */
export function onboardingView(input: OnboardingInput): OnboardingView {
  const { status, hostLost, facts, stored, run } = input;
  if (status === null) return { kind: "none" };
  if (hostLost) {
    // Never a lock for our own fault.
    return stored.started
      ? { kind: "checklist", step: "unknown", screen: "hostlost", hidden: stored.hidden, busy: false, failure: null }
      : { kind: "none" };
  }
  const { phase } = status.session;
  if (phase === "draft" || phase === "pregame" || phase === "live" || phase === "post_game") return { kind: "none" };
  if (lockOpen({ ...input, status })) return lockView(input);

  const unfinished = stored.started && !stored.done && stored.leave === null;
  // Storage cannot say what the player saw: guide without locking.
  const unreadable = run.atStart === "unreadable" && gsiNeverSetUp(status, facts);
  if (run.replay || facts?.config_file === "absent" || unfinished || unreadable) {
    return checklistView({ ...input, status });
  }
  return { kind: "none" };
}
