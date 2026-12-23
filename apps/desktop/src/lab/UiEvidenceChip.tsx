import { useEffect, useState } from "react";
import { uiEvidenceChipModel } from "../shell/state";
import {
  labUiEvidenceStatus,
  setUiEvidenceReporterEnabled,
  tickUiEvidenceReporter,
} from "./labRuntime";
import { UI_EVIDENCE_REPORTER_PULSE_MS } from "./uiEvidenceReporter";
import { uiEvidencePanelView, type UiEvidenceStatus } from "./uiEvidenceModel";

// `standalone` is for pages without a status line (Overview): the chip brings its own wrapper, and only
// while there is something to show, so a Lab build with the feature off changes no layout.
export function UiEvidenceChip({ standalone = false }: { standalone?: boolean }) {
  const [status, setStatus] = useState<UiEvidenceStatus | null>(null);

  useEffect(() => {
    let active = true;
    const poll = async () => {
      tickUiEvidenceReporter();
      const next = await labUiEvidenceStatus();
      if (!active) return;
      if (next === null) return;
      setStatus(next);
      setUiEvidenceReporterEnabled(
        next.effective.enabled && next.service?.snapshot.enabled === true,
      );
    };
    void poll();
    const timer = window.setInterval(() => { void poll(); }, UI_EVIDENCE_REPORTER_PULSE_MS);
    return () => {
      active = false;
      window.clearInterval(timer);
      setUiEvidenceReporterEnabled(false);
    };
  }, []);

  if (status === null) return null;
  const view = uiEvidencePanelView(status);
  const model = uiEvidenceChipModel({
    enabled: status.effective.enabled,
    runBudgetReached: view.runBudgetReached,
    capReached: view.capReached,
    startProblemCode: view.startProblemCode,
  }, {
    enabled: "กำลังเก็บภาพหลักฐาน (Lab)",
    runBudgetReached: "ถึงงบของรอบหลักฐาน (Lab)",
    capReached: "ถึงขีดจำกัดพื้นที่หลักฐาน (Lab)",
    startProblem: (code) => `UI evidence: ${code}`,
  });
  if (model === null) return null;
  const item = (
    <li className="shell-status-item shell-status-item--ui-evidence" data-status-id="ui-evidence" data-variant={model.variant}
      title={model.label} aria-label={model.label}>
      <span className={`chip chip-${model.tone}`}>
        <span className="chip-glyph" aria-hidden="true" />
        <span className="shell-status-chip-text">
          <span className="shell-status-chip-label">{model.label}</span>
          <span className="shell-status-chip-short">Lab</span>
        </span>
      </span>
    </li>
  );
  if (!standalone) return item;
  return <div className="shell-status-line"><ul className="shell-status-items" aria-label={model.label}>{item}</ul></div>;
}
