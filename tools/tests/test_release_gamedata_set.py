from __future__ import annotations

import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch


RELEASE_TOOLS = Path(__file__).resolve().parents[1] / "release"
sys.path.insert(0, str(RELEASE_TOOLS))

import build_candidate  # noqa: E402
import check_gamedata_set as tool  # noqa: E402
from release_common import ReleaseError, sha256_bytes  # noqa: E402


REPO_ROOT = Path(__file__).resolve().parents[2]
BUILD = 6997
# Synthetic stand-ins: the PNG signature followed by filler, never game art.
PNG = b"\x89PNG\r\n\x1a\n" + b"synthetic test image"
IMAGES = ("unit_one__portrait_landscape.png", "unit_two__portrait_landscape.png", "unit_two__portrait_selection.png")


class Layout:
    """A throwaway repository layout with a numbers file and, when asked, a complete set."""

    def __init__(self, root: Path, build: int = BUILD) -> None:
        self.root = root
        self.build = build
        self.numbers = root / tool.NUMBERS_PARENT / "7.42" / f"gamedata-b{build}.numbers.json"
        self.numbers.parent.mkdir(parents=True)
        self.numbers.write_bytes(json.dumps({"build": build, "run_id": "synthetic-run"}).encode("utf-8"))
        self.resources = root / tool.RESOURCES
        self.resources.mkdir(parents=True)
        (self.resources / "README.md").write_text("not in git\n", encoding="utf-8")
        self.set_dir = self.resources / f"b{build}"

    def contents(self) -> dict[str, bytes]:
        files = {f"gamedata-b{self.build}.text.json": json.dumps({"build": self.build}).encode("utf-8")}
        files.update({f"images/{name}": PNG + name.encode("ascii") for name in IMAGES})
        return files

    def manifest(self, contents: dict[str, bytes]) -> dict:
        files = {f"numbers/{self.numbers.name}": sha256_bytes(self.numbers.read_bytes())}
        files.update({f"text_images/{path}": sha256_bytes(data) for path, data in contents.items()})
        return {"build": self.build, "run_id": "synthetic-run", "tool_commit": "0" * 40, "files": files}

    def write_set(self, target: Path, contents: dict[str, bytes] | None = None, manifest: dict | None = None) -> None:
        contents = self.contents() if contents is None else contents
        for path, data in contents.items():
            (target / path).parent.mkdir(parents=True, exist_ok=True)
            (target / path).write_bytes(data)
        manifest = self.manifest(contents) if manifest is None else manifest
        (target / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")


class GamedataSetTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = Path(tempfile.mkdtemp(prefix="kohbor-gamedata-set-"))
        self.addCleanup(shutil.rmtree, self.temp, True)
        self.layout = Layout(self.temp / "repo")

    def refusal(self) -> str:
        with self.assertRaises(ReleaseError) as raised:
            tool.check_set(self.layout.root)
        return str(raised.exception)

    def test_a_complete_set_passes_and_is_described(self) -> None:
        self.layout.write_set(self.layout.set_dir)
        report = tool.check_set(self.layout.root)
        contents = self.layout.contents()
        manifest_bytes = (self.layout.set_dir / "manifest.json").read_bytes()
        self.assertEqual(report["build"], BUILD)
        self.assertEqual(report["files"], len(contents))
        self.assertEqual(report["bytes"], sum(len(data) for data in contents.values()) + len(manifest_bytes))
        self.assertEqual(report["manifest_sha256"], sha256_bytes(manifest_bytes))
        self.assertEqual(report["run_id"], "synthetic-run")
        self.assertIn(f"build {BUILD}, {len(contents)} files", tool.describe(report))

    def test_a_checkout_without_the_set_is_refused_with_the_copy_command(self) -> None:
        message = self.refusal()
        self.assertIn(f"dataset build {BUILD}", message)
        self.assertIn("--copy-from", message)

    def test_a_missing_file_is_refused(self) -> None:
        self.layout.write_set(self.layout.set_dir)
        (self.layout.set_dir / "images" / IMAGES[0]).unlink()
        message = self.refusal()
        self.assertIn("missing: 1 (", message)
        self.assertIn(IMAGES[0], message)

    def test_a_changed_file_is_refused(self) -> None:
        self.layout.write_set(self.layout.set_dir)
        (self.layout.set_dir / "images" / IMAGES[1]).write_bytes(PNG + b"changed")
        message = self.refusal()
        self.assertIn("differ from the SHA-256", message)
        self.assertIn(IMAGES[1], message)

    def test_a_long_list_names_five_files_and_the_count(self) -> None:
        contents = self.layout.contents()
        contents.update({f"images/extra_{index}__portrait_landscape.png": PNG for index in range(8)})
        self.layout.write_set(self.layout.set_dir, contents)
        shutil.rmtree(self.layout.set_dir / "images")
        message = self.refusal()
        self.assertIn(f"missing: {len(contents) - 1} (", message)
        self.assertIn(f"and {len(contents) - 1 - tool.NAMED_IN_MESSAGE} more", message)

    def test_a_manifest_for_another_build_is_refused(self) -> None:
        manifest = self.layout.manifest(self.layout.contents())
        manifest["build"] = BUILD + 1
        self.layout.write_set(self.layout.set_dir, manifest=manifest)
        self.assertIn(f"not for dataset build {BUILD}", self.refusal())

    def test_a_set_of_another_pipeline_run_is_refused(self) -> None:
        self.layout.write_set(self.layout.set_dir)
        self.layout.numbers.write_bytes(json.dumps({"build": BUILD, "run_id": "another-run"}).encode("utf-8"))
        self.assertIn("pipeline run", self.refusal())

    def test_a_manifest_without_the_numbers_file_is_refused(self) -> None:
        manifest = self.layout.manifest(self.layout.contents())
        del manifest["files"][f"numbers/{self.layout.numbers.name}"]
        self.layout.write_set(self.layout.set_dir, manifest=manifest)
        self.assertIn("pipeline run", self.refusal())

    def test_a_text_file_for_another_build_is_refused(self) -> None:
        contents = self.layout.contents()
        contents[f"gamedata-b{BUILD}.text.json"] = json.dumps({"build": BUILD + 1}).encode("utf-8")
        self.layout.write_set(self.layout.set_dir, contents)
        self.assertIn("is not for dataset build", self.refusal())

    def test_a_text_file_that_is_not_json_is_refused(self) -> None:
        contents = self.layout.contents()
        contents[f"gamedata-b{BUILD}.text.json"] = b"{not json"
        self.layout.write_set(self.layout.set_dir, contents)
        self.assertIn("is not JSON", self.refusal())

    def test_an_image_that_is_not_a_png_is_refused(self) -> None:
        contents = self.layout.contents()
        contents[f"images/{IMAGES[0]}"] = b"GIF89a not a png"
        self.layout.write_set(self.layout.set_dir, contents)
        self.assertIn("is not a PNG file", self.refusal())

    def test_a_file_the_manifest_does_not_name_is_refused(self) -> None:
        self.layout.write_set(self.layout.set_dir)
        (self.layout.set_dir / "images" / "stray__portrait_landscape.png").write_bytes(PNG)
        other = self.layout.resources / f"b{BUILD + 1}"
        other.mkdir()
        (other / "manifest.json").write_text("{}", encoding="utf-8")
        message = self.refusal()
        self.assertIn("would be shipped", message)
        self.assertIn(f"b{BUILD}/images/stray__portrait_landscape.png", message)
        self.assertIn(f"b{BUILD + 1}/manifest.json", message)

    def test_manifest_paths_outside_the_layout_are_refused(self) -> None:
        for path in (
            "../outside.png",
            "images/../../outside.png",
            "images/sub/unit.png",
            "images/Unit.png",
            "images/unit.jpg",
            "other.json",
            f"gamedata-b{BUILD + 1}.text.json",
            "C:/outside.png",
        ):
            with self.subTest(path=path):
                manifest = self.layout.manifest(self.layout.contents())
                manifest["files"][f"text_images/{path}"] = "0" * 64
                with self.assertRaisesRegex(ReleaseError, "outside the set's layout"):
                    tool.set_files(manifest, BUILD, Path("manifest.json"))

    def test_manifest_members_of_the_wrong_form_are_refused(self) -> None:
        good = self.layout.manifest(self.layout.contents())
        text_key = f"text_images/gamedata-b{BUILD}.text.json"
        cases = {
            "no files member": {**good, "files": []},
            "no lower-case SHA-256": {**good, "files": {**good["files"], text_key: "A" * 64}},
            "does not name": {**good, "files": {k: v for k, v in good["files"].items() if k != text_key}},
            "not for dataset build": {**good, "build": True},
        }
        for expected, manifest in cases.items():
            with self.subTest(expected=expected), self.assertRaisesRegex(ReleaseError, expected):
                tool.set_files(manifest, BUILD, Path("manifest.json"))

    def test_a_manifest_that_is_not_json_is_refused(self) -> None:
        self.layout.write_set(self.layout.set_dir)
        (self.layout.set_dir / "manifest.json").write_text("[]", encoding="utf-8")
        self.assertIn("JSON root must be an object", self.refusal())

    def test_the_dataset_build_needs_exactly_one_agreeing_numbers_file(self) -> None:
        second = self.layout.numbers.with_name(f"gamedata-b{BUILD + 1}.numbers.json")
        second.write_text(json.dumps({"build": BUILD + 1}), encoding="utf-8")
        with self.assertRaisesRegex(ReleaseError, "found 2"):
            tool.dataset_build(self.layout.root)
        second.unlink()
        self.layout.numbers.write_text(json.dumps({"build": BUILD + 1}), encoding="utf-8")
        with self.assertRaisesRegex(ReleaseError, "do not agree"):
            tool.dataset_build(self.layout.root)
        self.layout.numbers.unlink()
        with self.assertRaisesRegex(ReleaseError, "found 0"):
            tool.dataset_build(self.layout.root)

    def test_copy_brings_in_the_named_files_only_and_the_set_then_passes(self) -> None:
        source = self.temp / "published" / f"b{BUILD}"
        self.layout.write_set(source)
        (source / "notes.txt").write_text("not named by the manifest", encoding="utf-8")
        copied = tool.copy_set(source, self.layout.root)
        self.assertEqual(copied, self.layout.set_dir)
        self.assertFalse((self.layout.set_dir / "notes.txt").exists())
        self.assertEqual(tool.check_set(self.layout.root)["files"], len(self.layout.contents()))
        self.assertTrue((source / "notes.txt").is_file(), "the source is left as it was")

    def test_copy_never_overwrites_a_set_that_is_there(self) -> None:
        source = self.temp / "published" / f"b{BUILD}"
        self.layout.write_set(source)
        self.layout.set_dir.mkdir()
        marker = self.layout.set_dir / "kept.txt"
        marker.write_text("kept", encoding="utf-8")
        with self.assertRaisesRegex(ReleaseError, "never overwrites or deletes"):
            tool.copy_set(source, self.layout.root)
        self.assertEqual(marker.read_text(encoding="utf-8"), "kept")

    def test_a_copy_that_fails_leaves_no_folder_behind(self) -> None:
        other_build = self.temp / "other" / f"b{BUILD + 1}"
        other_build.mkdir(parents=True)
        (other_build / "manifest.json").write_text(json.dumps({"build": BUILD + 1, "files": {}}), encoding="utf-8")
        incomplete = self.temp / "incomplete" / f"b{BUILD}"
        self.layout.write_set(incomplete)
        (incomplete / "images" / IMAGES[2]).unlink()
        for source, expected in (
            (other_build, "not for dataset build"),
            (incomplete, "lacks a file its manifest names"),
            (self.temp / "absent", "is not a folder"),
        ):
            with self.subTest(expected=expected):
                with self.assertRaisesRegex(ReleaseError, expected):
                    tool.copy_set(source, self.layout.root)
                self.assertEqual(sorted(os.listdir(self.layout.resources)), ["README.md"])

    def test_the_command_line_reports_pass_and_refusal(self) -> None:
        stdout, stderr = io.StringIO(), io.StringIO()
        with patch.object(tool, "REPO_ROOT", self.layout.root), redirect_stdout(stdout), redirect_stderr(stderr):
            self.assertEqual(tool.main([]), 2)
            source = self.temp / "published" / f"b{BUILD}"
            self.layout.write_set(source)
            self.assertEqual(tool.main(["--copy-from", str(source)]), 0)
            self.assertEqual(tool.main([]), 0)
        self.assertIn("refusing: ", stderr.getvalue())
        self.assertEqual(stdout.getvalue().count(f"GAMEDATA_SET: pass: build {BUILD}"), 2)


class CandidateBuildTests(unittest.TestCase):
    def test_the_candidate_build_stops_before_building_without_the_set(self) -> None:
        environment = {
            "TAURI_SIGNING_PRIVATE_KEY": "synthetic-key-value",
            "TAURI_SIGNING_PRIVATE_KEY_PASSWORD": "synthetic-password-value",
        }
        with (
            patch.object(build_candidate, "workspace_version", return_value="0.4.0-alpha.2"),
            patch.object(build_candidate, "require_clean_tree"),
            patch.object(build_candidate, "check_gamedata_set", side_effect=ReleaseError("the set is missing")),
            patch.dict(os.environ, environment, clear=False),
            patch.object(build_candidate.subprocess, "run") as run_build,
        ):
            with self.assertRaisesRegex(ReleaseError, "the set is missing"):
                build_candidate.perform_build(
                    Path(__file__),
                    Path("F:\\nonexistent\\candidate-output"),
                    "0.4.0-alpha.1",
                )
        run_build.assert_not_called()

    def test_the_dry_run_states_the_set_result_and_fails_without_the_set(self) -> None:
        for outcome, expected, passes in (
            ({"side_effect": ReleaseError("the set is missing")}, "GAMEDATA_SET: would refuse: the set is missing", False),
            (
                {"return_value": {"build": BUILD, "files": 3, "bytes": 9, "manifest_sha256": "0" * 64, "run_id": "r", "tool_commit": "c"}},
                f"GAMEDATA_SET: pass: build {BUILD}, 3 files, 9 bytes",
                True,
            ),
        ):
            with self.subTest(expected=expected):
                stdout = io.StringIO()
                with (
                    patch.object(build_candidate, "workspace_version", return_value="0.4.0-alpha.2"),
                    patch.object(build_candidate, "check_gamedata_set", **outcome),
                    redirect_stdout(stdout),
                ):
                    result = build_candidate.print_dry_run(
                        Path("F:\\fake\\tauri.cmd"), Path("F:\\fake\\out"), "0.4.0-alpha.1", REPO_ROOT
                    )
                self.assertIn("VERSION_GATE: pass", stdout.getvalue())
                self.assertIn(expected, stdout.getvalue())
                self.assertIs(result, passes)


class RepositoryPinTests(unittest.TestCase):
    def test_the_page_compiles_in_the_numbers_file_the_tool_reads(self) -> None:
        build, numbers = tool.dataset_build(REPO_ROOT)
        page = (REPO_ROOT / "apps" / "desktop" / "src" / "gamedata" / "GameDataPage.tsx").read_text(encoding="utf-8")
        imports = re.findall(r'from "\.\./assets/game-data/([^"]+\.numbers\.json)"', page)
        relative = numbers.relative_to(REPO_ROOT / tool.NUMBERS_PARENT).as_posix()
        self.assertEqual(imports, [relative])
        self.assertEqual(numbers.name, f"gamedata-b{build}.numbers.json")

    def test_the_bundle_ships_the_folder_the_tool_checks(self) -> None:
        config = json.loads((REPO_ROOT / "apps" / "desktop" / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
        self.assertEqual(config["bundle"]["resources"].get("resources/gamedata/"), "gamedata/")
        self.assertEqual(tool.RESOURCES.as_posix(), "apps/desktop/src-tauri/resources/gamedata")


if __name__ == "__main__":
    unittest.main()
