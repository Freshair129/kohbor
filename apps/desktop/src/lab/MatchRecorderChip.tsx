import { useEffect, useState } from "react";
import { matchRecorderChipModel, type MatchRecorderStatus } from "./matchRecorderModel";
import { labMatchRecorderStatus } from "./labRuntime";

const POLL_MS = 2_000;

// Same shape as the UI evidence chip: `standalone` is for pages without a status line.
export function MatchRecorderChip({ standalone = false }: { standalone?: boolean }) {
  const [status, setStatus] = useState<MatchRecorderStatus | null>(null);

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

  const model = matchRecorderChipModel(status);
  if (model === null) return null;
  const item = (
    <li className="shell-status-item shell-status-item--match-recorder" data-status-id="match-recorder"
      data-variant={model.variant} title={model.label} aria-label={model.label}>
      <span className="chip chip-warn">
        <span className="chip-glyph" aria-hidden="true" />
        <span className="shell-status-chip-text">
          <span className="shell-status-chip-label">{model.label}</span>
          <span className="shell-status-chip-short">{model.variant === "recording" ? "REC" : "บันทึก"}</span>
        </span>
      </span>
    </li>
  );
  if (!standalone) return item;
  return <div className="shell-status-line"><ul className="shell-status-items" aria-label={model.label}>{item}</ul></div>;
}
