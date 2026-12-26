import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

// Issue 428, website half: login.html and register.html say so when this network does not reach the
// account service. Synthetic: the page script runs against a stub page and a stub fetch.

type Handler = (event: unknown) => void;

function openPage(script: string, search: string, fetchStub: (url: string) => Promise<unknown>, onLine = true) {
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
  const window = { localStorage: storage, sessionStorage: storage, crypto, addEventListener() {} };
  runInNewContext(readFileSync(new URL(`../../website/js/${script}`, import.meta.url), "utf8"), {
    window, ...window, URLSearchParams, URL, TextEncoder, Uint8Array, btoa, setTimeout, clearTimeout, AbortController,
    navigator: { onLine }, fetch: fetchStub, history: { replaceState() {} },
    location: { search, hash: "", origin: "https://site.test", pathname: "/x.html", assign: (url: string) => left.push(url) },
    document: {
      documentElement: { dataset: {}, classList: { add() {} } },
      body: { getAttribute: () => null }, querySelectorAll: () => [], getElementById: element,
    },
  });
  return { element, left, fire: (key: string) => handlers.get(key)!({ preventDefault() {} }) };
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

test("register: coming back from Google on a blocked network says why", async () => {
  const page = openPage("register.js", "?code=synthetic", refused);
  await settle();
  assert.match(String(page.element("rgMsg").textContent), /another network/);
});
