//! Consent-screen text for P-HEALTH (MEASURE-001). Thai, drafted by an agent and NOT native-reviewed.
//! Whether the owner's risk acceptance R2 (consent-screen wording "as drafted", CR section 5) covers this
//! exact text is an open question for the owner; nothing here is recorded as owner-approved wording.

use crate::retention::RetentionCheck;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentCopy {
    pub title: &'static str,
    /// Shown with the text until a native reviewer has read it.
    pub draft_notice: &'static str,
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
        draft_notice: "ข้อความฉบับร่าง ยังไม่ผ่านผู้ตรวจภาษาไทย",
        why: "เพื่อให้ผู้พัฒนารู้ว่าแอปพังหรือทำงานช้าตรงไหนบนเครื่องจริง ปิดไว้เป็นค่าเริ่มต้น และฟีเจอร์ทั้งหมดใช้ได้ตามปกติแม้ไม่เปิด",
        fields: "ส่งเฉพาะ: รหัสและโมดูลที่ทำให้แอปพัง; รหัสสาเหตุเมื่อการรับข้อมูลเกมจาก Dota 2 (GSI), การตรวจจับ หรือการอัปเดตไม่สำเร็จ; ค่าปกติ (ค่ากลาง) และค่าช่วงที่แย่ (p95) ของการเปิดแอปแต่ละครั้ง สำหรับ CPU %, RAM (MB), เวลาเฟรม (ms) และเวลาตรวจจับ (ms); เวอร์ชันแอป, build ของ Windows, ช่องทางอัปเดต, ยี่ห้อและระดับ GPU, ช่วง RAM, ช่วงขนาดหน้าจอ; รหัสติดตั้งแบบสุ่ม (installation_id), เวอร์ชันความยินยอม, ชื่อเหตุการณ์ และเวลา (ระดับนาที, UTC)",
        never: "ไม่ส่ง: รายงานข้อผิดพลาดที่มีตำแหน่งไฟล์ในเครื่อง (stack trace), ภาพสำเนาหน่วยความจำ (memory dump), รายการโปรเซส, ชื่อแอปอื่น, ภาพหน้าจอ, เสียง, สถานะเกม, ชื่อ, ข้อความอิสระ, บัญชีผู้ใช้, Steam ID; ตารางและฟังก์ชันของ Kohbor ไม่เก็บ IP",
        stored: "เก็บในโปรเจกต์ Supabase ของ Kohbor แยกจากตารางบัญชีและบันทึกการตรวจสอบ ไม่มีคีย์เชื่อมกับบัญชี การอ่านผ่านฟังก์ชันอ่านของ Kohbor ถูกบันทึกทุกครั้ง (การเปิดดูตรงในเครื่องมือของผู้ให้บริการยังไม่ถูกบันทึก)",
        recipient: "ผู้รับ: โปรเจกต์ของ Kohbor บนบริการ Supabase เท่านั้น ไม่มี SDK วิเคราะห์หรือเก็บข้อมูลของบริษัทอื่น ผู้อ่าน: เจ้าของโครงการและผู้แทนที่เจ้าของระบุ",
        retention: "ข้อมูลดิบที่เก่าเกิน 12 เดือนจะถูกลบโดยงานอัตโนมัติรายวัน (ตัวเลขชั่วคราวช่วงอัลฟา) ตอนนี้ยังไม่มีการสรุปเป็นค่ารวม",
        when: "ไม่ส่งระหว่างดราฟต์ ก่อนเริ่มเกม หรือระหว่างแมตช์ จะรอส่งหลังจบแมตช์หรือตอนว่าง",
        revoke: "ปิดได้ทุกเมื่อด้วยคลิกเดียว และเลือกได้ว่าจะลบสิ่งที่ส่งไปแล้วหรือไม่ (ค่ารวมที่สร้างไปแล้วไม่รับประกันว่าจะถอนออกได้ ข้อมูลสำรองเป็นไปตามรอบของผู้ให้บริการ) ถ้าเลือกลบ รหัสติดตั้งจะถูกสุ่มใหม่ การลบทำจากในแอป เพราะข้อมูลไม่ผูกกับชื่อหรืออีเมลของคุณ มีคำถามเรื่องข้อมูล ให้ตอบกลับอีเมลคำเชิญ",
        declining: "การปฏิเสธหรือปิดหน้าจอนี้ไม่ส่งอะไรเลยและไม่ทำให้ฟีเจอร์ใดใช้ไม่ได้",
        sent_log_link: "ดูตัวอย่างข้อมูลที่ส่ง",
        provider_ip: format!(
            "ผู้ให้บริการโฮสต์ (Supabase) มองเห็นที่อยู่ IP ของคุณ ตำแหน่งโดยประมาณ (เมือง ภูมิภาค รหัสไปรษณีย์ เขตเวลา) และลายนิ้วมือ TLS ของการเชื่อมต่อ ทุกครั้งที่แอปส่งข้อมูล แม้ Kohbor เองจะไม่เก็บ IP ผู้ให้บริการเก็บข้อมูลนี้ใน log ของตนประมาณ {} วันบนแผน {} ในปัจจุบัน ซึ่ง Kohbor ควบคุมไม่ได้ ถ้าคุณลงชื่อเข้าใช้ ระบบบัญชีจะเก็บ IP ไว้กับการลงชื่อเข้าใช้นานกว่านั้น",
            retention.platform_log_days, retention.plan
        ),
    }
}
