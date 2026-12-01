import type { GAME_DATA_COPY, Locale } from "../copy";
import { useCreepPortrait } from "./useCreepPortrait";

export type CreepKind = "melee" | "ranged" | "flagbearer" | "siege" | "neutral";

const GLYPHS: Record<CreepKind, string> = { melee: "⚔", ranged: "➶", flagbearer: "⚑", siege: "⛭", neutral: "◆" };

export function creepKindForType(type: string | null | undefined): CreepKind {
  if (!type) return "neutral";
  if (type.endsWith("flagbearer")) return "flagbearer";
  if (type.endsWith("siege")) return "siege";
  if (type.endsWith("ranged")) return "ranged";
  if (type.endsWith("melee")) return "melee";
  return "neutral";
}

/** A creep's runtime portrait, or a typed glyph on hatch that never reads as an unknown value. */
export function CreepPortrait({ unitId, kind, dataAvailable, size = "md", text }: {
  unitId: string | null;
  kind: CreepKind;
  dataAvailable: boolean;
  size?: "sm" | "md" | "lg";
  text: typeof GAME_DATA_COPY[Locale];
}) {
  const src = useCreepPortrait(unitId ?? "", dataAvailable && unitId !== null);
  if (src) return <span className={`gamedata-portrait gamedata-portrait--${size}`}><img src={src} alt="" /></span>;
  return <span className={`gamedata-portrait gamedata-portrait--${size} gamedata-portrait--placeholder`}
    data-offline={dataAvailable ? undefined : "true"} role="img" aria-label={text.noPortrait}>
    <span aria-hidden="true">{GLYPHS[kind]}</span>
  </span>;
}
