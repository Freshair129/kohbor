#!/usr/bin/env python3
"""Generate the four C6 interface sounds (VOICE-006) as original synthesized audio.

Deterministic: pure sine tones, integer rounding, no randomness, so the same
inputs give byte-identical WAV files. Output format is the engine's accepted PCM
profile: RIFF/WAVE, PCM, mono, 48,000 Hz, 16-bit, one `fmt ` and one `data` chunk
(see crates/kohbor-audio/src/pcm.rs).

Usage: python tools/audio/gen_interface_sounds.py [output_dir]
(no argument: regenerate only interface-open.wav in the bundled folder; with a directory: all four tones)
"""
import math
import os
import sys
import wave

SAMPLE_RATE = 48_000
PEAK_DBFS = -18.0
ATTACK_MS = 8.0
RELEASE_MS = 20.0

# name -> list of (frequency_hz or None for silence, duration_ms)
SOUNDS = {
    "interface-open": [(660.0, 60), (880.0, 60)],
    "interface-got-it": [(523.25, 75), (783.99, 75)],
    "interface-no": [(587.33, 80), (392.00, 80)],
    "interface-blocked": [(262.0, 70), (None, 60), (262.0, 70)],
}

DEFAULT_OUT = os.path.join(
    os.path.dirname(os.path.abspath(__file__)),
    "..", "..", "apps", "desktop", "src-tauri", "resources", "interface-sfx",
)


def _note(freq, ms):
    n = round(SAMPLE_RATE * ms / 1000)
    if freq is None:
        return [0.0] * n
    att = round(SAMPLE_RATE * ATTACK_MS / 1000)
    rel = round(SAMPLE_RATE * RELEASE_MS / 1000)
    out = []
    for i in range(n):
        env = 1.0
        if i < att:
            env = 0.5 - 0.5 * math.cos(math.pi * i / att)
        if i >= n - rel:
            env = min(env, 0.5 - 0.5 * math.cos(math.pi * (n - 1 - i) / rel))
        out.append(env * math.sin(2.0 * math.pi * freq * i / SAMPLE_RATE))
    return out


def render(name):
    """Return the 16-bit sample list for one sound."""
    floats = []
    for freq, ms in SOUNDS[name]:
        floats.extend(_note(freq, ms))
    peak = max(abs(v) for v in floats)
    target = 32767 * 10 ** (PEAK_DBFS / 20.0)
    return [int(round(v / peak * target)) for v in floats]


def write_wav(path, samples):
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SAMPLE_RATE)
        w.writeframes(b"".join(int(s).to_bytes(2, "little", signed=True) for s in samples))


def generate(out_dir, names=None):
    os.makedirs(out_dir, exist_ok=True)
    paths = []
    for name in (names or SOUNDS):
        path = os.path.join(out_dir, name + ".wav")
        write_wav(path, render(name))
        paths.append(path)
    return paths


if __name__ == "__main__":
    # Default folder: only the OPEN tone is generated; the other three bundled cues are spoken
    # words made by cut_interface_voice.py and must not be overwritten by placeholder tones.
    # An explicit output directory gets all four tones (used by the tests).
    if len(sys.argv) > 1:
        paths = generate(sys.argv[1])
    else:
        paths = generate(DEFAULT_OUT, ["interface-open"])
    for p in paths:
        print(os.path.normpath(p))
