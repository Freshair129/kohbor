import { GAME_DATA_DELIVERY_COPY, type Locale } from "../copy";
import { deliveryRow, disclosureDue, type DeliveryState, type DeliveryView } from "./deliveryModel.mjs";

type Props = {
  locale: Locale;
  view: DeliveryView | null;
  state: DeliveryState;
  /** The dataset's text is already in use, so a missing image set does not leave unit ids as names. */
  textAvailable: boolean;
  /** False while the page has not yet read its text for the set now in place; the status row then waits. */
  textReady: boolean;
  /** The last attempt to save a preference failed. */
  saveFailed: boolean;
  onRetry: () => void;
  onOpenSettings?: () => void;
  onAcknowledge: () => void;
  onTurnOff: () => void;
};

/**
 * The first-view disclosure and the one row that says what the host's game-data download is doing
 * or why it did not finish (UPDATE-007). Neither is a dialog and neither blocks the page. Where the
 * delivery has nothing to say the row is absent and the page keeps its own "no text set" row.
 */
export function DeliveryRow({ locale, view, state, textAvailable, textReady, saveFailed, onRetry, onOpenSettings, onAcknowledge, onTurnOff }: Props) {
  const text = GAME_DATA_DELIVERY_COPY[locale];
  const row = deliveryRow(state, textAvailable);
  const message = row.message === null ? null
    : row.message === "downloading" ? text.downloading
      : row.message === "waiting" ? text.waiting
        : row.message === "failed" ? (textAvailable ? text.failedImages(state.code ?? "failed") : text.failed(state.code ?? "failed"))
          : row.message === "rejected" ? text.rejected(state.code ?? "rejected")
            : row.message === "not_published" ? text.notPublished(view?.build ?? 0)
              : text.off;
  const action = row.action === "retry" ? { label: text.retry, run: onRetry }
    : row.action === "settings" && onOpenSettings ? { label: text.openSettings, run: onOpenSettings } : null;
  return <>
    {disclosureDue(view) && <div className="gamedata-delivery-row gamedata-delivery-row--note" role="note">
      <div><strong>{text.label}</strong> <span>{text.disclosure}</span></div>
      <div className="gamedata-delivery-row__actions">
        <button type="button" onClick={onAcknowledge}>{text.disclosureOk}</button>
        <button type="button" onClick={onTurnOff}>{text.turnOff}</button>
      </div>
    </div>}
    {saveFailed && <p className="gamedata-mismatch-row" role="alert">{text.saveFailed}</p>}
    {textReady && message !== null && <div className="gamedata-mismatch-row gamedata-mismatch-row--info gamedata-delivery-row" role="status">
      <span>{message}</span>
      {action !== null && <button type="button" onClick={action.run}>{action.label}</button>}
    </div>}
  </>;
}
