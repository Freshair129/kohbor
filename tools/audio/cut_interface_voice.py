#!/usr/bin/env python3
"""Cut the three spoken C6 interface cues (VOICE-006) from the RWANG synthetic Thai voice corpus.

Cues made here (the OPEN cue stays the generated tone of gen_interface_sounds.py):

    got-it  <- corpus clip c020 (text: เรียบร้อยแล้ว)
    no      <- corpus clip c035 (text: ไม่ได้ครับ)
    blocked <- corpus clip c033 (text: เดี๋ยวก่อน)

Steps per clip (all deterministic; stdlib only, no randomness):
  1. verify the source file sha256 against corpus manifest.json, and the manifest text against the table below;
  2. trim leading and trailing silence at -45 dBFS, keeping a 5 ms lead-in and a 30 ms tail;
  3. resample to 48,000 Hz with a Hann-windowed sinc (16 source samples each side) when the source rate differs
     (the corpus is 24,000 Hz, so this is a 2x upsample);
  4. raised-cosine fade-in over the first 5 ms and fade-out over the last 20 ms (no clicks);
  5. normalise the peak to -18 dBFS (the level of the generated tones);
  6. write RIFF/WAVE PCM mono 48,000 Hz 16-bit (the profile of crates/kohbor-audio/src/pcm.rs) and
     PROVENANCE.json (source clip id, text, source sha256, tool, parameters, output sha256, duration).

Usage: python tools/audio/cut_interface_voice.py [--corpus DIR] [--out DIR]
"""
import argparse
import hashlib
import json
import math
import os
import struct
import sys
import wave

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen_interface_sounds as gen  # noqa: E402

OUT_RATE = gen.SAMPLE_RATE  # 48,000 Hz, the engine's accepted rate
PEAK_DBFS = gen.PEAK_DBFS  # -18.0
SILENCE_DBFS = -45.0
LEAD_IN_MS = 5.0
TAIL_MS = 30.0
FADE_IN_MS = 5.0
FADE_OUT_MS = 20.0
SINC_HALF_WIDTH = 16  # source samples each side of the interpolation point
MAX_CUE_MS = 1000  # spoken cues stay at or below 1 s (the loader itself refuses over 2 s)

DEFAULT_CORPUS = "F:/kohbor-voice-stem/rwang-voice-20261206/corpus"
DEFAULT_OUT = gen.DEFAULT_OUT

# cue name -> (corpus clip id, expected manifest text)
CUES = {
    "interface-got-it": ("c020", "เรียบร้อยแล้ว"),
    "interface-no": ("c035", "ไม่ได้ครับ"),
    "interface-blocked": ("c033", "เดี๋ยวก่อน"),
}
CUE_NAME = {
    "interface-open": "open",
    "interface-got-it": "got-it",
    "interface-no": "no",
    "interface-blocked": "blocked",
}
TOOL = "tools/audio/cut_interface_voice.py"


class CutError(Exception):
    """A source clip cannot be used (hash, text, format or length)."""


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    with open(path, "rb") as f:
        return sha256_bytes(f.read())


def read_source(path):
    with wave.open(path, "rb") as w:
        if (w.getnchannels(), w.getsampwidth(), w.getcomptype()) != (1, 2, "NONE"):
            raise CutError("source is not mono 16-bit PCM: " + os.path.basename(path))
        rate = w.getframerate()
        raw = w.readframes(w.getnframes())
    return rate, list(struct.unpack("<%dh" % (len(raw) // 2), raw))


def trim(samples, rate):
    """Drop silence below SILENCE_DBFS at both ends, keep the lead-in and the tail."""
    thr = 32768 * 10 ** (SILENCE_DBFS / 20.0)
    loud = [i for i, s in enumerate(samples) if abs(s) > thr]
    if not loud:
        raise CutError("source is silent")
    start = max(0, loud[0] - round(rate * LEAD_IN_MS / 1000))
    end = min(len(samples), loud[-1] + 1 + round(rate * TAIL_MS / 1000))
    return samples[start:end]


def _sinc(x):
    if x == 0.0:
        return 1.0
    px = math.pi * x
    return math.sin(px) / px


def resample(samples, rate_in, rate_out):
    """Hann-windowed sinc resampling; identity when the rates are equal."""
    if rate_in == rate_out:
        return [float(s) for s in samples]
    ratio = rate_out / rate_in
    cut = min(1.0, ratio)  # low-pass at the lower Nyquist
    half = SINC_HALF_WIDTH / cut
    n = len(samples)
    out = []
    for j in range(round(n * ratio)):
        t = j * rate_in / rate_out
        acc = 0.0
        for k in range(max(0, math.ceil(t - half)), min(n - 1, math.floor(t + half)) + 1):
            d = t - k
            acc += samples[k] * cut * _sinc(cut * d) * (0.5 + 0.5 * math.cos(math.pi * d / half))
        out.append(acc)
    return out


def fade(values, rate):
    n_in = round(rate * FADE_IN_MS / 1000)
    n_out = round(rate * FADE_OUT_MS / 1000)
    out = list(values)
    for i in range(min(n_in, len(out))):
        out[i] *= 0.5 - 0.5 * math.cos(math.pi * i / n_in)
    for i in range(min(n_out, len(out))):
        # last sample (i = 0) gets gain 0
        out[len(out) - 1 - i] *= 0.5 - 0.5 * math.cos(math.pi * i / n_out)
    return out


def normalise(values):
    peak = max(abs(v) for v in values)
    if peak == 0:
        raise CutError("source is silent")
    target = 32767 * 10 ** (PEAK_DBFS / 20.0)
    return [int(round(v / peak * target)) for v in values]


def cut_samples(samples, rate):
    """Trimmed, resampled, faded, normalised 48 kHz 16-bit samples of one source clip."""
    out = normalise(fade(resample(trim(samples, rate), rate, OUT_RATE), OUT_RATE))
    if len(out) * 1000 / OUT_RATE > MAX_CUE_MS:
        raise CutError("cut is longer than %d ms" % MAX_CUE_MS)
    return out


def load_manifest(corpus):
    path = os.path.join(corpus, "manifest.json")
    with open(path, "rb") as f:
        raw = f.read()
    clips = {c["id"]: c for c in json.loads(raw.decode("utf-8"))["clips"]}
    return clips, sha256_bytes(raw)


def cut_all(corpus, out_dir):
    """Write the three spoken cues and PROVENANCE.json into out_dir. Returns the provenance dict."""
    open_path = os.path.join(out_dir, "interface-open.wav")
    if not os.path.isfile(open_path):
        raise CutError("interface-open.wav is missing; run tools/audio/gen_interface_sounds.py first")
    clips, manifest_sha = load_manifest(corpus)
    entries = []
    open_samples = _wav_len(open_path)
    entries.append({
        "file": "interface-open.wav",
        "cue": "open",
        "kind": "generated tone (not spoken)",
        "tool": "tools/audio/gen_interface_sounds.py",
        "parameters": {
            "notes_hz_ms": [[f, ms] for f, ms in gen.SOUNDS["interface-open"]],
            "peak_dbfs": PEAK_DBFS,
            "attack_ms": gen.ATTACK_MS,
            "release_ms": gen.RELEASE_MS,
        },
        "output_sha256": sha256_file(open_path),
        "output_samples": open_samples,
        "output_duration_ms": round(open_samples * 1000 / OUT_RATE, 1),
    })
    os.makedirs(out_dir, exist_ok=True)
    for name, (clip_id, text) in CUES.items():
        clip = clips.get(clip_id)
        if clip is None:
            raise CutError("clip %s is not in the manifest" % clip_id)
        if clip["text"] != text:
            raise CutError("clip %s text differs from the expected word" % clip_id)
        src_path = os.path.join(corpus, clip["file"])
        if sha256_file(src_path) != clip["sha256"]:
            raise CutError("clip %s sha256 does not match manifest.json" % clip_id)
        rate, samples = read_source(src_path)
        out = cut_samples(samples, rate)
        path = os.path.join(out_dir, name + ".wav")
        gen.write_wav(path, out)
        entries.append({
            "file": name + ".wav",
            "cue": CUE_NAME[name],
            "kind": "spoken word cut from the RWANG synthetic Thai voice",
            "source_clip_id": clip_id,
            "source_text": text,
            "source_sha256": clip["sha256"],
            "source_sample_rate": rate,
            "source_duration_seconds": clip["duration_seconds"],
            "tool": TOOL,
            "parameters": {
                "silence_threshold_dbfs": SILENCE_DBFS,
                "lead_in_ms": LEAD_IN_MS,
                "tail_ms": TAIL_MS,
                "fade_in_ms": FADE_IN_MS,
                "fade_out_ms": FADE_OUT_MS,
                "fade_shape": "raised cosine",
                "resample": "Hann-windowed sinc, %d source samples each side, cutoff at the lower Nyquist"
                % SINC_HALF_WIDTH,
                "output_sample_rate": OUT_RATE,
                "peak_dbfs": PEAK_DBFS,
            },
            "output_sha256": sha256_file(path),
            "output_samples": len(out),
            "output_duration_ms": round(len(out) * 1000 / OUT_RATE, 1),
        })
    prov = {
        "format": "RIFF/WAVE PCM, mono, 48000 Hz, 16-bit",
        "corpus_voice_id": "rwang",
        "corpus_manifest_sha256": manifest_sha,
        "files": entries,
    }
    with open(os.path.join(out_dir, "PROVENANCE.json"), "wb") as f:
        f.write((json.dumps(prov, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))
    return prov


def _wav_len(path):
    with wave.open(path, "rb") as w:
        return w.getnframes()


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--corpus", default=DEFAULT_CORPUS)
    ap.add_argument("--out", default=DEFAULT_OUT)
    args = ap.parse_args(argv)
    try:
        prov = cut_all(args.corpus, args.out)
    except (CutError, OSError, KeyError, ValueError) as e:
        print("error: %s" % e, file=sys.stderr)
        return 1
    for e in prov["files"]:
        print("%-22s %7.1f ms  %s" % (e["file"], e["output_duration_ms"], e["output_sha256"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
