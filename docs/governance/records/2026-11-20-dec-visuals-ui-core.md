> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-20-dec-visuals-ui-core.md` (sha256 of the original `ebeadc7a24ebe4b9360074a0319e52ee49938bbce23001f9011d76e176bce582`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Draft decision record: DEC-VISUALS (application UI part)

Status: owner decided 2026-11-20 ("Command Deck", after the side-by-side comparison in
`F:\kohbor-coord\design\design-system-compare-20261120\compare.png`). To be written into `contracts/decisions.json`
(owner-reserved) in a small governance change; this file is the text to record.

## Decision

1. The single core design system for the Kohbor application UI is **Command Deck**:
   `docs/design/visuals/command-deck/tokens.css` (tokens and shared component styles) and `DESIGN-NOTES.md` (rules).
2. `docs/design/visuals/s3-audio-ui/tokens.css` is merged into the Command Deck tokens; one token file remains.
   Its overlay rules (cut 90 ms fade-in, exit 180 ms fade + 4 px, empty = nothing) stay as Command Deck component rules.
3. App shell with two side bars (owner, 2026-11-20: "แต่เพิ่ม side bar ซ้ายขวา แบบ C Pulse Grid", then FACEIT client
   screenshots as the pattern reference, saved in
   `F:\kohbor-coord\design\packs-page-redesign-20261120\reference-faceit\`):
   - **Left rail**: primary navigation, icon-first (Command Deck rail, 72u), replacing the current top tabs; a bottom
     group for secondary items.
   - **Right rail**: account and social utilities, icon-first (profile avatar with presence, notifications, friends /
     Share list, party, quick add); the avatar opens a flyout menu (profile, settings, support, sign out).
   - **Content** between the rails on a slightly raised dark surface; page title, sub-tabs with an underline for the
     active one, filter chips, honest empty states with one primary action.
   - Pulse Grid lighting may run along the inner edges of both rails (B1.1 colour order, `--power` levels); it stays
     decorative and never encodes state.
   FACEIT is a layout pattern reference only: no FACEIT branding, colours (its orange), icons or assets are copied;
   colours and type stay Command Deck tokens. Account, friends and party services do not exist yet (DEC-SOCIAL);
   right-rail items for them are "design only, service pending". The B1.1 companion card and map hairline are not
   part of this decision.
4. Banners keep the FABLE banner design system (DEC-BANNER-LAB-STYLE, decided) because they are a different medium,
   sharing the Command Deck palette.
5. New screens (first: the Packs tab redesign) use only Command Deck tokens and components; a missing token is
   proposed as an addition with a reason, not invented inline.
6. Logo and brand mark remain open and are chosen separately (branding explorations), not part of this decision.

## Scope and limits

- Decides the UI design system only. DEC-VISUALS for logo, character and typography identity stays open for those parts.
- Command Deck screens remain proposals for their content (Share list, social, economy scope are not decided by this).
- No code changes follow automatically; merging the token files and porting the app's `styles.css` are planned work.

## Evidence

Comparison of five candidates rendered from the files on 2026-11-20 (app styles.css, Command Deck, s3-audio-ui,
Pulse Grid B1.1); all share the same base palette (#161b22, #e6eaf0, #3cc8b4, #f2b544, #ff5a4a); Command Deck has the
largest set (64 tokens) and the state rules.
