// Wires the first-use GSI setup model to the host facts, the stored state and the existing
// `gsi_setup` call. Every install surface goes through `setup` here, so the stored state follows it.
import { useCallback, useEffect, useRef, useState } from "react";
import type { RuntimeStatus } from "../types";
import { setExitInstant } from "./exitMotion";
import { readGsiSetupFacts, type GsiSetupFacts } from "./gsiFacts";
import {
  lockConfirmed, lockPending, newRun, onboardingView, reduceRun,
  type OnboardingInput, type OnboardingRun, type OnboardingView, type RunEvent,
} from "./onboardingModel";
import {
  NEW_ONBOARDING, checklistDone, checklistHidden, installSucceeded, loadOnboarding, lockShown, modeNoteSeen,
  playerLeft, saveOnboarding, type OnboardingLeave, type OnboardingState,
} from "./onboardingStorage";

const FACTS_EVERY_MS = 3_000;
const OTHER_MODAL = 'dialog[open], [aria-modal="true"]:not([data-setup-lock])';
const store = () => window.localStorage;

function useOtherModalOpen(): boolean {
  const read = () => typeof document !== "undefined" && document.querySelector(OTHER_MODAL) !== null;
  const [open, setOpen] = useState(read);
  useEffect(() => {
    const observer = new MutationObserver(() => setOpen(read()));
    observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ["open", "aria-modal"] });
    setOpen(read());
    return () => observer.disconnect();
  }, []);
  return open;
}

export interface Onboarding {
  view: OnboardingView;
  stored: OnboardingState;
  /** The lock is up or still to be decided; other first-run offers wait. */
  holdsOffers: boolean;
  setup: (replace: boolean) => Promise<string | null>;
  send: (event: RunEvent) => void;
  leave: (leave: OnboardingLeave) => void;
  done: () => void;
  hide: () => void;
  replay: () => void;
  noteSeen: () => void;
}

export function useOnboarding({ status, hostLost, setup }: {
  status: RuntimeStatus | null;
  hostLost: boolean;
  setup: (replace: boolean) => Promise<string | null>;
}): Onboarding {
  const [atStart] = useState(() => loadOnboarding(store));
  const [stored, setStored] = useState<OnboardingState>(() => (atStart !== null && atStart !== "unreadable" ? atStart : NEW_ONBOARDING));
  const storedRef = useRef(stored);
  const [run, setRun] = useState<OnboardingRun>(() => newRun(atStart));
  const [facts, setFacts] = useState<GsiSetupFacts | null>(null);
  const [factsRead, setFactsRead] = useState(false);
  const otherModalOpen = useOtherModalOpen();

  const change = useCallback((update: (state: OnboardingState) => OnboardingState) => {
    const next = update(storedRef.current);
    storedRef.current = next;
    setStored(next);
    saveOnboarding(store, next);
  }, []);
  const send = useCallback((event: RunEvent) => setRun((current) => reduceRun(current, event)), []);
  const refreshFacts = useCallback(async () => {
    const next = await readGsiSetupFacts();
    setFacts(next);
    setFactsRead(true);
    return next;
  }, []);

  const input: OnboardingInput = { status, hostLost, facts, stored, run, otherModalOpen };
  // An install state that depends on the facts is not decided before the first answer.
  const view: OnboardingView = factsRead ? onboardingView(input) : { kind: "none" };
  // A match or a lost host takes the surfaces away at once.
  const phase = status?.session.phase;
  setExitInstant(hostLost || phase === "draft" || phase === "pregame" || phase === "live" || phase === "post_game");
  const holdsOffers = status !== null && !hostLost && (!factsRead || lockPending(input));

  // The shimmer stops while the window is hidden.
  useEffect(() => {
    const mark = () => document.documentElement.toggleAttribute("data-window-hidden", document.hidden);
    mark();
    document.addEventListener("visibilitychange", mark);
    return () => document.removeEventListener("visibilitychange", mark);
  }, []);

  const haveStatus = status !== null;
  const polling = view.kind !== "none";
  useEffect(() => {
    if (!haveStatus) return;
    void refreshFacts();
    if (!polling) return;
    const timer = window.setInterval(() => void refreshFacts(), FACTS_EVERY_MS);
    return () => window.clearInterval(timer);
  }, [haveStatus, polling, refreshFacts]);

  const lockUp = view.kind === "lock";
  useEffect(() => {
    if (!lockUp || run.lockShown) return;
    send({ type: "lock_shown" });
    change(lockShown);
  }, [lockUp, run.lockShown, send, change]);

  const confirmed = lockConfirmed(input);
  useEffect(() => {
    if (confirmed) send({ type: "confirmed" });
  }, [confirmed, send]);

  const install = useCallback(async (replace: boolean) => {
    send({ type: "install_pressed" });
    const code = await setup(replace);
    // The host clears first data for a file it wrote again, so read before recording the install.
    const after = await refreshFacts();
    if (code === null) change((state) => installSucceeded(state, after?.first_data ?? false));
    send({ type: "install_returned", code });
    return code;
  }, [setup, send, refreshFacts, change]);

  return {
    view,
    stored,
    holdsOffers,
    setup: install,
    send,
    leave: (leave) => {
      change((state) => playerLeft(state, leave));
      send({ type: "left" });
    },
    done: () => {
      change(checklistDone);
      send({ type: "replay_closed" });
    },
    hide: () => {
      change((state) => checklistHidden(state, true));
      send({ type: "replay_closed" });
    },
    replay: () => {
      change((state) => checklistHidden(state, false));
      send({ type: "replay" });
    },
    noteSeen: () => change(modeNoteSeen),
  };
}
