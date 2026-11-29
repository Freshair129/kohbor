/** One dashed reason line per card for unknown values: the reason is text on the card, never a tooltip. */
export function UnknownReason({ children }: { children: string }) {
  return <p className="gamedata-unknown-reason"><span aria-hidden="true">— </span>{children}</p>;
}
