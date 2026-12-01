---
title: "Position danger signal: outnumbered near the own hero, from the GSI minimap block (proposal)"
doc_id: "POSITION-DANGER-SIGNAL"
status: draft
version: "0.1.0"
updated: "2026-12-01"
authority: "Proposal by the lead agent from the GSI captures of 2026-12-01. Not a requirement and not owner approved. It changes no contract, catalog or code."
approval_status: "agent_proposal_not_owner_approved"
---

# Position danger signal (proposal)

## 1. Why

The count-based `enemy_missing` rule (anonymous visible-enemy count falls below a 20 s baseline for more than 5 s) fired about 20 times per 10 minutes on the two fifteen-block matches and was followed by an own death within 20 s only 5 to 6 percent of the time, which equals the chance rate (5.1 and 5.6 percent). Labelling the 13 own deaths with the GSI `events` block (hero kill: victim, killer, assists) showed that all 13 were killed by a hero, 12 of 13 by one hero with no assist, and that in 12 of 13 an enemy hero was already visible 10 s before the death (in 8 of 13 within 1,500 units). The rule's model, an enemy leaving sight before a gank, is the rarer case in this data (one death in 13).

## 2. Inputs

All from GSI blocks that carry data for a playing player (see [GSI-INTAKE-SPEC](GSI-INTAKE-SPEC.md) §10.2): `hero.xpos`, `hero.ypos`, `hero.alive`, and from `minimap` the objects whose `unitname` starts with `npc_dota_hero`: `unitname`, `team`, `xpos`, `ypos`. The own team's heroes are the objects with the own team value, excluding the own hero.

## 3. Rule (parameters fixed before testing, not tuned on the deaths)

On each payload while the own hero is alive:

1. Near enemies: roster enemy heroes whose distance to the own hero is at most R = 1,000 map units.
2. Near allies: own-team heroes within R, plus the own hero (at least 1).
3. **Outnumbered** when near enemies exceed near allies.
4. Stricter variant **outnumbered and closing**: additionally at least one near enemy whose distance to the own hero fell by more than 200 units per second between two sightings at most 1.5 s apart.
5. At most one alert per 15 s.
6. The enemy roster is fixed for the whole match (the five most-seen enemy hero names). Per-payload `team` is not trusted (own-team heroes showed `team` 3 briefly in 0.5 to 1.3 percent of payloads), and heroes are counted by distinct `unitname` (illusions repeat a name).

## 4. Result on the captures (two matches, 81 live minutes, 13 deaths)

Base rate: 4 percent of 15 s windows are followed by an own death.

| Rule | Alerts per 10 min | Followed by death within 15 s | 95% interval | Deaths with an earlier alert |
| --- | --- | --- | --- | --- |
| Count-based `enemy_missing` (reference) | about 20 | 5 to 6 percent | | 5 of 6 and 6 of 7 |
| Outnumbered, R = 1,000 | 2.7 | 9 of 22 (41 percent) | 23 to 61 | 9 of 13 |
| Outnumbered, R = 1,500 | 4.2 | 10 of 34 (29 percent) | 17 to 46 | 10 of 13 |
| Outnumbered and closing, R = 1,000 | 1.7 | 8 of 14 (57 percent) | 33 to 79 | 8 of 13 |
| One enemy within 1,000 (reference) | 13.1 | 13 of 106 (12 percent) | | 13 of 13 |

Lead time of the first alert before a warned death (R = 1,000, outnumbered): 1.0 to 7.8 s, median about 4.9 s. The two matches agree in direction.

## 5. Limits

- Small sample: 13 deaths, two matches, two heroes. The intervals above are wide.
- Not a held-out test. The rule family was chosen after the death labels were seen; only two radii were tried and none was tuned. It must be re-measured on new matches without changing the rule.
- It signals "about to lose a fight", not "ganked from the fog". It does not separate causes of death and does not measure whether a warned player survived.
- 4 of 13 deaths had no earlier alert (R = 1,000, outnumbered).
- Measured at the GSI rate (about 4 payloads per second), not at an in-app frame rate.

## 6. Decisions needed from the owner

- Requesting the `minimap` block (and `events` for validation) is outside what [GSI-INTAKE-SPEC](GSI-INTAKE-SPEC.md) §2.3 allows today. Enemy positions are local-only data and are never cloud projected.
- This proposal creates a positional evidence source, which [RISK-ADMISSION-SPEC](RISK-ADMISSION-SPEC.md) §1 explicitly does not. Adopting it needs a decision about that scope.
- A new event id needs the event catalog (a contract) and a cue needs authorized critical media.
- The test siren stays off until the rule passes on new matches.

## 7. Validation plan

1. Capture matches until at least 20 new deaths exist; use them as a held-out set and do not change the rule.
2. Map the killer player id to a hero name to check whether the killer was in the visible roster.
3. Inspect the deaths with no earlier alert.
4. Only after that propose an event id, defaults, requirement rows and the block request for owner decision.
