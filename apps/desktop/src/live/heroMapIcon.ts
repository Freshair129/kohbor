// The game's own 32x32 hero minimap icon, read by the host from the installed Dota files (nothing is bundled or saved).
// Same mechanism as the enemy-timer ability and item icons: the `timer_icon` command with kind "hero_icon". The result
// (a data URL, or null when the install or the entry is unavailable) is kept in memory for this session only.
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

const HERO_ID = /^npc_dota_hero_[a-z0-9_]{1,40}$/;
const cache = new Map<string, string | null>();

/** The id the host accepts, or null when the unit name is not an internal hero name. */
export function heroMapIconId(unitname: string | null | undefined): string | null {
  return typeof unitname === "string" && HERO_ID.test(unitname) ? unitname : null;
}

/** The icon as a data URL, or null while loading and when it cannot be read (callers then show the portrait). */
export function useHeroMapIcon(unitname: string): string | null {
  const id = heroMapIconId(unitname);
  const [src, setSrc] = useState<string | null>(id ? cache.get(id) ?? null : null);
  useEffect(() => {
    if (!id) { setSrc(null); return; }
    if (cache.has(id)) { setSrc(cache.get(id) ?? null); return; }
    let stopped = false;
    invoke<{ mime: string; base64: string } | null>("timer_icon", { kind: "hero_icon", id }).then(icon => {
      const url = icon ? `data:${icon.mime};base64,${icon.base64}` : null;
      cache.set(id, url);
      if (!stopped) setSrc(url);
    }).catch(() => { cache.set(id, null); });
    return () => { stopped = true; };
  }, [id]);
  return src;
}
