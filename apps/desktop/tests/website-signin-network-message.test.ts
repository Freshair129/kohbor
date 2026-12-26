import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

// Issue 428, website half: login.html and register.html say so when this network does not reach the
// account service. Synthetic: the page script runs against a stub page and a stub fetch.

type Handler = (event: unknown) => void;

function openPage(script: string, search: string, fetchStub: (url: string) => Promise<unknown>, onLine = true,
  startTimer: (run: () => void, ms: number) => unknown = setTimeout) {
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
    window, ...window, URLSearchParams, URL, TextEncoder, Uint8Array, btoa, setTimeout: startTimer, clearTimeout, AbortController,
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
