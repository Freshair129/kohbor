import { useEffect, useMemo, useState } from "react";
import type { Locale } from "./copy";
import { Dialog } from "./shared/Dialog";
import { voiceInvoke } from "./runtime";
import {
  createVoiceController, describeVoiceError, voiceChip, VOICE_COPY, type PttReply, type VoiceStatus,
} from "./voiceModel";

const DEFAULT_PTT = "Ctrl+Alt+V";

/** Settings section: voice status chip, microphone consent with disclosure, and the push-to-talk switch. */
export function VoiceSettings({ locale }: { locale: Locale }) {
  const copy = VOICE_COPY[locale];
  const controller = useMemo(() => createVoiceController(voiceInvoke), []);
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const [ptt, setPtt] = useState<PttReply | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadFailed, setLoadFailed] = useState(false);
  const [saving, setSaving] = useState(false);
  const [disclosure, setDisclosure] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function reload() {
    const next = await controller.load();
    setStatus(next.status);
    setPtt(next.ptt);
    setLoadFailed(next.status === null && next.ptt === null);
  }

  useEffect(() => {
    let active = true;
    void controller.load().then((next) => {
      if (!active) return;
      setStatus(next.status);
      setPtt(next.ptt);
      setLoadFailed(next.status === null && next.ptt === null);
      setLoading(false);
    });
    return () => { active = false; };
  }, [controller]);

  async function applyConsent(enabled: boolean, accepted: boolean) {
    if (saving) return;
    setSaving(true);
    setError(null);
    const result = await controller.setConsent(enabled, accepted);
    if (result.kind === "needs_disclosure") setDisclosure(true);
    else if (result.kind === "error") setError(`${copy.saveFailed} ${describeVoiceError(result.reason, locale)}`);
    else setDisclosure(false);
    await reload();
    setSaving(false);
  }

  async function applyPtt(enabled: boolean) {
    if (saving) return;
    setSaving(true);
    setError(null);
    const result = await controller.setPtt(enabled, ptt?.binding ?? DEFAULT_PTT);
    if (result.kind === "error") setError(`${copy.saveFailed} ${describeVoiceError(result.reason, locale)}`);
    await reload();
    setSaving(false);
  }

  if (loading) return <p className="objective-settings-message" role="status">…</p>;

  const chip = voiceChip(status, locale);
  const consent = status?.mic_consent === true;
  const pttStatus = !ptt ? copy.chipUnknown : !ptt.enabled ? copy.pttOff : ptt.registered ? copy.pttActive : copy.pttInactive;

  return (
    <section className="objective-settings voice-settings" aria-label={copy.title}>
      <h2>{copy.title}</h2>
      <p className="objective-settings-message">{copy.intro}</p>
      <p className="objective-settings-message" role="status" data-voice-tone={chip.tone}>
        {copy.statusLabel}: <strong>{chip.text}</strong>
        {chip.detail ? <><br /><small>{chip.detail}</small></> : null}
      </p>
      {loadFailed && <p className="objective-settings-message" role="alert">{copy.loadFailed}</p>}
      <label className="objective-setting-toggle">
        <input type="checkbox" checked={consent} disabled={saving || status === null}
          onChange={(event) => {
            if (event.currentTarget.checked) setDisclosure(true);
            else void applyConsent(false, false);
          }} />
        <span>{copy.consentToggle}<small>{consent ? copy.consentOn : copy.consentOff} · {copy.withdrawHint}</small></span>
      </label>
      <label className="objective-setting-toggle">
        <input type="checkbox" checked={ptt?.enabled === true} disabled={saving || ptt === null}
          onChange={(event) => void applyPtt(event.currentTarget.checked)} />
        <span>{copy.pttToggle}<small>{copy.pttHelp}</small></span>
      </label>
      {ptt && (
        <p className="objective-settings-message" role="status">
          {copy.pttCurrent}: <kbd>{ptt.binding}</kbd> · {pttStatus}
        </p>
      )}
      {ptt?.error_code && !error && (
        <p className="objective-settings-message" role="alert">{describeVoiceError(ptt.error_code, locale)}</p>
      )}
      {error && <p className="objective-settings-message" role="alert">{error}</p>}
      {disclosure && (
        <Dialog title={copy.disclosureTitle} closeLabel={copy.close} onClose={() => setDisclosure(false)}>
          <ul>{copy.disclosurePoints.map((point) => <li key={point}>{point}</li>)}</ul>
          <div className="show-hotkey-actions">
            <button type="button" disabled={saving} onClick={() => void applyConsent(true, true)}>{copy.accept}</button>
            <button type="button" onClick={() => setDisclosure(false)}>{copy.decline}</button>
          </div>
        </Dialog>
      )}
    </section>
  );
}
