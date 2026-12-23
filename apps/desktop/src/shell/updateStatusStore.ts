import { parseReleasePageReply, parseUpdateReply, type ReleasePageReply, type UpdateReply } from "./updateModel";
import { logUiState } from "../logs/frontend";

export type UpdateCommand =
  | "update_status"
  | "update_check"
  | "update_download"
  | "update_install"
  | "update_open_release_page";
export type UpdateInvoke = (command: UpdateCommand, args?: Record<string, unknown>) => Promise<unknown>;

export interface UpdateStatusSnapshot {
  reply: UpdateReply | null;
  error: boolean;
  pending: UpdateCommand | null;
  /** Result of the last "open the release page" fallback action. */
  page?: ReleasePageReply | null;
  /** Check when the app opens: on unless the player switched it off (owner, 2026-12-24). */
  automaticChecksEnabled?: boolean;
  setAutomaticChecksEnabled?: (enabled: boolean) => Promise<void>;
  /** Separate user action from installation; the host keeps download and install as separate stages. */
  download?: () => Promise<void>;
}

const AUTO_CHECK_INTERVAL_MS = 24 * 60 * 60 * 1_000;
const AUTO_CHECK_LAST_AT_KEY = "kohbor.update.last-automatic-check-at";
const AUTO_CHECK_KEY = "kohbor.update.automatic-check";
/** Set while the last automatic check found a newer version, so the next start asks again. */
const AUTO_CHECK_FOUND_KEY = "kohbor.update.found";

export interface UpdateStoreOptions {
  storage?: Pick<Storage, "getItem" | "setItem" | "removeItem">;
  now?: () => number;
}

function windowStorage(): UpdateStoreOptions["storage"] {
  try { return typeof window === "undefined" ? undefined : window.localStorage; } catch { return undefined; }
}

export function createUpdateStatusStore(invoke: UpdateInvoke, options: UpdateStoreOptions = {}) {
  const storage = options.storage ?? windowStorage();
  const clock = options.now ?? Date.now;
  // Local storage can be unavailable; the values then last for this run only.
  const memory = new Map<string, string>();
  const read = (key: string): string | null => {
    try { return storage?.getItem(key) ?? memory.get(key) ?? null; } catch { return memory.get(key) ?? null; }
  };
  const write = (key: string, value: string | null): void => {
    if (value === null) memory.delete(key); else memory.set(key, value);
    try { if (value === null) storage?.removeItem(key); else storage?.setItem(key, value); } catch { /* kept in memory */ }
  };
  let autoCheckAttempted = false;
  let snapshot: UpdateStatusSnapshot = {
    reply: null,
    error: false,
    pending: null,
    automaticChecksEnabled: read(AUTO_CHECK_KEY) !== "off",
  };
  let mounted = false;
  let statusPoll: number | null = null;
  const listeners = new Set<() => void>();

  const publish = (next: UpdateStatusSnapshot) => {
    snapshot = next;
    for (const listener of listeners) listener();
  };

  const request = async (command: UpdateCommand, args?: Record<string, unknown>): Promise<void> => {
    if (snapshot.pending !== null) return;
    publish({ ...snapshot, pending: command, error: false });
    const statusPoll = command === "update_status" ? null : setInterval(() => {
      void invoke("update_status").then(parseUpdateReply).then((reply) => {
        if (reply !== null) publish({ ...snapshot, reply });
      }).catch(() => { logUiState("command_failed", { surface: "update", action: "status_poll" }); });
    }, 300);
    try {
      const reply = parseUpdateReply(await invoke(command, args));
      // Keep the actions and the automatic-check toggle: the UI reads them from the snapshot.
      publish({ ...snapshot, reply, page: null, error: false, pending: null });
    } catch {
      // Keep the last parsed host state and expose only a short localized error line.
      publish({ ...snapshot, error: true, pending: null });
    } finally {
      if (statusPoll !== null) clearInterval(statusPoll);
    }
  };

  const automaticCheck = async (): Promise<void> => {
    if (!snapshot.automaticChecksEnabled || snapshot.pending !== null || autoCheckAttempted) return;
    if (snapshot.reply === null || snapshot.reply.state === "not_configured") return;
    if (snapshot.reply.match_active || snapshot.reply.reason === "MATCH_ACTIVE") return;
    const now = clock();
    const lastCheck = Number(read(AUTO_CHECK_LAST_AT_KEY) ?? Number.NaN);
    // Once a day, except while an update is waiting: the host forgets it when the app closes.
    if (read(AUTO_CHECK_FOUND_KEY) === null && now - lastCheck < AUTO_CHECK_INTERVAL_MS) return;

    autoCheckAttempted = true;
    write(AUTO_CHECK_LAST_AT_KEY, String(now));
    // The automatic path only checks. It never invokes download or install.
    await request("update_check");
    const state = snapshot.reply?.state;
    if (state === "available") write(AUTO_CHECK_FOUND_KEY, "1");
    else if (state === "up_to_date") write(AUTO_CHECK_FOUND_KEY, null);
  };

  const setAutomaticChecksEnabled = async (enabled: boolean): Promise<void> => {
    write(AUTO_CHECK_KEY, enabled ? null : "off");
    publish({ ...snapshot, automaticChecksEnabled: enabled });
    await automaticCheck();
  };

  const refreshStatus = async (): Promise<void> => {
    if (snapshot.pending !== null) return;
    try {
      const reply = parseUpdateReply(await invoke("update_status"));
      if (reply !== null) publish({ ...snapshot, reply, error: false });
    } catch {
      logUiState("command_failed", { surface: "update", action: "status_refresh" });
      // Status polling is only for match-state freshness; keep the last readable state on failure.
    }
  };

  const download = async (): Promise<void> => {
    if (snapshot.pending !== null || snapshot.reply?.state !== "available"
      || snapshot.reply.match_active || snapshot.reply.reason === "MATCH_ACTIVE") return;
    await request("update_download");
  };

  snapshot = { ...snapshot, setAutomaticChecksEnabled, download };

  return {
    getSnapshot: () => snapshot,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    mount: async () => {
      if (mounted) return;
      mounted = true;
      await request("update_status");
      if (mounted) await automaticCheck();
      if (mounted && typeof window !== "undefined" && statusPoll === null) {
        statusPoll = window.setInterval(() => {
          const state = snapshot.reply?.state;
          if (snapshot.reply?.match_active || state === "checking" || state === "downloading" || state === "installing") {
            void refreshStatus();
          }
        }, 1_000);
      }
    },
    unmount: () => {
      mounted = false;
      if (statusPoll !== null && typeof window !== "undefined") {
        window.clearInterval(statusPoll);
        statusPoll = null;
      }
    },
    /** Opens the GitHub latest-release page in the default browser; never downloads or installs. */
    openReleasePage: async (): Promise<void> => {
      if (snapshot.pending !== null || snapshot.reply?.match_active || snapshot.reply?.reason === "MATCH_ACTIVE") return;
      publish({ ...snapshot, pending: "update_open_release_page", error: false });
      try {
        const page = parseReleasePageReply(await invoke("update_open_release_page"));
        publish({ ...snapshot, page, error: page === null, pending: null });
      } catch {
        publish({ ...snapshot, error: true, pending: null });
      }
    },
    check: async () => {
      if (snapshot.pending !== null || snapshot.reply?.match_active || snapshot.reply?.reason === "MATCH_ACTIVE") return;
      await request("update_check");
    },
    install: async () => {
      if (snapshot.pending !== null || snapshot.reply?.state !== "ready" || snapshot.reply.match_active
        || snapshot.reply.reason === "MATCH_ACTIVE") return;
      await request("update_install", { confirm: true });
    },
    download,
    setAutomaticChecksEnabled,
  };
}

export type UpdateStatusStore = ReturnType<typeof createUpdateStatusStore>;
