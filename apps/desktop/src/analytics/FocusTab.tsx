import { useMemo, useState } from "react";
import type { Locale } from "../copy";
import { ReplayJungleSection } from "../replay/ReplayJungleSection";
import { SourceBadge, StateNote, clockText } from "./AnalyticsFrame";
import {
  BUILD_OPTIONS, BuildsAbilities, BuildsSummary, BuildsTimeline, Frame, Missing, SIDE_LEGEND, SideMark, ViewSwitch, heroPortrait, icons, ownSideOf, type LegendItem,
} from "./BuildsLanesTabs";
import { figure, heroName, type TabContext } from "./MatchTabs";
import { HeroComparisonTab, MatchSummaryTab, type SummaryBlockId } from "./knowledge";
import type { BuildsView } from "./buildsLanesModel.mjs";
import {
  NEEDS_PICK, RECAP_METRICS, UNKNOWN_MARK, buildFocusDeaths, buildFocusRecap, deathsTable, focusRoster, recapTable, resolveFocusHero,
  type FocusDeath, type FocusPhase,
} from "./focusModel.mjs";
import { MOVEMENT_HEATMAP, TIME_BRUSHED_HEATMAP, DEATH_KILL_MAP } from "./visualModules.mjs";
import { replayJungleSectionVisible } from "./jungleMapModel.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
const OPPONENT_BLOCKS: ReadonlySet<SummaryBlockId> = new Set(["opponents"]);
const num = (value: number | null) => (value === null ? UNKNOWN_MARK : Math.round(value).toLocaleString());

/** The block-level legends. Every block has one and a table view (UI-040). */
const RECAP_LEGEND: readonly LegendItem[] = [
  { id: "read", th: "ค่ารายนาทีที่นาทีเต็มสุดท้ายของช่วง — ไม่ประมาณค่าระหว่างนาที", en: "Per-minute values read at the last whole minute of the phase; nothing is interpolated" },
  { id: "unknown", th: "— = รีเพลย์หรือดิเจสต์รุ่นนี้ไม่มีค่า (ไม่ใช่ศูนย์) เลื่อนเมาส์ดูเหตุผล", en: "— = this replay or digest does not carry the value (not zero); hover for the reason" },
];
const DEATH_LEGEND: readonly LegendItem[] = [
  { id: "rows", th: "ดาเมจ = [เวลา, ต้นทาง, สกิล/ไอเท็ม, ประเภท, ค่า] ตามที่รีเพลย์บันทึก ฮีล = [เวลา, ต้นทาง, สกิล/ไอเท็ม, ค่า]", en: "Damage = [time, source, inflictor, type, amount] as recorded; heals = [time, source, inflictor, amount]" },
  { id: "killer", th: "ไม่ระบุผู้ฆ่า = ไม่ทราบ ไม่เดา", en: "No named killer is shown as unknown, never guessed" },
];

function HeroHeader({ ctx, heroId, how, own }: { ctx: TabContext; heroId: string; how: "selected" | "own"; own: boolean }) {
  const { locale } = ctx;
  const side = (ctx.digest?.heroes ?? []).find(hero => hero.id === heroId)?.side;
  const mark: "radiant" | "dire" | null = side === "radiant" || side === "dire" ? side : null;
  return <header className="a01-focus-hero" data-testid="focus-hero">
    <SideMark side={mark} ownSide={ownSideOf(ctx)} />
    <img src={heroPortrait(heroId)} alt="" aria-hidden="true" />
    <h2>{focusName(ctx, heroId)}</h2>
    {own ? <i className="a01-own" title={t(locale, "ฮีโร่ของฉัน", "My hero")} aria-label={t(locale, "ฮีโร่ของฉัน", "My hero")}>★</i> : null}
    <span className="a01-range">{how === "selected"
      ? t(locale, "ฮีโร่ที่เลือกที่แถบด้านบน", "The hero selected in the bar above")
      : t(locale, "ฮีโร่ของฉัน · เลือกฮีโร่หนึ่งตัวที่แถบด้านบนเพื่อเปลี่ยน", "My hero · select one hero in the bar above to change")}</span>
  </header>;
}

const focusName = (ctx: TabContext, id: string) => heroName(ctx.digest, id);

// ---------------------------------------------------------------------------------------------------------------
// (a) Build
// ---------------------------------------------------------------------------------------------------------------

function BuildBlock({ ctx, heroId }: { ctx: TabContext; heroId: string }) {
  const [view, setView] = useState<BuildsView>("summary");
  const ids = useMemo(() => [heroId], [heroId]);
  const ownSide = ownSideOf(ctx);
  const { locale } = ctx;
  return <section className="a01-focus-block" data-block="build" aria-label={t(locale, "บิลด์", "Build")}>
    <div className="a01-toolbar"><h3>{t(locale, "บิลด์", "Build")}</h3>
      <ViewSwitch locale={locale} label={t(locale, "มุมมองบิลด์", "Builds view")} value={view} options={BUILD_OPTIONS} onChange={setView} /></div>
    {view === "summary" ? <BuildsSummary ctx={ctx} heroIds={ids} ownSide={ownSide} />
      : view === "timeline" ? <BuildsTimeline ctx={ctx} heroIds={ids} ownSide={ownSide} />
        : <BuildsAbilities ctx={ctx} heroIds={ids} ownSide={ownSide} />}
  </section>;
}

// ---------------------------------------------------------------------------------------------------------------
// (b) Recap by phase
// ---------------------------------------------------------------------------------------------------------------

function PhaseCard({ ctx, phase }: { ctx: TabContext; phase: FocusPhase }) {
  const { locale } = ctx;
  const span = `${phase.from === null ? "" : clockText(phase.from)}–${phase.to === null ? t(locale, "จบแมตช์", "end") : clockText(phase.to)}`;
  return <article className="a01-focus-phase" data-phase={phase.id}>
    <h4>{t(locale, phase.th, phase.en)} <small>{span}</small></h4>
    {phase.partial ? <p className="a01-caption">{t(locale, `แมตช์จบก่อนสิ้นช่วง — อ่านที่นาที ${phase.readMinute}`, `The match ended inside this phase — read at minute ${phase.readMinute}`)}</p> : null}
    <dl className="a01-focus-metrics">
      {RECAP_METRICS.map(metric => {
        const value = phase.metrics[metric.id];
        return <div key={metric.id} data-metric={metric.id}>
          <dt>{t(locale, metric.th, metric.en)}</dt>
          <dd className={value.value === null ? "a01-unknown" : undefined} title={value.reason ?? undefined}>{num(value.value)}</dd>
        </div>;
      })}
    </dl>
    <div className="a01-focus-bought">
      <strong>{t(locale, "ไอเท็มที่ซื้อในช่วงนี้", "Items bought in this phase")}</strong>
      {!phase.items.known ? <span className="a01-unknown" title={phase.items.reason ?? undefined}>{UNKNOWN_MARK} <small>{phase.items.reason}</small></span>
        : phase.items.rows.length === 0 ? <span className="a01-caption">{t(locale, "ไม่มีการซื้อที่บันทึกในช่วงนี้", "No recorded purchase in this phase")}</span>
          : <ul className="a01-loadout">{phase.items.rows.map((event, index) => <li key={`${event.id}-${event.time}-${index}`} className="a01-loadout-item" data-kind={event.kind} title={`${clockText(Math.max(0, event.time))} · ${event.name}`}>
            <img src={icons("item", event.icon)} alt={event.name} />
            <small>{event.time < 0 ? `−${clockText(-event.time)}` : clockText(event.time)}</small>
          </li>)}</ul>}
    </div>
  </article>;
}

function RecapBlock({ ctx, heroId }: { ctx: TabContext; heroId: string }) {
  const { locale } = ctx;
  const model = useMemo(() => buildFocusRecap({ match: ctx.bundle.match, digest: ctx.digest, heroId, durationSeconds: ctx.bundle.durationS }), [ctx.bundle.match, ctx.digest, heroId, ctx.bundle.durationS]);
  const title = t(locale, "สรุปตามช่วงเกม", "Recap by phase");
  if (model.state !== "available") return <Missing locale={locale} id="focus-recap" title={title} reason={model.reason ?? "—"} />;
  return <Frame locale={locale} id="focus-recap" title={title} sub={t(locale, "ช่วงเริ่ม · ยืนเลน (ถึง 10:00) · กลางเกม (ถึง 25:00) · ท้ายเกม", "Start · Laning (to 10:00) · Mid (to 25:00) · Late")}
    table={recapTable(model, locale)} legend={RECAP_LEGEND}>
    <div className="a01-focus-phases">{model.phases.map(phase => <PhaseCard key={phase.id} ctx={ctx} phase={phase} />)}</div>
  </Frame>;
}

// ---------------------------------------------------------------------------------------------------------------
// (c) Deaths
// ---------------------------------------------------------------------------------------------------------------

function DeathRow({ ctx, death, chosen, onChoose }: { ctx: TabContext; death: FocusDeath; chosen: boolean; onChoose: () => void }) {
  const { locale } = ctx;
  const who = (id: string | null) => (id === null ? UNKNOWN_MARK : heroName(ctx.digest, id));
  return <li className="a01-focus-death" data-chosen={chosen} data-death={death.index}>
    <div className="a01-focus-death-head">
      <button type="button" aria-pressed={chosen} onClick={onChoose}>{clockText(death.time)}</button>
      <span>{t(locale, "ผู้ฆ่า", "Killer")}: <b className={death.killer.name === null ? "a01-unknown" : undefined}>{death.killer.name ?? t(locale, "ไม่ทราบ", "unknown")}</b></span>
      <span>{t(locale, "ดาเมจที่ได้รับ", "Damage taken")}: <b className={death.damageTotal.value === null ? "a01-unknown" : undefined} title={death.damageTotal.reason ?? undefined}>{num(death.damageTotal.value)}</b></span>
      <span>{t(locale, "ทองที่เสีย", "Gold lost")}: <b className={death.goldLost.value === null ? "a01-unknown" : undefined} title={death.goldLost.reason ?? undefined}>{num(death.goldLost.value)}</b></span>
      {chosen ? <button type="button" className="a01-link" onClick={() => ctx.onOpenInPlayback(death.time)}>{t(locale, "เปิดใน Playback", "Open in Playback")}</button> : null}
    </div>
    {chosen ? <div className="a01-focus-death-rows">
      <div className="a01-table-wrap"><table>
        <caption>{t(locale, "ดาเมจ", "Damage")}</caption>
        <thead><tr>{[t(locale, "เวลา", "Time"), t(locale, "ต้นทาง", "Source"), t(locale, "สกิล/ไอเท็ม", "Inflictor"), t(locale, "ประเภท", "Type"), t(locale, "ค่า", "Amount")].map(label => <th key={label} scope="col">{label}</th>)}</tr></thead>
        <tbody>{death.hits.length === 0
          ? <tr><td colSpan={5} className="a01-unknown">{UNKNOWN_MARK} <small>{t(locale, "ไม่มีแถวดาเมจของการตายนี้", "no damage rows were recorded for this death")}</small></td></tr>
          : death.hits.map((hit, index) => <tr key={index}><td>{clockText(hit.time)}</td><td>{who(hit.source)}</td><td>{hit.inflictor ?? UNKNOWN_MARK}</td><td>{typeof hit.type === "string" ? hit.type : UNKNOWN_MARK}</td><td>{num(hit.amount)}</td></tr>)}</tbody>
      </table></div>
      <div className="a01-table-wrap"><table>
        <caption>{t(locale, "ฮีล", "Heals")}</caption>
        <thead><tr>{[t(locale, "เวลา", "Time"), t(locale, "ต้นทาง", "Source"), t(locale, "สกิล/ไอเท็ม", "Inflictor"), t(locale, "ค่า", "Amount")].map(label => <th key={label} scope="col">{label}</th>)}</tr></thead>
        <tbody>{death.heals.length === 0
          ? <tr><td colSpan={4} className="a01-caption">{t(locale, "ไม่มีแถวฮีลที่บันทึก", "no heal rows recorded")}</td></tr>
          : death.heals.map((heal, index) => <tr key={index}><td>{clockText(heal.time)}</td><td>{who(heal.source)}</td><td>{heal.inflictor ?? UNKNOWN_MARK}</td><td>{num(heal.amount)}</td></tr>)}</tbody>
      </table></div>
      {death.skippedRows > 0 ? <p className="a01-caption" role="note">{t(locale, `${death.skippedRows} แถวอ่านไม่ได้จึงข้ามไป (ไม่ซ่อมค่า)`, `${death.skippedRows} unreadable row(s) left out (not repaired)`)}</p> : null}
    </div> : null}
  </li>;
}

function DeathsBlock({ ctx, heroId }: { ctx: TabContext; heroId: string }) {
  const { locale } = ctx;
  const [chosen, setChosen] = useState<number | null>(null);
  const model = useMemo(() => buildFocusDeaths({ match: ctx.bundle.match, digest: ctx.digest, heroId }), [ctx.bundle.match, ctx.digest, heroId]);
  const title = t(locale, "การตาย", "Deaths");
  if (model.state === "unknown") return <Missing locale={locale} id="focus-deaths" title={title} reason={model.reason ?? "—"} />;
  if (model.state === "none") return <Frame locale={locale} id="focus-deaths" title={title} table={{ columns: [], rows: [] }} legend={DEATH_LEGEND}>
    <p className="a01-caption" role="status">{t(locale, "ฮีโร่นี้ไม่ตายเลยในรีเพลย์นี้", "This hero did not die in this replay")}</p>
  </Frame>;
  return <Frame locale={locale} id="focus-deaths" title={title} sub={t(locale, `${model.deaths.length} ครั้ง`, `${model.deaths.length} deaths`)} table={deathsTable(model, locale)} legend={DEATH_LEGEND}>
    <ol className="a01-focus-deaths">{model.deaths.map(death => <DeathRow key={death.index} ctx={ctx} death={death} chosen={chosen === death.index}
      onChoose={() => { setChosen(current => (current === death.index ? null : death.index)); ctx.onSeek(death.time); }} />)}</ol>
  </Frame>;
}

// ---------------------------------------------------------------------------------------------------------------
// (d) Map
// ---------------------------------------------------------------------------------------------------------------

function MapBlock({ ctx, heroId }: { ctx: TabContext; heroId: string }) {
  const { locale } = ctx;
  const ids = [heroId];
  const movement = ctx.range ? TIME_BRUSHED_HEATMAP : MOVEMENT_HEATMAP;
  const caption = ctx.range
    ? t(locale, `ช่วงที่เลือก ${clockText(ctx.range[0])}–${clockText(ctx.range[1])}`, `Selected range ${clockText(ctx.range[0])}–${clockText(ctx.range[1])}`)
    : t(locale, "ทั้งแมตช์ (ลากบนแถบเวลาเพื่อเลือกช่วง)", "Whole match (drag the scrubber to pick a range)");
  return <section className="a01-focus-block" data-block="map" aria-label={t(locale, "แผนที่", "Map")}>
    <div className="a01-toolbar"><h3>{t(locale, "แผนที่", "Map")}</h3><span className="a01-range">{caption}</span></div>
    <div className="a01-figures">
      {figure(ctx, movement, ids, "map", t(locale, "การเคลื่อนที่", "Movement"), "ring")}
      {figure(ctx, DEATH_KILL_MAP, ids, "map", t(locale, "จุดตายและจุดสังหาร", "Death and kill pins"), "diamond")}
    </div>
    <ul className="a01-legend" aria-label={t(locale, "คำอธิบายสัญลักษณ์", "Legend")}>
      <li><span>{t(locale, "ความเข้มคือเวลาที่อยู่ตรงนั้น เฉพาะฮีโร่นี้และช่วงเวลาที่เลือก", "Intensity is time spent there, for this hero and the selected range only")}</span></li>
    </ul>
  </section>;
}

// ---------------------------------------------------------------------------------------------------------------
// The tab
// ---------------------------------------------------------------------------------------------------------------

/**
 * UI-040 Focus: one hero at a time. Build, recap by phase, deaths and map for that hero, plus the three sections the
 * Analytics page used to keep elsewhere and that move here unchanged: the opponents ("คู่ปรับ"), the hero comparison
 * and the own-hero jungle section. Replay-file data only: no other-player data, no outside dataset, no network request,
 * no score, grade, rank or win probability.
 */
export function FocusTab({ ctx, jungleHashLinked = false }: { ctx: TabContext; jungleHashLinked?: boolean }) {
  const { locale } = ctx;
  const [opponentId, setOpponentId] = useState<string | null>(null);
  const roster = useMemo(() => focusRoster(ctx.bundle.match, ctx.digest), [ctx.bundle.match, ctx.digest]);
  const focus = resolveFocusHero({ selectedHeroIds: ctx.selectedHeroIds, ownHeroId: ctx.ownHeroId, roster });
  if (focus.state === "needs_pick") {
    return <div className="a01-tab a01-focus-tab" data-state="needs_pick">
      <StateNote reason={t(locale, NEEDS_PICK.th, NEEDS_PICK.en)} />
    </div>;
  }
  const heroId = focus.heroId;
  const ownJungle = focus.own && ctx.ownHeroId !== null && replayJungleSectionVisible(ctx.bundle);
  return <div className="a01-tab a01-focus-tab" data-state="ok">
    <HeroHeader ctx={ctx} heroId={heroId} how={focus.how} own={focus.own} />
    <BuildBlock ctx={ctx} heroId={heroId} />
    <RecapBlock ctx={ctx} heroId={heroId} />
    <DeathsBlock ctx={ctx} heroId={heroId} />
    <MapBlock ctx={ctx} heroId={heroId} />
    <section className="a01-focus-block" data-block="opponents" aria-label={t(locale, "คู่ปรับ", "Opponents")}>
      <MatchSummaryTab digest={ctx.digest} loading={ctx.loading} onSeek={ctx.onSeek} mapCalibration={ctx.calibration as never} ownHeroId={ctx.ownHeroId} matchData={ctx.bundle.match} show={OPPONENT_BLOCKS} />
    </section>
    <section className="a01-focus-block" data-block="compare" aria-label={t(locale, "เทียบฮีโร่", "Hero comparison")}>
      <HeroComparisonTab digest={ctx.digest} selectedHeroId={heroId} opponentHeroId={opponentId} onSelectHero={ctx.onSelectHero} onSelectOpponentHero={setOpponentId} />
    </section>
    {focus.own ? (ownJungle
      ? <section className="a01-focus-block" data-block="jungle" aria-label={t(locale, "ป่า", "Jungle")}>
        <ReplayJungleSection locale={locale} bundle={ctx.bundle} ownHeroId={ctx.ownHeroId} hashLinked={jungleHashLinked} />
      </section>
      : null)
      : <p className="a01-caption" role="note" data-block="jungle-note">{t(locale, "ส่วนป่าแสดงเฉพาะฮีโร่ของฉัน — เลือกฮีโร่ของฉันหรือไม่เลือกใครเพื่อดู", "The jungle section shows for my hero only — select my hero or nobody to see it")}</p>}
    <p className="a01-caption"><SourceBadge locale={locale} /> {t(locale, "ข้อมูลทั้งหมดมาจากรีเพลย์นี้เท่านั้น ไม่มีข้อมูลผู้เล่นอื่น ไม่มีคะแนนหรืออันดับ", "Everything here comes from this replay only: no other players' data, no score or rank")}</p>
  </div>;
}
