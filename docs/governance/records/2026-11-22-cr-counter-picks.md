> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-22-cr-counter-picks.md` (sha256 of the original `4ecdd4c5ddc8a536918a0a46c13388a11855c541d8b5989341514868157e53dd`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# CR draft: counter-pick suggestions in the draft column (2026-11-22)

Status: **DRAFT, not approved, nothing implemented.** Author: side session draft-sidebar-097bf3 (agent). This is not owner approval.
Trigger: the owner's request, relayed by the lead session: "แนะนำเค้าเตอร์พิคด้วย เช่น ฝั่งนู้นมี PL ระบบต้องแนะนำให้เลือก ES,Sven" (also suggest counter-picks; for example, if the enemy has Phantom Lancer, suggest Earthshaker or Sven).

## 1. Why this is a scope change

- SRS UI-010 says "Matchup edge awaits an adequate data source and remains an open dependency". AC-UI-010 says matchup edge "remains unavailable pending a qualified source".
- SRS STATS (the v1 list rule, AC-STATS-002) allows only fixed public table requests, at most 4 per day. It sends no user- or match-specific data and no hero IDs, and filters locally.
- `docs/design/DRAFT-COLUMN.md` §8 says "No matchup edge."
- Any counter-pick feature needs an owner decision under DEC-PICK-STATS, then changes to the PRD/SRS/requirements.json baseline (owned by the lead). The CR must name a data source before any code is written.

## 2. Inputs

- **Enemy picks** come only from the local Draft Bar 5b identification (`capture_host::draft_bar_snapshot`). Only slots that 5b admits as identified count.
  - An unidentified slot stays **unknown**. It is never guessed and never counted as "no hero".
  - 5b already knows each slot's side: `draft_bar.rs` has `DraftBarSlotView { slot, team }`, with Radiant and Dire slot rects. But the column's accessor `draft_bar_snapshot` drops the slot and team and keeps only hero keys. A counter list therefore needs two things:
    - extend that accessor to keep `team` per identified slot;
    - the player's own side from GSI (`player.team_name`). Whether intake admits it for this use is not checked yet.
  - Without both, the feature cannot tell an ally from an enemy, and it shows no counter. A shown counter needs at least one enemy slot identified on the opposing side.
  - Bans are never known (5b reads picks only).
- **Position and bracket**: the same deck settings as the suggestions list. The candidate heroes come from the option-B position groups.
- **Own hero**: if the own hero is already picked, the column shows the pick card (UI-010). Counter suggestions only make sense before the own pick.
- 5b identities stay in memory only: never written to disk or logs. Under options a/b/c below, they are also never sent over the network.

## 3. Data source options

Facts marked *unverified* are from general knowledge of the provider and were **not** checked in this session (no network reads were made for this draft).

| | a. OpenDota `heroes/{id}/matchups` per enemy hero | b. Bulk fetch of all matchups on a schedule | c. Reviewed static table shipped with the app | d. Other sources |
| --- | --- | --- | --- | --- |
| What is sent | An enemy hero ID, at draft time, per enemy | A fixed list of hero IDs (all heroes), not tied to a match | Nothing | Depends |
| Privacy | Reveals at draft time which heroes the player is facing: match context, which STATS currently forbids. Needs a consent change and an SRS change | No match context. Still sends hero IDs, which STATS-002 lists as forbidden for the v1 list, so the wording must change. Timing is unrelated to the match | Best: no network at all | — |
| Requests | Up to 5 per draft (one per identified enemy). Exceeds the 4/day budget after one draft | About 127 requests per refresh (one per hero). **Does not fit 4/day**; the budget would have to rise to ≥127 per refresh, or refresh weekly with a ≥127 one-off budget | 0 | — |
| Provider quota | OpenDota free tier without a key: about 60/min and a monthly cap (*unverified*; DRAFT-COLUMN.md already lists "per-IP quota: unverified") | Same; one bulk run of ~127 calls fits the per-minute limit only if paced (≥ ~2.2 min) | n/a | — |
| Data quality | The endpoint reports `games_played` and `wins` per opposing hero. It is believed to be built from **professional/high-level matches**, so samples per pair are small and do not match the user's bracket (*unverified*). No bracket filter (*unverified*) | Same data as a | Quality depends on who writes it; no sample size unless the table is built from data | — |
| Licence | OpenDota data licence and attribution terms: **unknown** (already an open item in DRAFT-COLUMN.md) | Same | If derived from OpenDota data, the same licence question applies; if hand-written by the owner from game knowledge, no third-party data licence, but no sample sizes either | — |
| Maintenance | None | None beyond the budget | Must be reviewed every patch, like `position-overrides.json` | — |

Notes on d (other sources, none needing a download):
- **STRATZ API**: needs an account token, i.e. sign-up. That is outside the no-sign-up rule; licence and quota unknown. Not recommended.
- **Dotabuff and similar sites**: no public API; scraping raises terms-of-service risk. Not recommended.
- **OpenDota `explorer` (SQL)**: arbitrary queries over public match data. It could build a bracket-free matchup table in a few requests. Heavy, may be rate-limited or removed, licence unknown. Possible later, *unverified*.
- **The user's own local history** (GSI match records already on disk): no network. Far too few games per hero pair to rank anything; at most a "you lost to PL 3 of 4 times" note. Not a counter source.

## 4. Ranking (any data-backed option)

- Matchup advantage for candidate C against enemy E = C's win rate in games against E minus C's overall win rate (the same "advantage" idea the provider uses). Computed from integer counts and shown in tenths of a percentage point, e.g. `+3.1`. It is **never a win-chance %**, and the UI never says "you will win".
- Against several enemies: the sum of the per-enemy advantage, counting only enemies with an adequate sample for that pair. The count of enemies used is shown, e.g. "จาก 2/3 ฮีโร่ฝั่งตรงข้ามที่รู้".
- Sample gate: a pair under a fixed minimum of games (proposed **≥ 200 games per pair**, fixed before seeing data and not lowered later) gives no number and is shown as low-data.
- Candidates are restricted to the selected position group (option B) and exclude heroes 5b shows as already picked.
- Show: hero, advantage with its sign, games in the sample, and which enemy it counters. Sort: advantage desc, then games desc, then hero ID asc.
- Option c without numbers: show "แนะนำโดย Kohbor (แพตช์ 7.xx)" with the enemy it answers and no numeric value. It must never look like a statistic.

## 5. Where it shows

- **Deck**: the full list, with sample sizes, the source, and which enemies are known/unknown.
- **In-game column**: before the own pick, the overlay already uses all 8 rows for the meta list (180×488 px, 8.5 px text floor). Proposal: when ≥1 enemy is identified, the overlay shows at most 3 counter rows on top under a small heading "แก้ทาง {enemy}" and 5 meta rows below. The text floor stays; this needs a new design check by the owner (DEC-VISUALS).
- With no identified enemy, or with 5b unavailable, the overlay shows the meta list unchanged and no counter section.

## 6. Requirement draft (for the lead to place in the baseline if approved)

- **UI-010 (amend)**: "Before the own pick, when Draft Bar 5b identifies at least one enemy hero on the opposing side, the column may show up to three counter suggestions above the meta list. Each shows the matchup advantage in percentage points with its sample size, or a 'Kohbor-reviewed' label for static entries. Unknown enemy slots are shown as unknown. No win-chance percentage."
- **STATS (new or amended)**: one of
  - (b) "Counter data shall be fetched as a fixed bulk set of per-hero public matchup tables, not tied to any match, at most N requests per refresh and one refresh per 7 days, under the same consent"; or
  - (c) "Counter data shall come only from a reviewed table shipped with the app; no request is made."
  - Option a would also need: "The host may send an identified enemy hero ID during draft under a separate, default-off consent." That is a privacy change.
- **AC**: a synthetic 5b fixture with 0/1/3 identified enemies and unknown slots, side mapping, the sample gate around the minimum, no %-of-winning text, and no network calls in tests.

## 7. Open questions for the owner (ภาษาไทย)

1. **ใช้ข้อมูลจากไหน**
   - แนะนำ **ค**: ตารางแก้ทางที่ Kohbor ตรวจเอง ฝังมากับแอป แล้วเจ้าของตรวจทุกแพตช์เหมือนรายการย้ายกลุ่ม
   - เหตุผล: ไม่ต้องส่งอะไรออกเลย ไม่ชนกฎ 4 ครั้งต่อวัน และไม่มีปัญหาสัญญาอนุญาตถ้าเขียนจากความรู้เกมเอง
   - ข้อเสีย: ไม่มีตัวเลขจำนวนเกม และต้องมีคนดูแล
   - ถ้าอยากได้ตัวเลข ทางที่รองลงมาคือ **ข**: ดึงทั้งก้อนสัปดาห์ละครั้ง ประมาณ 127 คำขอ ซึ่งต้องแก้กฎ 4 ครั้งต่อวัน
   - ไม่แนะนำ **ก** เพราะต้องส่งฮีโร่ฝั่งตรงข้ามออกไประหว่างดราฟต์
2. **ยอมให้ส่งหมายเลขฮีโร่ออกไปได้ไหม** (เฉพาะทาง ก/ข)
   - แนะนำ: ไม่ส่งฮีโร่ของแมตช์ที่กำลังเล่น (ไม่เลือก ก)
   - ถ้าเลือก ข ต้องแก้ SRS ให้ส่งรายการหมายเลขฮีโร่ทั้งหมดแบบไม่ผูกกับแมตช์ได้
3. **ตัวเลขขั้นต่ำต่อคู่ฮีโร่** (ทาง ข)
   - แนะนำ ≥ 200 เกมต่อคู่ ตั้งไว้ก่อนดูข้อมูล และไม่ลดภายหลัง
4. **แสดงที่ไหน**
   - แนะนำ: แสดงทั้งในหน้าต่าง Kohbor และในเกม
   - ในเกมแสดงไม่เกิน 3 แถวบนสุด เฉพาะตอนรู้ฮีโร่ฝั่งตรงข้ามอย่างน้อย 1 ตัว
   - ต้องให้เจ้าของดูแบบหน้าจอก่อน
5. **ต้องรู้ฝั่งของแต่ละช่องใน Draft Bar**
   - Draft Bar 5b รู้อยู่แล้วว่าแต่ละช่องเป็น Radiant หรือ Dire แต่ตัวที่ส่งข้อมูลให้คอลัมน์ยังตัดข้อมูลฝั่งทิ้ง
   - ฝั่งของผู้เล่นเองต้องอ่านจาก GSI
   - แนะนำ: ให้คอลัมน์รู้ทั้งสองอย่างก่อนเปิดฟีเจอร์นี้
   - เหตุผล: ถ้าไม่รู้ฝั่ง ระบบอาจแนะนำตัวแก้ทางเพื่อนร่วมทีมแทนศัตรู ระหว่างนั้นจะไม่แสดงตัวแก้ทางเลย
6. **ถ้าเลือก ค ใครเขียนตารางแพตช์ 7.42 รอบแรก**
   - แนะนำ: ผู้จัดทำร่างจากความรู้เกม เช่น PL → Earthshaker, Sven, Ember Spirit, Leshrac แล้วเจ้าของตรวจทีละแถว
   - ทุกแถวมีเหตุผล แพตช์ และวันที่

## 8. Dependencies and limits

- Depends on: passing the 5b slot team through `draft_bar_snapshot`, plus the own side from GSI (host-core), an owner decision on the source, and SRS/requirements.json changes (lead).
- Unverified: the OpenDota matchups endpoint shape, its match population, quota, licence, and whether a bracket filter exists.
- Unchanged: stats consent stays off by default; no win-chance %; no new crates; no download.
