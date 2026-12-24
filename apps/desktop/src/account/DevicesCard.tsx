import { useEffect, useState } from "react";
import { devicesClient, type DeviceRow, type DevicesClient, type DevicesView } from "./devicesClient";

const COPY = {
  th: {
    title: "อุปกรณ์ที่เข้าสู่ระบบ",
    share: "ให้เครื่องนี้รายงานสถานะออนไลน์",
    sent: "ถ้าเปิด แอปจะส่งให้เซิร์ฟเวอร์บัญชี Kohbor (Supabase) ทุก 2 นาที: ชื่อกลาง “Windows PC”, รุ่นแอป และเวลาที่ออนไลน์ โดยเซิร์ฟเวอร์จะบันทึก IP และประเทศของคุณ เพื่อให้คุณดูอุปกรณ์ของตัวเอง และให้ Kohbor วางแผนตำแหน่งเซิร์ฟเวอร์ เก็บไม่เกิน 90 วัน ปิดแล้วข้อมูลของเครื่องนี้จะถูกลบ",
    unknown: "ยังอ่านรายการอุปกรณ์ไม่ได้",
    none: "ไม่พบอุปกรณ์",
    loading: "กำลังอ่านรายการ…",
    thisPc: "เครื่องนี้",
    other: "อุปกรณ์อื่น",
    online: "ออนไลน์",
    lastSeen: "ใช้ล่าสุด",
    refresh: "อ่านใหม่",
    failed: "บันทึกการตั้งค่าไม่สำเร็จ",
  },
  en: {
    title: "Signed-in devices",
    share: "Let this PC report its online status",
    sent: "When on, the app sends the Kohbor account server (Supabase) every 2 minutes: the fixed name “Windows PC”, the app version and the time it is online. The server records your IP and country, so you can see your own devices and Kohbor can plan where to put servers. Kept at most 90 days; switching off removes this PC's record.",
    unknown: "The device list cannot be read right now",
    none: "No devices found",
    loading: "Reading the list…",
    thisPc: "This PC",
    other: "Other device",
    online: "Online",
    lastSeen: "Last seen",
    refresh: "Refresh",
    failed: "The setting could not be saved",
  },
} as const;

function when(value: string | null, locale: "th" | "en"): string | null {
  if (value === null) return null;
  const date = new Date(value);
  if (!Number.isFinite(date.getTime())) return null;
  return new Intl.DateTimeFormat(locale === "th" ? "th-TH" : "en", { dateStyle: "medium", timeStyle: "short" }).format(date);
}

function detail(row: DeviceRow, locale: "th" | "en"): string {
  const t = COPY[locale];
  const seen = when(row.lastSeen, locale);
  return [
    row.online ? t.online : seen && `${t.lastSeen} ${seen}`,
    row.appVersion,
    row.country,
    row.ip,
  ].filter(Boolean).join(" · ");
}

export function DevicesList({ view, locale, busy, failed, onShare, onRefresh }: {
  view: DevicesView | null;
  locale: "th" | "en";
  busy: boolean;
  failed: boolean;
  onShare: (share: boolean) => void;
  onRefresh: () => void;
}) {
  const t = COPY[locale];
  return <div className="account-card" data-account-kind="devices">
    <h2>{t.title}</h2>
    {view === null ? <p role="status">{busy ? t.loading : t.unknown}</p>
      : view.devices === null ? <p role="status">{t.unknown}</p>
        : view.devices.length === 0 ? <p>{t.none}</p>
          : <ul className="account-sessions">{view.devices.map((row, index) => <li key={index}>
            <span>{row.isCurrent ? t.thisPc : row.label ?? t.other}</span>
            <small>{detail(row, locale)}</small>
          </li>)}</ul>}
    <label><input type="checkbox" checked={view?.share ?? false} disabled={busy || view === null} onChange={(event) => onShare(event.target.checked)} /> {t.share}</label>
    <p>{t.sent}</p>
    {failed && <p role="alert" className="account-inline-error">{t.failed}</p>}
    <button type="button" disabled={busy} onClick={onRefresh}>{t.refresh}</button>
  </div>;
}

export function DevicesCard({ locale, client = devicesClient }: { locale: "th" | "en"; client?: DevicesClient }) {
  const [view, setView] = useState<DevicesView | null>(null);
  const [busy, setBusy] = useState(true);
  const [failed, setFailed] = useState(false);

  async function run(request: () => Promise<DevicesView>, saving: boolean) {
    setBusy(true);
    setFailed(false);
    try {
      setView(await request());
    } catch {
      setFailed(saving);
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => { void run(() => client.list(), false); }, [client]);

  return <DevicesList view={view} locale={locale} busy={busy} failed={failed}
    onShare={(share) => void run(() => client.setShare(share), true)}
    onRefresh={() => void run(() => client.list(), false)} />;
}
