# Interface sounds (audio class C6, VOICE-006)

Four short voice-turn cues. `interface-open.wav` is an original synthesized tone (a short non-spoken sound,
because it plays while the microphone opens). The other three are single Thai words cut from the RWANG
synthetic announcer voice, chosen by the product owner on 2026-12-22 (DEC-VOICE-C6-BUILD-RELEASE-20261221).
Where each file came from (source clip id, source sha256, tool, parameters, output sha256, duration) is in
`PROVENANCE.json` beside them.

Format of all four: RIFF/WAVE PCM, mono, 48,000 Hz, 16-bit, one `fmt ` and one `data` chunk (the profile decoded
by `crates/kohbor-audio/src/pcm.rs`; the loader in `voice/earcons.rs` refuses a file over 2 s). Peak is -18 dBFS;
each file starts and ends at zero amplitude.

| File | Meaning | Content | Length | SHA-256 |
| --- | --- | --- | --- | --- |
| `interface-open.wav` | the microphone opens | generated rising two-note chirp (660 Hz, 880 Hz), not spoken | 120 ms | `a23a881ebf26efb2badf1a7d1bd5c3e9f4e4efcec0b8b8ad149b8d0f60141527` |
| `interface-got-it.wav` | the question was understood | "เรียบร้อยแล้ว", RWANG clip c020 | 861.7 ms | `6fe6b4a9f1e2f522c2c9a5b91774bbee1531a6ec640e3462b6c3ebffa4412cb4` |
| `interface-no.wav` | not understood or cancelled | "ไม่ได้ครับ", RWANG clip c035 | 636.7 ms | `ad324631d40a3279c9b1f8fe57f32405e1bb0d8bea89e2ed68b7fa06bc252ee1` |
| `interface-blocked.wav` | the turn cannot run now | "เดี๋ยวก่อน", RWANG clip c033 | 702.8 ms | `1a03bc4feb1b46fc7d9f39429c769323de584608ebf9356dc3a8585d33ca4ce3` |

Nobody has listened to these files yet (evidence class: source and synthetic checks only).

Rights: the owner reported on 2026-12-24 that the rights team answered and the three spoken files may be used
(DEC-VOICE-C6-CLIP-RIGHTS-20261224). This covers these three files only.

## Regenerate

The open tone (deterministic sine tones; without an argument the script writes only `interface-open.wav` here):

```powershell
python -I -B tools/audio/gen_interface_sounds.py
```

The three spoken cues. The RWANG corpus is outside git; pass its `corpus` folder with `--corpus` (the default is
`F:/kohbor-voice-stem/rwang-voice-20261206/corpus`). The tool checks each source clip's sha256 against the corpus
`manifest.json`, trims silence below -45 dBFS (5 ms lead-in, 30 ms tail), resamples 24,000 Hz to 48,000 Hz with a
Hann-windowed sinc, fades in 5 ms and out 20 ms (raised cosine), normalises the peak to -18 dBFS, and rewrites the
three files and `PROVENANCE.json`. A rerun gives byte-identical files.

```powershell
python -I -B tools/audio/cut_interface_voice.py --corpus F:/kohbor-voice-stem/rwang-voice-20261206/corpus
python -I -B -m unittest discover -s tools/audio -v
```

The tests check the generator, the cutter on a small synthetic corpus, and that these committed files match
`PROVENANCE.json` and the loader's profile. A Rust test in `voice/earcons.rs` loads this folder with
`InterfaceSounds::load` and asserts that all four cues load. Changing a file means updating the table above.

## Replace

Any WAV of the same name and the accepted PCM format above can replace a file. Keep `interface-open.wav` a
non-spoken sound of at most 250 ms (it plays while the microphone opens), the other three at or below 1 s, and
about -18 dBFS peak so they stay readable over game audio at low volume. A file that fails the loader only
silences that cue.
