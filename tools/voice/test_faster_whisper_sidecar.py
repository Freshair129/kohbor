"""Tests for faster_whisper_sidecar.py. SYNTHETIC audio only (Windows OneCore TTS clips), no person, no network.

Run with the spike venv so faster-whisper is importable:
  <venv>/Scripts/python.exe -I -B -m unittest tools/voice/test_faster_whisper_sidecar.py -v
Environment (tests that need a model or a wav SKIP, visibly, when it is not set; a skip is not a pass):
  KOHBOR_STT_MODEL_DIR  CTranslate2 model dir (small)    KOHBOR_STT_WAV_DIR  dir with en1_16k.wav ...
"""
import json
import os
import subprocess
import sys
import time
import unittest
import wave

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "faster_whisper_sidecar.py")
MODEL = os.environ.get("KOHBOR_STT_MODEL_DIR")
WAVS = os.environ.get("KOHBOR_STT_WAV_DIR")


def start(model_path):
    return subprocess.Popen(
        [sys.executable, "-I", "-B", SCRIPT, "--model-path", model_path],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
    )


def ask(p, pcm, header=None):
    h = header or "KSTT1 16000 1 i16le %d\n" % len(pcm)
    p.stdin.write(h.encode() + pcm)
    p.stdin.flush()
    return json.loads(p.stdout.readline())


def wav_pcm(name):
    with wave.open(os.path.join(WAVS, name + "_16k.wav")) as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1 and w.getsampwidth() == 2
        return w.readframes(w.getnframes())


def finish(p):
    p.stdin.close()
    p.wait(timeout=30)
    p.stdout.close()


class Protocol(unittest.TestCase):
    def test_missing_model(self):
        p = start(os.path.join(HERE, "no-such-model-dir"))
        self.assertEqual(ask(p, b"\x01\x00" * 160), {"state": "missing_model"})
        self.assertEqual(ask(p, b"\x00\x00" * 16), {"state": "missing_model"})  # stays in sync
        finish(p)

    def test_empty_dir_is_missing_model(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            p = start(d)
            self.assertEqual(ask(p, b"\x00\x00" * 16), {"state": "missing_model"})
            finish(p)

    def test_bad_header_and_oversize_refused(self):
        for header in ["KSTT2 16000 1 i16le 4\n", "KSTT1 8000 1 i16le 4\n", "KSTT1 16000 2 i16le 4\n",
                       "KSTT1 16000 1 i16le 480002\n", "KSTT1 16000 1 i16le 3\n", "garbage\n"]:
            p = start(os.path.join(HERE, "no-such-model-dir"))
            self.assertEqual(ask(p, b"", header), {"state": "unavailable"}, header)
            self.assertEqual(p.wait(timeout=30), 2)
            p.stdin.close()
            p.stdout.close()

    def test_max_size_accepted(self):
        p = start(os.path.join(HERE, "no-such-model-dir"))
        self.assertEqual(ask(p, bytes(480000)), {"state": "missing_model"})
        finish(p)


@unittest.skipUnless(MODEL and WAVS, "KOHBOR_STT_MODEL_DIR / KOHBOR_STT_WAV_DIR not set: GPU test SKIPPED")
class RealModel(unittest.TestCase):
    def test_preparing_then_ready_and_two_turns(self):
        p = start(MODEL)
        pcm = wav_pcm("en1")
        first = ask(p, pcm)  # sent immediately: model is still loading
        self.assertIn(first["state"], ("preparing", "ready"))
        deadline = time.time() + 120
        r = first
        while r["state"] == "preparing" and time.time() < deadline:
            time.sleep(0.5)
            r = ask(p, pcm)
        self.assertEqual(r["state"], "ready", r)
        self.assertTrue(r["text"].strip())
        again = ask(p, wav_pcm("en2"))
        self.assertEqual(again["state"], "ready")
        self.assertTrue(again["text"].strip())
        finish(p)
        self.last = (first["state"], r["text"], again["text"])
        print("\n[synthetic result] first=%s en1=%r en2=%r" % self.last)


if __name__ == "__main__":
    unittest.main()
