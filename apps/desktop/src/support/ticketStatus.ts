// What the shell needs from the tickets outside the support page: the unread dot and the sign-out warning.
// Both read what the host already keeps; neither asks the server.

import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { SUPPORT_COPY } from "./copy";
import type { QueuedTicket, TicketList } from "./ticketModel";

const CHANGED = "kohbor:support-changed";

export function announceTickets(): void {
  window.dispatchEvent(new Event(CHANGED));
}

export function useUnreadTickets(signedIn: boolean, menuOpen: boolean): boolean {
  const [unread, setUnread] = useState(false);
  useEffect(() => {
    if (!signedIn || !isTauri()) {
      setUnread(false);
      return undefined;
    }
    const read = () => {
      invoke<TicketList>("support_tickets_list", { refresh: false })
        .then((list) => setUnread(list.unread === true), () => undefined);
    };
    read();
    const timer = window.setInterval(read, 60_000);
    // MyTickets announces after it has read the list itself.
    window.addEventListener(CHANGED, read);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener(CHANGED, read);
    };
  }, [signedIn, menuOpen]);
  return unread;
}

/** False when the user keeps the sign-in because tickets are still waiting on this PC. */
export async function confirmSignOut(locale: "th" | "en"): Promise<boolean> {
  if (!isTauri()) return true;
  let waiting = 0;
  try {
    waiting = (await invoke<{ items: QueuedTicket[] }>("support_queue_list")).items.length;
  } catch {
    return true;
  }
  return waiting === 0 || window.confirm(SUPPORT_COPY[locale].tickets.signOutWarning.replace("{n}", String(waiting)));
}
