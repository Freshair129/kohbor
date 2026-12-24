import { useState } from "react";
import { onboardingCopy, type Locale } from "../copy";
import { ModeNote } from "./ModeNote";
import { Presence } from "./Presence";
import "./setupChecklist.css";

/** On Status: reopen the setup steps, and the display mode note. */
// Reading the note here does not mark the display mode step: the setting is made inside Dota 2.
export function SetupStatusRow({ locale, onReplay }: { locale: Locale; onReplay: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="setup-status-row">
      <button type="button" onClick={onReplay}>{onboardingCopy[locale].checklist.replay}</button>
      {open
        ? <Presence><ModeNote locale={locale} open onOpen={() => setOpen(true)} onGotIt={() => setOpen(false)} /></Presence>
        : <ModeNote locale={locale} open={false} onOpen={() => setOpen(true)} onGotIt={() => setOpen(false)} />}
    </div>
  );
}
