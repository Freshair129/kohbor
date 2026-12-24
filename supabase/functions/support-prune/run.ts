// Runs the retention delete, then removes the storage objects whose rows are gone. Tested without Deno.
import type { Deps } from "../support-ticket/handler.ts";

export async function runPrune(deps: Deps): Promise<{ pruned: unknown; removed: number; complete: boolean }> {
  const pruned = await deps.rpc("support_prune", {});
  let removed = 0;
  // ponytail: at most 20 batches per run; what is left goes with the next daily run.
  for (let i = 0; i < 20; i++) {
    const paths = (await deps.rpc("support_orphans_list", { p_limit: 100 })) as string[];
    if (!paths.length) return { pruned, removed, complete: true };
    if (!(await deps.remove(paths))) break;
    await deps.rpc("support_orphans_done", { p_paths: paths });
    removed += paths.length;
  }
  return { pruned, removed, complete: false };
}
