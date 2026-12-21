import { useEffect, useId, useState } from "react";
import { GAME_DATA_DELIVERY_COPY, type Locale } from "../copy";
import { deliveryClient, type DeliveryClient } from "../gamedata/deliveryClient";
import type { DeliveryView } from "../gamedata/deliveryModel.mjs";

/**
 * The one persisted switch for the game-data download (UPDATE-006, UPDATE-007), with its disclosure.
 * On by default; with it off the host requests nothing and files verified earlier stay in use. The
 * host stores the switch; this component only reads it and sends the change.
 */
export function GameDataDeliverySetting({ locale, client = deliveryClient }: { locale: Locale; client?: DeliveryClient }) {
  const text = GAME_DATA_DELIVERY_COPY[locale];
  const id = useId();
  const [view, setView] = useState<DeliveryView | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveFailed, setSaveFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    client.get().then((next) => { if (alive) setView(next); }).catch(() => { /* the switch stays disabled */ });
    return () => { alive = false; };
  }, [client]);

  const change = (enabled: boolean) => {
    setSaving(true);
    // Using the switch is itself a view of the disclosure below it.
    client.setPrefs({ enabled, disclosure_seen: true })
      .then((prefs) => {
        // What the host stored is the answer; the full view below only refreshes the reason code.
        setView((current) => current === null ? current : { ...current, enabled: prefs.enabled, disclosureSeen: prefs.disclosureSeen });
        setSaveFailed(false);
        return client.get().then((next) => { if (next !== null) setView(next); }, () => undefined);
      })
      .catch(() => setSaveFailed(true))
      .finally(() => setSaving(false));
  };

  return (
    <section className="settings-preferences-card game-data-delivery-setting" aria-labelledby={id}>
      <label className="objective-setting-toggle">
        <input type="checkbox" checked={view?.enabled === true} disabled={view === null || saving}
          onChange={(event) => change(event.currentTarget.checked)} />
        <span><span id={id}>{text.label}</span><small>{text.disclosure}</small></span>
      </label>
      {view?.code === "no_data_key" && <p className="muted" role="status">{text.noKey}</p>}
      {saveFailed && <p role="alert">{text.saveFailed}</p>}
    </section>
  );
}
