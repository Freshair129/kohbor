import { useState } from "react";
import { onboardingCopy, type Locale } from "../copy";
import { ModeNote } from "./ModeNote";
import "./setupChecklist.css";

/** On Status: reopen the setup steps, and the display mode note. */
export function SetupStatusRow({ locale, onReplay, onNoteSeen }: { locale: Locale; onReplay: () => void; onNoteSeen: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="setup-status-row">
      <button type="button" onClick={onReplay}>{onboardingCopy[locale].checklist.replay}</button>
      <ModeNote locale={locale} open={open} onOpen={() => setOpen(true)}
        onGotIt={() => { setOpen(false); onNoteSeen(); }} />
    </div>
  );
}
