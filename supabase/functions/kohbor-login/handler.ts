// Kohbor account sign-in for the desktop app, in two steps. The website's sign-in page sends
// {login, password, challenge} and gets a short-lived sealed code; the app, which made the challenge, sends
// {code, verifier} and gets the session. The password never passes through the app and no token
// appears in a browser. Pure logic; index.ts supplies the database and the auth server. Nothing logs.

export const LOGIN_NAME = /^[a-z0-9_]{3,20}$/;
const MAX_PASSWORD = 128;
const BASE64_43 = /^[A-Za-z0-9_-]{43}$/;
export const CODE_SECS = 60;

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
  /** Server secret that seals the short-lived code. */
  secret: string;
  now(): number;
}

export interface ExchangeDeps {
  refresh(refreshToken: string): Promise<{ status: number; body: Record<string, any> | null }>;
  secret: string;
  now(): number;
}

export interface Answer { status: number; body: Record<string, unknown> }

const bad: Answer = { status: 401, body: { error: "bad_credentials" } };
const busy: Answer = { status: 429, body: { error: "too_many" } };
const down: Answer = { status: 503, body: { error: "unavailable" } };
const badCode: Answer = { status: 401, body: { error: "bad_code" } };

const b64 = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const unb64 = (text: string) => Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const utf8 = (text: string) => new TextEncoder().encode(text);
const sha256 = async (text: string) => new Uint8Array(await crypto.subtle.digest("SHA-256", utf8(text)));

async function codeKey(secret: string) {
  return crypto.subtle.importKey("raw", await sha256(`kohbor-login-code:${secret}`), "AES-GCM", false, ["encrypt", "decrypt"]);
}

/** Encrypted and authenticated; carries the refresh token, the app's challenge and an expiry. */
export async function seal(secret: string, value: { r: string; c: string; e: number }): Promise<string> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const box = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, await codeKey(secret), utf8(JSON.stringify(value))));
  const out = new Uint8Array(iv.length + box.length);
  out.set(iv);
  out.set(box, iv.length);
  return b64(out);
}

async function open(secret: string, code: string): Promise<{ r: string; c: string; e: number } | null> {
  try {
    const bytes = unb64(code);
    const plain = await crypto.subtle.decrypt({ name: "AES-GCM", iv: bytes.subarray(0, 12) }, await codeKey(secret), bytes.subarray(12));
    return JSON.parse(new TextDecoder().decode(plain));
  } catch {
    return null;
  }
}

function session(body: Record<string, any> | null): body is Record<string, any> {
  return typeof body?.access_token === "string" && typeof body.refresh_token === "string" && typeof body.expires_in === "number";
}

/** An address that cannot exist: an unknown name costs the same auth call as a wrong password. */
const NOBODY = "nobody@unknown.kohbor.invalid";

/** IPv6 users hold a whole /64, so the limits count the network, not the single address. */
export function addressGroup(ip: string): string {
  if (!ip.includes(":") || ip.includes(".")) return ip;
  const [head, tail] = ip.toLowerCase().split("::");
  const left = head ? head.split(":") : [];
  const right = tail ? tail.split(":") : [];
  const groups = tail === undefined ? left : [...left, ...Array(Math.max(0, 8 - left.length - right.length)).fill("0"), ...right];
  return `${groups.slice(0, 4).map((g) => g.replace(/^0+(?=.)/, "")).join(":")}::/64`;
}

export async function handleLogin(input: unknown, ip: string, deps: LoginDeps): Promise<Answer> {
  const value = (input && typeof input === "object" ? input : {}) as Record<string, unknown>;
  const challenge = value.challenge;
  if (typeof value.login !== "string" || typeof value.password !== "string" || typeof challenge !== "string" || !BASE64_43.test(challenge)) {
    return { status: 400, body: { error: "bad_request" } };
  }
  const name = value.login.trim().toLowerCase();
  const password = value.password;
  if (!LOGIN_NAME.test(name) || !password || password.length > MAX_PASSWORD) return bad;

  const attempt = await deps.begin(name, addressGroup(ip));
  if (attempt === null) return busy;
  try {
    const email = await deps.findEmail(name);
    const result = await deps.grant(email ?? NOBODY, password, ip);
    if (email && result.status === 200 && session(result.body)) {
      await deps.succeeded(attempt);
      return { status: 200, body: { code: await seal(deps.secret, { r: result.body.refresh_token, c: challenge, e: deps.now() + CODE_SECS }) } };
    }
    if (result.status === 400 || result.status === 401 || result.status === 422 || (!email && result.status === 200)) return bad;
    await deps.discard(attempt);
    return result.status === 429 ? busy : down;
  } catch {
    await deps.discard(attempt).catch(() => {});
    return down;
  }
}

export async function handleExchange(input: unknown, deps: ExchangeDeps): Promise<Answer> {
  const value = (input && typeof input === "object" ? input : {}) as Record<string, unknown>;
  const { code, verifier } = value;
  if (typeof code !== "string" || typeof verifier !== "string" || code.length > 2000 || !BASE64_43.test(verifier)) return badCode;
  const sealed = await open(deps.secret, code);
  if (!sealed || sealed.e < deps.now() || sealed.c !== b64(await sha256(verifier))) return badCode;
  try {
    const result = await deps.refresh(sealed.r);
    const body = result.body;
    if (result.status !== 200 || !session(body)) return result.status === 400 || result.status === 401 ? badCode : down;
    const meta = body.user?.user_metadata ?? {};
    // Only what the app shows. The `user` object with the email is not passed on.
    return {
      status: 200,
      body: {
        access_token: body.access_token,
        refresh_token: body.refresh_token,
        expires_in: body.expires_in,
        user: { user_metadata: { full_name: meta.full_name ?? null, name: meta.name ?? null, avatar_url: meta.avatar_url ?? null, picture: meta.picture ?? null } },
      },
    };
  } catch {
    return down;
  }
}
