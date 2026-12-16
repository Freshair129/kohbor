import { useMemo, useState } from "react";
import type { Locale } from "../copy";
import { BUNDLED, replayMapUrlForPatch } from "../replay/bundledIcons";
import { iconResolver } from "../replay/matchBundle";
import type { MatchBundle } from "../replay/matchBundle";
import { StateNote, SourceBadge, clockText } from "./AnalyticsFrame";
import { ModuleFigure } from "./ModuleFigure";
import { MatchSummaryTab, SupportPurchases, type KnowledgeDigest, type SummaryBlockId } from "./knowledge";
import {
  GRAPH_DEFS, LOG_EVENT_KINDS, buildEventLog, buildGraph, buildKillsTable, buildLeadSeries, buildScoreboardAt, filterEventLog,
  type LogEventKind,
} from "./matchPageModel.mjs";
import {
  ADVANTAGE_RIVER, DEATH_KILL_MAP, MOVEMENT_HEATMAP, OBJECTIVE_STRIP, TIME_BRUSHED_HEATMAP, VISION_MAP, runModule,
  type ModuleData, type ModuleDefinition, type ModuleFilters,
} from "./visualModules.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
const heroIcon = iconResolver(BUNDLED.icons);
// The lane cards, readings and personal average moved to the Lanes tab when it opened (UI-021 transition rule); the hero cards keep each hero's own lane result.
const OVERVIEW_BLOCKS: ReadonlySet<SummaryBlockId> = new Set(["header", "cards", "advantage", "buildings", "draft", "teamfights", "objectives"]);

export interface TabContext {
  locale: Locale;
  bundle: MatchBundle;
  digest: KnowledgeDigest | null;
  loading: boolean;
  time: number;
  onSeek: (seconds: number) => void;
  onOpenInPlayback: (seconds: number) => void;
  range: [number, number] | null;
  ownHeroId: string | null;
  selectedHeroIds: readonly string[];
  onSelectHero: (id: string) => void;
  calibration: ModuleData["calibration"];
}

export function moduleData(ctx: TabContext): ModuleData {
  return { match: ctx.bundle.match, world: ctx.bundle.world, calibration: ctx.calibration, patch: ctx.bundle.patch, digest: ctx.digest ?? undefined, durationSeconds: ctx.bundle.durationS, ownHeroId: ctx.ownHeroId };
}
export function filtersFor(ctx: TabContext, heroIds: readonly string[] | null, range: [number, number] | null = ctx.range): Partial<ModuleFilters> {
  return { patch: ctx.bundle.patch, heroIds: heroIds ? [...heroIds] : null, range };
}
export const figure = (ctx: TabContext, def: ModuleDefinition, heroIds: readonly string[] | null, aspect: "map" | "strip" = "map", caption?: string, mark?: "ring" | "diamond") => (
  <ModuleFigure key={`${def.id}-${caption ?? ""}`} locale={ctx.locale} def={def} aspect={aspect} caption={caption} mark={mark}
    mapUrl={aspect === "map" ? replayMapUrlForPatch(ctx.bundle.patch) : null}
    result={runModule(def, moduleData(ctx), filtersFor(ctx, heroIds))} />
);

export const heroName = (digest: KnowledgeDigest | null, id: string | null) => (id ? ((digest?.heroes ?? []).find(hero => hero.id === id)?.hero ?? id.replace("npc_dota_hero_", "")) : "—");
export const sideName = (side: string) => (side === "dire" ? "Dire" : "Radiant");

export function Pending({ ctx }: { ctx: TabContext }) {
  if (ctx.loading) return <StateNote reason={t(ctx.locale, "กำลังอ่านข้อมูลแมตช์…", "Reading match data…")} />;
  return <StateNote reason={t(ctx.locale, "ยังไม่มีสรุปแมตช์ของรีเพลย์นี้ (กำลังแยกข้อมูลหรือแยกไม่สำเร็จ)", "No digest for this replay yet (still parsing or parsing failed)")} />;
}

/** Net-worth and experience lead per minute with kill marks. A minute without all ten heroes is a gap. */
function LeadChart({ ctx, kind }: { ctx: TabContext; kind: "nw" | "xp" }) {
  const lead = useMemo(() => buildLeadSeries(ctx.digest), [ctx.digest]);
  const rows = lead[kind];
  const title = kind === "nw" ? t(ctx.locale, "ส่วนต่างมูลค่าสุทธิ (Radiant − Dire)", "Net-worth lead (Radiant − Dire)") : t(ctx.locale, "ส่วนต่างค่าประสบการณ์ (Radiant − Dire)", "Experience lead (Radiant − Dire)");
  const known = rows.filter(row => row.lead !== null);
  if (lead.state !== "available" || known.length === 0) return <section className="a01-module"><header><h3>{title}</h3><SourceBadge locale={ctx.locale} /></header><StateNote reason={lead.reason ?? t(ctx.locale, "ไม่มีค่าครบทั้ง 10 ฮีโร่", "No minute has all ten heroes")} /></section>;
  const max = Math.max(1, ...known.map(row => Math.abs(row.lead as number)));
  const minutes = rows.map(row => row.minute);
  const lo = Math.min(...minutes), hi = Math.max(...minutes), span = Math.max(1, hi - lo);
  const x = (minute: number) => ((minute - lo) / span) * 600;
  const y = (value: number) => 70 - (value / max) * 62;
  const segments: Array<Array<[number, number]>> = [[]];
  for (const row of rows) { if (row.lead === null) { if (segments[segments.length - 1]!.length) segments.push([]); } else segments[segments.length - 1]!.push([x(row.minute), y(row.lead)]); }
  const kills = (ctx.digest?.deaths ?? []).map(death => death.time_s).filter((value): value is number => typeof value === "number");
  return <section className="a01-module" data-module={`lead-${kind}`}>
    <header><h3>{title}</h3><SourceBadge locale={ctx.locale} /></header>
    <svg className="a01-line-chart" viewBox="0 0 600 140" role="img" aria-label={title}>
      <line x1="0" x2="600" y1="70" y2="70" className="a01-axis" />
      {segments.filter(segment => segment.length > 0).map((segment, index) => <polyline key={index} className="a01-line" points={segment.map(point => point.join(",")).join(" ")} fill="none" />)}
      {kills.map((seconds, index) => { const px = x(seconds / 60); return px >= 0 && px <= 600 ? <path key={index} className="a01-mark" d={`M${px - 3},132 L${px + 3},132 L${px},126 Z`} /> : null; })}
      {known.map(row => <circle key={row.minute} className="a01-hit" cx={x(row.minute)} cy={y(row.lead as number)} r="6" onClick={() => ctx.onSeek(row.minute * 60)}><title>{`${row.minute}m · ${row.lead}`}</title></circle>)}
    </svg>
    <ul className="a01-legend"><li>{t(ctx.locale, "เหนือเส้นกลาง = Radiant นำ · ใต้เส้น = Dire นำ · ▲ = การสังหาร · ช่องว่าง = นาทีที่ฮีโร่ไม่ครบ 10 คน", "Above the line = Radiant leads · below = Dire leads · ▲ = a kill · gap = minute without all ten heroes")}</li></ul>
  </section>;
}

export function OverviewTab({ ctx }: { ctx: TabContext }) {
  const own = ctx.ownHeroId ? [ctx.ownHeroId] : null;
  return <div className="a01-tab a01-overview">
    <MatchSummaryTab digest={ctx.digest} loading={ctx.loading} onSeek={ctx.onSeek} ownHeroId={ctx.ownHeroId} matchData={ctx.bundle.match}
      mapCalibration={ctx.calibration as never} show={OVERVIEW_BLOCKS} />
    {ctx.digest ? <>
      <div className="a01-grid">
        <LeadChart ctx={ctx} kind="nw" />
        <LeadChart ctx={ctx} kind="xp" />
      </div>
      {figure(ctx, ADVANTAGE_RIVER, null, "strip")}
      {figure(ctx, OBJECTIVE_STRIP, null, "strip")}
      <ScoreboardTable ctx={ctx} view="standard" compact />
      {own ? figure(ctx, MOVEMENT_HEATMAP, own, "map", t(ctx.locale, "แผนที่การเคลื่อนที่ของฮีโร่ฉัน", "My hero's movement")) : <section className="a01-module"><StateNote reason={t(ctx.locale, "ยังไม่ทราบฮีโร่ของฉันในแมตช์นี้ จึงไม่แสดงแผนที่การเคลื่อนที่", "Own hero unknown for this match, so no movement map")} /></section>}
    </> : <Pending ctx={ctx} />}
  </div>;
}

type Metric = { value: number | null; reason?: string | null; final?: boolean };
const cell = (metric: Metric | undefined, locale: Locale) => {
  if (!metric || metric.value === null || metric.value === undefined) return <td className="a01-unknown" title={metric?.reason ?? undefined}>—</td>;
  return <td title={metric.final ? t(locale, "ค่าสุดท้าย ไม่ใช่ค่า ณ เวลานี้", "Final value, not the value at this time") : undefined}>
    {Math.round(metric.value).toLocaleString()}{metric.final && <sup className="a01-final">{t(locale, "สุดท้าย", "final")}</sup>}</td>;
};

function ScoreboardTable({ ctx, view, compact = false }: { ctx: TabContext; view: "standard" | "damage"; compact?: boolean }) {
  const board = useMemo(() => buildScoreboardAt(ctx.digest, ctx.time), [ctx.digest, ctx.time]);
  const { locale } = ctx;
  return <section className="a01-module a01-scoreboards" data-view={view}>
    <header><h3>{t(locale, "ตารางคะแนน", "Scoreboard")} · {clockText(ctx.time)}</h3><SourceBadge locale={locale} /></header>
    {(["radiant", "dire"] as const).map(side => <div key={side} className="a01-table-wrap"><table data-side={side}>
      <caption>{sideName(side)}</caption>
      <thead><tr><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th>
        {view === "standard" ? <><th scope="col">Lv</th><th scope="col">K/D/A</th><th scope="col">NW</th><th scope="col">LH/DN</th><th scope="col">GPM</th>{!compact && <th scope="col">{t(locale, "ไอเท็ม", "Items")}</th>}</>
          : <><th scope="col">{t(locale, "ดาเมจใส่ฮีโร่", "Hero damage")}</th><th scope="col">{t(locale, "ดาเมจที่ได้รับ", "Damage received")}</th><th scope="col">{t(locale, "ทองที่เสียจากการตาย", "Death loss")}</th></>}
      </tr></thead>
      <tbody>{board[side].rows.map((row: any) => <tr key={row.heroId ?? row.slot} data-selected={ctx.selectedHeroIds.includes(row.heroId ?? "")} onClick={() => row.heroId && ctx.onSelectHero(row.heroId)}>
        <th scope="row"><img src={heroIcon("hero", (row.heroId ?? "").replace("npc_dota_hero_", ""))} alt="" aria-hidden="true" />{heroName(ctx.digest, row.heroId)}</th>
        {view === "standard" ? <>
          {cell(row.standard.level, locale)}
          <td title={row.standard.kda.final ? t(locale, "ค่าสุดท้าย", "Final") : undefined}>{["k", "d", "a"].map(k => row.standard.kda[k].value ?? "—").join(" / ")}{row.standard.kda.final && <sup className="a01-final">{t(locale, "สุดท้าย", "final")}</sup>}</td>
          {cell(row.standard.netWorth, locale)}
          <td>{row.standard.lastHits.value ?? "—"} / {row.standard.denies.value ?? "—"}{row.standard.lastHits.final && <sup className="a01-final">{t(locale, "สุดท้าย", "final")}</sup>}</td>
          {cell(row.standard.gpm, locale)}
          {!compact && <td>{!row.standard.items.known ? <span className="a01-unknown" title={row.standard.items.reason ?? undefined}>—</span> : row.standard.items.rows.length === 0 ? t(locale, "ไม่มีไอเท็ม", "No items")
            : <ul className="a01-items">{row.standard.items.rows.map((item: { id: string; iconName: string | null; purchaseMinute: number | null }, index: number) => <li key={index} title={item.id}><img src={heroIcon("item", item.iconName ?? item.id)} alt={item.id} />{item.purchaseMinute !== null && <small>{item.purchaseMinute}m</small>}</li>)}</ul>}</td>}
        </> : <>{cell(row.damage.dealt, locale)}{cell(row.damage.received, locale)}{cell(row.damage.deathLoss, locale)}</>}
      </tr>)}
        <tr className="a01-total"><th scope="row">{t(locale, "รวมทีม", "Team")}</th>
          {view === "standard" ? <><td />
            <td>{[board[side].totals.kills, board[side].totals.deaths, board[side].totals.assists].map(m => m.value ?? "—").join(" / ")}</td>
            {cell(board[side].totals.netWorth, locale)}<td /><td />{!compact && <td />}</>
            : <>{cell(board[side].totals.heroDamage, locale)}<td /><td /></>}
        </tr>
      </tbody></table></div>)}
    {board.atEnd ? null : <p className="a01-caption">{t(locale, "ค่าที่มีป้าย “สุดท้าย” เป็นค่าตอนจบแมตช์ ไม่ใช่ค่า ณ เวลานี้ และไม่ถูกประมาณ", "Values marked “final” are end-of-match figures, not values at this time, and are never extrapolated")}</p>}
  </section>;
}

export function ScoreboardTab({ ctx }: { ctx: TabContext }) {
  const [view, setView] = useState<"standard" | "damage" | "support">("standard");
  const { locale } = ctx;
  if (!ctx.digest) return <div className="a01-tab"><Pending ctx={ctx} /></div>;
  return <div className="a01-tab">
    <div className="a01-toolbar"><div className="a01-seg" role="group" aria-label={t(locale, "มุมมองตาราง", "Table view")}>
      {(["standard", "damage", "support"] as const).map(id => <button key={id} type="button" aria-pressed={view === id} onClick={() => setView(id)}>
        {id === "standard" ? t(locale, "มาตรฐาน", "Standard") : id === "damage" ? t(locale, "ดาเมจ", "Damage") : t(locale, "ซัพพอร์ต", "Support")}</button>)}
    </div></div>
    {view === "support" ? <SupportPurchases digest={ctx.digest} /> : <ScoreboardTable ctx={ctx} view={view} />}
    <p className="a01-caption">{t(locale, "คอลัมน์ที่ไบนารีรีเพลย์ไม่มี (ดาเมจอาคาร การรักษา บัฟ ส่วนร่วมการสังหาร) ยังไม่แสดงในช่วงนี้", "Columns the replay does not carry (building damage, healing, buffs, kill contribution) are not shown in this phase")}</p>
  </div>;
}

const KIND_TEXT: Record<LogEventKind, [string, string]> = {
  kill: ["สังหารฮีโร่", "Hero kill"], building: ["อาคาร", "Building"], roshan: ["Roshan", "Roshan"], tormentor: ["Tormentor", "Tormentor"], rune: ["รูน", "Rune"],
};

export function LogTab({ ctx }: { ctx: TabContext }) {
  const [view, setView] = useState<"events" | "kills">("events");
  const [kinds, setKinds] = useState<ReadonlySet<LogEventKind>>(() => new Set(LOG_EVENT_KINDS));
  const { locale } = ctx;
  const log = useMemo(() => buildEventLog(ctx.digest), [ctx.digest]);
  const kills = useMemo(() => buildKillsTable(ctx.digest), [ctx.digest]);
  if (!ctx.digest) return <div className="a01-tab"><Pending ctx={ctx} /></div>;
  const allTen = ctx.selectedHeroIds.length === 0 || ctx.selectedHeroIds.length >= 10;
  const shown = filterEventLog(log.events, { kinds: [...kinds], heroIds: allTen ? null : ctx.selectedHeroIds });
  const toggle = (kind: LogEventKind) => setKinds(current => { const next = new Set(current); if (next.has(kind)) next.delete(kind); else next.add(kind); return next; });
  const who = (id: string | null | undefined) => (id === "other" ? t(locale, "อื่น ๆ", "Other") : id ? heroName(ctx.digest, id) : t(locale, "— ไม่ทราบ", "— unknown"));
  return <div className="a01-tab">
    <div className="a01-toolbar"><div className="a01-seg" role="group" aria-label={t(locale, "มุมมองบันทึก", "Log view")}>
      <button type="button" aria-pressed={view === "events"} onClick={() => setView("events")}>{t(locale, "เหตุการณ์", "Events")}</button>
      <button type="button" aria-pressed={view === "kills"} onClick={() => setView("kills")}>{t(locale, "ใครฆ่าใคร", "Kills")}</button>
    </div></div>
    {view === "events" ? <section className="a01-module" data-module="log-events">
      <header><h3>{t(locale, "บันทึกเหตุการณ์", "Event log")}</h3><SourceBadge locale={locale} /></header>
      <div className="a01-seg a01-seg-multi" role="group" aria-label={t(locale, "ชนิดเหตุการณ์", "Event kinds")}>
        {LOG_EVENT_KINDS.map(kind => <button key={kind} type="button" aria-pressed={kinds.has(kind)} onClick={() => toggle(kind)}>{t(locale, KIND_TEXT[kind][0], KIND_TEXT[kind][1])}</button>)}
      </div>
      {log.reason && <StateNote reason={log.reason} />}
      {log.withoutTime > 0 && <p className="a01-caption">{t(locale, `${log.withoutTime} เหตุการณ์ไม่มีเวลา จึงไม่ถูกจัดลำดับ`, `${log.withoutTime} events have no time and are left out of the order`)}</p>}
      {!allTen && <p className="a01-caption">{t(locale, "กรองตามฮีโร่ที่เลือก (การสังหารที่ผู้ฆ่าหรือเหยื่อเป็นฮีโร่ที่เลือก)", "Filtered by the selected heroes (kills where the killer or the victim is selected)")}</p>}
      {shown.length === 0 ? <StateNote reason={t(locale, "ไม่มีเหตุการณ์ตามตัวกรองนี้", "No events match this filter")} /> : <ol className="a01-events">
        {shown.map((event, index) => <li key={`${event.kind}-${event.time}-${index}`} data-kind={event.kind}>
          <button type="button" onClick={() => ctx.onSeek(event.time)} title={t(locale, "ย้ายแถบเวลา", "Move the scrubber")}>{clockText(event.time)}</button>
          <span className="a01-kind">{t(locale, KIND_TEXT[event.kind][0], KIND_TEXT[event.kind][1])}</span>
          <span>{event.kind === "kill" ? `${who(event.actor)} → ${who(event.victim)}` : (event.name ?? "—")}{event.kind === "rune" && event.actor ? ` · ${who(event.actor)}` : ""}</span>
          <button type="button" className="a01-link" onClick={() => ctx.onOpenInPlayback(event.time)}>{t(locale, "เปิดใน Playback", "Open in Playback")}</button>
        </li>)}
      </ol>}
      <p className="a01-caption">{t(locale, "ไอเท็ม บายแบ็ก หยุดเกม และแชตไม่แสดงในช่วงนี้ และไม่อ่านแชตหรือชื่อผู้เล่นอื่น", "Items, buybacks, pauses and chat are not shown in this phase; other players' chat and names are never read")}</p>
    </section> : <section className="a01-module a01-kills" data-module="log-kills">
      <header><h3>{t(locale, "ใครฆ่าใคร", "Killer by victim")}</h3><SourceBadge locale={locale} /></header>
      {kills.state === "unknown" ? <StateNote reason={kills.reason ?? "—"} /> : <div className="a01-table-wrap"><table>
        <thead><tr><th scope="col">{t(locale, "ผู้ฆ่า ↓ / เหยื่อ →", "Killer ↓ / victim →")}</th>{kills.columns.map((column: { heroId: string; hero: string | null; side: string }) => <th key={column.heroId} scope="col" data-side={column.side} title={column.hero ?? column.heroId}>
          <img src={heroIcon("hero", column.heroId.replace("npc_dota_hero_", ""))} alt={column.hero ?? column.heroId} /></th>)}<th scope="col">Σ</th></tr></thead>
        <tbody>{kills.rows.map((row: { key: string; label: string; total: number; shaded: Record<string, { count: number; level: number }> }) => <tr key={row.key}>
          <th scope="row">{row.key === "other" ? t(locale, "อื่น ๆ", "Other") : row.key === "unknown" ? t(locale, "— ไม่ทราบผู้ฆ่า", "— unknown killer") : row.label}</th>
          {kills.columns.map((column: { heroId: string }) => { const entry = row.shaded[column.heroId]!; return <td key={column.heroId} className="a01-heat-cell" data-level={entry.level}>{entry.count}</td>; })}
          <td>{row.total}</td></tr>)}</tbody></table></div>}
      <p className="a01-caption">{t(locale, "สีเดียว ยิ่งเข้มยิ่งฆ่ามาก · ตัวเลขในช่องคือจำนวนจริง · ผู้ฆ่าที่ไม่ใช่ฮีโร่จัดเป็น “อื่น ๆ”", "One hue, darker = more kills · the number in each cell is the count · non-hero killers are grouped under “Other”")}</p>
    </section>}
  </div>;
}

export function GraphsTab({ ctx }: { ctx: TabContext }) {
  const [graphId, setGraphId] = useState("nw");
  const [mode, setMode] = useState<"teams" | "heroes">("teams");
  const [table, setTable] = useState(false);
  const { locale } = ctx;
  const graph = useMemo(() => buildGraph(ctx.digest, graphId), [ctx.digest, graphId]);
  if (!ctx.digest) return <div className="a01-tab"><Pending ctx={ctx} /></div>;
  const ownSide = (ctx.digest.heroes ?? []).find(hero => hero.id === ctx.ownHeroId)?.side ?? null;
  const chosen = graph.series.filter((item: { heroId: string }) => ctx.selectedHeroIds.length === 0 || ctx.selectedHeroIds.includes(item.heroId));
  const panelGroups = mode === "teams"
    ? (["radiant", "dire"] as const).map(side => ({ key: side, title: sideName(side), series: chosen.filter((item: { side: string }) => item.side === side) })).filter(group => group.series.length > 0)
    : chosen.map((item: { heroId: string; hero: string }) => ({ key: item.heroId, title: heroName(ctx.digest, item.heroId), series: [item] }));
  const hi = Math.max(1, graph.maxValue), hiMin = Math.max(1, graph.maxMinute);
  return <div className="a01-tab">
    <div className="a01-toolbar">
      <div className="a01-seg" role="group" aria-label={t(locale, "เลือกกราฟ", "Choose graph")}>
        {GRAPH_DEFS.map(def => <button key={def.id} type="button" aria-pressed={graphId === def.id} onClick={() => setGraphId(def.id)}>{t(locale, def.th, def.en)}</button>)}
      </div>
      <div className="a01-seg" role="group" aria-label={t(locale, "เปรียบเทียบ", "Compare")}>
        <button type="button" aria-pressed={mode === "teams"} onClick={() => setMode("teams")}>{t(locale, "แผงต่อทีม", "Panel per team")}</button>
        <button type="button" aria-pressed={mode === "heroes"} onClick={() => setMode("heroes")}>{t(locale, "แผงต่อฮีโร่", "Panel per hero")}</button>
        <button type="button" aria-pressed={table} onClick={() => setTable(on => !on)}>{t(locale, "ตาราง", "Table")}</button>
      </div>
    </div>
    {graph.state !== "available" ? <section className="a01-module"><header><h3>{t(locale, graph.def?.th ?? "", graph.def?.en ?? "")}</h3><SourceBadge locale={locale} /></header>
      <StateNote reason={`${t(locale, "ไม่มีกราฟนี้ในรีเพลย์นี้", "This graph is not available for this replay")} · ${graph.reason ?? ""}`} /></section>
      : table ? <section className="a01-module"><div className="a01-table-wrap"><table><thead><tr><th scope="col">{t(locale, "นาที", "Minute")}</th>{chosen.map((item: { heroId: string }) => <th key={item.heroId} scope="col">{heroName(ctx.digest, item.heroId)}</th>)}</tr></thead>
        <tbody>{Array.from({ length: graph.maxMinute + 1 }, (_, minute) => <tr key={minute}><th scope="row">{minute}</th>{chosen.map((item: { heroId: string; points: Array<{ minute: number; value: number | null }> }) => { const point = item.points.find(p => p.minute === minute); return <td key={item.heroId} className={point?.value == null ? "a01-unknown" : undefined}>{point?.value ?? "—"}</td>; })}</tr>)}</tbody></table></div></section>
        : <div className="a01-grid">{panelGroups.map((group: { key: string; title: string; series: any[] }) => <section key={group.key} className="a01-module" data-module={`graph-${graphId}`}>
          <header><h3>{group.title}</h3><SourceBadge locale={locale} /></header>
          <svg className="a01-line-chart" viewBox="0 0 600 220" role="img" aria-label={`${group.title} · ${t(locale, graph.def.th, graph.def.en)}`}
            onClick={event => { const box = event.currentTarget.getBoundingClientRect(); ctx.onSeek(Math.round(((event.clientX - box.left) / box.width) * hiMin) * 60); }}>
            <line x1="0" x2="600" y1="210" y2="210" className="a01-axis" />
            {group.series.map((item: { heroId: string; side: string; points: Array<{ minute: number; value: number | null }>; known: boolean }) => {
              if (!item.known) return null;
              const segments: Array<Array<string>> = [[]];
              for (const point of item.points) { if (point.value === null) { if (segments[segments.length - 1]!.length) segments.push([]); } else segments[segments.length - 1]!.push(`${(point.minute / hiMin) * 600},${210 - (point.value / hi) * 200}`); }
              const enemy = ownSide !== null ? item.side !== ownSide : item.side === "dire";
              return segments.filter(segment => segment.length > 0).map((segment, index) => <polyline key={`${item.heroId}-${index}`} fill="none" className={`a01-line ${enemy ? "a01-line-enemy" : "a01-line-ally"}`} points={segment.join(" ")} />);
            })}
            <line x1={(ctx.time / 60 / hiMin) * 600} x2={(ctx.time / 60 / hiMin) * 600} y1="0" y2="210" className="a01-cursor" />
          </svg>
          <ul className="a01-legend">{group.series.map((item: { heroId: string; side: string; known: boolean; reason: string | null }) => {
            const enemy = ownSide !== null ? item.side !== ownSide : item.side === "dire";
            return <li key={item.heroId} data-known={item.known}><span aria-hidden="true">{enemy ? "◆" : "○"}</span>{heroName(ctx.digest, item.heroId)}{!item.known && <em> — {item.reason}</em>}</li>;
          })}</ul>
        </section>)}</div>}
    <p className="a01-caption">{t(locale, "ช่องว่างในเส้นคือนาทีที่ไม่มีตัวอย่าง ไม่ใช่ศูนย์ · ○ = ฝั่งฉัน (หรือ Radiant ถ้ายังไม่ทราบ) · ◆ = ฝั่งศัตรู · ยังไม่แสดงการรักษา ความสูญเสีย APM โอกาสชนะ และคะแนนประสิทธิภาพ", "A gap is a minute with no sample, never zero · ○ = my side (Radiant when unknown) · ◆ = enemy · healing, losses, APM, win probability and performance score are not shown")}</p>
  </div>;
}

const LAYERS = [
  { id: "movement", th: "การเคลื่อนที่", en: "Movement" },
  { id: "deaths", th: "ตายและสังหาร", en: "Deaths and kills" },
  { id: "vision", th: "วิชั่น", en: "Vision" },
  { id: "objectives", th: "เป้าหมาย", en: "Objectives" },
] as const;

export function MapsTab({ ctx }: { ctx: TabContext }) {
  const [layer, setLayer] = useState<(typeof LAYERS)[number]["id"]>("movement");
  const [two, setTwo] = useState(true);
  const { locale } = ctx;
  const digestHeroes = ctx.digest?.heroes ?? [];
  const bundleHeroes = (Array.isArray(ctx.bundle.match.heroes) ? ctx.bundle.match.heroes : []) as Array<{ id?: unknown; team?: unknown }>;
  const roster: Array<{ id: string; side: "radiant" | "dire" }> = digestHeroes.length > 0
    ? digestHeroes.map(hero => ({ id: hero.id, side: hero.side as "radiant" | "dire" }))
    : bundleHeroes.flatMap(hero => (typeof hero.id === "string" && (hero.team === 2 || hero.team === 3) ? [{ id: hero.id, side: hero.team === 2 ? "radiant" as const : "dire" as const }] : []));
  // A team with none of its heroes selected shows the whole team instead of an empty map.
  const pick = (side: "radiant" | "dire") => {
    const team = roster.filter(hero => hero.side === side).map(hero => hero.id);
    const chosen = team.filter(id => ctx.selectedHeroIds.length === 0 || ctx.selectedHeroIds.includes(id));
    return chosen.length > 0 ? { ids: chosen, team: team.length, whole: false } : { ids: team, team: team.length, whole: true };
  };
  const scope = (side: "radiant" | "dire") => {
    const { ids, team, whole } = pick(side);
    if (whole) return t(locale, "ทั้งทีม (ไม่ได้เลือกฮีโร่)", "Whole team (none selected)");
    if (ids.length === 1) return heroName(ctx.digest, ids[0]!);
    return ids.length >= team ? t(locale, "ทั้งทีม", "Whole team") : t(locale, `${ids.length} ฮีโร่`, `${ids.length} heroes`);
  };
  const selected = ctx.selectedHeroIds.length === 0 ? null : [...ctx.selectedHeroIds];
  const def = layer === "movement" ? (ctx.range ? TIME_BRUSHED_HEATMAP : MOVEMENT_HEATMAP) : layer === "deaths" ? DEATH_KILL_MAP : layer === "vision" ? VISION_MAP : OBJECTIVE_STRIP;
  const canSplit = layer === "movement" || layer === "deaths";
  const perTeam = two && canSplit;
  const buildings = (ctx.digest?.objectives?.buildings ?? []) as Array<{ name?: string; team?: string; destroyed?: boolean | null; destroyed_at_s?: number }>;
  return <div className="a01-tab a01-maps" data-fill={layer !== "objectives"}>
    <div className="a01-toolbar">
      <div className="a01-seg" role="group" aria-label={t(locale, "เลเยอร์แผนที่", "Map layer")}>
        {LAYERS.map(item => <button key={item.id} type="button" aria-pressed={layer === item.id} onClick={() => setLayer(item.id)}>{t(locale, item.th, item.en)}</button>)}
      </div>
      <div className="a01-seg" role="group" aria-label={t(locale, "จัดวางแผนที่", "Map arrangement")}>
        <button type="button" aria-pressed={perTeam} disabled={!canSplit} onClick={() => setTwo(on => !on)}
          title={canSplit ? undefined : t(locale, "ใช้ได้กับเลเยอร์การเคลื่อนที่และตายและสังหาร", "Available for the movement and deaths layers")}>{t(locale, "สองแผนที่ (ต่อทีม)", "Two maps (per team)")}</button>
      </div>
      <span className="a01-range">{ctx.range ? t(locale, `ช่วงเวลา ${clockText(ctx.range[0])}–${clockText(ctx.range[1])}`, `Range ${clockText(ctx.range[0])}–${clockText(ctx.range[1])}`) : t(locale, "ทั้งแมตช์ · ลากช่วงเวลาที่แถบเวลาเพื่อจำกัด", "Whole match · brush a range on the scrubber to limit")}</span>
    </div>
    <div className="a01-grid a01-figures" data-count={perTeam ? 2 : 1}>
      {perTeam ? (["radiant", "dire"] as const).map(side => figure(ctx, def, pick(side).ids, "map", `${sideName(side)} · ${scope(side)}`, side === "radiant" ? "ring" : "diamond"))
        : figure(ctx, def, selected, layer === "objectives" ? "strip" : "map")}
    </div>
    {layer === "objectives" && <section className="a01-module"><header><h3>{t(locale, "สถานะอาคาร ณ เวลาที่เลือก", "Buildings at the scrubbed time")} · {clockText(ctx.time)}</h3><SourceBadge locale={locale} /></header>
      {buildings.length === 0 ? <StateNote reason={t(locale, "ไม่มีข้อมูลอาคารในรีเพลย์นี้", "No building data in this replay")} /> : <ul className="a01-events">
        {buildings.map((building, index) => <li key={index}><span>{building.name ?? "—"}</span><span>{building.destroyed === true && typeof building.destroyed_at_s === "number" ? (building.destroyed_at_s <= ctx.time ? t(locale, `ถูกทำลาย ${clockText(building.destroyed_at_s)}`, `destroyed ${clockText(building.destroyed_at_s)}`) : t(locale, "ยังอยู่", "standing")) : building.destroyed === false ? t(locale, "ไม่ถูกทำลาย", "not destroyed") : "— ไม่ทราบ"}</span></li>)}</ul>}
    </section>}
    <p className="a01-caption">{t(locale, "ฝั่งแสดงด้วยรูปทรง (วงแหวน = ฝั่งฉัน, เพชร = ศัตรู) ไม่ใช้สีอย่างเดียว · เลเยอร์ Runes, Farm และ Fights ยังไม่เปิด", "Side is shown by shape (ring = my side, diamond = enemy), never colour alone · Runes, Farm and Fights layers are not open yet")}</p>
  </div>;
}
