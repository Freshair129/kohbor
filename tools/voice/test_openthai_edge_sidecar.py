"""Tests for openthai_edge_sidecar.py (OpenThai2.1 ASR Edge STT sidecar, protocol KSTT1).

Protocol and validation tests need no model and no numpy: they use a fake engine through the `serve_streams` seam
or run the script as a subprocess with a missing model folder. One test is model-backed and SKIPS (visibly; a skip
is not a pass) when the model folder or onnxruntime is absent. SYNTHETIC audio only, no person, no microphone.

  python -I -B -m unittest discover -s tools/voice -p "test_openthai_edge_sidecar.py" -v
Environment for the model-backed test (defaults shown):
  KOHBOR_OPENTHAI_EDGE_DIR  F:\\kohbor-demo\\models\\stt\\openthai-edge     KOHBOR_STT_WAV  F:\\kohbor-demo\\smoke\\synthetic-q1.wav
Run that one with the demo venv (numpy + onnxruntime + sentencepiece).
"""
import importlib.util
import io
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
import wave

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import openthai_edge_sidecar as sc  # noqa: E402

SCRIPT = os.path.join(HERE, "openthai_edge_sidecar.py")
MODEL_DIR = os.environ.get("KOHBOR_OPENTHAI_EDGE_DIR", r"F:\kohbor-demo\models\stt\openthai-edge")
WAV = os.environ.get("KOHBOR_STT_WAV", r"F:\kohbor-demo\smoke\synthetic-q1.wav")
WAV_TEXT = "ตอนนี้ฉันมีทองเท่าไหร่"  # the text the synthetic TTS was asked to speak
HAVE_NUMPY = importlib.util.find_spec("numpy") is not None
HAVE_MODEL_STACK = all(importlib.util.find_spec(m) for m in ("numpy", "onnxruntime", "sentencepiece"))
HAVE_MODEL = os.path.isfile(os.path.join(MODEL_DIR, "encoder.onnx")) and os.path.isfile(WAV)


class FakeEngine:
    def __init__(self, state="ready", text="สวัสดี", boom=False):
        self.state, self.text, self.boom = state, text, boom
        self.seen = []

    def current(self):
        return self.state

    def transcribe(self, pcm):
        self.seen.append(pcm)
        if self.boom:
            raise RuntimeError("decode failed")
        return self.text


def norm(s):
    return "".join(c for c in s if c.isalnum())


def edit_distance(a, b):
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]


def header(n):
    return b"KSTT1 16000 1 i16le %d\n" % n


def run_streams(data, engine):
    out = io.BytesIO()
    code = sc.serve_streams(io.BytesIO(data), out, engine)
    lines = [json.loads(x) for x in out.getvalue().splitlines()]
    return code, lines, out.getvalue()


def start(model_path, *extra):
    return subprocess.Popen([sys.executable, "-I", "-B", SCRIPT, "--model-path", model_path, *extra],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def ask(p, pcm, head=None):
    p.stdin.write((head or header(len(pcm))) + pcm)
    p.stdin.flush()
    return json.loads(p.stdout.readline())


def finish(p):
    p.stdin.close()
    p.wait(timeout=30)
    err = p.stderr.read()
    p.stdout.close()
    p.stderr.close()
    return err


class Header(unittest.TestCase):
    def test_limits_match_the_host(self):
        self.assertEqual(sc.MAX_BYTES, 480000)
        self.assertEqual(sc.RATE, 16000)

    def test_good_and_bad_headers(self):
        self.assertEqual(sc.parse_header(b"KSTT1 16000 1 i16le 0\n"), 0)
        self.assertEqual(sc.parse_header(b"KSTT1 16000 1 i16le 480000\n"), 480000)
        for bad in (b"KSTT2 16000 1 i16le 4\n", b"KSTT1 8000 1 i16le 4\n", b"KSTT1 16000 2 i16le 4\n",
                    b"KSTT1 16000 1 f32le 4\n", b"KSTT1 16000 1 i16le 480002\n", b"KSTT1 16000 1 i16le 3\n",
                    b"KSTT1 16000 1 i16le -2\n", b"KSTT1 16000 1 i16le 99999999\n", b"KSTT1 16000 1 i16le\n", b"garbage\n"):
            self.assertIsNone(sc.parse_header(bad), bad)


class Protocol(unittest.TestCase):
    def test_ready_reply_is_one_ascii_json_line(self):
        code, lines, raw = run_streams(header(4) + b"\x01\x00\x02\x00", FakeEngine(text="ตอนนี้ 1234"))
        self.assertEqual(code, 0)
        self.assertEqual(lines, [{"state": "ready", "text": "ตอนนี้ 1234"}])
        raw.decode("ascii")  # Thai goes out as \\u escapes: the line is pure ASCII
        self.assertTrue(raw.endswith(b"\n") and raw.count(b"\n") == 1)

    def test_every_other_state_is_passed_without_decoding(self):
        for state in ("preparing", "missing_model", "device_error", "timeout", "unavailable"):
            eng = FakeEngine(state=state)
            code, lines, _ = run_streams(header(4) + b"\x00\x00\x00\x00", eng)
            self.assertEqual((code, lines), (0, [{"state": state}]), state)
            self.assertEqual(eng.seen, [], state)

    def test_two_turns_stay_in_sync_and_eof_exits_cleanly(self):
        eng = FakeEngine()
        code, lines, _ = run_streams(header(2) + b"\x01\x00" + header(0) + header(6) + bytes(6), eng)
        self.assertEqual(code, 0)
        self.assertEqual(len(lines), 3)
        self.assertEqual([len(x) for x in eng.seen], [2, 0, 6])

    def test_bad_header_replies_unavailable_and_stops(self):
        for bad in (b"KSTT2 16000 1 i16le 4\n", b"KSTT1 16000 1 i16le 480002\n", b"KSTT1 16000 1 i16le 3\n", b"garbage\n"):
            eng = FakeEngine()
            code, lines, _ = run_streams(bad + b"\x00\x00\x00\x00", eng)
            self.assertEqual((code, lines), (2, [{"state": "unavailable"}]), bad)
            self.assertEqual(eng.seen, [])

    def test_max_size_accepted(self):
        eng = FakeEngine()
        code, lines, _ = run_streams(header(480000) + bytes(480000), eng)
        self.assertEqual((code, len(lines), len(eng.seen[0])), (0, 1, 480000))

    def test_eof_inside_payload_is_a_clean_exit_with_no_reply(self):
        eng = FakeEngine()
        code, lines, _ = run_streams(header(100) + bytes(40), eng)
        self.assertEqual((code, lines, eng.seen), (0, [], []))

    def test_decode_failure_is_unavailable_and_loop_continues(self):
        eng = FakeEngine(boom=True)
        code, lines, _ = run_streams(header(2) + b"\x01\x00" + header(2) + b"\x01\x00", eng)
        self.assertEqual((code, lines), (0, [{"state": "unavailable"}] * 2))

    def test_audio_buffer_is_zeroed_after_the_turn(self):
        eng = FakeEngine()
        run_streams(header(8) + b"\x7f\x01" * 4, eng)
        self.assertEqual(bytes(eng.seen[0]), bytes(8))

    def test_reply_never_contains_the_audio(self):
        _, _, raw = run_streams(header(6) + b"ABCDEF", FakeEngine(text=""))
        self.assertNotIn(b"ABCDEF", raw)


class Subprocess(unittest.TestCase):
    def test_missing_model_state_and_silent_stderr(self):
        p = start(os.path.join(HERE, "no-such-model-dir"))
        self.assertEqual(ask(p, b"\x01\x00" * 160), {"state": "missing_model"})
        self.assertEqual(ask(p, bytes(32)), {"state": "missing_model"})
        self.assertEqual(finish(p), b"")  # nothing logged

    def test_empty_dir_is_missing_model(self):
        with tempfile.TemporaryDirectory() as d:
            p = start(d)
            self.assertEqual(ask(p, bytes(32)), {"state": "missing_model"})
            self.assertEqual(finish(p), b"")

    def test_bad_header_exit_code_2_and_oversize_refused(self):
        for head in (b"KSTT1 16000 1 i16le 480002\n", b"garbage\n"):
            p = start(os.path.join(HERE, "no-such-model-dir"))
            self.assertEqual(ask(p, b"", head), {"state": "unavailable"})
            self.assertEqual(p.wait(timeout=30), 2)
            finish(p)

    def test_clean_exit_when_stdin_closes_without_a_request(self):
        p = start(os.path.join(HERE, "no-such-model-dir"))
        p.stdin.close()
        self.assertEqual(p.wait(timeout=30), 0)
        p.stdout.close()
        p.stderr.close()

    def test_max_size_accepted_by_the_real_process(self):
        p = start(os.path.join(HERE, "no-such-model-dir"))
        self.assertEqual(ask(p, bytes(480000)), {"state": "missing_model"})
        finish(p)


def model_dir_with_files(head="tdt"):
    d = tempfile.mkdtemp()
    names = ["frontend.npz", "meta.json", "tokenizer.model"] + (["ctc.onnx"] if head == "ctc" else ["encoder.onnx", "decoder_joint.onnx"])
    for n in names:
        open(os.path.join(d, n), "wb").close()
    return d


def wait_state(eng, want, limit=10.0):
    end = time.time() + limit
    while time.time() < end and eng.current() not in want:
        time.sleep(0.01)
    return eng.current()


class EngineSeam(unittest.TestCase):
    """Engine(model_path, head, loader): `loader(model_path, head, threads)` returns an object with transcribe(float32 audio)."""

    def test_missing_files_means_missing_model_and_loader_untouched(self):
        called = []
        eng = sc.Engine(os.path.join(HERE, "nope"), loader=lambda *a: called.append(a))
        self.assertEqual((eng.current(), called), ("missing_model", []))
        d = model_dir_with_files()
        os.remove(os.path.join(d, "encoder.onnx"))
        self.assertEqual(sc.Engine(d, loader=lambda *a: called.append(a)).current(), "missing_model")
        self.assertEqual(called, [])

    def test_ctc_head_needs_the_ctc_graph(self):
        d = model_dir_with_files("tdt")
        self.assertEqual(sc.Engine(d, head="ctc", loader=lambda *a: None).current(), "missing_model")

    def test_import_error_is_unavailable_other_error_is_device_error(self):
        def no_lib(*a):
            raise ImportError("onnxruntime")

        def bad_dev(*a):
            raise RuntimeError("session")

        self.assertEqual(wait_state(sc.Engine(model_dir_with_files(), loader=no_lib), ("unavailable", "ready", "device_error")), "unavailable")
        self.assertEqual(wait_state(sc.Engine(model_dir_with_files(), loader=bad_dev), ("unavailable", "ready", "device_error")), "device_error")

    @unittest.skipUnless(HAVE_NUMPY, "numpy not installed: warm-up audio needs it, SKIPPED")
    def test_ready_only_after_a_successful_warm_up_decode(self):
        seen_states = []
        box = {}

        class Model:
            def transcribe(self, audio):
                seen_states.append(box["eng"].current())  # observed while the warm-up decode runs
                time.sleep(0.05)
                return ""

        eng = sc.Engine(model_dir_with_files(), loader=lambda *a: Model(), start=False)
        box["eng"] = eng
        self.assertEqual(eng.current(), "preparing")
        eng.start()
        self.assertEqual(wait_state(eng, ("ready", "device_error", "unavailable")), "ready")
        self.assertEqual(seen_states, ["preparing"])  # not ready while warming up

    @unittest.skipUnless(HAVE_NUMPY, "numpy not installed, SKIPPED")
    def test_failed_warm_up_never_becomes_ready(self):
        class Model:
            def transcribe(self, audio):
                raise RuntimeError("bad graph")

        eng = sc.Engine(model_dir_with_files(), loader=lambda *a: Model())
        self.assertEqual(wait_state(eng, ("ready", "device_error", "unavailable")), "device_error")
        time.sleep(0.1)
        self.assertEqual(eng.current(), "device_error")

    @unittest.skipUnless(HAVE_NUMPY, "numpy not installed, SKIPPED")
    def test_transcribe_converts_pcm_and_skips_very_short_input(self):
        import numpy as np
        got = []

        class Model:
            def transcribe(self, audio):
                got.append(audio.copy())  # the engine zeroes its own buffer afterwards
                return " ข้อความ "

        eng = sc.Engine(model_dir_with_files(), loader=lambda *a: Model())
        self.assertEqual(wait_state(eng, ("ready", "device_error", "unavailable")), "ready")
        got.clear()
        pcm = np.array([0, 16384, -32768, 32767] * 1000, dtype="<i2").tobytes()
        self.assertEqual(eng.transcribe(bytearray(pcm)), "ข้อความ")
        a = got[0]
        self.assertEqual((a.dtype, len(a)), (np.float32, 4000))
        self.assertAlmostEqual(float(a[1]), 0.5)
        self.assertEqual(float(a[2]), -1.0)
        got.clear()
        self.assertEqual(eng.transcribe(bytearray(2 * 800)), "")  # under 0.1 s: no decode
        self.assertEqual(got, [])
        self.assertEqual(eng.transcribe(bytearray()), "")


@unittest.skipUnless(HAVE_MODEL_STACK and HAVE_MODEL, "OpenThai Edge model folder / synthetic WAV / numpy+onnxruntime+sentencepiece absent: model test SKIPPED")
class RealModel(unittest.TestCase):
    def test_synthetic_thai_clip_two_turns_and_silence(self):
        with wave.open(WAV) as w:
            self.assertEqual((w.getframerate(), w.getnchannels(), w.getsampwidth()), (16000, 1, 2))
            pcm = w.readframes(w.getnframes())
        p = start(MODEL_DIR)
        t0, r = time.time(), ask(p, pcm)
        while r["state"] == "preparing" and time.time() - t0 < 120:
            time.sleep(0.3)
            r = ask(p, pcm)
        self.assertEqual(r["state"], "ready", r)
        self.assertTrue(r["text"].strip())
        t1 = time.time()
        r2 = ask(p, pcm)
        self.assertLess(time.time() - t1, 5.0)
        self.assertEqual(r2, r)  # deterministic greedy decode
        self.assertEqual(ask(p, bytes(32000)).get("state"), "ready")  # one second of silence: no crash
        self.assertEqual(finish(p), b"")
        cer = edit_distance(norm(WAV_TEXT), norm(r["text"])) / len(norm(WAV_TEXT))
        print("\n[synthetic result] text=%r CER=%.2f" % (r["text"], cer))
        self.assertLessEqual(cer, 0.5)


if __name__ == "__main__":
    unittest.main()
