// IPC for the P-HEALTH measurement of MEASURE-001 to MEASURE-003. The renderer never supplies a URL, field,
// payload or consent text: the host owns them. These calls read its view and send one of three answers.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { parseHealthView, type HealthView } from "./healthModel.mjs";

function host<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) return Promise.reject("CAPABILITY_UNAVAILABLE");
  return invoke<T>(command, args);
}

export interface HealthClient {
  /** The host's view, or null when it is missing or not the documented shape (the switch then stays hidden). */
  get(): Promise<HealthView | null>;
  /** The player's one click on the switch. */
  grant(): Promise<HealthView | null>;
  /** Switches the purpose off; with `deleteSent` the server is asked to delete what was already sent. */
  revoke(deleteSent: boolean): Promise<HealthView | null>;
}

export const healthClient: HealthClient = {
  get: () => host<unknown>("measure_health_status").then(parseHealthView),
  grant: () => host<unknown>("measure_health_grant").then(parseHealthView),
  revoke: (deleteSent) => host<unknown>("measure_health_revoke", { delete: deleteSent }).then(parseHealthView),
};
