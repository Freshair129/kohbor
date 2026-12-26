import {
  GuestAccountPort,
  guestAccountPort,
  type AccountPort,
  type AccountSnapshot,
  type AccountView,
} from "./accountView";
import { gateFailureFromNative, gateFromNative, setGateFailure, signOutBlockedByMatch, type GateFailure } from "./gate";

export type NativeAccountStatus = {
  state: "signed_out" | "browser_handoff" | "signing_in" | "signed_in" | "service_unavailable";
  displayName: string | null;
  avatarUrl: string | null;
  liveMatchBlocksHandoff: boolean;
  /** `network`, `service`, `browser` or `storage`, only while `service_unavailable`. */
  reason?: unknown;
  /** Present only in a build with the required-sign-in flag. */
  gate?: unknown;
};

export type AccountCommandInvoker = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/** Backoff for the startup retry: 0.5 s, 1 s, 2 s, 4 s, then every 5 s until a status is read. */
const STARTUP_RETRY_MIN_MS = 500;
const STARTUP_RETRY_MAX_MS = 5_000;

const initialSnapshot: AccountSnapshot = {
  ...guestAccountPort.getState(),
  serviceOpen: true,
};

/** Native account surface; tokens and Google email never cross this renderer boundary. */
export class TauriAccountPort extends GuestAccountPort implements AccountPort {
  readonly authOnly = true;
  private snapshot: AccountSnapshot = initialSnapshot;
  private avatarUrl: string | null = null;
  private cachedView: AccountView | null = null;
  private cachedViewSnapshot: AccountSnapshot | null = null;
  private cachedViewAvatarUrl: string | null = null;
  private readonly listeners = new Set<() => void>();
  private operationRevision = 0;
  private liveMatchOverride: boolean | null = null;
  private statusRead = false;
  private startupRetries = 0;
  private startupRetryTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly invokeCommand: AccountCommandInvoker;
  private readonly isOnline: () => boolean;
  private wasOffline = false;
  /** Why the last sign-in failed. Kept over the polls until the player acts. */
  private signInFailure: GateFailure | null = null;

  constructor(
    invokeCommand: AccountCommandInvoker,
    isOnline: () => boolean = () => typeof navigator === "undefined" || navigator.onLine !== false,
  ) {
    super();
    this.invokeCommand = invokeCommand;
    this.isOnline = isOnline;
  }

  override get = (): AccountView => {
    const snapshot = this.snapshot;
    const avatarUrl = this.avatarUrl;
    if (this.cachedView && this.cachedViewSnapshot === snapshot && this.cachedViewAvatarUrl === avatarUrl) {
      return this.cachedView;
    }

    const state = snapshot.state;
    const signedIn = state === "signed_in_online";
    const canSignIn = (state === "signed_out" || state === "service_unavailable" || (state === "session_revoked" && snapshot.gate !== undefined))
      && snapshot.serviceOpen && !snapshot.liveMatch;
    const view: AccountView = {
      state: signedIn ? "online" : state === "signed_in_offline" ? "offline"
        : state === "session_revoked" ? "expired" : "guest",
      displayName: snapshot.displayName,
      avatar: avatarUrl,
      canSignIn,
      canSignOut: signedIn && !signOutBlockedByMatch(snapshot),
      friendsAvailable: false,
    };
    this.cachedView = view;
    this.cachedViewSnapshot = snapshot;
    this.cachedViewAvatarUrl = avatarUrl;
    return view;
  };

  override getState = (): AccountSnapshot => this.snapshot;

  override subscribe = (cb: () => void): (() => void) => {
    this.listeners.add(cb);
    return () => this.listeners.delete(cb);
  };

  async refreshStatus(): Promise<void> {
    // The native side waits longer after each failure; a network that came back ends the wait.
    const online = this.isOnline();
    const cameBack = online && this.wasOffline;
    this.wasOffline = !online;
    await this.readStatus(cameBack);
  }

  private async readStatus(retry: boolean): Promise<void> {
    const revision = this.operationRevision;
    try {
      const status = await (retry
        ? this.invokeCommand<NativeAccountStatus>("account_status", { retry })
        : this.invokeCommand<NativeAccountStatus>("account_status"));
      this.statusRead = true;
      if (revision === this.operationRevision) this.applyStatus(status);
    } catch {
      if (revision === this.operationRevision) this.markUnavailable();
      this.retryUntilFirstStatus();
    }
  }

  /**
   * The control window can run its first `account_status` before the native side has finished
   * setup, and that call fails. Without a status the shell cannot know a sign-in gate exists, so it
   * would show the shell for good (the gate view only polls once it has seen a gate). Keep asking
   * until one status has been read; after that the gate view's own poll takes over. Found in the
   * first native run of the gate build, 2026-12-22.
   */
  private retryUntilFirstStatus(): void {
    if (this.statusRead || this.startupRetryTimer !== null) return;
    const delay = Math.min(STARTUP_RETRY_MIN_MS * 2 ** this.startupRetries, STARTUP_RETRY_MAX_MS);
    this.startupRetries += 1;
    const timer = setTimeout(() => {
      this.startupRetryTimer = null;
      void this.refreshStatus();
    }, delay);
    // A pending retry must never keep a test process (or a closing window) alive.
    (timer as { unref?: () => void }).unref?.();
    this.startupRetryTimer = timer;
  }

  setLiveMatch(liveMatch: boolean): void {
    this.liveMatchOverride = liveMatch;
    if (this.snapshot.gate) return;
    if (this.snapshot.liveMatch === liveMatch) return;
    this.update({ ...this.snapshot, liveMatch });
  }

  override async signIn(): Promise<void> {
    const state = this.snapshot.state;
    const revokedWithGate = state === "session_revoked" && this.snapshot.gate !== undefined;
    if (this.snapshot.liveMatch || (state !== "signed_out" && state !== "service_unavailable" && !revokedWithGate)) return;
    const revision = ++this.operationRevision;
    this.avatarUrl = null;
    this.signInFailure = null;
    this.update({
      ...this.snapshot,
      state: "browser_handoff",
      handoffDeadline: Date.now() + 5 * 60_000,
      handoffPurpose: "sign_in",
      notice: null,
      requestFailed: false,
    });
    try {
      const status = await this.invokeCommand<NativeAccountStatus>("account_sign_in");
      if (revision !== this.operationRevision) return;
      if (status.state === "service_unavailable") this.signInFailure = gateFailureFromNative(status.reason, this.isOnline());
      this.applyStatus(status);
    } catch {
      if (revision === this.operationRevision) this.markUnavailable();
    }
  }

  setLoginWindow(compact: boolean): void {
    // A window that could not be reshaped still shows the sign-in screen.
    void this.invokeCommand<void>("account_window", { compact }).catch(() => {});
  }

  closeWindow(): void {
    void this.invokeCommand<void>("account_window_close").catch(() => {});
  }

  dragWindow(): void {
    void this.invokeCommand<void>("account_window_drag").catch(() => {});
  }

  override async cancelHandoff(): Promise<void> {
    if (this.snapshot.state !== "browser_handoff" && this.snapshot.state !== "signing_in") return;
    const revision = ++this.operationRevision;
    try {
      await this.invokeCommand<void>("account_cancel_sign_in");
      if (revision === this.operationRevision) {
        this.update({
          ...this.snapshot,
          state: "signed_out",
          handoffDeadline: null,
          notice: "cancelled",
          requestFailed: false,
        });
      }
    } catch {
      if (revision === this.operationRevision) this.markUnavailable();
      throw new Error("ACCOUNT_CANCEL_FAILED");
    }
  }

  override async signOutHere(): Promise<void> {
    const revision = ++this.operationRevision;
    try {
      await this.invokeCommand<void>("account_sign_out");
      if (revision === this.operationRevision) {
        this.avatarUrl = null;
        const gate = this.snapshot.gate;
        // With the gate on, signing out closes it at once; the next native status confirms.
        this.update({
          ...initialSnapshot,
          liveMatch: this.snapshot.liveMatch,
          ...(gate ? { gate: { ...gate, state: "sign_in_required" as const, open: false, lockPending: false, daysLeft: null, networkNeeded: true } } : {}),
        });
        if (gate) void this.refreshStatus();
      }
    } catch {
      if (revision === this.operationRevision) this.markUnavailable();
      throw new Error("ACCOUNT_SIGN_OUT_FAILED");
    }
  }

  override async retryConnection(): Promise<void> {
    this.signInFailure = null;
    await this.readStatus(true);
  }

  override async signOut(): Promise<void> {
    await this.signOutHere();
  }

  private applyStatus(status: NativeAccountStatus): void {
    const gate = gateFromNative(status.gate);
    let state: AccountSnapshot["state"] = status.state === "signed_in" ? "signed_in_online"
      : status.state === "signing_in" ? "signing_in" : status.state;
    if (gate?.state === "open_offline") state = "signed_in_offline";
    else if (gate?.state === "session_revoked" && state !== "browser_handoff" && state !== "signing_in") state = "session_revoked";
    let failure = state === "service_unavailable" ? gateFailureFromNative(status.reason, this.isOnline()) : null;
    if (gate?.state === "sign_in_required" && !gate.open && this.signInFailure !== null
      && (state === "signed_out" || state === "service_unavailable")) {
      state = "service_unavailable";
      failure = this.signInFailure;
    } else {
      this.signInFailure = null;
    }
    this.avatarUrl = status.avatarUrl;
    this.update({
      ...initialSnapshot,
      state,
      serviceOpen: true,
      // One native match definition when the gate is present; the shell's own phase push otherwise.
      liveMatch: gate ? gate.matchActive : (this.liveMatchOverride ?? status.liveMatchBlocksHandoff),
      displayName: status.displayName,
      handoffDeadline: state === "browser_handoff" ? Date.now() + 5 * 60_000 : null,
      requestFailed: state === "service_unavailable",
      ...(failure ? { failure } : {}),
      ...(gate ? { gate } : {}),
    });
  }

  private markUnavailable(): void {
    this.update({
      ...this.snapshot,
      state: "service_unavailable",
      handoffDeadline: null,
      requestFailed: true,
      failure: this.isOnline() ? "other" : "offline",
    });
  }

  private update(next: AccountSnapshot): void {
    const { failure, ...rest } = next;
    const snapshot: AccountSnapshot = failure && next.state === "service_unavailable" ? { ...rest, failure } : rest;
    this.snapshot = snapshot;
    setGateFailure(snapshot.failure ?? null);
    for (const listener of this.listeners) listener();
  }
}

export function accountPortForEnvironment(
  isTauri: boolean,
  invokeCommand?: AccountCommandInvoker,
): AccountPort {
  if (!isTauri) return guestAccountPort;
  if (!invokeCommand) throw new Error("TAURI_ACCOUNT_INVOKER_REQUIRED");
  return new TauriAccountPort(invokeCommand);
}
