// A native call made while the app is still starting can fail although nothing is wrong: the media
// service prepares the installed packs before it answers, and a request gives up after 10 seconds.
// Callers that load once at mount use this, so one early failure does not stay on screen.

export const STARTUP_RETRY_DELAYS_MS: readonly number[] = [2_000, 5_000, 10_000, 20_000];

export interface StartupRetryOptions {
  delays?: readonly number[];
  wait?: (ms: number) => Promise<void>;
  /** True when the caller no longer wants the result; no further call is made. */
  cancelled?: () => boolean;
}

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** Run `call`, retrying after each delay while it throws. The last failure is rethrown. */
export async function retryAtStartup<T>(call: () => Promise<T>, options: StartupRetryOptions = {}): Promise<T> {
  const { delays = STARTUP_RETRY_DELAYS_MS, wait = sleep, cancelled = () => false } = options;
  for (let attempt = 0; ; attempt += 1) {
    try {
      return await call();
    } catch (failure) {
      const delay = delays[attempt];
      if (delay === undefined || cancelled()) throw failure;
      await wait(delay);
      if (cancelled()) throw failure;
    }
  }
}
