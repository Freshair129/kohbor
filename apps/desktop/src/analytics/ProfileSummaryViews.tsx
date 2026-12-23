import { useState } from "react";
import type { Locale } from "../copy";
import { UNKNOWN_MARK } from "./matchPageModel.mjs";
import { displayHeroName } from "./MatchLibraryList";
import {
  LeftOut, MATCH_LABEL, Module, NotReady, dateText, heroIcon, number, percent, resultText, t,
} from "./ProfileViews";
import type {
  BreakdownCell, BreakdownSplit, BreakdownUnknown, ProfileBreakdownView as BreakdownModel, ProfileOverviewView as OverviewModel, ProfileTrendsView as TrendsModel, ResultTally, TrendSeries,
} from "./profileSummaryModel.mjs";
import { MOVING_AVERAGE_WINDOW, TRENDS_METRICS } from "./profileSummaryModel.mjs";
import type { ProfileRow } from "./profileViewsModel.mjs";

const RESULT_MARK = (locale: Locale, result: "win" | "loss" | null) => (result === "win" ? t(locale, "ช", "W") : result === "loss" ? t(locale, "พ", "L") : UNKNOWN_MARK);
const rateText = (tallyOf: ResultTally) => (tallyOf.winRate === null ? UNKNOWN_MARK : percent(tallyOf.winRate));
const dayText = (ms: number) => new Date(ms).toISOString().slice(0, 10);

/** The patches a count-only view spans. The scope chip says "all patches"; this names them, and counts matches whose patch is unknown. */
function PatchesInside({ locale, model }: { locale: Locale; model: { patchesInside: string[]; unknownPatch: number } }) {
  if (model.patchesInside.length === 0 && model.unknownPatch === 0) return null;
  return <p className="a01-caption" data-patches-inside>
    {t(locale, "แพตช์ในขอบเขตนี้: ", "Patches in this scope: ")}{model.patchesInside.length > 0 ? model.patchesInside.join(", ") : UNKNOWN_MARK}
    {model.unknownPatch > 0 && ` · ${t(locale, `${model.unknownPatch} แมตช์ไม่ทราบแพตช์`, `${model.unknownPatch} with unknown patch`)}`}
  </p>;
}

/** The win, loss, unknown-result counts and the win rate with the number of known results behind it. */
function ResultCells({ locale, row }: { locale: Locale; row: ResultTally }) {
  return <>
    <td>{row.wins}</td><td>{row.losses}</td><td className={row.unknownResult === 0 ? "a01-unknown" : undefined}>{row.unknownResult}</td>
    <td className={row.winRate === null ? "a01-unknown" : undefined} data-win-rate={row.winRate === null ? "unknown" : row.winRate}>{rateText(row)}
      <small className="a01-unknown"> · {t(locale, `${row.wins} จาก ${row.knownResults} ที่ทราบผล`, `${row.wins} of ${row.knownResults} known`)}</small></td>
  </>;
}

// ---------------------------------------------------------------- UI-046 Overview

/** UI-046: totals, favourite heroes and recent form of the scope; a link to Maps instead of a map of its own. */
export function ProfileOverviewView({ locale, model, onChooseHero, onOpenMatch, onOpenMaps }: {
  locale: Locale; model: OverviewModel; onChooseHero: (heroId: string) => void; onOpenMatch: (matchId: string) => void; onOpenMaps: () => void;
}) {
  const [formAsTable, setFormAsTable] = useState(false);
  const title = t(locale, "ภาพรวมของฉัน", "My overview");
  if (model.state === "empty") {
    return <Module locale={locale} id="profile-overview" title={title} state="empty"><div className="a01-state" role="status"><p className="a01-state-text"><span>{t(locale, "ยังไม่มีแมตช์ในขอบเขตนี้", "No match in this scope yet")}</span></p></div></Module>;
  }
  const { totals, favourites, form } = model;
  return <div className="a01-overview" data-module-group="profile-overview">
    <Module locale={locale} id="profile-overview" title={title} state="ready">
      <div className="a01-table-wrap"><table>
        <caption>{t(locale, "ผลรวมของแมตช์ในขอบเขตนี้", "Totals of the matches in this scope")}</caption>
        <thead><tr>
          <th scope="col">{t(locale, "แมตช์", "Matches")}</th><th scope="col">{t(locale, "ชนะ", "Wins")}</th><th scope="col">{t(locale, "แพ้", "Losses")}</th>
          <th scope="col">{t(locale, "ไม่ทราบผล", "Unknown")}</th><th scope="col">{t(locale, "อัตราชนะ", "Win rate")}</th>
        </tr></thead>
        <tbody><tr data-block="totals"><th scope="row">{MATCH_LABEL(locale, totals.matches)}</th><ResultCells locale={locale} row={totals} /></tr></tbody>
      </table></div>
      <PatchesInside locale={locale} model={model} />
      <p className="a01-caption">{t(locale, "อัตราชนะนับเฉพาะแมตช์ที่ทราบผล · แมตช์ที่ไม่ทราบผลแสดงแยกและไม่นับเป็นแพ้", "Win rate counts only matches with a known result · a match with an unknown result is shown apart and never counted as a loss")}</p>
      <p className="a01-caption"><button type="button" className="a01-link" data-link="maps" onClick={onOpenMaps}>{t(locale, "ดูแผนที่ของฉันที่ โปรไฟล์ › แผนที่", "See my map at Profile › Maps")}</button></p>
    </Module>

    <Module locale={locale} id="profile-favourites" title={t(locale, "ฮีโร่ที่เล่นบ่อย", "Favourite heroes")} state="ready">
      <div className="a01-table-wrap"><table>
        <caption>{t(locale, `ฮีโร่ที่มีแมตช์มากที่สุด 3 ตัว (จาก ${favourites.heroesTotal} ตัว) เท่ากันให้ตัวที่เล่นแมตช์ล่าสุด`, `The three heroes with most matches (of ${favourites.heroesTotal}); a tie goes to the hero of the newest match`)}</caption>
        <thead><tr>
          <th scope="col">{t(locale, "ฮีโร่", "Hero")}</th><th scope="col">{t(locale, "แมตช์", "Matches")}</th><th scope="col">{t(locale, "ชนะ", "Wins")}</th>
          <th scope="col">{t(locale, "แพ้", "Losses")}</th><th scope="col">{t(locale, "ไม่ทราบผล", "Unknown")}</th><th scope="col">{t(locale, "อัตราชนะ", "Win rate")}</th>
        </tr></thead>
        <tbody>{favourites.heroes.map(hero => {
          const icon = heroIcon(hero.heroId);
          return <tr key={hero.heroId} data-hero={hero.heroId}>
            <th scope="row"><button type="button" className="a01-link" title={t(locale, "กรองโปรไฟล์ตามฮีโร่นี้", "Filter the profile to this hero")} onClick={() => onChooseHero(hero.heroId)}>
              {icon && <img className="a01-profile-icon" src={icon} alt="" />}{displayHeroName(hero.heroId)}</button></th>
            <td>{MATCH_LABEL(locale, hero.matches)}</td><ResultCells locale={locale} row={hero} />
          </tr>;
        })}</tbody>
      </table></div>
      {favourites.leftOutNoHero > 0 && <p className="a01-caption a01-unknown" data-left-out="no-hero">{t(locale, `${favourites.leftOutNoHero} แมตช์ไม่ทราบฮีโร่ของฉัน จึงไม่อยู่ในรายการนี้`, `${favourites.leftOutNoHero} matches with an unknown own hero are not in this list`)}</p>}
      <p className="a01-caption">{t(locale, "เลือกฮีโร่เพื่อกรองมุมมองทั้งหมดของโปรไฟล์ตามฮีโร่นั้น", "Choose a hero to filter every Profile view to that hero")}</p>
    </Module>

    <Module locale={locale} id="profile-form" title={t(locale, "ฟอร์มล่าสุด", "Recent form")} state="ready">
      <p className="a01-caption" data-form-summary>
        {t(locale, `${form.shown} แมตช์ล่าสุด (สูงสุด ${form.requested}) · ชนะ ${form.wins} จาก ${form.knownResults} ที่ทราบผล`, `The ${form.shown} newest matches (up to ${form.requested}) · ${form.wins} wins of ${form.knownResults} known results`)}
        {form.unknownResult > 0 && ` · ${t(locale, `${form.unknownResult} ไม่ทราบผล`, `${form.unknownResult} unknown`)}`}
        {form.leftOutNoDate > 0 && ` · ${t(locale, `${form.leftOutNoDate} แมตช์ไม่ทราบวันที่ ไม่อยู่ในฟอร์ม`, `${form.leftOutNoDate} without a date are not in the form`)}`}
      </p>
      <div className="a01-activity-tools"><button type="button" className="a01-link" aria-pressed={formAsTable} onClick={() => setFormAsTable(value => !value)}>{formAsTable ? t(locale, "ดูเป็นแถบ", "Show strip") : t(locale, "ดูเป็นตาราง", "Show table")}</button></div>
      {formAsTable ? <div className="a01-table-wrap"><table>
        <caption>{t(locale, "แมตช์ล่าสุด ใหม่สุดก่อน", "Newest matches, newest first")}</caption>
        <thead><tr><th scope="col">{t(locale, "วันที่", "Date")}</th><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th><th scope="col">{t(locale, "ผล", "Result")}</th><th scope="col" /></tr></thead>
        <tbody>{form.items.map(item => <tr key={item.matchId} data-match={item.matchId}>
          <th scope="row">{dateText(item.dateMs, locale)}</th><td>{item.ownHero ? displayHeroName(item.ownHero) : UNKNOWN_MARK}</td><td>{resultText(locale, item.result)}</td>
          <td><button type="button" className="a01-link" onClick={() => onOpenMatch(item.matchId)}>{t(locale, "เปิดแมตช์", "Open match")}</button></td></tr>)}</tbody>
      </table></div> : <ol className="a01-form" aria-label={t(locale, "ผลของแมตช์ล่าสุด ใหม่สุดก่อน", "Results of the newest matches, newest first")}>
        {form.items.map(item => <li key={item.matchId}><button type="button" className="a01-form-cell" data-result={item.result ?? "unknown"} onClick={() => onOpenMatch(item.matchId)}
          aria-label={`${dateText(item.dateMs, locale)}: ${resultText(locale, item.result)}`} title={`${dateText(item.dateMs, locale)} · ${resultText(locale, item.result)}`}>{RESULT_MARK(locale, item.result)}</button></li>)}
      </ol>}
      <ul className="a01-legend" aria-label={t(locale, "คำอธิบายสัญลักษณ์", "Legend")}>
        <li><span className="a01-form-cell" data-result="win" aria-hidden="true">{RESULT_MARK(locale, "win")}</span>{t(locale, "ชนะ", "win")}</li>
        <li><span className="a01-form-cell" data-result="loss" aria-hidden="true">{RESULT_MARK(locale, "loss")}</span>{t(locale, "แพ้", "loss")}</li>
        <li><span className="a01-form-cell" data-result="unknown" aria-hidden="true">{UNKNOWN_MARK}</span>{t(locale, "ไม่ทราบผล", "result unknown")}</li>
      </ul>
    </Module>
  </div>;
}

// ---------------------------------------------------------------- UI-047 Trends

const CHART = { width: 640, height: 220, left: 56, right: 14, top: 14, bottom: 26 };

/** The line chart: match order on x (date order), the raw value of every match as a point, the moving average as a dashed line. */
function TrendChart({ locale, series, onOpenMatch }: { locale: Locale; series: TrendSeries; onOpenMatch: (matchId: string) => void }) {
  const { points } = series;
  const values = points.flatMap(point => (point.average === null ? [point.value] : [point.value, point.average]));
  const low = Math.min(...values);
  const high = Math.max(...values);
  const span = high - low || Math.max(1, Math.abs(high) || 1);
  const yMin = high === low ? low - span / 2 : low;
  const yMax = high === low ? high + span / 2 : high;
  const plotW = CHART.width - CHART.left - CHART.right;
  const plotH = CHART.height - CHART.top - CHART.bottom;
  const x = (index: number) => CHART.left + (points.length === 1 ? plotW / 2 : (index / (points.length - 1)) * plotW);
  const y = (value: number) => CHART.top + plotH - ((value - yMin) / (yMax - yMin)) * plotH;
  const raw = points.map((point, index) => `${x(index).toFixed(1)},${y(point.value).toFixed(1)}`).join(" ");
  const average = points.flatMap((point, index) => (point.average === null ? [] : [`${x(index).toFixed(1)},${y(point.average).toFixed(1)}`])).join(" ");
  return <svg className="a01-trend" viewBox={`0 0 ${CHART.width} ${CHART.height}`} role="group" data-metric={series.id}
    aria-label={t(locale, `แนวโน้ม ${series.th} ตามลำดับวันที่ของแมตช์`, `Trend of ${series.en} in match date order`)}>
    <line className="a01-trend-axis" x1={CHART.left} x2={CHART.left} y1={CHART.top} y2={CHART.top + plotH} />
    <line className="a01-trend-axis" x1={CHART.left} x2={CHART.width - CHART.right} y1={CHART.top + plotH} y2={CHART.top + plotH} />
    <text className="a01-trend-label" x={CHART.left - 6} y={CHART.top + 4} textAnchor="end">{number(yMax)}</text>
    <text className="a01-trend-label" x={CHART.left - 6} y={CHART.top + plotH} textAnchor="end">{number(yMin)}</text>
    <text className="a01-trend-label" x={CHART.left} y={CHART.height - 6} textAnchor="start">{dayText(points[0]!.dateMs)}</text>
    <text className="a01-trend-label" x={CHART.width - CHART.right} y={CHART.height - 6} textAnchor="end">{dayText(points[points.length - 1]!.dateMs)}</text>
    {points.length > 1 && <polyline className="a01-trend-line" points={raw} fill="none" />}
    {average && <polyline className="a01-trend-average" points={average} fill="none" />}
    {points.map((point, index) => <circle key={point.matchId} className="a01-trend-point" data-match={point.matchId} cx={x(index)} cy={y(point.value)} r={4} role="button" tabIndex={0}
      aria-label={`${dayText(point.dateMs)}: ${number(point.value)} — ${t(locale, "เปิดแมตช์", "open match")}`} onClick={() => onOpenMatch(point.matchId)}
      onKeyDown={event => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); onOpenMatch(point.matchId); } }}><title>{`${dayText(point.dateMs)} · ${number(point.value)}`}</title></circle>)}
  </svg>;
}

/** UI-047: one value at a time as a line over the matches of one patch, with the moving average and the same numbers as a table. */
export function ProfileTrendsView({ locale, model, metric, onMetric, onOpenMatch }: {
  locale: Locale; model: TrendsModel; metric: string; onMetric: (id: string) => void; onOpenMatch: (matchId: string) => void;
}) {
  const [asTable, setAsTable] = useState(false);
  const title = t(locale, "แนวโน้มของฉัน", "My trends");
  if (model.state !== "ready") return <NotReady locale={locale} model={model} id="profile-trends" title={title} />;
  const series = (model.series as Record<string, TrendSeries | undefined>)[metric] ?? (model.series as Record<string, TrendSeries | undefined>)[TRENDS_METRICS[0]!.id]!;
  return <Module locale={locale} id="profile-trends" title={title} state="ready">
    <div className="a01-seg" role="group" aria-label={t(locale, "เลือกค่าที่จะดู", "Choose the value")}>
      {TRENDS_METRICS.map(def => <button key={def.id} type="button" aria-pressed={def.id === series.id} onClick={() => onMetric(def.id)}>{t(locale, def.th, def.en)}</button>)}
    </div>
    <p className="a01-caption" data-trend-summary>
      {t(locale, `วาด ${series.drawn} แมตช์`, `${series.drawn} ${series.drawn === 1 ? "match" : "matches"} drawn`)}
      {` · ${t(locale, `ไม่นับ ${series.leftOut} แมตช์`, `${series.leftOut} left out`)}`}
      {series.unknown > 0 && ` (${t(locale, `${series.unknown} ไม่มีค่านี้`, `${series.unknown} without this value`)})`}
      {series.range && ` · ${dayText(series.range.from)} → ${dayText(series.range.to)}`}
    </p>
    {series.drawn === 0 ? <div className="a01-state" role="status"><p className="a01-state-text"><span>{t(locale, "ไม่มีแมตช์ที่มีค่านี้ในขอบเขตนี้", "No match with this value in this scope")}</span></p></div> : <>
      <div className="a01-activity-tools"><button type="button" className="a01-link" aria-pressed={asTable} onClick={() => setAsTable(value => !value)}>{asTable ? t(locale, "ดูเป็นกราฟ", "Show chart") : t(locale, "ดูเป็นตาราง", "Show table")}</button></div>
      {asTable ? <div className="a01-table-wrap"><table>
        <caption>{t(locale, `${series.th} ของแต่ละแมตช์ ตามลำดับวันที่`, `${series.en} of each match in date order`)}</caption>
        <thead><tr><th scope="col">#</th><th scope="col">{t(locale, "วันที่", "Date")}</th><th scope="col">{t(locale, "ฮีโร่", "Hero")}</th><th scope="col">{t(locale, "ค่า", "Value")}</th>
          <th scope="col">{t(locale, `เฉลี่ย ${MOVING_AVERAGE_WINDOW} แมตช์`, `${MOVING_AVERAGE_WINDOW}-match average`)}</th><th scope="col" /></tr></thead>
        <tbody>{series.points.map((point, index) => <tr key={point.matchId} data-match={point.matchId}>
          <th scope="row">{index + 1}</th><td>{dateText(point.dateMs, locale)}</td><td>{point.heroId ? displayHeroName(point.heroId) : UNKNOWN_MARK}</td><td>{number(point.value)}</td>
          <td className={point.average === null ? "a01-unknown" : undefined}>{point.average === null ? UNKNOWN_MARK : number(point.average)}</td>
          <td><button type="button" className="a01-link" onClick={() => onOpenMatch(point.matchId)}>{t(locale, "เปิดแมตช์", "Open match")}</button></td></tr>)}</tbody>
      </table></div> : <TrendChart locale={locale} series={series} onOpenMatch={onOpenMatch} />}
      <ul className="a01-legend" aria-label={t(locale, "คำอธิบายสัญลักษณ์", "Legend")}>
        <li><span className="a01-trend-swatch" data-kind="point" aria-hidden="true" />{t(locale, "จุด = ค่าของหนึ่งแมตช์ (เลือกเพื่อเปิดแมตช์)", "dot = one match's value (choose it to open the match)")}</li>
        <li><span className="a01-trend-swatch" data-kind="average" aria-hidden="true" />{t(locale, `เส้นประ = ค่าเฉลี่ยของ ${MOVING_AVERAGE_WINDOW} แมตช์ล่าสุด เริ่มที่แมตช์ที่ ${MOVING_AVERAGE_WINDOW}`, `dashed line = mean of the last ${MOVING_AVERAGE_WINDOW} matches, from match ${MOVING_AVERAGE_WINDOW} on`)}</li>
      </ul>
      {series.averageReason && <p className="a01-caption a01-unknown" data-average-reason>{locale === "th" ? series.averageReasonTh : series.averageReasonEn}</p>}
    </>}
    <LeftOut locale={locale} model={model} />
    <p className="a01-caption">{t(locale, `ลำดับแมตช์ตามวันที่ในแพตช์ ${model.patch ?? UNKNOWN_MARK} · ค่าที่ไม่มีในข้อมูลสรุปแมตช์ถูกตัดออกและนับเป็นไม่ทราบ ไม่ใช่ศูนย์ · ทุกตัวเลขมาจากแมตช์ของฉันเองในเครื่องนี้`, `Matches in date order within patch ${model.patch ?? UNKNOWN_MARK} · a value the digest does not carry is left out and counted as unknown, never zero · every number comes from my own matches on this PC`)}</p>
  </Module>;
}

// ---------------------------------------------------------------- UI-048 Breakdown

/** UI-048: results split by side, game mode, duration and weekday. Role and lane are listed as not available. */
export function ProfileBreakdownView({ locale, model, rowsById, zone, modeName, onOpenMatch }: {
  locale: Locale; model: BreakdownModel; rowsById: ReadonlyMap<string, ProfileRow>; zone: string;
  /** The name Kohbor already has for a recorded mode id, or null (the view then shows the recorded id). */
  modeName: (mode: number | string) => string | null; onOpenMatch: (matchId: string) => void;
}) {
  const [openCell, setOpenCell] = useState<string | null>(null);
  const title = t(locale, "แยกรายละเอียดผลของฉัน", "My results, broken down");
  if (model.state === "empty") {
    return <Module locale={locale} id="profile-breakdown" title={title} state="empty"><div className="a01-state" role="status"><p className="a01-state-text"><span>{t(locale, "ยังไม่มีแมตช์ในขอบเขตนี้", "No match in this scope yet")}</span></p></div></Module>;
  }
  const labelOf = (split: BreakdownSplit, cell: BreakdownCell | BreakdownUnknown) => {
    if (cell.key === "unknown") return t(locale, "ไม่ทราบ", "unknown");
    if (split.id === "mode") {
      const known = "mode" in cell && cell.mode !== undefined ? modeName(cell.mode) : null;
      return known ?? t(locale, `โหมดรหัส ${cell.key}`, `mode id ${cell.key}`);
    }
    return t(locale, cell.th, cell.en);
  };
  const opened = openCell === null ? null : (() => {
    const [splitId, key] = openCell.split("|");
    const split = model.splits.find(item => item.id === splitId);
    const cell = split ? [...split.rows, ...(split.unknown ? [split.unknown] : [])].find(item => String(item.key) === key) : undefined;
    return split && cell ? { split, cell } : null;
  })();
  return <Module locale={locale} id="profile-breakdown" title={title} state="ready">
    <PatchesInside locale={locale} model={model} />
    {model.splits.map(split => <section key={split.id} className="a01-split" data-split={split.id} data-state={split.state}>
      <h4>{t(locale, split.th, split.en)}</h4>
      {split.state === "loading" || split.unknown === null
        ? <p className="a01-caption a01-unknown" role="status">{t(locale, `กำลังอ่านข้อมูลสรุปแมตช์ ${model.progress.read} จาก ${model.progress.total} แมตช์…`, `Reading digests: ${model.progress.read} of ${model.progress.total} matches…`)}</p>
        : <div className="a01-table-wrap"><table>
          <caption>{t(locale, `ผลของ ${split.total} แมตช์ แยกตาม${split.th}`, `Results of ${split.total} matches by ${split.en.toLowerCase()}`)}</caption>
          <thead><tr>
            <th scope="col">{t(locale, split.th, split.en)}</th><th scope="col">{t(locale, "แมตช์", "Matches")}</th><th scope="col">{t(locale, "ชนะ", "Wins")}</th>
            <th scope="col">{t(locale, "แพ้", "Losses")}</th><th scope="col">{t(locale, "ไม่ทราบผล", "Unknown")}</th><th scope="col">{t(locale, "อัตราชนะ", "Win rate")}</th>
          </tr></thead>
          <tbody>{[...split.rows, split.unknown].map(cell => {
            const id = `${split.id}|${cell.key}`;
            return <tr key={id} data-cell={id} data-unknown={cell.key === "unknown" || undefined}>
              <th scope="row" className={cell.key === "unknown" ? "a01-unknown" : undefined}>{labelOf(split, cell)}{cell.key === "unknown" && <small className="a01-unknown"> · {locale === "th" ? (cell as BreakdownUnknown).reasonTh : (cell as BreakdownUnknown).reasonEn}</small>}</th>
              <td>{cell.matches > 0 ? <button type="button" className="a01-link" aria-expanded={openCell === id} onClick={() => setOpenCell(openCell === id ? null : id)}>{cell.matches}</button> : cell.matches}</td>
              <ResultCells locale={locale} row={cell} />
            </tr>;
          })}</tbody>
        </table></div>}
    </section>)}
    {opened && <div className="a01-hero-matches" data-cell-matches={`${opened.split.id}|${opened.cell.key}`}>
      <h4>{t(locale, `แมตช์: ${labelOf(opened.split, opened.cell)}`, `Matches: ${labelOf(opened.split, opened.cell)}`)}</h4>
      <ul>{opened.cell.matchIds.map(id => {
        const row = rowsById.get(id);
        return <li key={id}><span>{dateText(row?.dateMs ?? null, locale)}</span><span>{row?.ownHero ? displayHeroName(row.ownHero) : UNKNOWN_MARK}</span><span>{resultText(locale, row?.result ?? null)}</span>
          <button type="button" className="a01-link" onClick={() => onOpenMatch(id)}>{t(locale, "เปิดแมตช์", "Open match")}</button></li>;
      })}</ul>
    </div>}
    <section className="a01-split" data-split="role-lane">
      <h4>{t(locale, "บทบาทและเลน", "Role and lane")}</h4>
      <ul className="a01-notavailable">{model.notAvailable.map(item => <li key={item.id} data-id={item.id}><strong>{t(locale, item.th, item.en)}</strong> · {UNKNOWN_MARK} <small className="a01-unknown">{t(locale, "ไม่มีข้อมูล", "not available")} — {locale === "th" ? item.reasonTh : item.reasonEn}</small></li>)}</ul>
    </section>
    <p className="a01-caption">{t(locale, `วันในสัปดาห์ใช้เวลาท้องถิ่นของเครื่องนี้: ${zone} · อัตราชนะนับเฉพาะแมตช์ที่ทราบผล · ไม่ซ่อนแถวที่มีแมตช์น้อย · ทุกตัวเลขมาจากแมตช์ของฉันเองในเครื่องนี้`, `Weekdays use this PC's local time: ${zone} · win rate counts known results only · no row is hidden for having few matches · every number comes from my own matches on this PC`)}</p>
    <LeftOut locale={locale} model={model} />
  </Module>;
}
