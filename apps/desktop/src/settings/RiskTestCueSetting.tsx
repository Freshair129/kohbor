import { useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { riskTestCueCopy, type Locale } from "../copy";
import { parseRiskTestCueStatus, riskTestCueToggleAllowed, type RiskTestCueStatus } from "../riskTestCueModel";

/** Settings entry for the test-only audible warning for 2 or more enemies missing together (off by default; paused 2026-12-01). */
export function RiskTestCueSetting({ locale }: { locale: Locale }) {
  const text = riskTestCueCopy(locale);
  const id = useId();
  const [status, setStatus] = useState<RiskTestCueStatus | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    void invoke("risk_test_cue_status").then(value => parseRiskTestCueStatus(value), () => null).then(parsed => {
      if (!current) return;
      setStatus(parsed);
      setLoaded(true);
    });
    return () => { current = false; };
  }, []);

  const save = async (enabled: boolean) => {
    setError(null);
    try {
      const parsed = parseRiskTestCueStatus(await invoke("risk_test_cue_set", { enabled }));
      if (!parsed) throw new Error("INVALID");
      setStatus(parsed);
    } catch {
      setError(text.saveFailed);
    }
  };

  return <section className="settings-preferences-card risk-test-cue" aria-labelledby={id}>
    <h3 id={id}>{text.title} <span className="packs-origin-chip">{text.badge}</span></h3>
    <label className="objective-setting-toggle">
      <input type="checkbox" checked={status?.enabled === true} disabled={!riskTestCueToggleAllowed(status)}
        onChange={event => void save(event.currentTarget.checked)} />
      <span>{text.enable}<small>{text.help}</small></span>
    </label>
    <p className="muted">{text.limits}</p>
    {loaded && (!status || !status.available) && <p role="status">{text.unavailable}</p>}
    {error && <p role="alert">{error}</p>}
  </section>;
}
