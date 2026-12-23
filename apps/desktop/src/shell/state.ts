import type { Phase } from "../copy";
import type { RuntimeStatus } from "../types";

export type HeaderTone = "fresh" | "stale" | "unknown" | "off" | "warn";

export type ShellDestination = "overview" | "live" | "packs" | "insights" | "gamedata" | "store" | "status" | "logs" | "support" | "settings";
export type ShellNavigationGroup = "primary" | "secondary";
export type ShellNavigationItem = { id: ShellDestination; group: ShellNavigationGroup };

export const DEFAULT_SHELL_DESTINATION = "live" satisfies ShellDestination;

export const SHELL_NAV_ITEMS = [
  { id: "overview", group: "primary" },
  { id: "live", group: "primary" },
  { id: "packs", group: "primary" },
  { id: "insights", group: "primary" },
  { id: "gamedata", group: "primary" },
  { id: "store", group: "primary" },
  { id: "status", group: "secondary" },
  { id: "logs", group: "secondary" },
  { id: "support", group: "secondary" },
  { id: "settings", group: "secondary" },
] as const satisfies readonly ShellNavigationItem[];

export function navigationItemState(destination: ShellDestination, current: ShellDestination | "account") {
  const active = current === destination;
  const tabStop = active || (current === "account" && destination === DEFAULT_SHELL_DESTINATION);
  return { ariaCurrent: active ? "page" as const : undefined, tabIndex: tabStop ? 0 : -1 };
}

export function nextShellDestination(current: ShellDestination, key: string): ShellDestination | null {
  const destinations = SHELL_NAV_ITEMS.map((item) => item.id);
  const index = destinations.indexOf(current);
  if (index < 0) return null;

  if (key === "Home") return destinations[0] ?? null;
  if (key === "End") return destinations[destinations.length - 1] ?? null;
  if (key === "ArrowDown") return destinations[(index + 1) % destinations.length] ?? null;
  if (key === "ArrowUp") return destinations[(index + destinations.length - 1) % destinations.length] ?? null;
  return null;
}

export type StatusLineLabels = {
  gsi: string;
  gamePhase: string;
  gameAge: string;
  capture: string;
  minimapRecording: string;
  gsiSetup: string;
};

export type StatusLineModelInput = {
  labels: StatusLineLabels;
  gsi: { label: string; tone: HeaderTone };
  phase: { label: string; tone: HeaderTone };
  gameAge: string;
  capture: { label: string; tone: HeaderTone };
  minimapRecording: boolean;
  deck: { label: string; tone: HeaderTone; reason: string };
  setupAvailable: boolean;
  hostLost: boolean;
  /** SteamStatus.dota_running: false = known closed (includes a pending launch), null = unknown. */
  dotaRunning: boolean | null;
};

export type StatusLineItem = {
  id: "gsi" | "phase" | "age" | "capture" | "recording" | "deck";
  label: string;
  tone: HeaderTone;
  detail?: string;
};

export type UiEvidenceChipInput = {
  enabled: boolean;
  runBudgetReached: boolean;
  capReached: boolean;
  startProblemCode: string | null;
};

export type UiEvidenceChipLabels = {
  enabled: string;
  runBudgetReached: string;
  capReached: string;
  startProblem: (code: string) => string;
};

/** Lab-only presentation state; the Lab-gated chip module supplies the labels and renders it. */
export function uiEvidenceChipModel(input: UiEvidenceChipInput | null, labels: UiEvidenceChipLabels) {
  if (input === null) return null;
  if (input.startProblemCode !== null) {
    return { label: labels.startProblem(input.startProblemCode), tone: "warn" as const, variant: "start_problem" as const };
  }
  if (!input.enabled) return null;
  if (input.capReached) {
    return { label: labels.capReached, tone: "warn" as const, variant: "cap_reached" as const };
  }
  if (input.runBudgetReached) {
    return { label: labels.runBudgetReached, tone: "warn" as const, variant: "run_budget_reached" as const };
  }
  return { label: labels.enabled, tone: "warn" as const, variant: "enabled" as const };
}

// UI-002 / DEC-HEADER-CHIPS-DOTA-CLOSED-20261216: while Dota 2 is known closed and the host answers, only
// the GSI chip and the Lab recording chip stay. Unknown (null) and host-lost keep every chip.
const DOTA_CLOSED_CHIP_IDS: ReadonlySet<StatusLineItem["id"]> = new Set(["gsi", "recording"]);

export function statusLineModel(input: StatusLineModelInput) {
  const { labels } = input;
  const all: StatusLineItem[] = [
    { id: "gsi", label: `${labels.gsi} · ${input.gsi.label}`, tone: input.gsi.tone },
    { id: "phase", label: `${labels.gamePhase}: ${input.phase.label}`, tone: input.phase.tone },
    { id: "age", label: `${labels.gameAge}: ${input.gameAge}`, tone: "unknown" },
    { id: "capture", label: `${labels.capture} · ${input.capture.label}`, tone: input.capture.tone },
    ...(input.minimapRecording
      ? [{ id: "recording" as const, label: labels.minimapRecording, tone: "warn" as const }]
      : []),
    { id: "deck", label: input.deck.label, tone: input.deck.tone, detail: input.deck.reason },
  ];
  const dotaClosed = input.dotaRunning === false && !input.hostLost;
  const items = dotaClosed ? all.filter((item) => DOTA_CLOSED_CHIP_IDS.has(item.id)) : all;
  return {
    items,
    setupAction: input.setupAvailable ? { label: labels.gsiSetup, destination: "status" as const } : null,
    hostLost: input.hostLost,
  };
}

export type HeaderStatus = Pick<RuntimeStatus, "session" | "intake">;
export type CaptureHeaderInput = { phase: string; paused: boolean | null; phase_reason?: string | null } | null;
export interface HeaderLabels {
  phases: Record<Phase, string>;
  staleSuffix: string;
  capturePhases: Record<string, string>;
  capturePaused: string;
  captureRunning: string;
  captureCovered?: string;
}

export function deriveHeaderState(
  status: HeaderStatus | null,
  capture: CaptureHeaderInput,
  hostLost: boolean,
  labels?: HeaderLabels,
  formatAge?: (ageMs: number) => string,
) {
  const phase = status?.session.phase;
  const sourceLive = status?.intake.state === "receiving" && !hostLost;
  const readinessTone: HeaderTone = !phase || phase === "none"
    ? "unknown"
    : phase === "unsupported"
      ? "off"
      : sourceLive
        ? "fresh"
        : "stale";
  const readinessLabel = phase === undefined
    ? "—"
    : phase === "none" || phase === "unsupported" || sourceLive
      ? labels?.phases[phase] ?? "—"
      : `${labels?.phases[phase] ?? "—"} (${labels?.staleSuffix ?? "—"})`;

  const ageMs = status?.intake.last_admitted_age_ms;
  const gameAge = hostLost || ageMs === null || ageMs === undefined || !Number.isFinite(ageMs) || ageMs < 0
    ? "—"
    : formatAge?.(ageMs) ?? "—";

  const capturePhase = capture === null
    ? "—"
    : labels?.capturePhases[capture.phase] ?? "—";
  const covered = capture?.phase === "stale" && capture.phase_reason === "occluded";
  const captureLabel = capture === null || capturePhase === "—"
    ? "—"
    : covered ? labels?.captureCovered ?? "—"
    : capture.phase === "idle" ? capturePhase
    : `${capturePhase} · ${capture.paused === null ? "—" : capture.paused ? labels?.capturePaused ?? "—" : labels?.captureRunning ?? "—"}`;
  const captureTone: HeaderTone = capture === null || capturePhase === "—" || capture.phase === "unknown" || capture.phase === "idle"
    ? "unknown"
    : covered ? "stale"
    : capture.paused === true || capture.phase === "unsupported"
      ? "off"
      : capture.phase === "live" && capture.paused === false
        ? "fresh"
        : capture.phase === "lost" || capture.phase === "coverage_unavailable"
          ? "warn"
          : capture.phase === "stale"
            ? "stale"
            : "unknown";

  return {
    readiness: { label: readinessLabel, tone: readinessTone },
    gameAge,
    capture: { label: captureLabel, tone: captureTone },
  };
}
