import { onboardingCopy, type Locale } from "../copy";

/** Advice about the Dota 2 display mode. It never says which mode is in use and blocks nothing. */
export function ModeNote({ locale, open, onOpen, onGotIt, start }: {
  locale: Locale;
  open: boolean;
  onOpen: () => void;
  onGotIt: () => void;
  /** Start Dota 2 belongs to the note only while Dota 2 is closed. */
  start?: { disabled: boolean; run: () => void };
}) {
  const text = onboardingCopy[locale].mode;
  if (!open) return <button type="button" className="setup-link mode-note-link" onClick={onOpen}>{text.link}</button>;
  return (
    <section className="mode-note" aria-label={text.link}>
      {/* Announced once when it appears; focus does not move. */}
      <div role="status">
        <strong>{text.title}</strong>
        <ul>
          <li>{text.use}</li>
          <li>{text.avoid}</li>
          <li>{text.untested}</li>
        </ul>
      </div>
      <details>
        <summary>{text.more}</summary>
        <p>{text.minimap}</p>
        <p>{text.noGameData}</p>
      </details>
      <p>{text.how}</p>
      <div className="setup-check-actions">
        {start && <button type="button" className="setup-primary" disabled={start.disabled} onClick={start.run}>{text.start}</button>}
        <button type="button" onClick={onGotIt}>{text.gotIt}</button>
      </div>
    </section>
  );
}
