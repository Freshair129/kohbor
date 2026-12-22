"""Tests for the game-data publish tool (tools/gamedata/publish_set.py).

Standard library only, synthetic files in a temporary folder, a fake signer and a fake uploader. No test
reads a key, runs minisign, touches the network or reads the installed game. The signature itself is
checked by the Rust verifier (crates/kohbor-gamedata/examples/verify_publish.rs), not here.
Evidence class: source/synthetic.
"""

from __future__ import annotations

import hashlib
import io
import json
import re
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "gamedata"))

import manifest_test_vectors as vectors  # noqa: E402
import publish_set as ps  # noqa: E402

sys.path.remove(str(ROOT / "tools" / "gamedata"))
for _name in ("manifest_test_vectors", "publish_set"):
    sys.modules.pop(_name, None)

PNG = b"\x89PNG\r\n\x1a\n" + b"x" * 40
SCHEMA_MINISIG = re.compile(
    r"^untrusted comment: [ -~]{0,200}\n[A-Za-z0-9+/]{99}=\ntrusted comment: [ -~]{0,200}\n[A-Za-z0-9+/]{86}==\n?$"
)


class Inputs:
    def __init__(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.text = self.root / "text.json"
        self.text.write_text(json.dumps({"build": 6997, "names": {"a": "ชื่อ"}}), encoding="utf-8")
        self.numbers = self.root / "numbers.json"
        self.numbers.write_text(json.dumps({"build": 6997, "heroes": []}), encoding="utf-8")
        self.images = self.root / "img"
        self.images.mkdir()
        (self.images / "npc_dota_neutral_kobold__portrait_landscape.png").write_bytes(PNG)
        (self.images / "npc_dota_neutral_wolf__portrait_landscape.png").write_bytes(PNG + b"y")
        self.out = self.root / "out"


class StageTests(unittest.TestCase):
    def setUp(self):
        self.i = Inputs()
        self.addCleanup(self.i.tmp.cleanup)

    def stage(self, **changes):
        arguments = dict(out=self.i.out, build=6997, sequence=1, text=self.i.text, numbers=self.i.numbers,
                         images=self.i.images, published_at="2026-12-22T00:00:00Z")
        arguments.update(changes)
        return ps.stage(**arguments)

    def test_files_land_under_contract_names_in_the_app_layout(self):
        members = self.stage()
        folder = self.i.out / "v1" / "b6997"
        names = [entry["name"] for entry in members["files"]]
        self.assertEqual(names, ["gamedata-b6997.text.json", "cooldowns-b6997.numbers.json",
                                 "images/npc_dota_neutral_kobold__portrait_landscape.png",
                                 "images/npc_dota_neutral_wolf__portrait_landscape.png"])
        for entry in members["files"]:
            data = (folder / entry["name"]).read_bytes()
            self.assertEqual(entry["bytes"], len(data))
            self.assertEqual(entry["sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual([entry["kind"] for entry in members["files"]], ["text", "numbers", "image", "image"])

    def test_body_is_the_signed_body_and_matches_the_test_vector_rule(self):
        members = self.stage()
        body = (self.i.out / "body.bin").read_bytes()
        self.assertEqual(body, vectors.signed_body(members).encode("ascii"))
        self.assertNotIn(b" ", body.replace(b"2026-12-22T00:00:00Z", b""), "no whitespace in the signed body")
        self.assertNotIn(b"signature", body)

    def test_numbers_only_build_is_allowed_and_nothing_is_staged_without_input(self):
        other = self.i.root / "n7045.json"
        other.write_text(json.dumps({"build": 7045}), encoding="utf-8")
        members = self.stage(build=7045, text=None, numbers=other, images=None)
        self.assertEqual([entry["name"] for entry in members["files"]], ["cooldowns-b7045.numbers.json"])
        with self.assertRaises(ps.PublishError):
            ps.stage(self.i.root / "o2", 7045, 1, None, None, None)

    def test_refuses_what_the_app_would_refuse(self):
        big = self.i.root / "big.json"
        big.write_text(json.dumps({"build": 6997, "a": "x" * (ps.MAX_BYTES["numbers"] + 1)}), encoding="utf-8")
        with self.assertRaises(ps.PublishError):
            self.stage(numbers=big, out=self.i.root / "o1")
        notjson = self.i.root / "bad.json"
        notjson.write_text("{", encoding="utf-8")
        with self.assertRaises(ps.PublishError):
            self.stage(text=notjson, out=self.i.root / "o2")
        wrong = self.i.root / "wrong.json"
        wrong.write_text(json.dumps({"build": 6955}), encoding="utf-8")
        with self.assertRaises(ps.PublishError):
            self.stage(text=wrong, out=self.i.root / "o2b")
        (self.i.images / "Bad Name__portrait_landscape.png").write_bytes(PNG)
        with self.assertRaises(ps.PublishError):
            self.stage(out=self.i.root / "o3")
        (self.i.images / "Bad Name__portrait_landscape.png").unlink()
        (self.i.images / "npc_dota_neutral_fake__portrait_landscape.png").write_bytes(b"not a png")
        with self.assertRaises(ps.PublishError):
            self.stage(out=self.i.root / "o4")

    def test_a_staged_folder_is_never_rewritten(self):
        self.stage()
        with self.assertRaises(ps.PublishError):
            self.stage()


class SignTests(unittest.TestCase):
    def setUp(self):
        self.i = Inputs()
        self.addCleanup(self.i.tmp.cleanup)
        ps.stage(self.i.out, 6997, 3, self.i.text, self.i.numbers, self.i.images, "2026-12-22T00:00:00Z")
        self.key = self.i.root / "data.key"
        self.key.write_text("secret", encoding="utf-8")
        self.test_key = vectors.TestKey("publish-set-test")
        self.calls = []

    def fake_run(self, command, check=False):
        self.calls.append(command)
        body = Path(command[command.index("-m") + 1]).read_bytes()
        comment = command[command.index("-t") + 1]
        Path(command[command.index("-x") + 1]).write_text(self.test_key.minisig(body, comment), encoding="utf-8")
        return SimpleNamespace(returncode=0)

    def test_signed_manifest_has_the_contract_signature_form_and_the_same_members(self):
        path = ps.sign(self.i.out, 6997, 3, self.key, run=self.fake_run)
        self.assertEqual(path, self.i.out / "v1" / "b6997" / "manifest.json")
        manifest = json.loads(path.read_text(encoding="ascii"))
        signature = manifest.pop("signature")
        self.assertEqual(signature["format"], "minisign")
        self.assertRegex(signature["minisig"], SCHEMA_MINISIG)
        self.assertEqual(manifest, json.loads((self.i.out / "manifest.unsigned.json").read_text(encoding="utf-8")))
        self.assertLess(path.stat().st_size, ps.MAX_MANIFEST_BYTES)

    def test_signer_is_asked_for_an_ascii_comment_without_a_tab_and_gets_no_password(self):
        ps.sign(self.i.out, 6997, 3, self.key, run=self.fake_run)
        command = self.calls[0]
        self.assertEqual(command[:2], ["minisign", "-S"])
        comment = command[command.index("-t") + 1]
        self.assertEqual(comment, "build 6997 sequence 3")
        self.assertNotIn("\t", comment)
        self.assertFalse(any("pass" in part.lower() for part in command))

    def test_refuses_a_mismatch_a_missing_key_and_a_failed_signer(self):
        with self.assertRaises(ps.PublishError):
            ps.sign(self.i.out, 6997, 4, self.key, run=self.fake_run)
        with self.assertRaises(ps.PublishError):
            ps.sign(self.i.out, 6997, 3, self.i.root / "missing.key", run=self.fake_run)
        with self.assertRaises(ps.PublishError):
            ps.sign(self.i.out, 6997, 3, self.key, run=lambda command, check=False: SimpleNamespace(returncode=1))
        self.assertFalse((self.i.out / "v1" / "b6997" / "manifest.json").exists())

    def test_refuses_when_the_body_was_edited_after_staging(self):
        (self.i.out / "body.bin").write_bytes(b"{}")
        with self.assertRaises(ps.PublishError):
            ps.sign(self.i.out, 6997, 3, self.key, run=self.fake_run)


class UploadTests(unittest.TestCase):
    def setUp(self):
        self.i = Inputs()
        self.addCleanup(self.i.tmp.cleanup)
        ps.stage(self.i.out, 6997, 1, self.i.text, self.i.numbers, self.i.images, "2026-12-22T00:00:00Z")
        key = vectors.TestKey("upload-test")

        def run(command, check=False):
            body = Path(command[command.index("-m") + 1]).read_bytes()
            Path(command[command.index("-x") + 1]).write_text(key.minisig(body, "c"), encoding="utf-8")
            return SimpleNamespace(returncode=0)

        secret = self.i.root / "k"
        secret.write_text("s", encoding="utf-8")
        ps.sign(self.i.out, 6997, 1, secret, run=run)

    def test_the_manifest_goes_last_and_paths_are_in_the_app_layout(self):
        plan = ps.upload_plan(self.i.out, 6997)
        self.assertEqual(plan[-1][0], "v1/b6997/manifest.json")
        self.assertIn("v1/b6997/images/npc_dota_neutral_kobold__portrait_landscape.png", [path for path, _ in plan])
        self.assertEqual(len(plan), 5)

    def test_dry_run_sends_nothing_and_a_real_run_needs_the_environment(self):
        sent = []
        buffer = io.StringIO()
        with redirect_stdout(buffer):
            self.assertEqual(ps.upload(self.i.out, 6997, True, put_file=lambda *a: sent.append(a)), 0)
        self.assertEqual(sent, [])
        self.assertIn("nothing sent", buffer.getvalue())
        with unittest.mock.patch.dict("os.environ", {}, clear=True):
            with self.assertRaises(ps.PublishError):
                ps.upload(self.i.out, 6997, False, put_file=lambda *a: sent.append(a))

    def test_a_real_run_sends_every_object_and_never_prints_the_key(self):
        sent = []
        buffer = io.StringIO()
        env = {"SUPABASE_URL": "https://example.supabase.co", "SUPABASE_SERVICE_KEY": "SECRET-VALUE"}
        with unittest.mock.patch.dict("os.environ", env, clear=True), redirect_stdout(buffer):
            self.assertEqual(ps.upload(self.i.out, 6997, False, put_file=lambda base, key, path, file: sent.append((base, path))), 0)
        self.assertEqual(len(sent), 5)
        self.assertNotIn("SECRET-VALUE", buffer.getvalue())


import unittest.mock  # noqa: E402


if __name__ == "__main__":
    unittest.main()
