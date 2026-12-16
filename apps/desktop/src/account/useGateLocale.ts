import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { GateLocale } from "./gate";

/**
 * The saved app language, for the gate screen that shows before the shell mounts. Read once, and only while a gate exists; the
 * default is Thai, the app's default. It never blocks the gate: a failed read keeps the default.
 */
export function useGateLocale(enabled: boolean): GateLocale {
  const [locale, setLocale] = useState<GateLocale>("th");
  useEffect(() => {
    if (!enabled) return undefined;
    let alive = true;
    void invoke<{ locale?: string }>("settings_get")
      .then((settings) => { if (alive && settings.locale === "en") setLocale("en"); })
      .catch(() => {});
    return () => { alive = false; };
  }, [enabled]);
  return locale;
}
