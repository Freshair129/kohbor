import { useMemo, useState, type ReactNode } from "react";
import type { Locale } from "../copy";
import { BUNDLED, replayMapUrlForPatch } from "../replay/bundledIcons";
import { iconResolver } from "../replay/matchBundle";
import { SourceBadge, StateNote, clockText } from "./AnalyticsFrame";
import { GlyphFor, ModuleFigure } from "./ModuleFigure";
import { LaneCards } from "./knowledge";
import { Pending, filtersFor, moduleData, sideName, type TabContext } from "./MatchTabs";
import {
  LANE_IDS, LANE_TEXT, UNKNOWN_MARK, abilityTable, buildAbilitySummary, buildItemSummary, buildLaneSummary, buildPurchaseTimeline, defaultLane, gameClock,
  itemSummaryTable, laneMembers, laneRange, laneSummaryTable, purchaseTimelineTable,
  type BuildsView, type HeldItem, type LaneCard, type LaneHeroRow, type LaneId, type LanesView, type Metric, type Side, type TableData, type TimelineEvent,
} from "./buildsLanesModel.mjs";
import { TIME_BRUSHED_HEATMAP, runModule } from "./visualModules.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
export const icons = iconResolver(BUNDLED.icons);
export const heroPortrait = (id: string) => icons("hero", id.replace("npc_dota_hero_", ""));

/** Ally = ring, enemy = diamond. With the own side unknown the shapes follow the Graphs convention: Radiant ring, Dire diamond. */
const shapeFor = (side: Side | null, ownSide: Side | null): "ring" | "diamond" | "square" => {
  if (side === null) return "square";
  if (ownSide) return side === ownSide ? "ring" : "diamond";
  return side === "radiant" ? "ring" : "diamond";
};
export const ownSideOf = (ctx: TabContext): Side | null => {
  const side = (ctx.digest?.heroes ?? []).find(hero => hero.id === ctx.ownHeroId)?.side;
  return side === "radiant" || side === "dire" ? side : null;
};
const selectionOf = (ctx: TabContext): string[] | null => (ctx.selectedHeroIds.length === 0 || ctx.selectedHeroIds.length >= 10 ? null : [...ctx.selectedHeroIds]);

export function SideMark({ side, ownSide }: { side: Side | null; ownSide: Side | null }) {
  const shape = shapeFor(side, ownSide);
  return <span aria-hidden="true" className="a01-chip-shape" data-shape={shape} />;
}

function HeroCell({ heroId, hero, side, ownSide, ctx }: { heroId: string; hero: string; side: Side | null; ownSide: Side | null; ctx: TabContext }) {
  return <th scope="row" className="a01-herocell"><span className="a01-herocell-in">
    <SideMark side={side} ownSide={ownSide} />
    <img src={heroPortrait(heroId)} alt="" aria-hidden="true" />
    <span className="a01-herocell-name">{hero}</span>
    {heroId === ctx.ownHeroId && <i className="a01-own" title={t(ctx.locale, "ฮีโร่ของฉัน", "My hero")} aria-label={t(ctx.locale, "ฮีโร่ของฉัน", "My hero")}>★</i>}
    <span className="a01-visually-hidden">{side === null ? "" : `, ${sideName(side)}`}</span>
  </span></th>;
}

export function DataTable({ data }: { data: TableData }) {
  return <div className="a01-table-wrap"><table>
    <thead><tr>{data.columns.map(column => <th key={column} scope="col">{column}</th>)}</tr></thead>
    <tbody>{data.rows.map((row, index) => <tr key={index}>{row.map((cell, cellIndex) => <td key={cellIndex} className={cell === UNKNOWN_MARK ? "a01-unknown" : undefined}>{typeof cell === "number" ? cell.toLocaleString() : String(cell)}</td>)}</tr>)}</tbody>
  </table></div>;
}

export interface LegendItem { id: string; shape?: "ring" | "diamond" | "square"; th: string; en: string }

/** One figure card: title, source badge, a table toggle, the figure or its table, and a legend. */
export function Frame({ locale, id, title, sub, table, legend, children, pill }: {
  locale: Locale; id: string; title: string; sub?: ReactNode; table: TableData; legend: readonly LegendItem[]; children: ReactNode; pill?: ReactNode;
}) {
  const [asTable, setAsTable] = useState(false);
  return <section className="a01-module" data-module={id} data-state="ok">
    <header><h3>{title}</h3>{sub ? <span className="a01-sub">{sub}</span> : null}{pill}<SourceBadge locale={locale} />
      <button type="button" aria-pressed={asTable} onClick={() => setAsTable(on => !on)}>{asTable ? t(locale, "ดูภาพ", "Figure") : t(locale, "ตาราง", "Table")}</button>
    </header>
    {asTable ? <DataTable data={table} /> : children}
    <ul className="a01-legend" aria-label={t(locale, "คำอธิบายสัญลักษณ์", "Legend")}>
      {legend.map(item => <li key={item.id}><GlyphFor shape={item.shape} /><span>{t(locale, item.th, item.en)}</span></li>)}
    </ul>
  </section>;
}

/** A figure whose data the replay lacks: its reason in place of a picture, never an empty chart. */
export function Missing({ locale, id, title, reason, hint }: { locale: Locale; id: string; title: string; reason: string; hint?: string }) {
  return <section className="a01-module" data-module={id} data-state="missing_field">
    <header><h3>{title}</h3><SourceBadge locale={locale} /></header>
    <StateNote reason={reason} hint={hint ?? t(locale, "ข้อมูลส่วนนี้ไม่อยู่ในรีเพลย์ ลองแมตช์อื่นหรือวิเคราะห์รีเพลย์ใหม่", "This data is not in the replay: try another match or re-parse it")} />
  </section>;
}

export const SIDE_LEGEND: readonly LegendItem[] = [
  { id: "ring", shape: "ring", th: "ฝั่งเดียวกับฉัน (ถ้ายังไม่ทราบฮีโร่ของฉัน = Radiant)", en: "My side (Radiant while my hero is unknown)" },
  { id: "diamond", shape: "diamond", th: "ฝั่งศัตรู", en: "Enemy side" },
];

export function ViewSwitch<Id extends string>({ locale, label, value, options, onChange }: {
  locale: Locale; label: string; value: Id; options: ReadonlyArray<{ id: Id; th: string; en: string }>; onChange: (id: Id) => void;
}) {
  return <div className="a01-seg" role="group" aria-label={label}>
    {options.map(option => <button key={option.id} type="button" aria-pressed={value === option.id} onClick={() => onChange(option.id)}>{t(locale, option.th, option.en)}</button>)}
  </div>;
}

// ---------------------------------------------------------------------------------------------------------------
// Builds
// ---------------------------------------------------------------------------------------------------------------

export const BUILD_OPTIONS: ReadonlyArray<{ id: BuildsView; th: string; en: string }> = [
  { id: "summary", th: "สรุป", en: "Summary" }, { id: "timeline", th: "ไทม์ไลน์", en: "Timeline" }, { id: "abilities", th: "สกิล", en: "Abilities" },
];

function ItemChip({ item, locale, time }: { item: { id: string; name: string; icon: string; charges?: number | null }; locale: Locale; time: string | null; reason?: string | null }) {
  return <li className="a01-loadout-item" title={`${item.name}${time ? ` · ${time}` : ""}`}>
    <img src={icons("item", item.icon)} alt={item.name} />
    <small className={time === null ? "a01-unknown" : undefined}>{time ?? UNKNOWN_MARK}</small>
    {item.charges ? <i className="a01-charges" title={t(locale, "จำนวนชาร์จ", "Charges")}>{item.charges}</i> : null}
  </li>;
}

function itemTime(item: HeldItem): string | null {
  return item.boughtAt === null ? null : gameClock(item.boughtAt);
}

function ItemGroup({ items, locale }: { items: readonly HeldItem[]; locale: Locale }) {
  if (items.length === 0) return <span className="a01-unknown">{UNKNOWN_MARK}</span>;
  return <ul className="a01-loadout">{items.map(item => <li key={item.slot} className="a01-loadout-item" title={`${item.name} · ${item.boughtAt === null ? (item.boughtReason ?? UNKNOWN_MARK) : `${t(locale, "ซื้อ", "bought")} ${gameClock(item.boughtAt)}`}`}>
    <img src={icons("item", item.icon)} alt={item.name} />
    <small className={item.boughtAt === null ? "a01-unknown" : undefined}>{itemTime(item) ?? UNKNOWN_MARK}</small>
    {item.charges ? <i className="a01-charges" title={t(locale, "จำนวนชาร์จ", "Charges")}>{item.charges}</i> : null}
  </li>)}</ul>;
}

export function BuildsSummary({ ctx, heroIds, ownSide }: { ctx: TabContext; heroIds: string[] | null; ownSide: Side | null }) {
  const { locale } = ctx;
  const model = useMemo(() => buildItemSummary(ctx.bundle.match, ctx.digest, ctx.time, heroIds), [ctx.bundle.match, ctx.digest, ctx.time, heroIds]);
  const title = t(locale, "ไอเทม ณ เวลานี้", "Items at this time");
  if (model.state !== "available") return <Missing locale={locale} id="builds-summary" title={title} reason={model.reason ?? "—"} />;
  const neutralOf = (item: NonNullable<(typeof model.heroes)[number]["neutral"]>) => <div className="a01-neutral">
    <ul className="a01-loadout"><li className="a01-loadout-item" data-kind="neutral" title={item.name}>
      <img src={icons("item", item.icon)} alt={item.name} /><small>{item.foundAt === null ? UNKNOWN_MARK : gameClock(item.foundAt)}</small></li></ul>
    <span className="a01-neutral-text" title={item.foundReason ?? undefined}>{item.name}{item.tier ? ` · T${item.tier}` : ""}{item.enchant ? ` · ${item.enchant}` : ""}</span>
  </div>;
  return <Frame locale={locale} id="builds-summary" title={title} sub={clockText(ctx.time)} table={itemSummaryTable(model)} legend={[
    ...SIDE_LEGEND,
    { id: "time", th: "ตัวเลขใต้ไอคอน = เวลาที่ซื้อ (แถวการซื้อล่าสุดของไอเทมเดียวกัน ณ เวลานี้) · — = ไม่มีแถวการซื้อ", en: "Number under an icon = purchase time (latest purchase row of the same item up to this time) · — = no purchase row" },
  ]}>
    <div className="a01-table-wrap"><table className="a01-builds">
      <thead><tr><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th><th scope="col">{t(locale, "ไอเทม", "Items")}</th><th scope="col">{t(locale, "Backpack", "Backpack")}</th><th scope="col">TP</th><th scope="col">{t(locale, "Neutral item", "Neutral")}</th></tr></thead>
      <tbody>{model.heroes.map(hero => <tr key={hero.heroId} data-selected={ctx.selectedHeroIds.includes(hero.heroId)} onClick={() => ctx.onSelectHero(hero.heroId)}>
        <HeroCell heroId={hero.heroId} hero={hero.hero} side={hero.side} ownSide={ownSide} ctx={ctx} />
        {hero.known ? <>
          <td><ItemGroup items={hero.main} locale={locale} /></td>
          <td><ItemGroup items={hero.backpack} locale={locale} /></td>
          <td>{hero.tp ? <ItemGroup items={[hero.tp]} locale={locale} /> : <span className="a01-unknown">{UNKNOWN_MARK}</span>}</td>
          <td>{hero.neutral ? neutralOf(hero.neutral) : <span className="a01-unknown" title={t(locale, "ไม่มี Neutral item ติดตัว ณ เวลานี้", "No neutral item equipped at this time")}>{UNKNOWN_MARK}</span>}</td>
        </> : <td colSpan={4} className="a01-unknown" title={hero.reason ?? undefined}>{UNKNOWN_MARK} <small>{hero.reason}</small></td>}
      </tr>)}</tbody>
    </table></div>
  </Frame>;
}

export function BuildsTimeline({ ctx, heroIds, ownSide }: { ctx: TabContext; heroIds: string[] | null; ownSide: Side | null }) {
  const { locale } = ctx;
  const model = useMemo(() => buildPurchaseTimeline(ctx.bundle.match, ctx.digest, heroIds, ctx.bundle.durationS), [ctx.bundle.match, ctx.digest, heroIds, ctx.bundle.durationS]);
  const title = t(locale, "ไทม์ไลน์การซื้อ", "Purchase timeline");
  if (model.state !== "available") return <Missing locale={locale} id="builds-timeline" title={title} reason={model.reason ?? "—"} />;
  const chip = (event: TimelineEvent, index: number) => <li key={`${event.id}-${event.time}-${index}`} className="a01-loadout-item" data-kind={event.kind}
    title={`${gameClock(event.time)} · ${event.name}${event.kind === "neutral" ? ` · ${t(locale, "Neutral item", "neutral")}${event.tier ? ` T${event.tier}` : ""}${event.enchant ? ` · ${event.enchant}` : ""}` : ""}`}>
    <img src={icons("item", event.icon)} alt={event.name} />
    <small>{gameClock(event.time)}</small>
    {event.kind === "neutral" ? <i className="a01-charges">{`N${event.tier ?? ""}`}</i> : null}
  </li>;
  return <Frame locale={locale} id="builds-timeline" title={title} sub={t(locale, `ช่วงละ ${model.bandSeconds / 60} นาที`, `${model.bandSeconds / 60}-minute bands`)} table={purchaseTimelineTable(model)} legend={[
    ...SIDE_LEGEND,
    { id: "neutral", th: "ป้าย N + เลข = Neutral item ที่ได้ (ระดับ) · วางเมื่อเวลาที่แสดง", en: "Tag N + number = a neutral item found (tier), at the time shown" },
    { id: "bands", th: "คอลัมน์คือช่วงเวลา ทุกการซื้อที่บันทึกอยู่ในตาราง", en: "Columns are time bands; every recorded purchase is listed in the table view" },
  ]}>
    <div className="a01-table-wrap"><table className="a01-timeline" style={{ ["--a01-bands" as string]: model.bands.length }}>
      <thead><tr><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th>{model.bands.map(band => <th key={band.id} scope="col">{band.th ? t(locale, band.th, band.en ?? band.th) : band.label}</th>)}</tr></thead>
      <tbody>{model.heroes.map(hero => <tr key={hero.heroId} data-selected={ctx.selectedHeroIds.includes(hero.heroId)} onClick={() => ctx.onSelectHero(hero.heroId)}>
        <HeroCell heroId={hero.heroId} hero={hero.hero} side={hero.side} ownSide={ownSide} ctx={ctx} />
        {hero.known ? model.bands.map(band => <td key={band.id}>{(hero.cells[band.id] ?? []).length === 0 ? null : <ul className="a01-loadout">{(hero.cells[band.id] ?? []).map(chip)}</ul>}</td>)
          : <td colSpan={model.bands.length} className="a01-unknown" title={hero.reason ?? undefined}>{UNKNOWN_MARK} <small>{hero.reason}</small></td>}
      </tr>)}</tbody>
    </table></div>
  </Frame>;
}

export function BuildsAbilities({ ctx, heroIds, ownSide }: { ctx: TabContext; heroIds: string[] | null; ownSide: Side | null }) {
  const { locale } = ctx;
  const model = useMemo(() => buildAbilitySummary(ctx.bundle.match, ctx.digest, ctx.time, heroIds), [ctx.bundle.match, ctx.digest, ctx.time, heroIds]);
  const title = t(locale, "สกิล", "Abilities");
  const note = <StateNote reason={t(locale, model.note.th, model.note.en)} />;
  if (model.state !== "available") return <>{note}<Missing locale={locale} id="builds-abilities" title={title} reason={model.reason ?? "—"} /></>;
  return <>
    {note}
    <Frame locale={locale} id="builds-abilities" title={title} sub={clockText(ctx.time)} table={abilityTable(model)} legend={[
      ...SIDE_LEGEND,
      { id: "level", th: "Lv = ระดับสกิล ณ เวลานี้ (ตัวอย่างรายวินาที) · — = ไม่มีตัวอย่าง · ยังไม่แสดงทาเลนต์", en: "Lv = ability level at this time (per-second sample) · — = no sample · talents are not shown" },
    ]}>
      <div className="a01-table-wrap"><table className="a01-builds">
        <thead><tr><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th><th scope="col">{t(locale, "สกิลที่รีเพลย์บันทึก", "Abilities in the replay")}</th></tr></thead>
        <tbody>{model.heroes.map(hero => <tr key={hero.heroId} data-selected={ctx.selectedHeroIds.includes(hero.heroId)} onClick={() => ctx.onSelectHero(hero.heroId)}>
          <HeroCell heroId={hero.heroId} hero={hero.hero} side={hero.side} ownSide={ownSide} ctx={ctx} />
          {hero.known ? <td><ul className="a01-loadout a01-abilities">{hero.abilities.map(ability => <li key={ability.id} className="a01-loadout-item" title={`${ability.name}${ability.level.value === null ? ` · ${ability.level.reason ?? ""}` : ""}`}>
            <img src={icons("ability", ability.id)} alt={ability.name} />
            <small className={ability.level.value === null ? "a01-unknown" : undefined}>{ability.level.value === null ? UNKNOWN_MARK : `Lv ${ability.level.value}`}</small>
          </li>)}</ul></td> : <td className="a01-unknown" title={hero.reason ?? undefined}>{UNKNOWN_MARK} <small>{hero.reason}</small></td>}
        </tr>)}</tbody>
      </table></div>
    </Frame>
  </>;
}

export function BuildsTab({ ctx, initialView = "summary" }: { ctx: TabContext; initialView?: BuildsView }) {
  const [view, setView] = useState<BuildsView>(initialView);
  const { locale } = ctx;
  const heroIds = useMemo(() => selectionOf(ctx), [ctx.selectedHeroIds]); // eslint-disable-line react-hooks/exhaustive-deps
  const ownSide = ownSideOf(ctx);
  return <div className="a01-tab a01-builds-tab">
    <div className="a01-toolbar"><ViewSwitch locale={locale} label={t(locale, "มุมมองบิลด์", "Builds view")} value={view} options={BUILD_OPTIONS} onChange={setView} />
      <span className="a01-range">{heroIds === null ? t(locale, "ทุกฮีโร่ · เลือกฮีโร่ที่แถบด้านบนเพื่อจำกัด", "All heroes · pick heroes in the bar above to narrow") : t(locale, `${heroIds.length} ฮีโร่ที่เลือก`, `${heroIds.length} selected`)}</span></div>
    {view === "summary" ? <BuildsSummary ctx={ctx} heroIds={heroIds} ownSide={ownSide} />
      : view === "timeline" ? <BuildsTimeline ctx={ctx} heroIds={heroIds} ownSide={ownSide} />
        : <BuildsAbilities ctx={ctx} heroIds={heroIds} ownSide={ownSide} />}
    <p className="a01-caption">{t(locale, "ข้อมูลมาจากบันทึกไอเทมและการซื้อในรีเพลย์เท่านั้น · ค่าที่ไม่มีแสดง “—” พร้อมเหตุผล ไม่ใช่ศูนย์ · ยังไม่อ่านทาเลนต์", "Data comes only from the replay's inventory and purchase logs · a value the replay lacks shows “—” with its reason, never zero · talents are not read yet")}</p>
  </div>;
}

// ---------------------------------------------------------------------------------------------------------------
// Lanes
// ---------------------------------------------------------------------------------------------------------------

const LANE_OPTIONS: ReadonlyArray<{ id: LanesView; th: string; en: string }> = [{ id: "summary", th: "สรุป", en: "Summary" }, { id: "positions", th: "ตำแหน่ง", en: "Positions" }];
const numberText = (metric: Metric | undefined) => (metric?.value === null || metric?.value === undefined ? UNKNOWN_MARK : Math.round(metric.value).toLocaleString());
const reasonOf = (metric: Metric | undefined) => metric?.reason ?? undefined;
const pair = (a: Metric, b: Metric) => `${numberText(a)} / ${numberText(b)}`;

function TowerText({ side, ownSide, card, locale }: { side: Side; ownSide: Side | null; card: LaneCard; locale: Locale }) {
  const tower = card[side].tower;
  const text = tower.state === "hp" ? `${Math.round(tower.pct ?? 0)}%` : tower.state === "destroyed" ? t(locale, `ถูกทำลาย ${gameClock(tower.destroyedAt)}`, `destroyed ${gameClock(tower.destroyedAt)}`) : UNKNOWN_MARK;
  return <li title={tower.reason ?? tower.name}><SideMark side={side} ownSide={ownSide} />{sideName(side)} · {t(locale, "ป้อมชั้น 1", "tier-1 tower")}: <b className={tower.state === "unknown" ? "a01-unknown" : undefined}>{text}</b>
    {tower.state === "unknown" && <small>{tower.reason}</small>}</li>;
}

function LaneStatsCard({ ctx, model, card, ownSide }: { ctx: TabContext; model: ReturnType<typeof buildLaneSummary>; card: LaneCard; ownSide: Side | null }) {
  const { locale } = ctx;
  const name = t(locale, LANE_TEXT[card.lane].th, LANE_TEXT[card.lane].en);
  const lead = card.lead;
  const outcome = <span className="a01-pill" data-kind="experimental" data-known={card.outcome.value !== null} title={card.outcome.reason ?? t(locale, "กติกา UI-021 ยังเป็นการทดลองจนกว่า R1–R3 จะผ่าน", "The UI-021 rule stays experimental until R1 to R3 pass")}>
    {card.outcome.value !== null ? card.outcome.label : `${UNKNOWN_MARK} ${t(locale, "ไม่ทราบผลเลน", "outcome unknown")}`}</span>;
  const sideTable = (side: Side) => {
    const block = card[side];
    return <table key={side} data-side={side}>
      <caption><SideMark side={side} ownSide={ownSide} />{sideName(side)}</caption>
      <thead><tr><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th><th scope="col">NW 5′</th><th scope="col">NW 10′</th><th scope="col">LH/DN 5′</th><th scope="col">LH/DN 10′</th><th scope="col" title={t(locale, "Kills / Deaths / Assists สะสมถึง 10:00", "Kills / deaths / assists up to 10:00")}>K/D/A 10′</th></tr></thead>
      <tbody>{block.rows.length === 0 ? <tr><td colSpan={6} className="a01-unknown" title={block.reason ?? undefined}>{UNKNOWN_MARK} <small>{block.reason}</small></td></tr>
        : block.rows.map((row: LaneHeroRow) => <tr key={row.heroId} data-selected={ctx.selectedHeroIds.includes(row.heroId)} onClick={() => ctx.onSelectHero(row.heroId)}>
          <HeroCell heroId={row.heroId} hero={row.hero} side={side} ownSide={ownSide} ctx={ctx} />
          <td className={row.m5.nw.value === null ? "a01-unknown" : undefined} title={reasonOf(row.m5.nw)}>{numberText(row.m5.nw)}</td>
          <td className={row.m10.nw.value === null ? "a01-unknown" : undefined} title={reasonOf(row.m10.nw)}>{numberText(row.m10.nw)}</td>
          <td title={reasonOf(row.m5.lh) ?? reasonOf(row.m5.dn)}>{pair(row.m5.lh, row.m5.dn)}</td>
          <td title={reasonOf(row.m10.lh) ?? reasonOf(row.m10.dn)}>{pair(row.m10.lh, row.m10.dn)}</td>
          <td title={reasonOf(row.m10.k) ?? reasonOf(row.m10.d) ?? row.m10.a.reason ?? undefined}>{numberText(row.m10.k)} / {numberText(row.m10.d)} / {UNKNOWN_MARK}</td>
        </tr>)}
        {block.rows.length > 0 && <tr className="a01-total"><th scope="row">{t(locale, "รวมเลน", "Lane total")}</th>
          <td title={reasonOf(block.totals.nw5)}>{numberText(block.totals.nw5)}</td><td title={reasonOf(block.totals.nw10)}>{numberText(block.totals.nw10)}</td>
          <td /><td title={reasonOf(block.totals.lh10) ?? reasonOf(block.totals.dn10)}>{pair(block.totals.lh10, block.totals.dn10)}</td><td /></tr>}
      </tbody></table>;
  };
  return <Frame locale={locale} id={`lane-${card.lane}`} title={name} pill={outcome} table={laneSummaryTable(model, card.lane)} legend={[
    ...SIDE_LEGEND,
    { id: "kda", th: "K/D/A: แอสซิสต์ไม่มีบันทึกในรีเพลย์ จึงเป็น — เสมอ", en: "K/D/A: assists are not recorded in the replay, so A is always —" },
  ]}>
    <div className="a01-lane-sides">{sideTable("radiant")}{sideTable("dire")}</div>
    <ul className="a01-lane-meta">
      <TowerText side="radiant" ownSide={ownSide} card={card} locale={locale} />
      <TowerText side="dire" ownSide={ownSide} card={card} locale={locale} />
      <li title={lead.reason ?? undefined}>{lead.side ? <SideMark side={lead.side} ownSide={ownSide} /> : <span aria-hidden="true" className="a01-chip-shape a01-chip-spacer" />}{t(locale, "ส่วนต่าง Net worth ณ 10:00", "Net-worth lead at 10:00")}:{" "}
        <b className={lead.value === null ? "a01-unknown" : undefined}>{lead.value === null ? UNKNOWN_MARK : lead.side ? `${sideName(lead.side)} +${Math.abs(Math.round(lead.value)).toLocaleString()}` : "0"}</b>
        {lead.value === null && <small>{lead.reason}</small>}</li>
    </ul>
  </Frame>;
}

function LanesSummary({ ctx, ownSide }: { ctx: TabContext; ownSide: Side | null }) {
  const { locale } = ctx;
  const model = useMemo(() => buildLaneSummary(ctx.bundle.match, ctx.bundle.world, ctx.digest, ownSide), [ctx.bundle.match, ctx.bundle.world, ctx.digest, ownSide]);
  if (!ctx.digest) return <Pending ctx={ctx} />;
  if (model.state !== "available") return <Missing locale={locale} id="lanes-summary" title={t(locale, "เลน", "Lanes")} reason={model.reason ?? "—"} />;
  return <>
    <section className="a01-module a01-lane-results" data-module="lane-results" data-state="ok">
      <header><h3>{t(locale, "ผลเลนและคะแนนเทียบค่าคาดหมาย", "Lane result and score against the expectation")}</h3>
        <span className="a01-pill" data-kind="experimental">{t(locale, "ทดลอง · เกณฑ์ชั่วคราว", "Experimental · provisional thresholds")}</span><SourceBadge locale={locale} /></header>
      <LaneCards digest={ctx.digest} onSeek={ctx.onSeek} />
      <p className="a01-caption">{t(locale, "ผลเลนใช้กติกาของ UI-021 และยังเป็นการทดลองจนกว่าเกณฑ์ R1–R3 จะผ่าน · ค่าเฉลี่ยของคุณแยกจากค่าคาดหมายเสมอ", "The outcome uses the UI-021 rule and stays experimental until gates R1 to R3 pass · your own average is always shown apart from the expectation")}</p>
    </section>
    <div className="a01-grid a01-lane-grid">{model.lanes.map(card => <LaneStatsCard key={card.lane} ctx={ctx} model={model} card={card} ownSide={ownSide} />)}</div>
    {model.unassigned.length > 0 && <p className="a01-caption" role="note">{t(locale, "ไม่ทราบเลน: ", "Lane unknown: ")}{model.unassigned.map(item => `${item.hero} (${item.reason})`).join(" · ")}</p>}
  </>;
}

function LanesPositions({ ctx, ownSide, viewSwitch }: { ctx: TabContext; ownSide: Side | null; viewSwitch: ReactNode }) {
  const { locale } = ctx;
  const [lane, setLane] = useState<LaneId>(() => defaultLane(ctx.digest, ctx.ownHeroId));
  const members = useMemo(() => laneMembers(ctx.digest).members, [ctx.digest]);
  const range = laneRange(ctx.bundle.durationS);
  const mapUrl = replayMapUrlForPatch(ctx.bundle.patch);
  const nameOf = (id: string) => (ctx.digest?.heroes ?? []).find(hero => hero.id === id)?.hero ?? id.replace("npc_dota_hero_", "");
  return <div className="a01-tab a01-maps a01-lane-positions" data-fill="true">
    <div className="a01-toolbar">
      {viewSwitch}
      <ViewSwitch locale={locale} label={t(locale, "เลน", "Lane")} value={lane} options={LANE_IDS.map(id => ({ id, ...LANE_TEXT[id] }))} onChange={setLane} />
      <span className="a01-range">{t(locale, `10 นาทีแรก ${clockText(range[0])}–${clockText(range[1])} · ไม่ขึ้นกับช่วงเวลาที่แถบเวลา`, `First ten minutes ${clockText(range[0])}–${clockText(range[1])} · independent of the scrubber range`)}</span>
    </div>
    <div className="a01-grid a01-figures" data-count="2">
      {(["radiant", "dire"] as const).map(side => {
        const ids = ctx.digest ? members[lane][side] : [];
        const mark = shapeFor(side, ownSide);
        const caption = `${sideName(side)} · ${ids.length === 0 ? UNKNOWN_MARK : ids.map(nameOf).join(" + ")}`;
        if (!ctx.digest || ids.length === 0) {
          return <section key={`${lane}-${side}`} className="a01-module" data-module="lane-positions" data-state="missing_field" data-mark={mark === "square" ? undefined : mark} data-sub="true">
            <header><h3>{t(locale, TIME_BRUSHED_HEATMAP.th, TIME_BRUSHED_HEATMAP.en)}</h3><span className="a01-sub">{mark !== "square" && <GlyphFor shape={mark} />}{caption}</span><SourceBadge locale={locale} /></header>
            <StateNote reason={!ctx.digest ? t(locale, "ไม่มีสรุปแมตช์ จึงไม่ทราบว่าใครอยู่เลนไหน", "No digest, so the lane of each hero is unknown") : t(locale, "ไม่มีฮีโร่ที่จัดเข้าเลนนี้ฝั่งนี้", "No hero was assigned to this lane on this side")} />
          </section>;
        }
        return <ModuleFigure key={`${lane}-${side}`} locale={locale} def={TIME_BRUSHED_HEATMAP} aspect="map" caption={caption} mark={mark === "square" ? undefined : mark} mapUrl={mapUrl}
          result={runModule(TIME_BRUSHED_HEATMAP, moduleData(ctx), filtersFor(ctx, ids, range))} />;
      })}
    </div>
    <p className="a01-caption">{t(locale, "ฝั่งแสดงด้วยรูปทรง (วงแหวน = ฝั่งฉัน, เพชร = ศัตรู) ไม่ใช้สีอย่างเดียว · ใช้เฉพาะวินาทีที่ฮีโร่มีชีวิต · ฮีโร่ที่ระบบไม่ทราบเลนไม่ถูกแสดง", "Side is shown by shape (ring = my side, diamond = enemy), never colour alone · only seconds the hero was alive count · heroes whose lane is unknown are not drawn")}</p>
  </div>;
}

export function LanesTab({ ctx, initialView = "summary" }: { ctx: TabContext; initialView?: LanesView }) {
  const [view, setView] = useState<LanesView>(initialView);
  const { locale } = ctx;
  const ownSide = ownSideOf(ctx);
  const viewSwitch = <ViewSwitch locale={locale} label={t(locale, "มุมมองเลน", "Lanes view")} value={view} options={LANE_OPTIONS} onChange={setView} />;
  if (view === "positions") return <LanesPositions ctx={ctx} ownSide={ownSide} viewSwitch={viewSwitch} />;
  return <div className="a01-tab a01-lanes-tab">
    <div className="a01-toolbar">{viewSwitch}</div>
    <LanesSummary ctx={ctx} ownSide={ownSide} />
  </div>;
}
