import { lazy, Suspense, useEffect, useRef, useState, type ReactNode } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { AudioMuteControl, AudioPanel, useAudioMute } from "./AudioPanel";
import { copy, seconds, type Locale } from "./copy";
import { DemoPanel } from "./DemoPanel";
import { markLabBundle, reportLabSnapshot, setLabReportSink } from "./lab/labReportHook";
import type { UiEvidenceRendererPatch } from "./lab/uiEvidenceModel";

/** Dev-only (docs/design/KOHBOR-LAB.md): a normal release bundle drops the Lab code; a Lab test build sets VITE_KOHBOR_LAB=1 when building the frontend. */
const LAB_BUNDLE = import.meta.env.DEV || import.meta.env.VITE_KOHBOR_LAB === "1";
const LabPanel = LAB_BUNDLE ? lazy(() => import("./lab/Lab").then((m) => ({ default: m.Lab }))) : null;
if (LAB_BUNDLE) markLabBundle();
const LabUiEvidenceChip = LAB_BUNDLE ? lazy(() => import("./lab/UiEvidenceChip").then((m) => ({ default: m.UiEvidenceChip }))) : null;
const LabMatchRecorderChip = LAB_BUNDLE ? lazy(() => import("./lab/MatchRecorderChip").then((m) => ({ default: m.MatchRecorderChip }))) : null;
import { Deck } from "./deck/Deck";
import { GsiSetupCard } from "./shell/GsiSetupCard";
import { GsiFirstRunDialog } from "./shell/GsiFirstRunDialog";
import { GSI_FIRST_RUN_STORAGE_KEY, gsiNeedsAttention, gsiPhase, readGsiFirstRunAnswer, shouldShowGsiFirstRun, writeGsiFirstRunAnswer } from "./shell/gsiSetupModel";
import { deckStateReasonForLocale, deriveDeckState } from "./deck/deckState";
import { Guide } from "./Guide";
import { startLiveCollection, useCaptureStatus } from "./live";
import { MinimapPanel } from "./live/MinimapPanel";
import { LastSeenSetting } from "./settings/LastSeenSetting";
import { OwnHero } from "./OwnHero";
import { OverviewPage } from "./overview/OverviewPage";
import { NewsSettings } from "./overview/NewsSettings";
import { GameDataDeliverySetting } from "./settings/GameDataDeliverySetting";
import { HealthMeasureSetting } from "./settings/HealthMeasureSetting";
import { HealthOffer } from "./measure/HealthOffer";
import { OpenDotaSettings } from "./overview/OpenDotaSettings";
import { PacksPage } from "./packs/PacksPage";
import { StorePage } from "./store/StorePage";
import { SupportPage } from "./support/SupportPage";
import { SUPPORT_COPY } from "./support/copy";
import { Readiness } from "./Readiness";
import { DEFAULT_SHELL_DESTINATION, deriveHeaderState, statusLineModel, type ShellDestination } from "./shell/state";
import { publishHudLocale, usePlayback, useRuntime } from "./runtime";
import { useSettings } from "./settings";
import { useGlassPreference, type GlassLevel } from "./shell/glassPreference";
import { shouldToggleRailFromShortcut, useRailPreference } from "./shell/railPreference";
import { useAppVersion } from "./shell/useAppVersion";
import { deriveAppVersionView } from "./shell/appVersionModel";
import { AboutPanel } from "./shell/VersionInfo";
import { UpdateControl } from "./shell/UpdateControl";
import { useUpdateStatus } from "./shell/useUpdateStatus";
import { updateCopy } from "./shell/updateCopy";
import { useDeveloperMode } from "./shell/useDeveloperMode";
import { LogsTab } from "./logs/LogsTab";
import { AccountPage } from "./account/AccountPages";
import { DevicesCard } from "./account/DevicesCard";
import { type AccountPort } from "./account/accountView";
import { accountPortForEnvironment } from "./account/tauriAccountPort";
import { useAccount, useAccountSnapshot } from "./account/useAccount";
import { GateHost } from "./account/GateHost";
import { useGateLocale } from "./account/useGateLocale";
import { DEFAULT_LOCALE } from "./appLocale";
import { VolumeToast } from "./VolumeToast";
import { OrbSettings } from "./orb/OrbSettings";
import { DraftSettings } from "./draft/DraftSettings";
import { ObjectiveSettings } from "./ObjectiveSettings";
import { ShowHotkeySettings } from "./ShowHotkeySettings";
import { VoiceSettings } from "./VoiceSettings";
import { VoiceHud } from "./VoiceHud";
import { AdviceSettings } from "./AdviceSettings";
import { LayoutEditor } from "./layoutEditor/LayoutEditor";
import { useDotaLauncher, useShowSteamName, useSteamStatus } from "./steam/hooks";
import { steamPersonaName } from "./steam/model";
import { StartDotaBar } from "./steam/StartDotaBar";
import { useMatchEnded } from "./replay/admission";
import { AnalyticsPage } from "./analytics/AnalyticsPage";
import { GameDataPage } from "./gamedata/GameDataPage";
import { returnToAnalytics as analyticsReturnContext, type AnalyticsReplayDetailsRoute, type AnalyticsReturnContext } from "./analytics/analyticsModel";
import { AnalyticsSettings } from "./analytics/AnalyticsSettings";
import { RailLeft } from "./shell/RailLeft";
import { RailRight } from "./shell/RailRight";
import { useSecondMonitorSide } from "./live/useSecondMonitorSide";
import { SecondMonitorToggle } from "./live/SecondMonitorToggle";
import { isMatchRunning, pinnedSecondMonitorSide } from "./live/secondMonitorModel";
import { StatusLine } from "./shell/StatusLine";
import { StatusFooter } from "./shell/StatusFooter";
import { FooterVersion } from "./shell/FooterVersion";
import { useResources } from "./live/useResources";
import { usePreviewMetrics } from "./live/previewMetricsStore";
import { footerStateLabel } from "./shell/statusFooterModel";
import { previewRateTooltip } from "./live/previewDiagnostics";
import { buildControlRoutePayload, buildSecondMonitorLayoutPayload, centeredLayoutReadiness, logUiState } from "./logs/frontend";

const AnalyticsDetailsPanel = lazy(() => import("./replay/ReplayPanel").then((module) => ({ default: module.AnalyticsReplayDetailPanel })));

type ShellPage = ShellDestination | "account";

function invokeAccountCommand<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

const defaultAccountPort = accountPortForEnvironment(isTauri(), invokeAccountCommand);

function EmptyPage({ title, note }: { title: string; note: string }) {
  return <div className="shell-screen shell-empty-state" role="status"><h2>{title}</h2><p>{note}</p></div>;
}

function uiRectsOverlap(left: DOMRect, right: DOMRect): boolean {
  return left.left < right.right && left.right > right.left && left.top < right.bottom && left.bottom > right.top;
}

function uiMinimumTextPx(root: HTMLElement): number | null {
  const elements = [root, ...Array.from(root.querySelectorAll<HTMLElement>("*"))].filter(element => element.textContent?.trim());
  const sizes = elements.map(element => Number.parseFloat(window.getComputedStyle(element).fontSize)).filter(Number.isFinite);
  return sizes.length > 0 ? Math.round(Math.min(...sizes)) : null;
}

type AppProps = { devScenarioSwitcher?: ReactNode; accountPort?: AccountPort };

/**
 * Control-window root. The required-sign-in gate (slice S3) wraps the shell: with no gate on the
 * account snapshot (flag off) `GateHost` renders the shell exactly as before.
 */
export function App({ devScenarioSwitcher, accountPort = defaultAccountPort }: AppProps = {}) {
  useEffect(() => {
    void accountPort.refreshStatus?.();
  }, [accountPort]);
  const gatePresent = useAccountSnapshot(accountPort).gate !== undefined;
  const gateLocale = useGateLocale(gatePresent);
  return (
    <GateHost port={accountPort} locale={gateLocale.locale} onLocaleChange={gateLocale.chooseLocale}
      localeSaveFailed={gateLocale.saveFailed} reportLabel={SUPPORT_COPY[gateLocale.locale].gateLink}
      renderSupport={(back) => <SupportPage locale={gateLocale.locale} onBack={back} />}>
      <AppShell devScenarioSwitcher={devScenarioSwitcher} accountPort={accountPort} />
    </GateHost>
  );
}

function AppShell({ devScenarioSwitcher, accountPort = defaultAccountPort }: AppProps) {
  const { status, snapshot, hostLost, setup } = useRuntime();
  const { settings, loading, saving, notice, changeLocale } = useSettings();
  const glass = useGlassPreference();
  const rail = useRailPreference();
  const secondMonitor = useSecondMonitorSide();
  const capture = useCaptureStatus();
  const resources = useResources();
  const previewMetrics = usePreviewMetrics();
  const mute = useAudioMute(status);
  const playback = usePlayback();
  const version = deriveAppVersionView(useAppVersion());
  const update = useUpdateStatus();
  const developerMode = useDeveloperMode();
  const account = useAccount(accountPort);
  const accountRequired = useAccountSnapshot(accountPort).gate !== undefined;
  const steamStatus = useSteamStatus();
  const matchEnded = useMatchEnded(status, steamStatus);
  const steamName = useShowSteamName();
  const launch = useDotaLauncher(steamStatus);
  const [activePage, setActivePage] = useState<ShellPage>(DEFAULT_SHELL_DESTINATION);
  const previousRoute = useRef(activePage);
  useEffect(() => {
    if (previousRoute.current !== activePage) {
      try {
        logUiState("control_route_changed", buildControlRoutePayload({
          route: activePage, visible: document.visibilityState === "visible",
        }));
      } catch { /* Diagnostics cannot escape a route transition. */ }
      previousRoute.current = activePage;
    }
  }, [activePage]);
  const [settingsEntryPoint, setSettingsEntryPoint] = useState<"hero-card" | "replay-ai" | "hotkeys" | "privacy-data" | null>(null);
  const [analyticsDetail, setAnalyticsDetail] = useState<AnalyticsReplayDetailsRoute | null>(null);
  const [analyticsRestore, setAnalyticsRestore] = useState<AnalyticsReturnContext | null>(null);
  const [openReplayLibraryNonce, setOpenReplayLibraryNonce] = useState(0);
  const [showGsiFirstRun, setShowGsiFirstRun] = useState(false);
  const firstRunDecisionMade = useRef(false);
  const firstRunEligible = useRef(false);
  const firstRunShownThisRun = useRef(false);
  const latestStatus = useRef(status);
  const latestHostLost = useRef(hostLost);
  latestStatus.current = status;
  latestHostLost.current = hostLost;
  const displayLocale: Locale = settings?.locale ?? DEFAULT_LOCALE;
  const text = copy(displayLocale);
  const headerState = deriveHeaderState(
    status,
    capture,
    hostLost,
    {
      phases: text.phases,
      staleSuffix: text.readiness.staleSuffix,
      capturePhases: text.shell.capturePhases,
      capturePaused: text.shell.capturePaused,
      captureRunning: text.shell.captureRunning,
      captureCovered: text.shell.captureCovered,
    },
    (ageMs) => seconds(ageMs, displayLocale),
  );
  const deckState = deriveDeckState({
    runtime: status,
    snapshotAvailability: snapshot?.availability ?? null,
    capture,
    hostLost,
  });
  const deckReason = deckStateReasonForLocale(deckState, displayLocale);
  const phase = status?.session.phase ?? null;
  const accountHandoffBlocked = status === null ? null : ["draft", "pregame", "live"].includes(status.session.phase);
  useEffect(() => {
    if (accountHandoffBlocked !== null) accountPort.setLiveMatch?.(accountHandoffBlocked);
  }, [accountPort, accountHandoffBlocked]);
  const phaseLabel = phase === null ? "—" : text.phases[phase];
  const phaseTone = phase === "none" || phase === "draft"
    ? "unknown"
    : phase === "unsupported" || phase === "post_game"
      ? "off"
      : headerState.readiness.tone;
  const deckTone = {
    standby: "unknown",
    live: "fresh",
    novision: "warn",
    stale: "stale",
    debrief: "off",
  } as const;
  const setupNeeded = gsiNeedsAttention(gsiPhase(hostLost ? null : status ?? null));
  const intakeState = status?.intake.state ?? null;
  const gsiTone = hostLost ? "stale" : intakeState === "receiving" ? "fresh" : intakeState === "unavailable" ? "warn" : intakeState === "stale" ? "stale" : "unknown";
  const statusModel = statusLineModel({
    labels: {
      gsi: "GSI",
      gamePhase: text.shell.gamePhase,
      gameAge: text.shell.gameAge,
      capture: text.shell.capture,
      minimapRecording: displayLocale === "th" ? "เปิดบันทึกภาพมินิแมป (Lab)" : "Minimap recording enabled (Lab)",
      gsiSetup: text.shell.gsiSetup,
    },
    gsi: { label: intakeState ? text.readiness.intake[intakeState] : "—", tone: gsiTone },
    phase: { label: phaseLabel, tone: phaseTone },
    gameAge: headerState.gameAge,
    capture: headerState.capture,
    minimapRecording: capture?.minimap_recording === true,
    deck: { label: displayLocale === "th" ? deckState.labelTh : deckState.labelEn, tone: deckTone[deckState.state], reason: deckReason },
    setupAvailable: setupNeeded,
    hostLost,
    dotaRunning: steamStatus?.dota_running ?? null,
  });

  useEffect(() => {
    void startLiveCollection();
  }, []);

  useEffect(() => {
    document.documentElement.lang = displayLocale;
    void publishHudLocale(displayLocale);
  }, [displayLocale]);

  useEffect(() => {
    if (status === null || hostLost) return;
    if (!firstRunDecisionMade.current) {
      firstRunDecisionMade.current = true;
      const answer = readGsiFirstRunAnswer(() => window.localStorage.getItem(GSI_FIRST_RUN_STORAGE_KEY));
      firstRunEligible.current = shouldShowGsiFirstRun(gsiPhase(status), answer, firstRunShownThisRun.current);
    }
    if (!firstRunEligible.current) return;

    let observer: MutationObserver | null = null;
    const offerWhenAvailable = () => {
      if (latestHostLost.current || gsiPhase(latestStatus.current) !== "not_installed") {
        observer?.disconnect();
        return;
      }
      const otherModalOpen = document.querySelector('dialog[open], [aria-modal="true"]') !== null;
      if (otherModalOpen) return;
      if (firstRunShownThisRun.current) return;
      firstRunShownThisRun.current = true;
      setShowGsiFirstRun(true);
      observer?.disconnect();
    };
    offerWhenAvailable();
    if (!firstRunShownThisRun.current) {
      observer = new MutationObserver(offerWhenAvailable);
      observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ["open", "aria-modal"] });
    }
    return () => observer?.disconnect();
  }, [status !== null, hostLost]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const modalOrDrawerOpen = document.querySelector('dialog[open], [aria-modal="true"]') !== null;
      if (!shouldToggleRailFromShortcut(event, modalOrDrawerOpen)) return;
      event.preventDefault();
      rail.toggle();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [rail.toggle]);

  const settingsNotice =
    notice === "load_failed"
      ? text.settings.loadFailed
      : notice === "conflict"
        ? text.settings.conflict
        : notice === "refresh_failed"
          ? text.settings.refreshFailed
          : notice === "save_failed"
            ? text.settings.saveFailed
            : null;

  const [supportEntry, setSupportEntry] = useState<{ view: "new" | "tickets" }>({ view: "new" });
  const navigate = (destination: ShellDestination) => {
    setSettingsEntryPoint(null);
    if (destination === "support") setSupportEntry({ view: "new" });
    setActivePage(destination);
  };
  const openReplaySettings = () => {
    setSettingsEntryPoint("replay-ai");
    setActivePage("settings");
  };
  // The voice HUD's "turn it on" link: Settings > Hotkeys. Reset first so the same entry works again from the Settings page.
  const openVoiceSettings = () => {
    setSettingsEntryPoint(null);
    setActivePage("settings");
    window.setTimeout(() => setSettingsEntryPoint("hotkeys"), 0);
  };
  // The Game Data row's "Open Settings" link: Settings > Privacy & data, where the download switch is.
  const openPrivacySettings = () => {
    setSettingsEntryPoint("privacy-data");
    setActivePage("settings");
  };
  const openHeroCardSettings = () => {
    setSettingsEntryPoint("hero-card");
    setActivePage("settings");
  };
  const openAnalyticsDetails = (route: AnalyticsReplayDetailsRoute) => {
    setAnalyticsRestore(null);
    setAnalyticsDetail(route);
  };
  const returnToAnalyticsPage = () => {
    if (analyticsDetail) setAnalyticsRestore(analyticsReturnContext(analyticsDetail));
    setAnalyticsDetail(null);
  };
  const [postGameMatchKey, setPostGameMatchKey] = useState<{ key: string; nonce: number } | null>(null);
  // The post-game button opens Insights -> Analytics on the match that just ended. The panel knows the match only by
  // its install-keyed history hash; AnalyticsPage resolves that hash against the replay library list.
  const openPostGameReplay = (matchKey?: string) => {
    setAnalyticsDetail(null);
    setAnalyticsRestore(null);
    setActivePage("insights");
    if (matchKey) {
      setPostGameMatchKey(previous => ({ key: matchKey, nonce: (previous?.nonce ?? 0) + 1 }));
    } else {
      setOpenReplayLibraryNonce(nonce => nonce + 1);
    }
  };
  // Second-monitor mode (UI-016): on the Live page only while a match runs (hero selection through the game) and a side
  // is set; otherwise the centred deck, as with "off" (owner report on build 3815c73, 2026-11-23). The deck itself shows
  // "window too small" below the smallest supported size instead of a broken or scrolling layout.
  const inMatch = isMatchRunning(status?.session.phase ?? null, hostLost);
  const pinnedSide = pinnedSecondMonitorSide({ side: secondMonitor.side, onLivePage: activePage === "live", phase: status?.session.phase ?? null, hostLost });
  useEffect(() => {
    if (!LAB_BUNDLE) return;
    let alive = true;
    void import("./lab/labRuntime")
      .then(({ reportUiEvidenceSnapshot }) => { if (alive) setLabReportSink(reportUiEvidenceSnapshot); })
      .catch(() => {});
    return () => { alive = false; setLabReportSink(null); };
  }, []);
  useEffect(() => {
    if (!LAB_BUNDLE) return;
    const report = () => {
      // The evidence page list is closed and has no support page: report it as unknown.
      const rendererPage: UiEvidenceRendererPatch["page"] = activePage === "support" ? null : activePage;
      const patch: UiEvidenceRendererPatch = {
        page: rendererPage,
        phase_seen: hostLost ? null : status?.session.phase ?? null,
        host_lost: hostLost,
        locale: displayLocale === "en" ? "en" as const : "th" as const,
        second_monitor_setting: secondMonitor.side,
        pinned_side: pinnedSide,
        ...(activePage === "live" ? {} : {
          field_kind: null,
          idle_headline: null,
          layout_mode: "not_live_page" as const,
          arrangement: null,
          card_form: null,
          card_sections: null,
          too_small: null,
          pinned_side: null,
          measured_box: null,
          popover: null,
        }),
        viewport: {
          inner_width: Math.max(1, Math.floor(window.innerWidth)),
          inner_height: Math.max(1, Math.floor(window.innerHeight)),
          device_pixel_ratio: window.devicePixelRatio,
        },
      };
      reportLabSnapshot(patch);
    };
    report();
    window.addEventListener("resize", report);
    return () => window.removeEventListener("resize", report);
  }, [activePage, displayLocale, hostLost, pinnedSide, secondMonitor.side, status?.session.phase]);
  const previousPinnedSide = useRef(pinnedSide);
  useEffect(() => {
    const previous = previousPinnedSide.current;
    previousPinnedSide.current = pinnedSide;
    if (previous === null || pinnedSide !== null || activePage !== "live") return;
    let frame = 0;
    let tooSmallFrames = 0;
    let requestId: number | null = null;
    let timeoutId: number | null = null;
    let live = true;
    const measure = () => {
      if (!live || frame >= 30) return;
      frame += 1;
      try {
        const root = document.querySelector<HTMLElement>(".deck-centered-host");
        const layoutState = root?.parentElement?.dataset.layout === "too_small" ? "too_small" : root?.dataset.layout;
        tooSmallFrames = layoutState === "too_small" ? tooSmallFrames + 1 : 0;
        const readiness = centeredLayoutReadiness(root ?? layoutState, tooSmallFrames);
        if (readiness === "field" && root) {
          const bounds = root.getBoundingClientRect();
          const regions = Array.from(root.querySelectorAll<HTMLElement>(".deck-field-region"));
          const rects = regions.map(region => region.getBoundingClientRect());
          const minTextPx = uiMinimumTextPx(root);
          if (minTextPx !== null) {
            const visiblePanels = rects.length;
            const noOverlap = rects.length > 0 && rects.every((rect, index) => rects.slice(index + 1).every(other => !uiRectsOverlap(rect, other)));
            const noClip = rects.length > 0 && rects.every(rect => rect.left >= bounds.left && rect.top >= bounds.top && rect.right <= bounds.right && rect.bottom <= bounds.bottom);
            logUiState("second_monitor_layout_changed", buildSecondMonitorLayoutPayload({
              mode: "centered", side: secondMonitor.side, map_edge: "center",
              width_px: Math.round(bounds.width), height_px: Math.round(bounds.height),
              visible_panels: visiblePanels, omitted_panels: Math.max(0, 3 - visiblePanels), min_text_px: minTextPx,
              no_overlap: noOverlap, no_clip: noClip,
              reason: secondMonitor.side === "off" ? "side_off" : hostLost ? "host_lost" : !inMatch ? "match_ended" : "none",
            }));
          }
          return;
        }
        if (root && readiness === "too_small") {
          const bounds = root.getBoundingClientRect();
          const minTextPx = uiMinimumTextPx(root);
          if (minTextPx !== null) {
            const visiblePanels = root.querySelectorAll(".deck-field-region").length;
            logUiState("second_monitor_layout_changed", buildSecondMonitorLayoutPayload({
              mode: "too_small", side: secondMonitor.side, map_edge: "center",
              width_px: Math.round(bounds.width), height_px: Math.round(bounds.height),
              visible_panels: visiblePanels, omitted_panels: Math.max(0, 3 - visiblePanels), min_text_px: minTextPx,
              no_overlap: false, no_clip: false, reason: "too_small",
            }));
          }
          return;
        }
      } catch { /* DOM measurements are best-effort and cannot interfere with layout. */ }
      if (frame < 30 && live) {
        if (typeof window.requestAnimationFrame === "function") requestId = window.requestAnimationFrame(measure);
        else timeoutId = window.setTimeout(measure, 16);
      }
    };
    if (typeof window.requestAnimationFrame === "function") requestId = window.requestAnimationFrame(measure);
    else timeoutId = window.setTimeout(measure, 16);
    return () => {
      live = false;
      if (requestId !== null) window.cancelAnimationFrame(requestId);
      if (timeoutId !== null) window.clearTimeout(timeoutId);
    };
  }, [activePage, hostLost, inMatch, pinnedSide, secondMonitor.side]);

  return (
    <div className="app glass-field" lang={displayLocale} data-theme="dark" data-glass={glass.level} data-rail={rail.state} data-page={activePage}
      data-live-monitor={pinnedSide ?? undefined} data-match={pinnedSide && inMatch ? "true" : undefined}
      data-live-match={activePage === "live" && inMatch ? "true" : undefined}>
      {devScenarioSwitcher && <div className="shell-dev-layer">{devScenarioSwitcher}</div>}
      <RailLeft current={activePage} labels={text.shell.destinations} navigationLabel={text.shell.navigationLabel}
        gameConnection={steamStatus?.gsi ?? "unknown"} locale={displayLocale} railState={rail.state} onToggleRail={rail.toggle} onNavigate={navigate} />
      <main className="shell-main">
        <header className="shell-page-header" data-analytics-layout={activePage === "insights" && analyticsDetail === null ? "true" : undefined}>
          <div className="shell-page-heading">
            <div className="shell-page-title">
              <p className="shell-page-eyebrow">DOTA 2</p>
              <h1 id="shell-page-heading">{activePage === "account" ? text.shell.accountProfile : text.shell.destinations[activePage]}</h1>
            </div>
          </div>
          <div className="shell-page-head-tools">
            {activePage === "insights" && analyticsDetail === null && <div className="analytics-shell-tools" data-analytics-shell-tools />}
            {/* Owner decision 2026-11-23 item 5: no GSI/game status chips on the Overview; every other page keeps them. */}
            {activePage !== "overview" && <StatusLine model={statusModel} label={text.shell.statusLineLabel} hostLostMessage={`${text.hostLost} — ${text.hostOutdated}`} onNavigate={navigate} trailingItem={LabUiEvidenceChip === null ? undefined : <Suspense fallback={null}><LabUiEvidenceChip />{LabMatchRecorderChip !== null && <LabMatchRecorderChip />}</Suspense>} />}
            {/* Lab only: the Overview has no status chips, but the evidence chip must still show while the feature is on. */}
            {activePage === "overview" && LabUiEvidenceChip !== null && <Suspense fallback={null}><LabUiEvidenceChip standalone /></Suspense>}
            {activePage === "overview" && LabMatchRecorderChip !== null && <Suspense fallback={null}><LabMatchRecorderChip standalone /></Suspense>}
            {activePage === "live" && steamStatus?.dota_running === false && !steamStatus.launch_pending && <div className="shell-live-start-control">
              <StartDotaBar status={steamStatus} control={launch} showSteamName={steamName.show} locale={displayLocale} />
            </div>}
            {activePage === "live" && <SecondMonitorToggle side={secondMonitor.side} onChange={secondMonitor.change} locale={displayLocale === "en" ? "en" : "th"} />}
            <AudioMuteControl control={mute} locale={displayLocale} compact />
          </div>
        </header>

        <section id="shell-panel" className="shell-page-content" role="region" aria-labelledby="shell-page-heading" tabIndex={-1}>
          {activePage === "overview" && <OverviewPage locale={displayLocale} />}

          {activePage === "live" && (
            <div className="shell-screen shell-live-page">
              <Deck locale={displayLocale} status={status} snapshot={snapshot} state={deckState} hostLost={hostLost} steamStatus={steamStatus}
                inMatch={inMatch} matchEnded={matchEnded} secondMonitor={pinnedSide ? { side: pinnedSide } : undefined}
                onOpenReplay={openPostGameReplay} onOpenReplaySettings={openReplaySettings}
                launch={launch} setup={setup} onNavigate={navigate} />
            </div>
          )}

          {activePage === "packs" && <PacksPage locale={displayLocale} disabled={hostLost}
            phase={phase} mute={mute} storeOnly={false} onStoreBack={() => setActivePage("packs")}
            onStoreOpen={() => setActivePage("store")} />}

          {activePage === "store" && (
            developerMode.enabled ? (
              <StorePage locale={displayLocale} disabled={hostLost} phase={phase} onBackToPacks={() => setActivePage("packs")} />
            ) : (
              <PacksPage locale={displayLocale} disabled={hostLost} phase={phase} mute={mute} storeOnly={true} developerMode={false} onStoreBack={() => setActivePage("packs")} />
            )
          )}

          {activePage === "insights" && analyticsDetail === null && <div
            style={{ width: "100%", height: "100%", minWidth: 0, minHeight: 0 }}>
            <AnalyticsPage locale={displayLocale} active={true} restoreContext={analyticsRestore}
              openReplayLibraryNonce={openReplayLibraryNonce}
              openMatchKey={postGameMatchKey} onOpenReplay={openAnalyticsDetails} onOpenHeroCardSettings={openHeroCardSettings} />
          </div>}
          {activePage === "insights" && analyticsDetail && <Suspense fallback={<p role="status">{text.loading}</p>}>
            <AnalyticsDetailsPanel locale={displayLocale} detail={analyticsDetail} onBack={returnToAnalyticsPage} />
          </Suspense>}

          {activePage === "gamedata" && <GameDataPage locale={displayLocale} active onOpenPrivacySettings={openPrivacySettings} />}

          {activePage === "settings" && (
            <div className="shell-screen shell-settings">
              <ObjectiveSettings locale={displayLocale} initialSection={settingsEntryPoint} sections={{
                general: (
                  <section className="settings-preferences-card" aria-label={displayLocale === "th" ? "ตั้งค่าทั่วไป" : "General preferences"}>
                    <label className="settings-field-row">
                      <span className="settings-field-label">{text.languageLabel}</span>
                      <select className="locale-select" aria-label={text.languageLabel} value={settings?.locale ?? ""}
                        disabled={loading || !settings || saving} onChange={(event) => void changeLocale(event.currentTarget.value as Locale)}>
                        {!settings && <option value="" disabled>{text.settings.unavailable}</option>}
                        <option value="th">{text.localeOptions.th}</option>
                        <option value="en">{text.localeOptions.en}</option>
                      </select>
                      <small>{displayLocale === "th" ? "เปลี่ยนภาษาของหน้าตั้งค่าและส่วนติดต่อแอป" : "Changes the language used across the app."}</small>
                    </label>
                    <label className="settings-field-row">
                      <span className="settings-field-label">{displayLocale === "th" ? "อัปเดตแอป" : "App updates"}</span>
                      <span className="settings-field-control"><input type="checkbox" checked={update.automaticChecksEnabled ?? false}
                        onChange={event => { void update.setAutomaticChecksEnabled?.(event.currentTarget.checked); }} />
                        {updateCopy(displayLocale).autoCheck}</span>
                      <small>{updateCopy(displayLocale).autoCheckHint}</small>
                    </label>
                    <label className="settings-field-row">
                      <span className="settings-field-label">{displayLocale === "th" ? "ชื่อ Steam" : "Steam name"}</span>
                      <span className="settings-field-control"><input type="checkbox" checked={steamName.show} onChange={event => steamName.change(event.currentTarget.checked)} />
                        {displayLocale === "th" ? "แสดงชื่อ Steam" : "Show Steam name"}</span>
                      <small>{displayLocale === "th" ? "แสดงชื่อ Steam ในส่วนติดต่อแอปนี้" : "Show your Steam name in this app's interface."}</small>
                    </label>
                    <label className="settings-field-row">
                      <span className="settings-field-label">{displayLocale === "th" ? "รูปลักษณ์ / กระจก" : "Appearance / Glass"}</span>
                      <select aria-label={displayLocale === "th" ? "รูปลักษณ์ / กระจก" : "Appearance / Glass"}
                        value={glass.level} onChange={event => glass.changeLevel(event.currentTarget.value as GlassLevel)}>
                        <option value="off">{displayLocale === "th" ? "ปิด" : "Off"}</option>
                        <option value="low">{displayLocale === "th" ? "อ่อน" : "Low"}</option>
                        <option value="medium">{displayLocale === "th" ? "กลาง" : "Medium"}</option>
                        <option value="high">{displayLocale === "th" ? "เข้ม" : "High"}</option>
                      </select>
                      <small>{displayLocale === "th" ? "บันทึกในเครื่องสำหรับหน้าจอนี้" : "Saved locally for this renderer."}</small>
                    </label>
                    {settingsNotice && <p className="locale-notice" role="status">{settingsNotice}</p>}
                  </section>
                ),
                "overlay-layout": <LayoutEditor locale={displayLocale} />,
                "minimap-capture": (
                  <>
                    <section className="shell-capture-settings" aria-label={displayLocale === "th" ? "ตั้งค่ามินิแมปและการจับภาพ" : "Minimap and capture settings"}>
                      <MinimapPanel locale={displayLocale === "en" ? "en" : "th"} layout="settings" />
                    </section>
                    <LastSeenSetting locale={displayLocale} />
                    <div className="shell-guide-slot">
                      {status && !hostLost ? <Guide status={status} locale={displayLocale} setup={setup} /> : (
                        <p className={hostLost ? "banner banner-warn" : "muted"} role={hostLost ? "alert" : "status"}>
                          {hostLost ? `${text.hostLost} — ${text.hostOutdated}` : text.loading}
                        </p>
                      )}
                    </div>
                  </>
                ),
                "replay-ai": <AnalyticsSettings locale={displayLocale} />,
                hotkeys: <><ShowHotkeySettings locale={displayLocale} /><VoiceSettings locale={displayLocale} /><AdviceSettings locale={displayLocale} /></>,
                "privacy-data": <><DraftSettings /><NewsSettings locale={displayLocale} /><OpenDotaSettings locale={displayLocale} /><GameDataDeliverySetting locale={displayLocale} /><HealthMeasureSetting locale={displayLocale} /></>,
                developer: (
                  <section className="settings-preferences-card" aria-label={displayLocale === "th" ? "ตั้งค่านักพัฒนา" : "Developer preferences"}>
                    <label className="settings-field-row">
                      <span className="settings-field-label">{text.shell.developerMode}</span>
                      <span className="settings-field-control"><input type="checkbox" checked={developerMode.enabled}
                        onChange={event => developerMode.change(event.currentTarget.checked)} />{displayLocale === "th" ? "เปิดโหมดนักพัฒนา" : "Enable developer mode"}</span>
                      <small>{displayLocale === "th" ? "ใช้แสดงบันทึกและเครื่องมือสำหรับนักพัฒนา" : "Enables developer logs and tools."}</small>
                    </label>
                  </section>
                ),
                "audio-controls": <OrbSettings locale={displayLocale} />,
              }} />
            </div>
          )}

          {activePage === "status" && (
            <div className={`shell-screen shell-status${setupNeeded ? " has-gsi-setup" : ""}${hostLost ? " is-outdated" : ""}`}>
              {setupNeeded && <div className="shell-status-setup"><GsiSetupCard status={hostLost ? null : status} locale={displayLocale} setup={setup} /></div>}
              <div className="shell-status-grid">
                <div className="shell-readiness">
                  {status ? <Readiness status={status} locale={displayLocale} accountRequired={accountRequired} /> : (
                    <p className={hostLost ? "banner banner-warn" : "muted"} role={hostLost ? "alert" : "status"}>
                      {hostLost ? `${text.hostLost} — ${text.hostOutdated}` : text.loading}
                    </p>
                  )}
                </div>
                {status && <div className="shell-own-hero"><OwnHero snap={snapshot} phase={status.session.phase}
                  sourceLive={status.intake.state === "receiving" && !hostLost} locale={displayLocale} /></div>}
                <div className="shell-audio-panel"><AudioPanel status={status} locale={displayLocale} mute={mute} /></div>
                <div className="shell-demo-panel"><DemoPanel /></div>
                {LabPanel && <Suspense fallback={null}><LabPanel /></Suspense>}
              </div>
              <AboutPanel view={version} locale={displayLocale}>
                <UpdateControl appVersion={version} locale={displayLocale} snapshot={update} check={update.check} install={update.install} openReleasePage={update.openReleasePage} />
              </AboutPanel>
            </div>
          )}

          {activePage === "logs" && (developerMode.enabled ? <LogsTab visible locale={displayLocale} /> : (
            <div className="shell-screen shell-empty-state" role="status">
              <h2>{text.shell.logsDeveloperOnly}</h2><button type="button" onClick={() => setActivePage("settings")}>{text.shell.goToSettings}</button>
            </div>
          ))}

          {activePage === "support" && <SupportPage locale={displayLocale === "en" ? "en" : "th"}
            key={account.canSignOut ? "in" : "out"} canSend={account.canSignOut} entry={supportEntry} />}

          {activePage === "account" && <AccountPage account={account} locale={displayLocale} port={accountPort}
            liveMatch={accountHandoffBlocked ?? undefined} back={() => navigate(DEFAULT_SHELL_DESTINATION)}
            devices={<DevicesCard locale={displayLocale === "en" ? "en" : "th"} />} />}
        </section>
        <StatusFooter dock={<VoiceHud locale={displayLocale} onOpenSettings={openVoiceSettings} />}
          version={<FooterVersion appVersion={version} locale={displayLocale} snapshot={update} check={update.check} openReleasePage={update.openReleasePage} />}
          statusLabel={hostLost ? (displayLocale === "th" ? "ออฟไลน์" : "Offline") : footerStateLabel(capture?.phase ?? null, displayLocale)}
          tone={hostLost ? "stale" : headerState.capture.tone}
          resources={hostLost ? null : resources.current} resourceSummary={resources.summary}
          capture={hostLost ? null : capture} preview={previewMetrics}
          labels={{ region: displayLocale === "th" ? "สถานะและทรัพยากรเครื่อง" : "App status and resource metrics",
            cpu: "CPU", ram: "RAM", capture: "CAP", received: "RX", painted: "PAINT",
            cpuTitle: displayLocale === "th" ? "CPU ที่โฮสต์รายงาน" : "CPU reported by the host",
            ramTitle: displayLocale === "th" ? "หน่วยความจำกลุ่มแอปที่โฮสต์รายงาน" : "App group memory reported by the host",
            captureTitle: displayLocale === "th" ? "FPS การจับภาพที่โฮสต์รายงาน" : "Capture FPS reported by the host",
            receivedTitle: `${displayLocale === "th" ? "FPS ภาพที่หน้าต่างได้รับ" : "Frames received per second by the window"}. ${previewRateTooltip(displayLocale)}`,
            paintedTitle: `${displayLocale === "th" ? "FPS ภาพที่หน้าต่างวาด" : "Frames painted per second by the window"}. ${previewRateTooltip(displayLocale)}` }} />
      </main>
      <RailRight updater={update} onUpdateDetails={() => navigate("status")} account={account} port={accountPort} version={version} locale={displayLocale}
        steamName={steamPersonaName(steamStatus, steamName.show)} showSteamName={steamName.show}
        labels={{ button: text.shell.accountButton, menu: text.shell.accountMenu, account: text.shell.accountProfile,
          settings: text.shell.destinations.settings, signIn: text.shell.signIn, signOut: text.shell.signOut,
          version: text.shell.version, friends: text.shell.friends, friendsNotYet: text.shell.friendsNotYet,
          presence: text.shell.presence }}
        currentPage={activePage} navigate={(page) => {
          if (page !== "tickets") { setActivePage(page); return; }
          setSupportEntry({ view: "tickets" });
          setActivePage("support");
        }} />
      <VolumeToast locale={displayLocale} />
      <HealthOffer
        locale={displayLocale}
        signedIn={account.state === "online" || account.state === "offline"}
        blocked={status === null || hostLost || accountHandoffBlocked !== false || showGsiFirstRun}
      />
      {showGsiFirstRun && status && !hostLost && (
        <GsiFirstRunDialog
          locale={displayLocale}
          status={status}
          setup={setup}
          onDecline={() => {
            writeGsiFirstRunAnswer(() => window.localStorage.setItem(GSI_FIRST_RUN_STORAGE_KEY, "declined"));
            setShowGsiFirstRun(false);
          }}
          onClose={() => setShowGsiFirstRun(false)}
          onAccepted={() => writeGsiFirstRunAnswer(() => window.localStorage.setItem(GSI_FIRST_RUN_STORAGE_KEY, "accepted"))}
        />
      )}
    </div>
  );
}
