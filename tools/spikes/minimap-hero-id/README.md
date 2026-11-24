# Minimap hero identity evaluator

This is a dependency-free offline evaluator for a **five-known-enemy** minimap experiment. It reads 8-bit RGB/RGBA PNG frames, applies supplied human marker boxes, and compares each visible crop against exactly five bundled hero templates.

Methods:

- `template_match`: zero-mean normalized grayscale correlation.
- `color_histogram_plus_template`: 75% normalized correlation plus 25% 12-bin saturation-weighted hue histogram intersection.

The evaluator does not find marker boxes. It cannot measure detector misses, fog-of-war absence, overlap/ping detection, capture overhead, or whole-frame performance. For future measurements, each frame manifest must contain the known five-hero lineup, current template filenames, screen dimensions, HUD scale, hero-icon setting, capture rate, match reference, and a complete annotation of visible marker boxes and conditions. Set confidence thresholds before evaluation if abstention rate is needed; changing thresholds after examining holdout results invalidates the holdout.

Run the pure-logic tests directly with Node:

```powershell
node --test --test-isolation=none tools/spikes/minimap-hero-id/evaluate.test.mjs
```

`--test-isolation=none` keeps Node's test runner in-process in this restricted Windows environment, where its default worker spawn is denied.

Recreate the current empty-data result and the separate synthetic matcher-cost diagnostic:

```powershell
node tools/spikes/minimap-hero-id/evaluate.mjs --manifest tools/spikes/minimap-hero-id/dataset-manifest.json --out tools/spikes/minimap-hero-id/results.json --benchmark --benchmark-frames 100
```

The benchmark feeds exact template images back to the matcher. It is a compute-only timing probe, not a labelled frame, an accuracy score, or native capture evidence.
