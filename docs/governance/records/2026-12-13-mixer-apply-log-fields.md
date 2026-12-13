# MEDIA-009: mixer apply timing log fields allowed (DEC-MIXER-APPLY-LOG-20261213)

Status: **owner decision recorded; the requirement wording was confirmed by the owner on 2026-12-14** (chat answer "ตามที่แนะนำทั้งหมด" to the lead's question; it was an agent draft until then). On 2026-12-13 the owner answered "อนุญาตฟิลด์เพิ่ม ร่างแก้ MEDIA-009" (source: `coord:reports/2026-12-13-owner-answer-mixer-log-fields.md`, SHA-256 prefix `529fddee2f82`). The lead (an agent) drafted the wording below. It is not owner-confirmed text until the owner confirms it.

## Why

UI-011 requires a mixer change to be applied within 100 ms, and the native pass rules (P5) need start and end log lines to measure that. The T3 code adds two lines per slider or mute apply. MEDIA-009 said "Logs contain channel, executable base name and level only" and AC-MEDIA-009 required "only the permitted fields", so the new fields were outside the text. Reading the existing code the lead found that three existing fields (the muted flag, a failure `code`, a session count) were also outside a literal reading, so the amendment lists them.

## Decision

The owner allows the extra fields. Alternative not chosen: no extra fields, which would leave the 100 ms bound unmeasurable from the log.

## Amended text (draft)

MEDIA-009 now ends: "Logs contain channel, executable base name, level, muted state, a short failure code and a session count, and no other fields. In addition, each slider or mute apply writes two timing lines, apply_start and apply_done, that carry only a per-process request counter, the slot kind, the target kind (volume or mute), the outcome (ok or failed), a short fixed reason code, the elapsed milliseconds of the Core Audio call and the number of sessions changed; they carry no executable, process, window, device or session identifier and no path, and are written only when a user action applies a change, never on a timer or per frame."

AC-MEDIA-009 "logs contain only the permitted fields" now reads "logs contain only the fields this requirement permits (including the paired apply_start and apply_done lines, whose request counters pair every start with one done)".

## Not changed

No threshold changes. The 100 ms bound stays in UI-011 and no pass or fail logic is added: `elapsed_ms` measures only the host's Core Audio call, not the click, IPC, thread wait or what the owner hears. The pass-rules document keeps its P5 row until the code is merged. The T3 code is a separate change (branch `claude/mixer-apply-log-20261213`, commit `324f5f04`, not merged).

## Affected

`contracts/requirements.json`, `docs/requirements/SRS.md`, `acceptance/scenarios.feature` (regenerated with `tools/render_requirements.py`); the RTM is unchanged. Evidence for MEDIA-009 stays NOT_RUN. Rollback: restore the earlier sentence and AC text.
