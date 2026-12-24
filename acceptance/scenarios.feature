# Test designs only: application step bindings and actual execution are still required.
# These scenarios do not claim native, live, acoustic or resource PASS.
Feature: Brand-neutral desktop companion target behavior

  @CORE-001 @mvp
  Scenario: AC-CORE-001 Sign-in before use, account-independent local operation after
    Given an installation that has signed in once and now has no network and is within its 30-day offline validity, an installation whose validity has run out or whose clock was set back or whose session the server revoked, a cold installation that has never signed in (with and without network), and a match that is active when validity runs out or when sign-in is needed
    When the player starts the application, or the validity or the session ends while it runs
    Then the installation within validity starts and its local setup, permitted intake, overlay and available local functions are usable with account services shown unavailable and without any prompt; after expired validity, a clock set back or revocation, and for a never-signed-in installation, the control window shows only the matching sign-in screen and every player-facing output stops while intake, the tray, Quit and the updater keep running and local data is kept; the never-signed-in installation without network shows that sign-in needs the network; during an active match nothing locks, no browser is opened for sign-in, sign-out is refused and the lock follows the end of PostGame; account work runs on its own worker and intake, overlay and alert paths never await it
    And failure behavior is: Do not lock gameplay functionality behind an entitlement check or behind a network call after the first sign-in; the only locks are expired validity and revocation, and neither takes effect during a match. Within validity no dialog appears when the network is down. Account work runs on its own worker and is never awaited by intake, overlay or alert paths. First launch with no network shows an honest sign-in-needs-the-network state and starts nothing it cannot honestly run. A hidden or bypassed gate that leaves an output running while the application is gated also fails.

  @CORE-002 @mvp
  Scenario: AC-CORE-002 Resource containment before UI
    Given job creation, configuration or assignment fails
    When startup is attempted
    Then the application records a safe error and exits with code 1 before WebView or sidecar creation
    And failure behavior is: Do not continue with an uncontained runtime.

  @CORE-003 @mvp
  Scenario: AC-CORE-003 Account transitions preserve local state
    Given a local match is active with an optional signed-in account
    When the account is revoked or switched
    Then protected account operations stop and late account results are discarded; valid local core continues; account work runs on its own worker and intake, overlay and alert paths never await it
    And failure behavior is: Never allow an old account response to populate the new account. Account work runs on its own worker and is never awaited by intake, overlay or alert paths.

  @CORE-004 @mvp
  Scenario: AC-CORE-004 Owned integration configuration
    Given ports 3000 through 3010 contain occupied and free candidates
    When setup selects an available configured port
    Then the app and owned game config agree; unrelated game configuration is preserved
    And failure behavior is: Port exhaustion or write failure returns an actionable error without overwriting unrelated files.

  @CORE-005 @mvp
  Scenario: AC-CORE-005 Supported matrix is explicit
    Given an untested mode or vision geometry is selected
    When a source-dependent conclusion would be shown
    Then the unsupported capability is identified and independent valid local capabilities remain available
    And failure behavior is: Do not reinterpret an unsupported mode as the default supported mode.

  @DATA-001 @mvp
  Scenario: AC-DATA-001 Freshness boundary
    Given a valid own observation at age 2000ms followed by age 2001ms
    When the UI consumes both snapshots without a new source observation
    Then the first may be fresh and the second is stale; invalid input and polling do not renew the age
    And failure behavior is: Withdraw live assertions when stale; do not fabricate a new observation.

  @DATA-002 @mvp
  Scenario: AC-DATA-002 Unknown is not zero
    Given HP is absent in one sample and genuinely zero in another
    When read models are built
    Then missing HP becomes unknown/null and admitted zero remains zero
    And failure behavior is: Never use parser defaults to imply alive, safe, ready or known empty.

  @DATA-003 @mvp
  Scenario: AC-DATA-003 Own-source admission
    Given an authenticated supported playing payload with verified or unverified local ownership, and map radiant_score, dire_score or clock_time independently missing, valid or malformed
    When source admission and renderer projection are evaluated
    Then unverified ownership cannot supply own-player or peer vitals; verified map observations expose Radiant score, Dire score and signed clock separately, missing or malformed fields remain independently unknown or invalid, negative pre-horn time is preserved, and no unknown value becomes zero
    And failure behavior is: Keep own-player source unavailable when ownership or supported scope is unverified; selected-unit data is not proof of ownership. Missing or invalid map scores and clock remain independently unknown or invalid and are never filled with zero or inferred from the combined score.

  @DATA-004 @mvp
  Scenario: AC-DATA-004 Session and clock fences
    Given an old response and regressed input arrive after a new session epoch
    When consumers evaluate pending work
    Then old work is rejected and event baselines cannot generate false new-match cues
    And failure behavior is: Preserve authoritative watermark/identity through temporary invalidity; require actual session evidence.

  @DATA-005 @mvp
  Scenario: AC-DATA-005 Enemy observation boundary
    Given game telemetry contains no enemy position and capture is unavailable
    When the live field renders enemies
    Then no current position or hidden enemy stats are invented
    And failure behavior is: Unknown coverage cannot be labeled safe.

  @DATA-006 @mvp
  Scenario: AC-DATA-006 Static game data provenance
    Given a catalog lacks a known patch or class validation
    When advice or skill UI requests those facts
    Then the facts are marked partial/unsupported and not described as latest
    And failure behavior is: No guessed damage formula or patch compatibility.

  @DATA-007 @mvp
  Scenario: AC-DATA-007 GSI block request and never-read fields
    Given the owned GSI configuration is rendered and a real fifteen-block payload is admitted
    When the configuration text and the read lists are checked
    Then the configuration lists exactly the 15 blocks and no allplayers, every captured path is classified, and the chat text, league match id, cosmetic ids, player name and account id are on the never-read list
    And failure behavior is: A block the game does not send is absent, never filled with a default; a payload over the intake body limit is rejected as today without raising the limit. A repeated key inside the top-level diff blocks previously and added is accepted with the last value (DEC-GSI-DIFF-DUPLICATES-20261205); a repeated key anywhere else still rejects the payload.

  @VISION-001 @mvp
  Scenario: AC-VISION-001 Calibrated capture admission
    Given capture changes monitor, size or minimap layout
    When a frame arrives under an old calibration
    Then the old frame/coordinates are rejected and calibration readiness is explicit
    And failure behavior is: Preserve valid telemetry-only operation.

  @VISION-002 @mvp
  Scenario: AC-VISION-002 Missing requires continuing coverage
    Given an enemy was observed and the camera then stops yielding valid frames
    When time passes beyond 5 seconds
    Then coverage becomes unavailable and no missing or all-clear assertion is manufactured
    And failure behavior is: Do not interpret empty/no frames as observed absence.

  @VISION-003 @mvp
  Scenario: AC-VISION-003 Certified class coverage
    Given an unvalidated class is detected
    When identity is presented
    Then the class is marked unknown/unverified rather than silently accepted
    And failure behavior is: Pooled model accuracy cannot certify an individual class.

  @VISION-004 @mvp
  Scenario: AC-VISION-004 Capture source separation
    Given OBS is enabled for recording
    When live vision continues
    Then the selected critical capture route remains explicit and accidental double capture is avoided
    And failure behavior is: A recorder or candidate virtual-camera failure cannot erase valid GSI.

  @VISION-005 @extension
  Scenario: AC-VISION-005 In-game top-bar life state, identity, ally ultimate dot and respawn number
    Given a supported 1920x1080 100 % live or bot match with the setting on
    When an enemy dies, respawns, disconnects, and the top bar is covered
    Then that slot reads dead only while the portrait is observed desaturated with a timer strip present, alive only when observed saturated, unknown when covered, disconnected or below confidence; a respawn number is admitted only when read from the timer and plausible against the previous read, and is unknown otherwise; a dark dot reads not_ready without a cause, and no enemy ult field exists unless the frames show one and the owner approves it; nothing is written to disk or network; turning the setting off clears all top-bar fields within one cycle; and the minimap cycle rate is not reduced by more than the measured and reported top-bar cost
    And failure behavior is: Low confidence, a failed structural check, stale or occluded frames, an unsupported output, a disconnected or unloaded slot, unknown own team (for ally fields), or a disabled setting yields unknown; unknown is never alive, dead or ready, a past value is never shown as current, respawn seconds are never computed from a formula, and a top-bar failure never delays the minimap or changes capture freshness.

  @ALERT-001 @mvp
  Scenario: AC-ALERT-001 Native independent warning path
    Given network is down and a renderer/model task is stalled; a critical warning arriving while an event banner plays, in either order of the banner's preempted end and the critical start, and a critical warning with no banner
    When an admitted actionable critical event occurs
    Then the local alert path continues and meets its acoustic gate; the critical strip shows at once below the yielding banner and stays for the critical cue's normal lifetime even after the banner fades out, the strip bottom stays within 32 px (scaled) below the banner stage's normal bottom, and with no banner the full critical warning shows as before; account work runs on its own worker and intake, overlay and alert paths never await it
    And failure behavior is: No synchronous network, disk unpacking or inference in critical admission. Account work runs on its own worker and is never awaited by intake, overlay or alert paths.

  @ALERT-002 @mvp
  Scenario: AC-ALERT-002 Risk is a labeled heuristic
    Given neutral headings and durations 4,5,8.5,12,20,40 seconds
    When the baseline risk function runs
    Then outputs are 0,0,0.35,0.70,0.46,0.10 within declared floating tolerance
    And failure behavior is: Invalid/non-finite input produces unavailable rather than a risk probability claim.

  @ALERT-003 @mvp
  Scenario: AC-ALERT-003 Evidence-gated audible gank
    Given score crosses the configured danger threshold with no qualifying movement/position evidence
    When voice admission is evaluated
    Then no audible gank is emitted; a heuristic readout does not claim confirmed threat
    And failure behavior is: Suppress during pregame, own death, pause/nonadvancing clock, invalid game frame or capture gap.

  @ALERT-004 @mvp
  Scenario: AC-ALERT-004 Absence episode deduplication
    Given a notified hero remains absent after both cooldowns expire
    When a new risk evaluation occurs
    Then cooldown expiry alone does not create a new notification episode
    And failure behavior is: Re-arm only on confirmed continuous reappearance; one-frame noise does not re-arm.

  @ALERT-005 @mvp
  Scenario: AC-ALERT-005 Evidence-based correction
    Given an alert was issued and score later falls solely by time decay
    When the clear threshold is crossed
    Then no audible all-clear/correction is emitted from decay alone
    And failure behavior is: Coverage loss silently suspends unsupported claims and retains cooldown fences.

  @ALERT-006 @mvp
  Scenario: AC-ALERT-006 Missing notification policy
    Given a previously observed enemy is absent 5000ms then 5001ms under valid coverage
    When missing notification admission runs
    Then no threshold event at 5000ms; an eligible event after 5000ms obeys dedup and audio priority
    And failure behavior is: Drop missing-event audio while critical audio is active; no substituted media.

  @ALERT-007 @mvp
  Scenario: AC-ALERT-007 Critical media readiness
    Given gank/danger/revision media is missing or invalid
    When critical readiness is assessed
    Then the product exposes not-ready and the acoustic gate cannot pass
    And failure behavior is: Do not substitute TTS, an unrelated clip or silently declare visual-only readiness.

  @ALERT-008 @extension
  Scenario: AC-ALERT-008 Map-objective timer alerts
    Given a GSI clock stream in progress with all objectives enabled, including pauses, stale gaps, a backward jump, a forward jump and an announcer clip or critical warning playing at a due time; per-objective lead times set to valid and invalid values; a kill banner shown over the card; the app language set to Thai while the HUD window starts after the main window
    When the clock passes 1:30, 1:45 and 2:00, then later spawn times, pauses and jumps
    Then the 2:00 water rune gets exactly one 30 s and one 15 s pre-warning and one spawn alert; bounty and wisdom runes get spawn alerts only; no alert fires while paused, stale or not in progress, and no backlog fires after a jump; Roshan and Tormentor respawn show unavailable; during a playing clip the text shows on time, the tone is not played, and the clip is not stopped, ducked or delayed; a game clip that starts during the tone preempts it; a disabled objective raises nothing; each enabled lead time gives exactly one pre-warning at that offset and invalid lead times (outside 5 to 60 s, duplicates, more than two) are rejected without changing the stored prefs; the card shows the English objective name with the app-language sentence (Thai when the saved app language is Thai, whenever the HUD window started), sits centred under the danger meter by default on a dark background under a light Windows theme, and may be covered by a video banner; its tone plays once the sink is idle within 5 s of the due time, otherwise it is suppressed and logged, and an announcer or critical clip is never cut, ducked or delayed; each objective's tone differs from the others; each shown alert writes one objective_alert_shown info line
    And failure behavior is: When the clock is missing, stale, paused or not in progress, no alert fires and nothing is derived from wall or browser time. A backward or forward clock jump fires no backlog of passed alerts. When an announcer clip or critical warning is playing, the text alert still shows at its due time and the tone is not played (owner decision 2026-11-22, DEC-EVENT-RUNE-SPAWN revision 3); any game clip that starts during the tone preempts it, so the tone never stops, ducks or delays a clip or the critical cue. A timing without a sourced row in the table, or a respawn without a death signal, stays unavailable and is never shown as a time; rows not yet confirmed against official patch notes are marked so in the table. No memory reading, game input or hidden enemy information. Invalid lead times or a corrupt prefs file keep the last valid prefs (defaults if none) and are reported; they never change the honesty rules of the scheduler.

  @MEDIA-001 @mvp
  Scenario: AC-MEDIA-001 Single event taxonomy
    Given duplicate IDs, duplicate nonzero ranks or invalid tunables exist
    When catalog validation/generation runs
    Then the catalog is rejected before generated runtime tables are published
    And failure behavior is: Do not hand-edit generated downstream copies.

  @MEDIA-002 @mvp
  Scenario: AC-MEDIA-002 Ordinary event arbitration
    Given one tick produces a higher-ranked ordinary event with no ready sound and a lower-ranked mapped event; a multi_kill admitted while a hero_kill clip plays, an equal-rank event during a clip, and a critical cue during an ordinary clip
    When the announcer chooses media
    Then the unmapped event is recorded and skipped, and the next-ranked mapped event is admitted; the multi_kill starts at once while the hero_kill fades out over 100 ms and one clip_preempted {from_event, to_event, fade_ms} info line is written; the equal-rank event is dropped channel_busy; the critical cue starts without delay over the fading ordinary clip; a faded clip reports preempted, never finished
    And failure behavior is: Do not read from disk during admission. Unmapped or invalid events are recorded and skipped; unrelated clips are never substituted. Baseline/reconnect must not invent first blood, kills, level or match-start events.

  @MEDIA-003 @mvp
  Scenario: AC-MEDIA-003 Respawn unvoiced
    Given an admitted own death transitions to respawn
    When the detector publishes the transition
    Then history/state may reflect respawn but the announcer does not voice it
    And failure behavior is: Do not treat every event ID as requiring a sound.

  @MEDIA-004 @mvp
  Scenario: AC-MEDIA-004 Verified paired media
    Given mixed audio is corrupt while an original identity audio file is valid
    When playback is requested
    Then the event pair is rejected and a local reason is recorded
    And failure behavior is: No loose-file/default-pack/generated-card/event-TTS fallback.

  @MEDIA-005 @mvp
  Scenario: AC-MEDIA-005 One audio owner
    Given a clip has a declared visual tail
    When a critical interruption or session change occurs
    Then obsolete audio and visual tails terminate under the same generation; a banner whose audio was preempted by a critical cue keeps its visual until its own end while the critical strip shows
    And failure behavior is: The renderer cannot independently select or replay event media.

  @MEDIA-006 @mvp
  Scenario: AC-MEDIA-006 Bounded hostile package handling
    Given an archive has unsafe paths, duplicate records or expansion beyond limits
    When installation validates the archive
    Then it fails in bounded staging with no active-registry mutation
    And failure behavior is: Cap container/expanded total 512MiB, payload 32MiB, descriptor/registry 2MiB and payload count 2048.

  @MEDIA-007 @mvp
  Scenario: AC-MEDIA-007 Atomic install versus activation
    Given a legacy store has active.json but no loadout.json, then a valid two-pack loadout is requested while a match or equipped audio lease blocks changes
    When the store opens, migrates in memory, receives the loadout request and later resumes after the barrier
    Then the legacy pack is slot 1 without an eager write; the request is deferred; after the barrier loadout.json commits, active.json mirrors slot 1, reopen preserves both packs, and crashes or a mismatched mirror recover to the old or new complete loadout
    And failure behavior is: A failed or deferred loadout change cannot misreport a successful install as active. loadout.json is the commit point, its pending form is last-write-wins, and a corrupt loadout is reported rather than reset.

  @MEDIA-008 @mvp
  Scenario: AC-MEDIA-008 Trust domains are separate
    Given a locally hash-valid package supplies its own public key or claims Store authority
    When the installer evaluates trust
    Then local integrity alone grants neither trusted publisher nor purchase access
    And failure behavior is: Use application-owned trusted keys and newly selected signature namespace.

  @UI-001 @mvp
  Scenario: AC-UI-001 Independent control and overlay
    Given the player changes control-window route
    When gameplay remains active
    Then overlay visibility/focus behavior stays independent and does not cover protected game areas
    And failure behavior is: Native safe-area/focus behavior needs measured evidence.

  @UI-002 @mvp
  Scenario: AC-UI-002 Session monitor field topology
    Given the Live page in none/menu, loading, draft, pregame, live, post-game, unknown or host-lost phase (and after the post-game summary is closed) at 1920×1080, 1920×1000, 1600×900, 1366×768 or the 1280×720 minimum, with only values admitted from GSI and same-session draft memory, plus shell-header measurements at 1280, 1440 and 1920 px widths, with current-match score samples, local history and replay-library state; and a newest ready replay for a different match, no replay for the just-finished match, and replay fetching off.
    When the player resizes Live, the phase changes, the host stops answering, or admitted session and roster values change
    Then in the draft, pregame, live and post-game phases, unless UI-016 pinned mode is active during a match, the ten cards and the minimap pane stay inside the Live box in one of the three arrangements defined in the statement; in arrangement A both card columns equal the map pane height and split evenly in slot order; the ten cards have one size, each team keeps slot ID order, and each card is the full card or the reduced card as the statement defines, with card text at least 12 px; in the post-game phase the page keeps arrangement A and the full final cards; no page or region scrolls and no card or map is clipped; the own hero is highlighted only when its team and slot are known and is filled from GSI, and its stat rows show labelled derived values wherever the module returns them with source tooltips and the caveat 'ไม่รวมผลชั่วคราว / without temporary effects'; null results and unknown values stay em dashes or dashed slots, allies and enemies remain unknown, the scoreboard shows only separately admitted Radiant and Dire scores and the signed GSI clock, while the shell header is the only location for GSI, phase, data-age and capture status; status chips provide detail in tooltips and no long status sentence or strip is repeated above the map; the phase, data-age, capture and deck chips are hidden on every page except Overview while Dota 2 is known not to be running (including a pending launch) and the host answers, the GSI chip, the Lab recording chip when active and the setup button remain, all chips show when Dota 2's state is unknown or the host is lost, and the chips return without overlap at 1280, 1440 and 1920 px once Dota 2 runs, unknown game build and stats-pack build are labelled with the newest supported ruleset marked as fallback, scores and net worth never imply a win probability, the Live page has no event feed, sound/pack panel, GSI hint box or other side panels in any phase (the Idle Board's one primary action and one pack blocker line are not panels), and the window-too-small state appears only below the smallest box defined in the statement; the map header has no title or status text and its centre shows one short state line only when no map image is available; frame setup and detail controls appear under the minimap or capture section in Settings; in the none/menu, loading, unknown and host-lost phases, and after the summary is closed, the Idle Board replaces the ten cards, the minimap pane, the scoreboard and the kill-momentum bar: no hero card and no 'ไม่ทราบฮีโร่' text is present, the headline is the first applicable state in the order of the statement with at most one primary action (Start Dota 2, install GSI or open Status), GSI waiting while Dota 2 is not running is not a problem, the last-match card shows the host record or else the newest Kohbor-recorded local entry (never the newest replay) with a result that is a win, a loss or '— ไม่ทราบ', a 'ดูสรุปเต็ม' button that reopens the post-game summary and an Analytics button only for a ready bundle linked by the install-keyed hash, the today tile shows local matches today, W/L and win rate with the Overview all-modes label and no yesterday or best-hero content, empty history says 'ยังไม่มีแมตช์ที่บันทึก', the pack blocker line appears only when no pack is selected or its media is not ready, no value is zero or a placeholder when its source is absent, and the board does not scroll or clip at the listed sizes; Start Dota 2 appears in the header only while Dota is not running; the post-game summary follows the approximately 600 ms transition or swaps instantly for reduced motion, remains through post_game until a new match starts or it is closed, collapses into the last-match card when the phase returns to none and reopens from it until a new draft, shows only linked GSI/local-history/replay values, and opens Insights → Replay only for a ready bundle linked by the install-keyed hash; after match end the ten cards keep their last observed state with the Final mark (own card from host-recorded end values, others unknown until Stage 2 fills them from the digest); the match ID appears with a copy action from the linked bundle or the current session's in-memory GSI value, and no log, GSI or session history or settings file contains it; shell-header controls do not overlap at 1280, 1440 or 1920 px;  For a finished match, the host persists its epoch, install-keyed hash, observed end values and ended time through phase none and app restart; reopening Live displays that same match until a new draft. A hidden window can surface or reach the panel after match end and its Live entry reopens it. The panel presents all three steps, tells the player to download in Dota, shows watcher and parse state (unknown when no status source exists), supports manual .dem selection, and exposes analysis only for a ready validated bundle linked to the same match. Missing result says "— ไม่ทราบ" and is never derived from kills; score uses "Radiant 33 : 23 Dire" formatting and recap event labels are localized. [DEC-UX-REVIEW-20261125]. The replay box describes only the just-finished match and never labels another match as latest. With no replay and fetch off it shows the Dota 2 download hint and Settings → Replay & AI link. The opponents summary appears only for a parsed, hash-linked replay of this match. At each window size 1920×1040, 1420×760, 1280×720, 960×1032, 1080×1880, 800×600, 640×480, 480×400 and 400×720, in the live phase, ten cards are present, each lies inside the measured box without clipping, no region scrolls, and the smallest text is at least 12 px. At 960×1032 the page shows the layout rather than the window-too-small state. A reduced card opens the full card as a popover without moving any region, and Escape closes it. With no match in progress, the Idle Board appears at every size at which it fits, whatever the ten-card check says.
    And failure behavior is: If the measured box cannot show ten full cards, show reduced cards with text at least 12 px. Show the existing window-too-small state only when the box cannot show the minimap pane with ten portrait cards (in draft: the uncut draft centre; after a match: the post-game summary); never scroll or clip a card or map. Unknown is an em dash or dashed slot, never zero. Derived values require a non-null module result and the admitted own GSI hero ID, level and observed item IDs; allies and enemies stay unknown. Missing, stale, invalid or unlinked scoreboard, history, recap or replay data stays unknown; the kill-momentum bar is never a win-probability estimate. Do not show fabricated game-clock values, path traces or unobserved enemy values. Do not repeat GSI, phase, data-age or capture status outside the shell header; if header controls do not fit, wrap them without overlap. Empty history uses the explicit Thai empty state; unavailable history remains explicitly unavailable. Without an admitted explicit match result, render "— ไม่ทราบ"; never infer win/loss from kills or score. Missing watcher status and scan time remain unknown. A missing or mismatched host record, stale snapshot, unlinked replay, or unvalidated bundle stays unavailable/unknown; never attach the summary to a later match or open replay analysis before bundle validation. A missing match ID shows an em dash and is never derived from the match hash. Without the benchmark opt-in no comparison is shown, never a zero or placeholder comparison. On the Idle Board a missing, unreadable or stale source stays an em dash or explicit unavailable text; the headline never reports a problem for GSI waiting while Dota 2 is closed; the last-match card never falls back to the newest replay and never shows a result inferred from kills.

  @UI-003 @mvp
  Scenario: AC-UI-003 Neutral production start
    Given no admitted game state is available
    When the live view opens
    Then waiting/unknown state is visible and inspector remains neutral
    And failure behavior is: Fixture play/reset/seed controls cannot ship as production authority.

  @UI-004 @mvp
  Scenario: AC-UI-004 Compact unknown cards (retired)
    Given UI-004 is retired and superseded by DEC-SESSION-MONITOR
    When acceptance is assessed
    Then no separate check applies; it is covered by AC-UI-002 and AC-UI-017
    And failure behavior is: None under this ID. The safety rules it carried (no question-mark tiles; no value inferred from account or premium status) are in UI-017.

  @UI-005 @mvp
  Scenario: AC-UI-005 Selected inspector and ownership (retired)
    Given UI-005 is retired and superseded by DEC-SESSION-MONITOR
    When acceptance is assessed
    Then no separate check applies; it is covered by AC-UI-002 and AC-UI-017
    And failure behavior is: None under this ID. The safety rules it carried (cooldown zero is not castability; passive, unlearned, unknown and stale stay distinct; values fenced by session, slot and identity) are in UI-017.

  @UI-006 @mvp
  Scenario: AC-UI-006 Keyboard and focus
    Given an inline detail is expanded inside an open panel or dialog (for example the Live crop dialog)
    When Escape is pressed twice
    Then first close the inline detail, then its parent surface, restoring control focus safely; Live has no inspector step (UI-005 retired)
    And failure behavior is: Do not steal focus from the game or announce every timer tick.

  @UI-007 @mvp
  Scenario: AC-UI-007 Native estimated timers
    Given game clock pauses or becomes stale
    When wall time passes
    Then timers freeze and cannot become observed-ready from browser time
    And failure behavior is: Reviewed enemy ULT/BKB/TP timer scope, at most 15 keys; arbitrary fixture timers remain tests.

  @UI-008 @mvp
  Scenario: AC-UI-008 Peripheral threat salience
    Given the session monitor shows a live field with valid capture
    When a critical warning is admitted, then revised, and capture later becomes stale
    Then the map frame and banner enter the critical state within the same admission, clear on revision or expiry, and the stale state dims and labels the map instead of keeping live markers
    And failure behavior is: Routine updates never flash or pulse; no motion is derived from predicted paths, decay or unobserved data; reduced motion replaces animation with static emphasis.

  @UI-009 @extension
  Scenario: AC-UI-009 Edge quick panel
    Given a supported Windows borderless live or bot match with Dota foreground and the orb enabled
    When across normal live or bot matches the tester uses the orb or panel and exercises hover, protected regions, focus loss and Settings, and admits a qualified critical alert while the panel is open
    Then at least 30 orb or panel interactions are logged with zero activation_detected; only guarded hit regions receive orb input and the outer 8 px pass clicks through. No orb or panel pixel intersects PROTECTED_REGIONS. The panel closes and the orb locks in the alert admission while the cue meets its acoustic deadline. Unknown stays unknown, the orb hides outside a match or in exclusive fullscreen, and an induced activation closes the panel, restores click-through and hides the orb until the match ends. Settings can disable the orb and each panel control has a keyboard-reachable deck twin
    And failure behavior is: A qualified critical alert closes the panel and locks the orb in the same admission without delaying the critical cue. Unknown status is never shown as ready. Log activation, close the panel and restore click-through immediately. Hide the orb if click-through cannot be guaranteed.

  @UI-011 @extension
  Scenario: AC-UI-011 Orb sound mixer
    Given a supported match, present, mixed, missing and unreadable sessions, and mixer settings with zero to three slots (Kohbor, Music and an added multi-session application), Focus level and optional hotkey
    When the player configures and reorders slots, adjusts, mutes, focuses, restores, uses a wheel and encounters missing or failed sessions
    Then the panel shows Game first and at most four channels in the configured order and fits at 720p and 1080p without covering a protected region, each present channel exposes its actual 0 to 100% value and mute, a mixed application shows its range and moves all sessions together, a configured application without a session shows the missing state, Focus lowers every non-game application channel to the selected level, never lowers the Kohbor announcer, and restores each prior value, the hotkey is inactive unless enabled, wheel steps by 5% only with panel open, failures are honest, invalid slot settings are refused, and every control has a deck twin
    And failure behavior is: Never show a missing or unreadable session as controllable, and never show one invented value for an application whose sessions differ. Refuse more than three slots, a duplicate application, Dota as a slot, or a second Kohbor or Music slot; an invalid stored setting falls back to the defaults. On set failure restore the last read value and state the reason. Preserve Dota focus and critical-alert priority.

  @UI-010 @extension
  Scenario: AC-UI-010 Display-only hero pick card
    Given an admitted draft, deck-selected position and bracket, and supported 1920×1080 layout
    When the player picks or changes hero, advances through selection, strategy and showcase, and uses builds with and without admitted 5b output
    Then the single column occupies x=1728–1907 from y=132 to no lower than y=860, scaled with height, with text no smaller than 12 px, and shows the read-only list before own pick and existing pick card after it; the list shows historical bracket win rate and game count, labels under-1,000 samples low-data and five position groups as estimates, discloses that listed heroes may be banned or already picked, never shows win-chance %, accepts no in-game input, and has its own on/off switch; v2 only strikes picked heroes when 5b is available; counter suggestions appear only from the shipped reviewed table, only with at least one identified enemy and known slot and own sides, at most three in game, never as a statistic, and none while either side is unknown; a statistical matchup edge remains unavailable pending a qualified source
    And failure behavior is: Hide without an admitted own pick, a supported placement or an active draft phase. Suppress v2 comparisons when 5b is unavailable and keep eligible v1 content. Remove previous hero statistics immediately on a repick or swap.

  @UI-015 @extension
  Scenario: AC-UI-015 Overlay layout editor
    Given the layout editor with the objective card at its default, 1920x1080 and 2560x1440 previews, and a corrupt layout file
    When the user drags and resizes the card into protected regions and edges, resets it, and restarts
    Then the box always stays inside the safe area and off the protected regions except that the objective card may enter at most the top 24 px (at 1080, scaled with height) of the announcement region and is clamped there when dragged deeper, a widget without that allowance stays fully blocked, the default card sits centred under the danger meter with a 4 px gap, reset restores the default, the saved layout persists with its schema_version and is applied to the card in the overlay, a corrupt file falls back to the default, and each change writes one layout_changed info line
    And failure behavior is: An unreadable or invalid layout file or entry falls back to that widget's default and is reported; an out-of-bounds value is clamped into the safe area, never applied raw. Changing a layout never steals Dota focus or makes an overlay window interactive.

  @UI-016 @mvp
  Scenario: AC-UI-016 Second-monitor Live layout
    Given left and right second-monitor settings at 1920×1080, 1600×900 and 1440×900, plus an undersized window, before/during/after a match and with a stale capture; own GSI samples with HP drops, healing and missing fields; a verified and an unverified objective schedule; and playback with and without an output-level meter
    When the player selects a side, resizes the window or enters/leaves draft, pregame and live phases while the GSI game clock and team scores advance
    Then while the setting applies the enemy five-card row is directly above the map panel and our five-card row directly below it, all three regions share the map panel width and remain inside the box with no overlap, scroll or clipping, every card remains complete at 12 px text or larger, and map geometry does not depend on card or panel content; on both edges all five outer panels fit at 1920×1080, and smaller 1600×900 and 1440×900 boxes omit panels from lowest priority upward while preserving text at 12 px or larger; the damage rows are newest-first and merge drops within 0.5 s, do not attribute damage, and omit muted heal rows while the HP sparkline includes observed gains; the orb has no input controls and never shows listening or a fabricated level, is static under reduced motion or when hidden, and tracks only admitted output playback; the farm graph uses own GSI samples and marks LH@10 only after 10:00, while its kill timeline uses the scoreboard's same score samples and leaves the three-minute momentum bar intact; objective and Roshan values are '— ไม่ทราบ' unless current-patch rules or admitted GSI fields verify them, and unknown map positions are omitted; below the legible minimum the window-too-small state appears; outside a match, at an unknown phase or after host loss the centred layout returns and the stored side remains reachable on the Live page; the shell header/footer stay visible and only the pinned-mode navigation rails change
    And failure behavior is: Without a stored side, outside a match, during an unknown phase or after host loss, show the centred layout and keep the side selector available. If the measured box cannot show the two five-card rows and map panel legibly with card text at least 12 px, show the existing window-too-small state; never scroll, clip cards or move/resize the map because of card or panel content. If the outer area is too small for every panel, omit the lowest-priority panels first. Missing, stale, malformed or patch-unverified objective rules show '— ไม่ทราบ'; unknown rune, lotus or Roshan positions are not drawn, and an unverified pit never gets a marker. The Roshan death button is absent without a verified respawn window. Unknown values remain dashed slots or em dashes, never zero or guessed values. A stale or unavailable capture keeps its stale or waiting presentation; an old frame is never shown as live. Damage attribution remains unknown; missing hero timers are not inferred; no listening state, microphone, input field or fake audio level is shown.

  @UI-017 @mvp
  Scenario: AC-UI-017 Second-monitor content from admitted sources
    Given a session with and without admitted draft identities, a known and unknown own team, risk counts present and absent, no objective source, own GSI abilities, ally ultimate-dot inputs present and absent, and peer data present and absent
    When the second-monitor Live page renders
    Then both layouts show exactly five own-team slots and five enemy slots in slot order using the shared replay-card structure; the own hero appears once in its team row and its admitted values come from GSI; ally vitals/cooldowns appear only with admitted peer sharing; enemy values remain unknown without an admitted source; unknowns render as em dashes or dashed slots, no enemy value is inferred, and abnormal states are absent
    And failure behavior is: Unknown is an em dash, never zero, never a guessed side and never a guessed cooldown. If the own team or own hero cannot be matched, the ally cards stay unknown and no ultimate-dot state is bound to a guessed ally. An unrecognised dot value is unknown. Cooldown zero is not proof of castability; passive, unlearned, unknown and stale remain distinct. No value is inferred from account or premium status. An unknown slot is a dash or a dashed slot, never a question-mark tile. A value is bound to a card only when its session, slot and identity all match; data from an unverified unit is never shown.

  @UI-018 @mvp
  Scenario: AC-UI-018 Second-monitor rune countdowns on the minimap
    Given verified and unverified current-patch schedules for power runes, bounty, wisdom, lotus and Tormentor; known and unknown normalised spot positions; a stale or malformed schedule; admitted and absent GSI roshan fields; and an own captured map frame that is fresh, stale or absent
    When the pinned minimap renders and the GSI game clock advances
    Then known rune and lotus positions show seconds only in the final 60 game-clock seconds and briefly show 'พร้อม'; no wall-clock extrapolation or guessed pixels appear; unknown schedules and positions remain unknown or omitted; Roshan pit and side-change information appears only when verified, otherwise the overlay says '— ไม่ทราบ' without a pit marker; Roshan respawn and its manual death control remain unavailable unless both rule and signal gates are met; the overlay is pointer-inert and appears only over the captured map image in pinned live mode;  On the map, each known rune shows only its type mark and time until the configured alert lead threshold; the full chip appears only within that lead (or final ten seconds without a configured lead). Rune kinds have distinct shapes, names appear in a legend below the map, and a source/schedule patch difference uses a dashed ring. Unknown positions remain absent. [DEC-UX-REVIEW-20261125].
    And failure behavior is: A missing, malformed, stale, patch-unverified or unavailable schedule shows '— ไม่ทราบ' in the objective panel and no countdown labels on unknown spots. Positions absent from admitted local map data remain omitted; approximate pixels are never promoted to measurements. An unverified Roshan pit remains '— ไม่ทราบ' with no pit marker or side-change pulse, and no Roshan death control appears without a verified respawn rule. Overlay labels never draw without Kohbor's own map image, never appear outside pinned live mode, and never accept pointer input. Unknown spots, schedule, source patch or scan state remain omitted or explicitly unknown; do not invent map coordinates or imply installed-patch compatibility. The legend must identify only admitted rune types and patch-difference rings must be dashed and described as provenance.

  @UI-019 @mvp
  Scenario: AC-UI-019 Second-monitor broadcast-style draft board
    Given a draft with some heroes identified, the own team known and unknown, names present with the setting on and off, and statistics present, absent and out of range
    When the second-monitor Live page renders during the draft and after it
    Then the map square shows two team rows of five slots; identities come only from same-session draft memory; names appear only with the setting on; our side shows an estimated win rate and position, the enemy side a win rate and a guessed lane; no win chance appears; unknown values are em dashes; and the minimap returns after the draft
    And failure behavior is: An unidentified hero, a missing name, a name while the setting is off, or a missing or out-of-range statistic shows an em dash. Statistics are shown only for identified heroes. Low-data statistics carry a low-data label.

  @MEDIA-009 @extension
  Scenario: AC-MEDIA-009 Per-application session volume
    Given a fake session manager with present, missing and unreadable sessions, applications with several sessions at equal and differing levels, and persisted original levels
    When the host sets, restores, crashes and restarts, and the default device or session changes
    Then only eligible Dota and slot-configured application sessions change, all sessions of an application move together, differing session values are recorded and restored per session, originals restore on exit/disable/reset and after crash restart, changed devices/sessions are re-read before use, logs contain only the fields this requirement permits (including the paired apply_start and apply_done lines, whose request counters pair every start with one done), and no process input, memory or files are accessed; on the owner PC lower Dota, Chrome and an added application, kill Kohbor, restart and confirm original levels restore
    And failure behavior is: Do not change an unreadable, missing or unconfigured process, or an application with differing sessions whose originals cannot be recorded per session. On restore failure report it honestly and retain recovery data for the next start.

  @STATS-001 @extension
  Scenario: AC-STATS-001 Separate consent for public hero statistics
    Given a fresh profile, separate account and consent states, and a controllable provider with a seeded stats cache after opt-in
    When the player signs in, opens a draft and changes unrelated consents before explicitly opting in, then revokes while a request is pending
    Then only the dedicated switch enables the route. Revocation stops all new sends, discards the late response, clears displayed statistics and deletes the local stats cache while local core remains available
    And failure behavior is: Keep sends and cache access disabled after revocation, including on retry or restart. A late response shall not restore display or cache. Report a cache deletion error accurately and keep the revoked cache inaccessible.

  @STATS-002 @extension
  Scenario: AC-STATS-002 Closed outgoing public statistics projection
    Given public hero statistics consent is on and test data contains the own hero, an optional manual bracket and forbidden fields
    When the host constructs and sends a valid request, then receives negative cases with an extra field including each forbidden data class
    Then v1 list requests are fixed public table requests, no more than four per rolling 24 h counting every request that attempted to connect or send and none that failed or was cancelled before any network I/O, with no user- or match-specific fields; position and bracket filtering occurs locally, and counter suggestions cause no request and send no identified hero. The separate pick-card flow carries only the admitted own hero ID and, within the approved ceiling, an optional manual bracket; the current implementation sends the own hero ID only and no bracket (STATS-004), and forbidden context is rejected before send
    And failure behavior is: Reject requests with extra or invalid fields before transport. Do not serialize a wider game, account or draft object or substitute a missing own hero ID.

  @STATS-003 @extension
  Scenario: AC-STATS-003 Honest public statistics values and states
    Given minimum samples have been fixed and fixtures cover valid and missing metadata, stale data, every unavailable state and sample sizes around the minima
    When the host evaluates provider responses, cache expiry, a new hero and consent transitions
    Then each shown value carries source, window or unspecified label, fetch time and its sample size, every state is distinct, and insufficient or expired data produces no unsupported value. No invented value, silent fallback or win-chance percentage appears; the suggestions list shows source and sample, low-data below 1,000 games, labels estimated five-position groups, discloses possible banned/picked heroes, shows no win-chance percentage, and never fills unknown provider metadata
    And failure behavior is: Withhold unsupported or undersampled values. Use eligible cached values only with explicit age and stale labelling when applicable. Never silently fall back, invent a number, reuse another hero's results or interpret missing data as zero.

  @STATS-004 @extension
  Scenario: AC-STATS-004 Own-hero item popularity request and honest values
    Given consent off, then on, an admitted own hero, a mocked provider with valid, extra-field, oversized, unknown-ID, empty-phase and below-minimum fixtures, and a pending request at revocation
    When the host builds, sends and parses the request
    Then only hero_id leaves the machine; the request is not sent with consent off or before an admitted own hero; every displayed item shows provider, population, window label, fetch time and count; below-minimum and unknown values are withheld or labelled; no win rate, win chance or "best build" claim appears; revocation discards the late response and deletes the cached lists
    And failure behavior is: Consent off, no admitted own hero, provider error, 429, invalid or oversized response, unknown hero, or an empty phase each give their own state with no list. Never fill a phase from another hero, an older patch, a default build or general knowledge. Never retry automatically after a failure (the same latches as the draft column). Revocation follows STATS-001: discard a late response and delete the cached lists. Never show a win rate, win chance or "best build" claim.

  @STATS-005 @extension
  Scenario: AC-STATS-005 OpenDota hero benchmarks request and separate bracket opt-in
    Given a release build with synthetic OpenDota transports returning valid, partial (null points), malformed and unknown-hero bodies; `benchmarks_on` off, then on; `benchmarks_bracket_on` off, then on; a stored bracket of none and of 3; and a seeded benchmarks cache holding all-ranks and bracket-specific entries
    When the host builds and sends the benchmarks request in each switch and bracket combination, the second switch is turned off, then `benchmarks_on` is turned off while a request is pending
    Then with `benchmarks_on` off no request is sent; with it on and the second switch off, or on with all ranks chosen, the path is /api/benchmarks?hero_id=<id> with no bracket; with both on and bracket 3 the path is /api/benchmarks?hero_id=<id>&bracket=3; a bracket outside 1 to 8, an extra field or a renderer-supplied value is rejected before send; the all-ranks cache key is unchanged and a bracket entry is keyed by hero and bracket; turning the second switch off cancels in-flight work, discards a late result and deletes only the bracket-specific cache values; turning `benchmarks_on` off deletes the whole cache; the view names the bracket or all ranks; null and malformed points stay unknown and never become zero; the pick-card route still sends the own hero ID only; the budget remains four per rolling 24 h shared with /api/heroes; native evidence is one owner check of the consent flow in a release build
    And failure behavior is: Either switch off, unknown consent or a corrupt preference means no benchmarks request, and a bracket is never sent without both switches on and a stored bracket choice. A request with an extra field, a bracket outside 1 to 8 or a renderer-supplied value is rejected before transport. Offline, rate-limited, budget-exhausted, provider error and invalid-body results each show their own state with no curve, never a zero or a value from another bracket. A deletion error is returned to the UI and the cache stays inaccessible. Existing users who enabled `benchmarks_on` before the second switch existed keep sending the hero ID only until they switch it on themselves.

  @VOICE-001 @mvp
  Scenario: AC-VOICE-001 Explicit microphone consent
    Given mic consent is false
    When PTT or account/cloud/peer action occurs
    Then no microphone stream opens
    And failure behavior is: Other consent and account sign-in never enable mic.

  @VOICE-002 @mvp
  Scenario: AC-VOICE-002 Remappable conflict-safe PTT
    Given a new binding cannot be registered
    When the user changes the shortcut
    Then the prior working binding/settings remain and error is visible
    And failure behavior is: Do not silently remap or steal reserved keys; Alt+M remains mute.

  @VOICE-003 @mvp
  Scenario: AC-VOICE-003 One bounded voice turn
    Given a turn is decoding and a new valid press arrives
    When the new turn starts
    Then the prior turn is cancelled; unmatched release and repeat held press do not create work
    And failure behavior is: Late callbacks cannot resume the superseded request.

  @VOICE-004 @mvp
  Scenario: AC-VOICE-004 Bounded transient audio
    Given device opening fails or a turn is cancelled
    When capture exits
    Then stream/resources are released and transient data is zeroed/dropped within the frozen handoff contract
    And failure behavior is: No persistence or indefinite decoder retention; STT ownership/lifetime must be closed before integration.

  @VOICE-005 @mvp
  Scenario: AC-VOICE-005 Local or user-chosen cloud conversation
    Given a local or (once its contract exists) cloud STT or answer provider that is available, then unavailable, a user who selects the local path, then the cloud path, between turns, a fixture provider that records every outbound request, and no cloud voice contract recorded
    When the player finishes a held PTT turn, or the selected path becomes unavailable during the turn
    Then the turn runs only on the selected path; if that path is unavailable the product reports unavailable and preserves critical local alerts, and the other path receives no request; the microphone opens only for the held PTT turn and is not opened by choosing a path; on the local path nothing leaves the machine; while no cloud voice contract is recorded a cloud selection sends nothing and reports unavailable; no raw speech or text appears in any log, journal event, analytics event, crash report or file on either path; user-facing events carry state and timing only
    And failure behavior is: Never switch from the selected path to the other path silently: when the selected path is unavailable the product reports unavailable with the VOICE-007 state that applies and preserves critical local alerts, and sends nothing on the other path; choosing the other path is a user action for a later turn. A selection of the cloud path is never made by sign-in, provider selection, key entry, Ask, cloud advice consent or any other action alone, and never opens the microphone. Never log or persist raw speech or text on either path. Before the cloud voice contract and the decision named in open_decisions exist, no audio, transcript, question, memory or game context leaves the machine for voice.

  @VOICE-006 @mvp
  Scenario: AC-VOICE-006 Priority preemption
    Given a Voice turn is listening/decoding/answering/speaking
    When a qualified critical alert is admitted
    Then the turn is cancelled and the urgent cue meets its acoustic deadline; and an interface sound that is playing or requested at that moment is cut or dropped at once, so that it never delays the urgent cue, never plays after it and records its outcome reason
    And failure behavior is: No stale answer or visual tail may resume later. Ordinary announcer preemption also fences the superseded voice answer. An interface sound that cannot be admitted is dropped and is never played late.

  @VOICE-007 @mvp
  Scenario: AC-VOICE-007 Honest preparation and failure
    Given a selected local model is cold or absent
    When a turn requests inference
    Then the UI shows preparing or unavailable with bounded completion behavior
    And failure behavior is: Do not hide failed/rejected turns from completion/latency statistics.

  @MEM-001 @mvp
  Scenario: AC-MEM-001 Local evidence-supported aggregates
    Given an archive lacks explicit outcome or death-cause facts
    When the memory reader builds a snapshot
    Then those facts remain unknown and no fabricated winrate/death narrative appears
    And failure behavior is: Peer data and model guesses cannot become observed memory.

  @MEM-002 @mvp
  Scenario: AC-MEM-002 Atomic versioned snapshots
    Given a snapshot rebuild fails halfway
    When the next reader opens memory
    Then the prior valid snapshot or explicit unavailable state is used; no partial snapshot is admitted
    And failure behavior is: Changing storage engines needs migration and budget evidence.

  @MEM-003 @mvp
  Scenario: AC-MEM-003 Durable forget cutoff
    Given older local logs remain after a memory clear
    When the application restarts and rebuilds memory
    Then sources at or before cutoff cannot be re-learned; cutoff cannot move backward
    And failure behavior is: Corrupt cutoff fails closed. Do not persist a process-monotonic timestamp across restarts; conservatively exclude same-granularity source timestamps.

  @MEM-004 @mvp
  Scenario: AC-MEM-004 Bounded source-linked summaries
    Given a session is incomplete or an outcome is unobserved
    When summary generation runs
    Then partial/unknown is shown and win/loss/death cause are not inferred
    And failure behavior is: Do not call a model narrative a proven event.

  @MEM-005 @mvp
  Scenario: AC-MEM-005 Separate history deletion
    Given the player chooses forget memory
    When clear executes
    Then derived memory is forgotten and unrelated archives remain
    And failure behavior is: Automatic archival retention/deletion needs an explicit rule.

  @MEM-006 @mvp
  Scenario: AC-MEM-006 Local own-match history
    Given admitted payload sequences for a completed match won and lost, a match left before the winner is known, a draft-only lobby, a custom game, an unverified owner, a captured bot match and a corrupt history file, consent-off/on states and synthetic OpenDota fixtures covering valid, duplicate, private, empty, 404, rate-limit, offline and malformed responses
    When the host processes the payloads, restarts, clears the history and computes the summary, the user enables own-history, requests the Overview, retries, clears both stores and revokes consent
    Then exactly one entry per played match is stored with the keyed hash and no raw match ID or SteamID64; the result follows win_team against the own team; a left match has a null result; the lobby, custom game and unverified owner store nothing; every match type is unknown and counted when it has a result; the summary counts ranked, unranked and unknown-type matches with a result and excludes bot, custom, lobby and null-result matches; the file never exceeds 500 entries; a corrupt file starts empty; and clearing empties the store; no request occurs before consent; requests use only the verified 32-bit own account ID, fixed endpoint, projected fields and a limit no greater than 150; at most one automatic request occurs per app start and no more than four network-reaching requests occur per rolling 24 h; matches merge by the same install-keyed hash with local rows preferred and only older provider rows added; bot, custom and lobby provider rows are excluded while local unknown types count until known; each failure and empty result has its explicit state; only the account ID while enabled, keyed match hashes and projected cached fields are stored; revoke stops sends, removes the account ID and cache, and clearing empties both histories without turning consent off
    And failure behavior is: Unverified or mismatched ownership, custom games and spectating record nothing. A corrupt or oversized file starts empty with one warning code, and a failed write keeps the previous file. An abandoned entry never replaces a completed entry for the same match. A hero win rate is computed only from 5 counted games. OpenDota is not contacted while consent is off, without a current verified own account ID, or without the installation HMAC key. Private profile, empty result, 404, provider rate limit, local request-budget exhaustion, offline transport and invalid response are explicit states; failed requests preserve any previous cache. Revocation cancels transport and prevents late cache writes before deleting the cache. A cache-write or revoke-deletion failure is reported.

  @ADVICE-001 @mvp
  Scenario: AC-ADVICE-001 Required local/manual advice
    Given cloud consent is off and local inference is ready
    When manual advice is requested
    Then only permitted local context is used and critical warnings retain priority
    And failure behavior is: Unavailable local provider produces unavailable, not a silent remote request.

  @ADVICE-002 @mvp
  Scenario: AC-ADVICE-002 Independent cloud consent
    Given the user signs in, selects a provider, enters a key or presses Ask
    When cloud advice dispatch is evaluated
    Then none of those actions alone grants context consent
    And failure behavior is: Block the send and offer local/unavailable.

  @ADVICE-003 @mvp
  Scenario: AC-ADVICE-003 Closed cloud projection
    Given a local state also contains enemy data, items, exact clock, memory, voice or account identifiers
    When cloud projection is built
    Then only the closed allowed fields pass and extra fields are rejected
    And failure behavior is: Never serialize the entire game/local context and redact afterward.

  @ADVICE-004 @mvp
  Scenario: AC-ADVICE-004 Consent and session cancellation
    Given a consented request is in flight
    When consent is revoked before response delivery
    Then future sends stop and the old response is discarded
    And failure behavior is: Retries, CLI/API and error paths cannot bypass the latest consent generation.

  @PEER-001 @extension
  Scenario: AC-PEER-001 Fresh opt-in join
    Given peer consent is false or an invitation is accepted without new checked consent
    When native join is requested
    Then the request is rejected before networking
    And failure behavior is: No autojoin, saved room credentials or view-only mode.

  @PEER-002 @extension
  Scenario: AC-PEER-002 Strict source admission
    Given one required source condition is missing or invalid JSON arrives
    When publication is evaluated
    Then prior publication is withdrawn and no new sample is sent
    And failure behavior is: Do not replay an older valid source until a new admitted observation arrives.

  @PEER-003 @extension
  Scenario: AC-PEER-003 Narrow complete vitals
    Given a sample omits alive, has HP above max or includes ability/item/position
    When schema and semantic admission run
    Then the sample is rejected; unknown is not defaulted
    And failure behavior is: Ability/item sharing requires a new protocol and consent decision.

  @PEER-004 @extension
  Scenario: AC-PEER-004 Bounded membership
    Given owner leaves or membership exceeds its timeout
    When relay state advances
    Then the appropriate membership/room closes and clients require explicit new join
    And failure behavior is: Invite rotation invalidates future old-code joins but does not itself kick current members.

  @PEER-005 @extension
  Scenario: AC-PEER-005 Conservative peer age
    Given an observation is repeatedly polled without a new game sample
    When relay/native/UI age calculation advances
    Then polling never rejuvenates it; 2000ms may be live and 2001ms is stale/null
    And failure behavior is: Do not compare wall clocks across devices or retain live vitals when IPC stops.

  @PEER-006 @extension
  Scenario: AC-PEER-006 Bounded network worker
    Given a transport timeout occurs
    When retry logic runs
    Then bounded 0.5–5s retry and successful null probe precede resuming samples
    And failure behavior is: Use 1500ms request timeout, 32KiB reply cap and normal 500ms cadence; no task per game tick.

  @PEER-007 @extension
  Scenario: AC-PEER-007 Native credentials and trusted origins
    Given a renderer asks for an arbitrary origin/path/redirect or account, refresh or member credentials
    When transport authorization runs
    Then untrusted request is rejected and tokens stay native; account and refresh tokens are sent only to the pinned account-service origin and never enter the renderer
    And failure behavior is: No URL credentials/query/fragment, redirects or token logging. An account or refresh token exposed to the renderer or sent to an origin other than the pinned account-service origin fails.

  @PEER-008 @extension
  Scenario: AC-PEER-008 Leave fences old work
    Given a join/sync response is delayed
    When the player leaves before it arrives
    Then late data cannot reconnect or repopulate the room
    And failure behavior is: Remote delete is best effort; report expiry behavior without promising instantaneous remote erasure.

  @PEER-009 @extension
  Scenario: AC-PEER-009 No peer persistence or AI
    Given memory/history/advice attempts to consume a peer sample or account records are persisted
    When peer-data routing and account persistence are checked
    Then the route is denied and samples are not written to logs or AI; only rule-26 allow-list fields persist, single-use challenges are purged after consumption or expiry within at most 10 minutes, and no deny-list value is stored
    And failure behavior is: Friendship/premium/cloud consent cannot expand recipients. Peer samples remain transient; the account service fails this requirement if it persists any value outside the rule-26 allow-list or any deny-list value, including a challenge after consumption or expiry or beyond the 10-minute maximum.

  @PEER-010 @extension
  Scenario: AC-PEER-010 Separate-scope ability and cooldown sharing
    Given a teammate shares vitals but has not granted the abilities scope, and another teammate has granted both
    When the receiver renders both allied cards
    Then the first shows vitals with a not-shared skill row and no ability payload was transmitted; the second shows only admitted ability levels and cooldowns with their age, and withdrawing the scope clears them
    And failure behavior is: Without the abilities scope nothing is sent or shown; unknown cooldown stays unknown; cooldown zero is not shown as ready; no item, position, enemy or selected-unit data.

  @ACCOUNT-001 @extension
  Scenario: AC-ACCOUNT-001 External-provider sign-in
    Given a user starts sign-in with the configured external identity provider
    When the provider hand-off returns through the loopback redirect
    Then the flow uses the system browser and PKCE, uses one provider, opens no embedded webview, and collects no credentials in Kohbor
    And failure behavior is: A flow using multiple providers, an embedded webview, or Kohbor-entered credentials fails.

  @ACCOUNT-002 @extension
  Scenario: AC-ACCOUNT-002 Minimal provider identity storage
    Given an external identity provider has authenticated a user
    When the account service stores the login identity
    Then it stores a keyed hash of the provider subject and stores no email, provider profile data or provider token
    And failure behavior is: The requirement fails if service storage contains the raw provider subject, email, provider profile data or a provider token.

  @ACCOUNT-003 @extension
  Scenario: AC-ACCOUNT-003 Separate account identity layers
    Given an account has a login identity, account id, friend code and display name
    When identity is disclosed during an account or social operation
    Then the three identity layers remain separate and only the friend code and display name reach the owner's chosen counterparts
    And failure behavior is: The requirement fails if the account id, login identity or any other identity value is disclosed, or disclosure reaches anyone beyond the owner's chosen counterparts.

  @ACCOUNT-004 @extension
  Scenario: AC-ACCOUNT-004 Private rotatable friend codes
    Given an account is issued a friend code
    When the code is inspected and then rotated
    Then the code is random, non-sequential, checksummed, rotatable and uses a Kohbor-only format
    And failure behavior is: A sequential, unchecked, non-rotatable or non-Kohbor friend code fails validation.

  @ACCOUNT-005 @extension
  Scenario: AC-ACCOUNT-005 Protected Kohbor sessions and cache clearing
    Given a user has a Kohbor account session and cached account data
    When the session is renewed, then the user signs out or switches accounts, once with no match active and once during a match
    Then the session is short-lived, rotating, device-bound and stored under OS user-scoped protection; with no match active all cached account data is erased, uploads stop at once and the app shows the sign-in screen; during a match the sign-out is refused with the reason shown and nothing is erased
    And failure behavior is: A session that is not Kohbor-issued, short-lived, rotating, device-bound and OS user-protected fails; cached account data remaining after sign-out or switch, or an upload after sign-out, also fails; a sign-out that is accepted during a match also fails.

  @ACCOUNT-006 @extension
  Scenario: AC-ACCOUNT-006 Offline account independence
    Given the device has no network or the account service is unavailable and the installation has signed in before and is within its 30-day offline validity
    When the application starts and the user uses local functions
    Then startup and every local function are unaffected and the account surface reports offline or unavailable without prompting
    And failure behavior is: Within the offline validity period, network or account-service unavailability must not interrupt startup or any local function, or prompt the user.

  @ACCOUNT-007 @extension
  Scenario: AC-ACCOUNT-007 Product-scoped token authority
    Given a token or ticket is presented for account or relay authority
    When its issuer and audience are checked
    Then only a Kohbor issuer with one of the audiences broker, relay, commerce, live or analytics is accepted, by the service that audience names, and tokens from another product or audience are rejected
    And failure behavior is: A token or ticket with an issuer other than Kohbor, or with an audience other than its single authorized audience, is rejected.

  @ACCOUNT-008 @extension
  Scenario: AC-ACCOUNT-008 In-app account export and deletion
    Given a user has an account and can access its controls in the app
    When the user exports and then deletes the account
    Then the account can be exported; deletion removes every server record (profile, digests, memory, consent copies, grant claims) and local cache and writes one ledger entry with only the keyed login-identity hash and deletion time; after a backup restore, replay removes the restored account but not a newer account with the same login hash; the entry is purged after 30 days once no earlier backup remains
    And failure behavior is: Export or deletion unavailable in the app, any server record or local cache remaining after deletion, a ledger entry holding anything beyond the keyed login-identity hash and deletion time, a ledger stored inside the restored database, a replay that deletes an account created after the recorded deletion, or an entry kept past 30 days once no earlier backup remains, or purged while one does, fails.

  @ACCOUNT-009 @extension
  Scenario: AC-ACCOUNT-009 No unapproved platform identity binding
    Given DEC-STEAM-BINDING is undecided or a binding is enabled under a decided record
    When a platform identity is considered for an account
    Then none is bound while undecided; any bound identity has provider verification and a local match and is not a login, recovery credential, search key or displayed value; the link is optional, stored only as a keyed hash and required by no paid line
    And failure behavior is: A platform identity bound before DEC-STEAM-BINDING is decided, without both proofs, or used as a login, recovery credential, search key or displayed value fails.

  @ACCOUNT-010 @extension
  Scenario: AC-ACCOUNT-010 No cross-product account sharing
    Given a Kohbor account and another product account exist or a link is proposed
    When account data and trust material are handled or the cross-product link is attempted
    Then nothing is shared with or imported from the other product and a link proceeds only after its own decision and consent
    And failure behavior is: Any account, identifier, key, secret or endpoint shared with or imported from another product, or any cross-product link without its own decision and consent, fails.

  @SOCIAL-001 @extension
  Scenario: AC-SOCIAL-001 Account boundary for social actions
    Given a signed-in user submits a friend lookup, or a user who has not signed in opens the app
    When account checks and exact friend-code lookups run
    Then the app requires sign-in before use; account-only social actions run only for a signed-in account; lookup locates an account only by an exact server-minted friend code, and unknown-code, blocked-pair and requests-off denials are indistinguishable
    And failure behavior is: No public social directory or implicit platform-friend import. A lookup must use an exact server-minted friend code; denial reasons for unknown code, blocked pair and requests-off outcomes are indistinguishable.

  @SOCIAL-002 @extension
  Scenario: AC-SOCIAL-002 Friendship is not sharing consent
    Given two users become friends and presence is enabled
    When a targeted invitation arrives
    Then a new checked peer-sharing action is still required before joining
    And failure behavior is: Presence means app online only; avoid public last-seen/history.

  @SOCIAL-003 @extension
  Scenario: AC-SOCIAL-003 Transactional invitation authority
    Given a block/revoke races an invitation or admission
    When authorization resolves
    Then the frozen server transaction order rejects stale authority; no automatic fallback to another route occurs
    And failure behavior is: Tokens/account IDs do not leak to a relay; production awaits full private design.

  @OBS-001 @mvp
  Scenario: AC-OBS-001 Explicit local media session
    Given OBS is installed but recording has not been requested
    When the desktop app starts or enters a match
    Then no recording/replay/microphone starts automatically
    And failure behavior is: Credentials remain local; no cloud/stream upload.

  @OBS-002 @mvp
  Scenario: AC-OBS-002 Observe before audio suppression
    Given two admitted events share a tick and only one is voiced
    When highlight eligibility is evaluated
    Then the quiet/suppressed eligible event can still schedule a clip
    And failure behavior is: Wrong-owner/stale/out-of-session events cannot qualify.

  @OBS-003 @mvp
  Scenario: AC-OBS-003 Measured clip coverage
    Given the buffer cannot cover the full requested interval
    When a clip is saved and indexed
    Then actual coverage and partial reason are reported; full coverage is not fabricated
    And failure behavior is: Saving the entire OBS buffer is not proof of exact trimming.

  @OBS-004 @mvp
  Scenario: AC-OBS-004 Recorder failure isolation
    Given OBS stops while valid telemetry/alerts run
    When recording operations fail
    Then status shows recorder unavailable while local alerts keep functioning
    And failure behavior is: Bound pending saves; no blocking trim on the critical path.

  @OBS-005 @mvp
  Scenario: AC-OBS-005 Recording-mode evidence
    Given recording is active during a validation profile
    When CPU/RAM/GPU/FPS and alert timings are measured
    Then receipts separate app processes from OBS and report combined totals without inventing a combined cap
    And failure behavior is: No assertion that the external recorder belongs to the app Job Object.

  @UPDATE-001 @mvp
  Scenario: AC-UPDATE-001 Trusted updater authority
    Given renderer input attempts an arbitrary update URL or signature is invalid
    When update verification runs
    Then installation is refused and valid local core remains usable
    And failure behavior is: Network failure never permits unsigned installation.

  @UPDATE-002 @mvp
  Scenario: AC-UPDATE-002 Safe installation timing
    Given a verified candidate is available during a match
    When installation is requested
    Then it is deferred/staged without interrupting active gameplay
    And failure behavior is: An update prompt cannot force focus or local-core lock.

  @UPDATE-003 @mvp
  Scenario: AC-UPDATE-003 Promote identical signed bytes
    Given a candidate is ready for stable promotion
    When release preparation runs
    Then hash and signature match the approved candidate and no rebuild/resign occurs
    And failure behavior is: Tagging/normal commit alone does not publish; failed candidate cannot mutate stable.

  @UPDATE-004 @mvp
  Scenario: AC-UPDATE-004 Verified recovery route
    Given a failed update needs recovery
    When the documented rollback route is tested
    Then a known approved compatible artifact or new higher emergency version restores operation
    And failure behavior is: Do not assume a manifest downgrade will be accepted.

  @UPDATE-005 @mvp
  Scenario: AC-UPDATE-005 Kohbor news from one fixed public file
    Given a scripted transport returning a valid feed, a network failure then success, HTTP errors, an invalid and an oversized body, an image with a wrong hash, and news switched off
    When the host starts, retries and the renderer reads the news view
    Then only the fixed feed path and same-repository image paths are requested, at most two attempts per start; a valid feed is cached and shown; failures keep the cache as offline with its fetch time or show unavailable; an invalid file never replaces the cache; the tampered image is not served; with news off nothing is requested or shown; links resolve only by post id and index; and no test touches the network
    And failure behavior is: A network error, HTTP error, oversized or invalid file keeps the cached feed, shown as offline with its fetch time, or shows unavailable when nothing is cached. A missing or tampered image is left out. With news off nothing is fetched and no post is shown.

  @UPDATE-006 @mvp
  Scenario: AC-UPDATE-006 Per-build game data from one fixed public origin
    Given a scripted transport that returns a valid signed manifest and tables, a network failure then success, HTTP errors, an oversized body, a wrong hash, a bad signature, a lower sequence number, a manifest for another build, and the switch off
    When the host starts, retries and the renderer reads the enemy-timer table state
    Then only the fixed origin and the paths for the installed build are requested, at most two attempts per start; a valid manifest and tables are cached and used; every failure keeps the previous valid table and reports its label; a table that fails any check is never used; with the switch off nothing is requested; the request carries only the build number; and no test touches the network
    And failure behavior is: A network error, HTTP error, oversized or invalid file, a signature or hash mismatch, a manifest whose sequence is lower than the cached one, or a manifest for another build never replaces a valid cached table; the host falls back in the order of UI-007 and the table is labelled as delivered, cached, bundled or estimated. A missing value stays unknown. With the switch off, nothing is requested and the bundled path of UI-007 applies. Logs carry outcome codes only, never a URL, build-specific path or file content.

  @UPDATE-007 @extension
  Scenario: AC-UPDATE-007 Game Data text and images for the dataset build
    Given a scripted transport that returns a valid signed manifest and files; a set already complete in the installer; a set complete in the cache; a network failure then success; HTTP errors; a missing manifest; an oversized text file, image and total; a wrong hash; a bad signature; a manifest for another build; a text file for another build; a file that is not a PNG; a start during a draft, a pre-game and a match; and the switch off
    When the host starts, retries and the renderer opens the Game Data page
    Then with a complete set in the installer or in the cache nothing is requested; otherwise only the fixed origin and the paths for the dataset build are requested, at most two attempts per start, and the same files are requested whatever page or unit is opened; nothing is requested during a draft, a pre-game or a match and the request runs after the match ends; verified files are stored and shown; every failure keeps the files verified earlier and shows its reason; a file that fails any check is never shown; with the switch off nothing is requested and earlier files stay in use; the request carries only the dataset build number and manifest file names; and no test touches the network
    And failure behavior is: A network error, an HTTP error, a missing manifest, an oversized file, a wrong hash, a bad signature, a manifest for another build, a text file that fails its check or an image that is not a PNG never replaces or removes a file verified earlier, and a file that fails a check is never used. The Game Data page then keeps what it has: a name without text is made from the unit id and a unit without an image shows the placeholder, each with its reason. The page states the outcome with a reason code and offers a retry. Logs carry outcome codes, counts and byte totals only, never a URL, a file name or file content.

  @PREMIUM-001 @deferred
  Scenario: AC-PREMIUM-001 Native trusted capability authority
    Given a renderer or local fixture claims an entitlement without valid server authority
    When capability admission runs
    Then the capability stays off, the free state remains active and protected-set items are unaffected
    And failure behavior is: Production issuing, key, RLS and device design is deferred (DEC-MON-ENTITLEMENT-AUTHORITY).

  @PREMIUM-002 @deferred
  Scenario: AC-PREMIUM-002 Quiet loss and regain
    Given a paid detail is open and the subscription or balance is lost during a match
    When authority is lost and later regained
    Then the match keeps the entitlement held at its start; afterwards the detail and late responses clear quietly, map and feed remain, and regain does not reopen the selection
    And failure behavior is: Offline, a server-produced capability shows an honest unavailable state; a permanent entitlement with a verified receipt retains access.

  @PREMIUM-003 @deferred
  Scenario: AC-PREMIUM-003 No paid-tier data or safety expansion
    Given a base user with a zero balance is in a valid match and a paid user lacks peer consent
    When features evaluate access
    Then alerts, GSI intake, overlay and installed packs work, and the paid user cannot access unconsented or unavailable fields
    And failure behavior is: A paid tier or a balance is not evidence of game data availability; a zero balance never blocks the protected set.

  @PREMIUM-004 @deferred
  Scenario: AC-PREMIUM-004 Separate entitlement kinds
    Given a player owns a pack, has a lapsed subscription and a zero balance
    When entitlements are evaluated
    Then the pack plays and re-downloads under its own receipt, Analytics and agent show unavailable, and no balance or receipt changes
    And failure behavior is: An ended subscription or an empty balance leaves installed and owned packs playable and re-downloadable.

  @PREMIUM-005 @deferred
  Scenario: AC-PREMIUM-005 Credit spend is explicit and bounded
    Given a balance below the cost of an action
    When the player starts the action
    Then the cost is shown, the action does not start, no reservation is left and the protected set is unaffected
    And failure behavior is: An insufficient balance yields an honest unavailable state, never a weaker answer presented as the full one.

  @QUALITY-001 @mvp
  Scenario: AC-QUALITY-001 Acoustic warning latency
    Given an instrumented scenario records acquisition-due or GSI-arrival T0 and loopback audible T3
    When latency acceptance is evaluated
    Then T3−T0 includes scheduling/acquisition/inference waits and meets both limits
    And failure behavior is: Do not move T0 after frame-ready or replace hard maximum with p99.

  @QUALITY-002 @mvp
  Scenario: AC-QUALITY-002 Whole-app CPU and memory (ceilings suspended as gates)
    Given host, WebView, sidecars and active external model processes are measured
    When warmup and idle/live/voice-alert profiles run
    Then all included process samples satisfy the fixed CPU limit with raw receipts; app-group full Working Set and, when the GPU is used, VRAM are measured per process and reported with raw receipts for the idle, live and voice-alert profiles, as the baseline from which the owner sets a limit; while DEC-RESOURCE-BUDGET-DEFER-20261130 is in force the CPU limit is recorded, not gated, and no result is reported as PASS against it
    And failure behavior is: No excluding model/shared pages or substituting private/PSS/forced trim. A RAM or VRAM value that was not measured is unknown, never zero or within budget. No RAM or VRAM limit is applied or claimed until the owner sets one. While DEC-RESOURCE-BUDGET-DEFER-20261130 is in force, a resource measurement is never reported as PASS against a suspended ceiling.

  @QUALITY-003 @mvp
  Scenario: AC-QUALITY-003 FPS preservation
    Given paired runs use identical validated conditions
    When FPS impact is calculated per pair
    Then every pair passes and evidence includes active recording where applicable
    And failure behavior is: A pooled average cannot hide a failing pair.

  @QUALITY-004 @mvp
  Scenario: AC-QUALITY-004 Vision quality per class
    Given at least 50 episodes/class in at least 5 held-out matches and 20 whole held-out matches exist
    When independent quality evaluation runs
    Then per-class results, 95% confidence intervals and disagreement are reported
    And failure behavior is: No train/holdout leakage or pooled substitution.

  @QUALITY-005 @mvp
  Scenario: AC-QUALITY-005 Warning quality
    Given independently labeled threat episodes are fixed before tuning
    When each sensitivity profile is evaluated after dedup
    Then results meet each threshold with attribution/evidence
    And failure behavior is: Death alone is not ground truth and no coverage cannot be safe.

  @QUALITY-006 @mvp
  Scenario: AC-QUALITY-006 Voice quality and speed
    Given at least 100 held-out utterances per language cover quiet/game-audio and separate speakers/sessions
    When local STT/answer is evaluated
    Then English WER ≤15%, Thai CER ≤20%, intent/critical-slot accuracy ≥90% and latency/completion pass
    And failure behavior is: Count failures/timeouts/rejects; synthetic scorer tests do not certify a model.

  @QUALITY-007 @mvp
  Scenario: AC-QUALITY-007 Preemption under overlap
    Given each voice lifecycle stage overlaps critical admission
    When priority/cancellation trials execute
    Then every trial preempts obsolete output and meets the alert deadline
    And failure behavior is: Report failed/cancelled trials without pruning the denominator.

  @QUALITY-008 @mvp
  Scenario: AC-QUALITY-008 Evidence-gated certification
    Given a required cell lacks device or acoustic evidence
    When release readiness is assessed
    Then the cell is SKIP/INDETERMINATE and the mandatory gate remains unsatisfied
    And failure behavior is: A unit test, browser screenshot or commit does not substitute for the missing evidence.

  @UI-012 @extension
  Scenario: AC-UI-012 In-memory deck draft strip
    Given an owner-played Dota draft at 1920×1080 and 100% scale with an admitted session
    When the Live page is shown during HERO_SELECTION, STRATEGY_TIME or TEAM_SHOWCASE, including unsupported geometry, capture/identification failure and match/session/app clear boundaries
    Then all ten top-bar slots show the correctly identified hero name or unknown with a reason; unsupported conditions expose their actual reason; the strip remains in-memory and control-window only with no overlay/log/disk/network sink, and data clears at match end, session change and app exit. Accuracy evidence remains NOT_RUN until an owner-played draft is observed
    And failure behavior is: At unsupported resolution or scale, failed capture, or insufficient identification confidence, show unavailable/unknown with the actual reason; never guess a hero or retain values from another match/session.

  @UI-013 @extension
  Scenario: AC-UI-013 Show-app hotkey
    Given the hotkey enabled, Dota in borderless fullscreen or windowed mode, and the control window hidden to the tray, minimized or behind Dota
    When the player presses the hotkey, presses it again, remaps it to a free key, remaps it to a key another program holds or to a reserved key, and disables it
    Then the first press brings the control window to the foreground and the second hides it with Dota foreground again; no synthesized input is sent and overlay or orb activation_detected stays zero; a free key replaces the old one, a held or reserved key leaves the prior binding working with a visible error, and disabling releases the key; Settings discloses the exclusive-fullscreen limit
    And failure behavior is: If registration fails, keep the prior working binding (or none), show the error with its reason, and never silently choose another key. Reject baseline and Windows-reserved keys. Warn when an Alt-only key may take a Dota binding. Do not show the overlay, HUD or orb as a side effect; they keep their own visibility and focus rules.

  @UI-020 @mvp
  Scenario: AC-UI-020 Overview player dashboard and news
    Given an empty history and a history of about 25 matches with counted, unknown-type and no-result matches, heroes with fewer and more than 3 counted games, matches on both sides of the local month start, and news views that are loading, current, offline with cache, unavailable, empty and switched off and OpenDota host replies for loading, merged, empty, private profile, 404, rate limit and offline cache
    When the Overview page renders in Thai and English and the user changes the news filter and expands the news list
    Then every section is laid out in both cases; with no data the tiles read 0.0% and 0 matches with the all-modes label, the donut is an empty ring with 0, the 20 slots and the trend frame are empty, the table shows five faint empty rows and both best-hero panels show three labelled, desaturated placeholders with zero stats; with data the rates use counted matches with their base count, the donut splits wins, losses and no result, the trend line appears only from 10 counted matches, each panel ranks by win rate from 3 counted games and falls back to most played, the month panel uses only matches from the local month start, and remaining slots are placeholders; the news column shows the pinned post first and the filtered, expandable list or the matching state; the OpenDota card and Settings disclose the account ID, recipient, IP/time exposure and revoke effects before opt-in, default off; the private-profile state shows 'Expose Public Match Data' and retry; empty, 404, rate-limited, budget-limited, offline and unavailable states are explicit, with cached data and fetch time on rate/offline; and each real match row shows Kohbor or OpenDota as its source; and no GSI or readiness chip appears on the Overview while other pages keep them
    And failure behavior is: With no counted matches the rates read 0.0% over a base of 0 matches with the all-modes label, the donut is an empty grey ring with 0 in its centre, all 20 result slots are empty outlines, the trend frame shows a faint "needs at least 10 matches" note, and the table keeps its header with faint empty rows up to five; loading, unavailable and empty histories add a one-line note instead of collapsing a section. Empty best-hero slots hold a fixed set of three placeholder heroes (Pudge, Juggernaut, Crystal Maiden) with every stat at 0, 0–0, 0.0% and 0.0 K/D/A, shown desaturated with a "Placeholder" chip and the tooltip "No data yet — showing a placeholder slot"; a placeholder never repeats a real hero and never counts toward any number. A real value that is unknown shows an em dash, and a match with no result is never counted or shown as a loss. The news column shows loading, offline with the cached fetch time, unavailable, empty or switched-off states; a news failure never blanks the statistics column. OpenDota is not contacted while consent is off. Private-profile, empty, 404, rate-limited, budget-exhausted, offline and unavailable outcomes remain distinct; rate/offline outcomes preserve cached rows and their fetch time, and revocation prevents late cache writes.

  @UI-021 @mvp
  Scenario: AC-UI-021 Analytics replay workspace (Playback tab) and match library
    Given the 1366×768, 1440×900, 1920×1080, 2560×1440 and 1920×1080-at-125-percent window models, known and unknown replay bundle fields, known and unknown replay bundle fields, complete same-match chat.json turns, hostile and safe Markdown, valid and invalid kohbor-chart fences, and the 1440×900 and 1920×1080 viewport models, lane score and expectation fixtures with missing values, empty and reviewed expert tables, calibration sets below and above the 30-lane threshold, blind-review stages, and conflicting result sources, an empty or corrupt local lane store, more than 1,500 lane rows, and clear-history fixtures; and a replay library with up to 200 dated and undated rows, linked local-history rows, bundle identities that match or do not match the locally known account, and unknown result/hero values.
    When the user resizes and collapses panes, resets a size class, changes hero-card checkboxes, selects text, asks about a quote, seeks when a timestamp exists, saves a note and opens status overflow; the user opens Analytics, selects a replay and hero, reads the transcript, receives streamed Markdown, follows time/evidence/document links, filters rows, collapses a panel and opens detailed Replay tools, compares the raw result with the trial reading, runs calibration and completes a coach review, captures lane rows, restarts, and clears Analytics history
    Then on the Playback tab both viewports use measured page-width pane geometry without overlap or page-level scrolling; the map sides match the five target models; the top bar keeps labels whole or moves controls into More; pane dimensions clamp and persist by size class with reset; compact non-selected cards contract while the selected hero retains every setting-visible row; cards stay at or above 85 percent before the roster fallback; hidden card fields reflow without gaps from a default-all-on shared setting; status overflow retains every crowd-control entry and reports hidden effects; missing permanent, aura and stack fields display the approved note without inferred Duel or tower buffs; selected text creates a source/time quote chip in the composer without changing tabs and saves one note per selection; every chat turn renders through the safe streaming renderer; document links open in the left panel; only time and evidence links seek; charts render only after validation; unknown values remain em dashes; and no context chips are shown; raw lane results remain unchanged; unknown expectations render "ยังไม่มีค่าคาดหมาย"; personal averages stay separate; all added readings keep the trial label; crowded strips fall back to lane cards; Turbo and unsupported shapes remain unknown; source conflicts show unknown and warn; calibration refuses fewer than 30 lanes and never changes shipped constants; and blind review cannot skip a stage; the local store keeps the newest 1,500 three-lane rows without person or match identifiers; writes are atomic; corrupt data remains unavailable; and clear-history deletes the lane store and calibration report; Coach Review is located in Lab or Developer mode. Personal average is visible only in the UI and absent from every AI request. Per-match chat, notes and reports can be deleted without a replay. Lane bundle dedup uses the separate keyed-token file and clear-history removes it; the legacy lane store is cleared once. [DEC-UX-REVIEW-20261125]. The Analytics match list has newest-first Thai day headings, date chips for all/today/7 days/30 days and a one-day picker, win/loss/all filters, and a filtered match count. Its bounded list scrolls independently with 200 rows, and rows expose time, own hero portrait/name, result, duration, replay state and open/parse/re-parse/remove actions beside one “เพิ่มไฟล์ .dem” button. The Replay/JSON report sub-tab and dropdown are absent. Unlinked identity is derived only from bundle player IDs plus the locally known own account ID; otherwise hero/result show “— ไม่ทราบ”.
    And failure behavior is: Invalid or evicted bundles show an explicit unavailable or replay-removed state. Missing result, own hero, lineup, duration, score, size, card or chart values remain unknown and render “—”. If saved chat history cannot be read, show an unavailable state rather than inventing or replacing the transcript. Raw HTML and model-controlled SVG attributes are inert; unsafe schemes and invalid document IDs cannot navigate; only approved #t= and #ev= links seek. An invalid or over-limit kohbor-chart block is shown as a code block with a validation reason. A missing reviewed expectation stays null and shows "ยังไม่มีค่าคาดหมาย" with the raw result. Unknown boundaries, unsupported shapes and missing required score components stay null with a reason. Calibration does not write the constants table, and no reading loses its trial label before R1, R2 and R3 pass. Conflicting match result sources show unknown and emit one warning. Corrupt lane history is unavailable and logged; a failed atomic write preserves the previous file. The lane store never exceeds 1,500 rows and contains no person or match identifiers. A failed clear reports the deletion failure. Personal-average values never enter AI request projection, digest, transcript or provider payload. Per-match chat, notes and reports remain independently deletable when replay files or bundles are absent. Clear-history removes the dedup token file and the current lane store according to the one-time migration. Pane values remain clamped by the measured window class, and reset changes only that class. When status data is absent, render the approved information note rather than estimating permanent, aura, Duel-win or tower effects. A hidden card field is removed from layout rather than replaced by an empty placeholder. A selected quote without a known timestamp remains quotable and can be saved as one note, but offers no seek action.

  @UI-022 @extension
  Scenario: AC-UI-022 Consented replay assistant with user-selected provider
    Given fake transport and stream fixtures, provider and endpoint validation cases, AI/key/consent combinations, same-match transcript history, saved-note/report fixtures, a consent-version change, tool fallback and explicit report-generation fixtures; tests make no network calls, lane score, expected-versus-actual readings and source provenance in the selected-match digest
    When the user selects a provider and model, reviews and grants consent, enables AI, submits or cancels a question, changes provider after the transfer warning, opens a document, requests an AI report and explicitly saves an answer as a note
    Then only explicit submit with current-provider/current-origin consent, the required key and AI enabled reaches the provider; the exact always-sent content is disclosed and matches the request; prior same-match turns are resent; details are read with local tools and open-document text is not inlined; no forbidden identity field is sent; no redirect is followed; a consent-text update is shown once again; report generation requires a user click, uses the chat model and discloses cost; invalid tools write nothing; and closed gates make zero transport calls; the exact new lane fields and their source are disclosed before consent, match result unknown stays unknown in assistant rules, and the changed consent text is versioned;  In Developer mode only, the user can reveal untested providers without marking them verified. In ordinary mode, AI is labelled unavailable in this release and the chat remains collapsed. AI request assertions prove the personal average is absent from digest, projection and transport. [DEC-UX-REVIEW-20261125].
    And failure behavior is: Missing provider, model, key, current-origin consent or AI enablement fails closed without transport. An active draft, pregame or live phase blocks sending with a clear message. Invalid or changed endpoints fail closed; changing a user endpoint deletes that provider key and consent. API key, permission, billing or quota, bad request, not-found, rate limit, overload, refusal, truncation, local-program-unavailable and network/TLS errors stay distinct and never include a key. A redirect is an error and is never followed. Unknown usage remains unknown; tool failures fall back to the user-pressed save-as-note action without writing automatically. Invalid tool input writes nothing. Consent revocation invalidates active work. An open document is not inlined, and no forbidden identity, raw match ID or file path is sent. Do not expose the untested-provider toggle outside Developer mode. In ordinary mode do not present AI as open for use; keep its chat collapsed. Never include personal average in a request, digest or provider payload.

  @UI-023 @mvp
  Scenario: AC-UI-023 Analytics match summary content (match-page tabs)
    Given digest fixtures with complete data, each field missing in turn (outcome, duration, mode, patch, net worth with and without gold earned, items, draft, advantage series, building positions, lane outcome), a roster with fewer than five heroes per team, and map calibration present and absent; and one real replay of a match the owner played; and own-hero death samples with enemy, allied, tower, creep, neutral, deny, suicide and unknown killers; tied and zero event counts; absent, partial, malformed and complete per-victim kill-gold, per-killer gold-loss and neutral-camp aggregates; plus post-game replay states that are missing, unparsed, hash-unlinked or ready and hash-linked.
    When the user opens the Overview, Scoreboard, Graphs, Log and Focus tabs and selects chart minutes, kill markers, buildings, teamfights and objectives
    Then present values match the digest exactly; every missing value shows the unknown mark with its reason and nothing is inferred; team totals appear only for complete rosters; the building view falls back to a list with its reason; each selection seeks the replay to the stated time; and no network request is made. The “คู่ปรับ” section shows all five headline stats and per-enemy kill/death/gold rows for the own hero; stats 1 and 3 use deaths, killer and victim team, other deaths remain under “อื่น ๆ”, ties retain every leader, and zero events say “ไม่มี”. Stats 2, 4 and 5 show — with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่” until complete engine data is present; unknown values are never estimated or shown as zero. The per-hero net-worth and level lines and the heroes-killed matrix show only values present in the digest, keep the unknown mark with its reason for missing samples, and never estimate a hero's value from its team. The per-hero experience line and the death-loss figure appear only from digest values, keep the unknown mark with its reason for missing samples or any death without a gold-lost value, and are never estimated. Damage lines, damage received and the support-contribution counts come only from digest values or recorded purchases, show the unknown mark with its reason when absent, and are never estimated.
    And failure behavior is: Every value absent from the digest renders “—” or “— ไม่ทราบ” with the digest's reason where one exists, never zero or an estimate. Team totals render only when all five heroes have the value. Unknown items differ from an empty item list. A building whose state is unknown is counted as unknown, not standing. Without map calibration or positions the building map is replaced by a list with the stated reason. A missing draft, series or outcome shows an unknown state; the tab never infers a winner. The “คู่ปรับ” section never attributes non-enemy deaths to a hero. Tied leaders all remain visible and zero event counts say “ไม่มี”. Stats 2, 4 and 5 without complete engine values render — with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่”; missing, incomplete or malformed values never become an estimate or zero. The post-game summary shows this section only when the just-finished match has a parsed, hash-linked replay. (“no network request” here means rendering from the local bundle; the entitlement gate of UX-SPEC “Analytics entitlement mapping” is separate.)

  @UI-024 @extension
  Scenario: AC-UI-024 Analytics replay jungle section
    Given a 3.3 replay with camp-attached and unattached neutral gold, and a 3.2 replay
    When the user opens the matching own replay and its jungle section
    Then the open 3.3 replay shows the user's observed gold per camp and the own hero's camp order; the 3.2 replay shows no observed gold and no own route, with a reason; nothing overflows at 1366×768 and 1920×1080; no network request is made
    And failure behavior is: For schema 3.3 or later and a ready, hash-linked own replay, the jungle section shows observed gold per camp and the own hero camp order. Bundles below schema 3.3 show no observed gold or own route, with a reason. The section makes no network request. (“no network request” here means rendering from the local bundle; the entitlement gate of UX-SPEC “Analytics entitlement mapping” is separate.)

  @UI-025 @extension
  Scenario: AC-UI-025 ข้อมูลเกม (Game Data) module
    Given a dataset fixture with sourced, conflicting and missing values; no install; an installed-game fixture with a build the dataset does not describe; an ability with a missing token, a missing Thai string and markup; portraits present and missing; and 1366×768 and 1920×1080
    When the user selects ข้อมูลเกม from the left rail
    Then the module opens from the rail in every case; values match the dataset fixture and the rules file exactly, each with its source and build; missing values show "—" with a reason and conflicting values show "ต้องตรวจ"; without an install every value from the dataset still displays and no install warning appears; the build-mismatch warning appears as stated; substitution, fallback and markup handling are as stated; the module itself makes no network request, and the only request for its names, descriptions and portraits is the host's request under UPDATE-007; and nothing overflows.
    And failure behavior is: A value the dataset does not provide shows "—" with its reason; disagreeing sources show "ต้องตรวจ" with both sources. When an installed build is detected that the dataset does not describe, every page shows the stated warning while values still display. A missing install changes nothing.

  @UI-026 @extension
  Scenario: AC-UI-026 Lane sub-module
    Given times of 0:00, 2:00, 2:30, 5:00, 7:30, 15:00, 30:00, 32:30, 35:00, 45:00 and 60:00
    When the user selects each listed time in the Lane sub-module
    Then the composition, gold and XP match the rules exactly, and the labels and "ต้องตรวจ" marks are visible
    And failure behavior is: Values whose sources disagree carry "ต้องตรวจ" with both sources. A denied creep gives the enemy no gold, and the flagbearer bonus is lost.

  @UI-027 @mvp
  Scenario: AC-UI-027 Last-seen enemy marks on the Live minimap
    Given recorded fifteen-block GSI payloads and synthetic fixtures covering visibility changes, illusions, team-value noise, dead and unknown life states, stale and backward clocks, and the setting toggle
    When the tracker and the Live minimap process them
    Then no mark is drawn for a visible hero; ages count game seconds; marks fade at 15 s and 30 s and vanish at 60 s; dead enemies lose their mark and unknown life keeps it; illusions give a dashed mark; a stale or backward clock hides all marks; the legend is present with text at least 12 px and no scroll or clipping from 1280x720 to 1920x1080 in both layouts; no position reaches disk, logs or network; and on Windows the transform error of the own hero against its captured icon is reported (median and max pixels over at least 20 points) against a gate fixed before measuring
    And failure behavior is: A visible enemy, an enemy read dead by the top bar (VISION-005), a mark older than 60 s, an unknown own team, a phase other than GAME_IN_PROGRESS, a point outside the calibrated map image, or the setting turned off yields no mark; turning the setting off clears all marks within one cycle. A stale or backward game clock hides every mark until a fresh clock arrives; a past position is never shown as current. Unknown top-bar life state keeps the mark.

  @UI-028 @mvp
  Scenario: AC-UI-028 Analytics sections, scope and source frame
    Given zero, one and many local matches; matches on one patch and on mixed or unknown patches; bundles that are not parsed, parsing, failed and ready; and the cross-match map open with a selection of matches
    When the user opens Analytics, switches sections, opens the cross-match map, filters by hero or patch, and chooses a match from the list and from the map
    Then the five sections appear in the stated order with the privacy badge; sections and sub-views that are not built are disabled with the stated words and open nothing; Analytics opens on Matches; every aggregate view shows a scope chip with the matches, patch, hero filter and the count left out; mixed patches are refused with their names; every visual shows its source; each empty or parse state shows its reason and one action; the cross-match map leaves the per-match page reachable, choosing a match opens that match, and going back returns to the map with its scope unchanged; and no network request is made; and, once the online service is released, a locked view makes no network request and no entitlement refresh happens in a render path
    And failure behavior is: A section or sub-view that is not built is disabled, never empty. A filter that leaves no match shows the scope chip with zero matches and the reason. Mixed or unknown patches are refused by naming the patches they found. A visual that cannot name its source is not shown. Unknown values stay unknown and render “—”. A match with local history but no replay shows the views that need only history and marks the rest as needing the replay.

  @UI-029 @mvp
  Scenario: AC-UI-029 Analytics match page: ten tabs and shared controls
    Given a ready replay bundle of schema 3.2 and one of schema 3.3; a match with history but no replay; a list with a first, a middle and a last match; and a text field, the assistant composer and a note editor holding focus
    When the user opens a match, changes tab with the mouse and the keys, scrubs, plays, selects a perspective and heroes, hovers rows, chooses an event, opens it in Playback, collapses both side panels and switches to the previous and next match
    Then the header band and the ten tabs appear in the stated order and all ten open; a tab that cannot open is disabled with the stated words; changing tab keeps the scrubbed time, perspective and hero selection; every table, graph and map follows the scrubber; choosing an event moves the scrubber and Open in Playback seeks five seconds earlier; the side panels collapse on every tab; digit, M and T keys change tab, layers and table view only when focus is outside a text field, and a disabled tab does nothing; Alt+Left and Alt+Right switch match and keep the tab, and in the packaged build they are not taken as browser back and forward; `[` and `]` still change playback speed; absent fields show the stated words and never zero; and no network request is made
    And failure behavior is: A disabled tab never opens an empty page. A tab whose data is absent for this replay shows its reason with one action instead of a blank page. A match with local history but no replay shows the tabs that need only history and marks the rest as needing the replay. A digit, M or T typed into a text field is text. When no previous or next match exists the key does nothing. Unknown values stay unknown and never become zero. (“no network request” here means rendering from the local bundle; the entitlement gate of UX-SPEC “Analytics entitlement mapping” is separate.)

  @UI-030 @mvp
  Scenario: AC-UI-030 Analytics match page: Overview tab
    Given digest fixtures with complete data and with each of draft, outcome, experience, net worth, own hero, positions and map calibration missing in turn; and replays of schema 3.2 and 3.3
    When the user opens the Overview tab and selects chart minutes and events
    Then present values match the digest exactly; a lead is drawn only for minutes where all ten heroes have the value; a missing draft shows its recorded reason; the own map appears only with positions and calibration and otherwise shows its reason; each selection moves the scrubber; and nothing is inferred
    And failure behavior is: Every value absent from the digest renders “—” or “— ไม่ทราบ” with the digest's reason, never zero or an estimate. A missing draft, outcome or own hero shows an unknown state; the tab never infers a winner or the own hero. Without a map calibration or positions the own map is replaced by its reason.

  @UI-031 @mvp
  Scenario: AC-UI-031 Analytics match page: Scoreboard tab
    Given replay bundles of schema 3.2, 3.3 and 3.4 with samples at several times; a bundle missing last-hit, item or damage fields in turn; and rosters with fewer than five heroes per team
    When the user opens the Scoreboard tab, scrubs through the match and opens each sub-view
    Then level, net worth, last hits and denies at the scrubbed time equal the bundle samples at that index; final-only figures are labelled final and never extrapolated; missing values show the unknown mark with its reason; team totals appear only for complete rosters; damage received and support purchases follow UI-023; and unbuilt columns are absent rather than empty
    And failure behavior is: A value absent from the replay renders “—” with its reason, never zero. A team total with any missing hero value is unknown. Unknown items differ from an empty item list. A damage-received column without replay-engine schema 3.4 shows the unknown mark with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่”.

  @UI-032 @mvp
  Scenario: AC-UI-032 Analytics match page: Log tab
    Given bundles with deaths carrying hero, creep, tower, neutral, deny and unknown killers; bundles with and without building, Roshan, Tormentor and rune tracks; and a replay without kill-gold values
    When the user opens Log › Events, filters by kind and hero, chooses a row, and opens Log › Kills
    Then the events listed match the recorded deaths, building and rune tracks; filters narrow the list; choosing a row moves the scrubber; the kills table totals per killer and per victim equal the count of recorded deaths; non-hero killers sit under “อื่น ๆ”; and no chat or other players' names appear
    And failure behavior is: An event or kill without the needed field shows the unknown mark with its reason. A killer that is not a hero is grouped, never attributed to a hero. A zero count in the kills table is printed as 0 only when the replay records deaths and otherwise shows “—”. Rows never invent a time.

  @UI-033 @mvp
  Scenario: AC-UI-033 Analytics match page: Graphs tab
    Given digest and bundle fixtures with complete series, a gap minute, a missing hero series and, separately, damage received present and absent
    When the user opens the Graphs tab, switches between graphs, compares heroes and chooses points
    Then one graph shows at a time on the shared axis; gaps stay gaps; hero comparison uses separate panels with no second vertical axis; every graph has a legend and a table view with the same values; choosing a point moves the scrubber; and healing, losses, APM, win probability and performance score are absent
    And failure behavior is: A missing sample, hero or series shows the unknown mark with its reason; a graph whose series is absent for this replay says so instead of drawing an empty chart; nothing is estimated from the team.

  @UI-034 @mvp
  Scenario: AC-UI-034 Analytics match page: Maps tab
    Given bundles with and without position samples, ward tracks, building tracks and map calibration; a time range with no samples; and heroes selected on one team and on both
    When the user opens the Maps tab, switches layers, selects heroes, brushes a time range and changes between two maps and one
    Then each layer shows only data present in the replay for the selected heroes and range; side is distinguishable without colour; wards show no type; a layer without its fields or calibration shows its reason; every layer has a legend and a table view; and Runes, Farm and Fights are absent
    And failure behavior is: Without a map calibration or position samples a layer is replaced by its reason, never an empty map. A ward without a verified type is drawn as a ward without a type. A time range with no samples says so. Unknown stays unknown.

  @UI-035 @mvp
  Scenario: AC-UI-035 Analytics Profile: cross-match Maps
    Given ready replays of one patch, of mixed patches and of an unknown patch; replays without position samples; and a selection of matches
    When the user opens Profile › Maps, selects matches, turns the side flip on, chooses a match from the map and returns
    Then one patch merges and shows its scope chip and source label; mixed or unknown patches are refused with their names; the flip is off by default and labelled approximate when on; leftover replays are counted; choosing a match opens that match page and back restores the map with the same scope; and the per-match page is never hidden by opening the map
    And failure behavior is: Replays of mixed or unknown patches are refused by naming the patches. A selection with no ready replay shows an empty state with its reason. A replay without positions is left out and counted by the scope chip. Unknown calibration shows the reason instead of drawing.

  @UI-036 @mvp
  Scenario: AC-UI-036 Analytics visual modules
    Given module definitions for the six modules of this phase; hand-made inputs that are empty, hold one sample, lack a needed field or hold a time range with no samples; and a module definition missing its legend or table function
    When the build functions run on those inputs and the modules are registered
    Then each build function returns the expected model or a stated reason for every input; a module with an absent field or a too small sample draws nothing and says why; a module missing its legend or table function is refused; and the draw function reads no data
    And failure behavior is: A module with a missing field or too small a sample shows its reason and draws nothing. A module without a legend or a table function is not registered. Unknown stays unknown and is never drawn as zero.

  @UI-037 @mvp
  Scenario: AC-UI-037 Analytics match page: Performance tab
    Given a ready match with the own hero identified, with 0, 2, 3 and 5 earlier ready matches of the same hero; earlier matches of other heroes and of a newer date; earlier matches of a mixed patch; a match whose own hero is unknown; and digests missing one of the compared values in turn
    When the user opens the Performance tab with the digit key 9 or the mouse
    Then with 0 or 2 earlier matches the tab shows the not-enough-matches state with the count and draws no comparison; with 3 or more it shows this match, the mean, the median and the count for each value, equal to the digest values; other heroes and newer matches are not counted; a missing value is left out and counted as unknown, never zero; mixed or unknown patches are refused with their names; an unknown own hero shows its reason; no data of other players appears; and no network request is made
    And failure behavior is: With fewer than 3 earlier same-hero matches, with an unknown own hero or with an unknown patch, the tab says so with the recorded reason and the count, and shows no mean, median or chart. A mixed or unknown patch scope is refused with the patch names as in UI-028. An earlier match without a ready digest is counted as left out with its reason.

  @UI-038 @mvp
  Scenario: AC-UI-038 Analytics match page: Builds tab
    Given a ready replay bundle of schema 3.2 and one of schema 3.3; a hero whose inventory is missing; purchase rows before 0:00 and a neutral item with tier and enchantment; a hero with no purchase row for a held item; ability samples present and absent; and zero, one and three heroes selected in the chips
    When the user opens the Builds tab with the digit key 3 or the mouse, switches between Summary, Timeline and Abilities, scrubs and opens the table view
    Then Summary shows each hero's items at the scrubbed time with the latest purchase time or “—”; Timeline lists every recorded purchase and neutral item in its time band, with pre-horn purchases in their own band; Abilities shows the recorded levels and states that the level-up order is not recorded; a hero without an inventory shows “—” with the reason; the selection follows the hero chips; each view has a legend and a table view with the same rows; no value is zero unless the replay says zero; and no network request is made
    And failure behavior is: A view whose fields are absent shows its reason instead of an empty table. An unknown value is “—”, never zero. No ability order, talent or purchase time is inferred or estimated.

  @UI-039 @mvp
  Scenario: AC-UI-039 Analytics match page: Lanes tab
    Given a ready replay bundle of schema 3.2 and one of schema 3.3; a digest with all three lanes assigned and one with a hero whose lane is unknown; a match shorter than 10:00; a tower still standing and one destroyed before 10:00; samples missing at 5:00 or 10:00 in turn; and no digest
    When the user opens the Lanes tab with the digit key 4 or the mouse, switches between Summary and Positions, chooses each lane and moves the range brush
    Then Summary shows the UI-021 lane cards unchanged and, per lane and side, net worth, last hits, denies and kills and deaths at 5:00 and 10:00 with assists as “—”, the lane totals, the tier-1 tower state and the net-worth lead at 10:00; a hero with an unknown lane is listed with its reason and not placed; Positions draws two maps per chosen lane for the first ten minutes using only seconds the hero was alive and does not follow the range brush; without a digest the tab says lanes are unknown and draws nothing; each block has a legend and a table view with the same rows; no value is zero unless the replay says zero; and no network request is made
    And failure behavior is: Without a digest the tab says the lane of each hero is unknown and draws nothing. A side with no hero assigned to the lane shows that reason. A missing sample is “—”, never zero. A lane outcome that the UI-021 rule cannot decide stays unknown.

  @UI-040 @mvp
  Scenario: AC-UI-040 Analytics match page: Focus tab
    Given a ready replay of schema 3.2 and one of schema 3.3; a match shorter than 25:00; a hero with no deaths and one with several; bundles missing in turn the inventory, the purchase rows, the ability samples, the position samples, the map calibration and gold lost; a digest written before the per-minute series extension; a match whose own hero is unknown; and zero, one and three heroes selected in the chips
    When the user opens the Focus tab with the digit key 8 or the mouse, changes the selected hero, scrubs, brushes a range and chooses a death
    Then the tab shows the single selected hero, else the own hero, else asks for a pick; the build, recap, deaths and map blocks show values equal to the bundle and digest values; a phase the match did not reach is absent; each missing field shows its stated reason while the other blocks render; choosing a death moves the scrubber and Open in Playback seeks five seconds earlier; the map follows the range brush; the “คู่ปรับ” section, the hero comparison and the own-hero jungle section appear here and not in Playback; every block offers its table view; no other match is read; and no network request is made
    And failure behavior is: A block whose fields this replay version does not carry shows “ไม่มีในรีเพลย์รุ่นนี้ / not in this replay version” with its reason, and the other blocks still render. A missing value is “—”, never zero. A death without a named killer shows the killer as unknown. No phase value is interpolated between samples. A digest written before the per-minute series extension shows “—” with the reason for last hits, denies, kills and deaths. A match with history but no replay marks the tab as needing the replay.

  @UI-041 @mvp
  Scenario: AC-UI-041 Analytics Profile: Matches view
    Given zero, one and many library rows; rows of two patches; a row with an unknown own hero, one with an unknown result, one with an unknown duration and one with no ready digest
    When the user opens Profile › Matches, changes the hero or patch filter, chooses a row and goes back
    Then the list shows the same rows and actions as the Matches section under the scope chip; mixed or unknown patches are refused with their names; unknown values are “—” with their reason; no match is listed twice; choosing a row opens that match and going back keeps the scope; and no network request is made
    And failure behavior is: A row with an unknown own hero, result or duration shows “—” with the reason. The view lists no match twice. With no match the view shows its empty state with one action. A match without a ready digest is counted as left out with its reason.

  @UI-042 @mvp
  Scenario: AC-UI-042 Analytics Profile: Heroes view
    Given zero, one and many ready matches; matches of two patches; a hero with one match and one with several; matches with an unknown own hero, a missing digest, an unknown result, and a digest missing one metric
    When the user opens Profile › Heroes, changes the hero or patch filter, and chooses a hero row and a match
    Then each hero row shows its match count, known wins and losses, unknown-result count and means equal to the digest values exactly; a missing value is “—” and counted as unknown, never zero; unknown-result matches are never inside a win rate; mixed or unknown patches are refused with their names; choosing a hero lists its matches and choosing a match opens it with the scope kept on return; and no network request is made
    And failure behavior is: A value missing in a digest is left out of that mean and counted as unknown, never as zero. A hero with one match shows “1 match” and no spread. A match whose own hero is unknown is counted as left out with that reason. A match without a ready digest is counted as left out with its reason.

  @UI-043 @mvp
  Scenario: AC-UI-043 Analytics Profile: Records view
    Given zero, one and many ready matches; ties in a metric; matches of two patches; a digest missing one metric; a match with an unknown own hero and one with no ready digest
    When the user opens Profile › Records, changes the hero or patch filter, chooses a record link and goes back
    Then each metric shows its best and worst value equal to the digest values with hero, date and the number of matches compared; ties show the newest match and the tie count; a missing value is “—” and counted as unknown, never zero; mixed or unknown patches are refused with their names; choosing a link opens that match and going back keeps the scope; and no network request is made
    And failure behavior is: With no ready digest the view says so and shows no record. A metric missing from a digest is left out of that metric and counted as unknown, never as zero. A match counts only when the owner's own hero is known. A match without a ready digest is counted as left out with its reason.

  @UI-044 @mvp
  Scenario: AC-UI-044 Analytics Profile: Activity view
    Given zero, one and many library rows; several matches on one day; matches before and after local midnight; a row with no date; rows of two patches
    When the user opens Profile › Activity, changes the patch filter, chooses a day and a match and goes back
    Then each cell shows its count; the totals of matches and days and the left-out count are correct; a match without a date is never placed on a day; the time zone is stated; choosing a day lists its matches and choosing a match opens it with the scope kept on return; mixed or unknown patches are refused with their names; and no network request is made
    And failure behavior is: A match without a date is counted as left out and never placed on a day. With no match the view shows its empty state with one action. A match without a ready digest is counted as left out with its reason.

  @UI-046 @mvp
  Scenario: AC-UI-046 Analytics Profile: Overview view
    Given zero, one and many ready library rows; rows of two patches; a row with an unknown own hero, an unknown result and no date; a tie between heroes for the third place; fewer than three heroes; fewer than ten matches
    When the user opens Profile › Overview, changes the patch and hero filters, chooses a favourite hero and a recent match, and goes back
    Then the totals, wins, losses and unknown results are correct and the win rate counts known results only; the favourite heroes are the three with most matches with ties to the newest match; the recent form lists the ten newest dated matches newest first with the count behind it; a match without a date or hero is left out of that block and counted; choosing a hero sets the hero filter and choosing a match opens it with the scope kept on return; the patches inside the scope are named; no map is drawn and a link opens Profile › Maps; and no network request is made
    And failure behavior is: Fewer than three heroes shows those that exist; fewer than ten matches shows them all with their count. A match without a date is left out of the recent form and counted; a match with an unknown own hero is left out of the favourite heroes and counted but stays in the totals. With no match the view shows its empty state with one action.

  @UI-047 @mvp
  Scenario: AC-UI-047 Analytics Profile: Trends view
    Given zero, one, four, five and many ready matches of one patch; matches of two patches; a digest missing one metric; a match without a date; two matches on the same date
    When the user opens Profile › Trends, picks each of the six metrics, changes the hero filter, chooses a point and goes back
    Then every point equals the digest value exactly; the moving average appears from the fifth match on and equals the mean of the five values behind it; fewer than five matches shows the points and the reason for the missing average; a missing metric or date is left out and counted, never drawn as zero; the number drawn, the number left out and the date range are shown with a table of the same values; mixed or unknown patches are refused with their names; choosing a point opens that match with the scope kept on return; and no network request is made
    And failure behavior is: A match whose digest lacks the chosen metric is left out of that line and counted as unknown, never drawn as zero; a match without a date is left out and counted. Fewer than five matches draws the points with no average and says why; one match draws one point. Matches on the same date keep the order of their library rows and the view says the order within a day is not known. With no match the view shows its empty state with one action.

  @UI-048 @mvp
  Scenario: AC-UI-048 Analytics Profile: Breakdown view
    Given zero, one and many ready matches; rows of two patches; a match with an unknown side, an unknown mode, an unknown duration, no date and an unknown result; matches on both sides of 30 and 45 minutes and of local midnight
    When the user opens Profile › Breakdown, changes the patch and hero filters, chooses a match and goes back
    Then each split's rows plus its unknown row sum to the number of matches in scope; wins, losses and unknown results are correct and a win rate counts known results only; the duration rows use the three edges; the weekday follows the PC's local time zone and the view says so; role and lane are shown as not available with the reason and nothing is computed for them; no row is hidden for having few matches; choosing a match opens it with the scope kept on return; and no network request is made
    And failure behavior is: A match whose side, mode, duration or date is not known is counted in an “unknown” row of that split and never placed in another row; a split with one match shows “1 match”; no row is hidden for having few matches. If the mode or the side cannot be read from the digest, that split shows “not available” with its reason and the other splits stand. With no match the view shows its empty state with one action.

  @UI-045 @extension
  Scenario: AC-UI-045 Passive voice indicator on the edge orb
    Given a supported Windows borderless live or bot match with Dota foreground, the orb enabled, local voice opted in, and a fake voice host that can produce each closed voice state
    When the tester holds, releases, fails and cancels turns, resizes and moves the game window, switches to exclusive fullscreen and away from Dota, disables the orb in Settings, turns reduced motion on, and admits a qualified critical alert during a turn
    Then the ring shows listening, working, speaking, failed and cold states with the shape and motion defined above; no ring pixel intersects PROTECTED_REGIONS; the ring takes no click or focus and the outer 8 px pass clicks through; nothing is shown outside a match, without Dota foreground, in exclusive fullscreen or with the orb disabled; the critical cue meets its acoustic deadline while the indicator locks in the same admission; the ring stays hidden until the alert presentation ends and returns only with the next turn; the thin dim arc appears only in a turn the player started and never when no turn is active; reduced motion shows a static arc; the ring width is the same in every state and does not change with speech level; logs and status carry closed state names only and no speech, text or audio content; unknown voice state shows no ring
    And failure behavior is: Unknown or unavailable voice state shows no ring; it is never shown as ready or listening. If the orb window cannot guarantee click-through or safe placement, the indicator is hidden. If the host cannot tell that Dota is in the foreground, the indicator is hidden. The indicator never opens, closes or reports the microphone by itself (VOICE-001 is unchanged).

  @UI-014 @extension
  Scenario: AC-UI-014 Display-only item popularity
    Given each STATS-004 state, own items present and absent, a repick, and 1920x1080 with and without strategy time
    When the deck and the in-game column render
    Then the deck shows only admitted lists with their footer; the column shows only the start phase in STRATEGY_TIME; the list content does not change with inventory or gold; no element is focusable in game; no win-chance or "recommended build" wording appears; and no input reaches the game
    And failure behavior is: Hide on no admitted own hero, a repick or swap (drop the old lists immediately), an unsupported placement, or any non-live state. Show stale lists only with the stale label. No auto-buy, quick-buy, shop interaction, key or mouse output, or game or config file write.

  @PCARD-001 @mvp
  Scenario: AC-PCARD-001 Live player identity layer on the hero card
    Given the Live page and the UI-016 pinned layout in each of: roster unknown, draft roster identified with colours, own-team lane roles and (fixture only) names, live with the own slot known, live with the own slot unknown, own hero dead and respawning, a stale GSI snapshot, an unknown field, name setting on then off, match end, and a new session; at 1920×1080, 1600×900, 1366×768 and the 1280×720 minimum
    When the roster, the phase, the name setting, the own slot or the freshness of a source changes, or the match ends
    Then all ten cards keep the UX-SPEC 4.0 structure with no added card, row or field and no text below 12 px; each card shows slot and side only when known; the own card alone carries the 'You' chip and only when its team and slot are known; colour appears only when read; a lane role appears only on own-team cards from the fixed vocabulary and never on an enemy card; a name appears only in the control-window deck, only with the setting on, and is unknown with reason not_built while 5c is not built; no name, colour or lane role is found in the overlay, an event, a log, a crash report, a settings, cache or session file, an export or a peer projection (fixture search); turning the setting off, ending the match, changing the session or exiting leaves no name in memory; every value without an admitted source is an em dash or dashed slot and never zero; no ally or enemy stat becomes known through this layer; dead, respawning, unknown and stale states show the same admitted values as UI-002 and UI-017 and nothing invented
    And failure behavior is: A value with no admitted source is an em dash or a dashed slot, never zero and never a guess. Slot and side stay unknown until the roster identifies them; the own slot is derived only from the GSI own team and own hero matched to a uniquely identified slot hero, never from screen position or card order. A lane role is never shown for an enemy slot, never inferred from the hero or its items, and an unsure reading is unknown. A colour that cannot be read is unknown. A name is never inferred from the hero, the colour, the slot or a previous match; low OCR confidence is unknown; with the name setting off, or after match end, session change or app exit, no name remains in memory. After match end the cards keep the 'ค่าสุดท้าย / Final' mark of UI-002 but show names as unknown. A stale source shows the stale state of its home requirement, not a fresh value. If the Live box cannot show the layer without breaking the 12 px floor or the card structure, drop the layer items before changing any existing card field.

  @PCARD-002 @mvp
  Scenario: AC-PCARD-002 Source class and unknown rule on player-card rows
    Given a fixture for each source class (gsi own player, draft_memory hero colour lane role and name, derived own value, replay_digest Stage 2 value, peer ally value, unknown field, stale source, revoked peer consent) on the ten Live cards, and the same fixtures in the mock harness and in a production build
    When the cards render, a source goes stale, or peer consent is revoked
    Then each shown value has exactly one source class from the closed set in its row tooltip and accessible name; own-player GSI values are gsi, ally and enemy values are never gsi, derived values carry the 'ไม่รวมผลชั่วคราว / without temporary effects' caveat, unknown values are em dashes or dashed slots and never zero, and a stale or revoked source becomes unknown with its value cleared; demo_fixture appears only in the harness build, which is visibly marked demo, and never in a production build; no card geometry or text size changes; no test evidence class is rendered as a runtime source class
    And failure behavior is: A value whose source class cannot be determined is unknown, not gsi. A value is never promoted to a stronger class than its home requirement admits (an ally or enemy value is never gsi). A source that turns stale, is revoked, or whose peer consent ends changes the class to unknown at once and clears the value. A missing label never hides or alters the value. If the label does not fit the card, it stays in the tooltip and accessible name and the card geometry does not change.

  @PCARD-003 @mvp
  Scenario: AC-PCARD-003 Player profile card (blocked until owner decision)
    Given a build and the source tree while the decision named in open_decisions is open
    When the build is reviewed for the player profile card of the own player or any other player
    Then no network request kind, lookup, cache, stored or bundled player profile data, portrait or image, rating or score computation, screen, setting or label for a player profile card exists, and no player name or identifier from the match leaves the machine for it; this row's status stays NOT_RUN and blocked and is never marked PASS; when the owner closes the decision this row is replaced by testable requirements with their own acceptance
    And failure behavior is: Do not look up another player by nickname, hero, slot or any identifier, and do not send a name or identifier to a provider, while the decision is open. Do not fill the card from fixture data, from a convenient public API, from a screenshot or from general knowledge. Do not treat a private, missing or unreachable profile as zero or as a refusal to play: it is unknown. Do not compute a rating the app cannot measure. Do not ship or fetch a portrait without a rights decision. Do not treat this row as implemented when only a placeholder screen exists. Unknown is unknown.

  @MEM-007 @mvp
  Scenario: AC-MEM-007 Replay analysis and bounded bundle retention
    Given library fixtures with watched and manual sources, newly detected Available entries, newest-first timestamps, removed-entry tombstones, failed and needs_pack entries, persisted default-on/off/corrupt settings, an active and cleared match barrier, queued and running jobs, and retention count and byte limits
    When the watcher discovers files, auto is toggled off and on, an explicit manual parse is requested, a watched entry is removed, a replay reaches failed or needs_pack, backlog queueing runs, and a bundle is validated or evicted
    Then new watched Available entries queue automatically only when enabled, newest first, through the shared one-worker match-barrier queue; manual picks remain explicit; parsing waits until the barrier clears; off cancels queued automatic work but not a running parse; on queues existing Available watched entries once within retention; removed, failed and needs_pack entries are never auto-queued; ready follows validation; retention never deletes .dem, pins, notes or chat; no network (outside MEM-008), Dota writes, match IDs or paths enter logs;  Interrupt a queued/running automatic parse by process restart and by a match starting: it returns to Available and is queued again once safe. A real failure remains failed and manual. Queue and eviction use match end time; eviction removes the bundle but preserves a lightweight match row. Changing retention shows a removal-count preview and takes effect only after Save. UI uses the approved five parse-state labels and uses "วิเคราะห์" only for analysis/AI. [DEC-UX-REVIEW-20261125].
    And failure behavior is: The existing match barrier must clear before parsing; an unknown phase or unavailable source never authorizes a parse. Turning auto off leaves no queued automatic job and does not cancel an already running parse. Removed watched entries remain suppressed while their source .dem remains; failed and needs_pack entries are not auto-retried. A bundle remains unavailable until validation succeeds. Unknown values show “— ไม่ทราบ”. If pinned bundles alone exceed the cap, preserve them and show the over-cap state. Eviction failure preserves the prior index and files. Bundle removal never deletes .dem, notes or chat. Logs contain no match IDs or replay paths. Interrupted or match-start-stopped automatic work must not be marked as a real parse failure; return it to Available for autoqueue. Real failed jobs remain manual. Unknown ended time does not become an invented ordering timestamp. Evicted entries retain their light row and match end time. Retention changes do not apply until Save and the removal count is shown before applying.

  @MEM-008 @mvp
  Scenario: AC-MEM-008 Opt-in replay fetch via OpenDota
    Given a release build with the switch off, then on, a finished own match with its ID held in memory, and synthetic OpenDota and replay-host transports returning a replay URL, no replay URL then a URL after a request, 404, 429, offline, an oversized body, a bzip2 body, a Zstandard body and a corrupt body
    When the match ends and the barrier clears, the switch is toggled, the same .dem also appears in the watched folder, and the app restarts mid-download
    Then nothing is requested while off; while on, one lookup per match and at most one parse request are sent with only the match ID; the replay is downloaded, accepted only as Zstandard by magic bytes (a bzip2 or unknown body fails and is deleted), decompressed within the cap and queued as an automatic parse; the download is deleted after a successful parse and on every failure; each failure maps to its explicit state without unbounded retries; a watched-folder .dem cancels the fetch; turning off cancels and deletes staged files; logs contain no match ID, URL or path; native evidence is one owner match fetched end to end in a release build.
    And failure behavior is: Off, unknown consent or a corrupt setting means no network request. No match ID in memory (for example after an app restart) means no fetch and the manual guidance stays. Rate-limited, offline, not-found, not-yet-available and expired responses become explicit states with bounded backoff; there are no hidden retries after the app exits and no retry loop beyond the per-match budget. A download over the size cap, a failed decompression, an unknown container or a disk floor breach deletes the staged file and shows failed. A file the engine rejects is a genuine parse failure and is not retried automatically. Turning the switch off cancels lookups and downloads, deletes staged files and leaves an already running parse to finish. A .dem that appears in the watched folder first wins and cancels the fetch.

  @LAB-001 @extension
  Scenario: AC-LAB-001 Opt-in local minimap test recording
    Given Lab consent off and on, synthetic live/fresh/confirmed and ineligible frames, a full bounded queue, and total/per-match cap boundaries
    When the player enables recording and eligible minimap frames arrive through the existing capture path
    Then only eligible minimap crops are written as PNG on the background worker with the specified JSONL and privacy-safe manifest, ineligible frames are ignored, queue overflow is non-blocking and counted, capacity stops the match with a notice, and only the chosen recording is deleted after user confirmation
    And failure behavior is: Frames outside a fresh live confirmed-crop admission are ignored; a full queue drops without waiting and increments the match drop counter; a capacity hit stops recording for that match and reports the reason; deleting one match never removes another; unknown data stays null.

  @LAB-002 @extension
  Scenario: AC-LAB-002 Lab-only scoreboard debug clips
    Given synthetic scoreboard crops, both launch switches unset and set, a full worker queue, rate-limit and total-cap boundaries and a failing write
    When a trigger condition occurs during a sampled session
    Then only with both switches set are the last crops and post frames written as numbered PNGs with a clip.json whose trigger fields equal the path-free saved log line, limits skip without blocking, the cap stops saving without deleting clips, and a failed write leaves no clip folder
    And failure behavior is: With either switch unset nothing is created; a busy worker or full queue skips the clip without waiting and counts it; a cap or write failure stops clips for the session with one warning; an unfinished clip folder is never reported as saved; unknown values are recorded as -1.

  @LAB-003 @extension
  Scenario: AC-LAB-003 Lab-only automatic UI evidence sets
    Given the switch off and on, synthetic monitor topologies (two monitors with the windows split, one shared monitor, several monitors with both windows on one, no Dota window, Kohbor hidden), fake capture sources that succeed, fail, time out and return single-colour frames, an injected clock, small caps, simulated crash points, and valid, stale, invalid and contradicting renderer reports
    When triggers occur
    Then only with the build feature, the Lab gate and the switch all on are sets written, each with exactly the image roles of its topology, every missing image listed with a reason and no file, ids matching the grammar and surviving renaming through the fields and hashes inside the files, spacing, rate and cap limits skipping or stopping without deleting anything, the index verifying up to every simulated crash point, host facts and renderer reports kept separate, no trigger driven by a timer, and the release build not containing the feature
    And failure behavior is: With the build feature, the Lab gate or the saved switch off, nothing is created and nothing runs. An image that cannot be captured, or that is a single colour, is not written and is listed with its reason; the rest of the set is saved, and no empty, black or placeholder file stands in for it. A busy worker, a spacing rule or a limit skips the trigger without waiting and counts it. A write failure or a full disk removes the unfinished set, stops saving for the run and reports it once. A crash never invalidates sets saved earlier. A renderer report that is invalid is rejected; one that is stale or contradicts the host is stored as such and never presented as a host fact. Unknown values are null with the reason, never a default that looks like a measurement.

  @LAB-004 @extension
  Scenario: AC-LAB-004 Lab-only full match recorder
    Given the switch off and on, synthetic game-state payloads that carry a token, account identifiers, player names and chat at several depths, `previously` and `added` blocks and minimap marks of heroes and of other units, a temporary folder, small limits, a full queue, a missing and a changed Dota version file, and a recording that ends without a footer
    When payloads are admitted
    Then only with the build feature, the Lab gate and the switch all on are recordings written, no removed value appears in any file, the `previously` and `added` blocks and the marks that are not heroes are absent and the header names them, the match id is kept, dropped payloads are counted, limits stop without deleting anything, the builds are stated or marked unavailable, and the release build does not contain the feature
    And failure behavior is: With the build feature, the Lab gate or the switch off, nothing is created and nothing runs. Recording never delays the game-state intake: a full queue drops the payload and counts it. A missing footer means the recording ended for an unknown reason. A Dota build that cannot be read is stated as unavailable, and a change between start and end is stated; no remembered or default value is used. A write failure or a limit stops the recording and states why.

  @ONLINE-001 @deferred
  Scenario: AC-ONLINE-001 Kohbor Online opt-in
    Given a signed-in account that has not accepted Kohbor Online
    When the app runs, including a match
    Then nothing is uploaded and online features show the off state; after acceptance, uploads start and the choice can be revoked in as few steps as it was given
    And failure behavior is: Any upload before acceptance, a pre-ticked or bundled acceptance, or treating sign-in or a purchase as consent fails.

  @ONLINE-002 @deferred
  Scenario: AC-ONLINE-002 Facts only
    Given an upload built from a live match with Kohbor Online accepted
    When its content is inspected
    Then it holds only structured facts with age and none of the forbidden kinds
    And failure behavior is: An image, crop, replay file, other person's name or id, or chat text in an upload fails.

  @ONLINE-003 @deferred
  Scenario: AC-ONLINE-003 Revocation
    Given an account with uploads in flight
    When the user revokes Kohbor Online
    Then uploads stop at once, late responses are discarded and the user is asked to keep or delete the stored history
    And failure behavior is: An upload after revocation, a late response applied after revocation, or deleting or keeping history without the user's choice fails.

  @ONLINE-004 @deferred
  Scenario: AC-ONLINE-004 Separate switches
    Given a new account that has accepted Kohbor Online and bought a subscription
    When the three switches are read
    Then all are off, none was turned on by the purchase and the voice-audio switch is not offered
    And failure behavior is: A switch on by default, a switch turned on by sign-in or a purchase, or voice audio uploaded at first release fails.

  @ONLINE-005 @deferred
  Scenario: AC-ONLINE-005 Age band and advertising
    Given an account created in any build
    When stored data and advertising are inspected
    Then only an age band exists, no behavioural advertising appears, and no purchase flow exists before the ages are recorded
    And failure behavior is: A stored birth date, behavioural advertising, or a purchase flow built before the owner records the ages fails.

  @COUNSEL-001 @deferred
  Scenario: AC-COUNSEL-001 Reflex and counsel
    Given a signed-in installation with no network during a match
    When a reflex cue and a counsel request occur
    Then the reflex cue sounds on time and the counsel request shows unavailable with its reason
    And failure behavior is: A reflex cue that waits for the server or an entitlement, or counsel produced offline from stale server data and shown as current, fails.

  @COUNSEL-002 @deferred
  Scenario: AC-COUNSEL-002 Honest counsel unavailability
    Given counsel is requested while the server is unreachable or the quota is used
    When the request runs
    Then an honest unavailable state with its reason is shown and no substitute answer is presented as the full one
    And failure behavior is: A silent downgrade, a stale answer presented as current, or no reason shown fails.

  @COUNSEL-003 @deferred
  Scenario: AC-COUNSEL-003 Live advice access
    Given a free account and a subscriber
    When each requests live advice
    Then the free account is served within its published quota and the subscriber is served without a quota, neither is charged credits
    And failure behavior is: Charging credits for it, gating the free quota on a subscription, or any hidden cap fails.

  @SUB-001 @deferred
  Scenario: AC-SUB-001 Analytics gating
    Given a signed-in account without a subscription
    When it opens Analytics
    Then the last-match summary card within its quota and local replay playback work and the paid views show unavailable, decided by the server
    And failure behavior is: A paid view served to a free account, or a free item withdrawn, fails.

  @AGENT-001 @deferred
  Scenario: AC-AGENT-001 Grounded minimal agent
    Given an agent turn for a signed-in account
    When the prompt and answer are inspected
    Then the prompt holds only structured facts without identifiers and every stated value is grounded in tool results
    And failure behavior is: A prompt carrying a name, id or account identifier, or an answer stating a value absent from its tool results, fails.

  @AGENT-002 @deferred
  Scenario: AC-AGENT-002 Vendor preconditions
    Given a model vendor proposed for use
    When it is considered for the gateway
    Then it is used only if the owner chose it and every term is on record and listed in the privacy notice
    And failure behavior is: A vendor used before the owner chooses it or without these terms, or an unlisted recipient, fails.

  @AGENT-003 @deferred
  Scenario: AC-AGENT-003 Memory controls
    Given an account with the memory switch on
    When the player forgets all and the agent later recomputes
    Then nothing forgotten reappears, and with the switch off nothing is written
    And failure behavior is: A memory write with the switch off, an unconfirmed proposal stored, a forgotten item relearned, or a retention period not shown fails.

  @AGENT-004 @deferred
  Scenario: AC-AGENT-004 Local-model connector
    Given a subscriber with a connected local model
    When a brief is requested outside a match and during a match
    Then outside a match a rate-limited brief is returned at no credit cost; during a match it is unavailable until measured
    And failure behavior is: Credits charged, use during a match before it is measured, offline use, or a bundled model fails.

  @WALLET-001 @deferred
  Scenario: AC-WALLET-001 Credit rules
    Given a build with credits present
    When a credit sale is attempted
    Then none is possible until the owner records the legal answer; when enabled the stated rules hold
    And failure behavior is: A sale or purchase flow before the legal answer, an expiring paid credit, a transfer, or a spend above the cap fails.

  @WALLET-002 @deferred
  Scenario: AC-WALLET-002 Append-only ledger
    Given a credit action retried with the same client action id
    When the server processes both requests
    Then one reservation exists, the ledger holds append-only rows and the balance never goes below zero
    And failure behavior is: An updated or deleted ledger row, a negative balance, or a double-spend of one reservation fails.

  @MEASURE-001 @extension
  Scenario: AC-MEASURE-001 P-HEALTH product-health measurement: separate default-off consent
    Given a release build on a fresh install and an invitee account, with a synthetic network capture, a saved consent state and a recorded and an unrecorded retention check
    When the screen is offered, dismissed, accepted and revoked, consent_version is raised, the app is updated and a purchase flow is exercised
    Then all measurement switches start off and no measurement request leaves the PC; dismissing, signing in, updating or purchasing grants nothing; only the P-HEALTH switch exists; the text names the hosting provider's view of the IP; an unrecorded retention check hides the switch; a raised consent_version turns the purpose off until it is asked again; every other feature works with the switch off; native evidence is one owner check of the screen in a release build
    And failure behavior is: Unknown, missing or corrupt consent, an older consent_version, or a retention check that is not recorded means the switch is not shown or the purpose stays off and nothing is sent. A declined or dismissed screen sends nothing and degrades no feature.

  @MEASURE-002 @extension
  Scenario: AC-MEASURE-002 P-HEALTH closed event DTO and send gate
    Given a release build with P-HEALTH on, a synthetic receiving endpoint that records requests, synthetic crash, failure and performance inputs, a test payload with an extra field and an injected clock and game phase
    When events are produced in each game phase, with the network down and up, and with the queue at its bound
    Then only the closed field list is sent and an extra field rejects the whole event; no event is sent in draft, pregame or live match and queued events go after the match or when idle; no stack path, process name, image, audio, game state, name or free text appears in any payload; the sent-log equals the bytes sent; a full or old queue drops the oldest; a failure never blocks audio or overlay and shows no dialog; native evidence is one owner check in a release build
    And failure behavior is: An unknown field, a missing consent, a stale consent_version, a forbidden game phase or a failed validation sends nothing and drops or holds the event. Offline means no retry on a critical-alert path and bounded back-off elsewhere. A queue at its bound drops the oldest event.

  @MEASURE-003 @extension
  Scenario: AC-MEASURE-003 P-HEALTH revoke, delete and installation id rotation
    Given a release build with P-HEALTH on, queued and in-flight synthetic sends, a synthetic server holding rows for one installation_id, and a failing delete
    When the player revokes with keep, revokes with delete, and the delete request fails
    Then sending stops within one event cycle and late responses change nothing; with delete the server removes that installation_id's rows for P-HEALTH and the client rotates installation_id; with keep the rows stay; a failed delete is shown and the id is not reported rotated; the stored rows have no account id and no join key to the account tables; native evidence is one owner check in a release build
    And failure behavior is: A delete request that fails is shown to the player, nothing new is sent, and installation_id is not claimed rotated until it was. A late response after revoke changes nothing.

