# Owner answers on critical-media readiness and DEC-VISUALS for the M4a demo (2026-12-13)

Status: **owner answers recorded; nothing is closed.** The owner answered a 14-question page on 2026-12-13 and pasted the sheet into the chat (source: `coord:reports/2026-12-13-owner-answers-critical-media-visuals.md`, SHA-256 prefix `1e40e06df9ee`). Recorded by the lead (an agent); the readings below are the lead's. Two questions are unanswered and stay undecided. This record approves no screen, no token value and no clip, and it does not close DEC-VISUALS or DEC-CRITICAL-MEDIA.

Context: gate A8 of the confirmed demo criteria (`docs/governance/records/2026-12-13-m4a-demo-acceptance-criteria.md`) needs the critical-media readiness and the DEC-VISUALS parts that the demo screens use to be settled before the evidence match.

## A. Critical-media readiness

| Q | Owner answer | Reading |
| --- | --- | --- |
| CM1 | Yes, as proposed | In the demo the only critical audio cue is `health_danger` (authorised, SHA-256 prefix `55bdf753` in `contracts/critical-media-authorized.json`). `risk_alert` (no SHA authorised) and `risk_revision` (unmapped) are shown as not available; no audible missing-gank cue is claimed. This restates the existing authorisation; it authorises nothing new. |
| CM2 | Answered 2026-12-14: only `health_danger` (the objective tones are judged separately by the owner's ear in the match) | The owner's earlier words "ฟังแล้วใช้ได้" (2026-12-02) are scoped to `health_danger`; the objective tones of criteria row B3 are not covered by them. Source: the owner's chat answer "ตามที่แนะนำทั้งหมด" to the lead's question, 2026-12-14. |
| CM3 | Yes | In the frozen build the owner opens the app, reads the Readiness row for the critical media and tells the lead. If it is not "ready", the match does not start. The lead never marks this row from a log line alone. |

## B. DEC-VISUALS, the parts the demo screens use

| Q | Owner answer | Reading |
| --- | --- | --- |
| V1 | Measure on the owner's machine first | `minimum_caption_px` (12, `needs_measurement`) stays unmeasured. The lead prepares a measurement list; the owner reports the result. Not yet done. |
| V2 | Measure on the owner's machine first | `minimum_interactive` (44, `needs_measurement`) likewise. Not yet done. |
| V3a, V3b, V3c, V3d, V3f | Wants to see them in the rehearsal first, then will say | Pixel approval is **not given** for the Overview, Live, post-game, overlay and orb/mixer-panel screens. The owner decides after seeing them. |
| V3e | Answered 2026-12-14: wants to see it in the rehearsal first, then will say | Same as V3a to V3d and V3f: pixel approval of the second-monitor deck is **not given** yet; the owner decides after seeing it in the rehearsal. Source: the owner's chat answer "ตามที่แนะนำทั้งหมด", 2026-12-14. |
| V4 | Measure with pass rules P11 and P12 in the native round (Lab exe) before the live build is frozen | Safe-area is closed by measurement in the native round, not by eyes and not in the live match (P11 and P12 are the approved screenshot procedure and positive-area intersection rule in `docs/quality/NATIVE-EVIDENCE-PASS-RULES.md`). This removes the conflict between gate A8 (safe-area closed before the match) and row B9 (no protected-area measurement in the live match): A8 is met in the native round, B9 stays an eyes judgement in the live match. |
| V5 | One rehearsal before the freeze: look at the screens, approve, measure, then freeze and play the real match | Order of work. The freeze comes after the rehearsal and after V1 to V4; the live match comes after the freeze. |
| V6 | Record it when V1 to V4 are complete | No scoped amendment of DEC-VISUALS is recorded now. DEC-VISUALS stays open; the scoped amendment waits for V1, V2, V3 and V4. |

## Limits the lead notes (not decisions)

- **Safe-area receipt and the exe.** A native receipt is valid only for the exact exe SHA-256 it was taken on. The V4 measurement is taken on the Lab exe; the live match uses a different, plain build. The answer therefore establishes the overlay safe-area for the Lab exe; for the plain build it holds only as far as the owner accepts that the overlay layout code is the same. This is for the owner to confirm; it is not decided here.
- **Order dependency.** V3 approvals can only come after the rehearsal (V5), and the rehearsal needs the V1 and V2 measurement list. The lead owes the measurement list; it is not written.
- **Still open for A8 and the demo:** V1, V2, the V3 approvals, the V4 measurement, the critical-media Readiness check in the frozen build (CM3), and the live date with the frozen commit.
- Logo, mascot and rights stay open until before public release; `risk_alert` SHA authorisation and the rights question about the lab effects are not touched.
