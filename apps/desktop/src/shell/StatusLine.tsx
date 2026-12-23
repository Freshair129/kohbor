import type { ReactNode } from "react";
import type { ShellDestination, statusLineModel } from "./state";
import { useStatusFit } from "./statusFit";
import "./header.css";

type StatusLineModel = ReturnType<typeof statusLineModel>;

function statusChipText(item: StatusLineModel["items"][number]) {
  const separator = item.id === "gsi" || item.id === "capture"
    ? " · "
    : item.id === "phase" || item.id === "age"
      ? ": "
      : "";
  const separatorAt = separator ? item.label.indexOf(separator) : -1;
  if (separatorAt < 0) return { label: item.label, separator: "", detail: "" };
  return {
    label: item.label.slice(0, separatorAt),
    separator,
    detail: item.label.slice(separatorAt + separator.length),
  };
}

export function StatusLine({ model, label, hostLostMessage, onNavigate, trailingItem }: {
  model: StatusLineModel;
  label: string;
  hostLostMessage: string;
  onNavigate: (destination: ShellDestination) => void;
  // One extra list item rendered after the chips; only the Lab bundle passes one (UI evidence chip).
  trailingItem?: ReactNode;
}) {
  const lineRef = useStatusFit();
  const tooltip = model.hostLost ? hostLostMessage : model.items
    .map((item) => item.detail ? `${item.label} · ${item.detail}` : item.label)
    .join(" · ");
  return (
    <div ref={lineRef} className="shell-status-line" aria-label={label} title={tooltip}>
      <ul className="shell-status-items" aria-label={label}>
        {model.items.map((item) => {
          const text = statusChipText(item);
          const fullText = item.detail ? `${item.label} · ${item.detail}` : item.label;
          return (
            <li key={item.id} className={`shell-status-item shell-status-item--${item.id}`} data-status-id={item.id}
              title={fullText} aria-label={fullText}>
              <span className={`chip chip-${item.tone}`}>
                <span className="chip-glyph" aria-hidden="true" />
                <span className="shell-status-chip-text">
                  <span className="shell-status-chip-label">{text.label}</span>
                  {text.separator && <span className="shell-status-chip-separator">{text.separator}</span>}
                  {text.detail && <span className="shell-status-chip-detail">{text.detail}</span>}
                </span>
              </span>
            </li>
          );
        })}
        {trailingItem}
      </ul>
      {model.setupAction && <button type="button" className="shell-status-setup" title={model.setupAction.label}
        aria-label={model.setupAction.label} onClick={() => onNavigate(model.setupAction!.destination)}>
        <span className="shell-status-setup-label">{model.setupAction.label}</span>
      </button>}
    </div>
  );
}
