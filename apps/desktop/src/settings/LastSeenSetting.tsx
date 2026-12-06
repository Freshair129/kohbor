import { useId } from "react";
import { lastSeenCopy } from "../live/lastSeenModel";
import { useLastSeenSetting } from "../live/useLastSeen";
import type { Locale } from "../copy";

/** UI-027 setting: one boolean, default on. Turning it off clears the marks within one cycle. */
export function LastSeenSetting({ locale }: { locale: Locale }) {
  const text = lastSeenCopy(locale === "en" ? "en" : "th");
  const id = useId();
  const [enabled, change] = useLastSeenSetting();
  return <section className="settings-preferences-card last-seen-setting" aria-labelledby={id}>
    <label className="objective-setting-toggle">
      <input type="checkbox" checked={enabled} onChange={event => change(event.currentTarget.checked)} />
      <span id={id}>{text.setting}<small>{text.settingHelp}</small></span>
    </label>
  </section>;
}
