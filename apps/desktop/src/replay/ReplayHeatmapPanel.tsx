import { useEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { buildScopeChip, SOURCE_REPLAY_FILE } from "../analytics/matchPageModel.mjs";
import type { Locale } from "../copy";
import type { ReplayLibraryEntry } from "./replayLibraryClient";
import { formatReplayMatchDate, replayEntryHero, replayEntryTimeMs } from "./replayLibraryModel";
import { admitLibraryBundle, iconResolver } from "./matchBundle";
import { replayIconsForPatch } from "./bundledIcons";
import { chooseMapCalibration, replayPackForPatch } from "./replayPack.mjs";
import {
  DEFAULT_FLIP, DEFAULT_GRID, DEATH_PIN_SOURCE, blurGrid, checkSinglePatch, mergeMatches,
  type HeatItem, type MergeResult,
} from "./heatmapMerge.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
const CANVAS = 640;
const MAX_SELECTED = 40;

/** Source label is always visible and never says Kohbor observed these positions. */
export const HEATMAP_SOURCE_LABEL = {
  th: "ที่มา: ไฟล์รีเพลย์ (ตำแหน่งจริง) ไม่ใช่สิ่งที่ Kohbor สังเกตเห็นระหว่างเกม",
  en: "Source: replay file (true positions), not what Kohbor observed in game",
} as const;

function refusalText(locale: Locale, reason: string, patches: readonly string[]): string {
  if (reason === "mixed_patch") return t(locale, `ผสมแพตช์ไม่ได้: เลือกได้ครั้งละแพตช์เดียว (พบ ${patches.join(", ")})`, `Cannot mix patches: select one patch at a time (found ${patches.join(", ")})`);
  if (reason === "unknown_patch") return t(locale, "มีรีเพลย์ที่ไม่ทราบแพตช์ จึงรวมไม่ได้", "A selected replay has an unknown patch, so the selection cannot be merged");
  return t(locale, "ยังไม่ได้เลือกรีเพลย์", "No replay selected");
}

type Shown =
  | { state: "idle" }
  | { state: "loading" }
  | { state: "refused"; message: string }
  | { state: "error"; message: string }
  | { state: "ready"; result: Extract<MergeResult, { ok: true }>; mapUrl: string | null; cal: ReturnType<typeof chooseMapCalibration>["calibration"] };

export function ReplayHeatmapPanel({ locale, entries, openBundle, onClose, onOpenMatch }: {
  locale: Locale;
  entries: readonly ReplayLibraryEntry[];
  openBundle: (matchId: string) => Promise<unknown>;
  onClose?: () => void;
  /** UI-035: choosing a match from the map opens that match page; the map keeps its scope while it is away. */
  onOpenMatch?: (matchId: string) => void;
}) {
  const [filterOpen, setFilterOpen] = useState(true);
  const ready = useMemo(() => entries.filter(entry => entry.status.state === "ready"), [entries]);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [flip, setFlip] = useState<boolean>(DEFAULT_FLIP); // default OFF: owner has not decided
  const [shown, setShown] = useState<Shown>({ state: "idle" });
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const request = useRef(0);

  const toggle = (id: string) => setSelected(current => {
    const next = new Set(current); if (next.has(id)) next.delete(id); else if (next.size < MAX_SELECTED) next.add(id);
    return next;
  });

  async function show() {
    const mine = ++request.current;
    const chosen = ready.filter(entry => selected.has(entry.match_id));
    // Refuse from library metadata first so a mixed selection never reads a bundle.
    const guard = checkSinglePatch(chosen.map(entry => entry.patch));
    if (!guard.ok) { setShown({ state: "refused", message: refusalText(locale, guard.reason, guard.patches) }); return; }
    const lookup = replayPackForPatch(guard.patch);
    if (lookup.state === "needs_pack") { setShown({ state: "error", message: t(locale, `ยังไม่มีแพ็กข้อมูลแผนที่ของแพตช์ ${guard.patch}`, `No map pack for patch ${guard.patch}`) }); return; }
    const map = chooseMapCalibration(null, null, lookup.pack.map);
    if (!map.calibration) { setShown({ state: "error", message: t(locale, "ไม่มีค่าปรับแผนที่ของแพตช์นี้", "No map calibration for this patch") }); return; }
    setShown({ state: "loading" });
    try {
      const items: HeatItem[] = [];
      for (const entry of chosen) {
        const admitted = admitLibraryBundle(await openBundle(entry.match_id));
        if (!admitted.ok) throw new Error("bundle");
        items.push({ key: entry.match_id, patch: admitted.bundle.patch, heroId: replayEntryHero(entry), match: admitted.bundle.match });
      }
      if (mine !== request.current) return;
      const result = mergeMatches(items, map.calibration, { n: DEFAULT_GRID, flip });
      if (!result.ok) { setShown({ state: "refused", message: refusalText(locale, result.reason, result.patches) }); return; }
      const icons = replayIconsForPatch(guard.patch);
      setShown({ state: "ready", result, cal: map.calibration, mapUrl: icons.has("map:") ? iconResolver(icons)("map", "map") : null });
    } catch {
      if (mine === request.current) setShown({ state: "error", message: t(locale, "เปิดรีเพลย์ที่เลือกไม่ได้", "Could not open a selected replay") });
    }
  }

  useEffect(() => {
    if (shown.state !== "ready" || !canvas.current) return;
    const { result, mapUrl } = shown;
    const cv = canvas.current, ctx = cv.getContext("2d"); if (!ctx) return;
    let cancelled = false;
    const paint = (image: HTMLImageElement | null) => {
      if (cancelled) return;
      ctx.fillStyle = "#0b0f0d"; ctx.fillRect(0, 0, CANVAS, CANVAS);
      if (image) ctx.drawImage(image, 0, 0, CANVAS, CANVAS);
      const n = result.n, blurred = blurGrid(result.counts, n);
      let mx = 0; for (const v of blurred) if (v > mx) mx = v;
      const layer = document.createElement("canvas"); layer.width = layer.height = n;
      const lctx = layer.getContext("2d"); if (!lctx) return;
      const img = lctx.createImageData(n, n), px = img.data;
      for (let j = 0; j < n * n; j++) {
        const v = mx > 0 ? blurred[j]! / mx : 0; if (v < 0.02) continue;
        const s = Math.sqrt(v);
        px[j * 4] = 255; px[j * 4 + 1] = Math.round(120 + 115 * s); px[j * 4 + 2] = Math.round(30 + 150 * s * s); px[j * 4 + 3] = Math.round(70 + 175 * s);
      }
      lctx.putImageData(img, 0, 0);
      ctx.imageSmoothingEnabled = true; ctx.drawImage(layer, 0, 0, CANVAS, CANVAS);
      for (const pin of result.pins) {
        const x = (pin.cell[0] + 0.5) / n * CANVAS, y = (pin.cell[1] + 0.5) / n * CANVAS;
        ctx.beginPath(); ctx.arc(x, y, 5, 0, 7); ctx.fillStyle = "#ff3b3b"; ctx.fill();
        ctx.lineWidth = 1.5; ctx.strokeStyle = "#fff"; ctx.stroke();
      }
    };
    if (!mapUrl) { paint(null); return () => { cancelled = true; }; }
    const image = new Image(); image.onload = () => paint(image); image.onerror = () => paint(null); image.src = mapUrl;
    return () => { cancelled = true; };
  }, [shown]);

  const ownHeroMissing = (entry: ReplayLibraryEntry) => !replayEntryHero(entry);
  const openFromPin = (event: ReactMouseEvent<HTMLCanvasElement>) => {
    if (shown.state !== "ready" || !onOpenMatch) return;
    const box = event.currentTarget.getBoundingClientRect();
    const px = ((event.clientX - box.left) / box.width) * CANVAS, py = ((event.clientY - box.top) / box.height) * CANVAS;
    let best: { key: string; d: number } | null = null;
    for (const pin of shown.result.pins) {
      const d = Math.hypot((pin.cell[0] + 0.5) / shown.result.n * CANVAS - px, (pin.cell[1] + 0.5) / shown.result.n * CANVAS - py);
      if (d <= 10 && (!best || d < best.d)) best = { key: pin.key, d };
    }
    if (best) onOpenMatch(best.key);
  };

  return (
    <section className="analytics-heatmap" aria-label={t(locale, "แผนที่ความร้อนข้ามแมตช์", "Cross-match heatmap")}
      style={{ display: "grid", gridTemplateColumns: "minmax(220px, 300px) minmax(0, 1fr)", gap: 12, padding: 12, minHeight: 0, overflow: "auto" }}>
      <div style={{ display: "grid", gap: 8, alignContent: "start" }} hidden={!filterOpen} id="a01-heatmap-filter">
        <header style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
          <strong>{t(locale, "ฮีทแมปข้ามแมตช์ (แพตช์เดียว)", "Cross-match heatmap (one patch)")}</strong>
          {onClose && <button type="button" onClick={onClose}>{t(locale, "ปิด", "Close")}</button>}
        </header>
        <p role="note" style={{ margin: 0 }}>{HEATMAP_SOURCE_LABEL[locale]}</p>
        <p style={{ margin: 0, opacity: 0.8 }}>{t(locale, "แสดงเฉพาะฮีโร่ของคุณเอง การตายมาจากรายการตายใน match.json", "Own hero only. Deaths come from the match.json death records.")}</p>
        {ready.length === 0 && <p role="status">{t(locale, "ยังไม่มีรีเพลย์ที่พร้อมดู", "No replays are ready")}</p>}
        <ul style={{ listStyle: "none", margin: 0, padding: 0, display: "grid", gap: 4, maxHeight: 320, overflow: "auto" }}>
          {ready.map(entry => {
            const time = replayEntryTimeMs(entry), disabled = ownHeroMissing(entry);
            return (
              <li key={entry.match_id}>
                <label title={disabled ? t(locale, "ยังไม่ทราบฮีโร่ของคุณในแมตช์นี้", "Own hero unknown for this match") : undefined}>
                  <input type="checkbox" disabled={disabled} checked={selected.has(entry.match_id)} onChange={() => toggle(entry.match_id)} />{" "}
                  {time === null ? "—" : formatReplayMatchDate(time, locale, true)} · {entry.patch ?? t(locale, "ไม่ทราบแพตช์", "unknown patch")} · {(replayEntryHero(entry) ?? "—").replace("npc_dota_hero_", "")}
                </label>
              </li>
            );
          })}
        </ul>
        <label>
          <input type="checkbox" checked={flip} onChange={event => setFlip(event.currentTarget.checked)} />{" "}
          {t(locale, "หมุน 180° ให้ฐานตัวเองอยู่มุมเดียวกัน (โดยประมาณ)", "Rotate 180° so own base is one corner (approximate)")}
        </label>
        {flip && <p role="note" style={{ margin: 0, opacity: 0.8 }}>{t(locale, "โดยประมาณ: น้ำพุ Dire ย้ายใน 7.42 ตำแหน่งใหม่เป็นค่าประมาณ ยังคลาดเคลื่อนได้ราว 340 หน่วยโลก", "Approximate: the Dire fountain moved in 7.42 and its new position is an estimate; about 340 world units of mismatch remain.")}</p>}
        <button type="button" disabled={selected.size === 0 || shown.state === "loading"} onClick={() => void show()}>{t(locale, "แสดง", "Show")}</button>
        {shown.state === "loading" && <p role="status">{t(locale, "กำลังอ่านรีเพลย์ในเครื่อง", "Reading local replays")}</p>}
        {(shown.state === "refused" || shown.state === "error") && <p role="alert">{shown.message}</p>}
      </div>
      <div style={{ display: "grid", gap: 6, alignContent: "start", minWidth: 0 }}>
        {shown.state === "ready" ? <>
          {(() => {
            const chip = buildScopeChip({ matchCount: shown.result.used.length, leftOut: shown.result.skipped.length, patch: shown.result.patch, heroFilter: t(locale, "ฮีโร่ของฉันในแต่ละแมตช์", "my hero in each match") });
            return <p role="note" style={{ margin: 0, display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center" }}>
              <button type="button" className="a01-scope-chip" aria-expanded={filterOpen} aria-controls="a01-heatmap-filter" onClick={() => setFilterOpen(open => !open)}
                title={t(locale, "เปิดตัวกรอง", "Open the filter sheet")}>{t(locale, chip.text, chip.textEn)}{chip.leftOutText ? ` · ${chip.leftOutText}` : ""}</button>
              <span className="a01-source" data-source={SOURCE_REPLAY_FILE.id}>{t(locale, SOURCE_REPLAY_FILE.th, SOURCE_REPLAY_FILE.en)}</span>
              <strong>{HEATMAP_SOURCE_LABEL[locale]}</strong>
              {" · "}{t(locale, `${shown.result.pins.length} การตาย`, `${shown.result.pins.length} deaths`)}
              {shown.result.flip && ` · ${t(locale, "หมุน 180° (โดยประมาณ)", "rotated 180° (approximate)")}`}
            </p>;
          })()}
          {shown.result.skipped.length > 0 && <p role="status" style={{ margin: 0 }}>{t(locale, `ข้าม ${shown.result.skipped.length} แมตช์ (ไม่ทราบฮีโร่ของคุณ)`, `${shown.result.skipped.length} matches skipped (own hero unknown)`)}</p>}
          {shown.result.outside + shown.result.pinsOutside > 0 && <p role="status" style={{ margin: 0 }}>{t(locale, `จุดนอกแผนที่ ${shown.result.outside + shown.result.pinsOutside} จุดไม่ถูกวาด`, `${shown.result.outside + shown.result.pinsOutside} points outside the map were not drawn`)}</p>}
          <canvas ref={canvas} width={CANVAS} height={CANVAS} style={{ width: "100%", maxWidth: CANVAS, aspectRatio: "1 / 1", cursor: onOpenMatch ? "pointer" : undefined }} onClick={openFromPin}
            aria-label={t(locale, "ฮีทแมปและจุดตายรวมหลายแมตช์", "Merged heatmap and death pins across matches")} />
          <p style={{ margin: 0, opacity: 0.75 }}>{t(locale, "ค่าปรับแผนที่ 7.42 ยังไม่ได้ตรวจกับรีเพลย์ 7.42 ความคลาดเคลื่อนที่คาดไว้ราว 4 พิกเซล ห้ามอ้างว่าแม่นยำทางภาพ", "The 7.42 map calibration is not validated against a 7.42 replay (expected error about 4 px); do not read it as visually exact.")} {DEATH_PIN_SOURCE}</p>
          {onOpenMatch && <ul className="a01-heat-matches" style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexWrap: "wrap", gap: 6 }} aria-label={t(locale, "แมตช์ในแผนที่นี้", "Matches in this map")}>
            {shown.result.used.map(key => { const entry = entries.find(item => item.match_id === key); const time = entry ? replayEntryTimeMs(entry) : null;
              return <li key={key}><button type="button" onClick={() => onOpenMatch(key)}>{time === null ? key : formatReplayMatchDate(time, locale, true)} ›</button></li>; })}
          </ul>}
        </> : <>
          <p style={{ margin: 0, opacity: 0.8 }}>{HEATMAP_SOURCE_LABEL[locale]}</p>
          {ready.length === 0 && <p role="status" style={{ margin: 0 }}>{t(locale, "ยังไม่มีรีเพลย์ที่พร้อมดู แยกรีเพลย์ในแท็บแมตช์ก่อน", "No replay is ready yet. Parse a replay on the Matches section first.")}</p>}
        </>}
      </div>
    </section>
  );
}
