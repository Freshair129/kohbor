import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { SUPPORT_COPY } from "./copy";
import { announceTickets } from "./ticketStatus";
import {
  CLOSE_REASONS,
  REPLY_CHARS,
  TICKET_STATUSES,
  ticketCode,
  type Cancelled,
  type Outcome,
  type QueuedTicket,
  type TicketDetail,
  type TicketList,
} from "./ticketModel";

type Detail = TicketDetail & { number: string };

/** The queue on this PC, then the tickets on the server. Ticket text is shown as plain text only. */
export function MyTickets({ locale }: { locale: "th" | "en" }) {
  const copy = SUPPORT_COPY[locale];
  const text = copy.tickets;
  const [queue, setQueue] = useState<QueuedTicket[]>([]);
  const [list, setList] = useState<TicketList | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [reply, setReply] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  /** A request waiting for "I am not in a match". */
  const [confirm, setConfirm] = useState<(() => Promise<void>) | null>(null);
  const messageRef = useRef<string | null>(null);

  const load = useCallback(async (refresh: boolean) => {
    try {
      const [queued, tickets] = await Promise.all([
        invoke<{ items: QueuedTicket[] }>("support_queue_list"),
        invoke<TicketList>("support_tickets_list", { refresh }),
      ]);
      setQueue(queued.items);
      setList(tickets);
      announceTickets();
    } catch {
      setMessage(text.codes.unknown);
    }
  }, [text]);

  useEffect(() => {
    void load(true);
    const timer = window.setInterval(() => { void load(false); }, 15_000);
    return () => window.clearInterval(timer);
  }, [load]);

  /** Runs one host command, asking first when the game phase is unknown. */
  const run = async (command: string, args: Record<string, unknown>, done: () => void, confirmed = false) => {
    setBusy(true);
    setMessage(null);
    setConfirm(null);
    try {
      const outcome = await invoke<Outcome>(command, { ...args, confirmed });
      if (outcome.status === "confirm_needed") setConfirm(() => () => run(command, args, done, true));
      else if (outcome.status === "error" || outcome.status === "refused") setMessage(text.codes[ticketCode(outcome.code)]);
      else if (outcome.status === "queued") setMessage(outcome.reason === "in_match" ? text.queuedMatch : text.sendFailed);
      else if (outcome.status !== "cancelled") done();
    } catch {
      setMessage(text.codes.unknown);
    }
    setBusy(false);
    await load(false);
  };

  // Not held back by `busy`: it must work while a send from this screen is under way.
  const cancelSend = async (reportRef: string) => {
    setConfirm(null);
    try {
      const result = await invoke<Cancelled>("support_queue_cancel", { reportRef });
      setMessage(result.status === "ok"
        ? text.cancelled[result.reached].replace("{ticket}", result.ticket_no ?? "")
        : text.codes[ticketCode(result.code)]);
    } catch {
      setMessage(text.codes.unknown);
    }
    await load(false);
  };

  const open = async (ticketNo: string) => {
    setBusy(true);
    setMessage(null);
    try {
      const result = await invoke<({ status: "ok" } & TicketDetail) | { status: "error"; code: string }>("support_ticket_get", { ticketNo });
      if (result.status === "ok") {
        setDetail({ number: ticketNo, ticket: result.ticket, messages: result.messages });
        setReply("");
        messageRef.current = null;
      } else setMessage(text.codes[ticketCode(result.code)]);
    } catch {
      setMessage(text.codes.unknown);
    }
    setBusy(false);
    await load(false);
  };

  const copyText = (value: string) => {
    navigator.clipboard.writeText(value).then(() => setMessage(copy.copied), () => setMessage(copy.copyFailed));
  };

  const status = (value: string) => text.statuses[TICKET_STATUSES.find((known) => known === value) ?? "unknown"];
  const reason = (value: string | null) => {
    const known = CLOSE_REASONS.find((entry) => entry === value);
    return value === null ? "" : ` · ${text.reasons[known ?? "unknown"]}`;
  };
  const time = (value: string | null) => {
    const at = value === null ? Number.NaN : Date.parse(value);
    return Number.isNaN(at) ? text.timeUnknown : new Date(at).toLocaleString(locale === "th" ? "th-TH" : "en-GB");
  };

  const send = (ticketNo: string, closed: boolean) => {
    messageRef.current ??= crypto.randomUUID();
    void run("support_ticket_reply", { ticketNo, messageRef: messageRef.current, body: reply, reopen: closed }, () => {
      messageRef.current = null;
      setReply("");
      void open(ticketNo);
    });
  };

  const remove = (ticketNo: string) => {
    if (!window.confirm(text.deleteConfirm.replace("{ticket}", ticketNo))) return;
    void run("support_ticket_delete", { ticketNo }, () => setDetail(null));
  };

  const notices = (
    <>
      {confirm && (
        <div className="support-warning" role="alertdialog" aria-label={text.confirmQuestion}>
          <p>{text.confirmQuestion}</p>
          <div className="support-actions">
            <button type="button" className="support-primary" onClick={() => { void confirm(); }}>{text.confirmYes}</button>
            <button type="button" onClick={() => setConfirm(null)}>{text.cancel}</button>
          </div>
        </div>
      )}
      {message && <p className="support-note" role="status">{message}</p>}
    </>
  );

  if (detail) {
    const ticket = detail.ticket;
    const closed = ticket.status === "closed";
    const length = [...reply.trim()].length;
    return (
      <section className="support-form" aria-label={detail.number}>
        <div className="support-actions">
          <button type="button" onClick={() => { setDetail(null); setMessage(null); setConfirm(null); }}>{copy.back}</button>
        </div>
        <h3>{detail.number} · {ticket.title}</h3>
        <p className="support-ref">{status(ticket.status)}{reason(ticket.close_reason)}{ticket.fixed_in ? ` · ${text.fixedIn} ${ticket.fixed_in}` : ""}</p>
        {ticket.body && <p className="support-message">{ticket.body}</p>}
        {detail.messages.map((entry, index) => (
          <div key={index} className="support-message" data-author={entry.author}>
            <small>{entry.author === "staff" ? "Kohbor" : text.you} · {time(entry.at)}</small>
            <p>{entry.body}</p>
          </div>
        ))}
        <label>{closed ? text.reopenLabel : text.replyLabel}
          <textarea rows={4} value={reply} onChange={(event) => { setReply(event.currentTarget.value); messageRef.current = null; }} />
        </label>
        <p className="support-note">{copy.bodyWarning}</p>
        {notices}
        <div className="support-actions">
          <button type="button" className="support-primary" disabled={busy || length < REPLY_CHARS.min || length > REPLY_CHARS.max}
            onClick={() => send(detail.number, closed)}>{closed ? text.reopen : text.reply}</button>
          <button type="button" disabled={busy} onClick={() => remove(detail.number)}>{text.delete}</button>
        </div>
      </section>
    );
  }

  return (
    <section className="support-form" aria-label={text.mine}>
      {notices}
      {queue.length > 0 && <h3>{text.queue}</h3>}
      {queue.map((item) => (
        <article key={item.report_ref} className="support-row">
          <strong>{item.ticket_no ?? item.report_ref} · {item.title}</strong>
          <span>{text.queueStates[item.state]}{item.code ? ` · ${text.codes[ticketCode(item.code)]}` : ""}{item.images > 0 ? ` · ${text.images} ${item.images_sent}/${item.images}` : ""}</span>
          <div className="support-actions">
            <button type="button" disabled={busy || item.state === "consent_changed"}
              onClick={() => { void run("support_queue_send", { reportRef: item.report_ref }, () => setMessage(null)); }}>{text.sendNow}</button>
            <button type="button" onClick={() => { void cancelSend(item.report_ref); }}>{text.cancelSend}</button>
            <button type="button" onClick={() => copyText(item.text)}>{text.copyInstead}</button>
          </div>
          {item.images > 0 && <small>{text.copyNoImages}</small>}
        </article>
      ))}
      <div className="support-actions">
        <h3>{text.mine}</h3>
        <button type="button" disabled={busy} onClick={() => { void load(true); }}>{text.refresh}</button>
      </div>
      {list && !list.signed_in && <p className="support-note">{text.codes.signin}</p>}
      {list?.code && <p className="support-note" role="status">{text.codes[ticketCode(list.code)]}</p>}
      {list?.signed_in && list.tickets === null && <p className="support-note">{text.listUnknown}</p>}
      {list?.tickets?.length === 0 && <p className="support-note">{text.listEmpty}</p>}
      {list?.tickets?.map((ticket) => (
        <button key={ticket.ticket_no} type="button" className="support-row" disabled={busy} onClick={() => { void open(ticket.ticket_no); }}>
          <strong>{ticket.unread && <span className="support-unread-dot" role="img" aria-label={text.unread} />}{ticket.ticket_no} · {ticket.title}</strong>
          <span>{status(ticket.status)}{reason(ticket.close_reason)} · {time(ticket.updated_at)}</span>
        </button>
      ))}
    </section>
  );
}
