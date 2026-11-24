# Minimap hero identity feasibility spike

## สรุปสำหรับเจ้าของ

**ข้อเสนอ: NO-GO สำหรับการเพิ่มการระบุตัวฮีโร่และตัวนับ “หายไปกี่วินาที” ใน UI-016 ตอนนี้** เพราะไม่พบภาพ minimap ที่ Kohbor บันทึกไว้และจับคู่กับรายชื่อฝ่ายตรงข้ามได้ จึงยังไม่มีผล accuracy, confusion, false-missing หรือ CPU จากภาพเกมจริงให้ตัดสินวิธีนี้

- App data มี `capture-config.json` ระบุ profile `p1080-default-v3`, display rate 30 fps แต่ `crop_confirmed=false`; ไม่พบไฟล์ minimap frame ที่บันทึกไว้ ไฟล์ Dota settings ปัจจุบันระบุ hero icons เปิดและ `hero_size=600` แต่ไม่พบ HUD scale และไฟล์มีวันที่หลังภาพ reference จึงนำไปจับคู่ย้อนหลังหรือแปลงเป็นพิกเซลไม่ได้
- การไล่พิกเซลแบบสำรวจใน minimap ROI ของภาพอ้างอิง 1080p พบ red-connected components 22 กลุ่ม (พื้นที่อย่างน้อย 3 px); 16 กลุ่มมีพื้นที่อย่างน้อย 20 px และกรอบกว้าง 4–14 px สูง 6–13 px ตัวเลขนี้ **ไม่ใช่ขนาดไอคอนฮีโร่** เพราะไม่ได้แยกจาก marker/ping/แผนที่ และไม่ทราบ HUD scale; ไม่พบภาพที่ 1440p
- ชุด fixtures ด้าน vision-risk มี JSON 47 ไฟล์และภาพ raster 0 ไฟล์ ส่วน `F:\gsi-log` ในส่วนที่อ่านได้มี PNG 3,226 ไฟล์แต่ไม่พบชื่อที่บ่งชี้ว่าเป็น capture/frame/minimap; `_checks` อ่านไม่ได้เพราะ Access denied
- Synthetic benchmark ของ matcher 5 ต่อ 5 บน crop ที่สร้างจาก template 128×72 จำนวน 100 เฟรม (ผลใน `results.json`) ได้ p95 elapsed 5.18 ms สำหรับ template matching และ 20.21 ms สำหรับ color histogram + template matching เทียบกับงบ 33.33 ms ที่ 30 fps; histogram matcher มี sample สูงสุด 29.63 ms ตัวเลขนี้เป็น wall-clock time ไม่ใช่ process CPU time และวัด matcher อย่างเดียว ไม่รวมการหา marker, capture, งาน native หรือ load ระหว่างเล่น
- บันทึกครั้งต่อไปควรยึด 1920×1080/100% DPI/default HUD/borderless/minimap ล่างซ้ายเป็นชุดหลัก เก็บค่าจริงของ HUD scale, patch, crop confirmation และเปิด hero icons สำหรับการจำแนก; อ่านขั้นตอนเก็บข้อมูลและจำนวนแมตช์ด้านล่างก่อนเริ่ม

## 1. ขอบเขตและผลตัดสิน

งานนี้อ่านข้อมูลและไฟล์เกมแบบ read-only เท่านั้น ไม่แก้ไฟล์ใต้ `apps/` หรือ `crates/`, ไม่เขียนลงโฟลเดอร์เกม, ไม่เริ่มหรือหยุด Kohbor/Dota, ไม่ติดตั้ง dependency และไม่ส่ง network request

**ผล: NO-GO (ข้อมูลไม่พอ ไม่ใช่ผลล้มเหลวของอัลกอริทึม)** สำหรับการเปลี่ยน requirement หรือแสดง missing timer ตอนนี้ มีคลาสฮีโร่ reference 189 ภาพใน `apps/desktop/src/assets/dota/6989/heroes/`; ตรวจ header ของ PNG แล้วทุกไฟล์มีขนาด 128×72 px แต่ไม่พบ lineup 5 ตัวที่จับคู่กับภาพ minimap เพื่อเป็นชุดทดลอง

UI-016 ปัจจุบันระบุว่าแผนที่ใช้ภาพ capture เดิมและ “never identifies heroes or draws motion arrows.” DEC-LIVE-SECOND-MONITOR revision 4 เลือกให้แผนที่แสดง minimap จริงพร้อม hero icons ของเกม และไม่ใช้การจับคู่สี/ภาพเพื่อระบุฮีโร่บนแผนที่ Spike นี้ไม่แก้ requirement หรือกลับการตัดสินนั้น; ข้อความท้ายเอกสารเป็นข้อเสนอให้เจ้าของพิจารณาเฉพาะสถานะบน enemy card

## 2. ข้อมูลและภาพที่พบ

| แหล่ง | สิ่งที่อ่านพบ | ความละเอียด / ตั้งค่า | ใช้เป็น labelled frame หรือไม่ |
| --- | --- | --- | --- |
| `%APPDATA%/io.github.freshair129.kohbor/capture-config.json` และ log 5 ไฟล์ | profile `p1080-default-v3`, `display_fps=30`, `crop_confirmed=false`; ไม่พบไฟล์ frame ที่บันทึกไว้ | ไม่มีค่าความละเอียด/HUD ของ frame | ไม่ |
| `%STEAM_USERDATA%/570/local/cfg/user_convars_0_slot0.vcfg` | ค่าปัจจุบัน `dota_minimap_show_hero_icon=true`, `dota_minimap_always_draw_hero_icons=false`, `dota_minimap_hero_size=600`; ไม่พบ HUD-scale key ในไฟล์ตั้งค่าที่ตรวจ | แก้ไข 2026-11-24; `hero_size=600` ไม่ใช่ pixel measurement และไม่ผูกกับภาพวันที่ 2026-11-15 | ไม่ |
| `%APPDATA%/io.github.freshair129.kohbor/lab/assets/dota-overlay-reference.jpg` | ภาพ layout reference จากเกม 1 ภาพ ไม่ใช่ผล capture minimap ที่ Kohbor บันทึกเป็น frame; ไม่มี roster/GSI ที่จับคู่ได้ | 1920×1080; HUD scale และ hero-icon toggle ไม่ทราบ | ไม่ |
| `F:\gsi-log` ส่วนที่อ่านได้ | PNG 3,226 ไฟล์เป็น assets; `.dem` 3 ไฟล์ใน `demos`; JSONL 27 ไฟล์; ไม่พบชื่อไฟล์/โฟลเดอร์ image ที่บ่งชี้ capture/frame/screenshot/minimap | ไม่มี frame+roster pair ที่ใช้ได้ | ไม่ |
| `F:\gsi-log\_checks` | enumeration ถูกปฏิเสธด้วย Access denied | ไม่ได้อ่าน | ไม่ทราบ |
| `fixtures/risk-admission/` | 47 JSON scenarios; เป็น trace/logic fixtures ไม่มีภาพ raster | สังเคราะห์ | ไม่ |
| `apps/desktop/src/assets/dota/6989/heroes/` | reference PNG 189 ภาพ ขนาด 128×72 px | เป็น template source ไม่ใช่ minimap capture | ไม่ |

### Pixel probe ที่ไม่ใช่การวัดขนาดฮีโร่

ไฟล์ `apps/desktop/src/assets/editor/editor-reference-1080p.jpg` เป็นภาพอ้างอิงหน้าจอ 1920×1080 ที่มี minimap ROI `[x=0,y=800,width=280,height=280]` การ scan แบบ 8-connected เฉพาะสีแดง (`R > 125` และ `R > 1.35 × G/B`) พบ 22 components ที่มีพื้นที่อย่างน้อย 3 px; 16 components มีพื้นที่ตั้งแต่ 20 px ขึ้นไป โดย bounding box มีความกว้าง 4–14 px และสูง 6–13 px

ค่านี้ขึ้นกับ threshold และรวมวัตถุแดงที่ไม่ได้ตรวจว่าเป็น enemy hero; จึงใช้เป็นเพียงขนาดสีแดงที่ปรากฏใน reference หนึ่งภาพ ไม่ใช่ pixel size ของ portrait หรือ arrow อย่างยืนยัน ไม่มีการระบุว่า Dota ใช้ “hero icons on” หรือ “off” ในภาพนั้น และไม่มีภาพ 1440p หรือค่า HUD scale ที่ยืนยันได้ ดังนั้นคำตอบที่รับรองได้คือขนาดไอคอนจริงที่ 1080p และ 1440p ยัง **N/A**

## 3. Ground truth และวิธี

ไม่มีภาพ minimap ที่สัมพันธ์กับ lineup จาก draft/GSI ในแหล่งที่อ่านได้ จึงไม่ได้สร้าง label จากชื่อไฟล์, replay, screenshot reference หรือค่าที่เดาเอง และไม่มีชุดทดลองจริงแบบ 1-of-5

Evaluator ใน `tools/spikes/minimap-hero-id/` รองรับสองวิธีแบบไม่เพิ่ม dependency:

1. **Template matching:** resize reference portrait ให้เท่ากับกรอบ marker ที่ติดป้าย แล้วจัดอันดับด้วย zero-mean normalized grayscale correlation
2. **Color histogram + template matching:** คะแนน 75% จาก correlation รวมกับ 25% จาก histogram intersection ของ hue 12 bins ที่ถ่วง saturation

Manifest ต้องระบุ enemy lineup 5 ตัวของแต่ละ match และกรอบ marker ที่ติดป้ายเอง วิธีนี้วัดเฉพาะ crop classification; ยังไม่มี detector ที่ค้นหา marker ทั่วทั้ง minimap จึงไม่นับ detection miss หรือสรุปว่าใน fog ไม่มีไอคอน

| วิธี | จำนวน frame / crop จริง | Top-1 ต่อ frame / hero | Confusion ระหว่าง portrait | False missing | เวลา matcher จาก frame จริง |
| --- | ---: | --- | --- | --- | --- |
| Template matching | 0 / 0 | N/A | N/A | N/A | N/A |
| Color histogram + template | 0 / 0 | N/A | N/A | N/A | N/A |

`false_missing_rate` ใน evaluator นิยามเป็น crop ที่เห็นจริงแต่ไม่ได้ถูกจัดเป็น hero ที่ถูกต้อง (ทั้ง `UNKNOWN` และจัดเป็นผิดตัว); abstention และ confusion แยกดูได้ใน JSON เมื่อมีข้อมูล ผลจริงทุกช่องเป็น null/ไม่มี matrix เพราะจำนวน labelled crops เป็นศูนย์

## 4. Synthetic timing probe

รัน matcher กับ template crop 5 ภาพต่อ frame และผู้สมัคร 5 templates ต่อ crop จำนวน 100 เฟรม โดยใช้ภาพ reference เดียวกันกับ query (`128×72 px`) เป็น benchmark งานจำลองเท่านั้น

| วิธี | Mean elapsed ms/frame | p50 | p95 | Max | งบ 30 fps |
| --- | ---: | ---: | ---: | ---: | ---: |
| Template matching | 3.58 | 3.26 | 5.18 | 6.09 | p95 ต่ำกว่า 33.33 ms |
| Color histogram + template | 17.38 | 16.84 | 20.21 | 29.63 | p95 ต่ำกว่า 33.33 ms |

ภาพ query ที่เป็นสำเนา template ทำให้ benchmark นี้วัดเพียง wall-clock elapsed time ของ matcher ด้วย `performance.now()` บนขนาด 128×72 px เท่านั้น ไม่ใช่ process CPU time, top-1 accuracy, เวลาทั้ง pipeline หรือผล native/live ภาระงาน concurrent ไม่ได้ถูกแยกควบคุม; ห้ามใช้ตัวเลขนี้อ้างว่า CPU/FPS ผ่านเกณฑ์ผลิตภัณฑ์ เวลา CPU จริงจึงยัง N/A

## 5. Fog, overlap, ping และ timer semantics

จำนวนตัวอย่างที่ตรวจได้สำหรับ overlap, fog หรือ ping คือ 0 จึงยังรายงาน error rate หรือพฤติกรรมที่สังเกตจริงไม่ได้ อัลกอริทึมอย่างเดียวแยก “ไม่มี marker เพราะ fog” ออกจาก “marker ยังอยู่แต่ detector/classifier พลาด” ไม่ได้

ข้อเสนอเชิง semantics สำหรับการออกแบบต่อไป:

- แสดง `Visible` บน enemy card เฉพาะเมื่อ marker จับคู่ด้วยความเชื่อมั่นที่ผ่าน threshold ซึ่งล็อกไว้จากชุด tuning กับ identity จาก draft ของ match ปัจจุบัน
- แสดง `Not visible on minimap · Ns` หลังมีการพบฮีโร่ตัวนั้นอย่างชัดเจนแล้วเท่านั้น และนับเวลาเฉพาะขณะ capture fresh, calibration valid และ marker coverage สมบูรณ์; ข้อความนี้บอกเพียงว่าไม่เห็นบน minimap ไม่ได้ยืนยันว่าอยู่ใน fog
- เมื่อ capture stale/lost, geometry ผิด, marker detector มี candidate ที่ยังจัดตัวไม่ได้, ไอคอนทับกัน หรือ ping อาจบังตำแหน่ง ให้แสดง `Unknown` และไม่เพิ่มเวลาในช่วงข้อมูลกำกวม หลัง coverage ฟื้นให้เริ่ม baseline ใหม่ ห้ามนับช่วง gap ย้อนหลัง
- ฮีโร่ที่ไม่เคยมี positive sighting ใน match นี้คงเป็น `Unknown` และไม่มี missing timer

อัตราความผิดพลาดจริงของ false missing คือ **ยังไม่ทราบ** เอกสาร NFR เดิมตั้ง hero-presence precision/recall อย่างน้อย 95%/90% และ hero-identity precision/recall อย่างน้อย 95%/85% ต่อ certified class (เกณฑ์ identity recall ขั้นต่ำเทียบเท่า false negative ได้ถึง 15%) พร้อมอย่างน้อย 50 independent appearance episodes ต่อคลาส, 5 held-out matches และ holdout รวมอย่างน้อย 20 แมตช์ ตัวเลขเหล่านี้เป็นเกณฑ์ที่ต้องพิสูจน์ ไม่ใช่ผลวัด และไม่ได้กำหนด false-missing limit เฉพาะ timer ความเสี่ยงระดับนี้จึงยังไม่พอให้รับรอง timer โดยไม่มีข้อมูล และต้องให้เจ้าของกำหนดเกณฑ์ false-missing ที่เหมาะกับ UI ก่อนเปลี่ยน requirement

## 6. สิ่งที่ต้องบันทึกครั้งต่อไป

### Survey ขนาดไอคอน

บันทึก full-match session หนึ่งครั้งต่อแต่ละชุดค่าต่อไปนี้ (4 sessions รวม) เพื่อให้ได้ภาพ minimap ที่เห็น marker จริงโดยมี roster จาก draft/GSI:

| ความละเอียด | Minimap hero icons | จุดประสงค์ |
| --- | --- | --- |
| 1920×1080 | เปิด | baseline ขนาด portrait และ classifier |
| 1920×1080 | ปิด | ขนาด arrow เทียบกับ portrait |
| 2560×1440 | เปิด | ขนาด portrait ที่ 1440p; geometry นี้ยัง unverified |
| 2560×1440 | ปิด | ขนาด arrow ที่ 1440p; geometry นี้ยัง unverified |

ทุก session ใช้ borderless fullscreen, 100% display DPI, default HUD, minimap ล่างซ้าย และ crop ที่ผู้เล่นยืนยันแล้ว; บันทึกเลข/ตำแหน่ง slider HUD scale ตามที่ Dota แสดงจริง, patch, capture dimensions/rate, team roster และตัวเลือก hero icons ทุกครั้ง ความละเอียด 1440p ใช้เพื่อวัดผลสำรวจเท่านั้นจนกว่าจะมี owner decision และ acceptance แยก

### การทดสอบ identity

สำหรับ primary cell 1920×1080 ให้บันทึก **25 แมตช์ 5v5 All Pick แบบเต็มแมตช์** โดยเปิด hero icons: 5 แมตช์สำหรับ freeze วิธี/threshold และ 20 แมตช์ที่กันไว้เป็น whole-match holdout; อย่าแบ่งเฟรมติดกันจากแมตช์เดียวไปอยู่ทั้ง train/tune และ holdout แต่ละคลาสที่เสนอรับรองต้องมีอย่างน้อย 50 independent appearance episodes กระจายอยู่ในอย่างน้อย 5 แมตช์ holdout ตาม NFR แบ่งต่อไปจนถึงแมตช์จบ ไม่ใช้จำนวนวินาทีที่คาดเดาเป็นตัวแทน full match

หากต้องการอ้าง classifier ที่ 2560×1440 ให้ทำชุดเดียวกันอีก 25 แมตช์แยกเป็น cell ใหม่; ถ้าไม่บันทึกชุดนี้ให้รายงาน 1440p ว่า unverified การสำรวจ icons-off ไม่ใช้ยืนยัน hero identity เพราะ arrow ไม่มีตัวตนฮีโร่ให้จำแนก การสำรวจ icons-on หนึ่ง session ต่อความละเอียดนับเป็นแมตช์แรกในชุด 25 ได้; หากทำทั้งสอง resolution รวมอย่างน้อย 52 full matches (25 ต่อ resolution เมื่อเปิด icons และอีก 1 ต่อ resolution เมื่อปิด icons)

ใช้ GSI/draft roster เป็น truth ของรายชื่อ ไม่เก็บชื่อผู้เล่น ถ่าย/เก็บ stills เฉพาะ independent visibility episodes และตัวอย่าง overlap/ping/ambiguous cases; วัด matcher CPU ต่อ frame ระหว่าง 30 fps capture หรือประมวลผล frame stream ที่บันทึกไว้พร้อม timestamps ห้ามบันทึก PNG ทุกเฟรมโดยไม่วัดขนาด/ยอดเขียนก่อน และจำกัดหลักฐานเขียนทั้งหมดไม่เกิน 2 GB ตาม resource admission ของงานนี้

## 7. ข้อความ UI-016 ที่เสนอให้เจ้าของพิจารณา

ข้อความนี้เป็นข้อเสนอเท่านั้น; requirement และ contract ไม่ได้ถูกแก้ใน spike นี้:

> The map panel shall continue to display the captured minimap frame without hero labels or motion arrows. An enemy card may display `Visible` only after a minimap icon is matched to that hero's identity in the current-session draft roster above the frozen confidence threshold. After the last positive match, the card may show `Not visible on minimap for Ns` only while the capture is fresh and calibrated, marker coverage is complete, and no marker is ambiguous; N is elapsed time since that last positive match and accrues only across such valid frames. Capture loss, stale data, invalid geometry, an overlapping or ping-obscured marker, any unassigned marker, or a below-threshold match shall show `Unknown` and shall not accrue time. After coverage resumes, start a new absence baseline and do not count the gap. A hero never positively matched in the current match remains `Unknown` and has no timer. This state does not infer that a hero is in fog.

## 8. Policy และขอบเขตการใช้งาน

ต้นแบบนี้อ่านพิกเซลจากหน้าจอ/ภาพในเครื่องอย่างเดียว ไม่มีการอ่าน memory, เขียนไฟล์ Dota, inject input, ควบคุมการเล่น, วาดข้อมูลกลับเข้าเกม หรือส่งข้อมูลออก network จึงไม่ทำ game automation ตามข้อกำหนดใน `AGENTS.md` และ product non-goals

ข้อนี้ **ไม่ใช่คำยืนยันว่าเป็นไปตาม third-party rules ของ Valve**; งานนี้ห้าม network จึงไม่ได้ตรวจข้อความกฎฉบับปัจจุบัน การนำการรู้จำศัตรู/เวลาไม่เห็นไปแสดงเป็นประโยชน์ระหว่างเล่นยังต้องให้เจ้าของตรวจ Valve policy และสิทธิ์ของ template จาก game assets ก่อนเพิ่ม requirement หรือเผยแพร่; เอกสารสิทธิ์ใน repo ระบุว่าสิทธิ์แจกจ่าย Valve-derived art ยังไม่ยืนยันและต้องผ่าน rights review ก่อน public release ทางที่ใช้ต้องจำกัดอยู่กับสิ่งที่ผู้เล่นมองเห็นบนหน้าจอและไม่เข้าถึงข้อมูลที่ซ่อนอยู่

## 9. Files, reproduction และ evidence

- [Evaluator](../../tools/spikes/minimap-hero-id/evaluate.mjs): PNG decoder, crop scorer, per-frame/per-hero/confusion/condition metrics และ synthetic timing probe
- [Unit tests](../../tools/spikes/minimap-hero-id/evaluate.test.mjs): ทดสอบ decoder, crop bounds, วิธีจัดอันดับ 1-of-5, abstain เมื่อเสมอ และ empty timing
- [Dataset manifest](../../tools/spikes/minimap-hero-id/dataset-manifest.json): inventory ที่ตรวจได้และ `frames: []`; ไม่เก็บภาพส่วนตัวหรือสร้าง labels
- [Results JSON](../../tools/spikes/minimap-hero-id/results.json): metrics จริงระบุ N/A และแยก synthetic timing ไว้ชัดเจน
- [Evaluator README](../../tools/spikes/minimap-hero-id/README.md): คำสั่งรันและ input contract

Base source revision: `7cf478cf12b6b35cc193ae2a8dc3a0fb0c2701d5`. Evidence class: synthetic for matcher benchmark; no native, live-match or acceptance evidence was produced. UI-016, SRS, contracts and product code remain unchanged.
