import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

interface OrbProbeCounts {
  clicks: number;
  kept: number;
  lost: number;
  activations: number;
}

const EMPTY_COUNTS: OrbProbeCounts = { clicks: 0, kept: 0, lost: 0, activations: 0 };

export function OrbFocusProbeControls() {
  const [running, setRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [counts, setCounts] = useState(EMPTY_COUNTS);
  const [notice, setNotice] = useState<string | null>(null);
  const runningRef = useRef(false);
  const mountedRef = useRef(true);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<OrbProbeCounts>("orb-probe://counts", (event) => {
      setCounts(event.payload);
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    }).catch(() => {
      if (active) setNotice("รับสถานะ focus probe จาก host ไม่ได้");
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (!runningRef.current) return;
      runningRef.current = false;
      void invoke("orb_probe_stop").catch(() => {});
    };
  }, []);

  const start = async () => {
    if (busy || running) return;
    setBusy(true);
    setNotice(null);
    try {
      const result = await invoke<OrbProbeCounts>("orb_probe_start");
      if (!mountedRef.current) {
        void invoke("orb_probe_stop").catch(() => {});
        return;
      }
      runningRef.current = true;
      setCounts(result);
      setRunning(true);
    } catch (error) {
      if (mountedRef.current) setNotice(`เริ่ม probe ไม่สำเร็จ: ${String(error)}`);
    } finally {
      if (mountedRef.current) setBusy(false);
    }
  };

  const stop = async () => {
    if (busy || !running) return;
    setBusy(true);
    setNotice(null);
    try {
      const result = await invoke<OrbProbeCounts>("orb_probe_stop");
      runningRef.current = false;
      if (!mountedRef.current) return;
      setCounts(result);
      setRunning(false);
    } catch (error) {
      if (mountedRef.current) setNotice(`หยุด probe ไม่สำเร็จ: ${String(error)}`);
    } finally {
      if (mountedRef.current) setBusy(false);
    }
  };

  return (
    <section className="lab-orb-probe" aria-labelledby="orb-focus-probe-title">
      <h3 id="orb-focus-probe-title">ทดสอบการคงโฟกัสของ Dota</h3>
      <div className="lab-orb-probe-actions">
        <button type="button" disabled={busy || running} onClick={() => void start()}>
          เริ่มทดสอบโฟกัสปุ่มกลม
        </button>
        <button type="button" disabled={busy || !running} onClick={() => void stop()}>
          หยุดและสรุป
        </button>
      </div>
      <p className="lab-orb-probe-counts" role="status" aria-live="polite">
        {running ? "กำลังทดสอบ" : "หยุดแล้ว"} · คลิก {counts.clicks} · คงโฟกัส {counts.kept} · เสียโฟกัส {counts.lost} · activation {counts.activations}
      </p>
      {notice && <p className="lab-warn" role="alert">{notice}</p>}
    </section>
  );
}
