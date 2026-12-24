/** LAB-004 full match recorder: the host's status reply and what the panel and header chip say about it. */

export interface MatchRecorderStatus {
  enabled: boolean;
  running: boolean;
  configProblem: string | null;
  runId: string | null;
  recording: { captureId: string; packetsWritten: number; bytes: number } | null;
  totalBytes: number | null;
  perRecordingCapBytes: number;
  totalCapBytes: number;
  capReached: boolean;
  packetsDropped: number;
  /** Why the game being heard is not recorded. */
  blocked: string | null;
  lastStopReason: string | null;
  lastError: string | null;
}

const KEYS = [
  "enabled", "running", "configProblem", "runId", "recording", "totalBytes", "perRecordingCapBytes",
  "totalCapBytes", "capReached", "packetsDropped", "blocked", "lastStopReason", "lastError",
] as const;

function object(value: unknown, keys: readonly string[]): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    && Object.keys(value).length === keys.length && keys.every((key) => Object.hasOwn(value, key));
}

const natural = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
const code = (value: unknown) => value === null || (typeof value === "string" && /^[a-z][a-z_]{0,63}$/.test(value));
const id = (value: unknown): value is string => typeof value === "string" && /^[0-9A-Za-z.-]{1,80}$/.test(value);

export function parseMatchRecorderStatus(value: unknown): MatchRecorderStatus | null {
  if (!object(value, KEYS)
    || typeof value.enabled !== "boolean" || typeof value.running !== "boolean" || typeof value.capReached !== "boolean"
    || !code(value.configProblem) || !code(value.blocked) || !code(value.lastStopReason) || !code(value.lastError)
    || (value.runId !== null && !id(value.runId))
    || (value.totalBytes !== null && !natural(value.totalBytes))
    || !natural(value.perRecordingCapBytes) || !natural(value.totalCapBytes) || !natural(value.packetsDropped)) return null;
  const recording = value.recording;
  if (recording !== null && (!object(recording, ["captureId", "packetsWritten", "bytes"])
    || !id(recording.captureId) || !natural(recording.packetsWritten) || !natural(recording.bytes))) return null;
  return value as unknown as MatchRecorderStatus;
}

/** Why the game being heard is not, or is no longer, recorded. What was written before a stop is kept. */
export function blockedText(code: string): string {
  if (code === "size_limit") return "บันทึกแมตช์หยุด: ถึงเพดานต่อแมตช์";
  if (code === "total_size_limit") return "บันทึกแมตช์หยุด: พื้นที่เต็ม";
  if (code === "write_failed") return "บันทึกแมตช์หยุด: เขียนไฟล์ไม่สำเร็จ";
  return `ไม่ได้บันทึกแมตช์นี้: ${code}`;
}

/** The header chip shows while the switch is on. */
export function matchRecorderChipModel(status: MatchRecorderStatus | null) {
  if (status === null || !status.enabled) return null;
  if (!status.running) return { variant: "start_problem", label: "บันทึกแมตช์เปิดอยู่แต่ยังไม่ทำงาน (Lab)" };
  if (status.capReached) return { variant: "cap_reached", label: "บันทึกแมตช์หยุด: พื้นที่เต็ม (Lab)" };
  if (status.blocked !== null) return { variant: "blocked", label: `${blockedText(status.blocked)} (Lab)` };
  if (status.recording !== null) return { variant: "recording", label: "กำลังบันทึกแมตช์ (Lab)" };
  return { variant: "armed", label: "บันทึกแมตช์เปิดอยู่ รอเกม (Lab)" };
}

interface EvidenceConfig<Triggers> {
  config: { triggers: Triggers; intervalSeconds: number };
}

/**
 * The one enable button: LAB-003 UI evidence first (so a recording can name its run), with the triggers
 * already saved, then the recorder. A UI evidence failure is reported and does not stop the recorder.
 */
export async function enableMatchRecorder<Triggers extends object>(deps: {
  evidenceStatus: () => Promise<EvidenceConfig<Triggers> | null>;
  evidenceSet: (enabled: true, triggers: Triggers & { intervalSeconds: number }) => Promise<unknown>;
  recorderSet: (enabled: true) => Promise<MatchRecorderStatus>;
}): Promise<{ status: MatchRecorderStatus; evidenceError: string | null }> {
  let evidenceError: string | null = null;
  try {
    const evidence = await deps.evidenceStatus();
    if (evidence === null) evidenceError = "UI_EVIDENCE_STATUS_UNAVAILABLE";
    else await deps.evidenceSet(true, { ...evidence.config.triggers, intervalSeconds: evidence.config.intervalSeconds });
  } catch (reason) {
    evidenceError = commandErrorCode(reason);
  }
  return { status: await deps.recorderSet(true), evidenceError };
}

export function commandErrorCode(reason: unknown): string {
  return String(reason).match(/[A-Z][A-Z0-9_]{1,79}/)?.[0] ?? "MATCH_RECORDER_COMMAND_FAILED";
}
