// Shared alpha invite constants and credential helpers. Never log keys or hashes.
export const SITE = "https://kohbor-site-prototype.vercel.app";
export const FROM_NAME = "เกาะเบาะ Kohbor";

export function newKey(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export async function sha256Hex(text: string): Promise<string> {
  const d = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));
  return Array.from(d, b => b.toString(16).padStart(2, "0")).join("");
}
