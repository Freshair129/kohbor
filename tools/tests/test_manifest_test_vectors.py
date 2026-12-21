"""The signed test vectors of crates/kohbor-gamedata match their generator."""

from __future__ import annotations

import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "gamedata" / "manifest_test_vectors.py"


def load_tool():
    spec = importlib.util.spec_from_file_location("manifest_test_vectors", TOOL)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ManifestTestVectors(unittest.TestCase):
    def test_reference_signature_code_matches_rfc_8032(self) -> None:
        load_tool()._self_check()

    def test_vector_file_matches_the_generator(self) -> None:
        tool = load_tool()
        expected = json.dumps(tool.build_vectors(), ensure_ascii=True, indent=1) + "\n"
        current = tool.OUTPUT.read_text(encoding="utf-8").replace("\r\n", "\n")
        self.assertEqual(current, expected, "run: python -I -B tools/gamedata/manifest_test_vectors.py")

    def test_signed_body_rule(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.signed_body({"b": [2, {"z": "x", "a": 0}], "a": "~ !"}), '{"a":"~ !","b":[2,{"a":0,"z":"x"}]}')
        for value in (1.0, -1, True, None, 'a"b', "a\\b", "a\nb", "ข"):
            with self.assertRaises(ValueError):
                tool.signed_body({"k": value})


if __name__ == "__main__":
    unittest.main()
