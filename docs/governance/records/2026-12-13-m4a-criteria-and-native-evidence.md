# Owner answer of 2026-12-13: M4a evidence-match questions and DEC-NATIVE-EVIDENCE

Promoted record. Original (Thai, for the owner): `coord:reports/2026-12-13-decision-packet-m4a-and-native-evidence.th.md` (sha256 first 12: `e5888184501a`). The packet was drafted by the lead session (an agent) from `coord:reports/2026-12-13-m3-status-vs-main.md` and `coord:reports/2026-12-01-m4a-demo-acceptance-criteria-draft.md`. **This is the owner's decision recorded by an agent; it is not an agent approval, and it does not claim any PASS, native or live result.**

## What the owner said

The owner's first reply was a string typed on the wrong keyboard layout. The lead decoded it as "เอาตามที่แนะนำ", said that this was its own reading, listed the three answers that go beyond a plain confirmation, and asked. The owner then typed: "เอาตามที่เเนะนำ" (typing slip kept). The owner words are that phrase only; the decisions below restate the lead's recommendations the owner accepted.

## Decisions (the lead's recommendations, accepted)

M4a evidence match (amendment of DEC-M4A-DEMO-SUBSET-20261201):

1. **Gate A8.** "Close DEC-VISUALS before the match" is read as closing only the parts the demo screens use: measured token values, pixel approval of the shown screens and native safe-area evidence for the overlay. Logo vector source and mascot rights stay open until before any public release. DEC-VISUALS stays open as a record. Critical-media readiness for the demo needs only the already-closed `health_danger` effect, because `risk_alert` and `risk_revision` are shown as unavailable.
2. **Unsigned build.** The evidence match may use an unsigned build. The receipt says so and binds the commit and the executable SHA-256. Signing and publishing stay with the owner.
3. **"Risk must be usable"** means demo rows 5 (Danger Meter labelled experimental) and 6 (`enemy_missing` after more than 5 s of absence with coverage). The audible missing-gank cue stays unavailable. No identification threshold is lowered, and the hero-identity chain does not block the demo.
4. **Build.** One plain (non-Lab) build is authorised for the evidence match only, because gate A2 forbids any Lab or synthetic trigger. The Lab executable may rehearse and never counts as live evidence. The build is frozen after items 1 and 3 are in effect, built by a worker in a fresh cargo lane (not seeded from another worktree); the lead checks the embedded commit and recomputes the executable SHA-256 before the match. DEC-LAB-GATE is unchanged.
5. **Notes.** The owner writes the timestamped notes of the match in their own words (gate A6). Nobody paraphrases them into an approval.

DEC-NATIVE-EVIDENCE (now decided as a definition):

- The classes stay separate: source, synthetic, native, live. A screenshot or synthetic test never counts as another class.
- **Native:** a run of the named executable (SHA-256 recomputed before the run) on the owner's Windows machine, exercising real windows or audio. Some native items also need a Dota 2 game in progress (see the correction below). **Live:** native plus a real Dota 2 match, reconciled with the app log.
- A receipt carries the 40-hex commit, executable SHA-256, machine (OS build, GPU, display layout), settings profile, time, observer, raw evidence (log, and a recording or screenshot) and a result per scenario, with the pass rule written before the run.
- The Lab executable may serve the native class when the behaviour under test does not depend on a Lab flag and the receipt names the variant. The live class requires a plain build with no Lab or synthetic trigger.
- What can be measured is decided by the log and the tool. What needs eyes or ears needs the owner's observation in the owner's own words. An agent never gives PASS to such an item. An observation without a matching log line is INDETERMINATE.
- A receipt is valid only for the exact executable SHA-256; a code change requires a re-run of the affected items.
- The native items not yet run (click-through and focus, second monitor, orb 30 interactions and 200-click foreground run, session-volume restore, CORE-004 hash check, objective alerts not yet covered) are batched into one native session on one Lab executable, with a checklist prepared beforehand.

## Not decided

- Line-by-line confirmation of the draft criteria (gates A1 to A7, rows B1 to B12, sections C and D): the owner accepted the five open questions, not each row, so the criteria document stays a draft.
- The frozen commit and the date of the evidence match.
- Whether reading gate A8 as item 1 is acceptable to the owner as a looser reading than full DEC-VISUALS closure: the lead recommended it and the owner accepted it; this record says so plainly.
- The list of Lab flags that make a native result unusable, and the date of the native session.
- No M4a receipt, native receipt or live receipt exists. Every item stays NOT_RUN or INDETERMINATE until a run meets these definitions.

## Correction (2026-12-13, later the same day)

The first version of this record said native evidence needs "no match". The draft native checklist (`coord:reports/2026-12-13-native-session-checklist.md`, read from `origin/main` `d85f9649`) found in source that this is wrong for part of the items: the edge orb stays hidden unless the game-state feed (GSI) reports phase Pregame or Live (`orb/host.rs`, `match_live`), the timer strip needs live, fresh GSI (timers worker in `lib.rs`), and the pinned second-monitor layout and the objective alerts depend on the same feed. So the orb items, the timer strip, the pinned second-monitor steps and the objective alerts need a Dota 2 game in progress even for the native class. The checklist marks each step "Dota?". The wording above is corrected to say so. The owner asked on 2026-12-13 for this record to be corrected to match the findings; the owner has not decided the points below.

Still not decided at the time of this correction (answered later the same day, see the section "Owner answers of 2026-12-13 to the checklist questions" below):

- Whether a game used only to feed the game-state events (for example a bot match) counts as native or as live for those items.
- ALERT-008 needs the live evidence class, while the Lab executable can give only native: how this item is to be covered.
- Whether the owner's machine has a second monitor and on which side.
- The pass rules the checklist found in no document (orb dwell value, the 100 ms value, the test window size, how activation is triggered, how safe-area is measured). No agent sets these numbers.
- Whether to back up the real profile first: the Lab executable uses the owner's real profile, because `KOHBOR_DATA_DIR` is honoured only together with `KOHBOR_DEMO=1`, which would also redirect the GSI game root and void the cfg hash group.

Other facts from the checklist that matter for receipts: the embedded commit is 9 characters and may end in `-dirty`, but the `app/started` log line cuts it to 7, so the lead resolves the 40-hex commit and a `-dirty` build is not usable as evidence; log files rotate at 2 MiB with 5 files kept, so every phase's logs must be copied; 35 of 66 checklist steps have no log line and can reach INDETERMINATE at most, including all ten second-monitor steps, until log lines exist.

## Owner answers of 2026-12-13 to the checklist questions

After the native checklist listed 17 open questions, the owner answered in chat (typing slips kept): "native", "ALERT-008 กฦ็เทสเเมทจริงเลย", "มีจอสองด้านขวามือ", "กฎผ่านที่ไม่มีในเอกสารไหนเลย ก็เพิ่มเอกสารซะ", "งเพิ่ม log ในโค้ด". Recorded by the lead (an agent); the owner words are only these phrases and the readings below are the lead's. Machine record: an amendment of `DEC-NATIVE-EVIDENCE` in `contracts/decisions.json`.

- **O-01, bot match:** a game used for the items that need a game-state feed counts as **native**.
- **O-02, ALERT-008:** tested in a real match. The live class needs a plain build (decision 4 above). Nothing is claimed for ALERT-008 until that run exists.
- **O-03, second monitor:** one exists, on the **right** of the main monitor. Resolution and scale are not recorded yet.
- **O-05 to O-08 and O-12, pass rules found in no document:** to be written into `docs/quality/NATIVE-EVIDENCE-PASS-RULES.md`. The owner gave no values; the document takes values from existing documents or from code and marks every other value as a proposal that needs the owner.
- **Log lines:** the 23 checklist steps with no usable log line get log events added in the code, with no behaviour change, no personal data and at most 16 fields per event.

Not decided: the values in the new pass-rules document; whether the ALERT-008 real-match run is part of the M4a evidence match or a separate match; the checklist questions O-04 and O-09 to O-17 (recording tool, profile backup, exe copy, the list of Lab flags that void a native result, optional steps, observer, date); the date of the native session. Nothing is claimed as PASS.
