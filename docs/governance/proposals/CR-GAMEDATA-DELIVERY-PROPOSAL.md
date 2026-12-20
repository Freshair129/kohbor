---
title: "Change request proposal: deliver per-build game data from the owner's server"
doc_id: "PROPOSAL-CR-GAMEDATA-DELIVERY"
version: "0.1.0"
status: "draft"
updated: "2026-12-20"
owner: "Product owner"
approval_status: "not_approved"
authority: "Agent proposal for the owner to accept, change or reject. It follows the owner's open item 3 of DEC-GAME-DATASET-20261129 (\"how updated datasets reach the app\"). It edits no requirement, no acceptance criterion, no threshold, no decision text and no contract: contracts/requirements.json, docs/security/SECURITY-PRIVACY.md and docs/governance/DECISION-LOG.md are unchanged."
---

# Change request proposal: deliver per-build game data from the owner's server

Status: **PROPOSAL, not approved, nothing applied.** Written by an agent (governance route, tier T3 of `docs/delivery/AGENT-WORKFLOW.md` section 10: new behaviour, a new outbound route and a rights-adjacent publication need the owner's decision first). An agent recommendation is not an owner approval. Evidence class of every statement about code or documents here: **source reading** on `main` at `cf450d3c`, plus the build numbers and table diffs produced in the 2026-12-20 session; nothing here was run against a server.

## 1. Why this exists

Dota ships small builds often. The enemy-timer cooldown tables are bundled in the app (`apps/desktop/src/assets/game-data/7.42/cooldowns-bNNNN.numbers.json`, listed in `KNOWN_TABLE_BUILDS` in `apps/desktop/src-tauri/src/enemy_timers.rs`). For an installed build with no table, `CooldownTable::resolve` uses the newest older table and the strip is labelled as an estimate. That is safe, but it means every build that changes a value, a hero or an ability name stays wrong for players until Kohbor builds, reviews, merges and releases a new app.

Observed on 2026-12-20 (source and synthetic evidence):

- Installed build 7041; newest bundled table 7024; table 7041 was extracted with `tools/gamedata/build.py`. The diff 7024 to 7041 reports no changed ultimate, BKB or TP value, so most small builds do not need a new number. The risk is the build that does (a rebalance, a new hero, a renamed ability).
- 13 of 130 hero rows in the 7024 table carry no ultimate ability id, and one id (`bex_howling_mass`) has no bundled image. These are data gaps that a server-side correction could fix without an app release.

The owner's direction, in chat on 2026-12-20 (recorded by an agent, owner's words are in the session transcript, not copied here): this PC checks for Dota updates every day; when anything changes (a skill, a cooldown) it publishes to the owner's Supabase; the client does not embed the tables and loads them from the server; all detailed data lives on the server so little is embedded. This proposal turns that direction into options and limits. It does not restate it as a decision.

## 2. What already exists (so nothing is written twice)

| Item | Home |
| --- | --- |
| Per-build dataset pipeline (extract, normalise, curate, numbers and text+images bundles) | `tools/gamedata/build.py` (usage in the script header); DEC-GAME-PIPELINE-20261129 |
| Table publish gate and build-to-build diff | `tools/gamedata/check_cooldown_tables.py` (`check`, `diff`) |
| Upload of a run to Supabase Storage: buckets `game-raw` (private) and `game-data` (public, `datasets/<build>/<run_id>/...`, `datasets/index.json`) | `tools/gamedata/upload_storage.py`; DATA-MODEL.md section 6 (as cited in that script) |
| Loading a run into the Supabase `game` schema | `tools/gamedata/load_supabase.py`, `supabase/sql/20261129200000_game_dataset.sql` |
| Dataset without an installed game; open item "how updated datasets reach the app" | DEC-GAME-DATASET-20261129, item 3 |
| Images are shipped, rights risk accepted by the owner, not committed | DEC-GAME-ASSETS-20261129 |
| A public, non-user download route with a fixed origin, size caps, schema validation, hash and last-good cache | News feed route in `docs/security/SECURITY-PRIVACY.md` (UPDATE-005); the nearest existing precedent |
| Rule on downloads of public data | `AGENTS.md`: public per-build game data needs no consent but must send nothing beyond an ordinary HTTPS request |

Doc Router search terms used: "game data", "gamedata", "per-build", "cooldown table", "DEC-GAME-DATASET" (hits in `docs/INDEX.md`, `DECISION-LOG.md`, `SECURITY-PRIVACY.md`, `tools/gamedata`).

## 3. Proposed shape (for the owner to accept or change)

Three parts, each its own later change and PR.

**Part 1: a daily watcher on the owner's PC.** A scheduled job reads the installed build from the real install (`steam.inf`), and when the build differs from the last published one it runs the existing extraction, then `check_cooldown_tables.py check` and `diff` against the previous build. Extraction goes through the existing guard (no bypass). Output stays outside git.

**Part 2: publish to the owner's Supabase public bucket, gated.** Only the numeric and id tables the app needs (cooldown rows, ability ids, hero list) are served to the app. A manifest names the build, the schema version, the file SHA-256 values and a signature. The publish step is held for the owner (see option P2 below) when the diff is non-empty or the check reports a new warning.

**Part 3: the app loads by build number.** The native host reads the installed Dota build, asks the fixed origin for that build's manifest, validates it (schema version, hash, signature), caches the last valid copy in the app data directory, and falls back in this order: server table for the exact build, cached table for the exact build, bundled table for the exact build, the nearest older table marked as an estimate (today's behaviour). Unknown stays unknown; a value the server does not give is shown as unknown, never filled.

### What is deliberately not proposed

- **Removing the bundled table.** One recent table stays in the app as the offline and first-run fallback. Without it the enemy-timer strip shows nothing when the server is down or the player has no network, in the middle of a match.
- **Hiding the logic by moving it to the server.** A table the app downloads is readable on the player's PC (cache or traffic). The cooldown numbers are in Valve's game files already; the protection value is low. The real logic (screen capture, hero identification, timing) runs locally; moving it to a server would send screen images and live game state, which needs its own consent flow, a separate change request and a latency budget during a match (`AGENTS.md`, `SECURITY-PRIVACY.md` consent states). Not proposed.
- **Any user data in the request.** The request is a plain GET. No account, match, hero, Steam or hardware information; only the build number in the path.
- **Changing identification thresholds** or any acceptance threshold. None is touched.

## 4. Options and costs

| Point | Option | What changes | Cost | Risk or limit |
| --- | --- | --- | --- | --- |
| **P1 Delivery origin** | **P1a. Supabase public bucket `game-data` (recommended)** | Use the bucket and index that `upload_storage.py` already writes; the app reads `datasets/index.json` and a small per-build file. | A fixed origin constant in the host, a manifest schema, an HTTPS client path (the news route's WinHTTP transport is the model). | Supabase project and bucket policies are managed outside the repository; the RLS and bucket step is not in git. Availability and cost sit with the owner's Supabase plan. |
| | P1b. A static file in a GitHub repository (as the news feed) | Same shape as `kohbor-updates`. | Smallest: no new service. | Public repository history; rate limits; images and large bundles do not fit well. |
| | P1c. Keep embedding; release the app per build | No new route. | None. | The problem in section 1 stays. |
| **P2 Publish control** | **P2a. Automatic when the diff is empty, held for the owner when not (recommended)** | The watcher uploads a build whose diff against the previous build is empty and whose check has no new warning; anything else waits for the owner's read. | A hold state and a notification to the owner. | An empty diff is a source check, not proof the numbers match the game or the patch notes. |
| | P2b. Always held for the owner | Every build waits. | Owner time per build. | Slower than the current estimate fallback for builds that change nothing. |
| | P2c. Fully automatic | No hold. | None. | A wrong extraction reaches every player at once. Not recommended: publication is owner-held (`AGENTS.md`), and an agent or script approval is not an owner approval. |
| **P3 Integrity** | **P3a. Signed manifest, key held by the owner (recommended)** | The app verifies a signature over the manifest and the file hashes before accepting a table. | A key, a verification path in the host, key rotation text. The key and its custody are the owner's; no key material is created by this proposal. | Without a signature, anyone able to write the bucket changes every player's timers. |
| | P3b. Hash only, from the same origin | Detects corruption, not tampering. | Smaller. | Does not protect against a changed bucket. |
| **P4 What is served** | **P4a. Numbers and ids only (recommended)** | Cooldowns, ability ids, hero list, per build. | Small files (under the news route's 256 KiB class). | Icons keep coming from the player's installed game, as today, so an unreadable VPK still shows the drawn glyph. |
| | P4b. Numbers plus images | Also serve ability and hero images. | Larger transfer, cache, rights surface (DEC-GAME-ASSETS-20261129 covers shipping, not hosting a fetch route). | The rights position of hosting images for download is the owner's and the rights team's. |

**Recommendation:** P1a, P2a, P3a, P4a, with one table kept bundled. Every choice is the owner's.

## 5. Consent and security text this needs (not edited here)

Under `AGENTS.md` a download of public, non-user data needs no consent but must send nothing beyond an ordinary HTTPS request. If the owner accepts, the security document would gain one route entry in the style of the news route: fixed origin as a compile-time constant, plain GET with a generic user agent, build number as the only variable, size caps, schema validation, hash and signature check, last-valid cache, outcome-code-only logs, and a Settings switch decision (on by default with disclosure, as the news route, or off). This proposal does not choose the switch default; it is one of the questions below.

## 6. What the owner is asked

1. Is the direction (server delivery with a bundled fallback) accepted in principle? Yes, no, or change.
2. P1: a, b or c? P2: a, b or c? P3: a or b? P4: a or b?
3. The route's switch: on by default with disclosure (like the news feed), or off by default?
4. The signature key: who holds it, and may an agent draft the verification text only (no key material)?
5. May an agent then draft the requirement and design text as a normal change request under `docs/governance/records/`, followed by regeneration of SRS and RTM, for the owner to read before any code?

## 7. What this proposal does not do

- It edits no requirement, acceptance criterion, threshold, design document, decision text or contract, and publishes nothing to Supabase.
- It does not decide the rights question for hosting game text or images (DEC-GAME-ASSETS-20261129 stays as recorded), the Supabase plan or cost, or the signing key custody.
- It does not change the enemy-timer ability-icon problem seen on the overlay: that cause is still unconfirmed (13 heroes without an ultimate ability id; one id without a bundled image). A server table could correct such gaps later, but only if the extraction yields the value.
- Every native, live and acoustic result stays NOT_RUN.
