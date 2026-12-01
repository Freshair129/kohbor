> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-22-cr-ingame-topbar-cv.md` (sha256 of the original `b23f77390d1928fec7b633b0001c6eb2d3bce7b354dbdd3e41905bc3c5a763f1`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Change request draft: in-game top-bar CV (alive/dead, respawn number, hero identity)

Status: OWNER-APPROVED 2026-11-22 (all recommendations in section 7 accepted). The owner's verbatim answer, "ตามที่แนะนำทั้งหมด", was relayed by the coordinating session local_e6af3702 and recorded here by an agent. The answers are listed in section 9. The ready-to-apply spec proposal is `F:\kohbor-coord\reports\2026-11-22-topbar-spec-proposal.md`. Implementation is blocked on the owner frames (section 9, Q6).
Author: read-only side session of local_e6af3702. Date: 2026-11-22.
No code, no repository writes, no ledger claim. Repository read at `F:\kohbor` on branch `fix/orb-click-through` (HEAD 20777e3) and the unmerged risk branch `claude/risk-fixtures-ef2f23` (commit 015129b, read only).

## 0. Short answer to the owner's question

- **Draft phase: done.** Draft Bar 5a (mirror strip) and 5b (hero identification) shipped in #64 under DEC-DRAFT-BAR (`docs/design/DRAFT-BAR-SPEC.md` 1.2.0). Native accuracy on real draft frames is still not measured.
- **In-game phase: not built and not in scope.** DRAFT-BAR-SPEC §3 says the draft bar "stays off in PRE_GAME and later". DEC-DRAFT-BAR's lead conditions say the capture phase gate lets this second consumer run "only in the draft phases". The code matches: `draft_epoch()` in `apps/desktop/src-tauri/src/capture_host.rs:3263` returns an epoch only for `GamePhase::Draft`.
- **The gap is real.** The risk admission draft says so explicitly: "No admitted source tells Kohbor that an enemy hero died: the minimap cannot tell death from fog, and the player GSI carries no enemy roster" (`docs/design/RISK-ADMISSION-SPEC.md` 0.1.1 §5.2, branch `claude/risk-fixtures-ef2f23`, not approved). Today the only proxy is the player's own kills and assists within ±3 s, and deaths the player took no part in are a known false-positive source (§9).

The game draws the in-game top bar for every player, and enemy death state on it is public. Reading it does not conflict with DATA-005 ("enemy visibility and positions shall derive only from admitted visible capture data"), provided admission rules exist. This makes it a scope extension, not a policy exception.

## 1. Sources read

AGENTS.md; docs/product/PRD.md (scope table, PN-002, out-of-scope list); docs/requirements/SRS.md DATA-002, DATA-005, VISION-001/002/004, ALERT-001..006, QUALITY-005; docs/governance/DECISION-LOG.md DEC-DRAFT-BAR, DEC-RISK-DETAIL, DEC-MODELS, DEC-RESOURCE-BUDGET (by reference in the card); docs/design/DRAFT-BAR-SPEC.md 1.2.0; docs/domains/vision-risk/CARD.md (card_version 1, verified at 0997546, older than the Draft Bar and MVP-1 work, so treat as partly stale); `capture_host.rs` (cycle loop around lines 1780-1900, `capture_draft` at 2454, `game_phase_allows_capture` at 3259, `draft_epoch` at 3263); RISK-ADMISSION-SPEC 0.1.1 §5, §9 (unmerged branch); contracts/event-catalog.json (`hero_death` is own-death only, from `player.deaths`); sibling notes `risk-detail-handover.md` and `objective-timers-requirement-draft.md`.

## 2. Proposed consumer (proposed new requirement id: VISION-TOPBAR-001)

**Scope:** proposed explicit extension (owner sets the scope) · **Priority:** proposed P1 · **Basis:** owner request 2026-11-22 · **Domain:** vision-risk (capture host route plus a new in-memory module next to `draft_bar.rs`)

While GSI says GAME_IN_PROGRESS (`GamePhase::Live`) and is fresh, the host reads the ten in-game top-bar portrait boxes from the same duplicated DXGI frame that the minimap consumer uses. For each slot it publishes an in-memory observation:

| Field | Values | Source | Class |
| --- | --- | --- | --- |
| `slot` | radiant 0-4, dire 0-4 | fixed geometry | structural |
| `life_state` | `alive` / `dead` / `unknown` | portrait saturation and luminance against the slot's own recent alive baseline | **observed** (screen) |
| `respawn_s` | integer seconds / `unknown` | digit templates on the timer area of a dead slot (see 2.2) | **observed** (screen), only when read |
| `hero_id` | hero id / `unknown` | 5b-style matching against references built at runtime | **observed** (screen) |
| `confidence` | per field, 0..1 | matcher | internal, never shown as a probability |
| `observed_at_ms`, `frame_generation`, `session_epoch` | | host clock and capture fence | provenance |

### 2.1 Alive or dead

- Classical method: per-slot mean saturation and luminance over the portrait box. A slot is `dead` only when the portrait is clearly desaturated compared to its own alive baseline, for N consecutive frames (proposed N = 3, a [P] desk number). It is `alive` only when clearly saturated for N frames. Anything between, any frame that fails the structural check, or any slot without a baseline is `unknown`.
- Things that can also grey or alter a portrait and must not read as `dead`: a disconnected or abandoned player, a hero that is not yet picked or loaded, the top bar hidden or covered by a game panel (scoreboard, shop) or by our own overlay, and game spectator or replay views. The design must list each one, and the owner frames must show what each looks like (section 6, Q6). Until then, any state not separated by evidence is `unknown`, not `dead`.
- No learned model. A model only after DEC-MODELS.

### 2.2 Respawn number

Two options (owner question Q4):
- **(A) Alive/dead only.** `respawn_s` is always `unknown`. Cheapest, fewest failure modes.
- **(B) Digit templates.** Fixed-font digits on a known box. Digit templates must be built at runtime from the user's own frames or game font files, never shipped game art. Windows.Media.Ocr is a fallback candidate, and its accuracy on the stylised Dota digits is UNVERIFIED. A read is admitted only when it is plausible against the previous read. It must count down by about 1 per second of advancing game clock, and must hold while GSI says paused. Otherwise `unknown`.
- In either option, `respawn_s` is never derived or extrapolated from death time plus a respawn formula. A displayed countdown between reads is a derived value and must carry that label (section 3).

### 2.3 Hero identity

- Reuse the 5b reference builder: hero textures read read-only from the user's installed Dota 2 files at runtime, held in memory or a local non-committed cache, never bundled (DRAFT-BAR-SPEC §4 item 7). If the files cannot be read, `hero_id` is `unknown`.
- The in-game portraits are smaller than the draft ones and may use a different texture or crop. Matching accuracy on them is unmeasured and cannot be assumed from 5b.
- Cross-check against the draft result: if the same `session_epoch` has an admitted 5b identity for that slot, a mismatch marks the slot `unknown` instead of picking one. Agreement may raise confidence. The draft result alone never fills an in-game slot.

### 2.4 Lifecycle and sinks

Same rules as DRAFT-BAR-SPEC §4 items 2, 3 and 6. Data is held in memory for the current match only and cleared at match end, on session change and on app exit. Nothing goes to disk (settings, caches, logs, crash reports, receipts), network, the event catalog, announcer text, share/export or peer projections. No player names are read on this path (5c is not extended). Any new sink, including showing this in the overlay, needs its own contract version and owner decision.

## 3. Combining with GSI: observed vs derived

| Fact | Own hero | Allies and enemies |
| --- | --- | --- |
| Alive/dead | **GSI is authoritative** (`hero.alive`, `player.deaths`). The top bar is a consistency check only: a disagreement is logged as a capture health signal (counts only) and never overrides GSI. | **Top bar is the only source.** GSI (provider/map/player/hero blocks as requested) carries no roster (DRAFT-BAR-SPEC §1). `allplayers` is not requested and believed spectator-only (UNVERIFIED). |
| Respawn seconds | GSI `hero.respawn_seconds` if present | top bar read (2.2), or `unknown` |
| Hero identity | GSI `hero.name` | top bar match (2.3), or `unknown` |

Rules:
1. **Observed** = a value read from a frame that passed the structural check, at a known `frame_generation`, within the freshness window (proposed: same 5000 ms coverage rule as VISION-002). **Derived** = anything computed from an observation (a countdown between reads, a "dead since" duration, a risk exclusion). Every consumer receives both the value and its class; a derived value is never presented as observed.
2. Low confidence, a failed structural check, stale frames, occlusion, unsupported output, a paused or stopped capture → `unknown`. Never the last value carried forward as current; a consumer may show "last observed N s ago" only as a labelled past observation.
3. Unknown is not alive (DATA-002: "never use parser defaults to imply alive, safe, ready or known empty"). An enemy whose life state is `unknown` is treated as possibly alive by every safety consumer. The top bar can only remove a hero from a threat set when it positively observes `dead`; it never adds safety by absence.
4. Session and clock fences (DATA-004): observations bind to `session_epoch`; a GSI phase change or epoch change clears them.
5. Critical path (ALERT-001): the top-bar module does no synchronous disk, network or inference work in critical admission. The risk engine reads the latest admitted snapshot; it never waits on the top-bar consumer.

## 4. Possible consumers, each needing its own owner decision

None of these follows from approving the capture itself.

| Consumer | What it would use | Current state and what it changes | Decision needed |
| --- | --- | --- | --- |
| **C1. Enemy-dead exclusion in risk admission** (the owner's "confirm the hero is dead") | `life_state = dead` observed for an enemy hero with an admitted identity | RISK-ADMISSION-SPEC §5.2 has no enemy-death source today. An observed death whose time is within a window of a hero's `vanish_ms` would block that hero from a coordinated-disappearance group (reason, e.g., `enemy_observed_dead`). This closes the §9 residual "enemy deaths the player did not take part in". The kill-participation rule stays as a second guard. | DEC-RISK-DETAIL amendment (spec 0.2.0, new fixtures, new [P] window), owner approval. Must not be read as "dead heroes lower the score": that is the "death discount" which §5.2 explicitly does not introduce, and adding it is a separate formula change (owner). |
| **C2. Deck enemy column** (control window only) | life state, respawn seconds, hero id per slot | Shows "dead · 23 s" or "unknown" per enemy | UI decision. Control window only by default. |
| **C3. Overlay display** | same | Would be a new display sink for the overlay | New contract version (like projection 1.1.0) plus owner decision. Not proposed now. |
| **C4. Alerts or events** (e.g., "enemy carry dead", "all five enemies dead") | observed dead set | No such event exists; the catalog `hero_death` is own-death only | New event catalog entries are owner-only (events-audio card). Not proposed now. |
| **C5. Objective timers draft** (runes/Tormentor/Roshan) | none directly | Roshan respawn still needs its own signal; the top bar does not provide one | none |

Recommendation: approve the capture with C1 and C2 only, and leave C3 and C4 out until C1 is measured.

## 5. Constraints

1. **Geometry:** supported only at 1920x1080 at 100 % (96 DPI), like the minimap and Draft Bar; anything else is unsupported, with the real reason shown. The in-game top bar is laid out differently from the draft bar: smaller portraits, the clock in the centre, and the timer and ultimate indicators. The draft boxes (`209..1703`, 119x65, DRAFT-BAR-SPEC §5) cannot be reused. **One owner frame from a live or bot match at 1080p/100 % is needed to measure** the ten portrait boxes and the timer boxes, plus frames showing at least one dead enemy and, if possible, a disconnected player. Geometry from that frame holds only for that patch; any patch that moves the bar requires a new measurement.
2. **Cost:** CPU, GPU and per-cycle milliseconds are measured and reported in the resource readout (DEC-RESOURCE-BUDGET), with no limit set and no tuning in MVP (owner preference: measure only, tune only after a failed measurement and asking). The vision-risk card warns that exhausting the 10 % job cap stops the audio and alert threads, so the measurement must report the combined minimap plus top-bar cycle. A proposed starting rate is low (for example 2 Hz for life state), and the actual rate is measured, not assumed.
3. **Capture phase gate change:** today the gate is binary per phase. In `Draft` the source serves the draft rectangle and the minimap is off. In `Pregame | Live` it serves the minimap. Switching modes closes and reopens the source (`close_source("capture_region_changed")`, `capture_host.rs` ~1827). The new consumer needs the top bar **concurrently with the minimap in `Live`**, as a second sub-rectangle of the same acquired frame, without reopening the source. That is a design change to the capture host, R2 per the vision-risk card, and it must change DEC-DRAFT-BAR's "draft phases only" condition through a new owner decision (either an amendment or a separate DEC). PRE_GAME is excluded unless the owner asks for it.
4. **Boundaries:** no game memory read, no injection, no input, no game automation (PRD out-of-scope list); local only; nothing to disk or network (section 2.4).
5. **Shared grabber with the minimap:** the minimap stays the primary consumer. If the top-bar crop or match fails or runs late, the minimap cycle must not be delayed or dropped. Ordering: minimap analysis first, top bar after, skippable per cycle. Capture freshness (the age of the last successful acquire) stays defined by the minimap path. A top-bar failure produces `unknown` slots and its own reason, never `capture: lost`. Occlusion by our overlay or orb must be checked against the top-bar boxes too. PROTECTED_REGIONS (UI-009) should include the top bar if it does not already (UNVERIFIED).
6. **Reference art:** no Valve art committed or shipped; runtime-built references only (DRAFT-BAR-SPEC §4 item 7; DEC-GAME-DATA provenance note in the vision-risk card).
7. **Evidence classes:** synthetic fixtures (desaturated or saturated crops from owner frames, kept outside the repo unless the owner says otherwise), Windows native, and live matches are separate classes. A synthetic pass is not a native or live pass. Thresholds (for example dead-state precision) are fixed before any measurement and are not weakened after a failure.
8. **Off switch:** a visible setting, one click, that stops the top-bar crop and clears its memory, independent of the minimap and of the Draft Bar.

## 6. Documents that would change after approval (owner-reserved items marked)

- New SRS requirement VISION-TOPBAR-001 and its `contracts/requirements.json` entry (**contracts/** is owner-reserved).
- DECISION-LOG: new decision or DEC-DRAFT-BAR amendment for the phase gate (owner).
- New design section, either DRAFT-BAR-SPEC 1.3.0 §6 "In-game top bar" or a separate `TOPBAR-SPEC.md` (recommended separate, because the data contract differs: no names, and a different lifetime start).
- RISK-ADMISSION-SPEC 0.2.0 §5.2 and new fixtures, if C1 is approved (DEC-RISK-DETAIL).
- RTM row; vision-risk CARD §3 refresh.

## 7. Open questions for the owner (Thai), each with a recommendation

1. **ขอบเขต:** ให้นับเป็น extension ใหม่ (นอก Full MVP awareness เดิม) ใช่หรือไม่? — แนะนำ: ใช่ เป็น explicit extension แยก โดยต้องมี decision ใหม่ ไม่แอบขยาย DEC-DRAFT-BAR เดิม
2. **ผู้ใช้ข้อมูล (consumers):** จะให้ข้อมูลนี้ไปที่ไหนบ้าง? — แนะนำ: เริ่มแค่ C1 (ตัด hero ที่ตายแล้วออกจากการเตือน gank) และ C2 (คอลัมน์ศัตรูในหน้าต่างหลักเท่านั้น) ส่วน overlay และ alert/event ใหม่ยังไม่ทำ จนกว่าจะวัดผล C1 ได้
3. **ใช้ยืนยันศัตรูตาย:** ให้ "ตาย (เห็นจากจอ)" เป็นเหตุผลห้ามนับ hero นั้นว่าหายไปเพื่อ gank ใช่หรือไม่? — แนะนำ: ใช่ แต่ใช้แค่เป็นตัวตัดออก ไม่ใช้ลดคะแนน (ไม่ทำ death discount) และ "ไม่รู้" ต้องถือว่ายังอาจมีชีวิต ทั้งนี้ต้องผ่านการแก้ DEC-RISK-DETAIL
4. **อ่านเลขเวลาเกิดใหม่ หรือแค่ ตาย/ไม่ตาย:** — แนะนำ: เฟสแรกทำแค่ ตาย/ไม่ตาย/ไม่รู้ (ตัวเลือก A) เพราะพอสำหรับ C1 ส่วนอ่านตัวเลข (B) ทำทีหลังด้วย digit template ที่สร้างจากเครื่องผู้ใช้ และห้ามคำนวณเวลาเองจากสูตร
5. **สวิตช์ปิด:** — แนะนำ: มีปุ่มตั้งค่าแยก "อ่านแถบฮีโร่ด้านบนระหว่างเกม" กดครั้งเดียวปิดและล้างหน่วยความจำทันที ค่าเริ่มต้นเปิดหรือปิดเป็นการตัดสินใจของเจ้าของ (แนะนำ: เปิด เพราะไม่มีข้อมูลส่วนบุคคล ไม่อ่านชื่อผู้เล่น)
6. **ภาพจอสำหรับวัดตำแหน่ง:** ขอภาพจอจากแมตช์จริงหรือ bot ที่ 1920x1080 / 100% อย่างน้อย 1 ภาพที่มีศัตรูตาย (เห็นเลข + ภาพขาวดำ) และถ้าได้ อีก 1 ภาพที่มีผู้เล่น disconnect — แนะนำ: ส่ง 2-3 ภาพ เก็บไว้นอก repo (`F:\kohbor-coord\`) เหมือนภาพ draft เดิม ถ้าไม่มีภาพนี้ จะวัด geometry ไม่ได้และงานเริ่มไม่ได้
7. **(เพิ่ม) ช่วง PRE_GAME:** จะให้อ่านในช่วงก่อนเริ่ม (horn) ด้วยหรือไม่? — แนะนำ: ไม่ เฉพาะ GAME_IN_PROGRESS พอ

## 8. What is unverified

- That the current patch's in-game top bar shows a desaturated portrait plus a respawn number for every dead hero, ally and enemy, at 1080p. This is expected from the game UI but not observed in a Kohbor frame.
- How disconnected or abandoned players and not-yet-loaded heroes look on the bar.
- Hero-matching accuracy on the smaller in-game portraits.
- The cost of a second crop in the Live cycle, and the effect on the minimap rate.
- Whether concurrent two-rectangle use of one acquired frame works in the current `CaptureController` without reopening (source read suggests the region is chosen per mode; design work needed).
- The timing of top-bar death display relative to the minimap vanish, which matters for the C1 window.

## 9. Owner decisions (2026-11-22, relayed, recorded by an agent)

Verbatim answer: "ตามที่แนะนำทั้งหมด" ("everything as recommended"), relayed by the coordinating session local_e6af3702. The relay was not seen first-hand by this session.

| Q | Decision |
| --- | --- |
| Q1 scope | Separate explicit extension under a new decision (proposed id DEC-TOPBAR-CV); DEC-DRAFT-BAR is not widened. |
| Q2 consumers | C1 (exclude observed-dead enemies from gank grouping) and C2 (enemy status column, control-window deck only). No overlay (C3), no new alerts or events (C4). |
| Q3 death use | Observed `dead` is an exclusion only. `unknown` = possibly alive. No death discount. C1 requires a DEC-RISK-DETAIL amendment (RISK-ADMISSION-SPEC 0.2.0). |
| Q4 respawn | Phase 1 is option A: alive / dead / unknown only. `respawn_s` is not read and not computed from any formula. |
| Q5 off switch | A separate setting, default ON; turning it off stops the crop and clears memory immediately. |
| Q6 frames | The owner will provide 2-3 frames at 1920x1080 / 100 %. **None have been provided yet**; geometry is unmeasured and implementation is blocked. Location: `F:\kohbor-coord\runs\topbar-20261122\`. |
| Q7 phase | GAME_IN_PROGRESS (`GamePhase::Live`) only; not PRE_GAME. |

## 10. Owner extension (2026-11-22): ally alive/dead

Owner answer "ตามที่แนะนำ" to question 6 of `F:\kohbor-coord\design\live-second-monitor-20261122\README.th.md`, relayed by the coordinating session local_e6af3702 and recorded here by an agent. **Owner-approved scope extension:** the top-bar read may also give `life_state` (alive / dead / unknown) for the **ally** slots, from the same ten portrait boxes it already reads. It adds no new crop, no respawn number (option A stands) and no ally HP: ally HP is not read from the top bar. Consumer: the second-monitor Live team card (control window only), recorded in the repository as DEC-LIVE-SECOND-MONITOR / UI-017 on branch `feat/live-second-monitor` (df257e1). Until the top-bar read exists, ally and enemy alive/dead show "—". Implementation still waits for the owner frames (§9, Q6).

## 11. Owner decision (2026-12-01, in chat with the lead session): respawn number read approved

Owner words (translated): "I approve reading the countdown number too. Follow the original spec." This changes Q4 of section 9: **option B (digit templates) is approved**, not only option A. Everything else in section 9 and section 10, the 2026-11-23 additions in `2026-11-22-topbar-spec-proposal.md`, and the constraints of section 5 stay as they were. In particular:
- `respawn_s` is read only from the on-screen timer of a dead slot by runtime-built digit templates (never shipped game art) and is admitted only when plausible against the previous read; it is never computed from death time plus a respawn formula. A displayed countdown between reads is a derived value and must be labelled as such.
- A failed or low-confidence read is `unknown`, never the last value carried forward.
- The kill and death events of the GSI `events` block (hero kill: victim, killer, assists by player slot; verified on the capture of 2026-12-01 against the in-game score) are a second, independent source for who died and when. They are used to cross-check the top-bar life state and the plausibility of a respawn read. Requesting the `events` block still needs its own owner decision (GSI-INTAKE-SPEC §2.3).
- Recorded by the lead session. The repository documents still need the DEC-TOPBAR-CV entry, VISION-TOPBAR-001, TOPBAR-SPEC and the RTM row; see the work plan in the lead session handoff.
