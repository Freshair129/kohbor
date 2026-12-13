import { useCallback, useEffect, useRef, useState } from "react";
import {
  DEFAULT_SECOND_MONITOR_SIDE,
  SECOND_MONITOR_STORAGE_KEY,
  isSecondMonitorSide,
  persistSecondMonitorSide,
  readSecondMonitorSide,
  type SecondMonitorSide,
} from "./secondMonitorModel";
import { buildSecondMonitorSettingPayload, logUiState } from "../logs/frontend";

/** Per-device display preference (localStorage), like the rail state. Default off; the user picks the side once. */
export function useSecondMonitorSide() {
  const initialSource = useRef<"storage" | "default">("default");
  const initialPersisted = useRef(false);
  const [side, setSide] = useState<SecondMonitorSide>(() => {
    if (typeof window === "undefined") return DEFAULT_SECOND_MONITOR_SIDE;
    try {
      const stored = window.localStorage.getItem(SECOND_MONITOR_STORAGE_KEY);
      initialPersisted.current = isSecondMonitorSide(stored);
      initialSource.current = initialPersisted.current ? "storage" : "default";
      return readSecondMonitorSide({ getItem: () => stored });
    } catch { return DEFAULT_SECOND_MONITOR_SIDE; }
  });
  const currentSide = useRef(side);
  currentSide.current = side;
  useEffect(() => {
    logUiState("second_monitor_setting_changed", buildSecondMonitorSettingPayload({
      side, persisted: initialPersisted.current, source: initialSource.current,
    }));
  }, []);
  const change = useCallback((next: SecondMonitorSide) => {
    if (!isSecondMonitorSide(next)) return;
    const changed = currentSide.current !== next;
    currentSide.current = next;
    setSide(next);
    let persisted = false;
    if (typeof window !== "undefined") {
      try {
        persistSecondMonitorSide(window.localStorage, next);
        persisted = window.localStorage.getItem(SECOND_MONITOR_STORAGE_KEY) === next;
      } catch { /* In-memory display still changes. */ }
    }
    if (changed) logUiState("second_monitor_setting_changed", buildSecondMonitorSettingPayload({ side: next, persisted, source: "user" }));
  }, []);
  return { side, change };
}
