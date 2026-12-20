import { useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { boosterCopy, type Locale } from "../copy";
import { boosterToggleAllowed, parseBoosterStatus, type BoosterStatus } from "./boosterModel";
import { logUiState } from "../logs/frontend";

/** "Booster" entry in the pack library: the louder own-Blink sound (off by default). */
export function BoosterCard({ locale }: { locale: Locale }) {
  const text = boosterCopy(locale);
  const id = useId();
  const [status, setStatus] = useState<BoosterStatus | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [gain, setGain] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    let current = true;
    void invoke("booster_status").then(value => parseBoosterStatus(value), () => null).then(parsed => {
      if (!current) return;
      setStatus(parsed);
      setGain(parsed?.gainDb ?? null);
      setLoaded(true);
    });
    return () => { current = false; };
  }, []);

  const save = async (enabled: boolean, gainDb: number) => {
    setError(null);
    try {
      const parsed = parseBoosterStatus(await invoke("booster_set", { enabled, gain_db: gainDb }));
      if (!parsed) throw new Error("INVALID");
      setStatus(parsed);
      setGain(parsed.gainDb);
    } catch {
      setError(text.saveFailed);
    }
  };

  const test = async () => {
    setTesting(true);
    try { await invoke("booster_test"); } catch { logUiState("command_failed", { surface: "packs", action: "booster_test" }); /* the status line already explains unavailability */ }
    window.setTimeout(() => setTesting(false), 1_500);
  };

  const reason = status && !status.available
    ? text.reasons[status.reason ?? ""] ?? text.reasonFallback
    : !status && loaded ? text.reasonFallback : null;
  const shownGain = gain ?? status?.gainDb ?? 0;
  return <article className="packs-card packs-booster" aria-labelledby={id}>
    <div className="packs-card-body">
      <div className="packs-card-meta"><span className="packs-origin-chip packs-origin-chip--builtin">{text.badge}</span></div>
      <h2 id={id}>{text.title}</h2>
      <p className="muted">{text.subtitle}</p>
      <p className="muted">{text.ownOnly}</p>
      <label className="packs-booster-row">
        <input type="checkbox" checked={status?.enabled === true} disabled={!boosterToggleAllowed(status)}
          onChange={event => void save(event.currentTarget.checked, shownGain)} />
        <span>{text.enable}</span>
      </label>
      <label className="packs-booster-row">
        <span>{text.gain}</span>
        <input type="range" min={0} max={status?.maxGainDb ?? 12} step={1} value={shownGain}
          disabled={!status} aria-valuetext={text.gainValue(shownGain)}
          onChange={event => setGain(Number(event.currentTarget.value))}
          onPointerUp={() => status && void save(status.enabled, shownGain)}
          onKeyUp={() => status && void save(status.enabled, shownGain)} />
        <output>{text.gainValue(shownGain)}</output>
      </label>
      <button type="button" disabled={!status?.available || testing} onClick={() => void test()}>
        {testing ? text.testing : text.test}
      </button>
      <p role="status">{reason ? `${text.unavailable}: ${reason}` : status?.available ? text.available : ""}</p>
      {error && <p role="alert">{error}</p>}
      {status && <p className="muted">{text.latency(status.recommendedGsi.throttle, status.recommendedGsi.buffer)}</p>}
      <p className="muted">{text.customLater}</p>
    </div>
  </article>;
}
