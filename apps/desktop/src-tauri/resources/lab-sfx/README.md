# Lab sound effects compiled into the app

Original, non-voice effects from the banner lab. They are compiled into the binary with
`include_bytes!` (nothing is copied to the resource directory) and are small enough to keep in git.
No real-person voice and no third-party audio belongs here.

| File | Lab clip id | Length | SHA-256 | Use |
| --- | --- | --- | --- | --- |
| `lab-fable-risk_alert.wav` | `lab-fable-risk_alert` | 1600 ms, onset 0 ms, mono 48 kHz 16-bit | `36c9cbee3c170d7c84e609279591c263ca8055e4b1fbbcf68be11e0c2a28f077` | Test-only siren for 2 or more enemies missing together (`src/risk_test_cue.rs`) |

Source: `F:\kohbor-banner-lab\fable\risk_alert.wav` (identical in `fable-astra-high`, `fable-luna-max`
and `fable-sol-xhigh`). The origin of the lab effects is a rights question that stays with the owner.

`lab-fable-risk_alert` is deliberately NOT listed in `contracts/critical-media-authorized.json`: it is
not authorized for the real gank cue, and playing it as a test cue does not change readiness.
