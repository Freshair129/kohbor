import { useEffect, useRef, useState } from "react";
import { OBJECTIVE_COPY, type Locale } from "./copy";
import { objectivePrefsGet, objectivePrefsPatch } from "./runtime";
import {
  OBJECTIVE_PREF_KEYS,
  parseObjectivePrefs,
  validateLeadTimeInputs,
  type ObjectiveId,
  type ObjectivePrefs,
} from "./objectivePrefs";
import { RiskTestCueSetting } from "./settings/RiskTestCueSetting";
import { SettingsPage, type SettingsPageProps } from "./settings/SettingsPage";
import { buildObjectiveLeadTimePayload, logUiState } from "./logs/frontend";

type LeadInputState = Record<ObjectiveId, [string, string]>;
function leadInputState(prefs: ObjectivePrefs): LeadInputState {
  return Object.fromEntries(OBJECTIVE_PREF_KEYS.map((id) => {
    const values = prefs.objectives[id].lead_s;
    return [id, [values[0]?.toString() ?? "", values[1]?.toString() ?? ""]];
  })) as LeadInputState;
}

/** Keeps the existing Settings import stable while the page owns its section navigation. */
export function ObjectiveSettings({ locale, ...pageProps }: SettingsPageProps) {
  return <SettingsPage {...pageProps} locale={locale} objectiveAlerts={<><ObjectiveAlertSettings locale={locale} /><RiskTestCueSetting locale={locale} /></>} />;
}

function ObjectiveAlertSettings({ locale }: { locale: Locale }) {
  const copy = OBJECTIVE_COPY[locale];
  const [prefs, setPrefs] = useState<ObjectivePrefs | null>(null);
  const [leadInputs, setLeadInputs] = useState<LeadInputState | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [leadErrors, setLeadErrors] = useState<Partial<Record<ObjectiveId, string>>>({});

  useEffect(() => {
    let active = true;
    void objectivePrefsGet()
      .then((value) => {
        if (!active) return;
        const parsed = parseObjectivePrefs(value);
        if (parsed) {
          setPrefs(parsed);
          setLeadInputs(leadInputState(parsed));
        } else setError(copy.loadFailed);
      })
      .catch(() => { if (active) setError(copy.loadFailed); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [copy.loadFailed]);

  async function applyPatch(request: Record<string, unknown>, preserveLeadDraft = false) {
    if (!prefs || saving) return;
    const previous = prefs;
    setSaving(true);
    setError(null);
    try {
      const updated = parseObjectivePrefs(await objectivePrefsPatch(request));
      if (!updated) throw new Error("OBJECTIVE_PREFS_INVALID");
      setPrefs(updated);
      if (!preserveLeadDraft) setLeadInputs(leadInputState(updated));
    } catch {
      setPrefs(previous);
      if (!preserveLeadDraft) setLeadInputs(leadInputState(previous));
      setError(copy.saveFailed);
    } finally {
      setSaving(false);
    }
  }

  async function changeEnabled(id: ObjectiveId, enabled: boolean) {
    setLeadErrors((current) => ({ ...current, [id]: undefined }));
    await applyPatch({ objectives: { [id]: { enabled } } }, true);
  }

  async function changeDiagnostic(enabled: boolean) {
    await applyPatch({ diagnostic_map_keys: enabled }, true);
  }

  async function saveLeadTimes() {
    if (!prefs || !leadInputs || saving) return;
    const next: Partial<Record<ObjectiveId, { lead_s: number[] }>> = {};
    const errors: Partial<Record<ObjectiveId, string>> = {};
    for (const id of OBJECTIVE_PREF_KEYS) {
      const result = validateLeadTimeInputs(leadInputs[id]);
      if (result.error) {
        logUiState("objective_lead_time_rejected", buildObjectiveLeadTimePayload({
          setting: id, reason: result.error, prefs_unchanged: true,
        }));
        errors[id] = result.error === "whole_seconds" ? copy.leadTimeWholeError
          : result.error === "duplicate" ? copy.leadTimeDuplicateError : copy.leadTimeRangeError;
      } else {
        if (result.values.join(",") !== prefs.objectives[id].lead_s.join(",")) next[id] = { lead_s: result.values };
      }
    }
    setLeadErrors(errors);
    if (Object.keys(errors).length > 0 || Object.keys(next).length === 0) return;
    await applyPatch({ objectives: next });
  }

  function changeLeadInput(id: ObjectiveId, index: 0 | 1, value: string) {
    setLeadInputs((current) => {
      if (!current) return current;
      const values: [string, string] = [...current[id]];
      values[index] = value;
      return { ...current, [id]: values };
    });
    setLeadErrors((current) => ({ ...current, [id]: undefined }));
  }

  if (loading) return <p className="objective-settings-message" role="status">{copy.loading}</p>;

  return (
    <section className="objective-settings" aria-label={copy.title}>
      {prefs && leadInputs ? (
        <>
          <table className="objective-settings-table">
            <thead>
              <tr>
                <th scope="col">{locale === "th" ? "วัตถุประสงค์" : "Objective"}</th>
                <th scope="col">{copy.leadTimeSlot(1)}</th>
                <th scope="col">{copy.leadTimeSlot(2)}</th>
                <th scope="col">{copy.leadTimeHelp}</th>
              </tr>
            </thead>
            <tbody>
              {OBJECTIVE_PREF_KEYS.map((id) => {
                const stored = prefs.objectives[id].lead_s;
                return (
                  <tr key={id}>
                    <th scope="row">
                      <label className="objective-setting-toggle">
                        <input type="checkbox" checked={prefs.objectives[id].enabled} disabled={saving}
                          onChange={(event) => void changeEnabled(id, event.currentTarget.checked)} />
                        <span>{copy[id]}</span>
                      </label>
                    </th>
                    {([0, 1] as const).map((index) => (
                      <td key={index}>
                        <label className="objective-setting-lead-cell">
                          <span className="sr-only">{copy.leadTimeSlot(index + 1)}</span>
                          <input type="number" inputMode="numeric" min={5} max={60} step={1}
                            aria-label={`${copy[id]} · ${copy.leadTimeSlot(index + 1)}`}
                            value={leadInputs[id][index]} disabled={saving}
                            onChange={(event) => changeLeadInput(id, index, event.currentTarget.value)} />
                        </label>
                      </td>
                    ))}
                    <td>
                      <div className="objective-setting-range">
                        <span>{copy.leadTimeHelp}</span>
                        <small>{stored.length === 0 ? copy.noLeadTimes : copy.savedLeadTimes(stored)}</small>
                        {leadErrors[id] && <span className="objective-settings-message" role="alert">{leadErrors[id]}</span>}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <div className="objective-settings-actions">
            <button type="button" className="objective-setting-save" disabled={saving} onClick={() => void saveLeadTimes()}>
              {copy.saveLeadTimes}
            </button>
            <small>{locale === "th" ? "เวลาเตือนที่แก้ไขจะมีผลหลังบันทึก" : "Edited lead times take effect after saving."}</small>
          </div>
          <label className="objective-setting-toggle objective-diagnostic-toggle">
            <input type="checkbox" checked={prefs.diagnostic_map_keys} disabled={saving}
              onChange={(event) => void changeDiagnostic(event.currentTarget.checked)} />
            <span>{copy.diagnosticMapKeys}<small>{copy.diagnosticHelp}</small></span>
          </label>
        </>
      ) : null}
      {error && <p className="objective-settings-message" role="alert">{error}</p>}
    </section>
  );
}
