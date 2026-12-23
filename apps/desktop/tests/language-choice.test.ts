import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import test from "node:test";

// Language choice on the first window: the app defaults to English, and what is picked on the
// sign-in window is saved as the app language. Synthetic: a fake invoker, not native evidence.

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

const { DEFAULT_LOCALE, readSavedLocale, saveAppLocale } = await import("../src/appLocale.ts");

function fakeHost(initial: { revision: number; locale: string }) {
  const stored = { ...initial };
  const patches: unknown[] = [];
  const invoke = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    await Promise.resolve();
    if (command === "settings_get") return { ...stored } as T;
    assert.equal(command, "settings_patch");
    const request = args?.request as { base_revision: number; patch: { locale: string } };
    if (request.base_revision !== stored.revision) throw new Error("VERSION_UNSUPPORTED");
    patches.push(request);
    stored.revision += 1;
    stored.locale = request.patch.locale;
    return { ...stored } as T;
  };
  return { invoke, stored, patches };
}

test("the app language defaults to English", async () => {
  assert.equal(DEFAULT_LOCALE, "en");
  assert.equal(await readSavedLocale(async () => { throw new Error("no host"); }), "en");
  assert.equal(await readSavedLocale(async <T>() => ({ locale: "fr" }) as T), "en");
  assert.equal(await readSavedLocale(async <T>() => ({ locale: "th" }) as T), "th");
});

test("a choice is saved against the current revision", async () => {
  const host = fakeHost({ revision: 4, locale: "en" });
  await saveAppLocale("th", host.invoke);
  assert.equal(host.stored.locale, "th");
  assert.equal(host.patches.length, 1);
});

test("choosing the saved language writes nothing", async () => {
  const host = fakeHost({ revision: 1, locale: "en" });
  await saveAppLocale("en", host.invoke);
  assert.equal(host.patches.length, 0);
});

test("two quick choices are saved in order and the last one wins", async () => {
  const host = fakeHost({ revision: 1, locale: "en" });
  await Promise.all([saveAppLocale("th", host.invoke), saveAppLocale("en", host.invoke)]);
  assert.equal(host.stored.locale, "en");
});

test("a failed save is reported and does not block the next one", async () => {
  await assert.rejects(saveAppLocale("th", async () => { throw new Error("write failed"); }));
  const host = fakeHost({ revision: 1, locale: "en" });
  await saveAppLocale("th", host.invoke);
  assert.equal(host.stored.locale, "th");
});

test("the shell uses the same default before settings are read", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /settings\?\.locale \?\? DEFAULT_LOCALE/);
});
