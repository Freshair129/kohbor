export function liveMockRequested(): boolean {
  if (!import.meta.env.DEV || typeof window === "undefined") return false;
  const params = new URLSearchParams(window.location.search);
  return params.get("mock") === "1" && params.get("live") === "1";
}

/** Explicit synthetic roster selector for the Live browser harness only. */
export function liveMockRosterSeed(): "ten" | "draft3" | null {
  if (!liveMockRequested()) return null;
  const roster = new URLSearchParams(window.location.search).get("roster");
  return roster === "10" ? "ten" : roster === "draft3" ? "draft3" : null;
}
