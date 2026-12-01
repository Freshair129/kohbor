> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-22-cr-item-suggestions.md` (sha256 of the original `ad39848200332bfe1c383aec4ff5c76015972f2487fec8ebc1b07ffb3dee59ff`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# CR draft: own-hero item suggestions (2026-11-22)

Revision 2 (2026-11-22): aligned to the owner's "simple meta data" preference relayed by the lead: no inventory/gold-adaptive logic by default; per-position not available from the source (Q4, Q4b, UI-014).

Status: **OWNER-APPROVED 2026-11-22** (product owner decision, not an agent approval). Owner reply, verbatim, relayed by the lead session after it showed all 10 questions with recommendations: "ตามที่แนะนำ" ("as recommended"). So every section 5 recommendation is decided as written: start items in the in-game column at strategy time only; all 4 phases on the deck Live page; nothing over gameplay; OpenDota itemPopularity (not itemTimings); no inventory/gold logic; lists labelled "ไม่แยกตำแหน่ง"; reuse hero-stats consent (default off) plus a separate item display switch; English item names, Thai labels; 24 h cache, stale up to 7 d; item table from a fixed OpenDota constants request; minimums 10 per item, 50 per phase; implement after the draft column branch merges. This also reverses the DEC-PICK-STATS "starting items out this round" exclusion, under proposed DEC-ITEM-SUGGEST.
Final ids: PN-017, STATS-004, UI-014, DEC-ITEM-SUGGEST. No repo, requirement or contract entry has been written yet; they are added when implementation starts, after `claude/draft-sidebar-097bf3` merges into main. Code: NOT started.
Owner request (Thai, relayed by the lead): "start drafting item suggestions".

## 1. Baseline check: this is a scope change

- No requirement in PRD/SRS/requirements covers item suggestions. PN-014 is "public hero suggestions before picking and how the selected hero has performed after picking" (heroes, not items).
- DEC-PICK-STATS (DECISION-LOG section "In-game extensions") explicitly says to "leave the starting-items card out this round". So an item feature reverses an explicit owner exclusion and needs a new owner decision (proposed id **DEC-ITEM-SUGGEST**).
- STATS-002 is a closed outgoing projection: v1 list = fixed public tables (max 4/day), pick-card flow = own hero ID + optional bracket. A new endpoint is a new request kind and must be added to STATS-002 (requirement change = owner-reserved).
- PRD non-goals: no game-memory access, injection or automated gameplay. Any auto-buy, quick-buy write, shop click or writing Dota config/autoexec files is game automation or game file access and is out of scope regardless of this CR.
- DATA-006: static item data must carry patch, source revision/hash and coverage. Item suggestions need an item-ID-to-name table, so this applies.
- Proposed ids (provisional; the lead assigns final ids; UI-012, UI-013, PN-015 and PN-016 are taken on `feat/ui-012-show-app-hotkey` and `docs/decisions-draft-strip`; checked all local branches 2026-11-22): **PN-017**, **STATS-004**, **UI-014**.

## 2. What exists (read from main and branch `claude/draft-sidebar-097bf3`, not run)

- Own items block (#27, `6d34125`): `crates/kohbor-gsi/src/admission.rs` `ItemObservation` with `ItemSlot` Inventory 0-5, Backpack 0-2, Teleport, Neutral; name, cooldown, charges, can_cast, passive; own-snapshot 2.2.0. `gold` is admitted (0..1,000,000). #60 (`7c14399`) draws game-like item/ability slots in the deck Live page.
- Item names: `apps/desktop/src/deck/itemName.ts` derives display names from internal names with a small alias table marked "UNVERIFIED against the current patch". No item-ID table exists.
- Item prices: `apps/desktop/src-tauri/data/item-prices.json`, 294 entries keyed by internal name (no numeric IDs). Provenance in `docs/governance/THIRD-PARTY-DATA.md`: upstream dotaconstants snapshot, patch and licence NOT established.
- Draft column (branch, commit `036454f`, not merged): `hero_stats/` host with closed request enum, WinHTTP transport fixed to `api.opendota.com:443`, HTTPS, no redirects/cookies, 4 MiB cap, persisted ledger, failure latches, validated cache with 24 h fresh / 7 d stale, consent `hero_stats_consent` default off, revocation deletes cache. `OwnHeroDurations(hero_id)` is the existing own-hero-ID route (30/h, 200/24 h, fetched when the admitted own hero becomes known in a draft screen). This is the path to reuse.
- Open in that branch and relevant here: a repick/swap currently turns ownership to Mismatch and hides the column (fail closed); UI-010 wants the new hero's card. Item suggestions inherit the same gap.

## 3. Data sources (docs read 2026-11-22; nothing downloaded or saved)

### 3.1 OpenDota `GET /api/heroes/{hero_id}/itemPopularity` (recommended v1)

From the OpenAPI spec at `https://api.opendota.com/api` (fetch was truncated; endpoint text partly from a summary, schema text verbatim):
- Description: "Get item popularity of hero categoried by start, early, mid and late game, analyzed from professional games".
- Parameters: `hero_id` only. **No bracket, patch, date or position filter.**
- Response: `start_game_items` ("Items bought before game started"), `early_game_items` (first 10 min, cost >= 700), `mid_game_items` (10-25 min, cost >= 2000), `late_game_items` (>= 25 min, cost >= 4000). Each is an object `{item_id: count}`, value "Number of item bought".
- One read of hero 54 (agent observation, 2026-11-22): start 10 ids, early 6, mid 25, late 39; values 1-275; start counts sum to 502.
- **Unknown:** data window, patch, number of matches (counts are purchases, not matches; no field gives a match total), which pro matches (leagues, tiers). Population is professional games, not the player's bracket.
- Request data: own hero ID only, which is the same class as the approved pick-card route.

### 3.2 OpenDota `GET /api/scenarios/itemTimings` (not recommended for v1)

- "Win rates for certain item timings on a hero for items that cost at least 1400 gold"; query `item`, `hero_id`; rows `hero_id`, `item`, `time`, `games`, `wins` (strings).
- Gives a win rate by purchase timing. That reads as "buy X by minute N to win more", which is a causal-looking claim from biased data (winning players buy earlier). Match set and window not stated. Recommend not using it in v1. If used later, show games and historical win rate only, never a win chance.

### 3.3 Item ID to name

- itemPopularity returns numeric item IDs. Kohbor has no ID table. Options: (a) a bundled snapshot of dotaconstants `item_ids` with provenance record (rights NOT established, same status as item-prices.json); (b) a fixed public request to OpenDota `/constants/...` (spec lists a generic `/constants/{resource}`; exact resource not verified), counted in the table budget, no user data; (c) build it at runtime from the user's installed game files, as the draft bar does for portraits (needs a file-reading design and a new review; reading game files may conflict with the "no game file access" wording, so it needs an owner call).
- Unknown ID (not in the table) shows as "unknown item #id", never a guessed name.

### 3.4 Quota, licence, others

- Spec: "You can use the API without a key, but registering for a key allows increased rate limits and usage"; the key "remove[s] monthly call limits". Numbers are not in the spec read. `docs.opendota.com` and the api-keys page are JS-rendered and returned nothing to the fetch tool. **Free-tier per-minute/monthly numbers: UNVERIFIED.** A key would be a paid/registered service, so not proposed.
- Licence/terms of the data: not stated in anything read. The code repo `odota/core` shows an MIT licence for code only. **Data licence and attribution duty: UNVERIFIED; owner's rights process.** Keep crediting "OpenDota" as in DEC-PICK-STATS.
- Other providers (Stratz needs an account token; Dotabuff/D2PT have no public API) are not proposed: account, terms or scraping issues.
- Item icons are Valve art: do not ship them. Text names in v1; runtime-from-game-files icons only under a separate decision.

## 4. Proposed requirements

### PN-017 (new product need)
See which items professional players commonly buy for the player's own hero at each game phase, with source, sample and freshness, without the app acting in the game.

### STATS-004 — Own-hero item popularity request and honest values
Scope extension · basis owner_decision / DEC-ITEM-SUGGEST (proposed) · design CMP-READMODEL.

Under the existing public hero statistics consent (STATS-001, default off) the native host may send one fixed request kind `OwnHeroItemPopularity(hero_id)` to `https://api.opendota.com/api/heroes/{hero_id}/itemPopularity`, carrying only the admitted own hero ID. No bracket, inventory, gold, match, account, name or other context is sent. Inventory/gold use is local only. Fetch at most once per hero per 24 h, triggered only when the admitted own hero becomes known in a draft screen (same trigger as durations), sharing the own-hero budget (30/h, 200/24 h) and the one-in-flight rule. Results go into the hero stats cache and follow its revocation and expiry. Each displayed list carries provider "OpenDota", population "เกมโปร (professional)", window "ไม่ระบุช่วง" unless the provider states one, fetch time, and purchase count per item. Items are named only through a provenance-recorded item table (DATA-006).

Failure behaviour: consent off, no admitted own hero, provider error, 429, invalid or oversized response, unknown hero, or an empty phase each give their own state with no list. An item ID missing from the table shows as unknown with its ID. Withhold an item below the minimum count, and withhold a phase whose total count is below its minimum. Never fill a phase from another hero, an older patch, a default build or general knowledge. Never retry automatically after failure (same latches as the draft column). Revocation follows STATS-001.

AC-STATS-004: Given consent off, then on, an admitted own hero, a mocked provider with valid, extra-field, oversized, unknown-ID, empty-phase and below-minimum fixtures, and a pending request at revocation; when the host builds, sends and parses; then only `hero_id` leaves the machine; the request is not sent with consent off or before an admitted own hero; every displayed item shows provider, population, window label, fetch time and count; below-minimum and unknown values are withheld or labelled; no win rate, win chance or "best build" claim appears; revocation discards the late response and deletes the cached lists.

Minimums (to fix before data is evaluated, proposal): item shown only with count >= 10; phase shown only with phase total >= 50; otherwise `ข้อมูลน้อย`. Owner/lead to confirm.

### UI-014 — Display-only item popularity
Scope extension · design CMP-READMODEL.

The deck Live page shows the own hero's four phases (start, early, mid, late), at most 6 items each, ordered by count, with the count and the footer from STATS-004. In the in-game column (UI-010 rectangle) the pick card may show only the start-items phase during STRATEGY_TIME (when the player buys starting items), read-only, click-through, no input. The list is the plain meta list from the provider: it does not adapt to inventory or gold (owner preference 2026-11-22 for simple meta data over clever logic). Nothing is shown during play in the overlay in v1. The feature has its own on/off switch, which never enables requests.

Failure behaviour: hide on no admitted own hero, repick/swap (drop old lists immediately), unsupported placement, or any non-live state; stale lists only with the stale label; no auto-buy, quick-buy, shop interaction, key or mouse output, or game/config file write.

AC-UI-014: Given each STATS-004 state, own items present/absent, a repick, and 1920x1080 with and without strategy time; when the deck and the column render; then the deck shows only admitted lists with their footer, the column shows only the start phase in STRATEGY_TIME, the list content does not change with inventory or gold, no element is focusable in game, no win-chance or "recommended build" wording appears, and no input reaches the game.

Verification: synthetic (mock provider, fixtures), native (real response shape, strategy-time placement, readability) as separate evidence classes; all NOT_RUN.

## 5. Open questions for the owner (with recommendations)

1. **When to show:** pre-game, during the game, or both? **Recommend both, split:** start items in strategy time (in-game column), and all four phases in the deck Live page throughout the match. No overlay during play in v1.
2. **Where:** deck Live page, in-game column, or both? **Recommend both as above:** in-game only for the start phase at strategy time (the existing column has room and that is when the player buys), the deck for the full list.
3. **Data source:** **Recommend OpenDota itemPopularity** (pro games, hero ID only, same request class as the approved pick card). Accept that it is pro data, not your bracket, and the window and match count are unknown. Do not use itemTimings win rates in v1.
4. **React to inventory/gold?** **Recommend no (default).** The owner said on the draft suggestions: "จริงๆแค่เอาข้อมูลว่าเลนไหนตำแหน่งไหนมีเมต้าอะไรอยู่เป็นหลักก็ได้นะ" (base it mainly on what is meta per lane/position). So v1 is the plain meta list: popular items for the own hero by game phase. No inventory or gold logic; never send inventory or gold. A local `มีแล้ว` mark could be a later option only if the owner asks.
4b. **By position?** The owner wants meta per lane/position. **itemPopularity has no position or lane parameter** (hero ID only), so per-position item lists are not available from this source. Recommend v1 per hero and phase only, labelled "ไม่แยกตำแหน่ง"; do not derive positions from the draft column's rule-B groups (that would invent a per-position split the data does not have).
5. **Consent and default:** **Recommend reusing the existing hero-stats consent (default off)** plus a separate display on/off for items (default on once consent is on). Alternative: a separate item consent, which is stricter but adds a switch.
6. **Language:** **Recommend English item names (as in the game client), Thai UI labels and footer.** Thai item names would be our own translation (no official source verified) and could mislead.
7. **Patch freshness:** the provider states no patch or window. **Recommend:** footer `ไม่ระบุช่วง · ดึงเมื่อ <time>`, 24 h cache / 7 d stale as the draft column; hide items not in the current item table; record the item table's patch per DATA-006. Re-check after a big patch is a manual owner step.
8. **Item ID table:** bundled dotaconstants snapshot (rights unknown, like item-prices.json), a fixed OpenDota constants request, or runtime from game files? **Recommend a fixed OpenDota constants request** inside the table budget (no user data, no shipped third-party file); fallback bundled snapshot only with your rights decision.
9. **Minimum counts:** **Recommend item >= 10 purchases, phase >= 50**, fixed before looking at more data.
10. **Reverse the DEC-PICK-STATS exclusion?** It said to leave the starting-items card out this round. **Recommend yes, as DEC-ITEM-SUGGEST revision**, after the draft column branch merges, so it reuses that code.

## 6. Dependencies and not verified

- Depends on the draft column branch `claude/draft-sidebar-097bf3` merging (hero_stats host, transport, cache, budget). Repick/swap gap (section 2) applies.
- Contract follow-ups for the lead/owner: requirements.json (PN-017, STATS-004, UI-014), STATS-002 text (new request kind), user-settings schema (item display switch), decisions.json (DEC-ITEM-SUGGEST), THIRD-PARTY-DATA for the item table. `contracts/**` is owner-reserved.
- UNVERIFIED: free-tier quota, data licence/attribution, pro match set and window, match count behind counts, whether the response is complete for every hero, strategy-time column position, `/constants` resource name.
- No new crate needed (same WinHTTP path, serde). Cargo.lock unchanged. No telemetry, cloud data or paid service.
