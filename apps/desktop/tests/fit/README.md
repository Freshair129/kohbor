# Live responsive fit harness

From `apps/desktop`, start the Vite dev server by your normal lead workflow, then run:

```powershell
node tests/fit/live-fit.mjs --url "http://localhost:1420/?mock=1&live=1&roster=10"
```

The script launches headless Edge, drives page viewports with the DevTools protocol, and checks the nine UI-002 window sizes, the 340×300 too-small state, the `draft3` unknown slots, and the reduced-card popover at 800×600. It also reports 380×360 without assertions, hides the mock scenario panel in its own page context, and checks the smallest visible text in cards and across the Live host. Pass `--edge`, `--out`, or `--shots` to select the Edge executable, JSON report, or screenshot directory.

The default JSON report and run log are written in a fresh system temp directory outside the repository. This is **synthetic evidence** from fixture heroes in the browser mock; it says nothing about a live match or the native window.
