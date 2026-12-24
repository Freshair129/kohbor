import { SUPPORT_COPY } from "./copy";
import type { Review } from "./ticketModel";

const shown = (value: unknown) => (typeof value === "string" || typeof value === "number" ? String(value) : JSON.stringify(value));

function Fields({ values }: { values: Record<string, unknown> }) {
  return (
    <dl className="support-fields">
      {Object.entries(values).map(([name, value]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>{Array.isArray(value)
            ? (value.length === 0 ? "none" : <ul>{value.map((row, index) => <li key={index}>{Object.entries(row as Record<string, unknown>).map(([key, entry]) => `${key}=${shown(entry)}`).join(" · ")}</li>)}</ul>)
            : shown(value)}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Every field the host will send, as it built it, with the images and the consent lines. */
export function SendReview({ locale, review, images }: { locale: "th" | "en"; review: Review; images: readonly string[] }) {
  const text = SUPPORT_COPY[locale].tickets;
  return (
    <>
      <Fields values={review.ticket} />
      <h4>diagnostics</h4>
      {review.diagnostics ? <Fields values={review.diagnostics} /> : <p className="support-note">{text.noDiagnostics}</p>}
      <h4>{text.images}</h4>
      {images.length === 0 ? <p className="support-note">{text.noImages}</p> : images.map((source, index) => (
        <figure key={index} className="support-image">
          <img src={source} alt={`${text.image} ${index + 1}`} />
          <figcaption>{text.image} {index + 1}: {review.images[index]?.mime}, {Math.ceil((review.images[index]?.bytes ?? 0) / 1024)} KB</figcaption>
        </figure>
      ))}
      <ul className="support-consent">
        {text.consent.map((line) => <li key={line}>{line}</li>)}
        {images.length > 0 && text.consentImages.map((line) => <li key={line}>{line}</li>)}
      </ul>
    </>
  );
}
