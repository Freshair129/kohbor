# Live responsive fit harness

From `apps/desktop`, start the Vite dev server by your normal lead workflow, then run:

```powershell
node tests/fit/live-fit.mjs --url "http://localhost:1420/?mock=1&live=1&roster=10"
```

The script launches headless Edge and checks UI-002 sizes, the 340×300 too-small state, `draft3` at field-supported sizes, and popovers at 800×600 and 480×400. It reports 380×360, 1000×600 and below-floor draft sizes as informational cases. The `header` cases add the Lab evidence chip and the microphone-consent voice dock and check that status chips do not overlap and the dock covers no hero card; required informational/popover screenshots go under the temp run directory unless `--shots` is supplied. It hides the mock scenario panel in its own page context and checks card and page text separately. Pass `--edge`, `--out`, `--shots`, or `--revision` to select the Edge executable, report, screenshots, or source revision label.

The default JSON report and run log are written in a fresh system temp directory outside the repository. This is **synthetic evidence** from fixture heroes in the browser mock; it says nothing about a live match or the native window.
