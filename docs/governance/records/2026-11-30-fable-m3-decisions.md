> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-30-fable-m3-decisions.md` (sha256 of the original `bea078f6fb0cac911689d8033a05795df4de719cf1a6e18f9364f5d8436cc0f1`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Four M3 decisions made by Fable 5.2 on the owner's instruction (2026-11-30)

**Authority.** The product owner said "ให้ fable ตัดสิน". These are agent decisions made under that instruction. They are **not** owner approval and must never be recorded as `decided_by: product_owner`. Record them as `decided_by: "agent (Fable 5.2) on owner instruction 'ให้ fable ตัดสิน', 2026-11-30"`. AGENTS.md keeps changes to requirements, thresholds, rights and AGENTS.md itself with the owner, so section 5 lists the lines the owner must still confirm in their own words before the registry is edited.

**Method.** Read-only. Nothing in any git repository was changed; this file is the only output. Nothing was built, run or listened to.

**Snapshot.** `F:\kohbor-wt\integ` is on `feat/m3-close-1` at `64b3a2d1b0d8f2c0178f9a164ede0e7b9002500d` (the gap report was written at `f1f0062e` on `feat/game-data-ux`). Registry spec 0.3.6.

**Checked in code, not only in documents.**
- `crates/kohbor-risk/src/admission.rs`: `AUDIBLE_MISSING_GANK_APPROVED = false`; `DEFAULT_PLAYER_RELATIVE_GATE = true`; every inherited and proposed constant equals the spec 0.1.1 table; the 15 gate reasons are in the spec's order.
- `fixtures/risk-admission/index.json`: 45 fixtures (5 tables, 17 admit traces, 23 silent traces). Two `opt-b-*` traces set `PLAYER_RELATIVE_GATE = false` and admit at 12 000 ms with score 0.685826593.
- `apps/desktop/src-tauri/src/media/inventory.rs` `facts_from_table`: any `Lookup::Ready` binding becomes mapped + verified + prewarmed. No authorization check exists.
- Built-in packs `kohbor-banner-lab-vrzo-th-r5.zip` and `kohbor-banner-lab-nakom-r4.zip`: both bind `health_danger` to one 1 500 ms variant, audio `55bdf7534ddaa75ba84e673899fdb8a793ccd49ded779b3506839613972f0b56`. Neither binds `risk_alert` or `risk_revision`. `sniper-ult-r1` binds no critical event.
- `apps/desktop/src-tauri/src/intake.rs`: `EVENT_UNAVAILABLE = [FirstBlood]` only.
- `contracts/event-catalog.json`: `risk_alert` and `risk_revision` both have `critical_media_required: true`.

Not checked: that audio `55bdf753…` is the lab clip `lab-fable-health_danger`. The 2026-11-21 report says so and the duration matches (1 500 ms); I did not hash the lab source file.

---

## 1. DEC-RISK-DETAIL

**Decision.** Approve rules 1–9 and the 12 proposed numbers of RISK-ADMISSION-SPEC 0.1.1, unchanged, as provisional defaults. Take the middle path: the M3 product configuration is gate **B**, worded "enemies missing as a group"; gate **A** is the recorded target and turns on when a trusted own-position source is admitted.

**Values and text adopted.**
- All **[P]** values exactly as in spec section 12: `REAPPEAR_MIN_FRAMES 3`, `REAPPEAR_MIN_MS 500`, `HEADING_WINDOW_MS 1500`, `HEADING_MIN_SIGHTINGS 3`, `HEADING_MIN_SPAN_MS 500`, `HEADING_MIN_DISPLACEMENT 20`, `CENTER_DEADZONE 20`, `OWN_RESPAWN_GRACE_MS 5000`, `KILL_PARTICIPATION_WINDOW_MS 3000`, `COORD_MIN_MEMBERS 2`, `COORD_VANISH_WINDOW_MS 3000`, `COORD_RADIUS 120`, `COORD_HEADING_COS 0.5`, `COORD_MAX_AGE_MS 15000`, group ETA = minimum over members, `TOWARD_PLAYER_COS 0.5`, `PROXIMITY_RADIUS 250`. All **[I]** values stay as inherited. Section 14 interpretations are adopted with them.
- "Provisional" means: re-measured with the warning-quality harness (S6-5). A change may only make the cue stricter or follow a measurement taken before the change. No value is loosened after a failed run.
- **Gate.** The evaluator default stays `PLAYER_RELATIVE_GATE = true` and the 45 fixtures stay byte-identical. The S6-4 wiring passes `PLAYER_RELATIVE_GATE = false` explicitly as the M3 configuration. Both gate settings are already frozen by fixtures.
- **Wording under B.** Banner and any spoken or caption text: "ศัตรูหายเป็นกลุ่ม" / "Enemies missing as a group". The words "gank", "แกงค์", "ถอย" and "coming for you" are not used while gate B is active.
- **ETA under B.** The ETA is still computed (fixtures), but it is not shown or spoken while gate B is active: without a player-relative check there is nothing for it to be an arrival time at.
- **Switch to A.** When an own-position source is admitted with native evidence (GSI `hero.xpos/ypos` seen in a capture plus a map-bounds transform under DEC-GAME-DATA, or a certified own-icon detection), a recorded follow-up sets the gate to true. No number changes at the switch.
- **Critical for the UI-008 map frame.** Exactly one thing: an admitted `risk_alert`, meaning the evaluator returned `admit` after all 15 gates. The frame and the labelled banner enter the critical state in that same admission. They clear on the first of: `correction_would_admit` (`risk_revision`), `latch_cleared_silent`, an interruption or stale capture (the stale state takes over), or the group ageing past `COORD_MAX_AGE_MS` (15 000 ms after the last member vanished).
- **Not critical for the map frame:** `health_danger` (it keeps the critical strip under the banner, ALERT-001; it is not a map event), `enemy_missing`, the Danger Meter at any level, the anonymous-count `RiskEngine` `RiskAlert`, objective timers, and any score value by itself.

**Reasons.**
- The rules fail closed on every unknown input, which is the AGENTS.md rule; 23 silent traces pin it, and two independent implementations agree to 1e-6.
- Gate A has no input today. Choosing A alone would leave ALERT-003 silent with no path to evidence, on an unconfirmed GSI field.
- Gate B satisfies ALERT-003 as written ("coordinated multi-enemy evidence"). The group-vanish wording makes the cue a true statement of what was observed, not a claim about intent.
- Keeping the default at A and setting B at the wiring site avoids regenerating frozen fixtures.
- Tying the map frame to the audible admission keeps one definition of "critical". The anonymous rule fires in 19 of the 23 traces that must stay silent, so it cannot drive a critical state.

**Unblocks.** DEC-RISK-DETAIL can close. ALERT-002 registry refs and synthetic registration; S6-4 wiring; ALERT-004 and ALERT-005 wiring; UI-008 critical-frame implementation and synthetic tests; the S6-5 harness has a fixed rule to score.

**Does not settle.**
- Flipping `AUDIBLE_MISSING_GANK_APPROVED` to true. The review text reserves that for the owner's word. I leave it false.
- Certified enemy identity (VISION-003, QUALITY-004, DEC-MODELS). Without it no cue can be admitted in a real match, so live evidence for ALERT-003/004/005 and the live part of UI-008 stays NOT_RUN. Under the strict M4a reading this remains the longest pole. This decision does not shorten it.
- Any change to the inherited formula (the ~8 s latency).

**Risks.**
- Gate B will produce cues about groups far from the player. QUALITY-005 (≤1 false high-danger alert per 30 min) measures this. If it fails, the remedy is a stricter rule or gate A, never a looser threshold.
- The numbers are desk values. The heading rule needs about 2 fps of sightings; the real rate is not measured.
- Deaths the player took no part in, illusions and invisibility still look like a group vanish.
- `media_unready` and mute block the admission, so the critical frame is also absent then. That matches "one admission" but means a muted player gets no critical frame. Flag for a later look.
- No second review of spec 0.1.1 after the five Terra fixes.

---

## 2. Critical-media clip list and readiness semantics

**Decision.** Change the clip list: critical cues use the lab's original non-voice sound effects, not announcer voice clips. "Ready" requires an authorized SHA-256 list, not verification alone.

**Values and text adopted.**

| Event | Adopted | Identity | State |
| --- | --- | --- | --- |
| `health_danger` | lab SFX `lab-fable-health_danger` (1 500 ms, onset 0 ms) | audio SHA-256 `55bdf7534ddaa75ba84e673899fdb8a793ccd49ded779b3506839613972f0b56`, already in both built-in packs | authorized |
| `risk_alert` | lab SFX `lab-fable-risk_alert` (1 600 ms, onset 0 ms), audio only | SHA-256 to be read from the lab file when the list is written | authorized by clip id; hash pending |
| `risk_revision` | none | — | unmapped; readiness for the risk pair stays not ready |

- Rejected: `vrzo-en-0027` (health), `vrzo-en-0003` (risk alert), `vrzo-en-0025` "out." (revision), and every cloned or F5-TTS clip.
- The lab `risk_alert` banner text "อันตราย ถอยก่อน" is **not** adopted. It contradicts the decision-1 wording. Bind the audio without that visual (DEC-PACK-AUDIO-OPTIONAL-VISUAL) or rebuild the visual with "ศัตรูหายเป็นกลุ่ม".
- `risk_revision` needs a new original non-voice "all clear" effect from the same lab family. Until one exists and is listened to, it stays unmapped. The "out." clip is not a stand-in.
- No trimming of leading silence is needed; the adopted effects start at 0 ms.
- **Readiness.** A critical event is ready only when its bound audio SHA-256 is in an authorized list. Proposed contract: `contracts/critical-media-authorized.json`, entries `{event_id, audio_sha256, clip_id, authorized_on, authorized_by, decision}`. `facts_from_table` compares the bound audio hash with the list. A verified binding that is not on the list reports not ready with a distinct reason (proposed `MEDIA_UNAUTHORIZED`; the contract owner picks the final code).
- This amends DEC-CRITICAL-MEDIA in one point: for critical cues the source is the lab's original effects, not the announcer packs. It is the "new decision" that the 2026-11-21 report said a non-voice cue needs.

**Reasons.**
- QUALITY-001 allows p50 ≤250 ms and no sample above 300 ms. The voice candidates carry about 110 ms of leading silence; the effects carry none. Choosing them protects the threshold without touching it.
- No voice clip says the critical meaning; ALERT-007 forbids an unrelated clip. A plain alarm with a labelled banner claims nothing it cannot back.
- A safety cue should not sound like the announcer. "Haiyaaa" and "เซอร์ไพร์ส" can be heard as celebration.
- The health effect is what both shipped packs already play, so the owner's running app does not change and readiness becomes truthful in place.
- Verified is not authorized. Today any installed pack that binds `health_danger` makes readiness say ready, which contradicts the decision's own rule and AGENTS.md ("fabricated readiness").

**Unblocks.** ALERT-007 can be closed against a named clip and hash; gap-report step 2.1.11 (authorization gate) has a decision; `health_danger` evidence in a match counts once the gate is in; the `risk_alert` media half of ALERT-003 is named.

**Does not settle.**
- Nobody has listened to these sounds to judge them. Taste is the owner's.
- The origin of the lab effects (who made them, with what tool or samples) is not documented in what I read. That is a rights question and stays with the owner.
- The `risk_alert` hash and the missing `risk_revision` effect.
- The AGENTS.md real-person-voice line is untouched by this decision; it still applies to the announcer packs themselves, which the owner has accepted as their risk.
- QUALITY-001 acoustic measurement stays NOT_RUN.

**Risks.**
- The authorization gate changes readiness for any pack that binds a different critical clip: it will say not ready. Whether an authorized built-in clip should serve critical events whatever pack is active is a separate design question.
- Adding a reason code and a contract file is a contract change and needs the integration owner.
- Until `risk_revision` has an effect, the audible risk pair cannot become ready even after identity is certified.
- If the owner prefers a voice for these cues, this decision reverses cleanly: only the authorized list changes.

---

## 3. UI-004 / UI-005 versus UI-002 / UI-017

**Decision.** Retire UI-004 and UI-005 as superseded by DEC-SESSION-MONITOR. Keep both IDs, replace their text, and move their safety rules into UI-017. The drafted amendment needs three fixes, applied below.

**Text adopted** (the lead applies it to `SRS.md` and `contracts/requirements.json` together, after the owner confirms; see section 5).

- **UI-004 statement:** "Retired 2026-11-30: superseded by DEC-SESSION-MONITOR. Card layout is governed by UI-002 and UI-017 (full replay-card structure; unknown values as em dashes or dashed slots). No behavior is required under this ID."
  Acceptance: "No separate check; covered by AC-UI-002 and AC-UI-017."
- **UI-005 statement:** "Retired 2026-11-30: superseded by DEC-SESSION-MONITOR. Live has no inspector or side panel (UI-002); value ownership and source fencing are governed by UI-017. No behavior is required under this ID."
  Acceptance: same pattern.
- **UI-017 failure behavior, append:** "Cooldown zero is not proof of castability; passive, unlearned, unknown and stale remain distinct. No value is inferred from account or premium status. An unknown slot is a dash or a dashed slot, never a question-mark tile. A value is bound to a card only when its session, slot and identity all match; data from an unverified unit is never shown."
- **DECISION-LOG, DEC-SESSION-MONITOR, append:** "Amended 2026-11-30: also supersedes UI-004 and UI-005. Decided by an agent (Fable 5.2) on the product owner's instruction 'ให้ fable ตัดสิน'; owner confirmation: <owner's line and date>."

Fixes to the draft:
1. The draft says "Retired … by the product owner". An agent decided this. The text above does not claim the owner; `basis` becomes `owner_decision` / `DEC-SESSION-MONITOR` only once the owner's confirming line is recorded.
2. The draft dropped two UI-004/UI-005 safety rules: "no question-mark tiles" and "selection fenced by session/slot/identity". Both are now in the UI-017 append.
3. The draft did not list the follow-on edits: UI-006 Escape order loses its inspector step; `docs/design/UX-SPEC.md` section 5 and lines 184–185, 244; `docs/product/USE-CASES.md` lines 170–174; diagram DGM-017. Mermaid source and image change together.

**Reasons.**
- UI-002 and UI-017 are later owner decisions, are implemented, and are what the owner sees today.
- The two pairs cannot both hold: "omit rows" against "full structure with dashed slots"; "inspector" against "no side panel in any phase".
- Keeping UI-004/005 would undo part of DEC-SESSION-MONITOR and reopen native and live evidence for four requirements.
- Their value was the safety rules, and those survive in UI-017.
- With no certified enemy identity there is nothing an inspector could truthfully show about an enemy.

**Unblocks.** UI-004 leaves blocked-by-decision and UI-005 leaves missing; both close with UI-002 and UI-017 evidence. UI-006 scope shrinks to the Live and overlay Escape order that exists.

**Does not settle.**
- A requirement change is the owner's under AGENTS.md. This needs the owner's own confirming line.
- A requirement change means a spec version above 0.3.6, and `contracts/evidence.schema.json` pins `spec_version` to "0.3.6" as a constant. The integration owner must plan the bump with the schema and existing receipts.
- AC-UI-004 mentioned per-card "visibility/age". I did not carry it over: no admitted per-hero visibility source exists. If the owner wants it later it is a new requirement.
- The Base/Pro inspector entitlement text in UX-SPEC is product scope and is the owner's call.

**Risks.** A half-applied amendment (SRS without the JSON, or without UX-SPEC and USE-CASES) leaves a new mismatch. Apply as one change and run `python tools/gate.py`.

---

## 4. DEC-EVENT-AUDIO

**Decision.** Approve as proposed. No further capture corpus is required first. `first_blood` stays unavailable until a capture shows first blood credited to the player.

**Values and text adopted.**
- EVENT-AUDIO-SPEC and `contracts/event-catalog.json` as they stand: the catalog, ordinary arbitration, the five-class priority and preemption matrix, outcome reason codes, WAV/WebM profiles with the decode probe, install contracts, and the 2026-11-19 queue and log rule.
- **Correction to the question as asked.** E-2 is not unavailable. The spec records E-2 as confirmed from capture (pre-game, live and post-game transitions seen), and the code agrees: `EVENT_UNAVAILABLE` holds only `FirstBlood`. `match_started` and `match_ended` stay available.
- Evidence boundary, recorded with the approval: E-3 confirmed to streak tier 4 (116 960 comparisons, 0 differences); E-4 confirmed for single and double kills; not covered: triple kill and multi-kill tiers 3–5, streak tiers 5–10, a gap near 18 000 ms. Those tiers run on the same rule and stay enabled. No PASS is claimed for them until a capture covers them.
- `first_blood` (E-1): the negative case was captured, the positive case was not. It stays in `EVENT_UNAVAILABLE` and in the runtime `events.unavailable` report.

**Reasons.**
- The decision's own closure rule allows it: "capture corpus confirming E-1/E-2 (or affected events left unavailable)".
- Waiting for a first-blood capture would hold all of M2 exit for one rare event that is already reported unavailable.
- The owner already acknowledged the parts that involve taste and policy: mute semantics, ranks, tiers, Dota 2 alignment, queue rule.
- The code already runs on this specification in the owner's matches; approval records the state, it does not change behavior.
- Unavailable is reported as unavailable; nothing is filled in.

**Unblocks.** M2 exit items named in the decision; MEDIA-001..003 and MEDIA-005 lose their open-decision dependency and need only native evidence.

**Does not settle.**
- `first_blood` availability; it needs an owner match where the player draws first blood.
- Captures for the higher tiers.
- Pack content, rights and licences: untouched.
- DEC-PACK-CRYPTO and the acoustic evidence class.

**Risks.** A higher tier may behave differently from the rule in a real match (for example a triple kill across an 18 s edge). The log already records `clip_played` with event and tier, so a mismatch is detectable against a recording.

---

## 5. What the owner must still confirm personally

1. **This delegation, in one line**, so the registry can cite it. Suggested: "ยืนยันตามที่ Fable ตัดสินทั้ง 4 ข้อ" or name the items you reject.
2. **Requirement change** (decision 3): retiring UI-004/UI-005 and the UI-017 append. Owner-only under AGENTS.md.
3. **Threshold values** (decision 1): the 12 numbers as provisional defaults, and gate B with the "missing as a group" wording.
4. **The audible switch**: `AUDIBLE_MISSING_GANK_APPROVED` stays false until you say so.
5. **Listening**: the two lab effects, before they are called your choice. And the origin of those effects (rights).
6. **Amending DEC-CRITICAL-MEDIA** from "announcer-pack clips" to "lab original effects" for critical cues.
7. **Strict M4a still stands blocked** by certified enemy identity (about 25 recorded matches with labels), QUALITY-001 acoustic, QUALITY-003 FPS tool, QUALITY-004 and QUALITY-005. None of the four decisions removes those.

---

## สรุปสำหรับเจ้าของ (ภาษาไทย)

1. **กติกาเตือนศัตรูหาย:** อนุมัติกติกา 1–9 และตัวเลข 12 ตัวตามร่างเดิม เป็นค่าเริ่มต้นชั่วคราว ไม่แก้ตัวเลขใด
2. ใช้ทางสายกลาง: เปิดแบบ B ก่อน ใช้คำว่า "ศัตรูหายเป็นกลุ่ม" ห้ามใช้คำว่าแกงค์หรือถอย และไม่แสดง ETA จนกว่าจะเปลี่ยนเป็นแบบ A เมื่อมีตำแหน่งเราที่เชื่อถือได้
3. กรอบแผนที่สีวิกฤต (UI-008) ขึ้นเฉพาะเมื่อ `risk_alert` ผ่านครบทุกด่านเท่านั้น เลือดลดฮวบ, enemy_missing และ Danger Meter ไม่นับ
4. **เสียงเตือนสำคัญ:** เปลี่ยนรายการ ใช้เสียง SFX ต้นฉบับของ lab แทนเสียงพากย์ เพราะเริ่มดังทันที (คลิปพากย์เงียบหัว ~110 ms) และไม่มีคลิปพากย์ที่ความหมายตรง
5. `health_danger` = เสียงบี๊ปที่อยู่ในแพ็กทั้งสองอยู่แล้ว (แอปคุณไม่เปลี่ยน) · `risk_alert` = ไซเรนของ lab แต่ไม่ใช้แบนเนอร์ "ถอยก่อน" · `risk_revision` ยังไม่มีเสียงที่เหมาะ ปล่อยว่างไว้
6. "พร้อม" ต้องผ่านรายการ SHA-256 ที่อนุมัติแล้ว ไม่ใช่แค่ไฟล์ผ่านการตรวจ
7. **UI-004/UI-005:** ปลดเพราะถูก DEC-SESSION-MONITOR แทนที่ ย้ายกฎความปลอดภัยไปไว้ใน UI-017 และแก้ร่างเดิม 3 จุด (ไม่อ้างว่าเจ้าของเป็นคนปลด, เก็บกฎที่ร่างทำหาย, ระบุเอกสารที่ต้องแก้ตาม)
8. **DEC-EVENT-AUDIO:** อนุมัติตามที่เสนอ ไม่ต้องรอ capture เพิ่ม `first_blood` ยังใช้ไม่ได้ต่อไป ส่วน E-2 ยืนยันแล้วตั้งแต่ 2026-11-12 (เริ่ม/จบแมตช์ใช้ได้อยู่แล้ว)
9. ทั้งหมดนี้เป็นการตัดสินของ agent ตามคำสั่งคุณ ไม่ได้บันทึกว่าเป็นการอนุมัติของคุณ
10. **สิ่งที่คุณต้องยืนยันเอง:** (ก) ยืนยันการมอบหมายนี้หนึ่งบรรทัด (ข) การแก้ข้อกำหนด UI-004/005 (ค) ตัวเลขและแบบ B (ง) การเปิดสวิตช์เสียงแกงค์ (จ) ฟังเสียง SFX สองเสียงและยืนยันที่มา
11. ยังไม่มีใครฟังเสียงเหล่านี้ และผมไม่ได้ตรวจ hash ของไฟล์ lab ต้นทางเอง
12. **M4a แบบเข้มยังติดอยู่** ที่การระบุตัวศัตรู (ต้องมีแมตช์บันทึก ~25 แมตช์พร้อมป้ายกำกับ), การวัดเสียง, FPS และคุณภาพคำเตือน การตัดสินสี่ข้อนี้ไม่ได้ปลดส่วนนั้น
