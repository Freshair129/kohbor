import { useState, type ReactNode } from "react";
import type { Locale } from "../copy";
import { BUNDLED } from "../replay/bundledIcons";
import { formatReplayMatchDate } from "../replay/replayLibraryModel";
import { SourceBadge, StateNote } from "./AnalyticsFrame";
import { displayHeroName } from "./MatchLibraryList";
import { UNKNOWN_MARK } from "./matchPageModel.mjs";
import {
  HEROES_METRICS, activityDayMatches,
  type ProfileActivityView as ActivityModel, type ProfileAggregateBase, type ProfileHeroesView as HeroesModel, type ProfileRecordsView as RecordsModel, type ProfileRow, type ScopeChip,
} from "./profileViewsModel.mjs";

export const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
export const number = (value: number) => value.toLocaleString("en-US", { maximumFractionDigits: 1 });
export const percent = (value: number) => `${Math.round(value * 100)}%`;
export const heroIcon = (heroId: string) => BUNDLED.icons.get(`hero:${heroId.replace(/^npc_dota_hero_/, "").toLowerCase()}`) ?? null;
export const dateText = (ms: number | null, locale: Locale) => (ms === null ? UNKNOWN_MARK : formatReplayMatchDate(ms, locale, true));
export const resultText = (locale: Locale, result: "win" | "loss" | null) => (result === "win" ? t(locale, "ชนะ", "Win") : result === "loss" ? t(locale, "แพ้", "Loss") : t(locale, "— ไม่ทราบ", "— unknown"));

/** The UI-028 scope chip: which matches, which patch, which hero filter, and how many the filter left out. */
export function ScopeLine({ locale, chip }: { locale: Locale; chip: ScopeChip }) {
  return <p className="a01-scope" role="status" data-scope-chip>
    <span>{locale === "th" ? chip.text : chip.textEn}</span>
    {chip.leftOutText && <small> · {chip.leftOutText}</small>}
  </p>;
}

export function LeftOut({ locale, model }: { locale: Locale; model: Pick<ProfileAggregateBase, "leftOut"> }) {
  if (model.leftOut.length === 0) return null;
  return <details className="a01-leftout" data-count={model.leftOut.length}>
    <summary>{t(locale, `ไม่นับ ${model.leftOut.length} แมตช์`, `${model.leftOut.length} matches left out`)}</summary>
    <ul>{model.leftOut.map(item => <li key={item.matchId}>{locale === "th" ? item.reasonTh : item.reasonEn}</li>)}</ul>
  </details>;
}

export function Module({ locale, id, title, state, children }: { locale: Locale; id: string; title: string; state: string; children: ReactNode }) {
  return <section className="a01-module" data-module={id} data-state={state}><header><h3>{title}</h3><SourceBadge locale={locale} /></header>{children}</section>;
}

/** Why an aggregate view shows no figure yet: refused scope, still reading, or nothing to read. One reason, no number. */
export function NotReady({ locale, model, id, title }: { locale: Locale; model: ProfileAggregateBase; id: string; title: string }) {
  const why = locale === "th" ? model.reasonTh : model.reasonEn;
  const hint = model.state === "mixed_patch" ? t(locale, "เลือกแพตช์จากช่องแพตช์ด้านบน", "Choose a patch in the patch box above")
    : model.state === "loading" ? t(locale, `อ่านแล้ว ${model.progress.read} จาก ${model.progress.total} แมตช์`, `${model.progress.read} of ${model.progress.total} matches read`) : undefined;
  return <Module locale={locale} id={id} title={title} state={model.state}>
    <StateNote reason={why ?? UNKNOWN_MARK} hint={hint} />
    <LeftOut locale={locale} model={model} />
  </Module>;
}

export const MATCH_LABEL = (locale: Locale, count: number) => (count === 1 ? t(locale, "1 แมตช์", "1 match") : t(locale, `${count} แมตช์`, `${count} matches`));

/** A mean with the number of matches behind it, and the number that did not carry the value (unknown, never zero). */
function MeanCell({ locale, stat, matches }: { locale: Locale; stat: { mean: number | null; n: number; unknown: number }; matches: number }) {
  return <td className={stat.mean === null ? "a01-unknown" : undefined} data-n={stat.n}>
    {stat.mean === null ? UNKNOWN_MARK : number(stat.mean)}
    <small className="a01-unknown"> · n={stat.n}/{matches}{stat.unknown > 0 ? ` · ${t(locale, `${stat.unknown} ไม่ทราบ`, `${stat.unknown} unknown`)}` : ""}</small>
  </td>;
}

/** UI-042: one row per hero the owner played. Choosing a row lists that hero's matches in the scope. */
export function ProfileHeroesView({ locale, model, rowsById, openHero, onOpenHero, onOpenMatch }: {
  locale: Locale; model: HeroesModel; rowsById: ReadonlyMap<string, ProfileRow>; openHero: string | null;
  onOpenHero: (heroId: string | null) => void; onOpenMatch: (matchId: string) => void;
}) {
  const title = t(locale, "ฮีโร่ที่ฉันเล่น", "Heroes I played");
  if (model.state !== "ready") return <NotReady locale={locale} model={model} id="profile-heroes" title={title} />;
  const chosen = model.heroes.find(hero => hero.heroId === openHero) ?? null;
  return <Module locale={locale} id="profile-heroes" title={title} state="ready">
    <div className="a01-table-wrap"><table>
      <caption>{t(locale, "ค่าเฉลี่ยตอนจบแมตช์ของแต่ละฮีโร่ พร้อมจำนวนแมตช์ที่อยู่เบื้องหลัง", "End-of-match means per hero, each with the number of matches behind it")}</caption>
      <thead><tr>
        <th scope="col">{t(locale, "ฮีโร่", "Hero")}</th>
        <th scope="col">{t(locale, "แมตช์", "Matches")}</th>
        <th scope="col">{t(locale, "ชนะ–แพ้", "Win–loss")}</th>
        <th scope="col">{t(locale, "อัตราชนะ", "Win rate")}</th>
        {HEROES_METRICS.map(def => <th key={def.id} scope="col">{t(locale, def.th, def.en)}</th>)}
      </tr></thead>
      <tbody>{model.heroes.map(hero => {
        const icon = heroIcon(hero.heroId);
        return <tr key={hero.heroId} data-hero={hero.heroId} data-open={hero.heroId === openHero}>
          <th scope="row"><button type="button" className="a01-link" aria-expanded={hero.heroId === openHero} onClick={() => onOpenHero(hero.heroId === openHero ? null : hero.heroId)}>
            {icon && <img className="a01-profile-icon" src={icon} alt="" />}{displayHeroName(hero.heroId)}</button></th>
          <td>{MATCH_LABEL(locale, hero.matches)}</td>
          <td>{hero.wins}–{hero.losses}{hero.unknownResult > 0 && <small className="a01-unknown"> · {t(locale, `${hero.unknownResult} ไม่ทราบผล`, `${hero.unknownResult} result unknown`)}</small>}</td>
          <td className={hero.winRate === null ? "a01-unknown" : undefined}>{hero.winRate === null ? UNKNOWN_MARK : percent(hero.winRate)}
            <small className="a01-unknown"> · {t(locale, `${hero.wins} จาก ${hero.knownResults} ที่ทราบผล`, `${hero.wins} of ${hero.knownResults} known`)}</small></td>
          {HEROES_METRICS.map(def => <MeanCell key={def.id} locale={locale} stat={hero.metrics[def.id as keyof typeof hero.metrics]} matches={hero.matches} />)}
        </tr>;
      })}</tbody>
    </table></div>
    {chosen && <div className="a01-hero-matches" data-hero={chosen.heroId}>
      <h4>{t(locale, `แมตช์ของ ${displayHeroName(chosen.heroId)} ในขอบเขตนี้`, `Matches of ${displayHeroName(chosen.heroId)} in this scope`)}</h4>
      <ul>{chosen.matchIds.map(id => {
        const row = rowsById.get(id);
        return <li key={id}><span>{dateText(row?.dateMs ?? null, locale)}</span><span>{resultText(locale, row?.result ?? null)}</span>
          <button type="button" className="a01-link" onClick={() => onOpenMatch(id)}>{t(locale, "เปิดแมตช์", "Open match")}</button></li>;
      })}</ul>
    </div>}
    <LeftOut locale={locale} model={model} />
    <p className="a01-caption">{t(locale, "อัตราชนะนับเฉพาะแมตช์ที่ทราบผล · ค่าที่ไม่มีในข้อมูลสรุปแมตช์ถูกตัดออกจากค่าเฉลี่ยและนับเป็นไม่ทราบ ไม่ใช่ศูนย์ · ทุกตัวเลขมาจากแมตช์ของฉันเองในเครื่องนี้", "Win rate counts only matches with a known result · a value the digest does not carry is left out of the mean and counted as unknown, never zero · every number comes from my own matches on this PC")}</p>
  </Module>;
}

/** UI-043: the best and the worst of each value, each with its hero, date and a link that opens the match. */
export function ProfileRecordsView({ locale, model, onOpenMatch }: { locale: Locale; model: RecordsModel; onOpenMatch: (matchId: string) => void }) {
  const title = t(locale, "สถิติสูงสุดและต่ำสุดของฉัน", "My records");
  if (model.state !== "ready") return <NotReady locale={locale} model={model} id="profile-records" title={title} />;
  const cell = (entry: RecordsModel["records"][number]["best"]) => {
    if (!entry) return <td className="a01-unknown">{UNKNOWN_MARK}</td>;
    return <td>
      <strong>{number(entry.value)}</strong>
      <span className="a01-record-where"> {entry.heroId ? displayHeroName(entry.heroId) : UNKNOWN_MARK} · {dateText(entry.dateMs, locale)}</span>
      {entry.tied > 1 && <small className="a01-unknown"> · {t(locale, `เท่ากัน ${entry.tied} แมตช์ แสดงแมตช์ล่าสุด`, `${entry.tied} matches tie; the newest is shown`)}</small>}
      {" "}<button type="button" className="a01-link" onClick={() => onOpenMatch(entry.matchId)}>{t(locale, "เปิดแมตช์", "Open match")}</button>
    </td>;
  };
  return <Module locale={locale} id="profile-records" title={title} state="ready">
    <div className="a01-table-wrap"><table>
      <caption>{t(locale, "ค่าตอนจบแมตช์ของฉัน ดีที่สุดและแย่ที่สุดในขอบเขตนี้", "My end-of-match values, best and worst in this scope")}</caption>
      <thead><tr>
        <th scope="col">{t(locale, "ค่า", "Value")}</th>
        <th scope="col">{t(locale, "ดีที่สุด", "Best")}</th>
        <th scope="col">{t(locale, "แย่ที่สุด", "Worst")}</th>
        <th scope="col">{t(locale, "แมตช์ที่เทียบ", "Matches compared")}</th>
      </tr></thead>
      <tbody>{model.records.map(row => <tr key={row.id} data-metric={row.id}>
        <th scope="row">{t(locale, row.th, row.en)}{row.direction === "lower" && <small className="a01-unknown"> · {t(locale, "ยิ่งน้อยยิ่งดี", "lower is better")}</small>}</th>
        {cell(row.best)}
        {cell(row.worst)}
        <td>{row.compared}{row.unknown > 0 && <small className="a01-unknown"> · {t(locale, `${row.unknown} ไม่ทราบ`, `${row.unknown} unknown`)}</small>}</td>
      </tr>)}</tbody>
    </table></div>
    <LeftOut locale={locale} model={model} />
    <p className="a01-caption">{t(locale, `เทียบจาก ${model.counted} แมตช์ที่มีข้อมูลสรุป · ค่าที่ไม่มีในข้อมูลสรุปแมตช์ถูกตัดออกและนับเป็นไม่ทราบ ไม่ใช่ศูนย์ · ทุกตัวเลขมาจากแมตช์ของฉันเองในเครื่องนี้`, `Compared over ${model.counted} matches with a digest · a value the digest does not carry is left out and counted as unknown, never zero · every number comes from my own matches on this PC`)}</p>
  </Module>;
}

const WEEKDAYS: Array<[string, string]> = [["จ.", "Mon"], ["อ.", "Tue"], ["พ.", "Wed"], ["พฤ.", "Thu"], ["ศ.", "Fri"], ["ส.", "Sat"], ["อา.", "Sun"]];

/** UI-044: a calendar heat grid read by position and number as well as colour, with a table view and a day list. */
export function ProfileActivityView({ locale, model, rowsById, zone, onOpenMatch }: {
  locale: Locale; model: ActivityModel; rowsById: ReadonlyMap<string, ProfileRow>; zone: string; onOpenMatch: (matchId: string) => void;
}) {
  const [asTable, setAsTable] = useState(false);
  const [day, setDay] = useState<string | null>(null);
  const title = t(locale, "กิจกรรมการเล่น", "Play activity");
  if (model.state === "empty") {
    return <Module locale={locale} id="profile-activity" title={title} state="empty">
      <StateNote reason={model.leftOutNoDate > 0 ? t(locale, `ไม่มีแมตช์ที่รู้วันที่ (${model.leftOutNoDate} แมตช์ไม่ทราบวันที่)`, `No match with a known date (${model.leftOutNoDate} without a date)`) : t(locale, "ยังไม่มีแมตช์ในขอบเขตนี้", "No match in this scope yet")} />
    </Module>;
  }
  const dayIds = day ? activityDayMatches(model, day) : [];
  return <Module locale={locale} id="profile-activity" title={title} state="ready">
    <p className="a01-caption" data-activity-summary>
      {t(locale, `${model.total} แมตช์ · เล่น ${model.daysPlayed} วัน · ไม่ทราบวันที่ ${model.leftOutNoDate} แมตช์ (ไม่ลงในปฏิทิน)`, `${model.total} matches · ${model.daysPlayed} days played · ${model.leftOutNoDate} without a date (not on the calendar)`)}
      {model.outsideRange > 0 && ` · ${t(locale, `${model.outsideRange} แมตช์เก่ากว่า 53 สัปดาห์ที่แสดง`, `${model.outsideRange} older than the 53 weeks shown`)}`}
      {` · ${t(locale, `เขตเวลาของเครื่องนี้: ${zone}`, `This PC's time zone: ${zone}`)}`}
    </p>
    <div className="a01-activity-tools"><button type="button" className="a01-link" aria-pressed={asTable} onClick={() => setAsTable(value => !value)}>{asTable ? t(locale, "ดูเป็นปฏิทิน", "Show calendar") : t(locale, "ดูเป็นตาราง", "Show table")}</button></div>
    {asTable ? <div className="a01-table-wrap"><table>
      <caption>{t(locale, "จำนวนแมตช์ต่อวัน", "Matches per day")}</caption>
      <thead><tr><th scope="col">{t(locale, "วัน", "Day")}</th><th scope="col">{t(locale, "แมตช์", "Matches")}</th></tr></thead>
      <tbody>{model.cells.filter(cell => cell.count > 0).map(cell => <tr key={cell.day}>
        <th scope="row"><button type="button" className="a01-link" onClick={() => setDay(cell.day)}>{cell.day}</button></th><td>{cell.count}</td></tr>)}</tbody>
    </table></div> : <div className="a01-activity" role="group" aria-label={t(locale, "ปฏิทินแมตช์ แถว = วันในสัปดาห์ เริ่มวันจันทร์ คอลัมน์ = สัปดาห์", "Match calendar: rows are weekdays from Monday, columns are weeks")}>
      <div className="a01-activity-grid" style={{ gridTemplateColumns: `auto repeat(${model.weeks.length}, var(--a01-activity-cell, 22px))` }}>
        {WEEKDAYS.map((name, slot) => <div className="a01-activity-row" key={name[1]}>
          <span className="a01-activity-weekday" aria-hidden="true">{t(locale, name[0], name[1])}</span>
          {model.weeks.map((week, index) => {
            const cell = week[slot];
            if (!cell) return <span className="a01-activity-gap" key={index} aria-hidden="true" />;
            return <button key={index} type="button" className="a01-activity-cell" data-level={cell.level} data-count={cell.count} aria-pressed={cell.day === day}
              aria-label={`${cell.day}: ${MATCH_LABEL(locale, cell.count)}`} title={`${cell.day} · ${cell.count}`}
              onClick={() => setDay(cell.day === day ? null : cell.day)}>{cell.count > 0 ? cell.count : ""}</button>;
          })}
        </div>)}
      </div>
    </div>}
    <ul className="a01-legend" aria-label={t(locale, "คำอธิบายสัญลักษณ์", "Legend")}>
      <li><span className="a01-activity-swatch" data-level="0" aria-hidden="true" />{t(locale, "ไม่มีแมตช์ในคลัง", "no match in the library")}</li>
      {[1, 2, 3, 4].map(level => <li key={level}><span className="a01-activity-swatch" data-level={level} aria-hidden="true" />{t(locale, `ระดับ ${level} (เทียบวันที่เล่นมากสุด ${MATCH_LABEL(locale, model.maxCount)})`, `level ${level} (against the busiest day, ${MATCH_LABEL(locale, model.maxCount)})`)}</li>)}
      <li>{t(locale, "ตัวเลขในช่อง = จำนวนแมตช์ของวันนั้น", "number in a cell = matches that day")}</li>
    </ul>
    {day && <div className="a01-day-matches" data-day={day}>
      <h4>{t(locale, `แมตช์ของวันที่ ${day}`, `Matches on ${day}`)}</h4>
      {dayIds.length === 0 ? <p className="a01-caption">{t(locale, "ไม่มีแมตช์ในคลังวันนี้", "No match in the library on this day")}</p> : <ul>{dayIds.map(id => {
        const row = rowsById.get(id);
        return <li key={id}><span>{dateText(row?.dateMs ?? null, locale)}</span><span>{row?.ownHero ? displayHeroName(row.ownHero) : UNKNOWN_MARK}</span><span>{resultText(locale, row?.result ?? null)}</span>
          <button type="button" className="a01-link" onClick={() => onOpenMatch(id)}>{t(locale, "เปิดแมตช์", "Open match")}</button></li>;
      })}</ul>}
    </div>}
    <p className="a01-caption">{t(locale, "นับจากวันที่ของแต่ละแมตช์ในคลังเท่านั้น · แมตช์ที่ไม่มีวันที่ไม่ถูกวางลงวันใด", "Counted from each library match's own date only · a match without a date is never placed on a day")}</p>
  </Module>;
}

