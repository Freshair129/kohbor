import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { accountFlyoutItems, isSignedIn } from "../src/shell/accountFlyoutModel.ts";
import { SUPPORT_COPY } from "../src/support/copy.ts";
import {
  base64Bytes,
  CLOSE_REASONS,
  CODES,
  cropRect,
  encodeSteps,
  NO_CROP,
  setCrop,
  ticketCode,
  TICKET_STATUSES,
} from "../src/support/ticketModel.ts";

// Source and synthetic checks only: no canvas, native window or server is exercised here.
const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

test("cropping keeps a part of the picture and never inverts it", () => {
  assert.deepEqual(cropRect(1000, 500, NO_CROP), { x: 0, y: 0, width: 1000, height: 500 });
  assert.deepEqual(cropRect(1000, 500, { left: 10, top: 20, right: 30, bottom: 40 }), { x: 100, y: 100, width: 600, height: 200 });
  const left = setCrop(NO_CROP, "left", 90);
  assert.equal(setCrop(left, "right", 90).right, 5);
  assert.equal(setCrop(NO_CROP, "top", -3).top, 0);
});

test("the size is the decoded size, and only JPEG gets quality steps", () => {
  for (const length of [1, 2, 3, 100]) {
    assert.equal(base64Bytes(Buffer.alloc(length).toString("base64")), length);
  }
  assert.ok(encodeSteps("image/png").every((step) => step.quality === 1));
  assert.ok(encodeSteps("image/jpeg").some((step) => step.quality < 1 && step.scale === 1));
});

test("every code, status and reason has a line in both languages", () => {
  for (const locale of ["th", "en"] as const) {
    const copy = SUPPORT_COPY[locale].tickets;
    assert.deepEqual(Object.keys(copy.codes), [...CODES]);
    assert.deepEqual(Object.keys(copy.statuses), [...TICKET_STATUSES, "unknown"]);
    assert.deepEqual(Object.keys(copy.reasons), [...CLOSE_REASONS, "unknown"]);
  }
  assert.equal(ticketCode("secret server text"), "unknown");
});

test("the consent lines state the retention, the log period, the readers and the images", () => {
  const th = SUPPORT_COPY.th.tickets;
  const en = SUPPORT_COPY.en.tickets;
  assert.equal(th.consent.length, en.consent.length);
  assert.match(en.consent.join(" "), /owner and admins the owner appoints.*about 1 day.*180 days.*90 days/s);
  assert.match(th.consent.join(" "), /ผู้ดูแลที่เจ้าของแต่งตั้ง.*ประมาณ 1 วัน.*180 วัน.*90 วัน/s);
  assert.match(en.consentImages.join(" "), /90 days/);
  assert.equal(en.agree, "Agree and send to Kohbor");
  assert.doesNotMatch(JSON.stringify(SUPPORT_COPY), /\{n\} (days|วัน)/);
});

test("My tickets is offered only to a signed-in account", () => {
  assert.deepEqual(accountFlyoutItems({ state: "online", canSignIn: false, canSignOut: true }), ["account", "tickets", "settings", "signOut"]);
  assert.deepEqual(accountFlyoutItems({ state: "guest", canSignIn: true, canSignOut: false }), ["account", "settings", "signIn"]);
});

test("sending needs the review screen, and the sign-in screen only copies", () => {
  const page = source("../src/support/SupportPage.tsx");
  assert.equal(page.match(/"support_ticket_send"/g)?.length, 1);
  assert.match(page, /invoke<Outcome>\("support_ticket_send", \{ reportRef: review\.data\.report_ref, confirmed \}\)/);
  assert.match(page, /onClick=\{\(\) => \{ void send\(false\); \}\}>\{busy \? tickets\.sending : tickets\.agree\}/);
  assert.match(page, /canSend = false/);
  assert.doesNotMatch(source("../src/App.tsx"), /renderSupport=\{[^\n]*canSend/);
});

test("every command the screens call is registered", () => {
  const lib = source("../src-tauri/src/lib.rs");
  const called = ["SupportPage.tsx", "MyTickets.tsx", "ticketStatus.ts"]
    .flatMap((name) => [...source(`../src/support/${name}`).matchAll(/"(support_[a-z_]+)"/g)].map((match) => match[1]));
  assert.ok(called.length >= 8);
  for (const command of called) assert.ok(lib.includes(`support::${command},`), command);
  assert.match(lib, /account_support::init\(app, &settings_dir, runtime\.clone\(\)\);/);
  assert.match(source("../src-tauri/src/account_support.rs"), /support::init\(app, settings_dir, Arc::new\(auth\.clone\(\)\), runtime\)/);
});

test("a match blocks sign-out but not the tickets: the account is still signed in", () => {
  assert.deepEqual(accountFlyoutItems({ state: "online", canSignIn: false, canSignOut: false }), ["account", "tickets", "settings"]);
  assert.equal(isSignedIn({ state: "online" }), true);
  assert.equal(isSignedIn({ state: "offline" }), true);
  assert.equal(isSignedIn({ state: "expired" }), false);
  assert.equal(isSignedIn({ state: "guest" }), false);
});
