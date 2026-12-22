// Maps the status text that measure.submit_health_* returns to an HTTP answer. Pure, so it is tested without Deno.
// Caps count per UTC day, so a refused request is told when the day ends. A delete is never refused for a cap.
export type Answer = { status: number; body: Record<string, unknown>; headers: Record<string, string> };

export function secondsToNextUtcDay(nowMs: number): number {
  const d = new Date(nowMs);
  const next = Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate() + 1);
  return Math.max(1, Math.ceil((next - nowMs) / 1000));
}

export function answerFor(outcome: unknown, nowMs: number): Answer {
  switch (outcome) {
    case "ok":
      return { status: 200, body: { ok: true }, headers: {} };
    case "consent_missing":
      return { status: 409, body: { error: "consent_missing" }, headers: {} };
    case "cap_installation":
    case "cap_global":
      return {
        status: 429,
        body: { error: outcome },
        headers: { "Retry-After": String(secondsToNextUtcDay(nowMs)) },
      };
    default:
      // Anything unknown is treated as unavailable: the client retries later with back-off.
      return { status: 503, body: { error: "unavailable" }, headers: {} };
  }
}
