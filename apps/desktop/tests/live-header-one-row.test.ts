import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const headerCss = readFileSync(new URL("../src/shell/header.css", import.meta.url), "utf8");
const stylesCss = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
const statusLine = readFileSync(new URL("../src/shell/StatusLine.tsx", import.meta.url), "utf8");

test("Live shell header keeps the title and all tools in one row", () => {
  const header = headerCss.match(/\.app\[data-page="live"\]\s+\.shell-page-header\s*\{([^}]+)\}/)?.[1] ?? "";
  const tools = headerCss.match(/\.app\[data-page="live"\]\s+\.shell-page-head-tools\s*\{([^}]+)\}/)?.[1] ?? "";
  const statusItems = stylesCss.match(/\.app\[data-page="live"\]\s+\.shell-status-items\s*\{([^}]+)\}/)?.[1] ?? "";

  assert.match(header, /flex-wrap:\s*nowrap/);
  assert.match(header, /height:\s*(?:4[8-9]|5\d|60)px/);
  assert.match(header, /gap:\s*8px/);
  assert.doesNotMatch(header, /margin(?:-inline|-left|-right)\s*:/, "Live header keeps the shell content edges");
  assert.match(tools, /grid-template-areas:\s*["']status\s+start\s+monitor\s+mute["']/);
  assert.match(tools, /container-type:\s*inline-size/);
  assert.match(statusItems, /flex-wrap:\s*nowrap/);
  assert.match(headerCss, /@container live-shell-header \(max-width: 440px\)[\s\S]*?\.app\[data-page="live"\]\s+\.shell-page-heading\s+h1\s*\{[^}]*min-width:\s*16px/s);
});

test("Live chip content reduces in priority order and controls stay available", () => {
  const widths = [...headerCss.matchAll(/@container\s+live-shell-tools\s+\(max-width:\s*(\d+)px\)/g)]
    .map((match) => Number(match[1]));
  assert.deepEqual(widths, [680, 640, 600, 560, 520, 440, 400]);

  assert.match(statusLine, /model\.items\.map\(\(item\)/);
  assert.match(statusLine, /<li\s+key=\{item\.id\}/);
  assert.match(statusLine, /data-status-id=\{item\.id\}/);
  assert.match(statusLine, /title=\{fullText\}/);
  assert.match(statusLine, /aria-label=\{fullText\}/);
  assert.match(statusLine, /className="shell-status-setup"[^>]*title=\{model\.setupAction\.label\}/);
  assert.match(statusLine, /className="shell-status-setup"[^>]*aria-label=\{model\.setupAction\.label\}/);
  assert.match(statusLine, /className="shell-status-setup-label"/);
  assert.match(headerCss, /\.shell-status-setup-label/);
  assert.match(headerCss, /\.shell-status-setup::before\s*\{[^}]*content:\s*["']G["']/s);
  assert.doesNotMatch(headerCss, /\.shell-status-setup\s*\{[^}]*\b(?:display:\s*none|visibility:\s*hidden)/s);
  assert.match(headerCss, /\.shell-status-chip-detail/);
  assert.match(headerCss, /\.shell-status-item--capture\s+\.shell-status-chip-label/);
  assert.match(headerCss, /\.shell-status-item--age\s+\.shell-status-chip-label/);
  assert.match(headerCss, /\.shell-status-item--phase\s+\.shell-status-chip-label/);
  assert.match(headerCss, /\.shell-status-item--gsi\s+\.shell-status-chip-label/);
  const dotQueryStart = headerCss.indexOf("@container live-shell-tools (max-width: 440px)");
  const dotQueryEnd = headerCss.indexOf("@container live-shell-tools (max-width: 400px)", dotQueryStart);
  const dotQuery = headerCss.slice(dotQueryStart, dotQueryEnd);
  const dotChip = dotQuery.match(/\.app\[data-page="live"\]\s+\.shell-status-item\s+\.chip\s*\{([^}]+)\}/)?.[1] ?? "";
  assert.match(dotChip, /min-width:\s*12px/);
  assert.doesNotMatch(
    headerCss,
    /\.app\[data-page="live"\][^{}]*\.shell-status-item(?:--[\w-]+)?\s*\{[^}]*\b(?:display:\s*none|visibility:\s*hidden)/s,
    "the chip list item itself stays visible",
  );

  for (const control of [".sm-toggle", ".shell-live-start-control", ".shell-mute-control"]) {
    const escaped = control.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    assert.doesNotMatch(
      headerCss,
      new RegExp(`\\.app\\[data-page="live"\\][^{}]*${escaped}\\s*\\{[^}]*\\b(?:display:\\s*none|visibility:\\s*hidden)`, "s"),
      `${control} remains present at every container width`,
    );
  }
});
