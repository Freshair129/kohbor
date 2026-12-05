"""Tests for the DEMO kit's pure parts (no model, no network, no audio). Run:
  python -I -B -m unittest discover -s demo/voice -p "test_demo_kit.py" -v   (from the repository root)"""
import json
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import validate_config as vc  # noqa: E402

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
        text = open(os.path.join(here, "voice-sidecars.template.json"), encoding="utf-8").read().lower()
        for word in ("token", "secret", "password", "api_key"):
            self.assertNotIn(word, text)


if __name__ == "__main__":
    unittest.main()
