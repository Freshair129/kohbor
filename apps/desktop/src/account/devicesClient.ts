// IPC for the account's device list. The host owns what is sent; the renderer only reads and flips the switch.
import { invoke, isTauri } from "@tauri-apps/api/core";

export interface DeviceRow {
  isCurrent: boolean;
  label: string | null;
  platform: string | null;
  appVersion: string | null;
  signedInAt: string | null;
  lastSeen: string | null;
  online: boolean;
  ip: string | null;
  country: string | null;
}

/** `devices` null means the list could not be read. */
export interface DevicesView { share: boolean; devices: DeviceRow[] | null }

export interface DevicesClient {
  list(): Promise<DevicesView>;
  setShare(share: boolean): Promise<DevicesView>;
}

function host<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) return Promise.reject("CAPABILITY_UNAVAILABLE");
  return invoke<T>(command, args);
}

export const devicesClient: DevicesClient = {
  list: () => host<DevicesView>("devices_list"),
  setShare: (share) => host<DevicesView>("devices_share_set", { share }),
};
