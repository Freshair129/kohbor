import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import markUrl from "./assets/brand/kohbor-rail-mark.svg";
import {
  initialOrbProbeState,
  orbProbeCounterText,
  reduceOrbProbeClick,
  type OrbProbeTarget,
} from "./orbProbeModel";
import "./orbProbe.css";

export function OrbProbePage() {
  const [state, setState] = useState(initialOrbProbeState);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen("orb-probe://activation", () => {
      setState((current) => ({ ...current, open: false }));
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    }).catch(() => {
      if (active) setNotice("ไม่สามารถรับสถานะ activation จาก host ได้");
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const click = (target: OrbProbeTarget) => {
    setState((current) => reduceOrbProbeClick(current, target));
    setNotice(null);
    void invoke("orb_probe_click", { target }).catch(() => {
      setNotice("บันทึกการคลิกกับ host ไม่สำเร็จ");
    });
  };

  return (
    <main className="orb-probe-root" aria-label="Lab focus probe">
      <button
        className="orb-probe-disc"
        type="button"
        tabIndex={-1}
        aria-label="Toggle fake focus probe panel"
        aria-expanded={state.open}
        onClick={() => click("orb")}
      >
        <img src={markUrl} alt="" draggable={false} />
      </button>
      {state.open && (
        <section className="orb-probe-panel" aria-label="Fake panel">
          <div className="orb-probe-actions">
            {(["a", "b", "c"] as const).map((target) => (
              <button key={target} type="button" tabIndex={-1} onClick={() => click(target)}>
                {target.toUpperCase()}
              </button>
            ))}
          </div>
          <p className="orb-probe-counter" aria-live="polite">{orbProbeCounterText(state.clicks)}</p>
          {notice && <p className="orb-probe-notice" role="status">{notice}</p>}
        </section>
      )}
    </main>
  );
}
