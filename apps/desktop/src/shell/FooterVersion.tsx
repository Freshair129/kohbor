import { useState } from "react";
import type { Locale } from "../copy";
import type { AppVersionView } from "./appVersionModel";
import { updateCopy } from "./updateCopy";
import { updateView } from "./updateModel";
import type { UpdateStatusSnapshot } from "./updateStatusStore";

/** The version in the bottom bar with a manual check. A build without an updater opens the release page instead. */
export function FooterVersion({ appVersion, locale, snapshot, check, openReleasePage }: {
  appVersion: AppVersionView;
  locale: Locale;
  snapshot: UpdateStatusSnapshot;
  check: () => Promise<void>;
  openReleasePage: () => Promise<void>;
}) {
  const text = updateCopy(locale);
  const view = updateView(snapshot.reply, locale);
  const [asked, setAsked] = useState(false);
  const hasUpdater = snapshot.reply !== null && snapshot.reply.state !== "not_configured";
  const blocked = snapshot.pending !== null || snapshot.reply?.match_active === true || (hasUpdater && !view.canCheck);
  const result = asked ? (snapshot.error ? text.requestFailed : hasUpdater ? view.headline : "") : "";

  return (
    <span className="shell-footer-version">
      <span className="mono">{appVersion.compact}</span>
      <button type="button" disabled={blocked} title={hasUpdater ? undefined : text.openPageHint}
        onClick={() => { setAsked(true); void (hasUpdater ? check() : openReleasePage()); }}>
        {text.check}
      </button>
      <span className="shell-footer-version-result" role="status">{result}</span>
    </span>
  );
}
