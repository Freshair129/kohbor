import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const headerCss = readFileSync(new URL("../src/shell/header.css", import.meta.url), "utf8");
const stylesCss = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
const statusLine = readFileSync(new URL("../src/shell/StatusLine.tsx", import.meta.url), "utf8");
const evidenceChip = readFileSync(new URL("../src/lab/UiEvidenceChip.tsx", import.meta.url), "utf8");
const { fitStatusSteps, STATUS_FIT_STEPS } = await import("../src/shell/statusFit.ts");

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

test("Live status line reduces one step at a time until it fits", () => {
  assert.deepEqual([...STATUS_FIT_STEPS], ["detail", "evidence", "capture", "age", "phase", "gsi", "dot"]);
  const fitAfter = (needed: number) => {
    const applied: string[][] = [];
    const result = fitStatusSteps((tokens) => applied.push([...tokens]), () => applied.length <= needed);
    assert.deepEqual(applied.at(-1), result);
    return result;
  };
  assert.deepEqual(fitAfter(0), [], "nothing is removed while the line fits");
  assert.deepEqual(fitAfter(1), ["detail"], "chip details drop first");
  assert.deepEqual(fitAfter(2), ["detail", "evidence"]);
  assert.deepEqual(fitAfter(99), [...STATUS_FIT_STEPS], "the last step stays when nothing fits");
});

test("Live chip content reduces by fit step and controls stay available", () => {
  const widths = [...headerCss.matchAll(/@container\s+live-shell-tools\s+\(max-width:\s*(\d+)px\)/g)]
    .map((match) => Number(match[1]));
  assert.deepEqual(widths, [400], "only the controls still follow a fixed width");

  assert.match(statusLine, /model\.items\.map\(\(item\)/);
  assert.match(statusLine, /<li\s+key=\{item\.id\}/);
  assert.match(statusLine, /data-status-id=\{item\.id\}/);
  assert.match(statusLine, /title=\{fullText\}/);
  assert.match(statusLine, /aria-label=\{fullText\}/);
  assert.match(statusLine, /useStatusFit\(/);
  assert.match(statusLine, /className="shell-status-setup"[^>]*title=\{model\.setupAction\.label\}/);
  assert.match(statusLine, /className="shell-status-setup"[^>]*aria-label=\{model\.setupAction\.label\}/);
  assert.match(statusLine, /className="shell-status-setup-label"/);
  assert.match(headerCss, /\.shell-status-setup-label/);
  assert.match(headerCss, /\.shell-status-setup::before\s*\{[^}]*content:\s*["']G["']/s);
  assert.doesNotMatch(headerCss, /\.shell-status-setup\s*\{[^}]*\b(?:display:\s*none|visibility:\s*hidden)/s);

  for (const step of STATUS_FIT_STEPS) assert.match(headerCss, new RegExp(`\\[data-fit~="${step}"\\]`), step);
  for (const id of ["capture", "age", "phase", "gsi"]) {
    assert.match(headerCss, new RegExp(`\\[data-fit~="${id}"\\]\\s+\\.shell-status-item--${id}\\s+\\.shell-status-chip-label`));
  }
  assert.match(headerCss, /\[data-fit~="evidence"\]\s+\.shell-status-item--ui-evidence\s+\.shell-status-chip-short\s*\{[^}]*display:\s*inline/s);
  assert.match(evidenceChip, /shell-status-chip-short">Lab</, "the collapsed evidence chip still says what it is");
  const dotChip = headerCss.match(/\[data-fit~="dot"\]\s+\.shell-status-item\s+\.chip\s*\{([^}]+)\}/)?.[1] ?? "";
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
