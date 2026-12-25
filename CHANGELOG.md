# Changelog

All notable changes to Kohbor (เกาะเบาะ) are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/). Each release lists **Added**, **Changed**,
**Fixed** and **Known limits**. The GitHub release notes, the in-app update text and
the website changelog page are made from this file.

Status labels used in the feature table: **Ready** (in the release and on for everyone),
**Preview** (in the release but opt-in, off by default, or shown only in the Lab build or
Developer mode), **—** (not in that release). The labels say what ships, not how much of it
has passed a native acceptance test; the RTM records that.

## [Unreleased]

## [0.4.0-alpha.9] — 2026-12-24

Built from `main` after commit 09159012, with the updater key introduced in 0.4.0-alpha.3. **Installs of 0.4.0-alpha.1 to alpha.8 cannot update in the app** (the Download update button is disabled in those builds): download the installer and run it over the old version. This is a Lab build. Unless an entry says otherwise, the items below were checked with automated tests and a browser preview only, not in the installed app or a live match.

### Added

- First-use setup: after sign-in, a guided screen installs the Dota 2 connection file (GSI) and waits for the first game data, with a checklist that stays until done. It tells you to use borderless window mode (#425).
- An update button on the right rail while a newer version is known, the version in the status bar, and a check at start that is on by default and can be switched off in Settings (#405).
- Report a problem: build a report to copy, or send it as a ticket with images, after you agree to what is sent. "My tickets" shows its status, also during a match (#406, #416, #419).
- The three announcer packs that ship with the app are all switched on by default, on a new install and once after this update (packs you removed stay removed).
- A device list on the Account page. It sends nothing until you switch it on; while on it records this device's app version, country and IP address (#408, #415).
- Lab: a match timeline database and signal report (#401).

### Changed

- The voice status dock has a close button, and a closed dock stays closed (#392, #412).
- Lab match recordings leave out repeated blocks and minimap marks other than heroes and lane creeps.
- The Lab minimap frame recorder is removed. Recordings already on disk stay.
- Lab: a match recording is now stored compressed (about 10 times smaller on one measured match), so the 500 MB per-match limit is no longer reached by a long game. Earlier plain recordings are still read by the timeline tool.

### Fixed

- The in-app Download update button was always disabled (#403).
- Memory could keep growing while the minimap was read, until the app froze (#423).
- Removing a pack or changing the loadout now waits for the real result (#400).
- The horn and post-pause objective alerts are no longer dropped (#412).
- Lab: when a recording stops at a limit or on a write error, the chip and the panel no longer say the match was not recorded.

### Known limits

- The memory fix was tried in one short match only (memory flat for about 16 minutes, the minimap kept moving). Switching pages during a match was not tried, and the cause of the earlier memory incident is suspected, not proven.
- The first-use screen has not been tried on a new Windows user account, and the advice about Full Screen is untested.
- GSI worked without the Steam launch option `-gamestateintegration` on one PC that had used the option before; a clean PC is untested.
- At least one tester reports the app freezing when it is opened. The cause is not found yet, and this release is not known to fix it.
- No ticket has been sent from an installed app.
- The device list has not been used with a real sign-in.
- The Lab recording changes were checked with synthetic tests only.

## [0.4.0-alpha.8] — 2026-12-23

Built from `main` at commit 62f6c5e5, with the updater key introduced in 0.4.0-alpha.3. In-app updates did not work in alpha.1 to alpha.8 (corrected 2026-12-25; see 0.4.0-alpha.9). This is a Lab build. Unless an entry says otherwise, the items below were checked with synthetic tests and a browser preview only, not in the installed app or a live match.

### Added
- Language switch: the sign-in window has an English / ไทย switch, and the choice is kept for the whole app (#383).
- App health reports: a one-time offer of the switch after sign-in. It stays off unless you turn it on, and closing the
  offer turns nothing on (#381). When it is on, it also reports game-data connection and update failures and one
  performance summary per run (#371).
- Lab tools: record a played game in full on this computer, off by default. Nothing is uploaded, and player names,
  Steam IDs and chat are removed before writing (#382).

### Changed
- **The app now starts in English.** If you never changed any setting, you will see English after this update; switch
  back in Settings (#383).
- The sign-in web page shows one language at a time, following the app's language. The installer is in English only (#383).
- Thai text: game terms that were translated word for word now stay in English, for example Denies, Net worth,
  Backpack, Neutral item, Objective and the rune names. "ไอเทม", "มินิแมป" and "วิเคราะห์รีเพลย์" are now spelled the
  same way across the screens changed. Consent texts are unchanged (#386).
- Live: the collapsed voice notice now sits in the status bar instead of over the hero cards (#377).

### Fixed
- Live: a game without a match id, such as a solo game against bots, now shows the cards, map, event sounds and timers.
  It is not written to match history (#378).
- Live: the header chips no longer overlap in a half-screen window (#377).
- Live: closing the post-game summary now shows the waiting board, and its last-match card shows the hero (#362, #366).
- Live: the enemy sighting mark could redraw without end while the map picture was not live (#369).
- Announcer packs: a slow install, check or activation now waits for the real result instead of showing "not available
  yet" (#375).
- Voice ring: it no longer stays on screen if the app stops answering, and it stays hidden until a critical alert has
  fully ended (#367).
- Updates: the fallback button now opens the release notes on the Kohbor website (#379).

### Known limits
- Parts of Analytics, the voice ring, the draft strip and the critical warning strip still show Thai when the app is in
  English.

## [0.4.0-alpha.7] — 2026-12-22

Built from `main` at commit 54166bb8, with the updater key introduced in 0.4.0-alpha.3. In-app updates did not work in alpha.1 to alpha.8 (corrected 2026-12-25; see 0.4.0-alpha.9). This is a Lab build. The check of this release is the installer's file check and synthetic tests; the Game Data page was not checked on a real install before release.

### Fixed
- Game Data: the installer now carries the names, descriptions and pictures of creeps and neutral units for dataset
  build 6997. alpha.6 and earlier showed unit ids and placeholder pictures. Downloading newer sets from the Kohbor
  server still needs a data key, which this build does not have.
- Announcer packs: when reading the pack list or checking the audio tools fails while the app is starting, the app
  now tries again after a short wait instead of keeping the failure (#351). Checked with synthetic tests only.
- Announcer packs: with packs equipped in more than one slot, the "announcer pack is not ready" message no longer
  stays after launch; each clip is now checked under the pack that owns it (#354). Seen once on a Lab build; not
  checked in a live match.

## [0.4.0-alpha.6] — 2026-12-22

Built from `main` at commit d7028ff8, with the updater key introduced in 0.4.0-alpha.3. In-app updates did not work in alpha.1 to alpha.8 (corrected 2026-12-25; see 0.4.0-alpha.9). This is a Lab build: Lab and developer tools are visible. Unless a line says otherwise, each item was checked with synthetic tests and browser previews only; the native check on a real install and in a live match is pending. Pull request numbers are given so each line can be checked.

### Added
- **Sign-in is now required, with a Kohbor account** (#238, #338). Create it on the website: sign in there with Google,
  then choose an account name and a password. The app shows a small sign-in window with one button that opens the
  website's sign-in page in your browser; the password is never typed into the app. **If you update from an earlier
  alpha, create the account first** - an existing Google session in the app is signed out. Overlay, HUD, timers,
  draft, orb and voice output wait for sign-in; intake, tray, Quit and the updater do not. The Thai wording was drafted
  by the author and not reviewed by a native speaker.
- Game Data text, images and cooldown tables from the Kohbor server (UPDATE-006, UPDATE-007; #312, #321, #325, #330),
  with a switch in Settings. **This build has no data key yet, so nothing is downloaded and the page says so.**
- Voice command cues (VOICE-006): short sounds when the microphone opens and when a command is understood, refused or
  blocked (#327).
- Hero benchmarks: a separate opt-in, off by default, that also sends your own selected rank bracket with the hero ID to
  OpenDota (STATS-005, #302).
- Product-health reports (MEASURE-001 to 003; #331, #341 to #344): a switch in Settings, **off by default**, that sends a
  closed list of app health events to the Kohbor server. Nothing is sent during draft, pre-game or a match. The panel
  names the fields, the recipient and how long they are kept. The consent text is Thai only and an unreviewed draft.
- Analytics, Focus tab (UI-040, #243): a new match tab for one hero with the build, a phase recap (start, laning,
  mid, late), deaths with damage and heal detail, and movement and death maps. Unknown values show "—" with a
  reason; nothing is interpolated. The opponents section, hero comparison and jungle section moved into Focus, so the
  left-pane "เทียบ" tab and the Playback jungle section are gone. All ten match tabs are now open; key 8 opens Focus.
- Analytics, Profile views (local only, no network, no data about other players). Unknown values show "—" with a
  reason, never zero; every mean states its match count; no score, grade, rank or win probability.
  - Matches, Heroes, Records and Activity (UI-041 to UI-044, #259). Heroes and Records need one patch; a mixed or
    unknown patch is refused and the patches are named. For Records, "best" for Deaths is the lowest value and is
    printed as "lower is better". Activity uses the PC's local time zone and the newest 53 weeks.
  - Overview, Trends and Breakdown (UI-046 to UI-048, #272), with the values the owner approved on 2026-12-20.
  - Opening a match from a Profile view and going back returns to that view with the scope kept.
- Live Idle Board (UI-002, #239, #240): when no match is running, the Live page shows one primary action and a
  compact last-match card instead of empty hero cards.
- Live page at several window sizes (UI-002, UI-017, #248): the page picks an arrangement and a card form from the
  measured window. Reduced hero cards open the full card in a popover; on Live the header stays one row and its chips
  drop detail, then labels, then become dots as the window narrows. The window minimum is unchanged.
- Voice ring on the edge orb (UI-045, #278): a passive ring shows the voice state, the turn and whether the player
  started it. The signal carries no text, level or timing.
- Voice timer replies (#253): the hero comes first ("{hero} BKB ประมาณ {n} วิ"); a repeated report says the seconds
  left; an ask-back keeps its command for 8 s so a bare hero name completes it; the first three timers add "พูด ยกเลิก
  ถ้าผิด".
- Enemy timers (#262): the cooldown table for Dota build 7041. The table equals the 7024 table (no ultimate, BKB or
  TP value differs), so what changes is that build 7041 is no longer marked as an estimate.
- Lab and developer tooling: `analytics / digest_read_timing` log line that times each
  digest read (#285, measurement for O-9; no match id or digest content); the pure core, topology probe and
  verify/pack tool for the automatic UI evidence sets of LAB-003 (#284, #286, #287). The Lab panel now has a switch
  for the capture (LAB-003, #336, #340, #345, #348); images of the Dota and Kohbor screens are saved on this PC only.
  A Lab switch records every played game in full (LAB-004): game-state data with the Kohbor and Dota build, without
  account ids, player names or chat, saved on this PC only. A local tool (`tools/lab_timeline.py`, `/kohbor-test`)
  joins those files into one timeline and reports which signals were seen for a requirement; it states no pass.
- Website: a new public landing page with sign-up, download and the 20-second film (#250). It is not part of the app.

### Changed
- Header chips (UI-002, #254, #257): while Dota 2 is known not to be running, the header shows only the GSI chip, the
  Lab recording chip when active, and the GSI setup button. An unknown state or a lost host still shows every chip.
- A critical alert now cancels an active voice turn in every phase (preparing, listening, transcribing, answering,
  speaking) and closes the microphone; before, only a playing voice clip was cancelled (VOICE-006, #283). A running
  speech-to-text call is not interrupted; its result is dropped.
- Internal: one shared list of Tauri commands with a registration guard test (#260); capture config and capture host
  tests moved into their own files (#263, #274); swallowed failures are now logged in Rust and the renderer
  (#269, #273, #279); frontend lint script (#244); the frontend test run no longer hangs when other runs share the
  machine (#289); `.mjs` tests run and PKCE vectors are tested (#251).

### Fixed
- The app could close itself at start when a window asked for data before the app was ready (#349).
- Analytics, Performance tab: a metric shows its mean and median only with at least 3 known values (#347).
- Live: the Idle Board no longer says "กำลังโหลดเกม" while Dota 2 sits at the menu, in a lobby or after a match; the
  loading headline shows only when the first frame is seen (#241).

### Known limits
- Native and live checks are not done for any item above, apart from one sign-in check on a Lab build. The Profile and Focus views, the Idle Board, the responsive
  Live page and the header chips have been checked with synthetic tests and browser previews only; the owner's
  Lab-build check is pending.
- Responsive Live page: at 640×480 and smaller the draft phase still shows the too-small state, and at 800×600 the draft
  board is cut at the bottom (older behaviour); 380 px wide needs the navigation rail collapsed; the voice status
  badge can cover the lowest Dire card in small windows. Two older captions (10 px and 7.5 px) are below the 12 px text
  target and were left unchanged.
- Profile views: reading digests costs about 250 ms per match on the owner's machine (median of 21 reads, mostly
  opening the replay bundle), so Trends and Breakdown over many matches take seconds. 20 matches took about 5.6 s; a
  figure for 100 matches was not measured. Nothing is tuned yet. In the 20 real bundles on the owner's machine `game_mode` is 22 (All Pick) and every hero has a team, from which the
  side is built; the digest the app receives, and so the side and mode splits on screen, were not looked at. Role and lane
  show "not available".
- Focus: the "คู่ปรับ" section reads hero names that may expose a real player name in real bundles; the meaning of the
  death `hits` and `heals` rows follows the replay viewer and was not cross-checked against a real bundle.
- Voice: no real speech, real app, live match or acoustic check was run for the timer replies, the voice ring or the
  critical-alert cancel. If the orb window has not subscribed when a state changes, that turn may show no ring.
- Enemy timers: 13 heroes still have no ability id (unknown ultimate) and one ability has no bundled image, so some
  overlay icons stay missing; the cause of the owner's report is not confirmed.
- Required sign-in: the owner checked sign-in once on a Lab build on 2026-12-22; a signed installer and an update
  from an earlier alpha were not checked. The account service limits repeated wrong passwords, so someone who knows
  your account name can lock it for a short time.

## [0.4.0-alpha.5] — 2026-12-16

Built from `main` at commit bfc5fb55, with the updater key introduced in 0.4.0-alpha.3. In-app updates did not work in alpha.1 to alpha.8 (corrected 2026-12-25; see 0.4.0-alpha.9). This is a Lab build: Lab and developer tools are visible.

### Added
- Built-in announcer packs: VRZO, Nakom (น้าค่อม) and Sniper meme ship with the app and appear in the pack library
  marked "ติดมากับแอป" (Built in). They are installed on first start through the normal pack install checks, never
  appear in the store, are activated only when no pack is active, and a pack you remove is not reinstalled
  (DEC-BUILTIN-PACKS-20261130).
- Blink booster (Preview, off by default): when your own Blink Dagger (or Overwhelming, Swift or Arcane Blink)
  goes on cooldown, the app plays the game's blink sound again, louder (0 to +12 dB). The sound is read from your
  installed game; without it the booster shows why it is unavailable. Turn it on in Packs > Library > Booster.
- Test: audible warning when 2 or more enemies go missing together (Preview, on by default in this test build).
  When 2 or more enemies vanish from the minimap together (the visible enemy count drops by 2 or more within
  3 s and stays down for more than 5 s), the app plays a short test siren, at most once every 30 s. One missing
  enemy makes no sound. It is based on the enemy count only; it is not the gank detector and it shows no ETA.
  It plays only in a live match with fresh data, honours mute, never cuts an announcer clip and is never played
  in a replay or demo. Turn it off in Settings > Alerts & objectives. Log line: `risk_test_cue_played`.
- Analytics: a ten-tab match page, a parity baseline against public match sites, per-hero Builds and Lanes tabs, and a
  Performance tab (UI-037). Performance compares this match with your earlier matches on the same hero and the same
  patch. It needs at least 3 such matches and says "not enough data" below that; it shows this match, mean, median and
  count for net worth, last hits, kills, deaths, assists and hero damage, and never shows other players, a score, a grade
  or a win probability. Everything is computed on your PC from matches you already have.
- Live: last-seen enemy marks on the minimap, cleared for enemies the top bar shows dead (UI-027); Live cards gain
  per-hero net worth, level, experience lines, a heroes-killed matrix and support purchases (UI-023).
- Enemy ultimate timers started from the scoreboard reader or from a report (Preview, Lab build).
- Overlays can be hidden from screen capture (A4).
- Game data moved to patch 7.42: rune spots, Roshan pit rule and the stats pack.
- Voice assistant groundwork (Preview, Lab build only, off until you consent to the microphone): push-to-talk, Thai
  intents, local speech recognition and answers when you set up the local components yourself. The app does not ship
  the speech or answer models.
- Required sign-in (account gate) exists in the code behind a build flag that is OFF in this release; nothing changes
  for you.

### Changed
- The audible cue switch of the gank evaluator (`AUDIBLE_MISSING_GANK_APPROVED`) is on, at the owner's request, for
  testing. It only allows a sound on a tick the evaluator itself admitted, and the evaluator still fails closed:
  certified enemy identity, own map position, pause and kill data and authorized critical media do not exist yet,
  so the real gank cue cannot sound in a match today (DEC-GANK-TEST-CUE-20261130).
- Game Data (ข้อมูลเกม) redesign (UI-025, UI-026):
  - One toolbar with the Jungle / Lane tabs, one game time shared by both pages, and a source chip.
  - Lane: eleven wave cards in one row; click or arrow keys select a wave and its detail appears below
    (totals, per-type gold and XP that add up to the totals, both sources of each conflict) with one
    creep card and a normal / Super / Mega switch instead of twelve stacked cards.
  - Jungle: clicking a camp shows a fixed camp card beside the map instead of a hover popup; creep list
    and route are tabs in the same area; adding to the route is an explicit action; markers are coloured
    by side; the map works with the keyboard.
  - Game Data reads the bundled Kohbor game dataset (build 6997): stats, bounty, move speed and abilities
    no longer need Dota installed, and the "Dota not found" notice is gone. Names, ability text and portraits
    come from the dataset's text and image files shipped with the app; an installed game is used only when
    it is newer than the dataset.
  - Lane river time uses the measured lane paths; where a wave meets the enemy before the river it says so
    with the clash time.

- Missing-enemy warning wording (DEC-RISK-DETAIL, decided 2026-11-30 by Fable 5.2 at the owner's request and
  accepted by the owner): the experimental warning now says "ศัตรูหายเป็นกลุ่ม" / "Enemies missing as a group" instead
  of "possible gank", and shows no arrival time. The live map frame turns critical only for a warning that passed the
  full admission check (gate B); the anonymous count warning is shown as a notice. With today's inputs (no certified
  enemy identity) no warning passes that check in a real match, and the warning sound stays off.

- Critical alert sound readiness (DEC-CRITICAL-MEDIA amendment, 2026-11-30): "ready" now also requires the alert
  sound to be on the approved list. The low-health beep both built-in packs use is approved, so nothing changes with
  them; a pack that binds a different health-danger sound now reports "not on the approved list" instead of ready.

- Resource limits (owner decision DEC-RESOURCE-BUDGET-DEFER-20261130): the app's own RAM, CPU and VRAM ceilings are
  no longer acceptance gates until every Full MVP feature works; usage is still measured and shown. Game frame rate comes
  first and its limit is unchanged, and the app keeps its CPU cap, low thread priorities and capture rate limits so it
  stays off the game's resources.

### Fixed
- Analytics: tower labels use the Dota tier names T1 to T4, building labels read in time order, and the teamfight row
  layout was fixed.
- The overlay now shows even when the window frame refresh fails.
- The river bounty timer shows only for the 0:00 spawn.
- Replay folders missing from the index are adopted, and one conflict no longer blocks the watcher.
- GSI setup offers to replace a conflicting config while the listener is bound; the app now requests all 15 GSI blocks.

### Known limits
- River times come from two 7.42 replays and stay marked "ต้องตรวจ" on the side lanes until the speed rule is confirmed.
- Checked in a browser build at 1366×768 and 1920×1080 only; the native check on a real install is pending.
- Blink booster: detects only your own blink from GSI (not other players'); it plays only when no announcer clip is
  playing and is skipped after 0.25 s of waiting. Not yet measured in a live match; for the lowest delay set GSI
  throttle 0.1 and buffer 0 (the app does not change your GSI file).
- Built-in packs are bundled only in builds made with the pack files present; a build without them skips this step.
- All of the above was checked with synthetic tests and browser previews; the native check on a real install and in a
  live match is pending.
- The built-in packs have no clip for the low-health alert (`health_low`); the "retreat" line works only as the critical
  danger alert and depends on the approved-critical-sound rule.
- Voice features need local components that are not part of the installer.

## [0.4.0-alpha.4] — 2026-11-29

Built from `main` after PR #88, with the updater key introduced in 0.4.0-alpha.3. In-app updates did not work in alpha.1 to alpha.8 (corrected 2026-12-25; see 0.4.0-alpha.9).

### Added
- Game Data (ข้อมูลเกม) module in the left rail, a planning tool used outside the game (UI-025):
  - Jungle: camp map, zone gold totals, time control, route builder, creep panel with
    portraits, stats over time and abilities read from the installed game (UI-024 planning part).
  - Lane: lane creep cards, wave composition for the next 10 waves, wave gold, XP and lane
    gold per minute (UI-026).
- Replay detail gains a Jungle section: observed gold per camp and your own camp order.
- Optional replay fetch through OpenDota (MEM-008); off by default.
- Post-game breakdown with frozen cards and the match ID (UI-002).
- Replay engine 0.5.0: opponent stats, jungle zones and the 7.42 minimap.

### Fixed
- The app no longer closes itself at start when a media request arrives before setup.
- The first overlay banner no longer stutters.
- Post-game fixes from the first real match.

### Known limits
- Game Data is checked with synthetic tests and a browser preview only; the check on a real
  install is pending.
- Values marked "ต้องตรวจ": Dire mega siege bounty (0 in the game file), flagbearer XP (57 vs 60),
  super creep growth. River (flooded) camp units are unknown.

## [0.4.0-alpha.3] — 2026-11-29

Same content as 0.4.0-alpha.2 (source commit 8255870), tagged `v0.4.0-alpha.3` at commit b6efe6b with a new updater signing key. Installer SHA-256 `f9f900d9efbdd6bf2f7e7bc4e887c3b56c06b1d4ee246a4c2d99efb5e39a3139`.

### Changed
- New updater signing key. **If you have 0.4.0-alpha.1, install 0.4.0-alpha.3 once by hand**
  from your download link; later updates arrive in the app again.

All features of 0.4.0-alpha.2 below are in this release.

## [0.4.0-alpha.2] — tagged 2026-11-27, not released

Tag `v0.4.0-alpha.2` (commit 8255870) was never published; its content shipped as 0.4.0-alpha.3.

### Added
- Live: no-scroll layout with ten equal hero cards, a scoreboard header, a pre-game dashboard
  and a post-game summary.
- Live: pinned second-monitor mode with side panels, rune and Roshan markers and the Roshan
  day/night pit countdown; all five panels fit on 1920×1080.
- Replays: a replay library that watches your replay folder and parses replays with a bundled
  engine (7.42 data); pick a .dem by hand or re-parse a match.
- Analytics: new page with resizable panes, a large map, a buff tray, card display settings,
  lane expectation readings, opt-in hero benchmarks (OpenDota, off by default) and a combined
  post-match summary (winner, 5 v 5 cards, advantage chart, buildings, lanes, scoreboards with
  items, draft and key moments).
- AI assistant (optional, off by default): your own API key from several providers; it only
  answers after the match.
- Announcer packs: equip up to four packs at once and remove installed packs; Sniper ultimate
  kills have their own events.
- Overview: scrollable recent matches, best hero today and lane nemesis.
- Settings: a sectioned page with a full-width overlay layout editor.

### Changed
- Your own hero card shows HP regen.

### Known limits
- On Live, ally and enemy card values are unknown (GSI covers only your hero).
- Replay analysis needs the replay file on your PC.
- Overview win rate counts all modes; OpenDota import and benchmarks are opt-in.
- The Store is a preview behind Developer mode; nothing can be bought.
- The Overview news column is empty until news is published.

## [0.4.0-alpha.1] — 2026-11-24

First closed super-user alpha (commit e704af2). Lab build.

### Added
- Announcer voices with installable packs.
- Draft hero suggestions.
- Rune and low-HP alerts.
- Risk meter.
- Optional Google sign-in from the right rail; blocked during draft and matches.
- Overview with win rate and recent matches; opt-in OpenDota history import.
- In-app update check (signed updates).

### Known limits
- Overview win rate counts all modes until match types are known.
- On Live, ally and enemy card values are unknown.
- The Overview news column is empty.

## Feature availability

| Feature | 0.4.0-alpha.1 | 0.4.0-alpha.3 | 0.4.0-alpha.4 | 0.4.0-alpha.5 | 0.4.0-alpha.6 | 0.4.0-alpha.7 | 0.4.0-alpha.8 |
|---|---|---|---|---|---|---|---|
| Announcer voices and packs | Ready | Ready (up to 4 packs) | Ready | Ready | Ready | Ready | Ready |
| Draft hero suggestions | Ready | Ready | Ready | Ready | Ready | Ready | Ready |
| Rune and low-HP alerts | Ready | Ready | Ready | Ready | Ready | Ready | Ready |
| Risk meter | Ready | Ready | Ready | Ready | Ready | Ready | Ready |
| Google sign-in (optional) | Ready | Ready | Ready | Ready | — | — | — |
| Kohbor account sign-in (required) | — | — | — | — | Ready | Ready | Ready |
| Overview | Ready | Ready (best hero, lane nemesis) | Ready | Ready | Ready | Ready | Ready |
| Live no-scroll layout and post-game summary | — | Ready | Ready (post-game breakdown) | Ready (post-game breakdown) | Ready (post-game breakdown) | Ready (post-game breakdown) | Ready (post-game breakdown) |
| Second-monitor mode | — | Ready | Ready | Ready | Ready | Ready | Ready |
| Replay library and parsing | — | Preview (Lab) | Preview (Lab) | Preview (Lab) | Preview (Lab) | Preview (Lab) | Preview (Lab) |
| Analytics page | — | Preview | Preview (replay jungle section) | Preview (ten tabs, Performance tab) | Preview (ten tabs, Performance tab) | Preview (ten tabs, Performance tab) | Preview (ten tabs, Performance tab) |
| Hero benchmarks (OpenDota, opt-in) | — | Preview | Preview | Preview | Preview | Preview | Preview |
| AI assistant (own key, opt-in) | — | Preview | Preview | Preview | Preview | Preview | Preview |
| Sectioned Settings and layout editor | — | Ready | Ready | Ready | Ready | Ready | Ready |
| Replay fetch via OpenDota (opt-in) | — | — | Preview | Preview | Preview | Preview | Preview |
| Game Data: Jungle and Lane | — | — | Ready | Ready | Ready | Ready | Ready |
| In-app signed updates | — | — | — | — | — | — | — |
| Store | — | Preview (Developer mode) | Preview (Developer mode) | Preview (Developer mode) | Preview (Developer mode) | Preview (Developer mode) | Preview (Developer mode) |

In-app updates work from 0.4.0-alpha.9. In earlier releases the app could check for an update but the Download update button was disabled (corrected 2026-12-25).

[Unreleased]: https://github.com/Freshair129/kohbor/compare/v0.4.0-alpha.8...main
[0.4.0-alpha.8]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.8
[0.4.0-alpha.7]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.7
[0.4.0-alpha.6]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.6
[0.4.0-alpha.5]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.5
[0.4.0-alpha.4]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.4
[0.4.0-alpha.3]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.3
[0.4.0-alpha.2]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.2
[0.4.0-alpha.1]: https://github.com/Freshair129/kohbor/releases/tag/v0.4.0-alpha.1
