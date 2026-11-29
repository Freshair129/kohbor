import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type PortraitResponse = { mime: string; base64: string; width: number; height: number };
const portraitCache = new Map<string, string | null>();
const portraitRequests = new Map<string, Promise<string | null>>();

function requestPortrait(unitId: string): Promise<string | null> {
  const existing = portraitRequests.get(unitId);
  if (existing) return existing;
  const request = invoke<PortraitResponse | null>("creep_portrait", { unit_id: unitId })
    .then(response => response?.base64 ? `data:${response.mime};base64,${response.base64}` : null)
    .catch(() => null)
    .then(src => {
      portraitCache.set(unitId, src);
      return src;
    });
  portraitRequests.set(unitId, request);
  return request;
}

export function useCreepPortrait(unitId: string, enabled: boolean): string | null {
  const [src, setSrc] = useState<string | null>(() => enabled ? portraitCache.get(unitId) ?? null : null);
  useEffect(() => {
    if (!enabled) {
      setSrc(null);
      return;
    }
    if (portraitCache.has(unitId)) {
      setSrc(portraitCache.get(unitId) ?? null);
      return;
    }
    let active = true;
    void requestPortrait(unitId).then(value => { if (active) setSrc(value); });
    return () => { active = false; };
  }, [enabled, unitId]);
  return src;
}
