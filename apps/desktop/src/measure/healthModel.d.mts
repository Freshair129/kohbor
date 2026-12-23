export interface HealthCopy {
  title: string; draftNotice: string; why: string; fields: string; never: string; stored: string;
  recipient: string; retention: string; when: string; revoke: string; declining: string;
  sentLogLink: string; providerIp: string;
}
export interface HealthRetention { plan: string; platformLogDays: number; checkedOn: string; dashboardInspected: boolean }
export interface HealthSentRecord { time: string; kind: string; body: string }
export interface HealthView {
  switchVisible: boolean; on: boolean; deletePending: boolean; deleteFailed: boolean; queued: number;
  consentVersion: number; recipientHost: string; retention: HealthRetention | null; copy: HealthCopy | null;
  sentLog: HealthSentRecord[];
}
export type HealthState = "hidden" | "off" | "on" | "delete_pending";
export function parseHealthView(raw: unknown): HealthView | null;
export function healthState(view: HealthView | null): HealthState;
export function canGrant(view: HealthView | null): boolean;
export function shouldOfferHealth(view: HealthView | null, when: { signedIn: boolean; blocked: boolean; offeredVersion: number }): boolean;
export function sentLogRows(view: HealthView | null, limit?: number): HealthSentRecord[];
