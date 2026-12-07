export const TOPBAR_READER_DEFAULT_ENABLED = true;

/** Read only the persisted top-bar setting from its dedicated host command. */
export function topbarReaderEnabledFromHost(value: unknown): boolean {
  return typeof value === "boolean" ? value : TOPBAR_READER_DEFAULT_ENABLED;
}
