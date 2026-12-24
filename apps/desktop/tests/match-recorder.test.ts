import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import {
  enableMatchRecorder,
  matchRecorderChipModel,
  parseMatchRecorderStatus,
  type MatchRecorderStatus,
} from "../src/lab/matchRecorderModel.ts";

const reply = {
  enabled: true,
  running: true,
  configProblem: null,
  runId: null,
  recording: null,
  totalBytes: null,
  perRecordingCapBytes: 500_000_000,
  totalCapBytes: 2_000_000_000,
  capReached: false,
  packetsDropped: 0,
  blocked: null,
  lastStopReason: null,
  lastError: null,
};

const status = (patch: Partial<MatchRecorderStatus> = {}): MatchRecorderStatus => ({ ...reply, ...patch });

test("the host reply is parsed strictly", () => {
  assert.deepEqual(parseMatchRecorderStatus(reply), reply);
  const recording = { captureId: "20260101T000000Z-rec-nosha-00000.m01", packetsWritten: 3, bytes: 9 };
  assert.deepEqual(parseMatchRecorderStatus({ ...reply, recording })?.recording, recording);
  for (const bad of [null, {}, { ...reply, extra: 1 }, { ...reply, enabled: "yes" }, { ...reply, packetsDropped: -1 },
    { ...reply, recording: { captureId: 1, packetsWritten: 0, bytes: 0 } }, { ...reply, lastError: "C:\\path" }]) {
    assert.equal(parseMatchRecorderStatus(bad), null, JSON.stringify(bad));
  }
});

test("the chip shows only while the switch is on and says in Thai what is happening", () => {
  assert.equal(matchRecorderChipModel(null), null);
  assert.equal(matchRecorderChipModel(status({ enabled: false, running: false })), null);
  const recording = { captureId: "c", packetsWritten: 1, bytes: 1 };
  assert.match(matchRecorderChipModel(status({ recording }))!.label, /กำลังบันทึกแมตช์/);
  assert.match(matchRecorderChipModel(status())!.label, /รอเกม/);
  assert.match(matchRecorderChipModel(status({ running: false }))!.label, /ยังไม่ทำงาน/);
  assert.match(matchRecorderChipModel(status({ capReached: true }))!.label, /พื้นที่เต็ม/);
  // At the size limit the match so far is saved, so the chip must not say it was not recorded.
  const full = matchRecorderChipModel(status({ blocked: "size_limit" }))!.label;
  assert.match(full, /ถึงเพดานต่อแมตช์/);
  assert.doesNotMatch(full, /ไม่ได้บันทึก/);
  assert.match(matchRecorderChipModel(status({ blocked: "write_failed" }))!.label, /เขียนไฟล์ไม่สำเร็จ/);
});

test("enabling turns UI evidence on first, keeps its triggers, and still records if evidence fails", async () => {
  const calls: unknown[] = [];
  const evidence = { config: { enabled: false, triggers: { manual: true }, intervalSeconds: 45 } };
  const deps = {
    evidenceStatus: async () => evidence,
    evidenceSet: async (enabled: boolean, triggers: unknown) => { calls.push(["evidence", enabled, triggers]); },
    recorderSet: async (enabled: boolean) => { calls.push(["recorder", enabled]); return status(); },
  };
  assert.equal((await enableMatchRecorder(deps)).evidenceError, null);
  assert.deepEqual(calls, [["evidence", true, { manual: true, intervalSeconds: 45 }], ["recorder", true]]);

  calls.length = 0;
  const failed = await enableMatchRecorder({ ...deps, evidenceSet: async () => { throw "UI_EVIDENCE_START_FAILED"; } });
  assert.equal(failed.evidenceError, "UI_EVIDENCE_START_FAILED");
  assert.deepEqual(calls, [["recorder", true]]);
  const unread = await enableMatchRecorder({ ...deps, evidenceStatus: async () => null });
  assert.equal(unread.evidenceError, "UI_EVIDENCE_STATUS_UNAVAILABLE");
});

test("the panel says it also turns on UI evidence, never turns it off, and is Lab-bundle only", () => {
  const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
  const panel = read("../src/lab/MatchRecorderPanel.tsx");
  assert.match(panel, /เปิดการเก็บภาพหลักฐานหน้าจอ \(UI evidence\) ด้วย/);
  assert.doesNotMatch(panel, /labUiEvidenceSet\(false/);
  assert.match(read("../src/lab/Lab.tsx"), /<MatchRecorderPanel \/>/);
  const app = read("../src/App.tsx");
  assert.match(app, /LAB_BUNDLE \? lazy\(\(\) => import\("\.\/lab\/MatchRecorderChip"\)/);
  assert.doesNotMatch(read("../src/shell/StatusLine.tsx"), /matchRecorder|MatchRecorder/);
});
