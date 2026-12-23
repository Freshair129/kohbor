import { useState, type ReactNode } from "react";
import type { Locale } from "../copy";
import { SourceBadge, StateNote } from "./AnalyticsFrame";
import type { ModuleDefinition, ModuleResult, Primitive } from "./visualModules.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
const num = (value: unknown, fallback = 0) => (typeof value === "number" && Number.isFinite(value) ? value : fallback);

function Shape({ primitive, index }: { primitive: Primitive; index: number }): ReactNode {
  const hue = `a01-hue-${primitive.hue ?? "plain"}`;
  const x = num(primitive.x);
  const y = num(primitive.y);
  const r = num(primitive.r, 0.012);
  switch (primitive.shape) {
    case "rect": return <rect key={index} className={hue} x={x} y={y} width={num(primitive.w)} height={num(primitive.h)} opacity={num(primitive.opacity, 1)} />;
    case "ring": return <circle key={index} className={`${hue} a01-ring`} cx={x} cy={y} r={r} />;
    case "circle": return <circle key={index} className={hue} cx={x} cy={y} r={r} />;
    case "diamond": return <polygon key={index} className={`${hue} a01-diamond`} points={`${x},${y - r * 1.3} ${x + r * 1.3},${y} ${x},${y + r * 1.3} ${x - r * 1.3},${y}`} />;
    case "square": return <rect key={index} className={`${hue} a01-square`} x={x - r} y={y - r} width={r * 2} height={r * 2} />;
    case "line": return <line key={index} className={hue} x1={num(primitive.x1)} y1={num(primitive.y1)} x2={num(primitive.x2)} y2={num(primitive.y2)} />;
    case "poly": {
      const points = (Array.isArray(primitive.points) ? primitive.points : []) as Array<[number, number]>;
      if (points.length === 0) return null;
      const area = [...points, [points[points.length - 1]![0], 0.5], [points[0]![0], 0.5]] as Array<[number, number]>;
      return <polygon key={index} className={hue} points={area.map(point => point.join(",")).join(" ")} />;
    }
    default: return null;
  }
}

export function GlyphFor({ shape }: { shape?: string }) {
  if (shape === "ring") return <svg viewBox="-1 -1 2 2" aria-hidden="true" className="a01-glyph"><circle r="0.6" fill="none" stroke="currentColor" strokeWidth="0.3" /></svg>;
  if (shape === "diamond") return <svg viewBox="-1 -1 2 2" aria-hidden="true" className="a01-glyph"><polygon points="0,-0.8 0.8,0 0,0.8 -0.8,0" fill="currentColor" /></svg>;
  if (shape === "square") return <svg viewBox="-1 -1 2 2" aria-hidden="true" className="a01-glyph"><rect x="-0.6" y="-0.6" width="1.2" height="1.2" fill="currentColor" /></svg>;
  return null;
}

/**
 * Draws one visual module result (UI-036). The figure reads only the module model; a missing field or a too-small sample
 * draws nothing and shows its reason. Every figure has a legend, a table view and the source badge.
 */
export function ModuleFigure({ locale, def, result, mapUrl = null, aspect = "map", caption, mark }: {
  locale: Locale; def: ModuleDefinition; result: ModuleResult; mapUrl?: string | null; aspect?: "map" | "strip"; caption?: string; mark?: "ring" | "diamond";
}) {
  const [table, setTable] = useState(false);
  const title = t(locale, def.th, def.en);
  const sub = caption ? <span className="a01-sub">{mark && <GlyphFor shape={mark} />}{caption}</span> : null;
  if (result.state !== "ok") {
    const hint = result.state === "small_sample"
      ? t(locale, "เลือกฮีโร่เพิ่มหรือขยายช่วงเวลาที่แถบเวลา", "Select more heroes or widen the time range on the scrubber")
      : t(locale, "ข้อมูลส่วนนี้ไม่อยู่ในรีเพลย์ ลองแมตช์อื่นหรือวิเคราะห์รีเพลย์ใหม่", "This data is not in the replay: try another match or re-parse it");
    return <section className="a01-module" data-module={def.id} data-state={result.state} data-mark={mark} data-sub={sub ? "true" : undefined}>
      <header><h3>{title}</h3>{sub}<SourceBadge locale={locale} /></header>
      <StateNote reason={result.reason} hint={hint} />
    </section>;
  }
  const model = result.model;
  const primitives = def.draw(model);
  const indexed = primitives.map((primitive, index) => ({ primitive, index }));
  const heat = indexed.filter(item => item.primitive.hue === "heat");
  const rest = indexed.filter(item => item.primitive.hue !== "heat");
  const blurId = `a01-blur-${def.id}-${mark ?? "all"}`;
  const legend = def.legend(model);
  const data = def.table(model);
  return <section className="a01-module" data-module={def.id} data-state="ok" data-mark={mark} data-sub={sub ? "true" : undefined}>
    <header><h3>{title}</h3>{sub}<SourceBadge locale={locale} />
      <button type="button" aria-pressed={table} onClick={() => setTable(on => !on)}>{table ? t(locale, "ดูภาพ", "Figure") : t(locale, "ตาราง", "Table")}</button>
    </header>
    {table ? <div className="a01-table-wrap"><table><thead><tr>{data.columns.map(column => <th key={column} scope="col">{column}</th>)}</tr></thead>
      <tbody>{data.rows.map((row, index) => <tr key={index}>{row.map((cell, cellIndex) => <td key={cellIndex}>{typeof cell === "number" ? cell : String(cell ?? "—")}</td>)}</tr>)}</tbody></table></div>
      : <svg className="a01-figure" data-aspect={aspect} viewBox="0 0 1 1" preserveAspectRatio={aspect === "map" ? "xMidYMid meet" : "none"} role="img" aria-label={title}>
        <rect width="1" height="1" className="a01-figure-bg" />
        {aspect === "map" && mapUrl && <image href={mapUrl} width="1" height="1" opacity="0.85" />}
        <defs><filter id={blurId} x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="0.0075" /></filter></defs>
        {heat.length > 0 && <g className="a01-heat-layer" filter={`url(#${blurId})`}>{heat.map(({ primitive, index }) => Shape({ primitive, index }))}</g>}
        {rest.map(({ primitive, index }) => Shape({ primitive, index }))}
      </svg>}
    <ul className="a01-legend" aria-label={t(locale, "คำอธิบายสัญลักษณ์", "Legend")}>
      {legend.map(item => <li key={item.id}><GlyphFor shape={item.shape} /><span>{t(locale, item.th, item.en)}</span></li>)}
    </ul>
  </section>;
}
