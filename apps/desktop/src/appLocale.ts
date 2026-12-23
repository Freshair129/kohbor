import { invoke } from "@tauri-apps/api/core";
import type { Locale } from "./copy";

/** The app language until the player picks another. The native default settings use the same value. */
export const DEFAULT_LOCALE: Locale = "en";

/** Sent on `window` after the app language was saved, so the sign-in gate follows a change made in Settings. */
export const LOCALE_CHANGED_EVENT = "kohbor:locale";

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
type Saved = { revision?: number; locale?: string };

const asLocale = (value: unknown): Locale => (value === "th" || value === "en" ? value : DEFAULT_LOCALE);

export function requestId(): string {
  if (typeof globalThis.crypto?.randomUUID === "function") return globalThis.crypto.randomUUID();
  return `settings-${Date.now()}-${Math.random().toString(36).slice(2, 12)}`;
}

export function announceLocale(locale: Locale): void {
  if (typeof window !== "undefined") window.dispatchEvent(new CustomEvent<Locale>(LOCALE_CHANGED_EVENT, { detail: locale }));
}

/** The saved app language; a failed or unreadable read gives the default. */
export async function readSavedLocale(call: Invoke = invoke): Promise<Locale> {
  try {
    return asLocale((await call<Saved>("settings_get")).locale);
  } catch {
    return DEFAULT_LOCALE;
  }
}

let queue: Promise<unknown> = Promise.resolve();

/** Save the app language through `settings_patch`. Saves run one at a time, so each sees the last revision. */
export function saveAppLocale(locale: Locale, call: Invoke = invoke): Promise<void> {
  const save = queue.then(async () => {
    const current = await call<Saved>("settings_get");
    if (current.locale === locale) return;
    await call("settings_patch", {
      request: { schema_version: "1.0.0", request_id: requestId(), base_revision: current.revision, patch: { locale } },
    });
    announceLocale(locale);
  });
  queue = save.catch(() => {});
  return save;
}
