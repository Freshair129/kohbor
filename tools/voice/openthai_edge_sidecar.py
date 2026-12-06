#!/usr/bin/env python3
"""Local STT sidecar for kohbor-voice (SidecarStt): OpenThai2.1 ASR Edge (33M) on ONNX Runtime, CPU only.

Built on OpenThai2.1 ASR Edge by iApp Technology, released under the OpenThai Community License 1.0.
This file CHANGES (re-packages) the model's runner: the feature extraction (NeMo-style log-mel) and the greedy
TDT/CTC decoding in `Frontend` and `EdgeModel` are adapted from `onnx/edge_onnx.py` that ships with the model
(Copyright 2026 iApp Technology Co., Ltd.; NOTICE: https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205),
reduced to in-memory PCM, no soundfile/librosa, no file or CLI paths. The model weights are NOT in this
repository: the user or the installer step fetches them (demo/voice/setup-demo.ps1), together with the model's
LICENSE and NOTICE, which must stay next to the weights and be passed on with any redistribution
(docs/governance/THIRD-PARTY-DATA.md, third-party notice for OpenThai Edge).

Protocol version 1 over stdin/stdout, identical to tools/voice/faster_whisper_sidecar.py (see
crates/kohbor-voice/src/sidecar.rs):
  host -> sidecar, per turn: header line "KSTT1 16000 1 i16le <bytes>\\n" then exactly <bytes> of raw
                             little-endian mono 16 kHz int16 PCM, <bytes> <= 480000 and even.
  sidecar -> host, per turn: exactly one JSON line {"state": S, "text": T}; S is one of
                             ready (text present), preparing, missing_model, device_error, timeout, unavailable.
The loop serves requests until stdin closes. The model loads in a background thread; the state turns `ready`
only after the sessions are built AND a warm-up decode of one second of synthetic noise succeeded, so a
request that arrives earlier gets "preparing". No network and no download: the model folder is --model-path;
absent files give "missing_model". Nothing is logged: text and audio are never written to stderr or a file;
the PCM buffer and the float copy are zeroed after every request (decoded text lives in Python strings and
cannot be zeroed: known limit). The model is NOT streaming: the whole utterance is decoded after the host sent it.
Audio under 0.1 s is answered ready with empty text without decoding.
"""
import argparse
import json
import os
import sys
import threading

MAX_BYTES = 480_000
RATE = 16_000
MIN_SAMPLES = RATE // 10  # under 0.1 s: nothing to decode
WARMUP_SAMPLES = RATE  # one second
REQUIRED = {
    "tdt": ("encoder.onnx", "decoder_joint.onnx", "frontend.npz", "meta.json", "tokenizer.model"),
    "ctc": ("ctc.onnx", "frontend.npz", "meta.json", "tokenizer.model"),
}


class Frontend:
    """NeMo log-mel features (pre-emphasis, centred STFT with a Hann window, power, mel, log, per-feature
    normalisation). Adapted from the model's edge_onnx.py."""

    def __init__(self, d, meta):
        import numpy as np

        z = np.load(os.path.join(d, "frontend.npz"))
        self.fb = z["fb"].astype(np.float32)  # [n_mels, n_fft/2 + 1]
        self.n_fft, self.hop, self.win = meta["n_fft"], meta["hop"], meta["win"]
        w = np.zeros(self.n_fft, dtype=np.float32)
        lp = (self.n_fft - self.win) // 2
        w[lp:lp + self.win] = z["window"]
        self.window = w
        self.preemph, self.guard, self.power = meta["preemph"], meta["log_guard"], meta["mag_power"]

    def __call__(self, x):
        import numpy as np

        x = np.asarray(x, dtype=np.float32)
        n_frames = len(x) // self.hop + 1
        if self.preemph:
            x = np.concatenate([x[:1], x[1:] - self.preemph * x[:-1]])
        p = self.n_fft // 2
        x = np.pad(x, (p, p), mode="reflect")
        frames = np.lib.stride_tricks.sliding_window_view(x, self.n_fft)[::self.hop]
        spec = np.fft.rfft(frames * self.window, axis=1)
        mag = spec.real.astype(np.float32) ** 2 + spec.imag.astype(np.float32) ** 2
        if self.power != 2.0:
            mag = np.sqrt(mag) ** self.power
        mel = np.log(mag @ self.fb.T + self.guard)[:n_frames]
        mean = mel.mean(0, keepdims=True)
        std = np.sqrt(((mel - mean) ** 2).sum(0, keepdims=True) / max(len(mel) - 1, 1)) + 1e-5
        return ((mel - mean) / std).T[None].astype(np.float32)  # [1, n_mels, frames]


class EdgeModel:
    """ONNX Runtime sessions plus greedy decoding (TDT: NeMo GreedyTDTInfer step by step; CTC: arg-max, collapse)."""

    def __init__(self, d, head="tdt", threads=4):
        import numpy as np
        import onnxruntime as ort
        import sentencepiece as spm

        self.np = np
        self.meta = json.load(open(os.path.join(d, "meta.json"), encoding="utf-8"))
        self.fe = Frontend(d, self.meta)
        self.sp = spm.SentencePieceProcessor(model_file=os.path.join(d, "tokenizer.model"))
        so = ort.SessionOptions()
        so.intra_op_num_threads = threads
        so.inter_op_num_threads = 1
        so.log_severity_level = 3  # errors only; ORT never sees text, but keep stderr quiet
        so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        so.add_session_config_entry("session.intra_op.allow_spinning", "0")
        cpu = ["CPUExecutionProvider"]
        self.head = head
        if head == "ctc":
            self.ctc = ort.InferenceSession(os.path.join(d, "ctc.onnx"), sess_options=so, providers=cpu)
        else:
            self.enc = ort.InferenceSession(os.path.join(d, "encoder.onnx"), sess_options=so, providers=cpu)
            so1 = ort.SessionOptions()
            so1.intra_op_num_threads = 1
            so1.inter_op_num_threads = 1
            so1.log_severity_level = 3
            so1.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
            self.dec = ort.InferenceSession(os.path.join(d, "decoder_joint.onnx"), sess_options=so1, providers=cpu)
        self.blank = self.meta["blank_id"]
        self.durations = self.meta["durations"]
        self.max_symbols = self.meta["max_symbols"]

    def transcribe(self, audio):
        np = self.np
        feats = self.fe(audio)
        length = np.array([feats.shape[2]], dtype=np.int64)
        if self.head == "ctc":
            ids = self.ctc.run(None, {"audio_signal": feats, "length": length})[0][0].argmax(-1)
            keep = ids[np.concatenate([[True], ids[1:] != ids[:-1]])]
            return self.sp.decode([int(i) for i in keep if i != self.blank])
        enc, enc_len = self.enc.run(None, {"audio_signal": feats, "length": length})  # [1, D, T]
        T = int(enc_len[0])
        H = self.meta["pred_hidden"]
        nd = len(self.durations)
        h = np.zeros((self.meta["pred_layers"], 1, H), dtype=np.float32)
        c = np.zeros_like(h)
        tok = np.array([[self.blank]], dtype=np.int32)
        one = np.array([1], dtype=np.int32)
        out, t = [], 0
        while t < T:
            f = enc[:, :, t:t + 1]
            added = 0
            while added < self.max_symbols:
                logits, _, h2, c2 = self.dec.run(None, {"encoder_outputs": f, "targets": tok, "target_length": one,
                                                        "input_states_1": h, "input_states_2": c})
                v = logits[0, 0, 0]
                k = int(v[:-nd].argmax())
                skip = self.durations[int(v[-nd:].argmax())]
                if k != self.blank:
                    out.append(k)
                    h, c = h2, c2
                    tok = np.array([[k]], dtype=np.int32)
                elif skip == 0:
                    added = self.max_symbols  # a blank that stays on the frame: move on
                    break
                added += 1
                t += skip
                if skip != 0:
                    break
            if added == self.max_symbols:
                t += 1
        return self.sp.decode(out)


def load_model(model_path, head, threads):
    return EdgeModel(model_path, head=head, threads=threads)


class Engine:
    """Background model loader. `state` is one of preparing, ready, missing_model, device_error, unavailable.
    `loader(model_path, head, threads)` is the test seam; it returns an object with transcribe(float32 audio)."""

    def __init__(self, model_path, head="tdt", threads=4, loader=None, start=True):
        self.model_path, self.head, self.threads = model_path, head, threads
        self.loader = loader or load_model
        self.model = None
        self._lock = threading.Lock()
        self.state = "preparing"
        if not all(os.path.isfile(os.path.join(model_path, n)) for n in REQUIRED[head]):
            self.state = "missing_model"  # decided before any heavy import
            return
        if start:
            self.start()

    def start(self):
        if self.current() == "preparing":
            threading.Thread(target=self._load, daemon=True).start()

    def _set(self, s):
        with self._lock:
            self.state = s

    def _load(self):
        try:
            model = self.loader(self.model_path, self.head, self.threads)
        except ImportError:
            self._set("unavailable")
            return
        except Exception:
            self._set("device_error")
            return
        try:
            import numpy as np

            rng = np.random.default_rng(1)
            warm = (rng.standard_normal(WARMUP_SAMPLES) * 0.01).astype(np.float32)
            model.transcribe(warm)  # must not raise; the text (probably empty) is irrelevant
        except ImportError:
            self._set("unavailable")
            return
        except Exception:
            self._set("device_error")
            return
        self.model = model
        self._set("ready")  # only after the warm-up decode succeeded

    def current(self):
        with self._lock:
            return self.state

    def transcribe(self, pcm):
        import numpy as np

        if len(pcm) // 2 < MIN_SAMPLES:
            return ""
        audio = np.frombuffer(pcm, dtype="<i2").astype(np.float32) / 32768.0
        try:
            return self.model.transcribe(audio).strip()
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


def serve_streams(src, out, engine):
    """Serve KSTT1 turns from `src` to `out` until `src` closes. Returns the exit code (0 clean, 2 protocol error)."""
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
        try:
            while got < n:
                k = src.readinto(view[got:])
                if not k:
                    return 0
                got += k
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
    p.add_argument("--model-path", required=True, help="local folder with the OpenThai Edge onnx files (encoder.onnx, decoder_joint.onnx, frontend.npz, meta.json, tokenizer.model; ctc.onnx for --head ctc)")
    p.add_argument("--head", choices=["tdt", "ctc"], default="tdt", help="tdt: more accurate (FLEURS CER 10.4%%), ctc: faster (10.9%%)")
    p.add_argument("--threads", type=int, default=4)
    a = p.parse_args(argv)
    out = sys.stdout.buffer
    sys.stdout = sys.stderr  # stray prints from libraries must never corrupt the protocol
    return serve_streams(sys.stdin.buffer, out, Engine(a.model_path, head=a.head, threads=a.threads))


if __name__ == "__main__":
    sys.exit(main())
