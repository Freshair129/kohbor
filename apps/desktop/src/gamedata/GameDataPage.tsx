import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import rulesJson from "../assets/game-data/7.42/rules.json" with { type: "json" };
import numbersJson from "../assets/game-data/7.42/gamedata-b6997.numbers.json" with { type: "json" };
import { GAME_DATA_COPY, type Locale } from "../copy";
import { DeliveryRow } from "./DeliveryRow";
import { deliveryDate, deliveryRow, deliveryState } from "./deliveryModel.mjs";
import { useGameDataDelivery } from "./useGameDataDelivery";
import { laneRuleChangeTimes, laneWaveAt, mergeGameData, neutralTierAt, type GameDataRules, type GameDataSnapshot } from "./gameDataModel.mjs";
import { gameDataUnitIds } from "./gameDataViewModel.mjs";
import { datasetBuild, datasetUnitId, rulesWithDatasetLanePaths } from "./gameDataset.mjs";
import { PortraitSourcesContext, type PortraitSources } from "./useCreepPortrait";
import { JunglePage } from "./JunglePage";
import { LanePage } from "./LanePage";
import { BuildMismatchRow, GameSourceChip, TextMissingRow } from "./GameSourceChip";
import { clock, TimeControl } from "./TimeControl";
import "./gameData.css";

const SUBNAV_KEY = "kohbor.gamedata.subnav.v1";
const RULES = rulesJson as unknown as GameDataRules;
const UNIT_IDS = gameDataUnitIds(RULES);
const NUMBERS: unknown = numbersJson;
const DATASET_BUILD = datasetBuild(NUMBERS);
/** Lane rules with the dataset's measured lane paths (river point, travel, clash) for river arrival. */
const LANE_RULES = rulesWithDatasetLanePaths(RULES, NUMBERS);
let sessionSnapshot: Promise<GameDataSnapshot | null> | null = null;
let sessionText: { stamp: string; read: Promise<unknown | null> } | null = null;

/**
 * The dataset's text + images bundle: the installer's copy, else the one the host downloaded and verified
 * (UPDATE-007); null when neither is held. It is read again only when the delivery `stamp` changes.
 */
function textForSession(stamp: string): Promise<unknown | null> {
  if (!sessionText || sessionText.stamp !== stamp) {
    sessionText = {
      stamp,
      read: DATASET_BUILD === null ? Promise.resolve(null)
        : invoke<string | null>("gamedata_text", { build: DATASET_BUILD })
          .then(raw => {
            if (typeof raw !== "string") return null;
            const parsed: unknown = JSON.parse(raw);
            return parsed && typeof parsed === "object" && (parsed as { build?: unknown }).build === DATASET_BUILD ? parsed : null;
          })
          .catch(() => null),
    };
  }
  return sessionText.read;
}

function snapshotForSession(): Promise<GameDataSnapshot | null> {
  if (!sessionSnapshot) {
    sessionSnapshot = invoke<GameDataSnapshot>("game_data_snapshot", { unit_ids: UNIT_IDS })
      .catch(() => null);
  }
  return sessionSnapshot;
}

function readSubnav(): "jungle" | "lane" {
  try {
    return window.localStorage.getItem(SUBNAV_KEY) === "lane" ? "lane" : "jungle";
  } catch {
    return "jungle";
  }
}

const SUBNAVS = ["jungle", "lane"] as const;
const LANE_CHANGES = laneRuleChangeTimes(RULES);
const JUNGLE_CHANGES = Array.from({ length: Math.floor(3600 / RULES.neutral_upgrade.every_s) + 1 }, (_, index) => index * RULES.neutral_upgrade.every_s);

export function GameDataPage({ locale, active, onOpenPrivacySettings }: { locale: Locale; active: boolean; onOpenPrivacySettings?: () => void }) {
  const text = GAME_DATA_COPY[locale];
  const delivery = useGameDataDelivery(active);
  const [subnav, setSubnav] = useState<"jungle" | "lane">(readSubnav);
  const [timeSeconds, setTimeSeconds] = useState(0);
  const [snapshot, setSnapshot] = useState<GameDataSnapshot | null>(null);
  const [settled, setSettled] = useState(false);
  const [datasetText, setDatasetText] = useState<unknown | null>(null);
  const [textSettled, setTextSettled] = useState(false);
  // The delivery stamp the text above was read at: text read for an older set is not yet the answer.
  const [textStamp, setTextStamp] = useState<string | null>(null);
  const tabRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  useEffect(() => {
    let mounted = true;
    void snapshotForSession().then(value => {
      if (!mounted) return;
      setSnapshot(value);
      setSettled(true);
    });
    return () => { mounted = false; };
  }, []);
  // The text is read once the host has said which set it holds, and again when a download changed it.
  useEffect(() => {
    if (!delivery.settled) return undefined;
    let mounted = true;
    const stamp = delivery.stamp;
    void textForSession(stamp).then(value => {
      if (!mounted) return;
      setDatasetText(value);
      setTextSettled(true);
      setTextStamp(stamp);
    });
    return () => { mounted = false; };
  }, [delivery.settled, delivery.stamp]);
  useEffect(() => {
    try { window.localStorage.setItem(SUBNAV_KEY, subnav); } catch { /* storage is optional */ }
  }, [subnav]);

  const data = useMemo(() => mergeGameData(snapshot, RULES, NUMBERS ? { numbers: NUMBERS, text: datasetText } : null), [snapshot, datasetText]);
  // Values come from the bundled dataset; the installed game is only an optional extra source.
  const dataAvailable = data.datasetBuild !== null || (settled && snapshot?.available === true);
  const portraitSources = useMemo<PortraitSources>(() => ({
    stamp: delivery.stamp,
    datasetBuild: data.textAvailable ? data.datasetBuild : null,
    installedNewer: data.installedNewer,
    resolveId: (unitId: string) => datasetUnitId(NUMBERS, unitId),
  }), [delivery.stamp, data.textAvailable, data.datasetBuild, data.installedNewer]);
  const deliveryStatus = deliveryState(delivery.view);
  const textReady = textSettled && textStamp === delivery.stamp;
  const showMissingRow = textReady && deliveryRow(deliveryStatus, data.textAvailable).message === null;
  const tier = neutralTierAt(timeSeconds, RULES);
  const wave = laneWaveAt(timeSeconds, RULES);
  const chip = subnav === "lane"
    ? text.waveChip(wave.waveNumber ?? 1)
    : text.jungleUpgrades(tier.upgrades ?? 0, tier.nextAtSeconds === null ? null : clock(tier.nextAtSeconds));

  function onTabKey(event: KeyboardEvent<HTMLButtonElement>) {
    const index = SUBNAVS.indexOf(subnav);
    const next = event.key === "ArrowRight" ? SUBNAVS[(index + 1) % SUBNAVS.length]
      : event.key === "ArrowLeft" ? SUBNAVS[(index + SUBNAVS.length - 1) % SUBNAVS.length]
        : event.key === "Home" ? SUBNAVS[0] : event.key === "End" ? SUBNAVS[SUBNAVS.length - 1] : null;
    if (!next) return;
    event.preventDefault();
    setSubnav(next);
    tabRefs.current[next]?.focus();
  }

  if (!active) return null;
  return <div className="gamedata-page" data-subnav={subnav}>
    <div className="gamedata-top">
      <div className="gamedata-toolbar" role="toolbar" aria-label={text.toolbarLabel}>
        <div className="gamedata-subnav" role="tablist" aria-label={text.subnavLabel}>
          {SUBNAVS.map(id => <button key={id} type="button" role="tab" id={`gamedata-tab-${id}`} aria-controls="gamedata-subpage"
            aria-selected={subnav === id} tabIndex={subnav === id ? 0 : -1} ref={element => { tabRefs.current[id] = element; }}
            onClick={() => setSubnav(id)} onKeyDown={onTabKey}>{text[id]}</button>)}
        </div>
        <TimeControl id="gamedata-time" value={timeSeconds} onChange={setTimeSeconds} changes={subnav === "lane" ? LANE_CHANGES : JUNGLE_CHANGES}
          label={text.time} sliderLabel={text.timeSlider} backLabel={text.timeBack} forwardLabel={text.timeForward}
          prevChangeLabel={text.prevChange[subnav]} nextChangeLabel={text.nextChange[subnav]} chip={chip} />
        <div className="gamedata-toolbar__end">
          <GameSourceChip text={text} settled={settled && textSettled} data={data} locale={locale}
            downloadedOn={deliveryStatus.kind === "downloaded" ? deliveryDate(deliveryStatus.fetchedAt) : null} />
        </div>
      </div>
      <BuildMismatchRow text={text} data={data} />
      <DeliveryRow locale={locale} view={delivery.view} state={deliveryStatus} textAvailable={data.textAvailable} textReady={textReady} saveFailed={delivery.prefsFailed}
        onRetry={delivery.retry} onOpenSettings={onOpenPrivacySettings}
        onAcknowledge={() => delivery.setPrefs({ disclosure_seen: true })}
        onTurnOff={() => delivery.setPrefs({ enabled: false, disclosure_seen: true })} />
      {showMissingRow && <TextMissingRow text={text} data={data} settled={textSettled} />}
    </div>
    <PortraitSourcesContext.Provider value={portraitSources}>
    <section className="gamedata-subpage" id="gamedata-subpage" role="tabpanel" aria-labelledby={`gamedata-tab-${subnav}`}>
      {subnav === "jungle"
        ? <JunglePage locale={locale} data={data} rules={RULES} dataAvailable={dataAvailable} snapshotSettled={settled && textSettled} timeSeconds={timeSeconds} />
        : <LanePage locale={locale} data={data} rules={LANE_RULES} dataAvailable={dataAvailable} snapshotSettled={settled && textSettled} timeSeconds={timeSeconds} onTimeChange={setTimeSeconds} />}
    </section>
    </PortraitSourcesContext.Provider>
  </div>;
}
