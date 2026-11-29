import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import rulesJson from "../assets/game-data/7.42/rules.json" with { type: "json" };
import { GAME_DATA_COPY, type Locale } from "../copy";
import { mergeGameData, type GameDataRules, type GameDataSnapshot } from "./gameDataModel.mjs";
import { gameDataUnitIds } from "./gameDataViewModel.mjs";
import { JunglePage } from "./JunglePage";
import { LanePage } from "./LanePage";
import "./gameData.css";

const SUBNAV_KEY = "kohbor.gamedata.subnav.v1";
const RULES = rulesJson as unknown as GameDataRules;
const UNIT_IDS = gameDataUnitIds(RULES);
let sessionSnapshot: Promise<GameDataSnapshot | null> | null = null;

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

export function GameDataPage({ locale, active }: { locale: Locale; active: boolean }) {
  const text = GAME_DATA_COPY[locale];
  const [subnav, setSubnav] = useState<"jungle" | "lane">(readSubnav);
  const [snapshot, setSnapshot] = useState<GameDataSnapshot | null>(null);
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    let mounted = true;
    void snapshotForSession().then(value => {
      if (!mounted) return;
      setSnapshot(value);
      setSettled(true);
    });
    return () => { mounted = false; };
  }, []);
  useEffect(() => {
    try { window.localStorage.setItem(SUBNAV_KEY, subnav); } catch { /* storage is optional */ }
  }, [subnav]);

  const data = useMemo(() => mergeGameData(snapshot, RULES), [snapshot]);
  const gameAvailable = settled && snapshot?.available === true;
  const noInstall = settled && !gameAvailable;
  const build = snapshot?.game_build ?? null;
  const buildMismatch = build !== null && !RULES.builds.includes(build)
    ? text.buildMismatch(RULES.patch, RULES.fallback_bounty.build, build)
    : null;
  const displayedBuild = build === null ? data.buildLabel : `build ${build}`;

  if (!active) return null;
  return <div className="gamedata-page" data-subnav={subnav}>
    <header className="gamedata-page__header">
      <div>
        <h2>{text.title}</h2>
        <p>{text.buildLabel(displayedBuild)}</p>
      </div>
      <nav className="gamedata-subnav" role="tablist" aria-label={text.subnavLabel}>
        <button type="button" role="tab" aria-selected={subnav === "jungle"} onClick={() => setSubnav("jungle")}>{text.jungle}</button>
        <button type="button" role="tab" aria-selected={subnav === "lane"} onClick={() => setSubnav("lane")}>{text.lane}</button>
      </nav>
    </header>
    {noInstall && <p className="gamedata-state-banner" role="status"><strong>{text.noInstall}</strong><span>{text.fallbackBounty(RULES.fallback_bounty.build)}</span></p>}
    {!settled && <p className="gamedata-state-banner" role="status">{text.loading}</p>}
    {buildMismatch && <p className="gamedata-state-banner gamedata-state-banner--warning" role="status">{buildMismatch}</p>}
    <section className="gamedata-subpage" role="tabpanel" aria-label={text[subnav]}>
      {subnav === "jungle"
        ? <JunglePage locale={locale} data={data} rules={RULES} gameAvailable={gameAvailable} snapshotSettled={settled} />
        : <LanePage locale={locale} data={data} rules={RULES} gameAvailable={gameAvailable} snapshotSettled={settled} />}
    </section>
  </div>;
}
