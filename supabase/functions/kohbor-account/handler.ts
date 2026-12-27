// The website's account step: read or check the account name, set the name and password.
// Needs a Google session not older than FRESH_SECS; a password session is refused. Nothing here logs.
import { LOGIN_NAME } from "../kohbor-login/handler.ts";
import type { Answer } from "../kohbor-login/handler.ts";

export const RESERVED = new Set(["admin", "kohbor", "support"]);
export const MIN_PASSWORD = 10;
const MAX_PASSWORD = 72; // the auth server hashes at most 72 bytes
export const FRESH_SECS = 600;

export interface AccountDeps {
  currentName(userId: string): Promise<string | null>;
  /** False when the throttle refuses another availability check. */
  checkAllowed(userId: string): Promise<boolean>;
  nameTaken(name: string): Promise<boolean>;
  /** "taken" when the name is in use or this account already has a name; the caller reads the name again to tell which. */
  claimName(userId: string, name: string): Promise<"ok" | "taken">;
  setPassword(userId: string, password: string): Promise<"ok" | "weak">;
}

export interface Caller { userId: string; googleSignInAt: number | null; now: number }

const err = (status: number, error: string): Answer => ({ status, body: { error } });

export async function handleAccount(input: unknown, caller: Caller, deps: AccountDeps): Promise<Answer> {
  if (caller.googleSignInAt === null || caller.now - caller.googleSignInAt > FRESH_SECS) return err(401, "signin");
  const value = (input && typeof input === "object" ? input : {}) as Record<string, unknown>;
  const name = typeof value.login === "string" ? value.login.trim().toLowerCase() : "";

  if (value.action === "get") return { status: 200, body: { login: await deps.currentName(caller.userId) } };

  if (value.action === "check") {
    if (!LOGIN_NAME.test(name) || RESERVED.has(name)) return err(400, "bad_name");
    if (!(await deps.checkAllowed(caller.userId))) return err(429, "too_many");
    return { status: 200, body: { available: !(await deps.nameTaken(name)) } };
  }

  if (value.action === "set") {
    const password = typeof value.password === "string" ? value.password : "";
    if (password.length < MIN_PASSWORD || new TextEncoder().encode(password).length > MAX_PASSWORD) return err(400, "bad_password");
    // The name is chosen once; afterwards this is a password reset.
    let current = await deps.currentName(caller.userId);
    if (current !== null && name && name !== current) return err(409, "name_fixed");
    if (current === null) {
      if (!LOGIN_NAME.test(name) || RESERVED.has(name)) return err(400, "bad_name");
      if (!(await deps.checkAllowed(caller.userId))) return err(429, "too_many");
    }
    if ((await deps.setPassword(caller.userId, password)) === "weak") return err(400, "bad_password");
    if (current === null) {
      if ((await deps.claimName(caller.userId, name)) === "taken") {
        // An earlier request of the same person may have saved a name since the read above.
        const saved = await deps.currentName(caller.userId);
        if (saved === null) return err(409, "taken");
        if (saved !== name) return err(409, "name_fixed");
      }
      current = name;
    }
    return { status: 200, body: { login: current } };
  }

  return err(400, "bad_request");
}
