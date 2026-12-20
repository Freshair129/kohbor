import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { logUiState } from "../logs/frontend";
import {
  LAST_SEEN_POLL_MS, LAST_SEEN_PREF_EVENT, LAST_SEEN_PREF_KEY, parseLastSeenReadModel, readLastSeenEnabled, writeLastSeenEnabled,
  type ReceivedLastSeen,
} from "./lastSeenModel";

function storage(): Storage | null {
  try { return typeof window === "undefined" ? null : window.localStorage; } catch { return null; }
}

/** The one on/off boolean (default on), shared by every renderer window through localStorage. */
export function useLastSeenSetting(): [boolean, (enabled: boolean) => void] {
  const [enabled, setEnabled] = useState(() => readLastSeenEnabled(storage()));
  useEffect(() => {
    const reread = () => setEnabled(readLastSeenEnabled(storage()));
    const onStorage = (event: StorageEvent) => { if (event.key === LAST_SEEN_PREF_KEY || event.key === null) reread(); };
    window.addEventListener("storage", onStorage);
    window.addEventListener(LAST_SEEN_PREF_EVENT, reread);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(LAST_SEEN_PREF_EVENT, reread);
    };
  }, []);
  const change = useCallback((next: boolean) => {
    setEnabled(writeLastSeenEnabled(storage(), next));
    window.dispatchEvent(new Event(LAST_SEEN_PREF_EVENT));
  }, []);
  return [enabled, change];
}

/**
 * Polls the host read model once a second while the map is visible and the match is live. The setting is passed on every
 * call so the host clears its marks within one cycle when it is turned off. A failed call or a hidden page drops the marks.
 */
export function useLastSeen(enabled: boolean, active: boolean): ReceivedLastSeen | null {
  const [received, setReceived] = useState<ReceivedLastSeen | null>(null);
  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) { setReceived(null); return; }
    if (!enabled) {
      setReceived(null);
      // One call tells the host to clear; nothing is polled while the setting is off.
      void invoke("last_seen_read_model", { enabled: false }).catch(() => { logUiState("command_failed", { surface: "last_seen", action: "clear" }); });
      return;
    }
    if (!active) { setReceived(null); return; }
    let alive = true;
    let inFlight = false;
    const poll = async () => {
      if (!alive || document.visibilityState !== "visible" || inFlight) return;
      inFlight = true;
      try {
        const model = parseLastSeenReadModel(await invoke<unknown>("last_seen_read_model", { enabled: true }));
        if (alive && document.visibilityState === "visible") setReceived(model ? { model, receivedAtMs: Date.now() } : null);
      } catch {
        if (alive) setReceived(null);
      } finally {
        inFlight = false;
      }
    };
    const onVisibility = () => { if (document.visibilityState === "visible") void poll(); else setReceived(null); };
    void poll();
    const timer = window.setInterval(() => void poll(), LAST_SEEN_POLL_MS);
    document.addEventListener("visibilitychange", onVisibility);
    return () => { alive = false; window.clearInterval(timer); document.removeEventListener("visibilitychange", onVisibility); };
  }, [enabled, active]);
  return received;
}

/** Re-renders each second so a read model that stopped arriving expires by wall time. */
export function useSecondTick(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}
