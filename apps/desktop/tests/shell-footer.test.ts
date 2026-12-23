import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const { footerMetric, footerStateLabel } = await import("../src/shell/statusFooterModel.ts");

test("footer keeps reported metrics and gives unknown metrics a dash and empty bar", () => {
  const cpu = footerMetric({ id: "cpu", label: "CPU", value: 12.5, display: "12.5", unit: "%", tone: "unknown", title: "host CPU", barPercent: 12.5 });
  const ram = footerMetric({ id: "ram", label: "RAM", value: null, display: "—", unit: "", tone: "unknown", title: "host memory", barPercent: 80 });
  assert.equal(cpu.display, "12.5");
  assert.equal(cpu.barPercent, 12.5);
  assert.equal(ram.display, "—");
  assert.equal(ram.barPercent, 0);
});

test("footer state is an existing capture state expressed as one compact label", () => {
  assert.equal(footerStateLabel("live", "th"), "สด");
  assert.equal(footerStateLabel("idle", "th"), "ว่าง");
  assert.equal(footerStateLabel(null, "en"), "—");
});

test("narrow footer drops lower-priority metrics first and does not define GPU metrics", () => {
  const css = readFileSync(new URL("../src/shell/statusFooter.css", import.meta.url), "utf8");
  const component = readFileSync(new URL("../src/shell/StatusFooter.tsx", import.meta.url), "utf8");
  const ids = ["cpu", "ram", "capture", "received", "painted"];
  for (const id of ids) assert.match(component, new RegExp(`id: \\"${id}\\"`));
  assert.ok(css.indexOf('data-priority="painted"') < css.indexOf('data-priority="received"'));
  assert.match(component, /aria-label=\{labels\.region\}/);
  assert.match(component, /metric\.display/);
  assert.doesNotMatch(component, /gpu|vram/i);
  assert.doesNotMatch(css, /--brand\s*;/);
});

test("Live keeps the collapsed voice dock in the status bar, not over the hero cards", () => {
  const component = readFileSync(new URL("../src/shell/StatusFooter.tsx", import.meta.url), "utf8");
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  const voiceCss = readFileSync(new URL("../src/voiceHud.css", import.meta.url), "utf8");
  assert.match(component, /<div className="shell-footer-live" role="status" aria-label=\{labels\.region\}>/);
  assert.match(component, /<\/div>\s*\{dock\}\s*<\/footer>/, "the dock sits outside the live region");
  assert.match(app, /dock=\{<VoiceHud /);
  assert.equal(app.match(/<VoiceHud /g)?.length, 1);
  const collapsed = voiceCss.match(/\.app\[data-page="live"\]\s+\.voice-hud\[data-expanded="false"\]\s*\{([^}]+)\}/)?.[1] ?? "";
  assert.match(collapsed, /position:\s*static/);
});
