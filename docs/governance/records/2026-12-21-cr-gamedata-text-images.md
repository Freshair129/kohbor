# CR draft: text and images of the Game Data page delivered from the owner's server (new UPDATE-007, amended UI-025 and DATA-006), 2026-12-21

Status: **APPROVED by the owner on 2026-12-21 and applied.** Owner words (Thai, chat with the lead): "อนุมัติตามแนะนำ", recorded as `DEC-GAMEDATA-TEXT-IMAGES-20261221`. Applied as written: UPDATE-007, the three UI-025 edits, the DATA-006 sentence, the `text` and `image` file kinds of `contracts/game-data-manifest.schema.json` and the security lines (SECURITY-PRIVACY 0.3.14). The seven questions of section 11 are answered as this draft proposes (the target milestone M6 is the lead's planning entry; the final wording of every text stays the owner's). The app-side build steps 1 to 6 of section 13 may start; key creation, signing, upload and the first publish stay with the owner. The text below is the draft as approved; where it says draft, proposed or not applied, read it as the state before the approval.

Status when drafted: DRAFT, nothing applied and nothing approved. Drafted by an agent on the owner's request in chat on 2026-12-21 (governance-change route, tier T3 of `docs/delivery/AGENT-WORKFLOW.md` section 10). The request is a request to draft. It is not an approval of this text, and it is not a decision that game text and images may be served from a public host: `DEC-GAMEDATA-DELIVERY-20261220` did not select option P4b (numbers plus images) and lists the rights position of hosting game text or images as not decided. No code, upload, key, route or spend is authorised by this record. `contracts/requirements.json`, `docs/security/SECURITY-PRIVACY.md`, the decision texts and the design documents are not edited by this draft.

Owner words that started this draft (chat session of 2026-12-21, recorded by an agent):

- "นี่เราออกแบบกันไว้ก็คือเราไม่อัปขึ้น Git แต่เราจะอัปขึ้น เซิร์ฟเวอร์ซึ่งเราจะอัปขึ้น supabaseไม่ใช่หรอเราคุยกันไว้แบบนี้ไม่ใช่หรอ"
- "ร่างข้อกำหนดส่วนข้อความและภาพของหน้า Game Data เพิ่มก่อน และทำที่เหลือทั้งระบบให้ครบถ้วน"

This draft adds to `governance/records/2026-12-20-cr-gamedata-delivery.md` (UPDATE-006, the cooldown tables). It does not replace or reword that draft. Where both drafts name the same thing (origin, manifest, signature, Settings switch), this draft points to UPDATE-006 and adds only what text and images need.

Evidence classes used below, never mixed:

- **source reading**: files on `main` at `5c12553a`. Nothing was run.
- **file measurement**: sizes and counts of the bundle folder `b6997` in a local worktree (the folder is not in git).
- **storage listing**: one read of object names, sizes and dates from the storage tables of the owner's Supabase project on 2026-12-21. No file was downloaded and no public GET was made.

## 1. Search record (is there already a home for this topic?)

Search terms and hits (repository at `5c12553a`, paths `docs`, `contracts`, `tools`, `apps`): "text bundle" 3 files, "image bundle" 3, "gamedata-b" 14, "P4b" 11, "portrait_landscape" 4, "game-raw" 2. Coordination folder: 4 design folders and 3 reports.

| Home found | What it already says | Used here as |
| --- | --- | --- |
| `contracts/requirements.json` UI-025 | The Game Data module; values, names, descriptions and portraits come from the Kohbor game dataset "bundled with the app. How updated datasets reach the app is specified separately."; acceptance says "no network request is made". | The requirement this CR amends. |
| DEC-GAME-ASSETS-20261129 | Kohbor may ship game images and game text; the owner accepts the copyright risk; images are generated and never committed. | The rights basis for shipping. It does not name a download route. |
| DEC-GAMEDATA-DELIVERY-20261220 | Delivery from the owner's server for cooldown tables: P1a public bucket `game-data`, P2a gated publish, P3a signed manifest, P4a numbers and ids only. P4b not selected. | The route this CR extends. A new owner decision is needed for text and images (section 9, question 1). |
| `governance/records/2026-12-20-cr-gamedata-delivery.md` | UPDATE-006 draft, manifest shape, security entry, publish gate. | Reused, not repeated. |
| `coord:design/game-data-delivery-20261209/DESIGN.md` and `REVIEW.md` | Full delivery design. Profile `text_images`: never in git, in the installer, over the channel "only files whose hash the client does not hold". Review amendment A5: `text_images` not in the first slice; it ships in the installer until egress and rights are decided. | The design this CR follows for the installer copy and for fetching by hash. Not approved text. |
| `coord:reports/2026-12-10-owner-decision-game-data-pipeline-d1-d5.md` | Owner accepted D1 to D5 in chat (dataset primary, signed per-build bundles, separate data key, on by default with disclosure). Addendum: there is no rights team; rights questions stay with the owner. | Context for section 9. That note is not a DECISION-LOG entry. |
| `apps/desktop/src-tauri/src/gamedata_bundle.rs`, `resources/gamedata/README.md` | The host reads text and one portrait per unit from `<resource dir>/gamedata/b<build>/`. Local files only. | The reader this CR extends with a second place to read from. |
| `tools/gamedata/upload_storage.py` | Uploads a run to the buckets `game-raw` (private) and `game-data` (public). | The existing upload tool. It signs nothing. |

No existing document specifies how the text and images of the Game Data page reach an app that does not carry them. That is the gap this CR fills.

## 2. What is true today

| Fact | Evidence class |
| --- | --- |
| The Game Data page reads its numbers from a file compiled into the app (`apps/desktop/src/assets/game-data/7.42/gamedata-b6997.numbers.json`, dataset build 6997). | source reading |
| It reads names, descriptions and portraits through the host commands `gamedata_text` and `gamedata_image`, which read only `<resource dir>/gamedata/b6997/`. There is no download code. | source reading |
| When that folder is absent the page still works: names are made from unit ids, portraits are placeholders, and one line says so (`textMissing` in `apps/desktop/src/copy.ts`). | source reading |
| The folder is git-ignored. A build has it only when someone copied it into the build worktree before building. No build script checks for it. | source reading |
| One bundle exists locally: build 6997, run `4dc05d8f-8c2e-4d15-9a9d-3372899e16b1`. Text file 287,800 bytes; 68 PNG files, 1,427,141 bytes in total, largest 148,221 bytes (57 named `__portrait_landscape.png`, 11 named `__portrait_selection.png`); its `manifest.json` lists a SHA-256 for each file. | file measurement |
| The numbers file compiled into the app has the same run id and the same SHA-256 (`e7eadd3d...925af`, 255,327 bytes) as the numbers entry of that bundle's manifest and the same size as the object in the bucket, so the existing text and image set belongs to the numbers the app shows. | source reading, file measurement, storage listing |
| The host reads only `__portrait_landscape.png`. The 11 `__portrait_selection.png` files are not read by any command. | source reading |
| The public bucket `game-data` of the owner's Supabase project holds 138 objects, 3,368,631 bytes, all created on 2026-11-29: `datasets/6997/<the same run id>/` with 71 objects (manifest 10,744 bytes, numbers 255,327 bytes, text 287,800 bytes, and images), `assets/` with 66 PNG files (1,387,397 bytes), and `datasets/index.json` (222 bytes). The private bucket `game-raw` holds 209 objects. | storage listing |
| Those objects carry no signature. The bundle's `tool_commit` ends in `+dirty`. | file measurement |
| The app contacts that bucket nowhere. | source reading |

So the owner's statement is correct for the publishing side: the text and images of build 6997 were uploaded to Supabase on 2026-11-29 and are not in git. What is missing is the requirement, the integrity check and the app code that would read them from there.

## 3. Why a change request is needed

1. UI-025 says the dataset is "bundled with the app" and its acceptance says "no network request is made". A download of the page's text and images contradicts both until the text changes.
2. It is a new use of an outbound route. `AGENTS.md` allows downloads of public, non-user data without consent when nothing beyond an ordinary HTTPS request is sent, but the route still needs its own requirement text, acceptance and security entry.
3. It moves Valve text and art from "shipped inside the installer" to "served from a public host". DEC-GAMEDATA-DELIVERY-20261220 left that undecided. It is the owner's rights decision.
4. The files are larger than a cooldown table (about 1.7 MB against under 256 KiB), so the size caps and the timing rule of UPDATE-006 do not fit as written.

## 4. What this CR would do (proposed, not applied)

| Item | Proposed change |
| --- | --- |
| **UPDATE-007** (new; the next free id in module `update` after UPDATE-006, confirmed when applying) | "Game Data text and images for the dataset build." Statement and acceptance in section 5. Priority and milestone for the owner to name. |
| **UI-025** (amend) | Three edits in section 5: where the dataset comes from, the line that states where names and portraits came from, and the acceptance sentence about network requests. |
| **DATA-006** (amend) | One more sentence beside the one in the 2026-12-20 draft: a delivered text and image set carries its build, source run identifier and file hashes. |
| `contracts/game-data-manifest.schema.json` (the contract proposed on 2026-12-20, written when applying) | Two more file kinds in `files[]`: the text file and the image files (section 6). |
| `docs/security/SECURITY-PRIVACY.md` | The route entry proposed on 2026-12-20 gains the text and image lines of section 7. |
| A new owner decision (proposed id `DEC-GAMEDATA-TEXT-IMAGES-<date>`, text by the owner or the integration owner) | Selects serving text and images from the public bucket (the former option P4b, for the Game Data page only) and records the owner's rights position for it. |
| Release procedure (owner-run tooling, not a product requirement) | The installer build carries the text and image set of its dataset build and checks every file against the set's manifest, in the way the 0.4.0-alpha.6 build script in the coordination folder checks the built-in announcer packs (section 8). |
| SRS, RTM, scenarios | Regenerated by `tools/render_requirements.py`. No hand edit. |

Not changed: any threshold, the timers, hero identification, UPDATE-005, UPDATE-006 as drafted, DEC-GAME-ASSETS-20261129, the rule that no Valve text or art is stored in the repository.

## 5. Proposed requirement text (for the owner's read)

**UPDATE-007 Game Data text and images for the dataset build**

Statement: While the app holds no complete verified text and image set for its dataset build (the build of the game dataset numbers compiled into that app release), the native host shall request, from the fixed origin of UPDATE-006, the manifest for that dataset build and then every text and image file the manifest names that the host does not already hold with the same SHA-256. It shall do so at app start with one retry and otherwise only on a user action, under the transport rules of UPDATE-006 (HTTPS, no redirects, no cookies, a 10 s deadline per request, a generic `Kohbor` user agent), sending only the dataset build number and the file names of the manifest in the path, and no account, Steam, match, hero or hardware data. The set of files requested shall depend only on the manifest and on the files the host already holds, never on which unit, page or tooltip the user opens. No request of this requirement shall start while admitted game state reports a draft, a pre-game or a match in progress; a request due in such a phase waits until the match has ended. Limits: 64 KiB for the manifest, 1 MiB for the text file, 512 KiB for one image, 256 files and 8 MiB in total for one build. The manifest is validated and its signature verified as UPDATE-006 states. Each file is checked for size and then SHA-256 before it is parsed; the text file is used only when it is valid JSON whose build equals the dataset build; an image is used only when it is a PNG. Verified files are stored in the app data folder with their fetch time and are never executed. Game text is rendered as plain text (UI-025) and an image reaches the renderer only as a `data:` URL. The Settings switch and the disclosure of UPDATE-006 cover this requirement: with the switch off nothing is requested, and files that were verified earlier stay in use.

Failure behaviour: A network error, an HTTP error, a missing manifest, an oversized file, a wrong hash, a bad signature, a manifest for another build, a text file that fails its check or an image that is not a PNG never replaces or removes a file verified earlier, and a file that fails a check is never used. The Game Data page then keeps what it has: a name without text is made from the unit id and a unit without an image shows the placeholder, each with its reason. The page states the outcome with a reason code and offers a retry. Logs carry outcome codes, counts and byte totals only, never a URL, a file name or file content.

Acceptance AC-UPDATE-007: given a scripted transport that returns a valid signed manifest and files; a set already complete in the installer; a set complete in the cache; a network failure then success; HTTP errors; a missing manifest; an oversized text file, image and total; a wrong hash; a bad signature; a manifest for another build; a text file for another build; a file that is not a PNG; a start during a draft, a pre-game and a match; and the switch off; when the host starts, retries and the renderer opens the Game Data page; then with a complete set in the installer or in the cache nothing is requested; otherwise only the fixed origin and the paths for the dataset build are requested, at most two attempts per start, and the same files are requested whatever page or unit is opened; nothing is requested during a draft, a pre-game or a match and the request runs after the match ends; verified files are stored and shown; every failure keeps the files verified earlier and shows its reason; a file that fails any check is never shown; with the switch off nothing is requested and earlier files stay in use; the request carries only the dataset build number and manifest file names; and no test touches the network.

Evidence: required classes synthetic and native; `new_build_status` NOT_RUN. No synthetic, native or live result exists.

**UI-025 edits (proposed)**

1. Source bullet, last two sentences become: "...built by Kohbor's data pipeline from named sources. Its numbers are bundled with the app. Its names, descriptions and portraits for the same build are carried in the installer or delivered under UPDATE-007."
2. New bullet after "Portraits": "**Where names and portraits come from.** The module states whether its names, descriptions and portraits are in the app, were downloaded, are being downloaded, wait for the end of a match, or are not available with the reason, and offers a retry after a failed download."
3. Acceptance, the clause "no network request is made" becomes: "the module itself makes no network request, and the only request for its names, descriptions and portraits is the host's request under UPDATE-007".

**DATA-006 sentence (proposed, beside the 2026-12-20 sentence)**: "A delivered text and image set shall carry its build, source run identifier and file hashes, and each text value shall keep the source it had in the dataset."

## 6. Manifest and storage (proposed, schema written at apply time)

- `files[]` of the manifest of the 2026-12-20 draft gains a `kind` with the values `numbers`, `text` and `image`. This CR adds one `text` entry (`gamedata-b<build>.text.json`) and the `image` entries (`images/<unit id>__portrait_landscape.png`). Every entry keeps `name`, `sha256` and `bytes`.
- The manifest for a dataset build and the manifest for an installed Dota build (UPDATE-006) have the same shape and the same signature rule. They are two files because the two build numbers differ (today 6997 for the dataset and 70xx for the installed game).
- Paths are compile-time constants plus the build number and the names the verified manifest gives. The exact prefix is fixed when UPDATE-006 is applied. The objects uploaded on 2026-11-29 are unsigned and are not used as they are; removing them is a deletion that needs the owner's written decision.
- Whether the 11 `__portrait_selection.png` files are published is a build task question: no code reads them today.

## 7. Security document lines (proposed, added to the route entry of the 2026-12-20 draft)

What leaves the PC for this requirement: the IP address, the time, the dataset build number (the same number for every user of one app release) and the manifest's file names (the same list for every user). When: at app start only while the set is incomplete, with one retry, and on the user's retry; never during a draft, a pre-game or a match. The operator of the host sees the IP address and the time; because sign-in uses the same Supabase project, the operator could relate that IP address to a signed-in account, and the disclosure says so. The request carries no token and no account data, also when sign-in is required. Validation, cache, switch and logs as in section 5. Route matrix row: public, non-user data.

## 8. Installer and publishing side (not product requirements, recorded so the gate is not forgotten)

- **Installer.** Every installer build copies the text and image set of its dataset build into `resources/gamedata/b<build>/` before building, and the build script stops when a file is missing or its SHA-256 differs from the set's `manifest.json`. A user who never has a network then still sees names and portraits. The release candidate being built on 2026-12-21 (0.4.0-alpha.6) has only the README in that folder (a listing of the build worktree's folder on 2026-12-21), so it would show unit ids and placeholders.
- **Publish.** A text and image set is published only by the owner. There is no automatic publish for it: the automatic rule of the 2026-12-20 draft is defined for the cooldown diff only. Before the first signed publish the set is built again from a clean commit, because the existing one carries `+dirty`.
- **Key.** The same data key as UPDATE-006. This CR creates no key material and names no storage place for it.

## 9. Screen states (composed from existing page parts, no new component)

Design language: the project has no `DESIGN.md` or `.ds-context.md` at the repository root; its design system is Command Deck (DEC-VISUALS, `governance/records/2026-11-20-dec-visuals-ui-core.md`). This section uses only parts that exist: the source chip and the one-line info row of the Game Data page (`GameSourceChip`, `TextMissingRow`), the portrait placeholder, the retry control and the first-view disclosure pattern of the news column (UPDATE-005), and a Settings row. It names no new colour, size or component.

| State | When | Where shown | Proposed Thai text (wording is the owner's) | Action |
| --- | --- | --- | --- | --- |
| In the app | The installer carried the set | Chip only, no row | (today's chip) | none |
| Downloaded | A verified set from the cache is in use | Chip tooltip | "ชื่อ คำอธิบาย และภาพ: ดาวน์โหลดเมื่อ <วันที่>" | none |
| Downloading | Requests are running | Info row | "กำลังดาวน์โหลดชื่อ คำอธิบาย และภาพของข้อมูลเกม" | none; the page stays usable |
| Waiting for the match to end | A request is due during a draft, a pre-game or a match | Info row | "จะดาวน์โหลดชื่อและภาพหลังจบแมตช์" | none |
| Failed | Network or HTTP error | Info row | "ดาวน์โหลดชื่อและภาพไม่สำเร็จ (<รหัสเหตุผล>) จึงแสดงชื่อจากรหัสยูนิตและภาพแทน" | "ลองใหม่" |
| Rejected | A file failed a check | Info row | "ไฟล์ข้อมูลไม่ผ่านการตรวจสอบ จึงไม่ถูกใช้ (<รหัสเหตุผล>)" | "ลองใหม่" |
| Not published | No manifest for this build | Info row | "ยังไม่มีชุดชื่อและภาพสำหรับ build <b> บนเซิร์ฟเวอร์" | none |
| Switched off | The Settings switch is off and no set is held | Info row | "ปิดการดาวน์โหลดข้อมูลเกมไว้ จึงแสดงชื่อจากรหัสยูนิตและภาพแทน" | link to Settings |
| One image missing | The set has no image for a unit | Portrait slot | (today's `portraitMissing`) | none |

Proposed English text for the same states, in the same order from "Downloaded": "Names, descriptions and images: downloaded on <date>"; "Downloading the game dataset's names, descriptions and images"; "Names and images will download after the match"; "Could not download names and images (<reason code>), so names come from unit ids and portraits are placeholders" with "Retry"; "A data file failed its check and was not used (<reason code>)" with "Retry"; "The server has no names and images for build <b> yet"; "Game data downloads are off, so names come from unit ids and portraits are placeholders".

Rules: one row at most, in the place of today's `textMissing` row; no dialog and no blocking screen; a state never claims an attack; a broken image is never drawn. First view of the page shows the disclosure once, in the same form as the news column's disclosure. Proposed Thai disclosure: "Kohbor ดาวน์โหลดชื่อ คำอธิบาย และภาพของข้อมูลเกมจากเซิร์ฟเวอร์ของ Kohbor ผู้ดูแลเซิร์ฟเวอร์เห็นที่อยู่ IP เวลา และเลขบิลด์ และอาจเชื่อมกับบัญชีที่ลงชื่อเข้าใช้ได้จาก IP เดียวกัน ปิดได้ในตั้งค่า". Proposed Settings row label: "ดาวน์โหลดข้อมูลเกมจากเซิร์ฟเวอร์ Kohbor" with the same disclosure under it. Proposed English disclosure: "Kohbor downloads the game dataset's names, descriptions and images from Kohbor's server. The server operator sees your IP address, the time and the build number, and could relate them to a signed-in account by the same IP address. You can turn this off in Settings." Proposed English Settings label: "Download game data from Kohbor's server".

Checks against the usual interface heuristics: the state is always visible (one row, plain words); the user keeps control (switch, retry); nothing must be remembered (the row names the reason); errors say what happened and what the page does instead; no state adds a screen region.

## 10. Relation to sign-in

This route is not tied to the account. The data is the same public set for every user, the request carries no token, and `AGENTS.md` lets public, non-user data be downloaded without consent only when nothing beyond an ordinary HTTPS request is sent. Adding an account token would make the request carry user data and would then need its own consent specification. When the required sign-in gate (DEC-REQUIRED-SIGNIN-GATE-20261216) is on, every user of the interface is signed in anyway; the download still runs without the account.

## 11. Open questions for the owner

Each question states what changes on screen, an example, what this draft proposes and the alternative.

1. **May the text and images be served from the public bucket?**
   - What it changes: with yes, an app without the set downloads it; with no, only the installer carries it.
   - Example: a user installs a build that lacks the set. With yes, the creep list shows "Kobold" and its portrait after the first start with a network. With no, it shows the unit id and a placeholder until the next installer.
   - Already decided: shipping game text and images, at the owner's own risk (DEC-GAME-ASSETS-20261129). Not decided: serving them for download (DEC-GAMEDATA-DELIVERY-20261220). Fact: the files have been in the public bucket since 2026-11-29.
   - This draft proposes: yes, recorded as a new owner decision in the owner's words. Alternative: installer only; the bucket objects then stay or are removed by a separate written decision.
2. **Does every installer carry the set?**
   - What it changes: the first screen of the Game Data page for a user with no network.
   - Example: 0.4.0-alpha.6 as being built has no set, so the page shows unit ids such as `npc_dota_neutral_kobold` and placeholders.
   - This draft proposes: yes, every installer, with a build-script check (about 1.7 MB more). Alternative: download only, with placeholders until the first successful download.
3. **One Settings switch or two?**
   - What it changes: the Settings page has one row "ดาวน์โหลดข้อมูลเกมจากเซิร์ฟเวอร์ Kohbor" for cooldown tables and for text and images, or two rows.
   - This draft proposes: one switch and one disclosure, because both requests reveal the same things to the same host. Alternative: a second switch for text and images only.
4. **When does the download start?**
   - What it changes: whether names are already there when the user first opens the page.
   - This draft proposes: at app start when the set is incomplete, never during a draft, a pre-game or a match. Alternative: only when the user first opens the Game Data page, which makes the first view show placeholders and tells the host when the page was opened.
5. **The size limits.**
   - Proposed from the measured set (text 287,800 bytes; largest image 148,221 bytes; 68 images; 1.7 MB in total): 1 MiB text, 512 KiB per image, 256 files, 8 MiB per build. A later set with heroes, abilities and items (estimated 15 to 25 MB in the 2026-12-09 design, not measured) would need a new limit by change request.
   - Alternative: the owner names other limits.
6. **Wording.** The Thai and English text of the nine states, the disclosure and the Settings row. Section 9 proposes both; the final wording is the owner's.
7. **Priority and milestone** of UPDATE-007. UI-025 is `extension`; this draft proposes the same priority and leaves the milestone to the owner.

The six open questions of the 2026-12-20 draft (key, disclosure place, hosting cost, cache trust, milestone, platform logs) stay open and apply here too. Hosting cost matters more here: the Free plan figures in the 2026-12-09 design are arithmetic on assumptions, not measurements.

## 12. Where every part of the game-data system stands

| Part | State on 2026-12-21 | Home |
| --- | --- | --- |
| Extraction, normalising and curation per build | Exists; one run for build 6997 | `tools/gamedata/`, DEC-GAME-PIPELINE-20261129 |
| Upload to Storage | Tool exists; build 6997 uploaded 2026-11-29, unsigned, older path layout | `tools/gamedata/upload_storage.py`; section 2 |
| Load into the private Postgres schema | Tool exists; the state of the server tables was not read for this draft | `tools/gamedata/load_supabase.py` |
| Cooldown tables for the enemy timers | Bundled in the app per build | UI-007, `enemy_timers.rs` |
| Delivery of cooldown tables | Drafted, not approved, no code | 2026-12-20 draft (UPDATE-006) |
| Numbers of the Game Data page | Compiled into the app for build 6997; a new dataset build reaches users only with an app release | UI-025; not in any delivery draft (see below) |
| Text and images of the Game Data page | Read from the installer folder when present; no download | This draft (UPDATE-007) |
| Manifest schema, signature check, cache, Settings switch, disclosure | Do not exist | 2026-12-20 draft, section 8 |
| Data signing key | Does not exist; the owner's | 2026-12-20 draft, question 1 |
| Watcher and gated publish | Do not exist | 2026-12-20 draft, section 6 |
| Hero, ability and item images on other pages | Come from the player's installed game (P4a) | DEC-GAMEDATA-DELIVERY-20261220 |

Named gap that this draft does not fill: a newer dataset build for the Game Data page (numbers and the per-patch rules file) still needs an app release. The rules file holds facts that are not in the game files and is compiled in per patch, so delivering newer numbers alone would pair them with old rules. It needs its own text.

## 13. Impact, evidence and build order

Requirements: one new row (UPDATE-007), one amended requirement with three edits (UI-025), one more sentence in DATA-006, no change to a threshold. Verification: `new_build_status` NOT_RUN for UPDATE-007; synthetic and native required; no implementation reference exists yet.

Build order for the whole system if both drafts are approved, each a separate task with its own claim. Steps 1 to 3 and 6 to 9 are those of the 2026-12-20 draft:

1. The manifest schema with the three file kinds, the signature verifier and the synthetic transport tests in the host.
2. The cache and the table chooser behind UI-007, with its four labels.
3. The Settings switch and the disclosure.
4. The text and image store: the installer folder registered as one source, the cache as the second, the fetch of missing files by hash, the match-phase wait, and the size and file checks.
5. The Game Data page states of section 9.
6. The installer check for the text and image set in the release build script.
7. The watcher with the extended diff.
8. A clean pipeline run, the manifest in the new layout, the upload and the owner-held signing step.
9. The first publish, held for the owner's read.

No step is started by this record. Steps 1 to 6 touch no network and need no key. Steps 8 and 9 need the owner's key and the owner's presence.

Not in this CR: a newer dataset build for the Game Data page, hero, ability and item images for other pages, any user data in a request, a link between this route and the account, removal of the objects uploaded on 2026-11-29, and any change to DEC-GAME-ASSETS-20261129.
