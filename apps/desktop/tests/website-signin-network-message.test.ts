import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

// Issue 428, website half: login.html and register.html say so when this network does not reach the
// account service. Synthetic: the page script runs against a stub page and a stub fetch.

type Handler = (event: unknown) => void;

function openPage(script: string, search: string, fetchStub: (url: string) => Promise<unknown>, onLine = true,
  startTimer: (run: () => void, ms: number) => unknown = setTimeout, stopTimer: (id: unknown) => void = (id) => clearTimeout(id as number)) {
  const elements = new Map<string, Record<string, unknown>>();
  const handlers = new Map<string, Handler>();
  const element = (id: string) => {
    if (!elements.has(id)) {
      elements.set(id, {
        value: "", textContent: "", disabled: false, hidden: false, checked: true,
        setAttribute() {}, focus() {},
        addEventListener: (type: string, run: Handler) => handlers.set(`${id}:${type}`, run),
      });
    }
    return elements.get(id)!;
  };
  const left: string[] = [];
  const storage = { getItem: () => "en", setItem() {}, removeItem() {} };
  const window = { localStorage: storage, sessionStorage: storage, crypto,
    addEventListener: (type: string, run: Handler) => handlers.set(`window:${type}`, run) };
  runInNewContext(readFileSync(new URL(`../../website/js/${script}`, import.meta.url), "utf8"), {
    window, ...window, URLSearchParams, URL, TextEncoder, Uint8Array, btoa, setTimeout: startTimer, clearTimeout: stopTimer, AbortController,
    navigator: { onLine }, fetch: fetchStub, history: { replaceState() {} },
    location: { search, hash: "", origin: "https://site.test", pathname: "/x.html", assign: (url: string) => left.push(url) },
    document: {
      documentElement: { dataset: {}, classList: { add() {} } },
      body: { getAttribute: () => null }, querySelectorAll: () => [], getElementById: element,
    },
  });
  return { element, left, fire: (key: string, event = {}) => handlers.get(key)!({ preventDefault() {}, ...event }) };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 30));
const refused = () => Promise.reject(new TypeError("Failed to fetch"));
const key = "A".repeat(43);
const fromApp = `?port=50000&state=${key}&challenge=${key}`;

async function login(fetchStub: (url: string) => Promise<unknown>, onLine = true) {
  const page = openPage("login.js", fromApp, fetchStub, onLine);
  page.element("lgName").value = "mali";
  page.element("lgPass").value = "synthetic";
  page.fire("lgForm:submit");
  await settle();
  return page;
}

test("login: a service that cannot be reached is named, with the way out", async () => {
  const page = await login(refused);
  assert.match(String(page.element("lgMsg").textContent), /another network/);
  assert.equal(page.element("lgGo").disabled, false, "the player can try again");
});

test("login: no network and a service that answers keep their own lines", async () => {
  assert.match(String((await login(refused, false)).element("lgMsg").textContent), /not connected to the internet/);
  const busy = await login(async () => ({ ok: false, json: async () => ({ error: "bad_credentials" }) }));
  assert.match(String(busy.element("lgMsg").textContent), /name or password is not right/);
  const down = await login(async () => ({ ok: false, json: async () => { throw new Error("not json"); } }));
  assert.match(String(down.element("lgMsg").textContent), /did not answer/);
});

test("register: the page is not left for a service that cannot be reached", async () => {
  const page = openPage("register.js", "", refused);
  page.fire("rgGoogle:click");
  await settle();
  assert.deepEqual(page.left, []);
  assert.match(String(page.element("rgMsg").textContent), /another network/);
  assert.equal(page.element("rgGoogle").disabled, false);
});

test("register: any answer from the service, even a refusal, continues to Google", async () => {
  const page = openPage("register.js", "", async () => ({ ok: false, status: 0, type: "opaque" }));
  page.fire("rgGoogle:click");
  await settle();
  assert.equal(page.left.length, 1);
  assert.match(page.left[0], /\/auth\/v1\/authorize\?provider=google/);
});

test("register: taking the agreement back while the service is checked stops the redirect", async () => {
  let answer = (_: unknown) => {};
  let checks = 0;
  const page = openPage("register.js", "", () => { checks += 1; return new Promise((resolve) => { answer = resolve; }); });
  const agree = page.element("rgAgree"), go = page.element("rgGoogle");
  page.fire("rgGoogle:click");
  await settle();
  assert.notEqual(agree.disabled, true, "the agreement can be taken back during the check");
  agree.checked = false;
  page.fire("rgAgree:change");
  assert.equal(page.element("rgSpin").hidden, true, "taking it back ends the wait at once");
  assert.equal(page.element("rgMsg").textContent, "");
  agree.checked = true;
  page.fire("rgAgree:change");
  assert.equal(go.disabled, false, "the player may start again");
  answer({});
  await settle();
  assert.deepEqual(page.left, [], "an ended check never redirects, even when the box is ticked again");

  page.fire("rgGoogle:click");
  await settle();
  page.fire("rgAgree:change");
  assert.equal(go.disabled, true, "a change of the tick must not enable the button during the check");
  page.fire("rgGoogle:click");
  await settle();
  assert.equal(checks, 2, "one check for each start, never two at a time");
});

test("register: a slow network is not called blocked and may continue to Google", async () => {
  const timers: { run: () => void; ms: number }[] = [];
  const page = openPage("register.js", "", () => new Promise(() => {}), true,
    (run, ms) => { timers.push({ run, ms }); return 0; });
  page.fire("rgGoogle:click");
  await settle();
  assert.deepEqual(page.left, []);
  assert.deepEqual(timers.map((timer) => timer.ms), [15_000]);
  timers[0].run();
  await settle();
  assert.equal(page.left.length, 1);
});

test("register: coming back from Google on a blocked network says why", async () => {
  const page = openPage("register.js", "?code=synthetic", refused);
  await settle();
  assert.match(String(page.element("rgMsg").textContent), /another network/);
});

test("register: taking the agreement back after Google sends nothing to the test queue", async () => {
  const asked: string[] = [];
  let answer = (_: unknown) => {};
  const page = openPage("register.js", "?code=synthetic", (url: unknown) => {
    asked.push(String(url));
    return new Promise((resolve) => { answer = resolve; });
  });
  await settle();
  const agree = page.element("rgAgree");
  agree.checked = false;
  page.fire("rgAgree:change");
  answer({ ok: true, json: async () => ({ access_token: "synthetic" }) });
  await settle();
  assert.equal(asked.length, 1, asked.join(" "));
  assert.match(asked[0], /grant_type=pkce/);
  assert.equal(page.element("rgMsg").textContent, "");
});

test("register: the agreement is fixed once the data is being sent", async () => {
  const page = openPage("register.js", "?code=synthetic", (url: unknown) => String(url).includes("grant_type=pkce")
    ? Promise.resolve({ ok: true, json: async () => ({ access_token: "synthetic" }) }) : new Promise(() => {}));
  await settle();
  assert.equal(page.element("rgAgree").disabled, true);
});

test("register: an ended check cannot touch the next one, and going back ends a check", async () => {
  const answers: { ok: (value: unknown) => void; no: (error: Error) => void }[] = [];
  const page = openPage("register.js", "", () => new Promise((ok, no) => { answers.push({ ok, no }); }));
  const agree = page.element("rgAgree");
  page.fire("rgGoogle:click");
  await settle();
  agree.checked = false;
  page.fire("rgAgree:change");
  agree.checked = true;
  page.fire("rgAgree:change");
  page.fire("rgGoogle:click");
  await settle();
  answers[0].no(new TypeError("Failed to fetch"));
  await settle();
  assert.match(String(page.element("rgMsg").textContent), /Google/, "the old failure is not shown over the new check");
  assert.equal(page.element("rgSpin").hidden, false);

  page.fire("window:pageshow", { persisted: true });
  answers[1].ok({});
  await settle();
  assert.deepEqual(page.left, [], "a check from before Back does not leave the page");

  page.fire("rgGoogle:click");
  await settle();
  answers[2].ok({});
  await settle();
  assert.equal(page.left.length, 1, "a new start still works");
});

const silent = () => new Promise(() => {});
const signedIn = { ok: true, json: async () => ({ access_token: "synthetic" }) };

/** A page whose timers are held; `expire` runs the one limit that is waiting. */
function heldPage(script: string, search: string, fetchStub: (url: string) => Promise<unknown>) {
  const timers = new Map<number, { run: () => void; ms: number }>();
  let last = 0;
  const page = openPage(script, search, fetchStub, true,
    (run, ms) => { timers.set(last += 1, { run, ms }); return last; }, (id) => timers.delete(id as number));
  const expire = async () => {
    assert.deepEqual([...timers.values()].map((timer) => timer.ms), [30_000], "one limit, for the request that is waiting");
    const [id, timer] = [...timers][0];
    timers.delete(id);
    timer.run();
    await settle();
  };
  return { page, timers, expire };
}

async function returnFromGoogle(fetchStub: (url: string) => Promise<unknown>) {
  const held = heldPage("register.js", "?code=synthetic", fetchStub);
  await settle();
  return held;
}

function assertFree(page: ReturnType<typeof openPage>) {
  assert.equal(page.element("rgSpin").hidden, true, "the wait ends");
  assert.equal(page.element("rgAgree").disabled, false, "the agreement is not locked");
  assert.equal(page.element("rgGoogle").disabled, false, "the player can try again");
}

test("register: a sign-in service that never answers ends the wait and sends nothing to the queue", async () => {
  const asked: string[] = [];
  let answer = (_: unknown) => {};
  const { page, expire } = await returnFromGoogle((url) => {
    asked.push(String(url));
    return new Promise((resolve) => { answer = resolve; });
  });
  await expire();
  assertFree(page);
  assert.match(String(page.element("rgMsg").textContent), /^This is taking too long/, "the queue was not asked, so it is not named");
  answer(signedIn);
  await settle();
  assert.equal(asked.length, 1, "a late answer does not join the queue");
});

test("register: a queue that never answers ends the wait and does not claim the sign-up failed", async () => {
  let answer = (_: unknown) => {};
  const { page, expire } = await returnFromGoogle((url) => String(url).includes("grant_type=pkce") ? Promise.resolve(signedIn)
    : new Promise((resolve) => { answer = resolve; }));
  assert.equal(page.element("rgAgree").disabled, true);
  await expire();
  assertFree(page);
  assert.match(String(page.element("rgMsg").textContent), /keep your place/);
  assert.doesNotMatch(String(page.element("rgMsg").textContent), /not signed up/i);
  answer({ ok: true, json: async () => ({ queue_position: 7 }) });
  await settle();
  assertFree(page);
  assert.match(String(page.element("rgMsg").textContent), /keep your place/, "a late answer does not change the page");
  assert.notEqual(page.element("rgNum").textContent, "7");
});

test("register: a queue answer that never finishes ends the wait too, and a finished one leaves no limit", async () => {
  const stuck = await returnFromGoogle(async (url) => String(url).includes("grant_type=pkce") ? signedIn : { ok: true, json: silent });
  await stuck.expire();
  assertFree(stuck.page);
  assert.match(String(stuck.page.element("rgMsg").textContent), /keep your place/);
  const fine = await returnFromGoogle(async (url) => String(url).includes("grant_type=pkce") ? signedIn : { ok: true, json: async () => ({ queue_position: 7 }) });
  assert.equal(fine.page.element("rgNum").textContent, "7");
  assert.equal(fine.timers.size, 0);
});

test("login: a service that never answers ends the wait, and its late code does not leave the page", async () => {
  let answer = (_: unknown) => {};
  const { page, timers, expire } = heldPage("login.js", fromApp, () => new Promise((resolve) => { answer = resolve; }));
  const submit = async () => {
    page.element("lgName").value = "mali";
    page.element("lgPass").value = "synthetic";
    page.fire("lgForm:submit");
    await settle();
  };
  await submit();
  assert.equal(page.element("lgGo").disabled, true);
  await expire();
  assert.equal(page.element("lgGo").disabled, false, "the player can try again");
  assert.match(String(page.element("lgMsg").textContent), /did not answer/);
  answer({ ok: true, json: async () => ({ code: "late" }) });
  await settle();
  assert.deepEqual(page.left, [], "a late code is not used");
  await submit();
  answer({ ok: true, json: async () => ({ code: "fresh" }) });
  await settle();
  assert.equal(page.left.length, 1);
  assert.match(page.left[0], /code=fresh$/);
  assert.equal(timers.size, 0);
});

test("register: saving the password on a service that never answers ends the wait and can be repeated", async () => {
  const saves: ((value: unknown) => void)[] = [];
  const { page, expire } = heldPage("register.js", "?code=synthetic", (...call: unknown[]) => {
    const url = String(call[0]);
    if (url.includes("grant_type=pkce")) return Promise.resolve(signedIn);
    if (url.includes("alpha-waitlist")) return Promise.resolve({ ok: true, json: async () => ({ queue_position: 7 }) });
    if (String((call[1] as { body: string }).body).includes('"get"')) return Promise.resolve({ ok: true, json: async () => ({ login: null }) });
    return new Promise((resolve) => { saves.push(resolve); });
  });
  await settle();
  page.element("rgName").value = "mali";
  page.element("rgPass").value = page.element("rgPass2").value = "synthetic-pass";
  page.fire("rgAccount:submit");
  await settle();
  assert.equal(page.element("rgSave").disabled, true);
  await expire();
  assert.equal(page.element("rgSave").disabled, false, "the player can try again");
  assert.match(String(page.element("rgAccountMsg").textContent), /did not answer/);
  assert.equal(page.element("rgPass").value, "synthetic-pass", "nothing has to be typed again");
  saves[0]({ ok: true, json: async () => ({ login: "mali" }) });
  await settle();
  assert.match(String(page.element("rgAccountMsg").textContent), /did not answer/, "a late answer does not change the page");
  page.fire("rgAccount:submit");
  await settle();
  saves[1]({ ok: true, json: async () => ({ login: "mali" }) });
  await settle();
  assert.match(String(page.element("rgAccountMsg").textContent), /^Saved/);
});
