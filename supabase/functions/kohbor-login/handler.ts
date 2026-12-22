// Kohbor account sign-in for the desktop app: {login, password} -> a session. Pure logic; index.ts
// supplies the database and the auth server. Nothing here logs.

export const LOGIN_NAME = /^[a-z0-9_]{3,20}$/;
const MAX_PASSWORD = 128;

export interface LoginDeps {
  /** Counts the attempt; null when the throttle refuses it. */
  begin(name: string, ip: string): Promise<number | null>;
  /** Marks a counted attempt as successful. */
  succeeded(attempt: number): Promise<void>;
  /** Removes a counted attempt that was not a wrong password (the service failed). */
  discard(attempt: number): Promise<void>;
  /** The account's email, or null when no account has this name. */
  findEmail(name: string): Promise<string | null>;
  /** The auth server's password grant. */
  grant(email: string, password: string, ip: string): Promise<{ status: number; body: Record<string, any> | null }>;
}

export interface Answer { status: number; body: Record<string, unknown> }

const bad: Answer = { status: 401, body: { error: "bad_credentials" } };
const busy: Answer = { status: 429, body: { error: "too_many" } };
const down: Answer = { status: 503, body: { error: "unavailable" } };

/** An address that cannot exist: an unknown name costs the same auth call as a wrong password. */
const NOBODY = "nobody@unknown.kohbor.invalid";

export async function handleLogin(input: unknown, ip: string, deps: LoginDeps): Promise<Answer> {
  const value = (input && typeof input === "object" ? input : {}) as Record<string, unknown>;
  if (typeof value.login !== "string" || typeof value.password !== "string") return { status: 400, body: { error: "bad_request" } };
  const name = value.login.trim().toLowerCase();
  const password = value.password;
  if (!LOGIN_NAME.test(name) || !password || password.length > MAX_PASSWORD) return bad;

  const attempt = await deps.begin(name, ip);
  if (attempt === null) return busy;
  try {
    const email = await deps.findEmail(name);
    const result = await deps.grant(email ?? NOBODY, password, ip);
    const session = result.body;
    if (email && result.status === 200 && typeof session?.access_token === "string"
      && typeof session.refresh_token === "string" && typeof session.expires_in === "number") {
      await deps.succeeded(attempt);
      const meta = session.user?.user_metadata ?? {};
      // Only what the app shows. The `user` object with the email is not passed on.
      return {
        status: 200,
        body: {
          access_token: session.access_token,
          refresh_token: session.refresh_token,
          expires_in: session.expires_in,
          user: { user_metadata: { full_name: meta.full_name ?? null, name: meta.name ?? null, avatar_url: meta.avatar_url ?? null, picture: meta.picture ?? null } },
        },
      };
    }
    if (result.status === 400 || result.status === 401 || result.status === 422 || (!email && result.status === 200)) return bad;
    await deps.discard(attempt);
    return result.status === 429 ? busy : down;
  } catch {
    await deps.discard(attempt).catch(() => {});
    return down;
  }
}
