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
- **Native:** a run of the named executable (SHA-256 recomputed before the run) on the owner's Windows machine, exercising real windows or audio, no match needed. **Live:** native plus a real Dota 2 match, reconciled with the app log.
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
