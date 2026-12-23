// Form rules of the support report. The closed list is docs/data/support-ticket-fields.json (the tests keep
// these constants equal to it); the host checks everything again and builds the text.

export const SUPPORT_TYPES = ["bug", "suggestion", "help"] as const;
export const SUPPORT_AREAS = ["display", "audio", "dota_connection", "detection", "packs", "pack_content", "voice", "account", "install_update", "online", "store", "website", "unsure"] as const;
export const TITLE_CHARS = { min: 3, max: 120 } as const;
export const BODY_CHARS = { min: 10, max: 4000 } as const;

export type SupportType = (typeof SUPPORT_TYPES)[number];
export type SupportArea = (typeof SUPPORT_AREAS)[number];

export type SupportDraft = {
  type: SupportType;
  area: SupportArea;
  title: string;
  body: string;
  /** Never ticked in advance; every new form starts unticked. */
  includeDiagnostics: boolean;
  /** Set by the first preview, kept while this form is edited. */
  reportRef: string | null;
};

export type SupportReport = { report_ref: string; text: string };

export function emptyDraft(): SupportDraft {
  return { type: "bug", area: "unsure", title: "", body: "", includeDiagnostics: false, reportRef: null };
}

/** Characters as the host counts them (code points), not UTF-16 units. */
export function charCount(text: string): number {
  return [...text].length;
}

const within = (text: string, limits: { min: number; max: number }) => {
  const count = charCount(text.trim());
  return count >= limits.min && count <= limits.max;
};

export function canPreview(draft: SupportDraft): boolean {
  return within(draft.title, TITLE_CHARS) && within(draft.body, BODY_CHARS);
}

export type SensitiveKind = "email" | "steam_id" | "token" | "user_path";
export type Sensitive = { kind: SensitiveKind; field: "title" | "body"; line: number; match: string };

const PATTERNS: readonly (readonly [SensitiveKind, RegExp])[] = [
  ["email", /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g],
  ["steam_id", /(?<!\d)7656119\d{10}(?!\d)/g],
  // A JWT, a prefixed secret key, or one long run that mixes letters and digits.
  ["token", /eyJ[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]+){0,2}|\b(?:sk|pk|ghp|gho|sbp)[-_][A-Za-z0-9_-]{16,}|\b(?=[A-Za-z_-]*\d)(?=[\d_-]*[A-Za-z])[A-Za-z0-9_-]{32,}/g],
  ["user_path", /[A-Za-z]:[\\/]+Users[\\/]+[^\\/\s]+/gi],
];

/** A warning aid only: it does not block, and it cannot promise to find everything. */
export function findSensitive(title: string, body: string): Sensitive[] {
  const found: Sensitive[] = [];
  for (const [field, text] of [["title", title], ["body", body]] as const) {
    text.split("\n").forEach((lineText, index) => {
      for (const [kind, pattern] of PATTERNS) {
        for (const [match] of lineText.matchAll(pattern)) found.push({ kind, field, line: index + 1, match });
      }
    });
  }
  return found;
}
