import { createContext, useContext, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type ImageResponse = { mime: string; base64: string };

/**
 * Where portraits come from: the game dataset's image bundle (Tauri resources) for `datasetBuild`, and the
 * installed game only when it is newer than the dataset (`installedNewer`). `resolveId` maps a rules id
 * (e.g. "kobold") to the dataset unit id.
 */
export interface PortraitSources {
  /** Changes when the downloaded set may have changed, so a placeholder is looked up again (UPDATE-007). */
  stamp: string;
  datasetBuild: number | null;
  installedNewer: boolean;
  resolveId: (unitId: string) => string | null;
}

export const PortraitSourcesContext = createContext<PortraitSources>({ stamp: "none", datasetBuild: null, installedNewer: false, resolveId: () => null });

const portraitCache = new Map<string, string | null>();
const portraitRequests = new Map<string, Promise<string | null>>();

function toSrc(response: ImageResponse | null | undefined): string | null {
  return response?.base64 ? `data:${response.mime};base64,${response.base64}` : null;
}

async function loadPortrait(unitId: string, sources: PortraitSources): Promise<string | null> {
  const datasetId = sources.resolveId(unitId);
  if (sources.datasetBuild !== null && datasetId) {
    const fromDataset = await invoke<ImageResponse | null>("gamedata_image", { build: sources.datasetBuild, unit_id: datasetId })
      .then(toSrc).catch(() => null);
    if (fromDataset) return fromDataset;
  }
  if (sources.installedNewer) {
    return invoke<ImageResponse | null>("creep_portrait", { unit_id: datasetId ?? unitId }).then(toSrc).catch(() => null);
  }
  return null;
}

function requestPortrait(key: string, unitId: string, sources: PortraitSources): Promise<string | null> {
  const existing = portraitRequests.get(key);
  if (existing) return existing;
  const request = loadPortrait(unitId, sources).then(src => {
    portraitCache.set(key, src);
    return src;
  });
  portraitRequests.set(key, request);
  return request;
}

export function useCreepPortrait(unitId: string, enabled: boolean): string | null {
  const sources = useContext(PortraitSourcesContext);
  const key = `${sources.stamp}:${sources.datasetBuild ?? "-"}:${sources.installedNewer ? 1 : 0}:${unitId}`;
  const [src, setSrc] = useState<string | null>(() => enabled ? portraitCache.get(key) ?? null : null);
  useEffect(() => {
    if (!enabled || !unitId) {
      setSrc(null);
      return;
    }
    if (portraitCache.has(key)) {
      setSrc(portraitCache.get(key) ?? null);
      return;
    }
    let active = true;
    void requestPortrait(key, unitId, sources).then(value => { if (active) setSrc(value); });
    return () => { active = false; };
  }, [enabled, key, unitId, sources]);
  return src;
}
