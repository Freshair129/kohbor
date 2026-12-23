import type { UpdateReply } from "./updateModel";

export type RailUpdateKind = "available" | "downloading" | "ready" | "installing" | "failed";

/** What the rail button shows. Null hides it: no newer version is known, which is not the same as "latest". */
export function railUpdateKind(reply: UpdateReply | null): RailUpdateKind | null {
  if (!reply?.available) return null;
  return reply.state === "available" || reply.state === "downloading" || reply.state === "ready"
    || reply.state === "installing" || reply.state === "failed" ? reply.state : null;
}
