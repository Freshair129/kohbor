# Interface sounds (audio class C6, VOICE-006)

Four short, non-verbal sounds for the voice turn. They are original audio synthesized by
`tools/audio/gen_interface_sounds.py` (pure sine tones, raised-cosine attack and release, no randomness).
Format: RIFF/WAVE PCM, mono, 48,000 Hz, 16-bit, one `fmt ` and one `data` chunk (the profile decoded by
`crates/kohbor-audio/src/pcm.rs`). Peak is -18 dBFS; each file starts at zero amplitude.

| File | Meaning | Shape | Length | SHA-256 |
| --- | --- | --- | --- | --- |
| `interface-open.wav` | the microphone opens | rising two-note chirp (660 Hz, 880 Hz) | 120 ms | `a23a881ebf26efb2badf1a7d1bd5c3e9f4e4efcec0b8b8ad149b8d0f60141527` |
| `interface-got-it.wav` | the question was understood | soft lower-then-higher two-note (523 Hz, 784 Hz) | 150 ms | `6062e714edfc7f8c588dabaeebe0c2c1b54ef87fb6359901c24292131e0f940e` |
| `interface-no.wav` | not understood or cancelled | falling two-note (587 Hz, 392 Hz) | 160 ms | `ee34cb51b7437c0973554144970088f2178dc513c2d1d5af3b10c18e3d56ac0d` |
| `interface-blocked.wav` | the turn cannot run now | two short low flat pulses (262 Hz) | 200 ms | `cca2d0c8e771ca639449f499483f39070817e5dfef8dbc817b5421fceecebd7d` |

## Regenerate

```powershell
python -I -B tools/audio/gen_interface_sounds.py
python -I -B -m unittest discover -s tools/audio -v
```

The generator is deterministic: the same script gives byte-identical files, and a test compares the
bundled files with a fresh run. Changing the generator means updating the hashes above.

## Replace

The files can be replaced by any WAV of the same name and the accepted PCM format above. Keep each
sound at or below 250 ms and quiet (about -18 dBFS peak) so it stays readable over game audio at low volume.
