//! Consent-screen text for P-HEALTH (MEASURE-001). Thai, drafted by an agent and NOT native-reviewed
//! (CR section 2.2; the owner accepted the drafted wording for the alpha as R2).

use crate::retention::RetentionCheck;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentCopy {
    pub title: &'static str,
    pub why: &'static str,
    pub fields: &'static str,
    pub never: &'static str,
    pub stored: &'static str,
    pub recipient: &'static str,
    pub retention: &'static str,
    pub when: &'static str,
    pub revoke: &'static str,
    pub declining: &'static str,
    pub sent_log_link: &'static str,
    /// States in plain words that the hosting provider sees the sender's IP address; it carries the recorded number of days.
    pub provider_ip: String,
}

pub fn consent_copy(retention: &RetentionCheck) -> ConsentCopy {
    ConsentCopy {
        title: "ช่วยหาจุดที่แอปพังหรือช้า",
        why: "เพื่อให้ผู้พัฒนารู้ว่าแอปพังหรือทำงานช้าตรงไหนบนเครื่องจริง ปิดไว้เป็นค่าเริ่มต้น และฟีเจอร์ทั้งหมดใช้ได้ตามปกติแม้ไม่เปิด",
        fields: "ส่งเฉพาะ: รหัสและโมดูลที่ทำให้แอปพัง; รหัสสาเหตุเมื่อเชื่อมต่อ GSI, ตรวจจับ หรืออัปเดตไม่สำเร็จ; ค่ากลางและ p95 ต่อรอบของ CPU %, RAM (MB), เวลาเฟรม (ms) และเวลาตรวจจับ (ms); เวอร์ชันแอป, build ของ Windows, ช่องทางอัปเดต, ยี่ห้อและระดับ GPU, ช่วง RAM, ช่วงขนาดหน้าจอ; รหัสติดตั้งแบบสุ่ม (installation_id), เวอร์ชันความยินยอม, ชื่อเหตุการณ์ และเวลา (ระดับนาที, UTC)",
        never: "ไม่ส่ง: stack trace ที่มี path, memory dump, รายการโปรเซส, ชื่อแอปอื่น, ภาพหน้าจอ, เสียง, สถานะเกม, ชื่อ, ข้อความอิสระ, บัญชีผู้ใช้, Steam ID; ตารางและฟังก์ชันของ Kohbor ไม่เก็บ IP",
        stored: "เก็บในโปรเจกต์ Supabase ของ Kohbor แยกจากตารางบัญชีและบันทึกการตรวจสอบ ไม่มีคีย์เชื่อมกับบัญชี มีเฉพาะเจ้าของและผู้แทนที่ระบุชื่อเท่านั้นที่อ่านได้ และทุกการอ่านถูกบันทึก",
        recipient: "ผู้รับ: โปรเจกต์ Supabase ของ Kohbor เท่านั้น ไม่มี SDK วิเคราะห์หรือเก็บข้อมูลของบุคคลที่สาม",
        retention: "เก็บข้อมูลดิบ 12 เดือน (ตัวเลขชั่วคราวช่วงอัลฟา) แล้วเหลือเฉพาะค่ารวม",
        when: "ไม่ส่งระหว่างดราฟต์ ก่อนเริ่มเกม หรือระหว่างแมตช์ จะรอส่งหลังจบแมตช์หรือตอนว่าง",
        revoke: "ปิดได้ทุกเมื่อด้วยคลิกเดียว และเลือกได้ว่าจะลบสิ่งที่ส่งไปแล้วหรือไม่ (ค่ารวมที่สร้างไปแล้วไม่รับประกันว่าจะถอนออกได้ ข้อมูลสำรองเป็นไปตามรอบของผู้ให้บริการ) ถ้าเลือกลบ รหัสติดตั้งจะถูกสุ่มใหม่",
        declining: "การปฏิเสธหรือปิดหน้าจอนี้ไม่ส่งอะไรเลยและไม่ทำให้ฟีเจอร์ใดใช้ไม่ได้",
        sent_log_link: "ดูตัวอย่างข้อมูลที่ส่ง",
        provider_ip: format!(
            "ผู้ให้บริการโฮสต์ (Supabase) มองเห็นที่อยู่ IP ของคุณทุกครั้งที่แอปส่งข้อมูล และเก็บไว้ใน log ของตนเองประมาณ {} วันบนแผน {} ในปัจจุบัน ซึ่งเป็นช่วงเวลาที่ Kohbor ควบคุมไม่ได้ (ตาราง session ของระบบลงชื่อเข้าใช้เก็บ IP นอกช่วงนี้) แม้ Kohbor เองจะไม่เก็บ IP",
            retention.platform_log_days, retention.plan
        ),
    }
}
