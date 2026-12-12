# CR draft: scoreboard reader (live hero identity and extra match data)

Status: DRAFT, not approved as a requirements change. Written 2026-12-09 by the lead agent after the owner's request in chat
("add a system that reads the scoreboard when the player opens it; it gives more data"). Requirement, scope and threshold
changes stay with the owner (AGENTS.md).

## 1. Why
- The enemy timers strip needs the five enemy heroes. Today they only come from the draft reader. An app that starts or
  restarts mid-match has no roster and the strip stays hidden (ROSTER_UNKNOWN).
- The in-game top-bar portraits (about 59x35 px) cannot be identified at the draft thresholds: on one owner frame the top-1
  hero was right in 8 of 10 slots but every score was 0.49-0.80 (< 0.82). Spike output:
  `evidence/owner-frames-20261209/hero-ident-probe-output.txt`.
- The scoreboard (menu / Tab) shows large portraits plus the hero name as text, level, K/D/A, gold (own team), ult state.
  On the same frame the portrait match gave 8 of 10 accepted at the same thresholds and 0 wrong (the two abstentions:
  one portrait hidden by the "Scoreboard" tooltip, and Vengeful Spirit).

## 2. Proposal
1. Detect "scoreboard is open" from the screen only: a cheap low-rate check (about 2 Hz) for the panel frame in the
   left part of the 1080p frame. No keyboard or mouse hooks, no input reading, no game automation.
2. When open, grab one frame, read the ten rows, and close the read (one read per opening, plus one retry).
3. Fields, in order of value: hero identity (portrait match, hold rule, session-epoch binding), level, K/D/A, gold of
   own team, ult available. Every field may be Unknown; Unknown stays Unknown.
4. Use the identity to fill the enemy roster for the timers strip when the draft was not seen.
5. Hero names printed as text are a second witness (OCR later, only if the portrait match leaves slots open).

### 2a. Owner clarification 2026-12-09 (after slice 1 was built)
The reader must work EVERY time the player opens the scoreboard, not once. It reads all useful fields on each opening and
updates a held snapshot state (per slot: hero, level, K/D/A, gold where shown, ult state, plus when it was observed and its
age). Values not shown or not readable stay Unknown; an old value is never presented as current (age is part of the state).
Items were named by the owner; the frame we have shows no item columns, so item reading needs a frame that shows them
before it can be scoped. Enemy level also fixes the ult level shown on the timers strip (L1 at 6, L2 at 12, L3 at 18).

## 3. Rules kept
- Player names, avatars and pixels are personal data: read in memory only, never written to disk or network, never
  logged (same rule as the draft bar). Hero ids and numbers are game facts.
- Thresholds are fixed before the accuracy run: best score >= 0.82 and margin >= 0.08, and the target for the run is
  ZERO wrong answers (abstaining is allowed). Not tuned after seeing failures.
- Occlusion (tooltip over row 0, open chat, other panels) must produce an abstain, never a guess.
- Overlay windows of Kohbor keep out of the scoreboard region or are excluded from the reader's frame (open question 2).

## 4. Evidence plan
- Class: owner frames, real matches. Need 15-20 scoreboard frames from different matches, all ten rows visible in at least
  most, covering many heroes, with known cases of occlusion. Ground truth comes from the owner or from the visible text.
- The owner can send screenshots in chat (a screenshot of the open scoreboard is enough); I store them under
  `F:\kohbor-coord\evidence\owner-frames-YYYYMMDD\` outside the repo.
- One run, reported as measured: accepted / correct / wrong / abstained per hero. Any wrong answer is a defect.

## 5. Requirements touched (owner decides)
- New requirement for a scoreboard reader and its consent/privacy line (screen reading stays local).
- TOPBAR-SPEC section 5.2 stays: top-bar live identity is a separate threshold decision, not part of this CR.
- UI: none new; the timers strip and later cards consume the data.

## 6. Open questions
1. Scope of data beyond identity (level, K/D/A, gold, ult) for the first slice: agent proposal is identity only first.
2. Own-overlay pollution of the frame: capture the game window instead of the desktop, or mask overlay rectangles.
3. Behavior on a second monitor / different resolution: first slice is 1920x1080 at 100 % only, like the draft bar.
4. Whether the strip waits for a scoreboard open when the draft was missed (agent proposal: show nothing and keep a small
   hint "open the scoreboard once to load the enemy team").
