"""Synthetic tests for tools/lab_ui_evidence.py. All generated files stay in temp dirs."""

from __future__ import annotations

import ast
import contextlib
import hashlib
import io
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import lab_ui_evidence as uie  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
FIXTURE_DIR = REPO_ROOT / "apps" / "desktop" / "src-tauri" / "src" / "lab_ui_evidence" / "fixtures"
RUN_ID = "20261220T061958Z-uie-7c1a92fc6-k3f9q"
UTC = "2026-12-20T06:19:58.204Z"
FIRST_HASH = "1ddd3c841c2535208513ce9fffc9c3fa8eb65815726106da716f9258acaabfef"
GOLDEN_SET_SAVED = (
    b'{"type":"set_saved","v":1,"n":2,"run_id":"20261220T061958Z-uie-7c1a92fc6-k3f9q",'
    b'"at_utc":"2026-12-20T06:19:58.204Z","mono_ms":42,"prev_sha256":"'
    b'1ddd3c841c2535208513ce9fffc9c3fa8eb65815726106da716f9258acaabfef",'
    b'"evidence_id":"20261220T061958Z-uie-7c1a92fc6-k3f9q.e0007","seq":7,'
    b'"folder":"renamed-set","set_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",'
    b'"trigger":"manual","topology_class":"two_monitor_split","host_phase":"live",'
    b'"artifacts":3,"unavailable":0,"bytes":123,"skipped_since_last":{}}'
)
GOLDEN_SET_SAVED_SHA256 = "65d04adbfc02810eb942b81a51bc0f3f18f13e653b8372a6c2b3ba451d48f249"
ROLE_SLUGS = {
    "dota_monitor": "dota-monitor",
    "kohbor_monitor": "kohbor-monitor",
    "shared_monitor": "shared-monitor",
    "kohbor_view": "kohbor-view",
}
FIXTURES = (
    "set-two-monitor-idle-board.json",
    "set-one-monitor-draft-exclusive-fullscreen.json",
    "set-manual-capture.json",
)


def json_bytes(value: object) -> bytes:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def line_bytes(value: dict[str, object]) -> bytes:
    return json_bytes(value)


def hash_bytes(value: bytes) -> str:
    return hashlib.sha256(value).hexdigest()


def run_record() -> dict[str, object]:
    topology = {
        "class": "unknown",
        "monitor_count": None,
        "monitors": [],
        "topology_seq": 1,
        "changed_since_run_start": False,
    }
    return {
        "schema": "kohbor-lab-ui-evidence-run/1",
        "schema_version": 1,
        "run_id": RUN_ID,
        "run_kind": "app_launch",
        "started_at_utc": UTC,
        "started_unix_ms": 1797747598204,
        "build": {
            "app_version": "test",
            "git_sha_short": "7c1a92fc6",
            "git_dirty": False,
            "source_revision_full": None,
            "build_date": None,
            "profile": "debug",
            "features": {"lab": True, "demo": False},
            "exe_sha256": "c" * 64,
            "exe_sha256_state": "hashed",
            "exe_bytes": 1,
        },
        "machine": {"machine_tag": None, "os_build": None},
        "log": {"first_log_file": None},
        "switches": {
            "ui_evidence_enabled_by": "saved_setting",
            "env": {
                "KOHBOR_LAB": "1",
                "KOHBOR_LAB_DEBUG_CLIPS": None,
                "KOHBOR_LAB_UI_EVIDENCE": None,
                "KOHBOR_DEMO": None,
                "KOHBOR_CAPTURE": None,
                "KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE": None,
            },
            "minimap_recorder_enabled": None,
            "debug_clips_enabled": False,
        },
        "config": {
            "triggers": {},
            "total_cap_bytes": 1_000_000_000,
            "run_cap_bytes": 500_000_000,
            "run_auto_sets": 40,
            "run_manual_sets": 10,
            "min_spacing_ms": 1_000,
            "skew_limit_ms": 100,
        },
        "topology_at_start": topology,
        "prior_run": {"run_id": None, "closed": None},
        "redaction": "none: frames are unredacted",
        "privacy": "synthetic temporary test data",
        "evidence": "diagnostic only, not acceptance evidence for any class",
    }


def set_saved_line(record: dict[str, object], line_n: int, previous_hash: str) -> dict[str, object]:
    trigger = record["triggers"][0]
    return {
        "type": "set_saved",
        "v": 1,
        "n": line_n,
        "run_id": RUN_ID,
        "at_utc": record["captured_at_utc"],
        "mono_ms": record["mono_ms"],
        "prev_sha256": previous_hash,
        "evidence_id": record["evidence_id"],
        "seq": record["seq"],
        "folder": record["folder"],
        "set_sha256": None,
        "trigger": trigger["kind"],
        "topology_class": record["topology"]["class"],
        "host_phase": record["state"]["host"]["phase"],
        "artifacts": len(record["artifacts"]),
        "unavailable": len(record["unavailable"]),
        "bytes": sum(item["byte_size"] for item in record["artifacts"]),
        "skipped_since_last": {},
    }


class EvidenceToolTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = Path(tempfile.mkdtemp(prefix="lab-ui-evidence-test-"))
        self.run_counter = 0
        self.addCleanup(shutil.rmtree, self.temp, True)

    def build_run(self, name: str | None = None) -> tuple[Path, list[Path]]:
        self.run_counter += 1
        run_folder = self.temp / (name or f"run-{self.run_counter}")
        sets_folder = run_folder / "sets"
        sets_folder.mkdir(parents=True)
        manifest = run_record()
        run_bytes = json_bytes(manifest)
        (run_folder / "run.json").write_bytes(run_bytes)
        run_hash = hash_bytes(run_bytes)
        first = {
            "type": "run_started",
            "v": 1,
            "n": 1,
            "run_id": RUN_ID,
            "at_utc": UTC,
            "mono_ms": 0,
            "prev_sha256": run_hash,
            "run_json_sha256": run_hash,
        }
        previous = hash_bytes(line_bytes(first))
        index = [line_bytes(first) + b"\n"]
        set_folders: list[Path] = []
        for line_n, seq, fixture_name in zip(range(2, 5), range(1, 4), FIXTURES):
            record = json.loads((FIXTURE_DIR / fixture_name).read_text(encoding="utf-8"))
            record["run_id"] = RUN_ID
            record["evidence_id"] = f"{RUN_ID}.e{seq:04d}"
            record["seq"] = seq
            record["folder"] = f"e{seq:04d}_fixture"
            folder = sets_folder / f"physical-set-{seq}"
            folder.mkdir()
            image_bytes: list[bytes] = []
            for artifact in record["artifacts"]:
                role = artifact["role"]
                artifact["artifact_id"] = f"{record['evidence_id']}.{ROLE_SLUGS[role]}"
                file_name = f"e{seq:04d}.{ROLE_SLUGS[role]}.png"
                payload = f"synthetic PNG bytes {seq} {role}".encode("ascii")
                artifact["file"] = file_name
                artifact["byte_size"] = len(payload)
                artifact["sha256"] = hash_bytes(payload)
                (folder / file_name).write_bytes(payload)
                image_bytes.append(payload)
            raw_set = json_bytes(record)
            (folder / "set.json").write_bytes(raw_set)
            saved_line = set_saved_line(record, line_n, previous)
            saved_line["set_sha256"] = hash_bytes(raw_set)
            line_raw = line_bytes(saved_line)
            index.append(line_raw + b"\n")
            previous = hash_bytes(line_raw)
            set_folders.append(folder)
        (run_folder / "index.jsonl").write_bytes(b"".join(index))
        return run_folder, set_folders

    def rebuild_index(self, run_folder: Path, set_folders: list[Path]) -> None:
        run_raw = (run_folder / "run.json").read_bytes()
        run_hash = hash_bytes(run_raw)
        first = {
            "type": "run_started",
            "v": 1,
            "n": 1,
            "run_id": RUN_ID,
            "at_utc": UTC,
            "mono_ms": 0,
            "prev_sha256": run_hash,
            "run_json_sha256": run_hash,
        }
        lines = [line_bytes(first) + b"\n"]
        previous = hash_bytes(line_bytes(first))
        for line_n, folder in enumerate(set_folders, start=2):
            record = json.loads((folder / "set.json").read_text(encoding="utf-8"))
            raw_set = (folder / "set.json").read_bytes()
            saved = set_saved_line(record, line_n, previous)
            saved["set_sha256"] = hash_bytes(raw_set)
            raw_line = line_bytes(saved)
            lines.append(raw_line + b"\n")
            previous = hash_bytes(raw_line)
        (run_folder / "index.jsonl").write_bytes(b"".join(lines))

    def add_unindexed_set(self, run_folder: Path, seq: int = 4) -> Path:
        record = json.loads((FIXTURE_DIR / FIXTURES[0]).read_text(encoding="utf-8"))
        record["run_id"] = RUN_ID
        record["evidence_id"] = f"{RUN_ID}.e{seq:04d}"
        record["seq"] = seq
        record["folder"] = f"e{seq:04d}_unindexed"
        folder = run_folder / "sets" / f"extra-{seq}"
        folder.mkdir()
        for artifact in record["artifacts"]:
            role = artifact["role"]
            artifact["artifact_id"] = f"{record['evidence_id']}.{ROLE_SLUGS[role]}"
            file_name = f"e{seq:04d}.{ROLE_SLUGS[role]}.png"
            payload = f"extra synthetic bytes {seq} {role}".encode("ascii")
            artifact["file"] = file_name
            artifact["byte_size"] = len(payload)
            artifact["sha256"] = hash_bytes(payload)
            (folder / file_name).write_bytes(payload)
        (folder / "set.json").write_bytes(json_bytes(record))
        return folder

    def test_golden_set_saved_bytes_and_chain_hash_match_rust(self) -> None:
        run_hash = "a" * 64
        run_line = (
            '{"type":"run_started","v":1,"n":1,"run_id":"'
            + RUN_ID
            + '","at_utc":"'
            + UTC
            + '","mono_ms":0,"prev_sha256":"'
            + run_hash
            + '","run_json_sha256":"'
            + run_hash
            + '"}'
        ).encode("ascii")
        self.assertEqual(hash_bytes(run_line), FIRST_HASH)
        self.assertEqual(hash_bytes(GOLDEN_SET_SAVED), GOLDEN_SET_SAVED_SHA256)
        decoded = json.loads(GOLDEN_SET_SAVED)
        self.assertEqual(decoded["prev_sha256"], hash_bytes(run_line))
        self.assertEqual(
            GOLDEN_SET_SAVED,
            (
                '{"type":"set_saved","v":1,"n":2,"run_id":"'
                + RUN_ID
                + '","at_utc":"'
                + UTC
                + '","mono_ms":42,"prev_sha256":"'
                + FIRST_HASH
                + '","evidence_id":"'
                + RUN_ID
                + '.e0007","seq":7,"folder":"renamed-set","set_sha256":"'
                + ("b" * 64)
                + '","trigger":"manual","topology_class":"two_monitor_split","host_phase":"live","artifacts":3,"unavailable":0,"bytes":123,"skipped_since_last":{}}'
            ).encode("ascii"),
        )

    def test_three_fixture_records_verify_and_bad_or_unindexed_sets_are_reported(self) -> None:
        run_folder, set_folders = self.build_run()
        clean = uie.verify_run(run_folder)
        self.assertEqual(clean.status, "verified", clean.render_text())
        self.assertTrue(clean.exits_successfully(), clean.render_text())
        self.assertEqual([item.status for item in clean.set_results], ["verified"] * 3)

        extra = self.add_unindexed_set(run_folder)
        unindexed = uie.verify_run(run_folder)
        self.assertEqual(unindexed.status, "saved-not-indexed", unindexed.render_text())
        self.assertIn("saved-not-indexed", [item.status for item in unindexed.set_results])
        self.assertFalse(unindexed.exits_successfully())
        self.assertTrue(extra.is_dir())

        self.assertEqual(len(set_folders), 3)

    def test_partial_folder_is_informational_when_all_records_verify(self) -> None:
        run_folder, _ = self.build_run("partial-only")
        partial = run_folder / "sets" / "e0005_062500Z.partial"
        partial.mkdir()
        with_partial = uie.verify_run(run_folder)
        self.assertIn(partial.name, with_partial.partial_folders)
        self.assertTrue(with_partial.exits_successfully(), with_partial.render_text())

    def test_index_byte_flip_deleted_middle_line_and_swapped_lines_break_the_chain(self) -> None:
        for damage in ("flip", "delete", "swap"):
            with self.subTest(damage=damage):
                run_folder, _ = self.build_run()
                index_path = run_folder / "index.jsonl"
                lines = index_path.read_bytes().splitlines(keepends=True)
                if damage == "flip":
                    lines[0] = lines[0].replace(b'"mono_ms":0', b'"mono_ms":1', 1)
                elif damage == "delete":
                    del lines[2]
                else:
                    lines[1], lines[2] = lines[2], lines[1]
                index_path.write_bytes(b"".join(lines))
                result = uie.verify_run(run_folder)
                self.assertTrue(result.status.startswith("chain broken at line"), result.render_text())

    def test_truncated_tail_is_reported_and_complete_json_without_lf_is_valid(self) -> None:
        run_folder, _ = self.build_run()
        index_path = run_folder / "index.jsonl"
        original = index_path.read_bytes()
        index_path.write_bytes(original + b'{"type":"set_saved"')
        truncated = uie.verify_run(run_folder)
        self.assertEqual(truncated.truncated_tail_line, 5)
        self.assertEqual(truncated.status, "verified", truncated.render_text())
        self.assertFalse(truncated.exits_successfully(), truncated.render_text())
        self.assertIn("invalid final tail", truncated.detail)

        index_path.write_bytes(original.rstrip(b"\n"))
        no_lf = uie.verify_run(run_folder)
        self.assertEqual(no_lf.status, "verified", no_lf.render_text())
        self.assertEqual(len(no_lf.valid_lines), 4)

    def test_modified_set_json_and_wrong_set_run_id_fail_integrity(self) -> None:
        run_folder, folders = self.build_run()
        record_path = folders[0] / "set.json"
        record = json.loads(record_path.read_text(encoding="utf-8"))
        record["privacy"] += " changed"
        record_path.write_bytes(json_bytes(record))
        result = uie.verify_run(run_folder)
        self.assertEqual(result.set_results[0].status, "hash mismatch", result.render_text())

        run_folder, folders = self.build_run()
        record_path = folders[1] / "set.json"
        record = json.loads(record_path.read_text(encoding="utf-8"))
        record["run_id"] = "20261221T061958Z-uie-7c1a92fc6-k3f9q"
        record_path.write_bytes(json_bytes(record))
        self.rebuild_index(run_folder, folders)
        wrong_run = uie.verify_run(run_folder)
        self.assertEqual(wrong_run.set_results[1].status, "hash mismatch", wrong_run.render_text())

    def test_modified_and_missing_images_and_missing_set_folder_fail(self) -> None:
        run_folder, folders = self.build_run()
        image = next(path for path in folders[0].iterdir() if path.name != "set.json")
        image.write_bytes(image.read_bytes() + b"modified")
        modified = uie.verify_run(run_folder)
        self.assertEqual(modified.set_results[0].status, "hash mismatch", modified.render_text())

        run_folder, folders = self.build_run()
        image = next(path for path in folders[1].iterdir() if path.name != "set.json")
        image.unlink()
        missing_image = uie.verify_run(run_folder)
        self.assertEqual(missing_image.set_results[1].status, "missing file", missing_image.render_text())

        run_folder, folders = self.build_run()
        shutil.rmtree(folders[2])
        missing_set = uie.verify_run(run_folder)
        third_id = f"{RUN_ID}.e0003"
        third = next(item for item in missing_set.set_results if item.evidence_id == third_id)
        self.assertEqual(third.status, "missing file", missing_set.render_text())

    def test_renamed_set_folder_and_image_files_are_found_by_content_and_hash(self) -> None:
        run_folder, folders = self.build_run()
        old_folder = folders[0]
        renamed_folder = old_folder.with_name("arbitrary-safe-folder")
        old_folder.rename(renamed_folder)
        for index, image in enumerate(path for path in renamed_folder.iterdir() if path.name != "set.json"):
            image.rename(renamed_folder / f"renamed-image-{index}.png")
        result = uie.verify_run(run_folder)
        self.assertEqual(result.status, "verified", result.render_text())
        self.assertEqual(result.set_results[0].evidence_id, f"{RUN_ID}.e0001")
        self.assertEqual(result.set_results[0].status, "verified", result.render_text())

    def test_unsafe_artifact_names_fail_without_opening_any_path_outside_the_run(self) -> None:
        unsafe_names = ("..\\x", "/etc/x", "C:\\x", "CON")
        sentinel = self.temp / "outside-sentinel"
        sentinel.write_bytes(b"must not be opened or changed")
        before = sentinel.read_bytes()
        for unsafe in unsafe_names:
            with self.subTest(file=unsafe):
                run_folder, folders = self.build_run()
                set_path = folders[0] / "set.json"
                record = json.loads(set_path.read_text(encoding="utf-8"))
                record["artifacts"][0]["file"] = unsafe
                set_path.write_bytes(json_bytes(record))
                self.rebuild_index(run_folder, folders)
                original_open = uie._open_regular_file
                opened: list[Path] = []

                def guarded_open(path: Path, root: Path | None = None):
                    resolved = path.absolute()
                    try:
                        resolved.relative_to(run_folder.absolute())
                    except ValueError as exc:
                        raise AssertionError(f"attempted to open outside run folder: {path}") from exc
                    opened.append(resolved)
                    return original_open(path, root)

                with mock.patch.object(uie, "_open_regular_file", side_effect=guarded_open):
                    result = uie.verify_run(run_folder)
                self.assertEqual(result.set_results[0].status, "hash mismatch", result.render_text())
                self.assertIn("invalid set.json", result.set_results[0].detail)
                self.assertTrue(all(run_folder.absolute() in path.parents for path in opened))
                self.assertEqual(sentinel.read_bytes(), before)

    def test_deeply_nested_and_huge_integer_json_fail_without_tracebacks(self) -> None:
        payloads = {
            "deep nesting": b"[" * 100_000,
            "huge integer": b"1" + (b"0" * 4_999),
        }
        for target_kind in ("index", "run", "set"):
            for payload_kind, payload in payloads.items():
                with self.subTest(target=target_kind, payload=payload_kind):
                    run_folder, folders = self.build_run()
                    if target_kind == "index":
                        index_path = run_folder / "index.jsonl"
                        index_path.write_bytes(index_path.read_bytes() + payload + b"\n")
                    elif target_kind == "run":
                        (run_folder / "run.json").write_bytes(payload)
                    else:
                        (folders[0] / "set.json").write_bytes(payload)

                    output, error = io.StringIO(), io.StringIO()
                    with contextlib.redirect_stdout(output), contextlib.redirect_stderr(error):
                        code = uie.main(["verify", str(run_folder)])
                    combined = output.getvalue() + error.getvalue()
                    self.assertEqual(code, 1, combined)
                    self.assertIn("SUMMARY:", output.getvalue())
                    self.assertNotIn("Traceback", combined)
                    if target_kind == "index":
                        self.assertIn("truncated tail", output.getvalue())
                    else:
                        self.assertIn("hash mismatch", output.getvalue())

    def test_path_component_check_rejects_fake_symlink_lstat(self) -> None:
        root = self.temp / "fake-run"
        symlink = root / "sets" / "jump"
        path = symlink / "set.json"
        calls: list[Path] = []

        def fake_lstat(candidate: str | Path) -> SimpleNamespace:
            component = Path(candidate)
            calls.append(component)
            mode = stat.S_IFLNK if component == symlink else stat.S_IFDIR
            return SimpleNamespace(st_mode=mode, st_file_attributes=0)

        with self.assertRaises(uie.IoSafetyError) as raised:
            uie._check_path_components(path, root, lstat=fake_lstat)
        self.assertIn("sets/jump", str(raised.exception).replace("\\", "/"))
        self.assertEqual(calls, [root, root / "sets", symlink])

    def test_verify_rejects_directory_symlink_to_matching_external_set(self) -> None:
        run_folder, set_folders = self.build_run()
        linked_folder = set_folders[0]
        outside_folder = self.temp / "outside-set"
        shutil.copytree(linked_folder, outside_folder)
        record = json.loads((outside_folder / "set.json").read_text(encoding="utf-8"))
        artifact = record["artifacts"][0]
        sentinel = outside_folder / artifact["file"]
        sentinel.rename(outside_folder / "sentinel-image.png")
        sentinel = outside_folder / "sentinel-image.png"
        sentinel_bytes = sentinel.read_bytes()
        self.assertEqual(len(sentinel_bytes), artifact["byte_size"])
        self.assertEqual(hash_bytes(sentinel_bytes), artifact["sha256"])

        shutil.rmtree(linked_folder)
        try:
            linked_folder.symlink_to(outside_folder, target_is_directory=True)
        except (OSError, NotImplementedError) as exc:
            # A directory junction needs no privilege on Windows; try it before giving up.
            made = False
            if os.name == "nt":
                made = (
                    subprocess.run(
                        ["cmd", "/c", "mklink", "/J", str(linked_folder), str(outside_folder)],
                        capture_output=True,
                        check=False,
                    ).returncode
                    == 0
                )
            if not made:
                self.skipTest(f"this machine cannot create a directory symlink or junction: {exc}")

        result = uie.verify_run(run_folder)
        self.assertFalse(result.exits_successfully(), result.render_text())
        self.assertNotEqual(result.status, "verified", result.render_text())
        self.assertIn("unsafe path sets/physical-set-1", result.render_text())

    def test_pack_success_copies_verified_prefix_and_lists_copied_hashes(self) -> None:
        run_folder, set_folders = self.build_run()
        evidence_root = self.temp / "evidence-root"
        runs_folder = evidence_root / "runs"
        runs_folder.mkdir(parents=True)
        managed_run = runs_folder / RUN_ID
        run_folder.rename(managed_run)
        run_folder = managed_run
        set_folders = [run_folder / "sets" / path.name for path in set_folders]
        evidence_id = f"{RUN_ID}.e0002"
        output = self.temp / "packs"
        source_index = (run_folder / "index.jsonl").read_bytes()
        expected_prefix = b"".join(source_index.splitlines(keepends=True)[:3])
        code, text = uie.pack_evidence(evidence_id, evidence_root, output)
        self.assertEqual(code, 0, text)
        self.assertIn("Packed:", text)
        self.assertIn("Images are unredacted. Decide before this folder leaves the machine.", text)
        target = output / evidence_id
        self.assertEqual((target / "run.json").read_bytes(), (run_folder / "run.json").read_bytes())
        self.assertEqual((target / "index.jsonl").read_bytes(), expected_prefix)
        self.assertEqual((target / "set" / "set.json").read_bytes(), (set_folders[1] / "set.json").read_bytes())

        report = (target / "VERIFY.txt").read_text(encoding="utf-8")
        self.assertIn(f"Set SHA-256: {hash_bytes((set_folders[1] / 'set.json').read_bytes())}", report)
        hashes: dict[str, str] = {}
        for line in report.splitlines():
            if len(line) > 66 and line[64:66] == "  ":
                digest, name = line[:64], line[66:]
                hashes[name] = digest
        copied = [path for path in target.rglob("*") if path.is_file() and path.name != "VERIFY.txt"]
        actual = {path.relative_to(target).as_posix(): hash_bytes(path.read_bytes()) for path in copied}
        self.assertEqual(hashes, actual)
        self.assertEqual(hashes["index.jsonl"], hash_bytes(expected_prefix))

    def test_pack_refuses_git_worktree_damaged_prefix_and_existing_target(self) -> None:
        run_folder, _ = self.build_run()
        evidence_id = f"{RUN_ID}.e0001"

        git_root = self.temp / "git-worktree"
        (git_root / ".git").mkdir(parents=True)
        code, text = uie.pack_evidence(evidence_id, run_folder, git_root / "out")
        self.assertEqual(code, 2, text)
        self.assertIn("inside a git work tree", text)

        index_path = run_folder / "index.jsonl"
        original = index_path.read_bytes()
        index_path.write_bytes(original.replace(b'"mono_ms":0', b'"mono_ms":1', 1))
        code, text = uie.pack_evidence(evidence_id, run_folder, self.temp / "damaged-pack")
        self.assertEqual(code, 2, text)
        self.assertIn("not verified", text)
        index_path.write_bytes(original)

        out = self.temp / "existing-pack"
        (out / evidence_id).mkdir(parents=True)
        code, text = uie.pack_evidence(evidence_id, run_folder, out)
        self.assertEqual(code, 2, text)
        self.assertIn("already exists", text)

    def test_pack_refuses_damage_before_target_and_allows_only_verified_prefix(self) -> None:
        run_folder, _ = self.build_run()
        evidence_id = f"{RUN_ID}.e0002"
        index_path = run_folder / "index.jsonl"
        original = index_path.read_bytes()
        lines = original.splitlines(keepends=True)
        lines[0] = lines[0].replace(b'"mono_ms":0', b'"mono_ms":1', 1)
        index_path.write_bytes(b"".join(lines))
        code, text = uie.pack_evidence(evidence_id, run_folder, self.temp / "bad-prefix")
        self.assertEqual(code, 2, text)
        self.assertIn("not verified through", text)

    def test_verify_json_output_and_cli_exit_codes(self) -> None:
        run_folder, _ = self.build_run()
        output, error = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(error):
            code = uie.main(["verify", str(run_folder), "--json"])
        self.assertEqual(code, 0, error.getvalue())
        parsed = json.loads(output.getvalue())
        self.assertEqual(parsed["run"]["status"], "verified")
        self.assertIn("not a signature", parsed["message"])
        self.assertIn("SUMMARY:", uie.verify_run(run_folder).render_text())

        damaged = run_folder / "sets" / "physical-set-1" / "set.json"
        damaged.write_bytes(b"not json")
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            code = uie.main(["verify", str(run_folder)])
        self.assertEqual(code, 1)

    def test_tool_imports_only_standard_library_modules(self) -> None:
        source = (REPO_ROOT / "tools" / "lab_ui_evidence.py").read_text(encoding="utf-8")
        tree = ast.parse(source)
        imported: set[str] = set()
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                imported.update(alias.name.split(".", 1)[0] for alias in node.names)
            elif isinstance(node, ast.ImportFrom) and node.module:
                imported.add(node.module.split(".", 1)[0])
        standard_library = {
            "__future__", "argparse", "datetime", "dataclasses", "functools", "hashlib", "json",
            "os", "pathlib", "re", "shutil", "stat", "sys", "tempfile", "typing",
        }
        self.assertNotIn("jsonschema", imported)
        self.assertTrue(imported <= standard_library, sorted(imported - standard_library))


if __name__ == "__main__":
    unittest.main()
