// Replay-style hero cards for the centred Live deck (DEC-REPLAY-INTEGRATION item 10, slice R5; owner amendment
// 2026-11-24: every card has the replay card's full structure).
// Own hero: the full card filled from GSI with labelled, source-tooltipped derived stats. Allies and enemies: the same
// structure in a denser variant, built from the second-monitor card model. Unknown renders "—" or a dashed slot; no
// path traces or enemy value without an admitted source.
import { Fragment, useEffect, useRef, useState, type CSSProperties, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent, type ReactNode } from "react";
import { seconds, type Locale } from "../copy";
import { HeroPortrait } from "../deck/HeroPortrait";
import { displayHeroName } from "../deck/heroName";
import { displayItemName } from "../deck/itemName";
import { GsiSetupHint } from "../deck/OwnLoadout";
import { retainFreshLoadout, type FreshLoadoutCache, type LoadoutViewModel } from "../deck/loadoutModel";
import { ownHeroLifeLabel, type OwnHeroViewModel } from "../deck/ownHeroModel";
import { cardCopy, type HeroCard as CardModel } from "./secondMonitorCards";
import type { OwnFieldCardMode } from "./secondMonitorLayout";
import type { PostGameSummaryView } from "./postGameSummaryModel";
import { dotaIcon } from "./dotaIconSet";
import { compactOwnFieldStats, ownFieldStatsLayout, ownFullCard, teamFullCard, UNKNOWN, type FullHeroCardView, type IconSlotView, type StatCellView } from "./heroCardModel";
import type { CardFit, CardSection } from "./liveFieldLayout";
import { statIconUrl } from "./statIcons/assets";
import {
  HERO_CARD_DISPLAY_EVENT, HERO_CARD_DISPLAY_KEY, normalizeHeroCardDisplay, readHeroCardDisplay, visibleStatKeys,
  type HeroCardDisplay,
} from "../shared/heroCardDisplay.mjs";
import liveStatsPack from "../assets/dota/7010/stats.json";
import type { StatsData } from "../stats/derivedStats";
import "./heroCard.css";

const LIVE_STATS_DATA = liveStatsPack as unknown as StatsData;

type Lang = "th" | "en";
const CARD_SECTION_ORDER: readonly CardSection[] = ["mana", "kda", "name", "econ", "items", "abilities", "stats"];

function reducedFit(fit?: CardFit): { form: Exclude<CardFit["form"], "full">; hide: string } | null {
  if (!fit || fit.form === "full") return null;
  return { form: fit.form, hide: CARD_SECTION_ORDER.filter(section => !fit.show.includes(section)).join(" ") };
}

export function openReducedHeroCard(anchor: HTMLElement, onOpen: (anchor: HTMLElement) => void): void {
  anchor.focus();
  onOpen(anchor);
}

export function handleReducedCardKeyDown(
  event: Pick<ReactKeyboardEvent<HTMLElement>, "key" | "currentTarget" | "preventDefault">,
  onOpen: (anchor: HTMLElement) => void,
): void {
  if (event.key !== "Enter" && event.key !== " ") return;
  event.preventDefault();
  openReducedHeroCard(event.currentTarget, onOpen);
}

function reducedCardAttributes(fit: ReturnType<typeof reducedFit>) {
  return fit ? {
    "data-card-form": fit.form,
    "data-card-hide": fit.hide,
    tabIndex: 0,
    role: "button" as const,
    "aria-haspopup": "dialog" as const,
  } : {};
}

function heroCardDisplayStorage(): Pick<Storage, "getItem"> | undefined {
  try { return typeof window === "undefined" ? undefined : window.localStorage; }
  catch { return undefined; }
}

function useLiveHeroCardDisplay(): HeroCardDisplay {
  const [display, setDisplay] = useState<HeroCardDisplay>(() => readHeroCardDisplay(heroCardDisplayStorage()));
  useEffect(() => {
    const onDisplayChange = (event: Event) => {
      const value = (event as CustomEvent<{ value?: unknown }>).detail?.value;
      setDisplay(value && typeof value === "object"
        ? normalizeHeroCardDisplay(value) : readHeroCardDisplay(heroCardDisplayStorage()));
    };
    const onStorageChange = (event: StorageEvent) => {
      if (event.key === HERO_CARD_DISPLAY_KEY || event.key === null) setDisplay(readHeroCardDisplay(heroCardDisplayStorage()));
    };
    window.addEventListener(HERO_CARD_DISPLAY_EVENT, onDisplayChange);
    window.addEventListener("storage", onStorageChange);
    return () => {
      window.removeEventListener(HERO_CARD_DISPLAY_EVENT, onDisplayChange);
      window.removeEventListener("storage", onStorageChange);
    };
  }, []);
  return display;
}

function cardVisibleStats(view: FullHeroCardView, display: HeroCardDisplay, compactOwnField: boolean): StatCellView[] {
  const keys = visibleStatKeys(display);
  const stats = compactOwnField ? compactOwnFieldStats(view.stats) : view.stats;
  return stats.filter(cell => keys.has(cell.key));
}

export function heroCardCopy(locale: Lang) {
  const th = locale === "th";
  return {
    level: th ? "เลเวล" : "Level",
    kda: "K / D / A",
    lhdn: "LH / DN",
    gold: th ? "ทอง" : "Gold",
    rates: "GPM / XPM",
    hp: "HP",
    mana: th ? "มานา" : "Mana",
    abilities: th ? "สกิล" : "Abilities",
    extras: th ? "สกิลเสริม" : "Extras",
    buffs: th ? "บัฟ" : "Buffs",
    buffsNone: th ? "บัฟ: ยังไม่มีแหล่งข้อมูล" : "Buffs: no source yet",
    items: th ? "ไอเท็ม" : "Items",
    backpack: th ? "ช่องเป้" : "Backpack",
    teleport: th ? "ช่องวาร์ป" : "Teleport slot",
    neutral: th ? "ช่องไอเท็มกลาง" : "Neutral item slot",
    stats: th ? "ค่าสถานะ" : "Stats",
    statNoSource: th ? "ยังไม่มีแหล่งข้อมูล" : "no source yet",
    noData: th ? "ยังไม่มีข้อมูลจากเกม" : "No game data yet",
    oldData: th ? "ข้อมูลเก่า" : "Old data",
    age: th ? "อายุข้อมูล" : "Age",
    empty: th ? "ว่าง" : "Empty",
    unknown: th ? "ไม่ทราบ" : "Unknown",
    notLearned: th ? "ยังไม่เรียน" : "Not learned",
    ready: th ? "พร้อม" : "Ready",
    cooldown: th ? "คูลดาวน์" : "Cooldown",
    charges: th ? "ชาร์จ" : "Charges",
    respawn: th ? "เกิดใหม่ใน" : "Respawns in",
    slot: (n: number) => th ? `ช่อง ${n}` : `Slot ${n}`,
    allyNote: th ? "ชื่อ: ดราฟต์ · ค่าอื่น: ต้องแชร์จากเพื่อน" : "Name: draft · other values: need teammate sharing",
    enemyNote: th ? "ชื่อ: ดราฟต์ · ค่าอื่น: ไม่มีแหล่งข้อมูล" : "Name: draft · other values: no source",
    unnamedNote: th ? "ยังไม่ทราบฮีโร่" : "Hero not identified yet",
  };
}
type Text = ReturnType<typeof heroCardCopy>;

/** Bundled icon when one exists, else the runtime portrait from the installed game, else the neutral initials tile. */
function CardPortrait({ heroId, src, alt }: { heroId: string | null; src: string | null; alt: string }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (src && failed !== src) {
    return <span className="lhc-portrait"><img src={src} alt={alt} decoding="async" draggable={false} onError={() => setFailed(src)} /></span>;
  }
  return <span className="lhc-portrait"><HeroPortrait heroId={heroId} size="md" alt={alt} /></span>;
}

function iconTitle(slot: IconSlotView, place: string, text: Text, stale: boolean): string {
  const parts = [place];
  if (slot.state === "unknown") parts.push(text.unknown);
  else if (slot.state === "empty") parts.push(text.empty);
  else {
    parts.push(`${slot.name ?? UNKNOWN}${slot.rawId ? ` (${slot.rawId})` : ""}`);
    if (slot.level !== null) parts.push(`${text.level} ${slot.level}`);
    if (slot.cast === "not_learned") parts.push(text.notLearned);
  }
  if (slot.cast === "cooldown" && slot.cooldownText) parts.push(`${text.cooldown} ${slot.cooldownText}s`);
  else if (slot.cast === "ready") parts.push(text.ready);
  if (slot.charges !== null) parts.push(`${text.charges} ${slot.charges}`);
  if (stale) parts.push(text.oldData);
  return parts.join(" · ");
}

function Icon({ slot, shape, place, text, stale }: {
  slot: IconSlotView; shape: "ab" | "it" | "bk" | "tp" | "nt"; place: string; text: Text; stale: boolean;
}) {
  const [failed, setFailed] = useState<string | null>(null);
  const image = slot.src && failed !== slot.src ? slot.src : null;
  const title = iconTitle(slot, place, text, stale);
  const classes = ["lhc-ic", `is-${shape}`, `is-${slot.state}`, `cast-${slot.cast}`, slot.ultimate ? "is-ult" : "", image ? "has-img" : "", stale ? "is-stale" : ""]
    .filter(Boolean).join(" ");
  return (
    <span className={classes} title={title} aria-label={title} role="img">
      {image && <img src={image} alt="" draggable={false} onError={() => setFailed(image)} />}
      {!image && slot.state === "filled" && <b aria-hidden="true">{slot.text}</b>}
      {slot.cooldownText && <s aria-hidden="true">{slot.cooldownText}</s>}
      {slot.charges !== null && <em aria-hidden="true">{slot.charges}</em>}
      {slot.maxLevel !== null && slot.level !== null && slot.level > 0 && (
        <i className="lhc-pips" aria-hidden="true">{Array.from({ length: Math.min(slot.level, slot.maxLevel) }, (_, i) => <span key={i} />)}</i>
      )}
    </span>
  );
}

function Bar({ kind, percent, label, value, displayValue = value, low = false, showLabel = true, regenText = null, regenTitle = null }: {
  kind: "hp" | "mp"; percent: number | null; label: string; value: string; displayValue?: string; low?: boolean;
  showLabel?: boolean; regenText?: string | null; regenTitle?: string | null;
}) {
  const accessibleLabel = regenTitle ? `${label}: ${value}. ${regenTitle.split("\n")[0]}` : `${label}: ${value}`;
  return (
    <span className={`lhc-bar is-${kind}${low ? " is-low" : ""}${percent === null ? " is-unknown" : ""}`} role="img" aria-label={accessibleLabel} title={regenTitle ?? `${label}: ${value}`}>
      {percent !== null && <i style={{ width: `${percent}%` }} />}
      <span className={`lhc-bar-num${regenText !== null ? " has-regen" : ""}`}>{showLabel && <><small>{label}</small> </>}{displayValue}</span>
      {regenText !== null && <span className="lhc-bar-regen" aria-hidden="true">{regenText}</span>}
    </span>
  );
}

function regenTitle(kind: "hp" | "mp", textValue: string, sources: string[], basis: string | null, locale: Locale): string {
  const th = locale !== "en";
  const amount = textValue.startsWith("+") ? textValue.slice(1) : textValue;
  const description = kind === "hp"
    ? th ? `ฟื้นฟูพลังชีวิต ${amount} ต่อวินาที` : `HP regeneration ${amount} per second`
    : th ? `ฟื้นฟูมานา ${amount} ต่อวินาที` : `Mana regeneration ${amount} per second`;
  const estimate = th ? "ค่าคาดการณ์จากกฎคำนวณ DERIVED" : "Derived estimate from the stat rules";
  const caveat = "ไม่รวมผลชั่วคราว / without temporary effects";
  return `${description}\n${estimate}\nSources: ${sources.length > 0 ? sources.join("; ") : "unknown"}\n${caveat}${basis ? `\n${basis}` : ""}`;
}

function statTitle(cell: StatCellView, text: Text): string {
  if (cell.derived) {
    const sources = cell.sources.length > 0 ? cell.sources.join("; ") : "unknown";
    return `${cell.accessibleLabel}: ${cell.value}\nSources: ${sources}\nไม่รวมผลชั่วคราว / without temporary effects.${cell.basis ? `\n${cell.basis}` : ""}`;
  }
  return cell.value === UNKNOWN && cell.group !== "rate"
    ? `${cell.accessibleLabel}: ${UNKNOWN} (${text.statNoSource})`
    : `${cell.accessibleLabel}: ${cell.value}`;
}

function StatGlyphs({ cell }: { cell: StatCellView }) {
  return (
    <dt role="img" aria-label={cell.accessibleLabel} title={cell.accessibleLabel}>
      {cell.iconIds.map(iconId => {
        const src = statIconUrl(iconId);
        return src
          ? <img key={iconId} src={src} alt="" aria-hidden="true" draggable={false} />
          : <span key={iconId} className="lhc-stat-icon-fallback" aria-hidden="true">{cell.label}</span>;
      })}
    </dt>
  );
}

/** The sections every card shares, in the replay card's order. */
function CardSections({ view, display, text, locale, abilitiesAge, itemsAge, basisInHeader = false, roomyField = false, ownField = false, compactOwnField = false, statColumns = null }: {
  view: FullHeroCardView; display: HeroCardDisplay; text: Text; locale: Locale; abilitiesAge: number | null; itemsAge: number | null; basisInHeader?: boolean; roomyField?: boolean;
  ownField?: boolean; compactOwnField?: boolean; statColumns?: number | null;
}) {
  const { abilities, items } = view;
  const displayedStats = cardVisibleStats(view, display, compactOwnField);
  const showDerivedBasis = displayedStats.some(cell => cell.derived) && view.derivedBasis && !basisInHeader;
  const statRows = statColumns ? Math.max(1, Math.ceil(displayedStats.length / statColumns)) : null;
  const statGridStyle = statRows ? { gridTemplateRows: `repeat(${statRows}, minmax(12px, 1fr))` } as CSSProperties : undefined;
  return (
    <>
      <div className="lhc-top">
        <span className="lhc-kd" title={`${text.kda}: ${view.kdaText}`}>{view.kdaText}</span>
        {!roomyField && <span title={`${text.lhdn}: ${view.lhdnText}`}>{view.lhdnText}</span>}
        {!roomyField && <span className="lhc-gold" title={`${text.gold}: ${view.goldText}`}>{view.goldText}</span>}
      </div>
      {roomyField && <div className="lhc-econ">
        <span title={`${text.lhdn}: ${view.lhdnText}`}>{view.lhdnText}</span>
        <span className="lhc-gold" title={`${text.gold}: ${view.goldText}`}>{view.goldText}</span>
      </div>}
      <div className="lhc-bars">
        <Bar kind="hp" percent={view.hpPercent} label={text.hp} value={view.hpText}
          displayValue={ownField ? view.hpText.replace(/\s*\/\s*/g, "/") : view.hpText} showLabel={!ownField} low={view.hpLow}
          regenText={display.show.reg ? view.hpRegenText : null} regenTitle={!display.show.reg || view.hpRegenText === null ? null : regenTitle("hp", view.hpRegenText, view.hpRegenSources, view.derivedBasis?.title ?? null, locale)} />
        <Bar kind="mp" percent={view.manaPercent} label={text.mana} value={view.manaText} displayValue={view.manaText} showLabel={!ownField}
          regenText={display.show.reg ? view.manaRegenText : null} regenTitle={!display.show.reg || view.manaRegenText === null ? null : regenTitle("mp", view.manaRegenText, view.manaRegenSources, view.derivedBasis?.title ?? null, locale)} />
      </div>
      <div className={`lhc-row lhc-ab${abilities.stale ? " is-stale" : ""}`} aria-label={text.abilities}
        title={abilities.stale ? `${text.oldData} · ${seconds(abilitiesAge, locale)}` : abilities.known ? undefined : `${text.abilities}: ${text.unknown}`}>
        {abilities.hero.map((slot, index) => <Icon key={slot.key} slot={slot} shape="ab" place={`${text.abilities} ${index + 1}`} text={text} stale={abilities.stale} />)}
        {abilities.extras.length > 0 && <span className="lhc-extras" aria-label={text.extras}>
          {abilities.extras.map(slot => <Icon key={slot.key} slot={slot} shape="ab" place={text.extras} text={text} stale={abilities.stale} />)}
        </span>}
        {display.show.status && <span className="lhc-mods" aria-label={text.buffs} title={view.buffs.length === 0 ? text.buffsNone : undefined}>
          {view.buffs.map(buff => <span key={buff} className="lhc-mod">{buff}</span>)}
        </span>}
      </div>
      <div className={`lhc-row lhc-it${items.stale ? " is-stale" : ""}`} aria-label={text.items}
        title={items.stale ? `${text.oldData} · ${seconds(itemsAge, locale)}` : items.known ? undefined : `${text.items}: ${text.unknown}`}>
        <span className="lhc-main">
          {items.main.map((slot, index) => <Icon key={slot.key} slot={slot} shape="it" place={text.slot(index + 1)} text={text} stale={items.stale} />)}
        </span>
        <span className="lhc-side">
          <span className="lhc-bp" aria-label={text.backpack}>
            {items.backpack.map((slot, index) => <Icon key={slot.key} slot={slot} shape="bk" place={`${text.backpack} B${index + 1}`} text={text} stale={items.stale} />)}
          </span>
          <Icon slot={items.teleport} shape="tp" place={text.teleport} text={text} stale={items.stale} />
          <Icon slot={items.neutral} shape="nt" place={text.neutral} text={text} stale={items.stale} />
        </span>
      </div>
      {displayedStats.length > 0 && <div className="lhc-stat-stack">
        {showDerivedBasis && <div className="lhc-derived-basis" title={view.derivedBasis!.title}>{view.derivedBasis!.label}</div>}
        <dl className={`lhc-stats${compactOwnField ? " is-own-compact" : ""}`} aria-label={text.stats} style={statGridStyle}>
          {displayedStats.map(cell => (
            <div key={cell.key} className={`lhc-stat is-${cell.group} is-${cell.key}${cell.derived ? " is-derived" : ""}${cell.key === "dmg" ? " is-dmg" : ""}${cell.value === UNKNOWN ? " is-unknown" : ""}`} title={statTitle(cell, text)}>
              <StatGlyphs cell={cell} />
              <dd>{cell.value}{cell.gain !== null && <em>{cell.gain}</em>}</dd>
            </div>
          ))}
        </dl>
      </div>}
    </>
  );
}

/** Own hero, full replay-style card. Keeps the last fresh loadout of the same context while the source is stale. */
export function OwnHeroCard({ locale, own, loadout, slot, stale, ageMs, hasLatestResult, headingId, headingLabel, gsiSetup, tile = false, listItem = false, fieldCard = false, wideStats = false, ownFieldMode, youLabel = "You", fit, onOpen }: {
  locale: Locale; own: OwnHeroViewModel; loadout: LoadoutViewModel; slot: number | null; stale: boolean; ageMs: number | null;
  hasLatestResult: boolean; headingId: string; headingLabel: { title: string; latestResult: string };
  gsiSetup?: (replace: boolean) => Promise<string | null>;
  /** Tile layout is used only by the stacked second-monitor mode; the card keeps all replay sections and wraps them. */
  tile?: boolean;
  /** Wrap the card in a list item when it shares the second-monitor team list with the dense cards. */
  listItem?: boolean;
  /** Use the shared replay-card layout as one of the five team slots during a match. */
  fieldCard?: boolean;
  /** Use the wider two-row stat grid when the team column has room. */
  wideStats?: boolean;
  /** Select the own-card ability/item rows from the measured field card size. */
  ownFieldMode?: OwnFieldCardMode;
  youLabel?: string;
  fit?: CardFit;
  onOpen?: (anchor: HTMLElement) => void;
}) {
  const lang: Lang = locale === "en" ? "en" : "th";
  const text = heroCardCopy(lang);
  const [freshCache, setFreshCache] = useState<FreshLoadoutCache | null>(null);
  const presentationKey = JSON.stringify([loadout.source.generation, loadout.source.sessionEpoch, loadout.source.identityRevision,
    loadout.source.heroId, loadout.source.sequence, loadout.items.stale, loadout.items.slots, loadout.abilities.stale, loadout.abilities.tiles]);
  useEffect(() => { setFreshCache(previous => retainFreshLoadout(loadout, previous).cache); }, [presentationKey]);
  const presentation = retainFreshLoadout(loadout, freshCache);
  const view = ownFullCard({ own, items: presentation.items, itemsStale: loadout.items.stale, abilities: presentation.abilities,
    abilitiesStale: loadout.abilities.stale, slot, stale, icons: dotaIcon, statsData: LIVE_STATS_DATA, gameBuild: null });
  const display = useLiveHeroCardDisplay();
  const reduced = reducedFit(fit);
  const isFieldCard = fieldCard || reduced !== null;
  const fieldStatsLayout = ownFieldStatsLayout(ownFieldMode);
  const displayedStats = cardVisibleStats(view, display, fieldStatsLayout.compact);
  const statColumns = isFieldCard ? fieldStatsLayout.compact ? 4 : wideStats ? 8 : 5 : null;
  const style = (view.color ? { "--c": view.color } : {}) as CSSProperties;
  const ageText = `${stale ? text.oldData : text.age} · ${seconds(ageMs, locale)}`;
  const life = ownHeroLifeLabel(own, lang);
  if (isFieldCard) {
    const field = (
      <li className={`lhc lhc-compact lhc-field-card lhc-field-own${wideStats ? " has-wide-stats" : ""}${ownFieldMode ? ` is-own-${ownFieldMode}` : ""}${fieldStatsLayout.compact ? " is-own-compact" : ""}${displayedStats.length ? " has-visible-stats" : " no-visible-stats"}${stale ? " is-stale" : ""}${view.alive === false ? " is-dead" : ""}`}
        style={style} data-testid="live-hero-card-own" data-slot={slot ?? undefined} aria-label={`${youLabel}: ${view.heroName ?? UNKNOWN} · ${life}`}
        {...reducedCardAttributes(reduced)}
        onClick={reduced && onOpen ? (event: ReactMouseEvent<HTMLLIElement>) => openReducedHeroCard(event.currentTarget, onOpen) : undefined}
        onKeyDown={reduced && onOpen ? (event: ReactKeyboardEvent<HTMLLIElement>) => handleReducedCardKeyDown(event, onOpen) : undefined}>
        <div className="lhc-pt">
          <CardPortrait heroId={view.heroId} src={view.portraitSrc} alt={view.heroName ?? text.unknown} />
          <span className="lhc-lv" title={`${text.level} ${view.levelText}`} aria-label={`${text.level} ${view.levelText}`}>{view.levelText}</span>
          {view.respawnText !== null && <span className="lhc-rsp" aria-hidden="true">{view.respawnText}</span>}
        </div>
        <div className="lhc-nm">
          <strong title={view.heroCaption ?? view.heroName ?? undefined}>{view.heroName ?? UNKNOWN}</strong>
          <span className="lhc-you-chip">{youLabel}</span>
          {!wideStats && <span className="lhc-life" title={life}>{life}</span>}
        </div>
        <CardSections view={view} display={display} text={text} locale={locale} abilitiesAge={loadout.abilities.ageMs} itemsAge={loadout.items.ageMs}
          basisInHeader={wideStats || ownFieldMode !== undefined} ownField compactOwnField={fieldStatsLayout.compact} statColumns={statColumns} />
      </li>
    );
    return field;
  }
  const card = (
    <section className={`lhc lhc-full${tile ? " lhc-tile" : ""}${displayedStats.length ? " has-visible-stats" : " no-visible-stats"}${stale ? " is-stale" : ""}${view.alive === false ? " is-dead" : ""}`} style={style}
      aria-labelledby={headingId} data-testid="live-hero-card-own" data-slot={slot ?? undefined}>
      <header className="lhc-head">
        <h1 id={headingId}>{headingLabel.title}</h1>
        {hasLatestResult && <span className="lhc-result">{headingLabel.latestResult}</span>}
        <span className={`lhc-age${stale ? " is-stale" : ""}`} aria-label={ageText}>{ageText}</span>
      </header>
      <div className="lhc-pt">
        <CardPortrait heroId={view.heroId} src={view.portraitSrc} alt={view.heroName ?? text.unknown} />
        <span className="lhc-lv" title={`${text.level} ${view.levelText}`} aria-label={`${text.level} ${view.levelText}`}>{view.levelText}</span>
        {view.respawnText !== null && <span className="lhc-rsp" aria-hidden="true">{view.respawnText}</span>}
      </div>
      <div className="lhc-nm">
        <strong title={view.heroCaption ?? view.heroName ?? undefined}>{view.heroName ?? UNKNOWN}</strong>
        <span className="lhc-life" title={life}>{life}</span>
      </div>
      <CardSections view={view} display={display} text={text} locale={locale} abilitiesAge={loadout.abilities.ageMs} itemsAge={loadout.items.ageMs} />
      {loadout.setupHint && <div className="lhc-hint"><GsiSetupHint locale={lang} gsiSetup={gsiSetup} /></div>}
    </section>
  );

  return listItem ? <li className="lhc-list-item">{card}</li> : card;
}

/** Ally or enemy: the same sections in a denser variant; values without an admitted source are "—" or empty slots. */
function TeamCard({ view, locale, tile = false, fieldCard = false, wideStats = false, roomyField = false, fit, onOpen }: {
  view: FullHeroCardView; locale: Locale; tile?: boolean; fieldCard?: boolean; wideStats?: boolean; roomyField?: boolean;
  fit?: CardFit; onOpen?: (anchor: HTMLElement) => void;
}) {
  const lang: Lang = locale === "en" ? "en" : "th";
  const text = heroCardCopy(lang);
  const cards = cardCopy(lang);
  const display = useLiveHeroCardDisplay();
  const reduced = reducedFit(fit);
  const isFieldCard = fieldCard || reduced !== null;
  const displayedStats = cardVisibleStats(view, display, false);
  const statColumns = isFieldCard ? roomyField || !wideStats ? 5 : 8 : null;
  const style = (view.color ? { "--c": view.color } : {}) as CSSProperties;
  const who = view.side === "enemy" ? cards.enemyMark : cards.ourTeam;
  const note = view.heroName === null ? text.unnamedNote : view.side === "enemy" ? text.enemyNote : text.allyNote;
  return (
    <li className={`lhc lhc-compact${tile ? " lhc-tile" : ""}${isFieldCard ? ` lhc-field-card${wideStats ? " has-wide-stats" : ""}${roomyField ? " is-roomy-field" : " is-compact-fit"}` : ""}${displayedStats.length ? " has-visible-stats" : " no-visible-stats"} is-${view.side}${view.heroName ? "" : " is-unknown"}`} style={style} title={note}
      data-testid={`live-hero-card-${view.key}`} data-slot={view.slot ?? undefined} aria-label={`${who}: ${view.heroName ?? UNKNOWN} · ${note}`}
      {...reducedCardAttributes(reduced)}
      onClick={reduced && onOpen ? (event: ReactMouseEvent<HTMLLIElement>) => openReducedHeroCard(event.currentTarget, onOpen) : undefined}
      onKeyDown={reduced && onOpen ? (event: ReactKeyboardEvent<HTMLLIElement>) => handleReducedCardKeyDown(event, onOpen) : undefined}>
      <div className="lhc-pt">
        <CardPortrait heroId={view.heroId} src={view.portraitSrc} alt={view.heroName ?? UNKNOWN} />
        <span className="lhc-lv" aria-label={`${text.level} ${view.levelText}`}>{view.levelText}</span>
      </div>
      <div className="lhc-nm">
        <strong title={view.heroName ?? undefined}>{view.heroName ?? UNKNOWN}</strong>
        {view.ult && <span className={`lhc-ult is-${view.ult.state}`} title={`${cards.ult}: ${cards.state[view.ult.state]}`}
          aria-label={`${cards.ult}: ${cards.state[view.ult.state]}`} />}
      </div>
      <CardSections view={view} display={display} text={text} locale={locale} abilitiesAge={null} itemsAge={null} roomyField={roomyField} statColumns={statColumns} />
    </li>
  );
}

/** One dense replay-structure card for a mixed second-monitor team list. */
export function CompactHeroCardItem({ card, locale, tile = false, fieldCard = false, wideStats = false, roomyField = false, fit, onOpenCard }: {
  card: CardModel; locale: Locale; tile?: boolean; fieldCard?: boolean; wideStats?: boolean; roomyField?: boolean;
  fit?: CardFit; onOpenCard?: (card: CardModel, anchor: HTMLElement) => void;
}) {
  return <TeamCard view={teamFullCard(card, dotaIcon)} locale={locale} tile={tile} fieldCard={fieldCard} wideStats={wideStats} roomyField={roomyField} fit={fit}
    onOpen={onOpenCard ? anchor => onOpenCard(card, anchor) : undefined} />;
}

/** A team column of cards (four allies, or five enemies), each from the second-monitor card model. */
export function CompactHeroCards({ cards, locale, label, tile = false, fieldCard = false, fieldDirection = "column", wideStats = false, roomyField = false, renderOwn, fit, onOpenCard }: {
  cards: CardModel[]; locale: Locale; label: string; tile?: boolean; fieldCard?: boolean; wideStats?: boolean; roomyField?: boolean;
  fieldDirection?: "column" | "row";
  fit?: CardFit;
  onOpenCard?: (card: CardModel, anchor: HTMLElement) => void;
  renderOwn?: (card: CardModel, fit?: CardFit, onOpenCard?: (card: CardModel, anchor: HTMLElement) => void) => ReactNode;
}) {
  return (
    <ul className={`lhc-list${tile ? " lhc-list-tile" : ""}${fieldCard ? ` lhc-list-field lhc-list-field-${fieldDirection}` : ""}`} aria-label={label}>
      {cards.map(card => card.side === "own" && renderOwn
        ? <Fragment key={card.key}>{fit && fit.form !== "full" ? renderOwn(card, fit, onOpenCard) : renderOwn(card)}</Fragment>
        : <CompactHeroCardItem key={card.key} card={card} locale={locale} tile={tile} fieldCard={fieldCard} wideStats={wideStats} roomyField={roomyField} fit={fit} onOpenCard={onOpenCard} />)}
    </ul>
  );
}

type FinalCardView = PostGameSummaryView["frozenCards"][number];

function finalCardCopy(th: boolean) {
  return {
    you: th ? "คุณ" : "You",
    final: th ? "ค่าสุดท้าย" : "Final",
    level: (n: string) => th ? `เลเวล ${n}` : `Level ${n}`,
    levelUnknown: th ? "ไม่ทราบเลเวล" : "Level unknown",
    kdaCaption: th ? "คิล / ตาย / ช่วย" : "K / D / A",
    kills: th ? "คิล" : "Kills", deaths: th ? "ตาย" : "Deaths", assists: th ? "ช่วย" : "Assists",
    lhdnTip: th ? "ครีป / ปฏิเสธ" : "Last hits / Denies",
    gpmTip: th ? "ทองต่อนาที" : "Gold per minute",
    xpmTip: th ? "ค่าประสบการณ์ต่อนาที" : "Experience per minute",
    netWorth: th ? "มูลค่าสุทธิ" : "Net worth",
    unknown: th ? "ไม่ทราบ" : "unknown",
    netWorthUnknown: th ? "ไม่ทราบ" : "Unknown",
    netWorthMissingTip: th ? "ไม่มีค่ามูลค่าสุทธิของฮีโร่นี้ จึงไม่แสดงแถบเปรียบเทียบ" : "No net worth value for this hero, so the comparison bar is hidden.",
    barTip: (p: number) => th ? `${p}% ของมูลค่าสุทธิสูงสุดในการ์ดที่แสดง` : `${p}% of the highest net worth among the cards shown`,
    barLeaderTip: th ? "สูงสุดในการ์ดที่มีข้อมูล" : "Highest among cards with data",
    barSingleTip: th ? "มีค่าเดียว จึงยังเทียบไม่ได้" : "Only one value is known, so there is nothing to compare yet.",
    needsReplayChip: th ? "รอรีเพลย์" : "Needs replay",
    needsReplayMessage: th ? "ค่าสุดท้ายของฮีโร่นี้มาจากรีเพลย์เท่านั้น" : "Final values for this hero come only from the replay.",
    needsReplayTip: th ? "แยกรีเพลย์ของแมตช์นี้เพื่อดูค่า" : "Parse this match's replay to see them.",
    notInReplayChip: th ? "ไม่พบในรีเพลย์" : "Not in replay",
    notInReplayMessage: th ? "ไม่พบฮีโร่นี้ในรีเพลย์ที่แยกแล้ว" : "This hero was not found in the parsed replay.",
    unknownHero: th ? "ไม่ทราบฮีโร่" : "Unknown hero",
    slot: (n: number) => th ? `ช่อง ${n}` : `Slot ${n}`,
    items: th ? "ไอเท็มสุดท้าย" : "Final items",
    itemsUnknown: th ? "ไม่ทราบไอเท็ม" : "Items unknown",
    itemNone: (n: number) => th ? `ช่อง ${n}: ไม่มีไอเท็มในข้อมูล` : `Slot ${n}: no item recorded`,
    itemTip: (name: string, n: number) => th ? `${name} · ช่อง ${n}` : `${name} · Slot ${n}`,
  };
}
type FinalCopy = ReturnType<typeof finalCardCopy>;

const UNKNOWN_VALUE = "—";

/** A visible dash for one missing value, with a spoken "unknown" so it is never silent. */
function Unknown({ copy }: { copy: FinalCopy }) {
  return <><span className="live-postgame-final-card-unknown" aria-hidden="true">{UNKNOWN_VALUE}</span><span className="live-postgame-final-card-vh">{copy.unknown}</span></>;
}

function FinalItemWell({ id, index, copy }: { id: string | null; index: number; copy: FinalCopy }) {
  const [failed, setFailed] = useState(false);
  const n = index + 1;
  if (!id) return <span role="listitem" className="live-postgame-final-card-item is-empty" aria-label={copy.itemNone(n)} />;
  const icon = failed ? null : dotaIcon("item", id);
  const name = displayItemName(id)?.name ?? id.replace(/^item_/, "").replace(/_/g, " ");
  const tip = copy.itemTip(name, n);
  return <span role="listitem" className={`live-postgame-final-card-item${icon ? "" : " is-fallback"}`} title={tip} aria-label={tip}>
    {icon ? <img src={icon} alt="" draggable={false} onError={() => setFailed(true)} /> : <span aria-hidden="true">{id.replace(/^item_/, "").slice(0, 3)}</span>}
  </span>;
}

/** Full-detail tip in the top layer so the clipped card list cannot cut it; closes on Escape and stays while hovered. */
function FinalCardTip({ anchor, side, children }: { anchor: HTMLElement | null; side: "radiant" | "dire"; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const tip = ref.current;
    if (!tip || !anchor) return;
    const rect = anchor.getBoundingClientRect();
    tip.style.top = `${Math.max(4, Math.min(rect.top, window.innerHeight - tip.offsetHeight - 4))}px`;
    if (side === "radiant") { tip.style.left = `${rect.right + 6}px`; tip.style.right = "auto"; }
    else { tip.style.right = `${window.innerWidth - rect.left + 6}px`; tip.style.left = "auto"; }
    try { tip.showPopover(); } catch { /* an older webview shows the tip through the card's accessible label only */ }
    return () => { try { tip.hidePopover(); } catch { /* already hidden */ } };
  }, [anchor, side]);
  return <div ref={ref} popover="manual" className={`live-postgame-final-card-tip is-toward-${side === "radiant" ? "right" : "left"}`}>{children}</div>;
}

function FinalCardItem({ card, th, label, copy, nwMax, nwCount }: {
  card: FinalCardView; th: boolean; label: string; copy: FinalCopy; nwMax: number | null; nwCount: number;
}) {
  const [open, setOpen] = useState(false);
  const itemRef = useRef<HTMLLIElement>(null);
  const closeTimer = useRef<number | undefined>(undefined);
  const show = () => { window.clearTimeout(closeTimer.current); setOpen(true); };
  const hide = () => { window.clearTimeout(closeTimer.current); closeTimer.current = window.setTimeout(() => setOpen(false), 150); };
  useEffect(() => () => window.clearTimeout(closeTimer.current), []);
  const number = (value: number | null) => value === null ? UNKNOWN_VALUE : value.toLocaleString(th ? "th-TH" : "en-US");
  const spoken = (value: number | null) => value === null ? copy.unknown : value.toLocaleString(th ? "th-TH" : "en-US");
  const hero = displayHeroName(card.heroId)?.name ?? null;
  const heroText = hero ?? copy.unknownHero;
  const slotNumber = (card.slot % 5) + 1;
  const teamName = card.team === "radiant" ? "Radiant" : "Dire";
  const needsReplay = card.dataState !== "final";
  const chip = card.dataState === "not_in_replay" ? copy.notInReplayChip : copy.needsReplayChip;
  const message = card.dataState === "not_in_replay" ? copy.notInReplayMessage : copy.needsReplayMessage;
  const values = [card.level, card.kills, card.deaths, card.assists, card.lastHits, card.denies, card.gpm, card.xpm, card.netWorth];
  const partial = !needsReplay && (values.some(value => value === null) || card.items === null);
  const hasBar = !needsReplay && card.netWorth !== null && nwMax !== null && nwMax > 0 && nwCount >= 2;
  const ratio = hasBar ? Math.max(0, Math.min(1, card.netWorth! / nwMax!)) : 0;
  const leader = hasBar && card.netWorth === nwMax;
  const percent = Math.round(ratio * 100);
  const barTip = needsReplay ? null : card.netWorth === null ? copy.netWorthMissingTip
    : !hasBar ? copy.barSingleTip : leader ? copy.barLeaderTip : copy.barTip(percent);
  const recordedItems = (card.items ?? []).slice(0, 6).map(id => displayItemName(id)?.name ?? id);
  const itemNames = card.items === null ? copy.itemsUnknown
    : recordedItems.length === 0 ? copy.itemNone(1).replace(/^[^:]*: /, "")
    : `${recordedItems.join(", ")}${recordedItems.length < 6 ? ` (${copy.itemNone(recordedItems.length + 1).replace(/^[^:]*: /, "")})` : ""}`;
  const stateText = needsReplay ? chip : copy.final;
  const accessibleName = needsReplay
    ? `${teamName} · ${heroText} · ${stateText}`
    : `${teamName} · ${heroText} · ${card.level === null ? copy.levelUnknown : copy.level(spoken(card.level))} · K ${spoken(card.kills)} D ${spoken(card.deaths)} A ${spoken(card.assists)} · ${copy.netWorth} ${spoken(card.netWorth)}${hasBar ? ` (${copy.barTip(percent)})` : ""} · ${stateText}`;
  const classes = ["lhc", "live-postgame-final-card", `is-${card.team}`, card.own ? "is-own" : "", card.heroId ? "" : "is-unknown",
    needsReplay ? "is-needs-replay" : "", partial ? "is-partial" : "", leader ? "is-nw-leader" : ""].filter(Boolean).join(" ");
  return <li ref={itemRef} className={classes} tabIndex={0} data-testid={`post-game-final-card-${card.team}-${card.slot}`} data-slot={card.slot}
    data-state={card.dataState} aria-label={`${label} · ${accessibleName}`}
    onMouseEnter={show} onMouseLeave={hide} onFocus={show} onBlur={hide}
    onKeyDown={event => { if (event.key === "Escape") { window.clearTimeout(closeTimer.current); setOpen(false); } }}>
    <div className="live-postgame-final-card-heading">
      <span className="live-postgame-final-card-portrait">
        <HeroPortrait heroId={card.heroId} size="md" alt={heroText} />
        {!needsReplay && <span className={`live-postgame-final-card-level${card.level === null ? " is-unknown-value" : ""}`} aria-hidden="true">{card.level === null ? UNKNOWN_VALUE : number(card.level)}</span>}
      </span>
      <span className="live-postgame-final-card-namebox">
        <strong className="live-postgame-final-card-name" title={heroText}>{heroText}</strong>
        {card.own && <span className="live-postgame-final-card-you">{copy.you}</span>}
        <small className="live-postgame-final-card-meta">{card.heroId ? copy.final : copy.slot(slotNumber)}</small>
      </span>
      {needsReplay
        ? <span className="live-postgame-final-card-state">{`◌ ${chip}`}</span>
        : <span className="live-postgame-final-card-kda" title={`${copy.kdaCaption}`}>
            <span className="live-postgame-final-card-kda-value">
              {[card.kills, card.deaths, card.assists].map((part, index) => <Fragment key={index}>
                {index > 0 && <span className="live-postgame-final-card-kda-sep" aria-hidden="true"> / </span>}
                {part === null ? <Unknown copy={copy} /> : <span>{number(part)}</span>}
              </Fragment>)}
            </span>
            <small className="live-postgame-final-card-kda-caption">{copy.kdaCaption}</small>
          </span>}
    </div>
    {needsReplay
      ? <p className="live-postgame-final-card-message">{message}</p>
      : <>
        <dl className="live-postgame-final-card-stats">
          <div className="live-postgame-final-card-stat"><dt>LH / DN</dt><dd>{card.lastHits === null ? <Unknown copy={copy} /> : number(card.lastHits)} / {card.denies === null ? <Unknown copy={copy} /> : number(card.denies)}</dd></div>
          <div className="live-postgame-final-card-stat"><dt>GPM</dt><dd>{card.gpm === null ? <Unknown copy={copy} /> : number(card.gpm)}</dd></div>
          <div className="live-postgame-final-card-stat"><dt>XPM</dt><dd>{card.xpm === null ? <Unknown copy={copy} /> : number(card.xpm)}</dd></div>
        </dl>
        {card.items === null
          ? <div className="live-postgame-final-card-items-unknown">{copy.itemsUnknown}</div>
          : <div className="live-postgame-final-card-items" role="list" aria-label={copy.items}>
              {Array.from({ length: 6 }, (_, index) => <FinalItemWell key={index} id={card.items?.[index] ?? null} index={index} copy={copy} />)}
            </div>}
        <div className="live-postgame-final-card-networth">
          <span className="live-postgame-final-card-networth-label">{copy.netWorth}</span>
          <span className="live-postgame-final-card-networth-value">{card.netWorth === null ? copy.netWorthUnknown : number(card.netWorth)}</span>
        </div>
        {hasBar && <span className="live-postgame-final-card-networth-bar" aria-hidden="true" style={{ "--pg-nw-ratio": ratio } as CSSProperties}><i className="live-postgame-final-card-networth-fill" /></span>}
      </>}
    {open && <FinalCardTip anchor={itemRef.current} side={card.team}>
      <strong>{heroText} · {teamName}</strong>
      <span>{copy.slot(slotNumber)}{needsReplay || card.level === null ? "" : ` · ${copy.level(number(card.level))}`}</span>
      {needsReplay ? <><span>{message}</span><span>{copy.needsReplayTip}</span></> : <>
        <span>{copy.kills} {spoken(card.kills)} · {copy.deaths} {spoken(card.deaths)} · {copy.assists} {spoken(card.assists)}</span>
        <span>{copy.lhdnTip}: {spoken(card.lastHits)} / {spoken(card.denies)}</span>
        <span>GPM {spoken(card.gpm)} · XPM {spoken(card.xpm)} ({copy.gpmTip} / {copy.xpmTip})</span>
        <span>{copy.netWorth}: {spoken(card.netWorth)}{barTip ? ` — ${barTip}` : ""}</span>
        <span>{copy.items}: {itemNames}</span></>}
    </FinalCardTip>}
  </li>;
}

/** Frozen post-game cards: identities stay from the ended draft roster; values come from the host record or linked digest.
 *  A card without a source says so (needs replay) instead of drawing rows of dashes. */
export function PostGameFinalCards({ cards, locale, label }: {
  cards: PostGameSummaryView["frozenCards"]; locale: Locale; label: string;
}) {
  const th = locale !== "en";
  const copy = finalCardCopy(th);
  const ordered = cards.slice().sort((left, right) => left.slot - right.slot);
  const withNetWorth = ordered.flatMap(card => card.dataState === "final" && card.netWorth !== null ? [card.netWorth] : []);
  const nwMax = withNetWorth.length > 0 ? Math.max(...withNetWorth) : null;
  return <ul className="lhc-list lhc-list-field live-postgame-final-card-list" aria-label={label}>
    {ordered.map(card => <FinalCardItem key={`${card.team}-${card.slot}`} card={card} th={th} label={label} copy={copy} nwMax={nwMax} nwCount={withNetWorth.length} />)}
  </ul>;
}
