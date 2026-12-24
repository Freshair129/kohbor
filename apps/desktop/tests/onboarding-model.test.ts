import assert from "node:assert/strict";
import test from "node:test";
import { parseGsiSetupFacts, readGsiSetupFacts, type GsiSetupFacts } from "../src/onboarding/gsiFacts.ts";
import {
  gsiNeverSetUp,
  lockConfirmed,
  lockPending,
  newRun,
  onboardingView,
  reduceRun,
  type OnboardingInput,
  type OnboardingRun,
  type OnboardingView,
  type RunEvent,
} from "../src/onboarding/onboardingModel.ts";
import { NEW_ONBOARDING, type OnboardingState } from "../src/onboarding/onboardingStorage.ts";

const status = (state = "not_configured", reason = "SOURCE_UNAVAILABLE", phase = "none") =>
  ({ intake: { state, reason }, session: { phase } }) as never;

const facts = (over: Partial<GsiSetupFacts> = {}): GsiSetupFacts => ({
  schema_version: "1.0.0",
  game_lookup: "found",
  config_file: "not_recorded",
  dota_start: "closed",
  first_data: false,
  auth_rejected_age_ms: null,
  ...over,
});
const installed = (over: Partial<GsiSetupFacts> = {}) => facts({ config_file: "match", ...over });
const stored = (over: Partial<OnboardingState> = {}): OnboardingState => ({ ...NEW_ONBOARDING, ...over });
const started = stored({ started: true });

const input = (over: Partial<OnboardingInput> = {}): OnboardingInput => ({
  status: status(),
  hostLost: false,
  facts: facts(),
  stored: NEW_ONBOARDING,
  run: newRun(null),
  otherModalOpen: false,
  ...over,
});
const apply = (run: OnboardingRun, ...events: RunEvent[]) => events.reduce(reduceRun, run);
const shown = (...events: RunEvent[]) => apply(newRun(null), { type: "lock_shown" }, ...events);
const failedRun = (code: string, run = shown()) =>
  apply(run, { type: "install_pressed" }, { type: "install_returned", code });

const lockScreen = (view: OnboardingView) => (view.kind === "lock" ? view.screen : view.kind);
const list = (view: OnboardingView) => (view.kind === "checklist" ? [view.step, view.screen] : [view.kind]);
const after = (dota_start: GsiSetupFacts["dota_start"], over: Partial<GsiSetupFacts> = {}) =>
  list(onboardingView(input({ status: status("listening"), stored: started, facts: installed({ dota_start, ...over }) })));

test("nothing before the first status", () => {
  assert.deepEqual(onboardingView(input({ status: null, stored: started, hostLost: true })), { kind: "none" });
});

test("a lost host never locks, and shows the checklist only to a player who started", () => {
  assert.deepEqual(onboardingView(input({ hostLost: true })), { kind: "none" });
  assert.deepEqual(list(onboardingView(input({ hostLost: true, stored: started, run: shown() }))), ["unknown", "hostlost"]);
  // The lock returns once the host answers again.
  assert.equal(lockScreen(onboardingView(input({ run: shown() }))), "welcome");
});

test("no surface in a match phase, locked or not", () => {
  for (const phase of ["draft", "pregame", "live", "post_game"]) {
    for (const run of [newRun(null), shown(), failedRun("GSI_PORT_UNAVAILABLE")]) {
      const view = onboardingView(input({ status: status("not_configured", "SOURCE_UNAVAILABLE", phase), stored: started, run }));
      assert.deepEqual(view, { kind: "none" }, phase);
    }
  }
  const unsupported = input({ status: status("not_configured", "SOURCE_UNAVAILABLE", "unsupported") });
  assert.equal(onboardingView(unsupported).kind, "lock");
});

test("the lock needs a GSI that was never set up", () => {
  assert.equal(gsiNeverSetUp(status(), null), true);
  assert.equal(gsiNeverSetUp(status("unavailable", "GSI_CONFIG_WRITE_FAILED"), facts()), true);
  assert.equal(gsiNeverSetUp(status("unavailable", "GSI_CONFIG_WRITE_FAILED"), null), false, "unknown is not never");
  assert.equal(gsiNeverSetUp(status("unavailable", "GSI_PORT_UNAVAILABLE"), installed()), false);
  assert.equal(gsiNeverSetUp(status("unavailable", "GSI_PORT_UNAVAILABLE"), facts({ config_file: "unknown" })), false);
  assert.equal(gsiNeverSetUp(status("unavailable", "GSI_SECRET_UNAVAILABLE"), facts()), false);
  for (const state of ["starting", "listening", "receiving", "stale"]) {
    assert.equal(gsiNeverSetUp(status(state), facts()), false, state);
  }
});

test("stored state at the start of the run decides the first lock screen", () => {
  const first = (atStart: OnboardingRun["atStart"]) => lockScreen(onboardingView(input({ run: newRun(atStart) })));
  assert.equal(first(null), "welcome");
  assert.equal(first(stored({ legacy: true })), "welcome");
  assert.equal(first(started), "resume");
  assert.equal(first(stored({ started: true, leave: "later" })), "resume");
  assert.equal(first(stored({ started: true, legacy: true, leave: "later" })), "resume");
  assert.equal(first(stored({ started: true, done: true })), "welcome", "a finished setup was not interrupted");
  assert.equal(first(stored({ started: true, leave: "no_dota" })), "none");
  assert.equal(first(stored({ started: true, legacy: true })), "none", "seen once: checklist only");
  const legacy = stored({ started: true, legacy: true });
  assert.deepEqual(list(onboardingView(input({ stored: legacy, run: newRun(legacy) }))), [1, "install"]);
});

test("writing `started` when the lock shows does not change or close it", () => {
  const legacy = stored({ legacy: true });
  const run = apply(newRun(legacy), { type: "lock_shown" });
  assert.equal(lockScreen(onboardingView(input({ run, stored: { ...legacy, started: true } }))), "welcome");
});

test("unreadable storage guides without locking", () => {
  const view = onboardingView(input({ run: newRun("unreadable") }));
  assert.deepEqual(list(view), [1, "install"]);
  const existing = input({ status: status("listening"), facts: installed(), run: newRun("unreadable") });
  assert.deepEqual(onboardingView(existing), { kind: "none" });
});

test("the lock waits for another modal before it first appears, not after", () => {
  assert.deepEqual(onboardingView(input({ otherModalOpen: true })), { kind: "none" });
  assert.equal(lockScreen(onboardingView(input({ otherModalOpen: true, run: shown() }))), "welcome");
});

test("install: busy until the status confirms, then the checklist the facts give", () => {
  const running = shown({ type: "install_pressed" });
  assert.equal(lockScreen(onboardingView(input({ run: running }))), "busy");
  // The listener binds before the command returns; the attempt is still running.
  assert.equal(lockScreen(onboardingView(input({ status: status("listening"), run: running }))), "busy");
  const succeeded = apply(running, { type: "install_returned", code: null });
  assert.equal(lockScreen(onboardingView(input({ run: succeeded }))), "busy", "stale status is not a failure");
  const confirmed = input({ status: status("listening"), run: succeeded, stored: started, facts: installed() });
  assert.deepEqual(list(onboardingView(confirmed)), [2, "closed"]);
});

test("each install failure has its screen and none is success", () => {
  const screen = (code: string, over: Partial<GsiSetupFacts> = {}) =>
    lockScreen(onboardingView(input({
      status: status("unavailable", code),
      facts: facts(over),
      run: failedRun(code),
    })));
  assert.equal(screen("GSI_GAME_NOT_FOUND", { game_lookup: "steam_missing" }), "nosteam");
  assert.equal(screen("GSI_GAME_NOT_FOUND", { game_lookup: "multiple" }), "multiple");
  assert.equal(screen("GSI_GAME_NOT_FOUND", { game_lookup: "not_found" }), "notfound");
  assert.equal(screen("GSI_GAME_NOT_FOUND", { game_lookup: "found" }), "notfound");
  assert.equal(screen("GSI_CONFIG_WRITE_FAILED"), "write");
  assert.equal(screen("GSI_PORT_UNAVAILABLE"), "port");
  assert.equal(screen("GSI_PORT_EXHAUSTED"), "port");
  assert.equal(screen("GSI_SECRET_UNAVAILABLE"), "secret");
  assert.equal(screen("GSI_CONFIG_CONFLICT"), "conflict");
  assert.equal(lockScreen(onboardingView(input({ facts: null, run: failedRun("GSI_GAME_NOT_FOUND") }))), "notfound");

  const unknown = onboardingView(input({ run: failedRun("something else") }));
  assert.deepEqual(unknown, { kind: "lock", screen: "write", failure: "something else" });
});

test("a port failure keeps its screen although the file was recorded", () => {
  const view = onboardingView(input({
    status: status("unavailable", "GSI_PORT_UNAVAILABLE"),
    facts: installed(),
    stored: started,
    run: failedRun("GSI_PORT_UNAVAILABLE"),
  }));
  assert.equal(lockScreen(view), "port");
  // The next start: the file is recorded, so there is no lock and the checklist continues.
  const next = onboardingView(input({
    status: status("unavailable", "GSI_PORT_UNAVAILABLE"),
    facts: installed(),
    stored: started,
    run: newRun(started),
  }));
  assert.deepEqual(list(next), [1, "install"]);
  assert.equal(next.kind === "checklist" && next.failure, "GSI_PORT_UNAVAILABLE");
});

test("a cancelled install changes nothing", () => {
  assert.equal(lockScreen(onboardingView(input({ run: failedRun("CANCELLED") }))), "welcome");
});

test("replace after a conflict tries again", () => {
  const again = apply(failedRun("GSI_CONFIG_CONFLICT"), { type: "install_pressed" });
  assert.equal(lockScreen(onboardingView(input({ run: again }))), "busy");
});

test("leave, Esc and back; nothing while busy", () => {
  const view = (run: OnboardingRun) => lockScreen(onboardingView(input({ run })));
  assert.equal(view(shown({ type: "leave_pressed" })), "escape");
  assert.equal(view(shown({ type: "escape_key" })), "escape");
  assert.equal(view(shown({ type: "escape_key" }, { type: "escape_key" })), "welcome");
  assert.equal(view(shown({ type: "leave_pressed" }, { type: "back_pressed" })), "welcome");
  assert.equal(view(apply(failedRun("GSI_PORT_UNAVAILABLE"), { type: "escape_key" }, { type: "back_pressed" })), "port");
  const running = shown({ type: "install_pressed" });
  assert.equal(apply(running, { type: "escape_key" }, { type: "leave_pressed" }), running);
  assert.equal(apply(running, { type: "install_pressed" }), running, "one attempt at a time");
});

test("leaving ends the lock for this run", () => {
  for (const leave of ["later", "no_dota"] as const) {
    const run = shown({ type: "leave_pressed" }, { type: "left" });
    assert.deepEqual(onboardingView(input({ run, stored: stored({ started: true, leave }) })), { kind: "none" }, leave);
  }
});

test("step 2 follows when Dota 2 was started", () => {
  assert.deepEqual(after("closed"), [2, "closed"]);
  assert.deepEqual(after("before_config"), [2, "running"]);
  assert.deepEqual(after("unknown"), [2, "unknownDota"]);
  assert.deepEqual(after("after_config"), [3, "waiting"]);
});

test("step 3: no data, rejected token, received", () => {
  assert.deepEqual(after("after_config", { auth_rejected_age_ms: 60_000 }), [3, "rejected"]);
  assert.deepEqual(after("after_config", { auth_rejected_age_ms: 60_001 }), [3, "waiting"]);
  const nodata = input({
    status: status("listening"),
    stored: started,
    facts: installed({ dota_start: "after_config" }),
    run: apply(newRun(null), { type: "no_data_pressed" }),
  });
  assert.deepEqual(list(onboardingView(nodata)), [3, "nodata"]);
  assert.deepEqual(
    list(onboardingView({ ...nodata, facts: installed({ dota_start: "after_config", auth_rejected_age_ms: 5 }) })),
    [3, "rejected"],
  );
  assert.deepEqual(after("closed", { first_data: true }), ["done", "received"]);
  assert.deepEqual(after("unknown", { first_data: true }), ["done", "received"], "all steps complete together");
});

test("first data does not finish setup unless the owned file matches", () => {
  const view = input({ status: status("listening"), stored: started, facts: facts({ config_file: "changed", first_data: true }) });
  assert.deepEqual(list(onboardingView(view)), [1, "conflict"]);
});

test("unknown facts complete no step", () => {
  const listening = input({ status: status("listening"), stored: started, facts: null });
  assert.deepEqual(list(onboardingView(listening)), ["unknown", "unknown"]);
  // Before the lock is allowed, "not configured" alone is enough to name step 1.
  const seen = { ...listening, run: newRun(stored({ started: true, legacy: true })) };
  assert.deepEqual(list(onboardingView({ ...seen, status: status() })), [1, "install"]);
  assert.deepEqual(list(onboardingView({ ...listening, facts: facts({ config_file: "unknown" }) })), ["unknown", "unknown"]);
  assert.deepEqual(list(onboardingView({ ...listening, status: status("starting"), facts: installed() })), ["unknown", "unknown"]);
});

test("a missing owned file opens step 1 for a player who never started the tutorial", () => {
  const view = onboardingView(input({ status: status("listening"), facts: facts({ config_file: "absent" }), run: newRun(null) }));
  assert.deepEqual(list(view), [1, "install"]);
});

test("existing players see nothing until they ask", () => {
  for (const config_file of ["match", "changed", "unknown"] as const) {
    const view = input({ status: status("listening"), facts: facts({ config_file }) });
    assert.deepEqual(onboardingView(view), { kind: "none" }, config_file);
  }
  const replay = input({ status: status("listening"), facts: installed(), run: apply(newRun(null), { type: "replay" }) });
  assert.deepEqual(list(onboardingView(replay)), [2, "closed"]);
});

test("done, leave and hide", () => {
  const view = (over: Partial<OnboardingState>) =>
    onboardingView(input({ status: status("listening"), facts: installed({ first_data: true }), stored: stored(over) }));
  assert.deepEqual(list(view({ started: true })), ["done", "received"], "shown again until Done is pressed");
  assert.deepEqual(view({ started: true, done: true }), { kind: "none" });
  assert.deepEqual(view({ started: true, leave: "later" }), { kind: "none" });
  const hidden = view({ started: true, hidden: true });
  assert.equal(hidden.kind === "checklist" && hidden.hidden, true);
});

test("a checklist install reports busy and its failure", () => {
  const base = { status: status("listening"), stored: started, facts: installed({ dota_start: "after_config", auth_rejected_age_ms: 1 }) };
  const running = onboardingView(input({ ...base, run: apply(newRun(null), { type: "install_pressed" }) }));
  assert.equal(running.kind === "checklist" && running.busy, true);
  const failed = onboardingView(input({ ...base, run: failedRun("GSI_CONFIG_WRITE_FAILED", newRun(null)) }));
  assert.equal(failed.kind === "checklist" && failed.failure, "GSI_CONFIG_WRITE_FAILED");
  const conflict = onboardingView(input({
    status: status("unavailable", "GSI_CONFIG_CONFLICT"),
    stored: started,
    facts: facts(),
    run: newRun(started),
    otherModalOpen: true,
  }));
  assert.deepEqual(list(conflict), [1, "conflict"]);
});

test("only the exact facts shape is read; the host test asserts the same literal", async () => {
  const wire = {
    schema_version: "1.0.0",
    game_lookup: "found",
    config_file: "match",
    dota_start: "closed",
    first_data: false,
    auth_rejected_age_ms: null,
  };
  assert.deepEqual(parseGsiSetupFacts(wire), wire);
  assert.deepEqual(await readGsiSetupFacts(async (command) => (command === "gsi_setup_facts" ? wire : null)), wire);
  for (const bad of [
    null,
    [],
    { ...wire, extra: 1 },
    { ...wire, config_file: "present" },
    { ...wire, first_data: 1 },
    { ...wire, auth_rejected_age_ms: -1 },
    { ...wire, schema_version: "2.0.0" },
  ]) {
    assert.equal(parseGsiSetupFacts(bad), null, JSON.stringify(bad));
  }
  assert.equal(await readGsiSetupFacts(async () => { throw new Error("no host"); }), null);
});

test("after the host confirms, a later listener fault does not bring the lock back", () => {
  const run = shown({ type: "install_pressed" }, { type: "install_returned", code: null });
  const ok = input({ status: status("listening"), facts: installed(), stored: started, run });
  assert.equal(lockConfirmed(ok), true);
  const ended = apply(run, { type: "confirmed" });
  const later = input({ status: status("unavailable", "GSI_PORT_UNAVAILABLE"), facts: installed(), stored: started, run: ended });
  assert.deepEqual(list(onboardingView(later)), [1, "install"]);
});

test("other offers wait while the lock is shown or only waits for a modal", () => {
  assert.equal(lockPending(input({ otherModalOpen: true })), true);
  assert.equal(lockPending(input({ status: status("listening"), facts: installed() })), false);
});

test("Done closes a checklist that was opened from Status", () => {
  assert.equal(apply(newRun(null), { type: "replay" }, { type: "replay_closed" }).replay, false);
});

test("data received once does not hide a failing intake", () => {
  const heard = { first_data: true, config_file: "match" } as const;
  const view = onboardingView(input({
    status: status("unavailable", "GSI_PORT_UNAVAILABLE"),
    facts: facts(heard),
    stored: stored({ started: true }),
  }));
  assert.deepEqual(list(view), [1, "install"]);
});
