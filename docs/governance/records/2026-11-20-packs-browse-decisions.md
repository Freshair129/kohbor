> **Promoted record (2026-12-01).** Copy of `coord:design/packs-browse-20261120/DECISIONS.md` (sha256 of the original `6010d65ffbaee0f3c8c77f95fdf2c079de76e1b0a9b09992c1c93984475313ad`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Decisions for the owner — Packs browse (2026-11-20)

Agent recommendations only; none is approved. Details in `DESIGN.md`.

1. **List other games by name / แสดงชื่อเกมอื่นในเมนูเกม**
   - EN: The popover lists League of Legends, Overwatch, VALORANT, Apex Legends and Counter-Strike 2 by name with
     initials tiles, no logos. Confirm with the rights team that naming unsupported games is acceptable.
   - TH: เมนูเกมแสดงชื่อเกมอื่น 5 เกมเป็นตัวอักษรย่อ ไม่ใช้โลโก้ ขอให้ทีมสิทธิ์ยืนยันว่าการใส่ชื่อเกมที่ยังไม่รองรับทำได้
   - Recommendation: show names with initials tiles and the one-line trademark notice; no official marks without written permission.

2. **Wording for unsupported games / คำที่ใช้กับเกมที่ยังใช้ไม่ได้**
   - EN: "ยังไม่รองรับ" (not supported yet) or "เร็ว ๆ นี้" (coming soon).
   - TH: ใช้คำว่า "ยังไม่รองรับ" หรือ "เร็ว ๆ นี้"
   - Recommendation: "ยังไม่รองรับ". "เร็ว ๆ นี้" is a promise, and no plan or date exists. Also no "view all" link, because nothing is behind it.

3. **What makes a pack "official" / แพ็กแบบไหนเรียกว่า "ทางการ"**
   - EN: (a) packs that ship with the app, marked by the host as `authority_class: system`; (b) packs signed by a
     publisher key (waits for DEC-PACK-CRYPTO); (c) a name list in the UI.
   - TH: (ก) แพ็กที่มากับแอปและ host ระบุเอง (ข) แพ็กที่มีลายเซ็นผู้จัดทำ ซึ่งต้องรอ DEC-PACK-CRYPTO (ค) รายชื่อในหน้าจอ
   - Recommendation: (a) now, (b) later. Never (c): a file could copy the name. A pack installed from a file is always "กำหนดเอง".

4. **Before the host sends the origin / ระหว่างที่ host ยังไม่ส่งที่มาของแพ็ก**
   - EN: Show the filters disabled with "ที่มา: ไม่ทราบ", or hide them until the field exists.
   - TH: แสดงตัวกรองแบบกดไม่ได้พร้อมคำว่า "ที่มา: ไม่ทราบ" หรือซ่อนตัวกรองไว้ก่อน
   - Recommendation: do not ship the filters until summaries 1.1.0 carries `authority_class`; build search, sort, pips and the drawer first.

5. **Listen to a pack that is not in use (reopens D10) / ฟังตัวอย่างแพ็กที่ยังไม่ได้ใช้ (เปิด D10 ใหม่)**
   - EN: D10 said no because it changes MP-04. Request 4 (browse and preview before equipping) needs it.
   - TH: D10 เคยตอบว่ายังไม่ทำเพราะต้องแก้ MP-04 แต่คำขอข้อ 4 (ดูและฟังก่อนเลือกใช้) ต้องใช้สิ่งนี้
   - Recommendation: yes, in the drawer only. Audio through the real audio engine, banner in the panel, never on the overlay, blocked during a match. Needs `media_pack_detail` and audition by install.

6. **Banner preview in the panel (updates D9) / แบนเนอร์ในแผงด้านขวา (ปรับ D9)**
   - EN: The panel shows the banner in step with the audio. Should the overlay also show it by default?
   - TH: แผงแสดงแบนเนอร์พร้อมเสียง ควรให้โอเวอร์เลย์ในเกมแสดงด้วยเป็นค่าเริ่มต้นหรือไม่
   - Recommendation: panel by default; overlay as an opt-in checkbox, only for the pack in use. The overlay stays the true test of what the game will show.

7. **New pack fields (contract change) / ฟิลด์ใหม่ในแพ็ก (แก้ contract)**
   - EN: Optional `presentation` in media-manifest: `description` (1-280), `author` (1-96, shown as an unverified
     claim), `languages` (1-8 BCP 47 tags), `cover` (a file in the pack), `samples` (1-8 variant IDs).
   - TH: เพิ่ม `presentation` แบบไม่บังคับ: คำอธิบาย ผู้จัดทำ (แสดงว่ายังไม่ยืนยัน) ภาษา ภาพปก และรายการเสียงตัวอย่าง
   - Recommendation: approve `description`, `author`, `languages`, `cover`; hold `samples` until someone asks for it. Old packs stay valid and show "ไม่ระบุในแพ็ก".

8. **New host fields (no pack change) / ฟิลด์ใหม่จาก host (ไม่แก้แพ็ก)**
   - EN: Pack summaries 1.1.0 add `authority_class`, `publisher_claim`, `installed_at`, `size_bytes`, `game_id`.
   - TH: รายการแพ็กรุ่น 1.1.0 เพิ่มที่มา คำอ้างผู้จัดทำ วันที่ติดตั้ง ขนาด และรหัสเกม
   - Recommendation: approve all five; `game_id` is constant ("dota2") today and avoids a second migration.

9. **Rename the sub-tab / เปลี่ยนชื่อแท็บย่อย**
   - EN: "แพ็กที่ติดตั้ง" becomes "คลังแพ็ก" because the view now also holds the Store entry.
   - TH: เปลี่ยน "แพ็กที่ติดตั้ง" เป็น "คลังแพ็ก" เพราะหน้านี้มีทางเข้าร้านค้าด้วย
   - Recommendation: rename.

10. **Store entry / ทางเข้าร้านค้า**
    - EN: A "ร้านค้า · ยังไม่เปิด" button (and the rail item) opens an empty state with no products, prices, waitlist or sign-in. Or hide the Store until it exists.
    - TH: ปุ่ม "ร้านค้า · ยังไม่เปิด" เปิดหน้าว่างที่บอกตรง ๆ ว่ายังไม่มีสินค้าและราคา หรือซ่อนร้านค้าไว้จนกว่าจะมีจริง
    - Recommendation: show the entry with the empty state, since the owner asked for a way in. Store is a button, not a third checkbox.

11. **"Equip" on the card as well as in the drawer / ปุ่ม "ใช้แพ็กนี้" บนการ์ดด้วยหรือไม่**
    - EN: Keep the quick button on each card (as built), or equip only from the drawer after listening.
    - TH: คงปุ่มบนการ์ดไว้ตามที่สร้างแล้ว หรือให้เลือกใช้ได้จากแผงด้านขวาเท่านั้น
    - Recommendation: keep both; the card button is plain, the drawer button is the one red primary.

12. **Reduced motion / โหมดลดการเคลื่อนไหว**
    - EN: With the system setting on, the banner shows a still frame and moves only when the user presses "เล่นภาพเคลื่อนไหว".
    - TH: เมื่อเปิดการลดการเคลื่อนไหวในระบบ แบนเนอร์แสดงภาพนิ่ง และจะเคลื่อนไหวเมื่อผู้ใช้กดเล่นเอง
    - Recommendation: yes.

13. **"Play the whole category" / ปุ่ม "เล่นตัวอย่างทั้งหมวด"**
    - EN: Plays the first voice of each event in the open category, one after another.
    - TH: เล่นเสียงแรกของทุกเหตุการณ์ในหมวดที่เปิดอยู่ต่อกัน
    - Recommendation: include it; it is the fastest way to judge an announcer. It needs no new host work beyond item 5 or 6.
