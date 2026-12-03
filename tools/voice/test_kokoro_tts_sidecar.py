"""Tests for kokoro_tts_sidecar.py. SYNTHETIC text only (made-up game phrases), no person, no network, no audio played.

Run with the spike venv so fastthaig2p / kokoro-onnx are importable:
  <venv>/Scripts/python.exe -I -B -m unittest tools/voice/test_kokoro_tts_sidecar.py -v
Environment (tests that need weights SKIP, visibly, when it is not set; a skip is not a pass):
  KOHBOR_TTS_WEIGHTS_DIR  directory laid out like the spike's dl/ (fastthai/kokoro_thai.onnx, thai_som.npy, config.json;
                          kokoro_en/kokoro-v1.0.int8.onnx, voices-v1.0.bin)
"""
import json
import os
import subprocess
import sys
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "kokoro_tts_sidecar.py")
W = os.environ.get("KOHBOR_TTS_WEIGHTS_DIR")
TH = ["สวัสดีครับ วันนี้อากาศดี",
      "ศัตรูกำลังมาจากเลนกลาง ระวังด้วย"]
EN = ["Enemy mid lane is missing, watch your back.", "Roshan spawns in two minutes."]


def weight_args():
    if not W:
        return []
    f, k = os.path.join(W, "fastthai"), os.path.join(W, "kokoro_en")
    return ["--th-model", os.path.join(f, "kokoro_thai.onnx"), "--th-voice", os.path.join(f, "thai_som.npy"),
            "--th-config", os.path.join(f, "config.json"), "--en-model", os.path.join(k, "kokoro-v1.0.int8.onnx"),
            "--en-voices", os.path.join(k, "voices-v1.0.bin")]


def start(*args):
    return subprocess.Popen([sys.executable, "-I", "-B", SCRIPT, *args],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)


def ask(p, lang, text, raw=None):
    p.stdin.write(raw if raw is not None else ("KTTS1 %s %s\n" % (lang, text)).encode("utf-8"))
    p.stdin.flush()
    hdr = json.loads(p.stdout.readline())
    pcm = p.stdout.read(hdr["byte_length"]) if hdr.get("state") == "ready" else b""
    return hdr, pcm


def finish(p):
    p.stdin.close()
    p.wait(timeout=30)
    p.stdout.close()


class Protocol(unittest.TestCase):
    def test_missing_model_without_arguments_or_files(self):
        p = start()
        self.assertEqual(ask(p, "th", "x")[0], {"state": "missing_model"})
        self.assertEqual(ask(p, "en", "x")[0], {"state": "missing_model"})
        p2 = start("--th-model", os.path.join(HERE, "no-such.onnx"), "--th-voice", "n", "--th-config", "n")
        self.assertEqual(ask(p2, "th", "x")[0], {"state": "missing_model"})
        finish(p), finish(p2)

    def test_bad_requests_are_unavailable_and_the_loop_survives(self):
        p = start()
        for raw in (b"KTTS1 fr hello\n", b"KTTS2 en hello\n", b"KTTS1 en \n", b"KTTS1 en \xff\xfe\n", b"hello\n",
                    ("KTTS1 en %s\n" % ("a" * 2000)).encode()):
            self.assertEqual(ask(p, "en", "", raw=raw)[0], {"state": "unavailable"}, raw[:20])
        self.assertEqual(ask(p, "en", "hello")[0], {"state": "missing_model"})
        finish(p)


@unittest.skipUnless(W, "KOHBOR_TTS_WEIGHTS_DIR not set: real model tests skipped (not a pass)")
class RealModels(unittest.TestCase):
    def test_ready_th_en_and_report_timing(self):
        p = start(*weight_args())
        t0 = time.perf_counter()
        while True:  # preparing until both warm-ups are done
            h, _ = ask(p, "th", TH[0])
            h2, _ = ask(p, "en", EN[0])
            if h["state"] == "ready" and h2["state"] == "ready":
                break
            self.assertIn(h["state"], ("preparing", "ready"))
            self.assertIn(h2["state"], ("preparing", "ready"))
            self.assertLess(time.perf_counter() - t0, 120, "never became ready")
            time.sleep(0.5)
        print("\nprepare (load + warm-up) %.2f s" % (time.perf_counter() - t0), file=sys.stderr)
        for lang, texts in (("th", TH), ("en", EN)):
            for text in texts:
                t1 = time.perf_counter()
                hdr, pcm = ask(p, lang, text)
                dt = time.perf_counter() - t1  # request line to header + whole PCM: time to first audio (whole clause)
                self.assertEqual(hdr["state"], "ready")
                self.assertEqual(hdr["sample_rate"], 24000)
                self.assertEqual(len(pcm), hdr["byte_length"])
                self.assertTrue(0 < len(pcm) <= 720000 and len(pcm) % 2 == 0)
                audio_s = len(pcm) / 2 / hdr["sample_rate"]
                self.assertGreater(audio_s, 0.3)
                print("%s first-audio %.2f s audio %.2f s RTF %.2f" % (lang, dt, audio_s, dt / audio_s), file=sys.stderr)
        finish(p)


if __name__ == "__main__":
    unittest.main()
