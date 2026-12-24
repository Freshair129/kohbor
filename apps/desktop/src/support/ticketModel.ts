// Types of the ticket commands and the pure rules the screens use. No runtime imports: the tests load this.

export const MAX_IMAGES = 3;
export const MAX_IMAGE_BYTES = 2 * 1024 * 1024;
export const IMAGE_MIMES = ["image/png", "image/jpeg"] as const;
export const REPLY_CHARS = { min: 1, max: 4000 } as const;
export const TICKET_STATUSES = ["new", "triaged", "in_progress", "waiting_reporter", "fix_ready", "closed"] as const;
export const CLOSE_REASONS = ["fixed", "answered", "declined", "duplicate", "cannot_reproduce", "no_reply"] as const;
/** Every code the host can answer with; the copy has one line for each. */
export const CODES = [
  "not_invited", "signin", "limit", "offline", "bad_request", "conflict", "size", "not_found", "too_late",
  "consent_changed", "queue_full", "review_again", "save_failed", "image", "images", "form", "in_match", "deleted", "unknown",
] as const;

export type ImageMime = (typeof IMAGE_MIMES)[number];
export type TicketCode = (typeof CODES)[number];

export function ticketCode(code: unknown): TicketCode {
  return CODES.find((known) => known === code) ?? "unknown";
}

export type Review = {
  report_ref: string;
  ticket: Record<string, unknown>;
  diagnostics: Record<string, unknown> | null;
  images: { mime: string; bytes: number | null }[];
  text: string;
};

export type ReviewOutcome = { status: "ok"; review: Review } | { status: "error"; code: string };

export type Outcome =
  | { status: "sent"; ticket_no: string }
  | { status: "queued"; reason: "in_match" | "retry" | "needs_user"; ticket_no: string | null; code?: string }
  | { status: "refused"; code: string; ticket_no: string | null }
  | { status: "confirm_needed" }
  | { status: "cancelled"; ticket_no: string | null }
  | { status: "error"; code: string }
  | { status: "ok" };

export type QueuedTicket = {
  report_ref: string;
  title: string | null;
  images: number;
  images_sent: number;
  ticket_no: string | null;
  state: "waiting" | "retry" | "needs_user" | "refused" | "consent_changed";
  code: string | null;
  text: string;
};

/** Whether a cancelled ticket already reached the server. */
export type Cancelled = { status: "ok"; reached: "yes" | "maybe" | "no"; ticket_no: string | null } | { status: "error"; code: string };

export type Summary = {
  ticket_no: string;
  report_ref: string | null;
  type: string;
  area: string;
  title: string;
  status: string;
  close_reason: string | null;
  fixed_in: string | null;
  image_count: number | null;
  unread: boolean;
  created_at: string | null;
  updated_at: string | null;
};

export type TicketList = {
  signed_in: boolean;
  /** Null when the list was never read: unknown, not empty. */
  tickets: Summary[] | null;
  unread: boolean;
  code: string | null;
};

export type TicketDetail = {
  ticket: Summary & { body?: string };
  messages: { author: "reporter" | "staff"; body: string; at: string | null }[];
};

/** Percent trimmed from each side. */
export type Crop = { left: number; top: number; right: number; bottom: number };

export const NO_CROP: Crop = { left: 0, top: 0, right: 0, bottom: 0 };

/** At least 5% of each side length stays. */
export function setCrop(crop: Crop, side: keyof Crop, percent: number): Crop {
  const opposite = ({ left: "right", right: "left", top: "bottom", bottom: "top" } as const)[side];
  const value = Math.min(Math.max(Math.round(percent) || 0, 0), 95 - crop[opposite]);
  return { ...crop, [side]: value };
}

export function cropRect(width: number, height: number, crop: Crop) {
  const x = Math.round((width * crop.left) / 100);
  const y = Math.round((height * crop.top) / 100);
  return {
    x,
    y,
    width: Math.max(1, Math.round((width * (100 - crop.left - crop.right)) / 100)),
    height: Math.max(1, Math.round((height * (100 - crop.top - crop.bottom)) / 100)),
  };
}

export function base64Bytes(data: string): number {
  const padding = data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0;
  return Math.floor((data.length * 3) / 4) - padding;
}

/** JPEG qualities and then scales to try, until the image fits; past the last one it is refused. */
export function encodeSteps(mime: ImageMime): { scale: number; quality: number }[] {
  const qualities = mime === "image/jpeg" ? [0.92, 0.82, 0.72] : [1];
  return [1, 0.8, 0.64, 0.5, 0.4].flatMap((scale) => qualities.map((quality) => ({ scale, quality })));
}
