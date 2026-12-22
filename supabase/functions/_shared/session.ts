// How a Supabase session was signed in. Call only with a token that auth.getUser has already verified.

/**
 * Seconds since the epoch of the session's Google (OAuth) sign-in, or null when the session is not a
 * Google one. A session that used a password is never a Google session, whatever identities the user
 * has linked. Google is the only OAuth provider of this project.
 */
export function googleSignInTime(token: string): number | null {
  try {
    const part = token.split(".")[1] ?? "";
    const b64 = part.replace(/-/g, "+").replace(/_/g, "/");
    const claims = JSON.parse(atob(b64 + "=".repeat((4 - (b64.length % 4)) % 4)));
    const amr: unknown = claims?.amr;
    if (!Array.isArray(amr) || amr.some((e) => e?.method === "password")) return null;
    const times = amr.filter((e) => e?.method === "oauth" && typeof e.timestamp === "number").map((e) => e.timestamp);
    return times.length ? Math.max(...times) : null;
  } catch {
    return null;
  }
}
