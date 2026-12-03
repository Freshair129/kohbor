#!/usr/bin/env python3
"""Reference local STT sidecar for kohbor-voice (SidecarStt), faster-whisper on CUDA.

Protocol version 1 over stdin/stdout (see crates/kohbor-voice/src/sidecar.rs):
  host -> sidecar, per turn: header line "KSTT1 16000 1 i16le <bytes>\\n" then exactly <bytes> of raw
                             little-endian mono 16 kHz int16 PCM, <bytes> <= 480000.
  sidecar -> host, per turn: exactly one JSON line {"state": S, "text": T}; S is one of
                             ready (text present), preparing, missing_model, device_error, timeout, unavailable.
The loop serves requests until stdin closes. The model loads in a background thread, so a request that
arrives while it loads gets "preparing". No download and no network call: the weights must already be
a local directory given by --model-path (HF_HUB_OFFLINE is forced); absent weights give "missing_model".
Nothing is logged: text and audio are never written to stderr or a file; the PCM buffer is zeroed
after every request (the decoded text lives in Python strings and cannot be zeroed: known limit).
Model choices from the 2026-12-04 trial: small (default) and large-v3-turbo, both int8_float16.
"""
import argparse
import glob
import json
import os
import sys
import threading

MAX_BYTES = 480_000
RATE = 16_000

os.environ["HF_HUB_OFFLINE"] = "1"  # never reach the network
os.environ["TRANSFORMERS_OFFLINE"] = "1"


def _add_cuda_dll_dirs():
    """pip-installed NVIDIA wheels keep their DLLs under site-packages/nvidia/*/bin (Windows)."""
    if not hasattr(os, "add_dll_directory"):
        return
    for root in {os.path.join(sys.prefix, "Lib", "site-packages", "nvidia")}:
        for d in glob.glob(os.path.join(root, "*", "bin")):
            os.add_dll_directory(d)
            os.environ["PATH"] = d + os.pathsep + os.environ.get("PATH", "")


class Engine:
    """Background model loader. `state` is one of preparing, ready, missing_model, device_error, unavailable."""

    def __init__(self, args):
        self.args = args
        self.state = "preparing"
        self.model = None
        self._lock = threading.Lock()
        path = args.model_path
        if not (os.path.isdir(path) and os.path.isfile(os.path.join(path, "model.bin"))):
            self.state = "missing_model"  # decided before any heavy import
            return
        threading.Thread(target=self._load, daemon=True).start()

    def _set(self, s):
        with self._lock:
            self.state = s

    def _load(self):
        try:
            _add_cuda_dll_dirs()
            from faster_whisper import WhisperModel  # lazy: the protocol works without it installed
        except Exception:
            self._set("unavailable")
            return
        try:
            self.model = WhisperModel(
                self.args.model_path,
                device=self.args.device,
                compute_type=self.args.compute_type,
                local_files_only=True,
            )
            self._set("ready")
        except Exception:
            self._set("device_error")

    def current(self):
        with self._lock:
            return self.state

    def transcribe(self, pcm):
        import numpy as np

        samples = np.frombuffer(pcm, dtype="<i2")
        audio = samples.astype(np.float32) / 32768.0
        try:
            segs, _info = self.model.transcribe(
                audio,
                language=self.args.language,
                beam_size=self.args.beam_size,
                vad_filter=False,
                condition_on_previous_text=False,
            )
            return "".join(s.text for s in segs).strip()
        finally:
            audio[:] = 0.0


def reply(out, obj):
    out.write((json.dumps(obj, ensure_ascii=True) + "\n").encode("ascii"))
    out.flush()


def parse_header(line):
    """Return the byte count, or None when the header is not exactly protocol version 1."""
    f = line.decode("ascii", "replace").rstrip("\r\n").split(" ")
    if len(f) != 5 or f[0] != "KSTT1" or f[1] != str(RATE) or f[2] != "1" or f[3] != "i16le":
        return None
    if not f[4].isdigit() or len(f[4]) > 7:
        return None
    n = int(f[4])
    return n if n <= MAX_BYTES and n % 2 == 0 else None


def serve(args):
    out = sys.stdout.buffer
    sys.stdout = sys.stderr  # stray prints from libraries must never corrupt the protocol
    src = sys.stdin.buffer
    engine = Engine(args)
    while True:
        line = src.readline(256)
        if not line:
            return 0
        n = parse_header(line)
        if n is None:
            reply(out, {"state": "unavailable"})  # cannot resynchronise: stop, the host respawns
            return 2
        pcm = bytearray(n)
        view = memoryview(pcm)
        got = 0
        while got < n:
            k = src.readinto(view[got:])
            if not k:
                return 0
            got += k
        try:
            state = engine.current()
            if state != "ready":
                reply(out, {"state": state})
                continue
            try:
                text = engine.transcribe(pcm)
            except Exception:
                reply(out, {"state": "unavailable"})
                continue
            reply(out, {"state": "ready", "text": text})
        finally:
            view.release()
            pcm[:] = bytes(len(pcm))  # zero the audio


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--model-path", required=True, help="local directory holding a CTranslate2 model (model.bin); the folder identifies the size: small or large-v3-turbo")
    p.add_argument("--compute-type", default="int8_float16")
    p.add_argument("--device", default="cuda")
    p.add_argument("--language", default=None, help="force a language code; default is auto-detect")
    p.add_argument("--beam-size", type=int, default=5)
    return serve(p.parse_args(argv))


if __name__ == "__main__":
    sys.exit(main())
