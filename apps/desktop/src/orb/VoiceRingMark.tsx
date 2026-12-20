import type { RingView } from "./orbRing.ts";
import "./voiceRingMark.css";

function arcPath(size: number, radius: number, startDegrees: number, endDegrees: number): string {
  const center = size / 2;
  const point = (degrees: number) => {
    const radians = degrees * Math.PI / 180;
    return `${center + radius * Math.cos(radians)} ${center + radius * Math.sin(radians)}`;
  };
  const span = endDegrees - startDegrees;
  return `M ${point(startDegrees)} A ${radius} ${radius} 0 ${span > 180 ? 1 : 0} 1 ${point(endDegrees)}`;
}

export function VoiceRingMark({ view, discSize }: { view: RingView | null; discSize: number }) {
  if (!view || !Number.isFinite(discSize) || discSize <= view.width_px * 2) return null;

  const inset = view.width_px;
  const ringSize = discSize - inset * 2;
  const center = ringSize / 2;
  const radius = (ringSize - view.width_px) / 2;
  const className = [
    "orb-voice-ring",
    `orb-voice-ring--kind-${view.kind}`,
    `orb-voice-ring--motion-${view.motion}`,
    view.dim ? "orb-voice-ring--dim" : null,
    view.kind === "flash" ? "orb-voice-ring--warning" : null,
  ].filter(Boolean).join(" ");

  return (
    <svg
      className={className}
      viewBox={`0 0 ${ringSize} ${ringSize}`}
      width={ringSize}
      height={ringSize}
      aria-hidden="true"
      focusable="false"
      style={{ position: "absolute", top: inset, left: inset, pointerEvents: "none" }}
    >
      {view.kind === "solid" || view.kind === "flash" ? (
        <circle className="orb-voice-ring__shape" cx={center} cy={center} r={radius} strokeWidth={view.width_px} />
      ) : (
        <path
          className="orb-voice-ring__shape"
          d={view.kind === "thin_arc" ? arcPath(ringSize, radius, -120, -60) : arcPath(ringSize, radius, -157.5, -22.5)}
          strokeWidth={view.width_px}
        />
      )}
    </svg>
  );
}
