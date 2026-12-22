import { HeroPortrait } from "../deck/HeroPortrait";
import { idleBoardCopy, type IdleActionKind, type IdleBoardView } from "./idleBoardModel";
import "./idleBoard.css";

function LoadingLines({ label }: { label: string }) {
  return <div className="idle-skeleton" role="status" aria-label={label}><span /><span /><span /></div>;
}

/**
 * Live page when no match is in progress (UI-002 amended, DEC-LIVE-IDLE-BOARD-20261216; UX-SPEC 4.0.1).
 * Presentational only: the model decides every state and string, the container wires the existing commands.
 * Blocks: A headline band with at most one primary action, B last match, C today, D pack blocker line (only on a problem).
 */
export function IdleBoard({ view, locale, busy, notice, onAction, onOpenSummary, onOpenInsights, onOpenOverview, onOpenPacks, onRetryPacks }: {
  view: IdleBoardView;
  locale: "th" | "en";
  /** The install action is running. */
  busy: boolean;
  /** A failure message for the last primary action, shown as an alert. */
  notice: string | null;
  onAction: (kind: IdleActionKind) => void;
  onOpenSummary: () => void;
  onOpenInsights: (matchKey: string) => void;
  onOpenOverview: () => void;
  onOpenPacks: () => void;
  onRetryPacks: () => void;
}) {
  const text = idleBoardCopy(locale);
  const { headline, action, lastMatch, today, pack } = view;
  const reasonId = "idle-primary-reason";
  const actionBusy = busy && action?.kind === "install_gsi";
  return (
    <section className="idle-board" aria-label={text.boardLabel} lang={locale} data-testid="live-idle-board"
      data-state={headline.kind} data-dimmed={view.dimmed ? "true" : undefined}>
      <div className="idle-stage">
        <div className="idle-headline" data-tone={headline.tone} key={headline.kind}>
          <span className="idle-bar" aria-hidden="true" />
          <div className="idle-headline-text" role="status" aria-busy={headline.loading ? "true" : undefined}>
            <h2>{headline.title}</h2>
            <p>{headline.sentence}</p>
            {notice !== null && <p className="idle-notice" role="alert">{notice}</p>}
          </div>
          {action && <div className="idle-headline-action">
            <button type="button" className="idle-primary" disabled={action.disabled} aria-busy={actionBusy ? "true" : undefined}
              aria-describedby={action.reason ? reasonId : undefined} onClick={() => onAction(action.kind)}>{action.label}</button>
            {action.reason && <span id={reasonId} className="idle-reason">{action.reason}</span>}
          </div>}
        </div>
        {view.dimLabel && <p className="idle-dim-label">{view.dimLabel}</p>}
        <div className="idle-cards">
          <article className={`idle-card idle-last${lastMatch.stale ? " idle-card-stale" : ""}`} data-stale={lastMatch.stale ? "true" : undefined}
            aria-labelledby="idle-last-heading" aria-busy={lastMatch.state === "loading" ? "true" : undefined}>
            <h3 id="idle-last-heading">{text.lastMatch}</h3>
            {lastMatch.state === "loading" && <LoadingLines label={text.loading} />}
            {lastMatch.state === "unavailable" && <p className="idle-muted" role="status">{lastMatch.unavailableMessage}</p>}
            {lastMatch.state === "empty" && <>
              <p className="idle-muted" role="status">{lastMatch.emptyMessage}</p>
              <p className="idle-hint">{lastMatch.emptyHint}</p>
            </>}
            {lastMatch.state === "ready" && <>
              <div className="idle-last-match">
                <HeroPortrait heroId={lastMatch.heroId} size="lg" alt={lastMatch.heroName} />
                <div className="idle-last-row">
                  <strong className="idle-hero">{lastMatch.heroName}</strong>
                  <span className="idle-result" data-result={lastMatch.result ?? "unknown"}>{lastMatch.resultLabel}</span>
                  <span>{text.kda} {lastMatch.kda}</span>
                  <span>{lastMatch.duration}</span>
                  <span className="idle-age">{lastMatch.ageText}</span>
                </div>
              </div>
              <div className="idle-last-actions">
                {lastMatch.canOpenSummary && <button type="button" className="idle-secondary" onClick={onOpenSummary}>{text.openSummary}</button>}
                {lastMatch.insights.kind === "ready"
                  ? <button type="button" className="idle-secondary" onClick={() => onOpenInsights((lastMatch.insights as { matchKey: string }).matchKey)}>{text.openInsights}</button>
                  : <p className="idle-hint">{lastMatch.insights.text}</p>}
              </div>
            </>}
          </article>
          <article className="idle-card idle-today" aria-labelledby="idle-today-heading" aria-busy={today.state === "loading" ? "true" : undefined}>
            <h3 id="idle-today-heading">{text.today}</h3>
            {today.state === "loading" && <LoadingLines label={text.loading} />}
            {(today.state === "none_today" || today.state === "unavailable") && <p className="idle-muted" role="status">{today.message}</p>}
            {today.state === "ready" && <>
              <p className="idle-today-value">{text.matchCount(today.matches!)} · {today.wins}/{today.losses} · {today.winRate === null ? "—" : `${today.winRate}%`}</p>
              {today.scopeLabel && <p className="idle-hint">{today.scopeLabel}</p>}
            </>}
            <div className="idle-last-actions">
              <button type="button" className="idle-secondary" onClick={onOpenOverview}>{text.openOverview}</button>
            </div>
          </article>
        </div>
        {pack && <div className="idle-pack" data-kind={pack.kind}>
          <span>{pack.text}</span>
          <button type="button" className="idle-secondary" onClick={pack.retry ? onRetryPacks : onOpenPacks}>{pack.retry ? text.retry : text.openPacks}</button>
        </div>}
      </div>
    </section>
  );
}
