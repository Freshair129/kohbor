import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";

// Required-sign-in slice S3: render tests for GateScreen and GateHost. Synthetic only; a rendered
// string is not native evidence (plan section 5, S3).

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

const requireFromApp = createRequire(import.meta.url);
const gate = await import("../src/account/gate.ts");
const { TauriAccountPort } = await import("../src/account/tauriAccountPort.ts");
const { GuestAccountPort } = await import("../src/account/accountView.ts");

async function loadTsx(relative: string, exportsList: string[], resolve: (specifier: string) => unknown) {
  const path = fileURLToPath(new URL(relative, import.meta.url));
  const source = readFileSync(path, "utf8").replace(/^import "\.\/[\w-]+\.css";\s*$/gm, "")
    .replace(/^import (\w+) from "[^"]+\.svg";\s*$/gm, 'const $1 = "logo.svg";');
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings: string, specifier: string) => {
      const props = bindings.split(",").map((b) => b.trim()).filter(Boolean).map((b) => {
        const [imported, local] = b.split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+(function|const)\s+(\w+)/g, "$1 $2")
    + `\nmodule.exports = { ${exportsList.join(", ")} };`;
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  wrapped(mod.exports, (specifier: string) => {
    const local = resolve(specifier);
    return local ?? requireFromApp(specifier);
  }, mod);
  return mod.exports;
}

const screenModule = await loadTsx("../src/account/GateScreen.tsx", ["GateScreen"], (specifier) => {
  if (specifier === "./gate") return gate;
  return undefined;
}) as { GateScreen: React.ComponentType<Record<string, unknown>> };

const accountView = await import("../src/account/accountView.ts");
const useAccountStub = {
  useAccountSnapshot: (port: { getState(): unknown }) => port.getState(),
};
const hostModule = await loadTsx("../src/account/GateHost.tsx", ["GateHost"], (specifier) => {
  if (specifier === "./gate") return gate;
  if (specifier === "./GateScreen") return screenModule;
  if (specifier === "./useAccount") return useAccountStub;
  if (specifier === "./accountView") return accountView;
  return undefined;
}) as { GateHost: React.ComponentType<Record<string, unknown>> };

const nativeGate = (state: string, values: Record<string, unknown> = {}) => ({
  state, open: state === "open" || state === "open_offline", lockPending: false, daysLeft: null,
  networkNeeded: state !== "open" && state !== "open_offline", matchActive: false, ...values,
});

async function portFor(state: string, gateValue: unknown) {
  const port = new TauriAccountPort(async () => ({
    state, displayName: null, avatarUrl: null, liveMatchBlocksHandoff: false, ...(gateValue === undefined ? {} : { gate: gateValue }),
  }) as never);
  await port.refreshStatus();
  return port;
}

const noop = () => {};
const shell = React.createElement("div", { id: "shell-root" }, "SHELL");
const render = (element: React.ReactElement) => renderToStaticMarkup(element);
const screenProps = (screen: string, locale: "th" | "en" = "th") => ({
  screen, locale, validityDays: 30, onSignIn: noop, onRetry: noop, onCancel: noop, onClose: noop, onDrag: noop, notice: null, g10: null,
});

test("G1 is a labelled page with one heading and a keyboard-reachable sign-in button", () => {
  const html = render(React.createElement(screenModule.GateScreen, screenProps("G1")));
  assert.match(html, /<h1[^>]*>เข้าสู่ระบบก่อนเริ่มใช้งาน<\/h1>/);
  assert.match(html, /<button[^>]*type="button"[^>]*>Login with Kohbor<\/button>/);
  assert.doesNotMatch(html, /disabled/);
  assert.doesNotMatch(html, /tabindex="[1-9]/);
  assert.match(html, /aria-label="ปิด"/);
  assert.doesNotMatch(html, /<input|Google/);
});

test("G2 announces the browser wait with role=status and offers cancel", () => {
  const html = render(React.createElement(screenModule.GateScreen, screenProps("G2")));
  assert.match(html, /role="status"/);
  assert.match(html, /รอการเข้าสู่ระบบในเบราว์เซอร์/);
  assert.match(html, />ยกเลิก<\/button>/);
});

test("G3 and G5 say the network is needed, announce it, and offer a retry", () => {
  const g3 = render(React.createElement(screenModule.GateScreen, screenProps("G3")));
  assert.match(g3, /role="status"/);
  assert.match(g3, /ต้องต่อเน็ตเพื่อเข้าสู่ระบบครั้งแรก/);
  assert.match(g3, />ลองเชื่อมต่ออีกครั้ง<\/button>/);
  const g5 = render(React.createElement(screenModule.GateScreen, screenProps("G5")));
  assert.match(g5, /role="status"/);
  assert.match(g5, /ต้องต่อเน็ตเพื่อตรวจสอบบัญชี/);
  assert.match(g5, /นานเกิน 30 วัน/);
  assert.match(g5, /ข้อมูลในเครื่องของคุณยังอยู่ครบ/);
});

test("G6 says the local history stays and offers sign-in again", () => {
  const html = render(React.createElement(screenModule.GateScreen, screenProps("G6")));
  assert.match(html, /เครื่องนี้ออกจากระบบแล้ว/);
  assert.match(html, /ประวัติการเล่นในเครื่องยังอยู่/);
  assert.match(html, />Login with Kohbor<\/button>/);
});

test("G7 disables sign-in and gives the reason", () => {
  const html = render(React.createElement(screenModule.GateScreen, screenProps("G7")));
  assert.match(html, /รอจบแมตช์ก่อนเข้าสู่ระบบ/);
  assert.match(html, /<button[^>]*disabled[^>]*aria-describedby="gate-reason"|<button[^>]*aria-describedby="gate-reason"[^>]*disabled/);
  assert.match(html, /id="gate-reason"/);
  assert.match(html, /เข้าสู่ระบบได้เมื่อแมตช์จบ/);
});

test("G10 appears once, above G1, for a guest tester", () => {
  const html = render(React.createElement(screenModule.GateScreen, { ...screenProps("G1"), g10: "guest" }));
  assert.match(html, /เวอร์ชันนี้ต้องเข้าสู่ระบบก่อนใช้งาน/);
  assert.match(html, /ข้อมูลในเครื่องของคุณยังอยู่/);
});

test("English screens exist for every gate screen", () => {
  for (const screen of ["G1", "G2", "G3", "G5", "G6", "G7"]) {
    const html = render(React.createElement(screenModule.GateScreen, screenProps(screen, "en")));
    assert.doesNotMatch(html, /[฀-๿]/, `${screen} must be fully English`);
    assert.match(html, /<h1/);
  }
});

test("flag off: GateHost renders the shell exactly as the children, with no wrapper or notice", async () => {
  for (const port of [new GuestAccountPort(), await portFor("signed_out", undefined), await portFor("signed_in", undefined)]) {
    const html = render(React.createElement(hostModule.GateHost, { port, locale: "th" }, shell));
    assert.equal(html, render(shell));
  }
});

test("gate open: the shell renders, with no screen", async () => {
  const port = await portFor("signed_in", nativeGate("open"));
  const html = render(React.createElement(hostModule.GateHost, { port, locale: "th" }, shell));
  assert.equal(html, render(shell));
});

test("gate closed: the screen replaces the shell completely", async () => {
  const port = await portFor("signed_out", nativeGate("sign_in_required"));
  const html = render(React.createElement(hostModule.GateHost, { port, locale: "th" }, shell));
  assert.doesNotMatch(html, /shell-root/);
  assert.match(html, /เข้าสู่ระบบก่อนเริ่มใช้งาน/);
});

test("offline near the end of validity: the shell stays and one status line is added", async () => {
  const port = await portFor("service_unavailable", nativeGate("open_offline", { daysLeft: 2 }));
  const html = render(React.createElement(hostModule.GateHost, { port, locale: "th" }, shell));
  assert.match(html, /shell-root/);
  assert.match(html, /role="status"[^>]*>[^<]*ต้องต่อเน็ตเพื่อตรวจสอบบัญชีภายใน 2 วัน/);
  const far = await portFor("service_unavailable", nativeGate("open_offline", { daysLeft: 20 }));
  assert.equal(render(React.createElement(hostModule.GateHost, { port: far, locale: "th" }, shell)), render(shell));
});

test("G4b and G10 never add a dialog", async () => {
  const port = await portFor("service_unavailable", nativeGate("open_offline", { daysLeft: 1 }));
  const html = render(React.createElement(hostModule.GateHost, { port, locale: "th" }, shell));
  assert.doesNotMatch(html, /role="(alert)?dialog"|aria-modal/);
});

test("every gate screen offers both languages and marks the current one", () => {
  for (const screen of ["G1", "G2", "G3", "G5", "G6", "G7"]) {
    for (const locale of ["en", "th"]) {
      const html = render(React.createElement(screenModule.GateScreen, { ...screenProps(screen), locale, onLocaleChange: () => {} }));
      assert.match(html, />English<\/button>/);
      assert.match(html, />ไทย<\/button>/);
      assert.match(html, new RegExp(`lang="${locale}"[^>]*aria-pressed="true"`));
      assert.equal(html.match(/aria-pressed="true"/g)?.length, 1);
    }
  }
});

const failedPort = async (gateState: string, reason?: string) => {
  const port = new TauriAccountPort(async () => ({
    state: "service_unavailable", displayName: null, avatarUrl: null, liveMatchBlocksHandoff: false, reason, gate: nativeGate(gateState),
  }) as never, () => reason !== undefined);
  await port.refreshStatus();
  return port;
};
const hostHtml = (port: unknown) => render(React.createElement(hostModule.GateHost, { port, locale: "en" }, shell));

test("G5 offers a new sign-in when the service refused, and only a retry when it was not reached", async () => {
  const refused = hostHtml(await failedPort("verify_required", "service"));
  assert.match(refused, />Try to connect again<\/button>/);
  assert.match(refused, />Login with Kohbor<\/button>/);
  assert.doesNotMatch(hostHtml(await failedPort("verify_required", "network")), /Login with Kohbor/);
});

test("G3 starts the sign-in again directly after an unfinished browser sign-in", async () => {
  const html = hostHtml(await failedPort("sign_in_required", "browser"));
  assert.match(html, />Login with Kohbor<\/button>/);
  assert.doesNotMatch(html, /Try to connect again/);
});

test("the general failure line shows only when the screen does not name the reason", async () => {
  const line = "Sign-in did not finish. Try again.";
  assert.ok(!hostHtml(await failedPort("sign_in_required", "network")).includes(line));
  assert.ok(!hostHtml(await failedPort("verify_required", "service")).includes(line));
  const offline = hostHtml(await failedPort("sign_in_required"));
  assert.match(offline, /You need a connection for the first sign-in/);
  assert.ok(offline.includes(line));
});
