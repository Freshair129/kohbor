"""Unit tests for rwang_pack.py (DEMO ONLY kit; stdlib unittest).

Every audio fixture is a tiny synthetic sine WAV generated here. No rwang audio exists in this repository.
Run: python -I -B -m unittest discover -s demo/voice -p "test_rwang_pack.py" -v
"""
import hashlib
import io
import json
import struct
import tempfile
import unittest
import wave
import zipfile
from pathlib import Path

import rwang_pack as rp

REPO = Path(__file__).resolve().parents[2]
NOTICE = "synthetic voice rwang, INTERNAL DEMO ONLY, not for distribution, licence/provenance unresolved"


def tiny_wav(rate=48000, channels=1, width=2, frames=480):
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(channels)
        w.setsampwidth(width)
        w.setframerate(rate)
        w.writeframes(b"".join(struct.pack("<h", (i * 37) % 2000 - 1000) for i in range(frames * channels)))
    return buf.getvalue()


def sha(data):
    return hashlib.sha256(data).hexdigest()


CATALOG = {"events": [
    {"id": "health_low", "status": "active", "media_mappable": True, "critical_media_required": False},
    {"id": "hero_death", "status": "active", "media_mappable": True, "critical_media_required": False},
    {"id": "health_danger", "status": "active", "media_mappable": True, "critical_media_required": True},
    {"id": "hero_respawn", "status": "active", "media_mappable": False, "critical_media_required": False},
    {"id": "clutch_kill", "status": "proposed_unavailable", "media_mappable": True, "critical_media_required": False},
]}


def make_mapping(pack_sha="0" * 64, pack_size=1, events=None):
    events = events if events is not None else [
        {"event_id": "health_low", "clip_id": "c225", "text": "เลือดเหลือน้อยมาก"},
        {"event_id": "hero_death", "clip_id": "c236", "text": "ฮีโร่ตายแล้วครับ"},
    ]
    return {
        "schema_version": "1.0.0",
        "notice": NOTICE,
        "pack": {"file": "kohbor-rwang-demo-r1.zip", "sha256": pack_sha, "size_bytes": pack_size},
        "events": events,
        "blocked_critical": [{"event_id": "health_danger", "clip_id": "c001", "text": "อันตราย ถอยก่อน"}],
    }


def make_pack_bytes(events=("health_low", "hero_death"), rate=48000, channels=1, bad_digest=False, description=NOTICE):
    files, bindings, payloads = [], [], {}
    for i, ev in enumerate(events):
        data = tiny_wav(rate=rate, channels=channels, frames=480 + i)
        digest = sha(data)
        path = f"audio/{digest}.wav"
        payloads[path] = data
        files.append({"path": path, "role": "mixed_audio", "sha256": ("f" * 64) if bad_digest else digest, "size_bytes": len(data)})
        bindings.append({"event_id": ev, "variants": [{"variant_id": f"v{i + 1}", "mixed_audio_path": path, "duration_ms": 10, "visual_tail_ms": 0}]})
    descriptor = {"schema_version": "1.4.2", "package_id": "kohbor-rwang-demo", "revision": 1, "bindings": bindings,
                  "files": files, "presentation": {"description": description}}
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("descriptor.json", json.dumps(descriptor))
        for path, data in payloads.items():
            z.writestr(path, data)
    return out.getvalue()


class HashCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)

    def test_matching_hash_and_size_pass(self):
        p = self.dir / "a.zip"
        p.write_bytes(b"abc")
        self.assertEqual(rp.check_pack_hash(p, sha(b"abc"), 3), sha(b"abc"))

    def test_hash_mismatch_refused(self):
        p = self.dir / "a.zip"
        p.write_bytes(b"abc")
        with self.assertRaises(rp.PackError) as ctx:
            rp.check_pack_hash(p, sha(b"abd"), 3)
        self.assertIn("sha256", str(ctx.exception))

    def test_size_mismatch_refused(self):
        p = self.dir / "a.zip"
        p.write_bytes(b"abc")
        with self.assertRaises(rp.PackError):
            rp.check_pack_hash(p, sha(b"abc"), 4)

    def test_missing_file_refused(self):
        with self.assertRaises(rp.PackError):
            rp.check_pack_hash(self.dir / "none.zip", "0" * 64, 1)


class DataDirGuard(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name) / "kohbor-demo"
        (self.root / "run" / "20261206-000000").mkdir(parents=True)
        self.addCleanup(self.tmp.cleanup)
        self.real = Path(self.tmp.name) / "AppData" / "io.github.freshair129.kohbor"
        self.real.mkdir(parents=True)

    def test_run_subdir_accepted(self):
        d = self.root / "run" / "20261206-000000"
        self.assertEqual(rp.resolve_demo_data_dir(d, self.root, [self.real]), d.resolve())

    def test_outside_demo_root_refused(self):
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(Path(self.tmp.name), self.root, [self.real])

    def test_real_app_data_dir_refused(self):
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(self.real, self.root, [self.real])

    def test_demo_root_itself_and_non_run_refused(self):
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(self.root, self.root, [self.real])
        (self.root / "models").mkdir()
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(self.root / "models", self.root, [self.real])

    def test_dotdot_escape_refused(self):
        sneaky = self.root / "run" / "20261206-000000" / ".." / ".." / ".." / "AppData"
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(sneaky, self.root, [self.real])

    def test_relative_and_missing_refused(self):
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(Path("run/x"), self.root, [self.real])
        with self.assertRaises(rp.PackError):
            rp.resolve_demo_data_dir(self.root / "run" / "nope", self.root, [self.real])


class MappingConsistency(unittest.TestCase):
    def test_valid_mapping_passes(self):
        rp.check_mapping(make_mapping(), CATALOG)

    def test_unknown_event_refused(self):
        m = make_mapping(events=[{"event_id": "no_such", "clip_id": "c1", "text": "x"}])
        with self.assertRaises(rp.PackError):
            rp.check_mapping(m, CATALOG)

    def test_critical_event_in_pack_refused(self):
        m = make_mapping(events=[{"event_id": "health_danger", "clip_id": "c1", "text": "อันตราย"}])
        with self.assertRaises(rp.PackError) as ctx:
            rp.check_mapping(m, CATALOG)
        self.assertIn("critical", str(ctx.exception))

    def test_unmappable_or_unavailable_refused(self):
        for ev in ("hero_respawn", "clutch_kill"):
            with self.assertRaises(rp.PackError, msg=ev):
                rp.check_mapping(make_mapping(events=[{"event_id": ev, "clip_id": "c1", "text": "x"}]), CATALOG)

    def test_duplicate_event_or_clip_refused(self):
        a = {"event_id": "health_low", "clip_id": "c1", "text": "x"}
        with self.assertRaises(rp.PackError):
            rp.check_mapping(make_mapping(events=[a, dict(a, clip_id="c2")]), CATALOG)
        with self.assertRaises(rp.PackError):
            rp.check_mapping(make_mapping(events=[a, dict(a, event_id="hero_death")]), CATALOG)

    def test_empty_text_refused(self):
        with self.assertRaises(rp.PackError):
            rp.check_mapping(make_mapping(events=[{"event_id": "health_low", "clip_id": "c1", "text": "  "}]), CATALOG)

    def test_notice_required(self):
        m = make_mapping()
        m["notice"] = "demo"
        with self.assertRaises(rp.PackError):
            rp.check_mapping(m, CATALOG)

    def test_shipped_mapping_matches_real_catalog(self):
        mapping = json.loads((REPO / "demo" / "voice" / "rwang-pack-mapping.json").read_text(encoding="utf-8"))
        catalog = json.loads((REPO / "contracts" / "event-catalog.json").read_text(encoding="utf-8"))
        rp.check_mapping(mapping, catalog)
        self.assertEqual(mapping["pack"]["file"], "kohbor-rwang-demo-r1.zip")
        self.assertTrue(mapping["blocked_critical"])


class ZipConsistency(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)

    def write(self, **kw):
        p = self.dir / "kohbor-rwang-demo-r1.zip"
        p.write_bytes(make_pack_bytes(**kw))
        return p

    def test_zip_matches_mapping(self):
        info = rp.check_zip_matches_mapping(self.write(), make_mapping())
        self.assertEqual(sorted(info["events"]), ["health_low", "hero_death"])

    def test_event_set_difference_refused(self):
        with self.assertRaises(rp.PackError):
            rp.check_zip_matches_mapping(self.write(events=("health_low",)), make_mapping())

    def test_wrong_audio_profile_refused(self):
        with self.assertRaises(rp.PackError):
            rp.check_zip_matches_mapping(self.write(rate=24000), make_mapping())
        with self.assertRaises(rp.PackError):
            rp.check_zip_matches_mapping(self.write(channels=2), make_mapping())

    def test_payload_digest_mismatch_refused(self):
        with self.assertRaises(rp.PackError):
            rp.check_zip_matches_mapping(self.write(bad_digest=True), make_mapping())

    def test_pack_metadata_must_state_internal_demo_only(self):
        with self.assertRaises(rp.PackError):
            rp.check_zip_matches_mapping(self.write(description="nice pack"), make_mapping())

    def test_not_a_zip_refused(self):
        p = self.dir / "bad.zip"
        p.write_bytes(b"not a zip")
        with self.assertRaises(rp.PackError):
            rp.check_zip_matches_mapping(p, make_mapping())


class StageIntoDataDir(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        self.root = base / "kohbor-demo"
        self.data = self.root / "run" / "20261206-000000"
        self.data.mkdir(parents=True)
        self.real = base / "real"
        self.real.mkdir()
        self.zip = base / "kohbor-rwang-demo-r1.zip"
        self.zip.write_bytes(make_pack_bytes())
        self.mapping = make_mapping(pack_sha=sha(self.zip.read_bytes()), pack_size=self.zip.stat().st_size)
        self.addCleanup(self.tmp.cleanup)

    def run_stage(self, data=None, zip_path=None):
        return rp.stage_pack(zip_path or self.zip, self.mapping, CATALOG, data or self.data, self.root, [self.real])

    def test_stages_then_is_idempotent(self):
        first = self.run_stage()
        self.assertEqual(first["action"], "copied")
        target = Path(first["target"])
        self.assertEqual(target.parent, (self.data / "import").resolve())
        self.assertEqual(sha(target.read_bytes()), self.mapping["pack"]["sha256"])
        second = self.run_stage()
        self.assertEqual(second["action"], "already-staged")

    def test_refuses_outside_demo_dir_and_writes_nothing(self):
        outside = self.root.parent / "elsewhere"
        outside.mkdir()
        with self.assertRaises(rp.PackError):
            self.run_stage(data=outside)
        self.assertFalse((outside / "import").exists())

    def test_refuses_tampered_zip_and_writes_nothing(self):
        bad = self.zip.parent / "tampered.zip"
        bad.write_bytes(self.zip.read_bytes() + b"x")
        with self.assertRaises(rp.PackError):
            self.run_stage(zip_path=bad)
        self.assertFalse((self.data / "import").exists())

    def test_repairs_a_corrupted_staged_copy(self):
        self.run_stage()
        (self.data / "import" / "kohbor-rwang-demo-r1.zip").write_bytes(b"junk")
        self.assertEqual(self.run_stage()["action"], "replaced-corrupt")


if __name__ == "__main__":
    unittest.main()
