export type DeliverySet = "installer" | "cache" | "partial" | "none";
export type DeliveryPhase = "idle" | "waiting_match" | "loading" | "done" | "failed";

export interface DeliveryView {
  build: number;
  enabled: boolean;
  disclosureSeen: boolean;
  set: DeliverySet;
  phase: DeliveryPhase;
  /** A stable machine code (for example `network` or `bad_signature`), never free text. */
  code: string | null;
  fetchedFiles: number;
  fetchedBytes: number;
  failedFiles: number;
  /** Unix seconds when the manifest in use was kept, if the set is not from the installer. */
  fetchedAt: number | null;
}

export type DeliveryKind =
  | "unknown" | "installer" | "downloaded" | "downloading" | "waiting"
  | "failed" | "rejected" | "not_published" | "off" | "unavailable" | "none";

export interface DeliveryState {
  kind: DeliveryKind;
  code: string | null;
  retry: boolean;
  fetchedAt: number | null;
}

export const DELIVERY_REJECTED_CODES: ReadonlySet<string>;
export function parseDeliveryView(raw: unknown): DeliveryView | null;
export function deliveryRunning(view: DeliveryView | null): boolean;
export function deliveryState(view: DeliveryView | null): DeliveryState;
export type DeliveryMessage = "downloading" | "waiting" | "failed" | "rejected" | "not_published" | "off";
export interface DeliveryRowModel { message: DeliveryMessage | null; action: "retry" | "settings" | null }
export function deliveryRow(state: DeliveryState, textAvailable: boolean): DeliveryRowModel;
export function disclosureDue(view: DeliveryView | null): boolean;
export function deliveryStamp(view: DeliveryView | null): string;
export function deliveryDate(unixSeconds: number | null): string | null;
