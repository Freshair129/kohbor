import { useHeroMapIcon } from "./heroMapIcon";
import { lastSeenCopy, type LastSeenMarkView } from "./lastSeenModel";
import "./lastSeen.css";

/** The game's own minimap hero icon at its natural look (no crop, no ring); the selection portrait or a chip when it cannot be read. */
function MarkArt({ mark }: { mark: LastSeenMarkView }) {
  const icon = useHeroMapIcon(mark.unitname);
  if (icon) return <img className="live-last-seen-icon" src={icon} alt="" draggable={false} />;
  return mark.portrait
    ? <img className="live-last-seen-portrait" src={mark.portrait} alt="" draggable={false} />
    : <span className="live-last-seen-chip" aria-hidden="true">{mark.chip}</span>;
}

/** One mark per roster enemy that is not visible now (UI-027): portrait or short-name chip, with its game-time age. */
export function LastSeenMarks({ marks, locale }: { marks: LastSeenMarkView[]; locale: "th" | "en" }) {
  const text = lastSeenCopy(locale);
  if (marks.length === 0) return null;
  return (
    <ul className="live-last-seen-layer" aria-label={text.layer}>
      {marks.map(mark => (
        <li key={mark.key} className="live-last-seen-mark" style={{ left: mark.left, top: mark.top }}
          data-fade={mark.fade} data-ambiguous={mark.ambiguous ? "true" : "false"}
          data-label-side={parseFloat(mark.left) > 60 ? "left" : "right"}
          aria-label={mark.label} title={mark.title}>
          <MarkArt mark={mark} />
          <span className="live-last-seen-age" aria-hidden="true">{mark.ageText}</span>
        </li>
      ))}
    </ul>
  );
}

/** The legend under the map: a mark is a past position, never the current one. */
export function LastSeenLegend({ locale }: { locale: "th" | "en" }) {
  const text = lastSeenCopy(locale);
  return <p className="live-last-seen-legend" role="note">{text.legend}</p>;
}
