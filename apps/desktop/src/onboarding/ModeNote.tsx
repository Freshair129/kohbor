import { onboardingCopy, type Locale } from "../copy";

/** Advice about the Dota 2 display mode. It never says which mode is in use and blocks nothing. */
export function ModeNote({ locale, open, onOpen, onGotIt, asStep }: {
  locale: Locale;
  open: boolean;
  onOpen: () => void;
  onGotIt: () => void;
  /** As a step of the stepper the way on is "Continue"; on Status it only closes the note. */
  asStep?: boolean;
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
          {/* Named with the one feature it affects; the rest of the app does not require it. */}
          <li>{text.minimap}</li>
        </ul>
      </div>
      <details>
        <summary>{text.more}</summary>
        <p>{text.noGameData}</p>
      </details>
      <p>{text.how}</p>
      <div className="setup-check-actions">
        <button type="button" className={asStep ? "primary" : undefined} onClick={onGotIt}>{asStep ? text.continue : text.gotIt}</button>
      </div>
    </section>
  );
}
