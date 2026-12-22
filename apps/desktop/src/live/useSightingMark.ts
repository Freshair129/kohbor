import { useEffect, useReducer, useState } from "react";
import { createSightingState, reduceSighting, SIGHTING_MARK_MS, visibleSightingMark, type SightingMark } from "./mapFrameModel";
import type { RiskState } from "./types";

/** UI-008: one mark per newly admitted anonymous sighting; dropped when capture is not live. */
export function useSightingMark(state: RiskState | null, live: boolean): SightingMark | null {
  const [sighting, dispatch] = useReducer(
    (current: ReturnType<typeof createSightingState>, input: { visible: number | null; live: boolean; now: number }) =>
      reduceSighting(current, input.visible, input.live, input.now),
    undefined,
    createSightingState,
  );
  const [now, setNow] = useState(() => performance.now());
  // Depend on the count, not the object: the capture gate builds a new risk object on every render, and each
  // dispatch renders again, so an object dependency never settles. A repeated count marks nothing anyway.
  const visible = state?.visible ?? null;
  useEffect(() => {
    dispatch({ visible, live, now: performance.now() });
  }, [visible, live]);
  useEffect(() => {
    if (!sighting.mark) return;
    const remaining = Math.max(0, SIGHTING_MARK_MS + 1 - (performance.now() - sighting.mark.at));
    const timer = window.setTimeout(() => setNow(performance.now()), remaining);
    return () => window.clearTimeout(timer);
  }, [sighting.mark]);
  return visibleSightingMark(sighting, Math.max(now, sighting.mark?.at ?? 0));
}
