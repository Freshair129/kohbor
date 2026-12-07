"""Tests for the DEMO kit's pure parts (no model, no network, no audio). Run:
  python -I -B -m unittest discover -s demo/voice -p "test_demo_kit.py" -v   (from the repository root)"""
import json
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import validate_config as vc  # noqa: E402
import smoke_e2e  # noqa: E402
import smoke_sidecars  # noqa: E402

GOOD = {
    "stt": {"program": "C:\\v\\python.exe", "args": ["-I", "-B", "C:\\s\\stt.py"]},
    "tts": {"program": "C:\\v\\python.exe", "args": []},
    "ollama_addr": "127.0.0.1:11434",
    "ollama_model": "qwen3.5:9b",
    "timeouts_ms": {"stt_ms": 15000, "tts_clause_ms": 10000, "answer_ms": 25000, "ollama_connect_ms": 2500,
                    "ollama_first_byte_ms": 10000, "ollama_total_ms": 30000},
}


def run(v, exists=True):
    return vc.check(json.dumps(v).encode("utf-8"), is_file=lambda _p: exists)


class ConfigMirror(unittest.TestCase):
    def test_good_file_is_accepted(self):
        self.assertEqual(run(GOOD), [])

    def test_relative_program_refused(self):
        v = json.loads(json.dumps(GOOD)); v["stt"]["program"] = "python"
        self.assertTrue(run(v))

    def test_missing_program_refused(self):
        self.assertTrue(run(GOOD, exists=False))

    def test_non_loopback_and_hostname_refused(self):
        for bad in ("localhost:11434", "0.0.0.0:11434", "192.168.1.2:11434", "[::1]:11434", "127.0.0.1"):
            v = json.loads(json.dumps(GOOD)); v["ollama_addr"] = bad
            self.assertTrue(run(v), bad)

    def test_unknown_key_and_bad_timeout_refused(self):
        v = json.loads(json.dumps(GOOD)); v["extra"] = 1
        self.assertTrue(run(v))
        v = json.loads(json.dumps(GOOD)); v["timeouts_ms"]["stt_ms"] = 0
        self.assertTrue(run(v))
        v = json.loads(json.dumps(GOOD)); v["timeouts_ms"]["stt_ms"] = 1.5
        self.assertTrue(run(v))

    def test_bom_is_refused(self):
        self.assertTrue(vc.check(b"\xef\xbb\xbf" + json.dumps(GOOD).encode(), is_file=lambda _p: True))

    def test_no_secret_like_keys_in_the_template(self):
        here = os.path.dirname(os.path.abspath(__file__))
        for name in ("voice-sidecars.template.json", "voice-sidecars.faster-whisper.template.json"):
            text = open(os.path.join(here, name), encoding="utf-8").read().lower()
            for word in ("token", "secret", "password", "api_key"):
                self.assertNotIn(word, text)


class SmokeHelpers(unittest.TestCase):
    def test_cer(self):
        self.assertEqual(smoke_e2e.cer("ตอนนี้ฉัน มีทอง", "ตอนนี้ฉันมีทอง"), 0.0)
        self.assertEqual(smoke_e2e.cer("abcd", "abxd"), 0.25)
        self.assertEqual(smoke_e2e.cer("abcd", ""), 1.0)

    def test_wav_is_read_with_stdlib_wave_and_only_16k_mono_16bit(self):
        import tempfile
        import wave
        with tempfile.TemporaryDirectory() as d:
            ok, bad = os.path.join(d, "ok.wav"), os.path.join(d, "bad.wav")
            for path, rate in ((ok, 16000), (bad, 24000)):
                with wave.open(path, "wb") as w:
                    w.setnchannels(1)
                    w.setsampwidth(2)
                    w.setframerate(rate)
                    w.writeframes(b"\x01\x00" * 10)
            self.assertEqual(smoke_e2e.read_wav_pcm16k(ok), b"\x01\x00" * 10)
            with self.assertRaises(ValueError):
                smoke_e2e.read_wav_pcm16k(bad)

    def test_templates_point_at_the_edge_sidecar_by_default_and_whisper_as_fallback(self):
        here = os.path.dirname(os.path.abspath(__file__))
        edge = json.load(open(os.path.join(here, "voice-sidecars.template.json"), encoding="utf-8"))
        fw = json.load(open(os.path.join(here, "voice-sidecars.faster-whisper.template.json"), encoding="utf-8"))
        self.assertTrue(any(a.endswith("openthai_edge_sidecar.py") for a in edge["stt"]["args"]))
        self.assertTrue(any(a.endswith("faster_whisper_sidecar.py") for a in fw["stt"]["args"]))
        self.assertEqual({k: v for k, v in edge.items() if k != "stt"}, {k: v for k, v in fw.items() if k != "stt"})

    def test_requirements_pin_the_edge_runtime(self):
        here = os.path.dirname(os.path.abspath(__file__))
        text = open(os.path.join(here, "requirements-demo.txt"), encoding="utf-8").read()
        for pkg in ("numpy==", "onnxruntime==", "sentencepiece=="):
            self.assertIn(pkg, text)
        for forbidden in ("nemo", "torch"):
            self.assertFalse([l for l in text.lower().splitlines() if not l.startswith("#") and forbidden in l])


class SidecarSmoke(unittest.TestCase):
    def test_specs_use_the_demo_venv_models_and_this_repos_scripts_only(self):
        stt, tts = smoke_sidecars.build_specs("D:\demo", repo="D:\repo")
        self.assertEqual(stt["program"], os.path.join("D:\demo", "venv", "Scripts", "python.exe"))
        self.assertIn(os.path.join("D:\repo", "tools", "voice", "openthai_edge_sidecar.py"), stt["args"])
        self.assertIn(os.path.join("D:\repo", "tools", "voice", "kokoro_tts_sidecar.py"), tts["args"])
        self.assertTrue(all(a.startswith("D:") or not os.path.isabs(a) for s in (stt, tts) for a in s["args"]))
        # isolated mode, no bytecode: same flags the app's generated config uses
        self.assertEqual(stt["args"][:2], ["-I", "-B"])

    def test_missing_files_lists_only_absolute_paths_that_do_not_exist(self):
        spec = {"program": os.path.abspath(__file__), "args": ["-I", os.path.join(os.path.dirname(__file__), "nope.bin")]}
        self.assertEqual(smoke_sidecars.missing_files(spec), [os.path.join(os.path.dirname(__file__), "nope.bin")])

    def test_warm_request_is_the_documented_silent_length(self):
        # kohbor_voice::sidecar::WARM_SAMPLES; under the sidecar's 0.1 s (1600 sample) decode floor
        self.assertEqual(smoke_sidecars.WARM_SAMPLES, 1000)
        # The TTS warm-up word mirrors kohbor_voice::tts_sidecar::WARM_CLAUSE: one short Thai word.
        self.assertEqual(smoke_sidecars.WARM_WORD, "สวัสดี")
        rust = open(os.path.join(os.path.dirname(__file__), "..", "..", "crates", "kohbor-voice", "src", "tts_sidecar.rs"), encoding="utf-8").read()
        self.assertIn('WARM_CLAUSE: &str = "%s"' % smoke_sidecars.WARM_WORD, rust)
        self.assertLess(smoke_sidecars.WARM_SAMPLES, 1600)

    def test_default_demo_root_is_not_a_real_game_or_steam_path(self):
        stt, tts = smoke_sidecars.build_specs(r"F:\kohbor-demo")
        for spec in (stt, tts):
            for item in [spec["program"], *spec["args"]]:
                self.assertNotIn("steam", item.lower())
                self.assertNotIn("dota", item.lower())


if __name__ == "__main__":
    unittest.main()
