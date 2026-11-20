export type OrbProbeTarget = "orb" | "a" | "b" | "c";

export interface OrbProbeState {
  open: boolean;
  clicks: number;
}

export function initialOrbProbeState(): OrbProbeState {
  return { open: false, clicks: 0 };
}

export function reduceOrbProbeClick(state: OrbProbeState, target: OrbProbeTarget): OrbProbeState {
  return {
    open: target === "orb" ? !state.open : state.open,
    clicks: state.clicks + 1,
  };
}

export function orbProbeCounterText(clicks: number): string {
  return `คลิกแล้ว ${Math.max(0, Math.trunc(clicks))} / 200`;
}
