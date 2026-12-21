// IPC for the game-data delivery of UPDATE-006 / UPDATE-007. The renderer never supplies a URL,
// host, path or file name: the host decides every request. These calls read its state, ask for one
// more round and set the Settings switch.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { parseDeliveryView, type DeliveryView } from "./deliveryModel.mjs";

function host<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) return Promise.reject("CAPABILITY_UNAVAILABLE");
  return invoke<T>(command, args);
}

export interface DeliveryPrefs {
  enabled: boolean;
  disclosureSeen: boolean;
}

export interface DeliveryClient {
  /** The host's view, or null when it is missing or not the documented shape. */
  get(): Promise<DeliveryView | null>;
  /** Asks for one more round. Resolves to whether the host started one. */
  refresh(): Promise<boolean>;
  /** Sets one or both flags; the host persists them. */
  setPrefs(patch: { enabled?: boolean; disclosure_seen?: boolean }): Promise<DeliveryPrefs>;
}

export const deliveryClient: DeliveryClient = {
  get: () => host<unknown>("gamedata_delivery_get").then(parseDeliveryView),
  refresh: () => host<{ started?: unknown }>("gamedata_delivery_refresh").then((result) => result?.started === true),
  setPrefs: (patch) =>
    host<{ enabled?: unknown; disclosure_seen?: unknown }>("gamedata_delivery_prefs_set", { patch }).then((prefs) => {
      if (typeof prefs?.enabled !== "boolean" || typeof prefs?.disclosure_seen !== "boolean") {
        return Promise.reject("SOURCE_INVALID");
      }
      return { enabled: prefs.enabled, disclosureSeen: prefs.disclosure_seen };
    }),
};
