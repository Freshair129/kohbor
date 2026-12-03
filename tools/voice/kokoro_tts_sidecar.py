#!/usr/bin/env python3
"""Reference local TTS sidecar for kohbor-voice (SidecarTts): Kokoro-Thai (AWS FastThaiG2P ONNX) and Kokoro-82M int8 ONNX.

Protocol version 1 over stdin/stdout (see crates/kohbor-voice/src/tts_sidecar.rs):
  host -> sidecar, per clause: one line "KTTS1 <th|en> <clause text>\\n" (UTF-8, text <= 1024 bytes).
  sidecar -> host, per clause: one JSON header line {"state": S, "sample_rate": R, "byte_length": N}; S is one of
      ready, preparing, missing_model, device_error, timeout, unavailable. Only "ready" carries the other two
      fields and is followed by exactly N bytes of raw little-endian mono int16 PCM (N even, <= 720000).
The loop serves clauses until stdin closes. Each language loads in a background thread at start (with one
warm-up synthesis, because the first ONNX call is slow), so a clause that arrives while it loads gets "preparing".
No download and no network call: every model file must already exist at the path given by argument; a language
whose files are absent (or not given) answers "missing_model". Nothing is logged: text and audio are never written
to stderr or a file (the text lives in Python strings and cannot be zeroed: known limit).
No weights are part of the repository; the licence and provenance of the Thai voice are not decided (NOTES.md).
"""
import argparse
import glob
import json
import os
import sys
import threading

MAX_TEXT_BYTES = 1024
MAX_PCM_BYTES = 24_000 * 2 * 15
RATE_MIN, RATE_MAX = 8_000, 48_000
WARMUP = {"th": "สวัสดี", "en": "Ready."}

os.environ["HF_HUB_OFFLINE"] = "1"  # never reach the network
os.environ["TRANSFORMERS_OFFLINE"] = "1"


class Lang:
    """One language engine, loaded in the background. `state` is preparing, ready, missing_model, device_error or unavailable."""

    def __init__(self, code, files, loader, threads):
        self.code, self.files, self.loader, self.threads = code, files, loader, threads
        self.state = "preparing"
        self.engine = None
        self._lock = threading.Lock()
        if not files or not all(f and os.path.isfile(f) for f in files):
            self.state = "missing_model"  # decided before any heavy import
            return
        threading.Thread(target=self._load, daemon=True).start()

    def _set(self, s):
        with self._lock:
            self.state = s

    def _load(self):
        try:
            self.engine = self.loader(self.files, self.threads)  # lazy imports inside
        except ImportError:
            self._set("unavailable")
            return
        except Exception:
            self._set("device_error")
            return
        try:
            self.synth(WARMUP[self.code])
            self._set("ready")
        except Exception:
            self._set("unavailable")

    def current(self):
        with self._lock:
            return self.state

    def synth(self, text):
        """Return (float32 numpy mono samples, sample rate)."""
        import numpy as np

        a, sr = self.engine(text)
        return np.asarray(a, dtype=np.float32).squeeze(), int(sr)


def load_th(files, threads):
    from fastthaig2p import TTS

    model, voice, config = files
    tts = TTS(model, voice, config_path=config, intra_op_threads=threads)
    return lambda text: (tts.generate(text), 24_000)


def load_en(files, threads):
    import onnxruntime as ort
    from kokoro_onnx import Kokoro

    model, voices, voice = files[0], files[1], "af_heart"
    so = ort.SessionOptions()
    so.intra_op_num_threads = threads
    sess = ort.InferenceSession(model, so, providers=["CPUExecutionProvider"])
    k = Kokoro.from_session(sess, voices)
    return lambda text: k.create(text, voice=voice, speed=1.0, lang="en-us")


def to_pcm(samples):
    import numpy as np

    return (np.clip(samples, -1.0, 1.0) * 32767.0).astype("<i2").tobytes()


def reply(out, obj, pcm=b""):
    out.write((json.dumps(obj, ensure_ascii=True) + "\n").encode("ascii") + pcm)
    out.flush()


def parse_request(line):
    """Return (language, text) or None when the line is not exactly protocol version 1."""
    if not line.endswith(b"\n"):
        return None
    try:
        s = line[:-1].decode("utf-8")
    except UnicodeDecodeError:
        return None
    f = s.split(" ", 2)
    if len(f) != 3 or f[0] != "KTTS1" or f[1] not in ("th", "en") or not f[2].strip():
        return None
    return f[1], f[2]


def serve(args):
    out = sys.stdout.buffer
    sys.stdout = sys.stderr  # stray prints from libraries must never corrupt the protocol
    src = sys.stdin.buffer
    langs = {
        "th": Lang("th", [args.th_model, args.th_voice, args.th_config] if args.th_model and args.th_voice and args.th_config else None, load_th, args.threads),
        "en": Lang("en", [args.en_model, args.en_voices] if args.en_model and args.en_voices else None, load_en, args.threads),
    }
    while True:
        line = src.readline(MAX_TEXT_BYTES + 64)
        if not line:
            return 0
        if not line.endswith(b"\n"):
            # Over-long line: discard the rest of it in bounded pieces, answer once, keep serving.
            while line and not line.endswith(b"\n"):
                line = src.readline(MAX_TEXT_BYTES + 64)
            reply(out, {"state": "unavailable"})
            if not line:
                return 0
            continue
        req = parse_request(line)
        if req is None or len(req[1].encode("utf-8")) > MAX_TEXT_BYTES:
            reply(out, {"state": "unavailable"})
            continue
        lang = langs[req[0]]
        state = lang.current()
        if state != "ready":
            reply(out, {"state": state})
            continue
        try:
            samples, rate = lang.synth(req[1])
            pcm = to_pcm(samples)
        except Exception:
            reply(out, {"state": "unavailable"})
            continue
        if not (RATE_MIN <= rate <= RATE_MAX) or not pcm or len(pcm) > MAX_PCM_BYTES:
            reply(out, {"state": "unavailable"})
            continue
        reply(out, {"state": "ready", "sample_rate": rate, "byte_length": len(pcm)}, pcm)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--th-model", help="kokoro_thai.onnx")
    p.add_argument("--th-voice", help="thai_som.npy voicepack")
    p.add_argument("--th-config", help="FastThaiG2P config.json")
    p.add_argument("--en-model", help="kokoro-v1.0.int8.onnx")
    p.add_argument("--en-voices", help="voices-v1.0.bin")
    p.add_argument("--threads", type=int, default=4, help="onnxruntime intra-op threads (CPU)")
    return serve(p.parse_args(argv))


if __name__ == "__main__":
    sys.exit(main())
