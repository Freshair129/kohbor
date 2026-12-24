---
title: "Security and Privacy Specification"
doc_id: "SECURITY-PRIVACY"
status: "draft"
version: "0.3.18"
updated: "2026-12-24"
owner: "Product Owner"
approval_status: "not_approved"
authority: "DEC-BASELINE; elaborates admission, consent, data flow, authority and protection for the requirements that cite it in contracts/requirements.json. PRD/SRS and recorded decisions govern; it adds no permission or data flow beyond those the recorded decisions allow."
---

# Security and Privacy Specification

## Purpose and authority

This document specifies target behavior, not a verified implementation. Naming and visual identity are implementation choices. Subscription tier, provider choice, account session and friendship cannot expand a data permission. A signed-in account that has accepted Kohbor Online may send the structured facts listed in the route matrix to Kohbor's own server; subscription, credit balance, purchase, sign-in and friendship still cannot expand a data permission. *(Deferred: applies when the online service is released.)*

“Local” means processing and storage on the player's computer. A remotely reachable inference server is not local merely because the same software also runs locally. For the Analytics assistant only, DEC-AI-PROVIDERS permits a user-run Ollama or LiteLLM at a validated literal loopback endpoint. Kohbor never starts or manages that process, never sends Analytics questions during draft, pregame or live match phases, and shows a loopback label that says Kohbor cannot know whether that program forwards data. The same bounded Analytics projection and per-provider consent apply; other local features remain subject to their own resource and process-ownership gates. Voice processing must remain on-device; no automatic cloud fallback is allowed.

## Data route matrix

| Data | Local consumers | Optional cloud advisor | Team-status relay | Optional account/social service | Public hero statistics provider | Kohbor online service (signed-in, Kohbor Online accepted; deferred) |
|---|---|---|---|---| --- |---|
| Coarse phase; own hero, level, kills/deaths/assists, gold, net worth, HP%, mana%; team score | Approved local modules | Explicit purpose-specific opt-in only | Only the smaller relay projection below | Not social data | Forbidden | Permitted as structured facts with their age, only while a counsel feature the player uses is on (live session) or after the match (digest); also own items and cooldowns, buyback, and draft picks and bans as hero ids |
| Exact clock, own items, burst estimate | Approved local modules | Forbidden in initial contract | Forbidden in initial protocol | Forbidden | Forbidden | Coarse clock and phase permitted; exact clock and burst estimate Forbidden |
| Raw game payload, raw match identifier, local platform identity | Admission and local processing | Forbidden | Forbidden; use scoped match binding | Never add to social gameplay storage | Forbidden | Forbidden; a per-account keyed match binding replaces the match id |
| Own hero, level, HP, maxHP, mana%, alive, respawn seconds | Local display | Only fields separately allowed above | Explicit sharing consent and valid membership/scope | Forbidden | Forbidden | Permitted (as the first row) |
| Screen images, crops, detections, enemy identity/position and text derived from them | Approved local observation/advice | Forbidden | Forbidden | Forbidden | Forbidden | Images and crops: Forbidden. Facts derived from them (for example enemy last-seen position from the local minimap read) permitted as structured facts with their age. Top-bar-derived facts only after the DEC-TOPBAR-CV amendment is applied |
| Local journal, replay, history, player memory and all derived summaries | Approved local modules | Forbidden, including aggregates | Forbidden | Forbidden | Forbidden | Replay files and the full local bundle: Forbidden (the optional cross-device bundle is not decided). Match digest, own series, own events and hero-level totals of the other nine without names or ids: permitted. Agent memory: only under its own consent |
| Microphone audio, transcript, free-form voice utterance | Transient local voice processing | Forbidden | Forbidden | Forbidden | Forbidden | Audio: Forbidden at first release. The text of a question the player typed or a local recogniser produced: permitted for an agent turn |
| Account identifiers, contacts, credentials and security data | Minimal identity operations | Forbidden in prompts | Account tokens/identifiers forbidden | Purpose-limited identity/social authorization | Forbidden | Account token and installation proof authenticate requests; never in prompts or logs |
| Private friendships, blocks, presence and invitations | Account UI | Forbidden | Only separately specified proof/ticket exchange | Private bounded records | Forbidden | Not sent to the online data store (they stay in the account service) |
| Diagnostic paths, logs and performance samples | Local diagnostics | Forbidden | Forbidden | No automatic upload | Forbidden | No automatic upload; only counter-level operational logs with no content, tokens or IP history beyond the edge's short window. The one exception is the closed `P-HEALTH` set in the next row |
| Product-health measurement `P-HEALTH` (MEASURE-001 to MEASURE-003; DEC-MEASURE-HEALTH-20261221; invite-only alpha only): crash code and module, failure reason codes, per-session median and p95 of CPU percent, RAM, frame time and detection latency, and app version, Windows build, channel, GPU vendor and tier, RAM and screen-size buckets, with `installation_id`, `consent_version`, event name and UTC minute | Local sent-log of the exact bytes sent | Forbidden | Forbidden | Forbidden; no account id or Steam id | Forbidden | Permitted only with the separate default-off `P-HEALTH` consent, never during draft, pregame or a live match; recipient is Kohbor's own Supabase project only; the hosting provider also sees the request IP in its own logs. `P-USAGE`, `P-DETECT-FEEDBACK` and `P-DETECT-SAMPLES` are not approved: Forbidden |
| Support ticket `P-SUPPORT` (invite-only alpha): type, area, title, body, report reference, app version, locale, and later replies; the separately ticked diagnostics of `docs/data/support-ticket-fields.json`; up to 3 images the user attaches, linked to the Kohbor account | Queue file per unsent ticket (images included) and a cached "My tickets" list in the app data folder; removed at sign-out | Forbidden | Forbidden | Forbidden | Forbidden | Permitted only when the user presses "Agree and send" on the review of that ticket or reply; recipient is Kohbor's own Supabase project; not an online-service (Kohbor Online) consent |
| Lab debug clips (LAB-002): unredacted scoreboard crops that can show other players' names and avatars and part of the owner's screen, with `clip.json` numbers | Lab builds only, both launch switches set; local folder `lab/lab-debug-clips/` | Forbidden | Forbidden | Forbidden; never uploaded | Forbidden | Forbidden: clips stay on the PC and are never uploaded |
| Lab UI evidence sets (LAB-003): unredacted whole-monitor images of the monitor that shows Dota 2 and the monitor that shows Kohbor, and the control window's rendered view, that can show other players' names and avatars, chat, the owner's name and any other program on those monitors, with a state record of enumerations and numbers | Lab builds only, Lab gate on and the saved Lab switch on; local folder `lab/ui-evidence/` | Forbidden | Forbidden | Forbidden; never uploaded | Forbidden | Forbidden: sets stay on the PC and are never uploaded |
| Lab match recordings (LAB-004): admitted game-state payloads of a played game with the match id, without token, account identifiers, player names or chat, with the run and build identifiers | Lab builds only, Lab gate on and the saved recorder switch on; local folder `lab/match-recorder/` | Forbidden | Forbidden | Forbidden; never uploaded | Forbidden | Forbidden: recordings stay on the PC and are never uploaded |
| Device reporting (DEC-DEVICE-LIST-20261224; invite-only alpha only): fixed label, platform, app version and time; IP address and country added by the server | Account page, own sessions only | Forbidden | Forbidden | Kohbor account service, only while the player has switched reporting on | Forbidden | Forbidden |
| Static persona and fixed instructions with no player data | Local configuration | Permitted | Unnecessary | Unnecessary | Forbidden | Permitted |
| Own hero ID from admitted GSI for public hero statistics (the approved ceiling also allows an optional manually chosen bracket; the current pick-card route sends the own hero ID only and no bracket, STATS-004) | Native public statistics adapter | Separate advice projection above | Separate relay projection below | Forbidden | Permitted only with separate explicit consent | Forbidden |
| Selected replay hero ID for OpenDota benchmarks, plus the player's chosen bracket (1–8) only under the second opt-in `benchmarks_bracket_on`; optional parameterless public hero list for ID mapping | Native benchmark adapter; percentile comparison stays local | Forbidden | Forbidden | Forbidden | Permitted only with separate benchmarks consent (`benchmarks_on`); the benchmark request contains the hero ID, and `bracket=<n>` only when `benchmarks_bracket_on` is also on and a bracket is chosen, while `/api/heroes` has no parameters (STATS-005) | Forbidden |
| Installed Dota build number and Kohbor dataset build number in the path of a public game-data request (UPDATE-006, UPDATE-007); public, non-user data | Native game-data delivery adapter; sent only to the one fixed public game-data origin, on by default with disclosure and a Settings off switch | Forbidden | Forbidden | Forbidden; the request carries no account token | Forbidden | Forbidden |

Names, Steam ids of other people and chat are Forbidden on every route. Prompts to a model vendor carry no names, ids or account identifiers, and every vendor is a listed recipient of the privacy notice.

Analytics assistant content is a separate provider route governed by UI-022 and DEC-AI-PROVIDERS. Its recipients are the selected provider from the closed list or the user-validated custom endpoint. Consent is per provider and current origin; a provider switch in an existing match chat warns that earlier messages, including previous-provider replies, will be sent to the new recipient. Only derived selected-match context and hero names, enabled scrubber/hero fields, the explicit question, earlier same-match messages and included document text are sent. Player names, Steam/account IDs, raw match IDs and paths are excluded. API keys are DPAPI-protected per provider, bound to origin, and sent only in the authentication header; the ledger records provider id and cloud/loopback class, never prompt, key, URL path or match id. Each provider request also leaves one local usage line with random action and call ids, provider, route, model, timing, byte and token counts, closed status, stop and tool codes, context estimates and nullable cost and version fields; it never holds the question, the answer, note text, a hero or a player. The action id also appears in the local conversation while that conversation exists. Deleting the conversation or its match removes that side of the link; the usage line stays until 24 newer UTC months of files push its file out. Untested providers remain hidden until owner-side live verification; synthetic evidence does not set verification. Local requests are blocked during draft, pregame and live phases.

Public-profile enrichment is a separate optional integration. Its request fields, caching, visibility and authorization must be specified before implementation. It cannot become a back door for uploading gameplay, memory, voice or private social data.

## Separate consent states

Maintain independent settings and cancellation generations for cloud context, public hero statistics, microphone, peer sharing, social presence, profile linking, Kohbor Online (live counsel and analytics digests), agent memory, voice audio to a server, improvement use and device reporting.

Cloud context defaults off. Sign-in, entering a provider key, selecting a provider and pressing Ask do not grant consent. Present the purpose and exact permitted field groups beside the opt-in. Persist this preference locally. Construct a purpose-built projection; do not serialize a complete game object and then attempt to remove sensitive fields. An explicit cloud selection with consent off returns a local alternative or unavailable. Automatic provider selection must skip cloud.

Revocation increments the relevant generation before new work can be admitted. Cancel future sends, invalidate matching caches and discard late results. Request identity must include the necessary session, consent, backend and account generations. A response from an older context cannot restore state, start playback or repopulate cache. Apply the same gate to API, subprocess, retry, error, cancellation and cache routes.

Microphone access defaults off and applies only during deliberate push-to-talk. It does not permit disk recording, corpus collection, account linking or cloud processing.

Every deliberate team create/join requires newly checked sharing consent in the same action. Reject absent consent before any network request. No automatic join, persisted room credential or passive view-only mode is part of the initial protocol. Friendship and accepted invitations do not grant gameplay sharing; the joining user must still consent.

## Public hero statistics request and cache

DEC-PICK-STATS and STATS-001–003 govern this optional flow. A separate Settings switch defaults off. Explain the purpose, exact request fields, provider and cache behavior before opt-in. Sign-in, a draft, provider selection and other consent states cannot enable it. The provider sees the client's IP address, own hero ID and request time. The approved ceiling allows the manually chosen bracket as well, but the current pick-card route does not send it; sending it needs an owner-approved change request and a consent specification that names the field, with the Settings consent copy updated in the same change. The separate v1 suggestions list uses at most four fixed public-table requests per day and sends nothing user- or match-specific; the provider still sees the client IP address and request time. Position/bracket filtering is local.

The native host owns the HTTPS request to the selected, fixed provider origin, with OpenDota first. Validate the closed outgoing projection before transport. The only request data are the admitted own hero ID and, within the approved ceiling, an optional manually chosen bracket (not sent by the current implementation). Provider and dataset selection are routing choices. Exclude player names, account and match IDs, ally and enemy heroes, images, voice, memory and game clocks. The renderer has no provider request authority. Keep provider I/O outside intake and critical warning paths. Apply the current consent and own-pick generation when sending, retrying, receiving and caching.

The cache stores only public aggregate tables for the requested own hero, keyed by provider, dataset, own hero and optional bracket with the provider's data window and fetch time. Entries are fresh for less than 24 h, visibly stale from 24 h to less than 7 d, and discarded at 7 d. The local keys can reveal which heroes were queried. Exclude Draft Bar observations, session links and player data from this cache, and keep cache data out of logs, exports and crash reports. On revoke, stop sends, cancel work, clear displayed values, discard late results and delete the local statistics cache. A deletion failure keeps the cache inaccessible and reports the failure. Local gameplay continues independently.

### OpenDota hero benchmarks (STATS-005)

A separate Analytics switch `benchmarks_on` defaults off and is the consent for `GET /api/benchmarks?hero_id=<id>` (and the parameterless `GET /api/heroes` for ID mapping). A second, separate switch `benchmarks_bracket_on` defaults off, is effective only while `benchmarks_on` is on, and names one added field: `bracket`, an integer 1–8, sent to `api.opendota.com` together with the hero ID, only when the player has chosen that bracket in the hero-statistics settings. The bracket is the player's rank filter, never read from the game or an account, and the host reads the stored choice; the renderer supplies no request value. The provider sees the client IP address, the hero ID, the bracket when sent, and the request time. Existing users who enabled `benchmarks_on` earlier send the hero ID only until they switch on the second opt-in. The consent copy for each switch names its fields and recipient. Cache entries are keyed by hero ID and bracket (all-ranks key unchanged). Turning `benchmarks_bracket_on` off cancels in-flight work, discards late results and deletes the bracket-specific cached values; turning `benchmarks_on` off deletes the whole benchmarks cache; a deletion error is reported and keeps the cache inaccessible. The request ledger (four per rolling 24 h, shared with `/api/heroes`) survives withdrawal. See [HERO-BENCHMARKS.md](../design/HERO-BENCHMARKS.md) and DEC-BENCHMARKS-BRACKET-20261221. Provider terms for OpenDota remain open.

## Kohbor news feed (Overview)

DEC-OVERVIEW item 4 and UPDATE-005 govern this route. It is on by default; the first view of the news column and the Settings page disclose it, and a persisted Settings switch turns it off, after which nothing is requested.

- **Origin.** The native host fetches only `https://raw.githubusercontent.com/Freshair129/kohbor-updates/main/news.json` and images under `images/` of the same repository path. The host and paths are compile-time constants; the renderer and the feed cannot supply a host, path or query.
- **What leaves the PC.** A plain GET with a generic `Kohbor` user agent. GitHub sees the client IP address and the time. No account, Steam, match, history or other user data is sent.
- **When.** Once at app start with one retry, and again only when the user presses retry. Not on a timer.
- **Transport.** The existing WinHTTP transport (no new dependency): no proxy, no redirects, no cookies, 4 s connect and 10 s total, 256 KiB cap for the feed and 512 KiB per image.
- **Validation and cache.** The file is validated against [news-feed.schema.json](../../contracts/news-feed.schema.json) and accepted or rejected whole. The last valid file is cached in `news-cache/` in the app data directory with its fetch time and SHA-256; images are kept only when their bytes match the declared SHA-256 and format, and unreferenced images are removed. Images reach the renderer as `data:` URLs, so no content-security-policy host is added.
- **Links.** A link opens in the system browser only from the validated feed, by post id and link index, and never during a match.
- **Logs.** Outcome codes, attempt numbers and HTTP status only; never a URL, query or feed content.

## Kohbor game data delivery (enemy-timer tables; Game Data names and images)

DEC-GAMEDATA-DELIVERY-20261220, DEC-GAMEDATA-TEXT-IMAGES-20261221, UPDATE-006 and UPDATE-007 govern this route. It is on by default; the first view of a page that uses delivered data and the Settings page disclose it, and one persisted Settings switch turns it off, after which nothing is requested. Status: specified, not built. No origin constant, no key and no signed manifest exists yet.

- **Origin.** One fixed public origin whose host and paths are compile-time constants (the public Storage bucket `game-data` of the owner's Supabase project). The renderer, a manifest and a table cannot supply a host, path or query. The path carries a build number and, for a file, a name taken from the verified manifest.
- **What leaves the PC.** A plain GET with a generic `Kohbor` user agent. The operator of the host sees the client IP address, the time and the build number: the installed Dota build for the cooldown tables (UPDATE-006), and the dataset build of the app release with the manifest's file names for names and images (UPDATE-007); that build and that list are the same for every user of one app release. No account, Steam, match, hero or hardware data is sent, and the request carries no token, also when sign-in is required. Sign-in uses the same Supabase project, so the operator could relate the IP address to a signed-in account; the disclosure says so. The platform's own request logs and their retention have not been read (open).
- **When.** At app start with one retry, and again only on a user action. Names and images are requested only while the set for the dataset build is incomplete, the same files whatever page or unit is open, and never during a draft, a pre-game or a match: a request due then waits until the match has ended.
- **Transport.** The existing WinHTTP transport (no new dependency): no proxy, no redirects, no cookies, a 10 s deadline per request. Caps: 64 KiB for a manifest, 256 KiB for a table, 1 MiB for the text file, 512 KiB for an image, 256 files and 8 MiB in total for one build.
- **Validation and cache.** A manifest is validated against [game-data-manifest.schema.json](../../contracts/game-data-manifest.schema.json) and accepted or rejected whole. Its signature is verified with a public key compiled into the app: a data key separate from the release-signing key and held by the owner. A manifest with a lower sequence number than the cached one, or for another build, is refused. Each file is checked for size and then SHA-256 before it is parsed; the text file must be JSON for the dataset build and an image must be a PNG. Verified files are cached in the app data directory with their fetch time and are never executed; game text is rendered as plain text and images reach the renderer as `data:` URLs, so no content-security-policy host is added. A failed check never replaces a verified file.
- **Switch.** With the switch off nothing is requested. The enemy timers then use the bundled path of UI-007; names and images verified earlier stay in use.
- **Logs.** Outcome codes, counts and byte totals only; never a URL, a build-specific path, a file name or file content.

## Local own-match history (Overview)

MEM-006 stores one entry per own match in `match-history.json` in the app data directory: the keyed match hash already used by the session tracker (GSI-INTAKE-SPEC §6), own hero, result, K/D/A, duration, end time, match type and source. The raw match ID, the SteamID64 and other players' names or identifiers are never stored. It is bounded to 500 entries, written atomically, never sent anywhere, and the user can clear it from the Overview. It falls under the "local journal, replay, history" row of the route matrix. Retention beyond the 500-entry bound stays with DEC-RETENTION.

## OpenDota own-match history (Overview)

DEC-OVERVIEW revision 4 and MEM-006 govern this separate optional route. Consent defaults off. Local history remains available without consent; OpenDota supplies only older own matches after the user opts in. The profile must expose public match data.

- **Endpoint and request.** The native host sends a GET to the fixed HTTPS endpoint `https://api.opendota.com/api/players/{account_id}/matches?limit=150&project=match_id%2Chero_id%2Cplayer_slot%2Cradiant_win%2Ckills%2Cdeaths%2Cassists%2Cduration%2Cstart_time%2Clobby_type%2Cgame_mode`. It uses the existing WinHTTP transport, which does not follow redirects or send cookies, and applies a deadline and body-size cap. The renderer cannot choose the host, path, account ID or fields.
- **What leaves the PC.** The path contains only the user's own positive 32-bit Steam account ID, derived from a fresh GSI admission whose ownership is verified. No SteamID64 or match ID is sent. OpenDota sees the account ID, client IP address and request time; the `project` query names only the fields above.
- **When.** The user must opt in before any request. The Overview may make one automatic on-demand request per app start; an explicit retry is allowed within a budget of at most four network-reaching requests per rolling 24 hours. A private profile, empty result, 404, rate limit and offline outcome remain distinct.
- **Storage.** The files below are in the app data directory:
  - `opendota-settings.json` stores a schema version and consent flag, plus the 32-bit `account_id` only while consent is enabled; revocation removes the ID.
  - `opendota-history-cache.json` stores a schema version, fetch time and at most 500 projected own-match entries. Match IDs are replaced by the same installation-keyed HMAC used by local history; the raw match ID and SteamID64 are not stored.
  - `opendota-request-ledger.json` stores a schema version and request-attempt timestamps only. It contains no account or match identifier and remains after revocation so revoking and re-enabling cannot reset the request budget.
- **Revocation and clear.** Revocation stops future requests, cancels in-flight transport, discards late responses, removes the saved account ID and deletes the OpenDota history cache. The Overview's Clear history action deletes both `match-history.json` and `opendota-history-cache.json`, but preserves consent and the request-budget ledger. Deletion failures are reported.

The request-field projection, response conventions and `lobby_type`/`game_mode` classifications include offline assumptions documented in the implementation; they are not claims of live provider verification.

## Team sharing admission and transport

Admit an outgoing sample only when all of the following are known and valid: game application identifier 570, explicit playing activity, verified active local player ownership, canonical positive match identifier, exact Radiant/Dire team, pregame or in-progress state, and every required stat. Spectator, selected-unit ambiguity, missing identity, malformed JSON/schema or incomplete stats invalidate the previous publication immediately.

The initial stat projection contains only:

| Field | Valid domain |
|---|---|
| Hero | Canonical game hero key for the verified local player |
| Level | Integer 1–30 |
| HP / maximum HP | Integers 0–100,000 / 1–100,000; HP cannot exceed maximum |
| Mana percentage | Integer 0–100; do not fabricate absolute mana |
| Alive | Explicit boolean; never infer from HP or respawn countdown |
| Respawn seconds | Explicit integer 0–600 |

Abilities, items, positions, economy and other players' data require a separately versioned contract and permission change. They must not silently enter this projection.

Recipients must be authorized room members with the same room-scoped match binding and team. Raw match and platform identifiers remain local. A scoped hash is an equality fence, not anonymity or official game attestation. The relay operator can read shared stats; do not claim end-to-end encryption.

Remote relay transport requires HTTPS. Literal loopback HTTP is allowed for local testing. Native transport rejects redirects, URL credentials, query strings, fragments and arbitrary paths; accepts a validated root origin only. The renderer cannot submit arbitrary requests or receive the member token. A new product must select and version its wire identifiers and hash domain explicitly; changing protocol strings does not preserve interoperability automatically.

Bound the initial service: five members including owner; four-hour room lifetime; membership expires after 30 seconds without sync; at most 100 rooms; requests at most 4,096 bytes; responses at most 32 KiB. Default rate limits are create 10/minute/IP, join 20/minute/IP, sync at least 200 ms apart/member, and at most 1,024 limiter entries. Reject unknown schema keys. Do not trust forwarded client-IP headers without an explicit deployment design. No public room inventory, cross-origin renderer access, or cacheable room response.

Use one asynchronous request in flight, outside telemetry and critical-warning paths. Nominal sync cadence is 500 ms, request timeout 1,500 ms and bounded transient retry 0.5–5 seconds. After a transport failure, successfully publish a null scope/sample probe before resuming stats. Duplicate/regressed sequence numbers and obsolete room generations are rejected.

Age accumulates conservatively from source age, publisher upload bound, relay elapsed time, complete receiver round-trip time and local UI elapsed time. Use monotonic durations, not wall-clock comparison between computers. Live age is at most 2,000 ms; older data becomes null/stale. Polling cannot refresh an old observation. The UI expires data even if its event stream stops.

Ability and cooldown sharing (PEER-010, DEC-PEER-ABILITIES) uses its own opt-in `abilities` scope, off by default, and its own closed DTO. Vitals consent never implies it. Withdrawing the scope stops publication and clears received ability state.

Leave immediately clears local credentials and peer state and invalidates pending work; remote deletion is best effort. Owner leave/expiry closes the room. Invitation rotation blocks future use of the old generation but does not evict current members; kick and rotation are distinct operations. Relay restart clears its memory. Never promise instantaneous remote erasure during a disconnection.

### Product-health measurement consent (`P-HEALTH`, invite-only alpha)

Owner decision DEC-MEASURE-HEALTH-20261221 approves the change request for this one purpose only; the field list, screen, send gate, revoke and delete are MEASURE-001 to MEASURE-003, and the full draft text is [the proposal](../governance/proposals/CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md) (Part 2). The switch is off by default and separate from every other consent; nothing is sent during a draft, pregame or live match. The consent text must say that the hosting provider sees the sender's IP address and keeps it in its own logs for a period Kohbor does not control; Kohbor's own tables and functions store no IP. The platform-log retention of the hosting plan is re-checked and recorded before the switch is shown to any invitee and on any plan change; `auth.sessions.ip` is a table outside that period. Alpha scope is at most 20 invitees and no purchases. Public sign-up, purchases, any stored IP, minors and the other three purposes (`P-USAGE`, `P-DETECT-FEEDBACK`, `P-DETECT-SAMPLES`) are not approved. This is not legal advice; `DEC-PRIVACY-LEGAL` and `DEC-RETENTION` stay open and the retention numbers are working values.

### Device list and reporting (invite-only alpha)

Owner decision DEC-DEVICE-LIST-20261224 ([record](../governance/records/2026-12-24-dec-device-list.md); its entry in `contracts/decisions.json` and the PEER-009 wording are still to be applied). A separate switch on the Account page, off by default and kept per account. Sign-in and every other consent leave it off. While on, the PC sends every 2 minutes the fixed label "Windows PC", the platform and the app version to Kohbor's own Supabase project; the server adds the time, and the IP address and country taken from the request. Kohbor keeps the latest values per signed-in session, with no history of past addresses or times, to show the account its own devices and to plan server locations (country counts only). Rows not seen for 90 days are deleted daily. Switching off removes that PC's row; if the PC is offline, the removal is retried while signed in. Independently of this switch, the hosting provider keeps the request IP in its sign-in session table and its platform logs. The traffic-data retention question (DEC-AUDIT-PACK-A-20261215, D3) stays open and public sign-up is not covered. This is not legal advice.

Screen text (Thai): ถ้าเปิด แอปจะส่งให้เซิร์ฟเวอร์บัญชี Kohbor (Supabase) ทุก 2 นาที: ชื่อกลาง “Windows PC”, รุ่นแอป และเวลาที่ออนไลน์ โดยเซิร์ฟเวอร์จะบันทึก IP และประเทศของคุณ เพื่อให้คุณดูอุปกรณ์ของตัวเอง และให้ Kohbor วางแผนตำแหน่งเซิร์ฟเวอร์ เก็บไม่เกิน 90 วัน ปิดแล้วข้อมูลของเครื่องนี้จะถูกลบ

Screen text (English): When on, the app sends the Kohbor account server (Supabase) every 2 minutes: the fixed name “Windows PC”, the app version and the time it is online. The server records your IP and country, so you can see your own devices and Kohbor can plan where to put servers. Kept at most 90 days; switching off removes this PC's record.

### Support tickets (`P-SUPPORT`, invite-only alpha)

Consent is per ticket and is not remembered: nothing is sent before "Agree and send" on a review that shows every field and image as it will be sent. Diagnostics are a separate box, not ticked in advance. No setting, sign-in or other consent sends a ticket. A ticket agreed to during a match waits in a queue on the PC and is sent after the match; a queued ticket can be cancelled.

Fields: the closed list in [support-ticket-fields.json](../data/support-ticket-fields.json). The server links the ticket to the signed-in account. Recipient: Kohbor's own Supabase project; readers are the project owner and the admins in the project's admin list, through the admin web page. Each admin open is logged. The hosting provider sees the sender's IP address, approximate location and TLS fingerprint in its platform logs (about 1 day on the plan checked on 2026-12-24; re-check on a plan change). Kohbor stores no IP in the ticket.

Keep and delete: the ticket is deleted 180 days after it is closed; diagnostics and images 90 days after it is closed; the admin read log after 12 months; the reference of a deleted ticket (account id and report reference) after 12 months. An open ticket has no end date. The user can delete a ticket at any time, which removes its images; deleting the account removes its tickets. Provider backups expire on the provider's schedule.

Screen text (from `apps/desktop/src/support/copy.ts`):

Thai:
- ส่งให้ Kohbor และเก็บในโปรเจกต์ Supabase ของ Kohbor ผู้อ่านคือเจ้าของโครงการและผู้ดูแลที่เจ้าของแต่งตั้ง
- ทิกเก็ตผูกกับบัญชี Kohbor ของคุณ จึงรู้ว่าใครแจ้งและตอบกลับได้ ข้อมูลนี้แยกจากรายงานสุขภาพแอป
- Supabase เห็น IP, ตำแหน่งโดยประมาณ และลายนิ้วมือ TLS ของการเชื่อมต่อ และเก็บใน log ของตนประมาณ 1 วัน Kohbor ไม่บันทึก IP ลงในทิกเก็ต
- ลบหลังปิดเรื่อง 180 วัน ข้อมูลเครื่องและแอปลบหลัง 90 วัน คุณลบทิกเก็ตได้ทุกเมื่อ ข้อมูลสำรองหมดตามรอบของผู้ให้บริการ
- (with images) ภาพลบหลังปิดเรื่อง 90 วัน หรือทันทีเมื่อคุณลบทิกเก็ต

English (agent translation, not reviewed):
- Sent to Kohbor and stored in Kohbor's Supabase project. The project owner and admins the owner appoints read it.
- The ticket is linked to your Kohbor account, so we know who sent it and can reply. It is kept apart from app health reports.
- Supabase sees your IP address, approximate location and TLS fingerprint and keeps them in its logs for about 1 day. Kohbor does not put your IP in the ticket.
- Deleted 180 days after the ticket is closed; app and computer details after 90 days. You can delete a ticket at any time. Provider backups expire on the provider's schedule.
- (with images) Images are deleted 90 days after the ticket is closed, or at once when you delete the ticket.

### Kohbor Online consent *(Deferred: applies when the online service is released.)*

Kohbor Online is offered once at account creation and again from settings. The screen has two unticked boxes, one per purpose: *live counsel* (live state during a match, only while a counsel feature is on) and *analytics* (the match digest after a match). Beside each: the exact field groups, why, where they are stored, what never leaves, and the recipient (Kohbor's own server and each model vendor in use). Neither is pre-ticked; signing in, buying a subscription or credits and pressing a button elsewhere do not grant them; declining both leaves a signed-in account with packs and social only. Revoking is as easy as granting. Revoking increments the generation before new work is admitted, stops uploads at once, discards late responses and asks whether to keep or delete the stored history. The consent version is stored on both sides; a changed purpose, field group or vendor category raises the version and asks again.

### Memory, voice audio and improvement use *(Deferred: applies when the online service is released.)*

These are three more separate consents, each off by default and never pre-ticked, each with its own purpose, fields and recipient. Memory: with the switch off the agent works from the current match and question only. Voice audio to a server is not offered at first release; if it ever is, it is its own switch after a no-retention, no-training vendor is contracted and the legal review is done. Improvement use: only de-identified digests and feedback from verified matches and only while on; turning it off stops future use, and the notice says removal from aggregates already built is not promised.

## Native, account and social authority

The native host owns admission, storage, transport, cancellation and operational permissions. IPC validates calling window/origin and typed arguments; frontend booleans are not authorization.

The server owns account permissions and social visibility. Every user has an account and signs in before using the app; the first launch needs the network, and afterwards the local core starts offline on the stored session (the required sign-in gate ships as the build flag `required-signin`, off by default and turned on for the next alpha build after its slices pass and the owner has run a native test; until a shipped build has it on, the alpha keeps optional sign-in; DEC-REQUIRED-SIGNIN-GATE-20261216). Private social actions and every online feature require an authenticated account. The online service has its own token audiences (`commerce`, `live`, `analytics`) beside `broker` and `relay`; a service rejects any other audience (ACCOUNT-007). Sign-out, revocation and account switch invalidate account work without locking the local core.

Keep account credentials at the account broker. The relay receives neither account JWTs nor private account identifiers. Native code owns member credentials; social storage does not store relay member tokens or room secrets. Registered relay proofs and one-use admission tickets have distinct purposes, expiries and replay protection. Revalidate room owner, generation and capacity after an asynchronous broker exchange.

Presence defaults off and means online in the application, not inferred game activity. Expose only a safe display name and permitted public identity for authorized relationships. No public directory, private contact disclosure or last-seen history. Block/remove must invalidate unredeemed authorization according to transaction ordering; it does not promise immediate eviction from an existing room. Failed social admission must not silently fall back to another admission route.

## Persistence, erasure and secrets

### Online data store *(Deferred: applies when the online service is released.)*

The online data store persists only the allow-list of CR-ONLINE-ACCOUNT-AND-SERVER-DATA part 2.4 and never its deny-list (pixels, crops, replay files, other people's names, Steam ids or chat, microphone audio, raw match ids, card or bank data, prompt and answer text beyond the short re-delivery window, IP address history beyond rate-limit counters). Every table is keyed by account id; the service sets the account on its connection and row policies restrict every statement to it; no client-supplied id reads another account's rows; no client database role has a public policy.

Deleting the account removes the account rows and the online data store rows of that account at once. A forget marker is written before memory is deleted and is consulted by every recompute and restore. The only record kept is the existing deletion-ledger entry (keyed login-identity hash and deletion time, outside the database, purged 30 days after deletion and never while an earlier backup remains), reused as the suppression list for every new schema without adding a field. Nothing new is kept to block repeat grants. Orders and payment records that a law requires are kept detached from the account under DEC-STORE-RECORDS (open). The deletion screen shows the paid-credit balance, active subscription time and owned packs and says what ends; what happens to a paid balance is decided with the lawyer and the owner (open). Saved chat text is not stored until the owner decides.

The user can export their data (profile and settings, consent history, memory items, match list and digests, rollups, wallet statement, orders as references and amounts, subscription history, entitlement list, installation list), excluding other people's data, internal abuse scores and vendor payloads, by a short-lived link after a fresh sign-in.

A vendor is used only with a data processing term, a stated region and sub-processor list, encryption, a breach-notice term and deletion on termination; a model vendor additionally has no training on Kohbor inputs or outputs and a stated retention; a speech vendor, if ever used, does not store audio. Payment providers are controllers of payment data; Kohbor stores only opaque references. No vendor is named here.

Only an age band is kept, never a birth date; no behavioural advertising; no feature aimed at minors. The minimum account age and the purchase age are the lawyer's and are not stated here.

Microphone buffers never enter files, journal events, analytics or crash reports. Capture-only operation zeroes/drops buffers on release, hold limit and every cancellation/error/exit. Full STT integration must first specify bounded buffer ownership, decoder handoff and zeroization timing; a release-time deletion rule cannot silently become indefinite retention. User-facing events contain state/timing only. Benchmark audio requires separate speaker consent and remains on-device outside source control.

Player memory is derived locally. Agent memory kept on Kohbor's server follows the same rule (a forget marker is written first; sources at or before it are never re-learned by recomputation or restore). Clearing it writes a durable nondecreasing logical/epoch cutoff comparable with archive timestamps (not a persisted process-monotonic clock value) before removing the derived snapshot. Sources at or before that cutoff stay excluded after restart; same-second timestamps are excluded conservatively. An unreadable/corrupt marker fails closed instead of rebuilding forgotten data. Clearing derived memory preserves separately managed journal archives; the interface must explain this distinction. Unknown outcomes, death locations, ratings or style inputs remain unknown.

Secret/private keys and authentication tokens never enter prompts, ordinary logs, URLs or source control. Public verification keys may be version controlled and shipped. Provider keys belong only in the authentication channel for the selected provider. Signing private keys belong to the release service, separate from verification keys shipped to clients. Production storage for signing and provider keys, and key rotation/revocation, still need explicit platform decisions before those services ship.

Lab debug clips (LAB-002, DEC-LAB-DEBUG-CLIPS, owner decision in chat 2026-12-11) are one of two stored screen-image exceptions (the other is Lab UI evidence sets, below): only a build with the Lab feature, and only when `KOHBOR_LAB=1` and `KOHBOR_LAB_DEBUG_CLIPS=1` are both set at launch, stores scoreboard crops. The frames are unredacted (no name blackout in phase A) and can contain other players' names and avatars and any window over the scoreboard area, Kohbor overlays included. They stay in the local app-data folder `lab/lab-debug-clips/`, are never uploaded or logged (log lines carry numbers and the folder name, no path) and are never committed. The owner deletes them by deleting the folder or a `clip_NNNN` folder; the app keeps no index. At the 1 GB total cap saving stops; nothing is deleted automatically. Clips are diagnostic only.

Lab UI evidence sets (LAB-003, DEC-LAB-UI-EVIDENCE, owner decision in chat 2026-12-20) are the second stored screen-image exception: only a build with the Lab feature, with the Lab gate on (`KOHBOR_LAB=1`) and the saved in-app Lab switch on (off by default; a header chip shows while it is on), stores them. A set holds the whole monitor that shows the visible Dota 2 window, the whole monitor that shows the Kohbor control window (one image when both are on the same monitor) and the control window's own rendered view, taken when a UI or phase event occurs or the owner presses the Lab capture button, in any phase and never from a timer. No other monitor and no other Kohbor window is captured. The images are unredacted and can contain other players' names and avatars, chat, the owner's own name and any other program visible on those monitors; the record beside them holds enumerations and numbers only, with no hero names, player names or free text. While Kohbor's own window displays player names, the Kohbor-side images are not taken and the set says so. Sets stay in the local app-data folder `lab/ui-evidence/` with an append-only index, are never uploaded, never logged with image content or a path, and never committed; the owner deletes them by deleting the folder. At the 1 GB total cap saving stops; nothing is deleted automatically. Sets are diagnostic only and are never acceptance evidence. Any upload or sharing of a set would need the consent specification of AGENTS.md and its own owner-approved change request.

Lab match recordings (LAB-004, DEC-LAB-MATCH-RECORDER, owner approval in chat 2026-12-23) store the admitted game-state payloads of a played game, which are live game state and therefore user data. Only a build with the Lab feature, with the Lab gate on and the saved recorder switch on (off by default; a header chip shows while it is on), stores them. Before a payload is written the authentication token, account identifiers, player names, chat text and wearables are removed at every depth; the match id is kept so that the replay can be joined. Recordings and any database built from them stay in the local app-data folder `lab/match-recorder/`, are never uploaded, never logged with content or a path, and never committed; the owner deletes them by deleting the folder. At a limit saving stops; nothing is deleted automatically. Recordings are diagnostic only. The local tool that builds the database and the report (`tools/lab_timeline.py`) sends nothing. When the owner runs the `/kohbor-test` command in an agent session, the report text (requirement ids, outcomes, counts, game clock, recording ids, own hero id and the Dota build; no match id, account identifier or name) is read by the agent and so reaches that agent's model provider; the command reads no image, raw recording, log or database.

No upload of gameplay facts, crash reports or diagnostics happens without the player's accepted consent for that purpose, and the client contains no third-party telemetry or analytics SDK. Local audits contain sanitized reason codes/metadata, never forbidden payloads or credentials.

### Account sessions, credentials and offline cache

The account-session, credential-storage and cache rules below are adopted from ACCOUNT-IDENTITY-REVIEW rules 12–14:

- **Rule 12:** Kohbor issues its own session. A short access token (proposed 15 minutes) and an opaque rotating refresh token (proposed 30 days idle expiry), bound to the device key, stored server-side as a hash. Reuse of a rotated refresh token revokes the session. One active session per account for sharing purposes; a new-device sign-in pauses every Share list entry until the user confirms.
- **Rule 13:** Tokens live in the native host only, never in the renderer, a URL or a log. At rest: Windows DPAPI current-user blobs. DPAPI does not stop malware running as the same Windows user.
- **Rule 14:** The app starts and runs every local feature with no network once the installation has signed in (CORE-001). A signed-in user with no network, within the offline validity period (30 days from the last successful online refresh), sees "signed in, offline": the cached friend list is shown read-only, nothing is sent or received, no dialog appears, and no retry runs on the telemetry or critical-alert path (ALERT-001; PEER-006 retry bounds). Local cache: own friend code and display name, online session state and consent copy, friend list (names and codes), Share list entries and scopes, tokens, device key, pair secrets. All of it is deleted on sign-out and account switch (CORE-003).

Rule 14 defines cache removal on sign-out or account switch and sets no elapsed-time cache TTL. The offline validity period is a separate time limit on offline use of the stored session, not a cache TTL: when it has run out, when the clock was set back, or when the server reports the session revoked, a sign-in-needed screen is shown and player-facing outputs stop, but never during a match (the lock waits for the end of PostGame; CORE-001, DEC-REQUIRED-SIGNIN-GATE-20261216). A stored session cannot be revoked while offline, so the validity period is also the longest time a revoked account keeps working offline, plus at most one match. The proposed access-token and refresh-token lifetimes in rule 12 remain proposals, not frozen numeric values.

## Decisions that must be closed before the affected feature ships

Record concrete values and owners for journal retention/size/deletion, private social-record retention and cleanup, service audit retention, and key rotation/revocation. Account credential storage and cache lifecycle follow ACCOUNT-IDENTITY-REVIEW rules 12–14 above. A feature with undefined persistence behavior cannot ship persistent records. Also record owners and values for retention of match digests, live session logs, memory items, saved answers, consent history, audit and operational logs and backups; the offline validity of a stored session; the lawful basis per purpose and the cross-border mechanism for each vendor and the host region; the breach-notification procedure; statutory periods for orders; minimum and purchase age; a data protection officer; and processing records. These decisions must not weaken the route matrix implicitly.

Inspect actual outbound payloads and filesystem writes during success, failure, retry, cancellation, sign-out and revocation. Static review/unit tests alone cannot prove runtime no-egress.

## Changelog

| Version | Date | Change |
|---|---|---|
| 0.3.15 | 2026-12-23 | DEC-LAB-MATCH-RECORDER adds the Lab-only match recording route (LAB-004): local game-state payloads with the match id, identifiers and chat removed, saved switch, stop at limit without deletion, never uploaded. |
| 0.3.17 | 2026-12-24 | DEC-DEVICE-LIST-20261224 adds opt-in device reporting that keeps the latest IP address and country per signed-in session (invite-only alpha). |
| 0.3.18 | 2026-12-24 | Adds the support-ticket route and `P-SUPPORT` consent for what main already sends (DEC-SUPPORT-TICKETS-20261224). |
| 0.3.16 | 2026-12-23 | DEC-LAB-MATCH-RECORDER slice 3 (owner: build it, chat 2026-12-23): the local timeline tool and what the `/kohbor-test` command lets an agent read. No new upload route and no new stored field. |
| 0.3.14 | 2026-12-21 | DEC-GAMEDATA-DELIVERY-20261220 and DEC-GAMEDATA-TEXT-IMAGES-20261221 add the public game-data delivery route (UPDATE-006 cooldown tables, UPDATE-007 Game Data names and images): one fixed origin, signed manifest, one Settings switch on by default with disclosure, no request during a match for names and images. Specified, not built. |
| 0.3.10 | 2026-12-11 | DEC-LAB-DEBUG-CLIPS adds the Lab-only debug clip route (LAB-002): local unredacted scoreboard crops, two launch switches, stop at cap without deletion. |
| 0.3.12 | 2026-12-20 | DEC-LAB-UI-EVIDENCE adds the second Lab-only stored screen-image route (LAB-003): local unredacted whole-monitor images of the Dota and Kohbor monitors and the control window view, saved Lab switch, stop at cap without deletion, never uploaded.
| 0.3.11 | 2026-12-12 | CR-SECURITY-PRIVACY-ONLINE-SERVICE: Kohbor online service column, Kohbor Online and memory, voice-audio and improvement consents, account-before-use authority, online data store persistence, erasure, export, processors and age (all deferred until the online service is released). |
| 0.3.9 | 2026-11-25 | DEC-AI-PROVIDERS records per-provider consent and DPAPI keys, fixed/loopback/custom routes, no redirects, match-phase blocking and loopback disclosure. |
| 0.3.8 | 2026-11-23 | DEC-OVERVIEW adds the Kohbor news route (UPDATE-005) and the local own-match history (MEM-006). |
| 0.3.6 | 2026-11-20 | DEC-PICK-STATS adds a separate public hero statistics route, opt-in and cache erasure rules (STATS-001–003). |
| 0.1.0 | 2026-11-10 | Initial neutral privacy and security target, with separate permissions, authority and unresolved operational decisions. |


## Related engineering diagrams

- [DGM-005 — Independent external data routes](../diagrams/INDEX.html#DGM-005)
- [DGM-020 — Consent and upload gate (deferred)](../diagrams/INDEX.html#DGM-020)
- [DGM-021 — Entitlement and snapshot (deferred)](../diagrams/INDEX.html#DGM-021)

Read each figure with its catalog notes and linked SRS requirements. Short labels do not replace failure, consent or cancellation guards. The [diagram index](../diagrams/README.md) provides editable sources and maintenance rules.
