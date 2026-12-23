import { useEffect, useMemo, useRef, useState } from "react";
import type { Locale } from "../copy";
import { SourceBadge, StateNote } from "./AnalyticsFrame";
import type { TabContext } from "./MatchTabs";
import { UNKNOWN_MARK } from "./matchPageModel.mjs";
import { N_PERF_MIN, buildPerformanceView, performanceCandidates, type PerformanceLibraryRow, type PerformanceView as PerformanceModel } from "./performanceModel.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);

/** What the host gives the tab: the local library rows and a reader for one earlier match's digest. Nothing leaves this PC. */
export interface PerformanceSource {
  matchId: string;
  dateUtc: string | null;
  library: readonly PerformanceLibraryRow[];
  loadDigest: (matchId: string) => Promise<unknown | null>;
}

const number = (value: number) => value.toLocaleString("en-US", { maximumFractionDigits: 1 });

/** Presentation of one view model: a table with the numbers of the digests and no chart, grade or verdict. */
export function PerformanceView({ locale, model }: { locale: Locale; model: PerformanceModel }) {
  const why = locale === "th" ? model.reasonTh : model.reasonEn;
  const heading = <header><h3>{t(locale, "ประสิทธิภาพเทียบแมตช์ก่อนหน้าของฉัน", "Performance against my earlier matches")}</h3><SourceBadge locale={locale} /></header>;
  if (model.state !== "ready") {
    return <section className="a01-module" data-module="performance" data-state={model.state}>
      {heading}
      <StateNote reason={why ?? UNKNOWN_MARK} hint={model.state === "not_enough" ? t(locale, `ต้องมีอย่างน้อย ${N_PERF_MIN} แมตช์ก่อนหน้าของฮีโร่เดียวกันในแพตช์เดียวกัน จึงจะเทียบได้`, `At least ${N_PERF_MIN} earlier matches of the same hero in the same patch are needed before anything is compared`) : undefined} />
      <LeftOut locale={locale} model={model} />
    </section>;
  }
  return <section className="a01-module" data-module="performance" data-state="ready">
    {heading}
    <p className="a01-caption">{t(locale, `เทียบกับ ${model.counted} แมตช์ก่อนหน้าของฮีโร่เดียวกัน แพตช์ ${model.patch} เฉพาะแมตช์ของฉันเองในเครื่องนี้`, `Compared with ${model.counted} earlier matches of the same hero on patch ${model.patch}, only my own matches on this PC`)}</p>
    <div className="a01-table-wrap"><table>
      <thead><tr>
        <th scope="col">{t(locale, "ค่า", "Value")}</th>
        <th scope="col">{t(locale, "แมตช์นี้", "This match")}</th>
        <th scope="col">{t(locale, "ค่าเฉลี่ย", "Mean")}</th>
        <th scope="col">{t(locale, "มัธยฐาน", "Median")}</th>
        <th scope="col">{t(locale, "จำนวนแมตช์", "Matches")}</th>
      </tr></thead>
      <tbody>{model.metrics.map(row => <tr key={row.id} data-metric={row.id}>
        <th scope="row">{t(locale, row.th, row.en)}</th>
        <td className={row.current.value === null ? "a01-unknown" : undefined} title={row.current.reason ?? undefined}>{row.current.value === null ? UNKNOWN_MARK : number(row.current.value)}</td>
        <td className={row.mean === null ? "a01-unknown" : undefined}>{row.mean === null ? UNKNOWN_MARK : number(row.mean)}</td>
        <td className={row.median === null ? "a01-unknown" : undefined}>{row.median === null ? UNKNOWN_MARK : number(row.median)}</td>
        <td>{row.n}{row.unknown > 0 && <small className="a01-unknown"> · {t(locale, `${row.unknown} ไม่ทราบ`, `${row.unknown} unknown`)}</small>}{!row.enough && <small className="a01-unknown"> · {t(locale, `ต้องมีอย่างน้อย ${N_PERF_MIN} ค่า`, `needs at least ${N_PERF_MIN} known values`)}</small>}</td>
      </tr>)}</tbody>
    </table></div>
    <LeftOut locale={locale} model={model} />
    <p className="a01-caption">{t(locale, "ค่าที่ไม่มีในข้อมูลสรุปแมตช์ถูกตัดออกจากค่าเฉลี่ยและมัธยฐาน และนับเป็นไม่ทราบ ไม่ใช่ศูนย์ ค่าที่มีน้อยกว่า 3 ค่าจะไม่แสดงค่าเฉลี่ยและมัธยฐาน · ตัวเลขทั้งหมดมาจากแมตช์ของฉันเองในเครื่องนี้", "A value the digest does not carry is left out of the mean and median and counted as unknown, never zero; a metric with fewer than 3 known values shows no mean or median · every number comes from my own matches on this PC")}</p>
  </section>;
}

function LeftOut({ locale, model }: { locale: Locale; model: PerformanceModel }) {
  if (model.leftOut.length === 0) return null;
  return <details className="a01-leftout" data-count={model.leftOut.length}>
    <summary>{t(locale, `ไม่นับ ${model.leftOut.length} แมตช์`, `${model.leftOut.length} matches left out`)}</summary>
    <ul>{model.leftOut.map(item => <li key={item.matchId}>{locale === "th" ? item.reasonTh : item.reasonEn}</li>)}</ul>
  </details>;
}

/** The tab: reads only the digests of earlier same-hero, same-patch, ready matches from the host, then renders the view. */
export function PerformanceTab({ ctx, source, patch }: { ctx: TabContext; source: PerformanceSource | null; patch: string | null }) {
  const [digests, setDigests] = useState<Record<string, unknown | null>>({});
  const asked = useRef(new Set<string>());
  const current = useMemo(() => ({
    matchId: source?.matchId ?? "", ownHeroId: ctx.ownHeroId, patch, dateUtc: source?.dateUtc ?? null, digest: ctx.digest,
  }), [source?.matchId, source?.dateUtc, ctx.ownHeroId, patch, ctx.digest]);
  const wanted = useMemo(() => (source ? performanceCandidates({ current, library: source.library }).map(row => row.match_id) : []), [current, source]);

  useEffect(() => {
    if (!source) return;
    let live = true;
    for (const id of wanted) {
      if (asked.current.has(id)) continue;
      asked.current.add(id);
      source.loadDigest(id).then(
        digest => { if (live) setDigests(items => ({ ...items, [id]: digest ?? null })); },
        () => { if (live) setDigests(items => ({ ...items, [id]: null })); },
      );
    }
    return () => { live = false; asked.current = new Set([...asked.current].filter(id => id in digests)); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wanted.join("|"), source]);

  const model = useMemo(() => buildPerformanceView({ current, library: source?.library ?? [], digests }), [current, source, digests]);
  if (!ctx.digest) return <div className="a01-tab"><StateNote reason={t(ctx.locale, "ยังไม่มีสรุปแมตช์ของรีเพลย์นี้", "No digest for this replay yet")} /></div>;
  return <div className="a01-tab"><PerformanceView locale={ctx.locale} model={model} /></div>;
}
