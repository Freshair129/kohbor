import { useCallback, useEffect, useRef, useState } from "react";
import { deliveryClient, type DeliveryClient } from "./deliveryClient";
import { deliveryRunning, deliveryStamp, type DeliveryView } from "./deliveryModel.mjs";

/** How often the page asks the host for its state while a round runs or waits for the match to end. */
export const DELIVERY_POLL_MS = 3000;

export interface GameDataDelivery {
  /** The host's last view; null until it answered or when it cannot be read. */
  view: DeliveryView | null;
  /** True once the first answer (or failure) arrived. */
  settled: boolean;
  /**
   * Changes when the delivered files may have changed (a round ended, or another set is in place), so the
   * page reads its text and images again. It holds still while a round runs.
   */
  stamp: string;
  /** True after the last attempt to save a preference failed. */
  prefsFailed: boolean;
  /** Asks for one more round, then reads the state. */
  retry(): void;
  /** Sets the switch and the first-view acknowledgement, then reads the state. */
  setPrefs(patch: { enabled?: boolean; disclosure_seen?: boolean }): void;
}

/**
 * Reads the host's delivery state while `active`, and again every few seconds only while a round
 * runs or waits. The hook never requests anything itself.
 */
export function useGameDataDelivery(active: boolean, client: DeliveryClient = deliveryClient): GameDataDelivery {
  const [view, setView] = useState<DeliveryView | null>(null);
  const [settled, setSettled] = useState(false);
  const [stamp, setStamp] = useState("none|0");
  const [prefsFailed, setPrefsFailed] = useState(false);
  // Bumped by a user action: the effect below then reads at once and polls while a round runs.
  const [kick, setKick] = useState(0);
  const alive = useRef(true);
  const last = useRef<{ view: DeliveryView | null; key: string }>({ view: null, key: "null" });
  const epoch = useRef(0);

  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; };
  }, []);

  useEffect(() => {
    if (!active) return undefined;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let stopped = false;
    const tick = () => {
      client.get().then(
        (next) => ({ ok: true as const, next }),
        () => ({ ok: false as const, next: null }),
      ).then(({ ok, next }) => {
        if (stopped || !alive.current) return;
        const before = last.current.view;
        // One failed read while a round runs keeps what was known and tries again.
        if (!ok && deliveryRunning(before)) {
          timer = setTimeout(tick, DELIVERY_POLL_MS);
          return;
        }
        const key = JSON.stringify(next);
        if (key !== last.current.key) {
          last.current = { view: next, key };
          setView(next);
        }
        setSettled(true);
        if (!deliveryRunning(next)) {
          // A round that ended may have changed files even when the set and its date did not.
          if (deliveryRunning(before)) epoch.current += 1;
          setStamp(`${deliveryStamp(next)}|${epoch.current}`);
        } else {
          timer = setTimeout(tick, DELIVERY_POLL_MS);
        }
      });
    };
    tick();
    return () => {
      stopped = true;
      if (timer !== null) clearTimeout(timer);
    };
  }, [active, client, kick]);

  const retry = useCallback(() => {
    void client.refresh().catch(() => false).then(() => { if (alive.current) setKick((value) => value + 1); });
  }, [client]);

  const setPrefs = useCallback((patch: { enabled?: boolean; disclosure_seen?: boolean }) => {
    void client.setPrefs(patch).then(
      () => { if (alive.current) setPrefsFailed(false); },
      () => { if (alive.current) setPrefsFailed(true); },
    ).then(() => { if (alive.current) setKick((value) => value + 1); });
  }, [client]);

  return { view, settled, stamp, prefsFailed, retry, setPrefs };
}
