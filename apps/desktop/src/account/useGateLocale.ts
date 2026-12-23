import { useCallback, useEffect, useRef, useState } from "react";
import { DEFAULT_LOCALE, LOCALE_CHANGED_EVENT, readSavedLocale, saveAppLocale } from "../appLocale";
import type { GateLocale } from "./gate";

/**
 * The app language for the gate screen that shows before the shell mounts, and the way to change it there. The saved value
 * is read once, only while a gate exists; the default is English. A choice shows at once and is saved as the app language;
 * `saveFailed` says when it could not be saved. A failed read or save never blocks the gate.
 */
export function useGateLocale(enabled: boolean): { locale: GateLocale; chooseLocale: (locale: GateLocale) => void; saveFailed: boolean } {
  const [locale, setLocale] = useState<GateLocale>(DEFAULT_LOCALE);
  const [saveFailed, setSaveFailed] = useState(false);
  const chosen = useRef(false);
  useEffect(() => {
    if (!enabled) return undefined;
    let alive = true;
    void readSavedLocale().then((saved) => { if (alive && !chosen.current) setLocale(saved); });
    const follow = (event: Event) => { setLocale((event as CustomEvent<GateLocale>).detail); };
    window.addEventListener(LOCALE_CHANGED_EVENT, follow);
    return () => { alive = false; window.removeEventListener(LOCALE_CHANGED_EVENT, follow); };
  }, [enabled]);
  const chooseLocale = useCallback((next: GateLocale) => {
    chosen.current = true;
    setLocale(next);
    setSaveFailed(false);
    void saveAppLocale(next).catch(() => { setSaveFailed(true); });
  }, []);
  return { locale, chooseLocale, saveFailed };
}
