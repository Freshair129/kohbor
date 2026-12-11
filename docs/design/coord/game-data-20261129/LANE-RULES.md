# Lane creep rules for 7.42 (sourced input for the rules file)

Gathered 2026-11-29 by a research agent for the lead.

## Sources

- **Valve patch notes datafeed:** `https://www.dota2.com/datafeed/patchnotes?version=<v>&language=english`, versions 7.33 to 7.42.
- **Liquipedia API, fetched 2026-11-29:** the pages Lane_Creeps, Lane_Creeps/Changelogs, Flagbearer_Creep, Gold, Experience and Denying. URL pattern: `https://liquipedia.net/dota2/api.php?action=parse&page=<Page>&prop=text&format=json`.
- **Game file `npc_units.txt`, build 6997:** wins for base values. Any conflict is recorded below.

## Rules

**Waves.**
- One wave every 30 s per lane, the first at 0:00.
- No source mentions a day/night effect on waves.

| Creep | Count per wave |
|---|---|
| Melee | 3; 4 from 15:00 (wave 31); 5 from 45:00 (wave 91). 7.42 removed the +1 at 30:00. |
| Ranged | 1; 2 from 35:00 (wave 71). 7.42 moved this from 40:00. |
| Flagbearer | Always 1, replacing one melee. Every 2nd wave from 2:00 (wave 5); every wave from 30:00 (7.42). |
| Siege | Added to the wave. Every 10th wave from 5:00 (1 every 5 min); every 5th wave from 30:00 (1 every 2.5 min); 2 per spawn from 60:00 (Valve 7.42). |

**Base bounty: gold / XP.** Game file values, with Liquipedia agreeing unless noted.

| Creep | Gold | XP |
|---|---|---|
| Melee | 34–39 | 57 |
| Ranged | 43–52 | 69 |
| Siege | 59–72 | 88 |
| Flagbearer | 34–39 | 57 |
| Super/mega melee | 20–26 | 25 |
| Super/mega ranged | 19–25 | 22 (Liquipedia) |
| Super/mega siege | 59–72 | 88 (Liquipedia) |

- **Conflict on flagbearer XP:** Valve 7.41 says it went from 57 to 60, but the 7.42 game file says 57. Show the game value and add a "ต้องตรวจ" note.

**Growth.** Lane creeps upgrade every 7:30. Health and damage stop after 30 upgrades; bounty growth has no cap (Liquipedia).
- **Melee:** +1 gold per upgrade (Valve 7.40).
- **Flagbearer:** +1 gold per upgrade (Valve 7.40).
- **Ranged:** +3 gold per upgrade (Valve 7.33) and +8 XP per upgrade (Liquipedia, from 7.22).
- **Siege:** no bounty growth.
- **Super melee:** 0 per upgrade, and **super ranged:** +3 per upgrade (Valve 7.33). Liquipedia's +1.5 and +6 look stale. Show the Valve values, with a "ต้องตรวจ" note.
- **Not found:** melee and flagbearer XP growth, and HP or damage growth amounts. Show base values labelled "ค่าเริ่มต้น".

**Flagbearer bonus.**
- When a flagbearer dies, the killer and every enemy hero within 1500 get 10 + 100 % of its bounty as extra gold.
- The killer therefore gets about 2× in total.
- The killer always gets the bonus (Valve 7.40).
- A denied flagbearer gives no area gold.

**Deny.**
- A creep can be denied below 50 % HP.
- The denier gets no gold and no XP.
- The enemy gets no gold, and heroes within 1500 still get 50 % of the XP.

**Super and mega creeps.**
- Killing a barracks makes that lane spawn super creeps.
- Killing all barracks makes every lane spawn mega creeps, and siege creeps get +16 damage.

**Other 7.42 lane changes.**
- Creeps pulled out of lane slow by up to 25 % over 10 s. There is no slow near the safelane tier-1 towers.
- The Radiant mid wave now spawns in front of the Radiant tier-3 tower.

**No source found** for total gold per wave or lane GPM. These must be computed from the rules above, labelled "ถ้าเก็บได้ครบ 100%", and never taken from a guide.
