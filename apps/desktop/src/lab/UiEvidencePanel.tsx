import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  buildUiEvidenceSetPayload,
  deleteUiEvidenceRunConfirmation,
  formatUiEvidenceBytes,
  UI_EVIDENCE_TRIGGER_FIELDS,
  uiEvidencePanelView,
  type UiEvidenceRunSnapshot,
  type UiEvidenceStatus,
  type UiEvidenceTriggerField,
} from "./uiEvidenceModel";
import {
  labUiEvidenceCaptureNow,
  labUiEvidenceDeleteRun,
  labUiEvidenceLastRun,
  labUiEvidenceOpenFolder,
  labUiEvidenceOpenViewer,
  labUiEvidenceSet,
  labUiEvidenceStatus,
  setUiEvidenceReporterEnabled,
} from "./labRuntime";

const POLL_MS = 1_000;

const TRIGGER_LABELS: Record<UiEvidenceTriggerField, string> = {
  phaseChanged: "เปลี่ยนช่วงเกม",
  draftScreenChanged: "เปลี่ยนหน้าดราฟต์",
  idleHeadlineChanged: "เปลี่ยนหัวข้อ Idle Board",
  liveLayoutChanged: "เปลี่ยนเลย์เอาต์ Live",
  windowSettled: "หน้าต่างหยุดย้ายหรือปรับขนาด",
  popoverOpened: "เปิดการ์ดเต็ม",
  topologyChanged: "เปลี่ยนการจัดจอ",
  stateDisagreement: "สถานะ renderer ไม่ตรงกับ host",
  rendererSilent: "renderer เงียบ",
  manual: "จับภาพด้วยปุ่ม",
  interval: "ช่วงเวลาซ้ำ",
};

function errorCode(reason: unknown): string {
  const value = String(reason);
  const match = value.match(/[A-Z][A-Z0-9_]{1,79}/);
  return match?.[0] ?? "UI_EVIDENCE_COMMAND_FAILED";
}

export function UiEvidencePanel() {
  const [status, setStatus] = useState<UiEvidenceStatus | null>(null);
  const [lastRun, setLastRun] = useState<UiEvidenceRunSnapshot | null>(() => labUiEvidenceLastRun());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);
  const [intervalText, setIntervalText] = useState("30");
  const intervalInitialized = useRef(false);

  const refresh = useCallback(async () => {
    const next = await labUiEvidenceStatus();
    if (next === null) return;
    setStatus(next);
    if (!intervalInitialized.current) {
      setIntervalText(String(next.config.intervalSeconds));
      intervalInitialized.current = true;
    }
    if (next.service?.snapshot.runId !== null && next.service?.snapshot.runId !== undefined) {
      setLastRun(next.service.snapshot);
    }
  }, []);

  useEffect(() => {
    let active = true;
    const poll = async () => {
      const next = await labUiEvidenceStatus();
      if (!active || next === null) return;
      setStatus(next);
      if (!intervalInitialized.current) {
        setIntervalText(String(next.config.intervalSeconds));
        intervalInitialized.current = true;
      }
      if (next.service?.snapshot.runId !== null && next.service?.snapshot.runId !== undefined) {
        setLastRun(next.service.snapshot);
      }
    };
    void poll();
    const timer = window.setInterval(() => { void poll(); }, POLL_MS);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const view = useMemo(() => status === null ? null : uiEvidencePanelView(status, lastRun), [lastRun, status]);

  const save = async (
    enabled: boolean,
    triggers: NonNullable<typeof view>["triggers"],
    rawInterval: number,
  ) => {
    const payload = buildUiEvidenceSetPayload({ enabled, triggers, intervalSeconds: rawInterval });
    if (!payload.ok) {
      setError(null);
      setActionMessage(null);
      setError(payload.error === "interval_below_minimum" ? "UI_EVIDENCE_INTERVAL_MINIMUM: ขั้นต่ำ 30 วินาที" : "UI_EVIDENCE_INTERVAL_INVALID");
      return;
    }
    setBusy(true);
    setError(null);
    setActionMessage(null);
    try {
      const next = await labUiEvidenceSet(payload.enabled, payload.triggers);
      setStatus(next);
      setIntervalText(String(next.config.intervalSeconds));
      setUiEvidenceReporterEnabled(next.effective.enabled && next.service?.snapshot.enabled === true);
      if (next.service?.snapshot.runId) setLastRun(next.service.snapshot);
    } catch (reason) {
      setError(errorCode(reason));
    } finally {
      setBusy(false);
    }
  };

  if (status === null || view === null) {
    return <section className="lab-minimap-recorder lab-ui-evidence" aria-labelledby="lab-ui-evidence-title">
      <h3 id="lab-ui-evidence-title">UI evidence</h3>
      <p role="status">กำลังอ่านสถานะการเก็บภาพหลักฐาน…</p>
    </section>;
  }

  const currentRun = status.service?.snapshot.runId ? status.service.snapshot : lastRun;
  const confirmation = deleteUiEvidenceRunConfirmation(status, currentRun);
  const runActive = status.service?.snapshot.enabled === true;
  const capture = async () => {
    setBusy(true);
    setError(null);
    setActionMessage(null);
    try {
      const reply = await labUiEvidenceCaptureNow();
      setStatus(reply.status);
      if (reply.status.service?.snapshot.runId) setLastRun(reply.status.service.snapshot);
      setActionMessage(`Capture now: ${reply.result}`);
    } catch (reason) {
      setError(errorCode(reason));
    } finally {
      setBusy(false);
    }
  };
  const deleteRun = async () => {
    if (status.service?.snapshot.enabled === true) {
      setError("UI_EVIDENCE_RUN_ACTIVE: ปิดการเก็บภาพก่อนลบ run");
      return;
    }
    if (!confirmation || !currentRun?.runId || !window.confirm(confirmation)) return;
    setBusy(true);
    setError(null);
    setActionMessage(null);
    try {
      await labUiEvidenceDeleteRun(currentRun.runId);
      setLastRun(null);
      await refresh();
      setActionMessage(`ลบ run ${currentRun.runId} แล้ว`);
    } catch (reason) {
      setError(errorCode(reason));
      await refresh();
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="lab-minimap-recorder lab-ui-evidence" aria-labelledby="lab-ui-evidence-title">
      <header className="lab-minimap-recorder-head">
        <div>
          <h3 id="lab-ui-evidence-title">UI evidence</h3>
          <p>เก็บภาพหน้าจอเพื่อวิเคราะห์ปัญหาไว้ในเครื่อง เฉพาะเมื่อเปิดสวิตช์ Lab</p>
        </div>
        {view.effectiveEnabled && <span className="lab-minimap-recorder-indicator" role="status">กำลังเก็บภาพหลักฐาน (Lab)</span>}
      </header>

      <label className="lab-minimap-recorder-toggle">
        <input
          type="checkbox"
          role="switch"
          checked={view.enabled}
          disabled={busy}
          onChange={(event) => void save(event.currentTarget.checked, view.triggers, Number(intervalText))}
        />
        <span>เก็บภาพหลักฐานหน้าจออัตโนมัติ (Lab)</span>
      </label>

      <fieldset className="lab-ui-evidence-triggers" disabled={busy}>
        <legend>เหตุการณ์ที่จะจับภาพ</legend>
        {UI_EVIDENCE_TRIGGER_FIELDS.map((field) => (
          <label key={field}>
            <input
              type="checkbox"
              checked={view.triggers[field]}
              onChange={(event) => void save(view.enabled, { ...view.triggers, [field]: event.currentTarget.checked }, Number(intervalText))}
            />
            <span>{TRIGGER_LABELS[field]}</span>
          </label>
        ))}
      </fieldset>

      <label className="lab-ui-evidence-interval">
        ช่วงเวลาซ้ำ (วินาที; ปิดไว้เป็นค่าเริ่มต้น)
        <input
          type="number"
          min="30"
          step="1"
          value={intervalText}
          disabled={busy}
          aria-invalid={error?.startsWith("UI_EVIDENCE_INTERVAL_") === true}
          onChange={(event) => setIntervalText(event.currentTarget.value)}
          onBlur={() => void save(view.enabled, view.triggers, Number(intervalText))}
        />
      </label>
      {error?.startsWith("UI_EVIDENCE_INTERVAL_") && <p role="alert">{error}</p>}

      <div className="lab-ui-evidence-actions">
        <button type="button" disabled={busy || status.service?.snapshot.enabled !== true} onClick={() => void capture()}>จับภาพตอนนี้</button>
        <button type="button" disabled={busy} onClick={() => { setError(null); void labUiEvidenceOpenFolder().catch((reason: unknown) => setError(errorCode(reason))); }}>
          เปิดโฟลเดอร์
        </button>
        <button type="button" disabled={busy || !view.viewerReady} onClick={() => { setError(null); void labUiEvidenceOpenViewer().catch((reason: unknown) => setError(errorCode(reason))); }}>
          เปิด viewer
        </button>
        <button type="button" disabled={busy || confirmation === null || runActive} onClick={() => void deleteRun()}>ลบ run นี้</button>
      </div>
      {runActive && confirmation !== null && <p>ปิดการเก็บภาพก่อนลบ run นี้</p>}

      <dl className="lab-ui-evidence-status">
        <dt>Run id</dt><dd>{view.runId ?? "—"}</dd>
        <dt>ชุดที่บันทึกในรอบนี้</dt><dd>{view.runId === null ? "—" : view.setsSaved}</dd>
        <dt>Bytes ในรอบนี้</dt><dd>{view.runId === null ? "—" : formatUiEvidenceBytes(view.bytesThisRun)}</dd>
        <dt>พื้นที่รวม / cap</dt><dd>{view.hasSnapshot && view.totalBytes !== null && view.totalCapBytes !== null
          ? `${formatUiEvidenceBytes(view.totalBytes)} / ${formatUiEvidenceBytes(view.totalCapBytes)}`
          : "—"}</dd>
        <dt>ข้ามตามเหตุผล</dt>
        <dd>{!view.hasSnapshot || Object.keys(view.skipCounts).length === 0
          ? "—"
          : Object.entries(view.skipCounts).map(([reason, count]) => `${reason}: ${count}`).join(" · ")}</dd>
        <dt>Topology class</dt><dd>{view.topologyClass ?? "—"}</dd>
        <dt>ข้อผิดพลาดล่าสุด</dt><dd>{view.lastError ?? "—"}</dd>
        <dt>Reports ที่ปฏิเสธ</dt><dd>{status.rendererReportsRejected}{status.rendererReportRejectionReason ? ` · ${status.rendererReportRejectionReason}` : ""}</dd>
        <dt>Config problem</dt><dd>{view.configProblem ?? "—"}</dd>
        <dt>Environment notice</dt><dd>{view.environmentNotice ?? "—"}</dd>
        {view.runBudgetReached && <><dt>สถานะรอบ</dt><dd>ถึงงบของรอบแล้ว</dd></>}
        {view.capReached && <><dt>สถานะพื้นที่</dt><dd>ถึงขีดจำกัดรวมแล้ว</dd></>}
      </dl>
      {actionMessage && <p role="status">{actionMessage}</p>}
      {error && !error.startsWith("UI_EVIDENCE_INTERVAL_") && <p role="alert">{error}</p>}
    </section>
  );
}
