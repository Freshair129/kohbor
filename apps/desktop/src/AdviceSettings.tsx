import { useMemo, useRef, useState } from "react";
import type { Locale } from "./copy";
import { voiceInvoke } from "./runtime";
import { ADVICE_COPY, ADVICE_MAX_CHARS, adviceView, createAdviceController, type AdviceState } from "./adviceModel";
import { logUiState } from "./logs/frontend";

/** Settings section: ask for manual advice (ADVICE-001). Text only; the answer is never stored or logged. */
export function AdviceSettings({ locale }: { locale: Locale }) {
  const copy = ADVICE_COPY[locale];
  const controller = useMemo(() => createAdviceController(voiceInvoke, (action) =>
    logUiState("command_failed", { surface: "advice", action })), []);
  const [question, setQuestion] = useState("");
  const [state, setState] = useState<AdviceState>(null);
  const [busy, setBusy] = useState(false);
  const token = useRef(0);

  async function ask() {
    if (busy) return;
    const mine = ++token.current;
    setBusy(true);
    setState(null);
    const next = await controller.request(question);
    if (mine !== token.current) return; // a newer ask or a cancel owns the screen
    setState(next);
    setBusy(false);
  }

  async function cancel() {
    token.current += 1;
    setBusy(false);
    setState({ kind: "reply", reply: { status: "cancelled", reason: "user_cancel" } });
    await controller.cancel();
  }

  const view = adviceView(state, locale);
  return (
    <section className="objective-settings advice-settings" aria-label={copy.title}>
      <h2>{copy.title}</h2>
      <p className="objective-settings-message">{copy.intro}</p>
      <label className="settings-field-row">
        <span>{copy.inputLabel}</span>
        <input type="text" value={question} maxLength={ADVICE_MAX_CHARS} placeholder={copy.placeholder}
          disabled={busy} onChange={(event) => setQuestion(event.currentTarget.value)} />
      </label>
      <div className="show-hotkey-actions">
        <button type="button" disabled={busy} onClick={() => void ask()}>{copy.askButton}</button>
        <button type="button" disabled={!busy} onClick={() => void cancel()}>{copy.cancelButton}</button>
      </div>
      {busy && <p className="objective-settings-message" role="status">{copy.working}</p>}
      {!busy && view.tone !== "idle" && (
        <p className="objective-settings-message" role={view.tone === "ready" ? "status" : "alert"} data-advice-tone={view.tone}>
          {view.answer !== null ? <><strong>{view.text}</strong><br />{view.answer}</> : view.text}
        </p>
      )}
    </section>
  );
}
