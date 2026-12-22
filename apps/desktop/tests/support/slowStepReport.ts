// Reports a test step that takes far longer than normal, with enough state to tell the causes apart:
//   cpuMs much lower than ms        -> the process was waiting (disk, scanner, another process), not working;
//   maxEventLoopDelayMs near ms     -> something blocked the event loop, so timers and replies were stuck;
//   pending / slowest (from detail) -> which module fetches were outstanding.
// Silent below the threshold. It never changes the step's result or error.
import { cpus, freemem, loadavg } from "node:os";
import { monitorEventLoopDelay, performance } from "node:perf_hooks";

export type SlowStepOptions = {
  thresholdMs?: number;
  report?: (line: string) => void;
  detail?: () => Record<string, unknown>;
};

export const SLOW_STEP_MS = 30_000;

export async function watchSlowStep<T>(step: string, run: () => Promise<T>, options: SlowStepOptions = {}): Promise<T> {
  const { thresholdMs = SLOW_STEP_MS, report = line => { process.stderr.write(`${line}\n`); }, detail } = options;
  const started = performance.now();
  const cpuStarted = process.cpuUsage();
  const delay = monitorEventLoopDelay();
  delay.enable();
  const emit = (state: "running" | "done" | "failed") => {
    const cpu = process.cpuUsage(cpuStarted);
    report(`[slow-step] ${JSON.stringify({
      step,
      state,
      ms: Math.round(performance.now() - started),
      cpuMs: Math.round((cpu.user + cpu.system) / 1000),
      maxEventLoopDelayMs: Math.round(delay.max / 1e6),
      freeMemMb: Math.round(freemem() / 1048576),
      cpus: cpus().length,
      load1: loadavg()[0],
      pid: process.pid,
      at: new Date().toISOString(),
      ...detail?.(),
    })}`);
  };
  // Fires while the step is still stuck, so a later timeout or kill does not lose the evidence.
  const timer = thresholdMs > 0 ? setTimeout(() => emit("running"), thresholdMs) : undefined;
  timer?.unref();
  let state: "done" | "failed" = "failed";
  try {
    const value = await run();
    state = "done";
    return value;
  } finally {
    clearTimeout(timer);
    delay.disable();
    if (performance.now() - started >= thresholdMs) emit(state);
  }
}
