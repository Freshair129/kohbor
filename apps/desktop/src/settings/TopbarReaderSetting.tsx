import { useId } from "react";
import { copy, type Locale } from "../copy";
import { useTopbarReaderSetting } from "./useTopbarReaderSetting";

/** VISION-005's independent top-bar reader preference, persisted by the host. */
export function TopbarReaderSetting({ locale }: { locale: Locale }) {
  const text = copy(locale).shell;
  const id = useId();
  const { enabled, loading, saving, saveFailed, change } = useTopbarReaderSetting();

  return (
    <section className="settings-preferences-card topbar-reader-setting" aria-labelledby={id}>
      <label className="objective-setting-toggle">
        <input
          type="checkbox"
          checked={enabled}
          disabled={loading || saving}
          onChange={(event) => change(event.currentTarget.checked)}
        />
        <span id={id}>{text.topbarReaderLabel}<small>{text.topbarReaderHelp}</small></span>
      </label>
      {saveFailed && <p role="alert">{text.topbarReaderSaveFailed}</p>}
    </section>
  );
}
