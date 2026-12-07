import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { TOPBAR_READER_DEFAULT_ENABLED, topbarReaderEnabledFromHost } from "./topbarReaderModel";

export function useTopbarReaderSetting() {
  const [enabled, setEnabled] = useState(TOPBAR_READER_DEFAULT_ENABLED);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [saveFailed, setSaveFailed] = useState(false);

  useEffect(() => {
    let active = true;
    void invoke<unknown>("topbar_reader_setting_get")
      .then((value) => {
        if (active) setEnabled(topbarReaderEnabledFromHost(value));
      })
      .catch(() => undefined)
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => { active = false; };
  }, []);

  const change = useCallback((next: boolean) => {
    if (saving) return;
    const previous = enabled;
    setSaving(true);
    setSaveFailed(false);
    void invoke<boolean>("topbar_reader_setting_set", { enabled: next })
      .then((saved) => setEnabled(typeof saved === "boolean" ? saved : next))
      .catch(() => {
        setEnabled(previous);
        setSaveFailed(true);
      })
      .finally(() => setSaving(false));
  }, [enabled, saving]);

  return { enabled, loading, saving, saveFailed, change };
}
