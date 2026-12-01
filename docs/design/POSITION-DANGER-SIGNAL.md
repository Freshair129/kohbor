---
title: "Position danger signal: outnumbered near the own hero, from the GSI minimap block (proposal)"
doc_id: "POSITION-DANGER-SIGNAL"
status: draft
version: "0.2.1"
updated: "2026-12-01"
authority: "Proposal by the lead agent from the GSI captures of 2026-12-01. Not a requirement and not owner approved. It changes no contract, catalog or code."
approval_status: "agent_proposal_not_owner_approved"
---

# Position danger signal (proposal)

## 1. Why

The count-based `enemy_missing` rule (anonymous visible-enemy count falls below a 20 s baseline for more than 5 s), replayed on the minimap data of the two fifteen-block matches, fired about 20 times per 10 minutes and was followed by an own death within 20 s only 5 to 6 percent of the time, which equals the chance rate (5.1 and 5.6 percent). The 13 own deaths of those matches, labelled with the GSI `events` block, were all by a hero, mostly one hero without assists, with an enemy hero already visible 10 s before the death in 12 of 13 (in 8 of 13 within 1,500 units); the label counts are in [capture-findings.json](../data/capture-findings.json). The rule's model, an enemy leaving sight before a gank, is the rarer case in this data (one death in 13).

## 2. Inputs

All from GSI blocks that carry data for a playing player (see [gsi-blocks.json](../data/gsi-blocks.json)): `hero.xpos`, `hero.ypos`, `hero.alive`, and from `minimap` the objects whose `unitname` starts with `npc_dota_hero`: `unitname`, `team`, `xpos`, `ypos`. The own team's heroes are the objects with the own team value, excluding the own hero. The app reads `hero.xpos` and `hero.ypos` today (own-snapshot `observed`, see [gsi-read-paths.json](../data/gsi-read-paths.json)); it does not request `minimap` or `events`.

**Units.** Distances and R are in GSI world units, the coordinate system of `hero.xpos`/`ypos` and of the `minimap` objects. They are not the minimap milli-units of [RISK-ADMISSION-SPEC](RISK-ADMISSION-SPEC.md) §6.4 (`PROXIMITY_RADIUS` 250 = a quarter of the map side), so the two radii cannot be compared without a world-to-minimap transform, which needs the map bounds (DEC-GAME-DATA).

## 3. Rule (parameters fixed before testing, not tuned on the deaths)

On each payload while the own hero is alive:

1. Near enemies: roster enemy heroes whose distance to the own hero is at most R = 1,000 world units.
2. Near allies: own-team heroes within R, plus the own hero (at least 1).
3. **Outnumbered** when near enemies exceed near allies.
4. Stricter variant **outnumbered and closing**: additionally at least one roster enemy within 1.5 × R of the own hero whose distance to the own hero fell by more than 200 units per second between two sightings at most 1.5 s apart. The closing enemy need not be one of the near enemies of item 1. This is the rule the 2026-12-01 analysis ran, as stated by the lead and in the Thai design note; the analysis script is not in the repository.
5. At most one alert per 15 s.
6. The enemy roster is fixed for the whole match (the five most-seen enemy hero names). Per-payload `team` is not trusted (own-team heroes showed `team` 3 briefly in 0.5 to 1.3 percent of payloads), and heroes are counted by distinct `unitname` (illusions repeat a name).

## 4. Result on the captures (two matches, 81 live minutes, 13 deaths)

Base rate: 4 percent of 15 s windows are followed by an own death.

| Rule | Alerts per 10 min | Followed by death within 15 s | 95% interval | Deaths with an earlier alert |
| --- | --- | --- | --- | --- |
| Outnumbered, R = 1,000 | 2.7 | 9 of 22 (41 percent) | 23 to 61 | 9 of 13 |
| Outnumbered, R = 1,500 | 4.2 | 10 of 34 (29 percent) | 17 to 46 | 10 of 13 |
| Outnumbered and closing, R = 1,000 | 1.7 | 8 of 14 (57 percent) | 33 to 79 | 8 of 13 |
| One enemy within 1,000 (reference) | 13.1 | 13 of 106 (12 percent) | | 13 of 13 |

Lead time of the first alert before a warned death (R = 1,000, outnumbered): 1.0 to 7.8 s, median about 4.9 s. The two matches agree in direction.

**Reference measured with a different window (not comparable with the table).** The count-based `enemy_missing` rule on the same two matches: about 20 alerts per 10 minutes, 5 to 6 percent followed by an own death within **20 s** (not 15 s), and deaths with an earlier alert 5 of 6 and 6 of 7. It has not been re-measured with the 15 s window.

## 4.1 Held-out check (one new match, 2026-12-01)

The rule was not changed. One new match (Drow Ranger, 39.1 live minutes) gave 3 own deaths, so this is a weak check. Base rate: 1.9 percent of 15 s windows are followed by a death.

| Rule | Alerts per 10 min | Followed by death within 15 s | Deaths with an earlier alert |
| --- | --- | --- | --- |
| Outnumbered, R = 1,000 | 3.1 | 2 of 12 (17 percent) | 2 of 3 |
| Outnumbered and closing, R = 1,000 | 2.6 | 2 of 10 (20 percent) | 2 of 3 |
| Outnumbered, R = 1,500 | 5.9 | 1 of 23 (4 percent) | 1 of 3 |
| One enemy within 1,000 (reference) | 18.1 | 3 of 71 (4 percent) | 3 of 3 |

All 3 deaths were by one hero without assists, and in 2 of 3 an enemy was within 1,500 units 10 s before the death. Pooled with section 4 (3 matches, 16 deaths), outnumbered at R = 1,000 is 11 of 34 alerts followed by a death (32 percent) and outnumbered and closing is 10 of 24 (42 percent), against a base rate of about 4 percent. The direction holds but the new match is lower than the first two (17 to 20 percent against 41 to 57 percent) on only two hits, so the rule is not validated. With section 4.2 the held-out set has 14 deaths, 6 short of the planned 20.

## 4.2 Held-out check, second new match (Ogre Magi, 2026-12-01)

The rule was not changed. One more match (Ogre Magi, 44.9 live minutes) gave 11 own deaths (base rate 6.1 percent). All 11 were killed by one hero without assists. Together with section 4.1 the held-out set is two matches and 14 deaths (the plan asked for 20).

| Rule | Ogre Magi alerts per 10 min | Followed by death within 15 s | Held-out total (Drow Ranger and Ogre Magi) | 95% interval | Deaths with an earlier alert |
| --- | --- | --- | --- | --- | --- |
| Outnumbered, R = 1,000 | 2.9 | 8 of 13 (62 percent) | 10 of 25 (40 percent) | 23 to 59 | 10 of 14 |
| Outnumbered and closing, R = 1,000 | 2.2 | 7 of 10 (70 percent) | 9 of 20 (45 percent) | 26 to 66 | 9 of 14 |
| Outnumbered, R = 1,500 | 3.6 | 7 of 16 (44 percent) | 8 of 39 (21 percent) | 11 to 36 | 8 of 14 |

Pooled over the four matches evaluated so far (27 deaths: 13 in the two matches of section 4, 3 in section 4.1 and 11 here), outnumbered at R = 1,000 is 19 of 47 alerts followed by a death (40 percent, interval 28 to 55) and outnumbered and closing is 17 of 34 (50 percent, interval 34 to 66), against base rates of 2 to 6 percent. The held-out matches agree with the first two in direction and in rate (about 3 alerts per 10 minutes), and the R = 1,000 radius again beats R = 1,500. The rule is still not validated: 14 held-out deaths (6 short of the planned 20), four heroes in total (Silencer, Sniper, Drow Ranger, Ogre Magi), and the death count in each match is small. One Ogre Magi death was at game clock 6 seconds (cause not checked).

## 4.3 Held-out check, third new match (Tidehunter, 2026-12-01)

The rule was not changed. One more match (Tidehunter, 38.2 live minutes, captured with all 15 blocks) gave 7 own deaths (base rate 4.6 percent). All 7 were killed by one hero without assists (killer ids from the `events` block). With this match the held-out set is three matches and 21 deaths, so the planned 20 is reached.

| Rule | Tidehunter alerts per 10 min | Followed by death within 15 s | Held-out total (Drow Ranger, Ogre Magi, Tidehunter) | 95% interval | Deaths with an earlier alert (held-out) |
| --- | --- | --- | --- | --- | --- |
| Outnumbered, R = 1,000 | 7.9 | 5 of 30 (17 percent) | 15 of 55 (27 percent) | 17 to 40 | 15 of 21 |
| Outnumbered and closing, R = 1,000 | 7.3 | 5 of 28 (18 percent) | 14 of 48 (29 percent) | 18 to 43 | 14 of 21 |
| Outnumbered, R = 1,500 | 8.6 | 7 of 33 (21 percent) | 15 of 72 (21 percent) | 13 to 32 | 15 of 21 |
| One enemy within 1,000 (reference) | 22.5 | 7 of 86 (8 percent) | | | |

Pooled over the five matches evaluated so far (34 deaths), outnumbered at R = 1,000 is 24 of 77 alerts followed by a death (31 percent, interval 22 to 42) and outnumbered and closing is 22 of 62 (35 percent, interval 25 to 48), against base rates of 2 to 6 percent.

The new match is weaker than the earlier ones in two ways: the precision is 17 to 21 percent (earlier matches 17 to 70 percent) and the alert rate is about 2.5 times higher (7.3 to 7.9 per 10 minutes against about 3). At that rate a player would hear an alert every 80 seconds, of which about 4 in 5 are not followed by a death within 15 s. The cause of the higher rate is not examined (a different hero and a different lane role are possible reasons, not checked). The direction still holds (precision is 3 to 4 times the base rate), but a stable level of precision and alert rate across heroes has not been shown. The held-out set is 21 deaths in three matches and three heroes. No acceptance threshold was set before the measurement, so there is nothing to pass; this document does not claim the rule is validated.

## 5. Limits

- Small sample: 34 deaths in five matches and five heroes (13 in the two matches of section 4, 21 held out in sections 4.1 to 4.3). The intervals above are wide.
- Held-out test incomplete. The rule family was chosen after the death labels of section 4 were seen; only two radii were tried and none was tuned. Sections 4.1 to 4.3 re-measure it unchanged on three new matches (21 deaths), which reaches the planned 20. No acceptance threshold was written down before the measurement.
- It signals "about to lose a fight", not "ganked from the fog". It does not separate causes of death and does not measure whether a warned player survived.
- 4 of 13 deaths in section 4 and 6 of 21 held-out deaths had no earlier alert (R = 1,000, outnumbered).
- Measured at the GSI rate (about 4 payloads per second), not at an in-app frame rate.

## 6. Decisions needed from the owner

- Requesting the `minimap` block (and `events` for validation) is outside what [GSI-INTAKE-SPEC](GSI-INTAKE-SPEC.md) §2.3 allows today. Enemy positions are local-only data and are never cloud projected.
- This proposal creates a positional evidence source, which [RISK-ADMISSION-SPEC](RISK-ADMISSION-SPEC.md) §1 explicitly does not. It is a candidate for the "separately specified independently verified positional-evidence route" that [FEATURE-CATALOG](../product/FEATURE-CATALOG.md) ("Hysteresis") and SRS ALERT-003 (evidence-gated audible gank) allow for the audible gank gate. Adopting it needs a decision about that scope.
- **Unresolved conflict with SRS DATA-005.** DATA-005 says "Enemy visibility and positions shall derive only from admitted visible capture data" (and VISION-004 keeps capture sources separate). This proposal takes enemy positions from the GSI `minimap` block, which is not screen capture. Adopting it needs a requirement change (an owner gate) or an owner-confirmed reading of DATA-005; neither exists.
- A new event id needs the event catalog (a contract) and a cue needs authorized critical media.
- The test siren (DEC-GANK-TEST-CUE-20261130) is keyed to the count-based group event `risk_alert` and has been off by default since 2026-12-01; it is unrelated to this signal. Tying any cue to this signal needs its own decision.

## 7. Validation plan

1. Capture matches until at least 20 new deaths exist; use them as a held-out set and do not change the rule. 21 exist (sections 4.1 to 4.3), so this step is met. [capture-findings.json](../data/capture-findings.json) lists a further captured Silencer match with 13 own deaths that has not been analysed yet.
2. Map the killer player id to a hero name to check whether the killer was in the visible roster.
3. Inspect the deaths with no earlier alert.
4. Only after that propose an event id, defaults, requirement rows and the block request for owner decision.
