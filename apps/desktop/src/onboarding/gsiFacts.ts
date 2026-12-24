// The host facts for the first-use GSI setup steps (`gsi_setup_facts`, GSI-INTAKE-SPEC §9.1).
// An answer that does not match the shape exactly is no answer: the caller treats every fact as unknown.
import { invoke } from "@tauri-apps/api/core";

export interface GsiSetupFacts {
  schema_version: "1.0.0";
  game_lookup: "found" | "steam_missing" | "not_found" | "multiple";
  config_file: "not_recorded" | "match" | "absent" | "changed" | "unknown";
  dota_start: "closed" | "before_config" | "after_config" | "unknown";
  first_data: boolean;
  auth_rejected_age_ms: number | null;
}

const GAME_LOOKUP = ["found", "steam_missing", "not_found", "multiple"];
const CONFIG_FILE = ["not_recorded", "match", "absent", "changed", "unknown"];
const DOTA_START = ["closed", "before_config", "after_config", "unknown"];
const KEYS = ["schema_version", "game_lookup", "config_file", "dota_start", "first_data", "auth_rejected_age_ms"];

export function parseGsiSetupFacts(value: unknown): GsiSetupFacts | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const facts = value as Record<string, unknown>;
  if (Object.keys(facts).length !== KEYS.length || !KEYS.every((key) => key in facts)) return null;
  const age = facts.auth_rejected_age_ms;
  const valid =
    facts.schema_version === "1.0.0" &&
    GAME_LOOKUP.includes(facts.game_lookup as string) &&
    CONFIG_FILE.includes(facts.config_file as string) &&
    DOTA_START.includes(facts.dota_start as string) &&
    typeof facts.first_data === "boolean" &&
    (age === null || (Number.isSafeInteger(age) && (age as number) >= 0));
  return valid ? (facts as unknown as GsiSetupFacts) : null;
}

/** `null` when the call fails or answers something else: unknown, never a guess. */
export async function readGsiSetupFacts(
  call: (command: string) => Promise<unknown> = invoke,
): Promise<GsiSetupFacts | null> {
  try {
    return parseGsiSetupFacts(await call("gsi_setup_facts"));
  } catch {
    return null;
  }
}
