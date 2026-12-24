import { useContext, useEffect, useState } from "react";
import { reason } from "../copy";
import type { ShellDestination } from "../shell/state";
import { gsiPhase } from "../shell/gsiSetupModel";
import { SetupActionShown } from "../onboarding/setupAction";
import type { SteamStatus } from "../steam/model";
import type { useDotaLauncher } from "../steam/hooks";
import type { RuntimeStatus } from "../types";
import { useMediaListing } from "../useMediaListing";
import type { MatchHistory } from "../overview/overviewModel";
import { IdleBoard } from "./IdleBoard";
import { idleBoardModel, type IdleActionKind } from "./idleBoardModel";
import type { LastFinishedMatchView } from "./postGameSummaryModel";

import { isLabBundle, reportLabSnapshot } from "../lab/labReportHook";

/**
 * Wires the Idle Board to data the app already holds and to existing commands only: the shared Dota launcher, the same
 * gsi_setup command the GSI setup card uses, shell navigation and the pack list. No new command, storage or network.
 */
export function IdleBoardContainer({ locale, status, hostLost, steamStatus, launch, setup, historyState, history, hostRecord, replay,
  onOpenSummary, onOpenInsights, onNavigate }: {
  locale: "th" | "en";
  status: RuntimeStatus | null;
  hostLost: boolean;
  steamStatus: SteamStatus | null;
  launch?: ReturnType<typeof useDotaLauncher>;
  setup?: (replace: boolean) => Promise<string | null>;
  historyState: "loading" | "ok" | "failed";
  history: MatchHistory | null;
  hostRecord: LastFinishedMatchView | null;
  replay: { ready: boolean; matchKey: string | null } | null;
  onOpenSummary: () => void;
  onOpenInsights: (matchKey: string) => void;
  onNavigate?: (destination: ShellDestination) => void;
}) {
  const packs = useMediaListing();
  const [installing, setInstalling] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const setupActionShown = useContext(SetupActionShown);
  const launchBusy = launch ? launch.state.pending || launch.state.awaitingStatus : false;
  const view = idleBoardModel({
    locale, now: new Date(), hostLost, gsi: hostLost ? null : gsiPhase(status), steam: steamStatus, launchBusy,
    historyState, history, hostRecord, replay, setupActionShown,
    pack: { listing: packs.state, active: packs.listing?.active != null, media: hostLost ? null : status?.media.state ?? null },
  });
  useEffect(() => {
    if (!isLabBundle()) return;
    reportLabSnapshot({
      field_kind: "idle",
      idle_headline: view.headline.kind,
      layout_mode: "idle",
    });
  }, [view.headline.kind]);
  const run = async (kind: IdleActionKind) => {
    if (kind === "start_dota") { void launch?.controller.launch(steamStatus); return; }
    if (kind === "open_status") { onNavigate?.("status"); return; }
    if (!setup || installing) return;
    setInstalling(true);
    setNotice(null);
    const failure = await setup(false);
    setInstalling(false);
    if (failure === null) return;
    const hint = failure === "GSI_CONFIG_CONFLICT" ? (locale === "th" ? " — ไปหน้าสถานะเพื่อแทนที่ไฟล์" : " — open Status to replace the file") : "";
    setNotice(`${reason(failure, locale)}${hint}`);
  };
  return <IdleBoard view={view} locale={locale} busy={installing} notice={notice} onAction={kind => { void run(kind); }}
    onOpenSummary={onOpenSummary} onOpenInsights={onOpenInsights} onOpenOverview={() => onNavigate?.("overview")}
    onOpenPacks={() => onNavigate?.("packs")} onRetryPacks={() => { void packs.refresh(); }} />;
}
