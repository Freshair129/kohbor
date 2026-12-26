> **Promoted record (2026-12-26).** Part 1 is a copy of `coord:reports/2026-12-26-governance-owner-decisions.md` (sha256 of the original `b267361037fa75c69dbf7821c40ac68518ea74319b8fd383673590edcf35106c`). Part 2 is an unchanged excerpt (sections 1 to 3) of `coord:design/workflow-index-20261226/set/00-README-TH.md` (sha256 of the whole original at the time of copying `da8fef8c7e74042227524ab293230e4407ed50f5f5b2ed6b19570278ec3897f1`). The copied text is not edited; absolute `F:\` paths inside it are historical.

# Owner decisions on the Governance set (2026-12-26)

How to read this record (added by the agent that copied it; nothing below is new owner wording):

- The owner words were relayed by the manager or coordinating session. The agents that wrote the copied files state that they recorded them from chat or did not see the chat.
- Part 1 approves the draft set in the design folder with its proposed defaults for a **local trial branch only**: no push, pull request or merge at that time (the later lines in part 1 record what was approved afterwards). It is not an approval of any later wording, including edits made after it. The documents keep `approval_status: not_approved`.
- Part 2 was written before the answer in part 1, so its "not approved" sentences describe that earlier moment. It defines the D-numbers cited as **[Dxx]** in the Governance documents.
- No entry has been made in `docs/governance/DECISION-LOG.md` or `contracts/decisions.json`; that is the integration owner's step.

## Part 1: decisions file (copy)

# Owner decisions, 2026-12-26: Governance set (recorded by the manager session from chat)

Question asked: "อนุมัติชุดนี้พร้อมค่าเสนอ แล้วให้ลองลงบน branch ในเครื่องและรันตัวตรวจไหม"
Owner answer, verbatim: "อนุมัติ ลองเลย"

Scope as stated to the owner in the same message:
- Approves the draft Governance set in design\workflow-index-20261226 with its proposed defaults.
- Allows applying the patches, including AGENTS.md, on a local trial branch only, then running validators and tests.
- No push, no pull request, no merge.

Stated as approved with it: second Sonnet session writes R2 tests so Luna can review; main-breaks and release stages; BLOCKED/NOT RUN merges only with the owner's explicit acceptance; weekly delivery review; read only the cited parts of SRS and decision log; build desk outside the 2-writer count.
Still open: whether long-lived sessions count toward "3 at once"; Claude Code limit settings; PM writing docs/features/.

Workspace: F:\kohbor-wt\governance__adopt-20261226, branch governance/agent-governance-20261226, owner task "governance adoption trial"; disposal: after the branch is merged or abandoned, deletion needs the owner's written decision.

## Same day, later (from chat)
- Scope: the Governance set is the governor the agent system works under. Role prompts, per-agent workflows and sub-workflows are a separate set. A note to this effect was asked for and added.
- Review approved for this task: one fresh Opus and one Fable 5.2, no prior context, both effort high, reviewing in parallel. Minimum dimensions: loop completeness and closure; enforcement (actually applied at every point, reliability, industry practice, verification that nothing escapes); token economy (total tokens, and cost against no governance including rework); plus any others they see fit.

- Fixes approved (chat, "แก้เลย"): fix the blocking findings and contradictions of review round 2 in documents on the trial branch. Tool changes, GitHub protection and settings are not included.

- Transition rule approved (chat). Question: "อนุมัติกฎช่วงเปลี่ยนผ่านที่เสนอไหม" Answer, verbatim: "อนุมัติ". Rule: branches, worktrees and claims that exist when the set takes effect are not violations; limits apply to new work; cleanup needs the owner's decision for each item. No push, pull request or merge was approved by this answer.

- Push and pull request approved (chat, "push และเปิด PR"). No merge.

- Re-review of the fixes before merge asked (chat); model chosen: one fresh Sonnet, effort high.

- Small fixes and push approved (chat, "แก้และ push"), answering: "ให้แก้ข้อเล็ก รัน gate เต็ม แล้ว push เข้า PR 444 ไหม (ยังไม่ merge)". No merge.

(The lines after the transition rule were added to this record after the first copy was made; the sha256 of the ledger file with all of them is `aff7d334b79b94af8c6f17b71d3550a87f3c5cf233e8cc1e5a7e9697614dfbe0`.)

## Part 2: D-numbers and earlier owner words (excerpt, Thai)

## 1. เจ้าของตัดสินไว้ก่อนหน้า
1. ใช้ branch ทดสอบรวมงานเพื่อ build
2. ไฟล์ธรรมดา + metadata + wiki link ก่อน ยังไม่ใช้ SQLite/graph database
3. Sonnet เป็นค่าเริ่มต้น, Haiku สำหรับงานง่าย, Opus เป็นทางสุดท้ายและขออนุมัติต่องาน
4. ไม่ทดลองส่งต่องานข้าม provider
5. `docs/features/<slug>/` มี `feature.md`, `design.md` และ `verification.md` ที่สร้างอัตโนมัติ

## 2. คำตัดสินวันนี้ (2026-12-26)
**คำพูดเจ้าของ:**
- D01, D02, D15, D10: "หัดสิงตามที่แนะนำเลย" (อ่านว่าพิมพ์ผิดจาก "ตัดสินตามที่แนะนำเลย")
- D21: "fable ก็ต้องอยู่ภายใต้กฎเดียวกับ Opus"
- งานประจำ: "เรื่องอีเมลมันเป็นรูทีนแล้วมันเป็นงานรูทีนแล้วมันไม่ควรจะต้องใส่เฉพาะเจาะจงมาใน workflow หรือเปล่าตรงนั้นควรจะมาอยู่ใน workflow ย่อยของเอเจนต์แต่ละโลแต่ละตัวไม่ควรเอามารวมในตัว workflow กลางหรือเปล่า"
- ชื่อเรียก, loop, การบังคับใช้: "ใส่ตามนี้เลย ทั้งชื่อเรียก loop และตารางบังคับใช้ ส่งต่อ opus ให้ร่างให้ครบ"
- D22 สาเหตุก่อนแก้ และ decision ก่อนทำ: "ถ้ามีการ decision มันจะต้องเข้าไปในloop ของการเขียน ADR ก่อน ... ก่อนที่จะเริ่มแก้จะต้องหาสาเหตุให้ได้ต้องทำ RCA ก่อนห้ามแก้โค้ดโดยไม่ทำ RCA ต้องเขียนเอกสารให้ชัดเจนก่อนที่จะแก้"

**ที่มา:** เซสชันผู้ประสานงานส่งต่อมา ผู้เขียนไฟล์นี้ไม่ได้เห็นแชตเอง

| # | ตัดสินว่า | เจ้าของเห็นคำแนะนำก่อนตอบไหม |
|---|---|---|
| D01 | ใช้ชุดนี้แทน `AGENT-WORKFLOW.md` 0.3.9 **บางส่วน** | เห็น "ใช่ (แทน 0.3.9)" ฉบับนี้**แคบกว่า** |
| D02 | เปลี่ยน route โค้ดและ governance; tier สูงสุดขอต่องาน; banner คงเดิม | เห็น ฉบับนี้**แคบกว่า** |
| D15 | แก้ `AGENTS.md` ให้ทดสอบจาก branch ทดสอบก่อน merge ไม่เกินวันละ 2 รอบ | เห็น แต่ยังไม่เห็นข้อความใน `04` |
| D10 | หนึ่ง branch ที่มีคนเขียน = หนึ่ง worktree | **เจ้าของยืนยัน** หลังเห็นสองทางเลือก: "ใช้ตามนี้" (2026-12-26) มีผลหลังแก้ `AGENTS.md` |
| D21 | Fable เป็นทางสุดท้ายและขออนุมัติต่องาน เหมือน Opus | **เจ้าของตัดสินเองโดยตรง** |
| - | รายละเอียดของงานประจำ (เช่น เมลผู้ทดสอบ เดิมคือ D08) ออกจาก Governance กลาง ไปอยู่ใน procedure ของบทบาทนั้น | **เจ้าของให้ทิศทางเอง** |
| - | ชื่อเรียก (`03` ข้อ 9-10), loop (`05`), ตารางบังคับใช้ (`06`) | เห็นข้อเสนอแล้ว ยังไม่เห็นข้อความฉบับนี้; ยังไม่ได้สั่งสร้างเครื่องมือ |
| D22 | สาเหตุต้องเขียนก่อนแก้โค้ด; decision ต้องบันทึกก่อนทำ | **หลักมาจากเจ้าของเอง** สองระดับ (บั๊กเล็กเขียนสั้น เหตุใหญ่เขียน RCA เต็ม) และการบรรเทาด่วนเมื่อเจ้าของอนุมัติ: **เจ้าของเลือก "ใช้สองระดับ" (2026-12-26)** |


### D22 ต้องเขียน RCA แค่ไหน (ตัดสินแล้ว: สองระดับ)
- **ใช้เมื่อ:** พบบั๊กในโค้ดที่เข้า `main` หรือปล่อยแล้ว
- **ตัวอย่าง:** ข้อความล้นปุ่ม กับแอปค้างตอนเปิดในเครื่องผู้ทดสอบ
- **ที่เลือก:** ทุกบั๊กต้องเขียนสาเหตุก่อนแก้ แบบแรก 3 บรรทัด แบบหลัง RCA เต็ม (`05` ข้อ 2.4)
- **ทางอื่น:** RCA เต็มทุกบั๊กตามคำพูดตรงตัว เข้มกว่า แต่บั๊กเล็กช้าลงและเอกสารมากขึ้น

### D01 แทนส่วนไหนของ 0.3.9
- **ใช้เมื่อ:** เอเจนต์เริ่มงานแล้วต้องรู้ว่าอ่านกฎฉบับไหน
- **ตัวอย่าง:** ถ้าแทนทั้งฉบับ กฎ sandbox ของ Codex (ข้อ 5) กับกฎ claim (ข้อ 9) จะหายโดยไม่มีที่ใหม่
- **ที่เลือก:** แทนข้อ 1-4 และ 6-8 คงข้อ 5, 9, 10, 11
- **ทางอื่น:** แทนข้อ 1-7 (Opus) หรือ 1-8 (Fable)

| ข้อเดิม 0.3.9 | ผล | ที่ใหม่ |
|---|---|---|
| 1 บทบาทและโมเดล | แทน | `01` ข้อ 2, `02` ข้อ 7 |
| 2 routing, 3 รูปแบบงาน | แทน | `02` ข้อ 4, 7; คนเขียนเทสต์แยกจากคนเขียนโค้ดยังใช้กับ R2 (`02` ข้อ 5) |
| 4 brief และกฎประจำ | แทน | `01` ข้อ 1 และ 3; ช่อง `OPEN_DEPENDENCIES` และ `SIDE_SESSION` ตัดออก (กฎเซสชันลูกอยู่ใน `01` ข้อ 2) เจ้าของค้านได้ |
| 5 วิธีเรียก Codex | **คง** (แก้ตัวอย่างคำสั่ง) | เดิม |
| 6 gate และรายการไฟล์ R2 | แทน | `02` ข้อ 5, 8 (ยกรายการมาครบ) |
| 7 ลดต้นทุน lead, 7.1-7.5 บันทึก Sprint | แทน / เก็บเป็นบันทึก | กฎที่ยังใช้อยู่ใน `01` ข้อ 3; บันทึกย้ายไป `docs/governance/records/` |
| 8 เรื่องของเจ้าของ | แทน | `01` ข้อ 1.1 |
| 9 โดเมน, claim, ปิดงาน, janitor, charter | **คง** | เดิม แก้เฉพาะประโยค worktree/branch ใน 9.3 ตาม `04` |
| 10 ระดับงานเอกสาร T0-T3, 11 guard | **คง** | เดิม |

### D02 route ทีละตัว (ทะเบียนมี 16 แถว)
- **ใช้เมื่อ:** `claim.py` และตัวตรวจอ่านทะเบียนเพื่อรู้ว่าโมเดลไหนทำงานชนิดไหนได้
- **ตัวอย่าง:** วันนี้งานเขียนโค้ดยังชี้ไป `gpt-6-luna max` ทั้งที่เจ้าของให้ Codex เป็นตัวช่วยงานเล็กแล้ว
- **ทางอื่น:** ไม่แก้ทะเบียน แล้วขอคำสั่งเจ้าของทุกงานที่ใช้ Sonnet

| Route | วันนี้ | หลังแก้ |
|---|---|---|
| `implement` | luna-max | **เปลี่ยน:** Sonnet 5.6, ผู้รีวิว luna-high |
| `doc-fixture-tooling`, `code-question` | luna-max | **เปลี่ยน:** Sonnet 5.6; Haiku 5.5 เมื่อเป็น tier `light` |
| `governance-change` | sonnet55-high, ผู้รีวิว luna-high | **เปลี่ยน:** Sonnet 5.6, ผู้รีวิวเดิม |
| `design-plan` ของ governance | fable52-xhigh | **เปลี่ยน:** Sonnet 5.6; Fable ขอต่องาน (D21) |
| `design-plan` ทั่วไป | fable52-xhigh (เจ้าของยังไม่ยืนยัน) | คงแถว แต่ขอต่องาน (D21) |
| `test-from-contract`, `defect-repro`, `harness`, `review-diff` | luna-high | คง **ยกเว้น (เสนอแก้ D02 รอเจ้าของ):** เทสต์ของงาน R2 ใช้ Sonnet อีกเซสชัน เพราะ Luna เขียนแล้ว Luna รีวิวผิดกฎผู้รีวิว (`02` ข้อ 5) |
| `lab-build`, `lab-review` | sol-xhigh | คง (DEC-BANNER-WORKER) |
| `consult`, `card-backfill`, `integrate`, `approve` | ตามเดิม | คง (`approve` ยังปิดอยู่) |

profile เดิมไม่ลบ ให้ติดว่า superseded

### D15 ทดสอบก่อน merge
- **ใช้เมื่อ:** หลายเซสชันทำเสร็จพร้อมกันและต้องลองในแอปจริง
- **ตัวอย่าง:** งาน A, B, C รวมเป็น build เดียว C ไม่ผ่าน จึงไม่เข้า `main`
- **ที่เลือก:** ตาม `01` ข้อ 5 และข้อความเสนอใน `04`
- **ทางอื่น:** build จาก `main` เหมือนเดิม งานที่พังจะเข้า `main` ก่อนถูกพบ
- **ยังไม่มีคำตอบ (ไม่ขวาง):** เจ้าของทดสอบไหวกี่นาทีต่อรอบ ระหว่างนี้ build desk ถามก่อนแต่ละรอบ

### D10 worktree กับตัวกันการเขียน
- **ใช้เมื่อ:** เริ่มงานที่ต้องแก้ไฟล์ แม้มีงานเดียว
- **ตัวอย่าง:** guard ปฏิเสธการเขียนใน `F:\kohbor` และบอกให้ใช้ worktree แต่ `AGENTS.md` ให้มี worktree เฉพาะเมื่อมีผู้เขียนพร้อมกัน งานเดี่ยวจึงไม่มีที่ลงที่ถูกกฎ
- **ที่เลือก:** หนึ่ง branch ที่มีคนเขียน = หนึ่ง worktree หนึ่ง cargo lane หลาย Task ของ Feature เดียวใช้ร่วมกันทีละคน เขียนพร้อมกันไม่เกิน 2 บวก build desk 1 งานอ่านและรีวิวไม่มี worktree ลบเมื่อเจ้าของอนุมัติรายรายการ (เจ้าของแก้เพดานเป็น **2** เมื่อ 2026-12-26 ดู D23 ด้านล่าง)
- **ทางอื่น:** worktree ประจำ 3 ที่ใช้ซ้ำ ลบน้อยกว่า แต่ lane ที่เคย build branch อื่นเสี่ยงได้ไฟล์เก่าปน
- **มีผลเมื่อ:** แก้ `AGENTS.md` แล้วเท่านั้น วันนี้มี 14 worktree จึงต้องลดก่อน

### D21 Fable อยู่ใต้กฎเดียวกับ Opus (เจ้าของตัดสินแล้ว)
- **ใช้เมื่อ:** จะใช้ Fable ออกแบบหรือรีวิว ต้องลอง Sonnet ก่อนหรือบอกเหตุผลเฉพาะ แล้วขอทีละงาน
- **ตัวอย่าง:** ทะเบียนวันนี้ให้ Fable เป็นค่าประจำของงานออกแบบ governance ต้องแก้ route นั้นตาม D02
- **ข้อเสนอของเอเจนต์:** ถ้าเจ้าของสั่งงานโดยระบุชื่อโมเดล ถือว่าอนุมัติงานนั้นแล้ว

## 3. ค่าเริ่มต้นที่เอเจนต์เสนอ (เจ้าของยังไม่ได้ตัดสินรายข้อ ค้านได้)
| # | เรื่อง | ค่าเริ่มต้น |
|---|---|---|
| D05 | โมเดลออกแบบ UI | เจ้าของเลือกต่องาน เสนอ Opus 5.6; `gpt-6-astra` เคยใช้ทำ mockup Command Deck ยังไม่มีผลเทียบว่าใครดีกว่า |
| D06 | ไฟล์จากโมเดลสร้างสื่อ | ทดลองได้ ไม่ใช้ในแอป/การตลาด ไม่ส่งภาพ Valve เข้า generator |
| D11 | subagent commit เอง | ไม่ได้ ตามกฎปัจจุบัน |
| D12 | ลบ branch/worktree/แชต | อนุมัติรายรายการ; archive แชตได้เมื่อสรุปแล้วและ commit ครบ |
| D14 | ตารางส่งมอบและสัปดาห์เป้าหมาย | `coord:work/DELIVERY.md` ไม่ใส่วันที่ใน repo เพราะ SDP ห้าม |
| D16 | ไฟล์งานและบรรทัด `Task:` ใน commit | เก็บใน ledger ยังไม่มีตัวตรวจ |
| D17 | IPC และ DB schema | นับเป็น R2 |
| D23 | ขีดจำกัดกลางของการแจกงาน (`02` ข้อ 6.1) | **รับแล้วทั้งชุด:** ลึก 1, พร้อมกัน 3 (ผู้เขียน 2), ถามเมื่อเกิน 6 ต่อ Task, DAG เมื่อผู้เขียน 2+ หรือ 3+ ขั้นที่พึ่งกันข้ามเอเจนต์, headless เป็นค่าเริ่มต้น, หนึ่ง worktree หนึ่งผู้เขียน, ระบุ model ทุกครั้ง |

**D23 คำพูดเจ้าของ (2026-12-26, ส่งต่อมา):** "ถ้ารวมหมดแล้วก็ใช้ตามนี้เลย" เงื่อนไข "รวมหมด" หมายถึง headless/เซสชัน และมี/ไม่มีความจำถาวร ซึ่งอยู่ใน `01` ข้อ 2.1 แล้ว

**เจ้าของตัดสินเพดานผู้เขียน (2026-12-26, ส่งต่อมา):** ถาม "ให้คนเขียนพร้อมกันได้กี่ตัว: 3 ตาม D10 หรือ 2 ตามเพดานใหม่" ตอบ "2 ตัว" แก้เลข 3 ของ D10 กฎหนึ่ง branch หนึ่ง worktree ของ D10 คงเดิม

**การอ่านของเอเจนต์ (เจ้าของค้านได้):** build desk ไม่ได้อยู่ในคำถาม จึงคงตาม D10 คืออยู่นอกการนับผู้เขียน เพราะไม่เขียนโค้ดฟีเจอร์

### คำถามค้างเรื่องการแจกงาน (D23) รายละเอียดใน `..\reviews\ORCHESTRATION-OPUS-TH.md` ข้อ 8
| # | คำถาม | ที่เสนอ | ทางอื่น |
|---|---|---|---|
| Q1 | Manager, build desk, เซสชันเฝ้าเมล นับใน "พร้อมกัน 3" ไหม (เพดานผู้เขียนตอบแล้ว: 2) | ยังไม่ได้เขียนว่านับใคร | นับทุกเซสชัน หรือนับเฉพาะตัวที่ Lead เรียก |
| Q2 | เปิดค่าตั้ง Claude Code เพื่อบังคับลึก 1 และพร้อมกัน 3 เฉพาะโปรเจกต์นี้ไหม (ยังไม่ได้ลองและไม่ได้ตรวจ) | เปิดเฉพาะ Kohbor และลองหนึ่งครั้งก่อนเชื่อ | เปิดทั้งเครื่อง หรือไม่เปิด |
| Q3 | (ปิดแล้ว: อยู่ใน D23 ที่รับแล้ว เงียบเป็นค่าเริ่มต้น เกณฑ์เปิดเซสชันใน procedure การแจกงาน) | - | - |

ข้อที่เอาออกจากรายการ: D03, D13, D19, D20 อยู่ในเนื้อหาแล้ว; D07, D09 คือคงกฎเดิม; D04, D18 ปิดไปแล้ว; D08 ย้ายไป `..\procedures\tester-mail-TH.md`
