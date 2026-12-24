// Shared by the support-* functions. `db` is a supabase-js client made with the service role key.
export const BUCKET = "support-attachments";

// deno-lint-ignore no-explicit-any
export function supportDeps(db: any) {
  return {
    async rpc(name: string, args: Record<string, unknown>): Promise<unknown> {
      const { data, error } = await db.rpc(name, args);
      if (error) throw Object.assign(new Error("rpc"), { code: error.code });
      return data;
    },
    async upload(path: string, bytes: Uint8Array<ArrayBuffer>, mime: string): Promise<boolean> {
      const { error } = await db.storage.from(BUCKET).upload(path, bytes, { contentType: mime, upsert: true });
      return !error;
    },
    async remove(paths: string[]): Promise<boolean> {
      const { error } = await db.storage.from(BUCKET).remove(paths);
      return !error;
    },
    /** A link valid for 60 seconds, or null. */
    async sign(path: string): Promise<string | null> {
      const { data, error } = await db.storage.from(BUCKET).createSignedUrl(path, 60);
      return error ? null : data?.signedUrl ?? null;
    },
  };
}

/** The request body as text, read only up to `max` bytes; null when it is longer. */
export async function readLimited(req: Request, max: number): Promise<{ text: string; bytes: number } | null> {
  if (Number(req.headers.get("content-length") ?? 0) > max) return null;
  const reader = req.body?.getReader();
  if (!reader) return { text: "", bytes: 0 };
  const chunks: Uint8Array[] = [];
  let bytes = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    bytes += value.length;
    if (bytes > max) { await reader.cancel(); return null; }
    chunks.push(value);
  }
  const all = new Uint8Array(bytes);
  let at = 0;
  for (const c of chunks) { all.set(c, at); at += c.length; }
  return { text: new TextDecoder().decode(all), bytes };
}
