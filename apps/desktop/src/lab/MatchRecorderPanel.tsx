import { useEffect, useState } from "react";
import { commandErrorCode, enableMatchRecorder, type MatchRecorderStatus } from "./matchRecorderModel";
import { formatUiEvidenceBytes } from "./uiEvidenceModel";
import {
  labMatchRecorderOpenFolder,
  labMatchRecorderSet,
  labMatchRecorderStatus,
  labUiEvidenceSet,
  labUiEvidenceStatus,
} from "./labRuntime";

const POLL_MS = 1_000;

export function MatchRecorderPanel() {
  const [status, setStatus] = useState<MatchRecorderStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const poll = async () => {
      const next = await labMatchRecorderStatus();
      if (active && next !== null) setStatus(next);
    };
    void poll();
    const timer = window.setInterval(() => { void poll(); }, POLL_MS);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const change = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (!enabled) {
        setStatus(await labMatchRecorderSet(false));
        return;
      }
      const result = await enableMatchRecorder({
        evidenceStatus: labUiEvidenceStatus,
        evidenceSet: labUiEvidenceSet,
        recorderSet: labMatchRecorderSet,
      });
      setStatus(result.status);
      if (result.evidenceError !== null) {
        setError(`เปิดบันทึกแมตช์แล้ว แต่เปิดการเก็บภาพหลักฐานหน้าจอไม่สำเร็จ: ${result.evidenceError}`);
      }
    } catch (reason) {
      setError(commandErrorCode(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="lab-minimap-recorder lab-match-recorder" aria-labelledby="lab-match-recorder-title">
      <header className="lab-minimap-recorder-head">
        <div>
          <h3 id="lab-match-recorder-title">บันทึกทั้งแมตช์</h3>
          <p>บันทึกข้อมูลเกม (GSI) ของทุกเกมไว้ในเครื่องนี้เท่านั้น ไม่มีการอัปโหลด เก็บ match id ไว้เพื่อจับคู่กับ replay
            และตัด token, SteamID, account id, ชื่อผู้เล่น, ข้อความแชต และ wearables ออกก่อนเขียนลงดิสก์</p>
          <p>การเปิดปุ่มนี้จะเปิดการเก็บภาพหลักฐานหน้าจอ (UI evidence) ด้วย ภาพเต็มจอไม่ได้ถูกปิดบังข้อมูลและเก็บไว้ในเครื่อง
            การปิดปุ่มนี้หยุดเฉพาะการบันทึกแมตช์ สวิตช์ UI evidence คงเดิม</p>
        </div>
        {status?.recording && <span className="lab-minimap-recorder-indicator" role="status">กำลังบันทึกแมตช์ (Lab)</span>}
      </header>

      {status === null ? <p role="status">กำลังอ่านสถานะการบันทึกแมตช์…</p> : <>
        <label className="lab-minimap-recorder-toggle">
          <input type="checkbox" role="switch" checked={status.enabled} disabled={busy}
            onChange={(event) => void change(event.currentTarget.checked)} />
          <span>บันทึกทั้งแมตช์ และเก็บภาพหลักฐานหน้าจอ (Lab)</span>
        </label>
        <div className="lab-ui-evidence-actions">
          <button type="button" disabled={busy}
            onClick={() => { setError(null); void labMatchRecorderOpenFolder().catch((reason: unknown) => setError(commandErrorCode(reason))); }}>
            เปิดโฟลเดอร์
          </button>
        </div>
        <dl className="lab-ui-evidence-status">
          <dt>สถานะ</dt><dd>{!status.enabled ? "ปิด" : !status.running ? "เปิดอยู่แต่ยังไม่ทำงาน" : status.recording ? "กำลังบันทึก" : "รอเกม"}</dd>
          <dt>Capture id</dt><dd>{status.recording?.captureId ?? "—"}</dd>
          <dt>Packets ที่บันทึก / ขนาด</dt>
          <dd>{status.recording ? `${status.recording.packetsWritten} / ${formatUiEvidenceBytes(status.recording.bytes)}` : "—"}</dd>
          <dt>Packets ที่หลุดในรอบที่จบแล้ว</dt><dd>{status.packetsDropped}</dd>
          <dt>พื้นที่รวม / cap</dt>
          <dd>{status.totalBytes === null ? "—" : formatUiEvidenceBytes(status.totalBytes)} / {formatUiEvidenceBytes(status.totalCapBytes)}
            {` (ต่อแมตช์ ${formatUiEvidenceBytes(status.perRecordingCapBytes)})`}</dd>
          <dt>เหตุที่จบล่าสุด</dt><dd>{status.lastStopReason ?? "—"}</dd>
          <dt>ข้อผิดพลาดล่าสุด</dt><dd>{status.lastError ?? status.configProblem ?? "—"}</dd>
        </dl>
        {status.capReached && <p role="alert">พื้นที่บันทึกเต็มแล้ว ระบบหยุดเขียนและไม่ลบไฟล์เดิมให้</p>}
        {status.blocked !== null && <p role="alert">ไม่ได้บันทึกแมตช์ปัจจุบัน: {status.blocked}</p>}
      </>}
      {error !== null && <p role="alert">{error}</p>}
    </section>
  );
}
