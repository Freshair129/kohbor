"""Check, and on request copy in, the game dataset text and image set that an installer carries.

The Tauri bundle ships everything under `apps/desktop/src-tauri/resources/gamedata/`. That folder
is git-ignored except for its README (Valve text and art, DEC-GAME-ASSETS-20261129), so a fresh
checkout holds no set and an installer built from it shows unit ids and placeholder portraits on
the Game Data page. This tool stops such a build (record
`docs/governance/records/2026-12-21-cr-gamedata-text-images.md`, section 8).

The set of one dataset build is the folder `b<build>/` that `tools/gamedata/build.py` publishes:
`manifest.json`, `gamedata-b<build>.text.json` and `images/`. The dataset build is the build of the
game dataset numbers file compiled into the app.

Checks, all local, no network:

- the set's manifest is for the dataset build, and names the numbers file compiled into the app
  with that file's SHA-256, so the set and the numbers come from the same pipeline run;
- every text and image file the manifest names is present with the SHA-256 the manifest gives;
- the text file is JSON for the dataset build and every image starts with the PNG signature;
- the resources folder holds nothing else, because every file in it is shipped.

`--copy-from` copies a published set into place first. It never overwrites and never deletes a
set that is already there.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sys
from pathlib import Path
from typing import Any

# The script's own folder, so the import also resolves under `python -I`.
sys.path.insert(0, str(Path(__file__).resolve().parent))

from release_common import ReleaseError, load_json, sha256_bytes, sha256_file  # noqa: E402


REPO_ROOT = Path(__file__).resolve().parents[2]
NUMBERS_PARENT = Path("apps") / "desktop" / "src" / "assets" / "game-data"
RESOURCES = Path("apps") / "desktop" / "src-tauri" / "resources" / "gamedata"
NUMBERS_NAME = re.compile(r"gamedata-b([1-9][0-9]{0,5})\.numbers\.json")
IMAGE_PATH = re.compile(r"images/[a-z0-9_]{1,160}\.png")
SHA256 = re.compile(r"[0-9a-f]{64}")
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
MANIFEST_NAME = "manifest.json"
README_NAME = "README.md"
# Refusal messages name at most this many files; the count is always given.
NAMED_IN_MESSAGE = 5


def dataset_numbers_file(repo_root: Path) -> Path:
    """The game dataset numbers file compiled into the app. Exactly one may exist."""
    found = sorted((repo_root / NUMBERS_PARENT).glob("*/gamedata-b*.numbers.json"))
    if len(found) != 1:
        raise ReleaseError(
            f"expected one game dataset numbers file under {NUMBERS_PARENT.as_posix()}, found {len(found)}"
        )
    return found[0]


def dataset_build(repo_root: Path) -> tuple[int, Path]:
    """The dataset build and the numbers file that states it."""
    numbers = dataset_numbers_file(repo_root)
    named = NUMBERS_NAME.fullmatch(numbers.name)
    build = load_json(numbers).get("build")
    if named is None or isinstance(build, bool) or not isinstance(build, int) or build != int(named.group(1)):
        raise ReleaseError(f"the numbers file name and its build member do not agree: {numbers.name}")
    return build, numbers


def text_name(build: int) -> str:
    return f"gamedata-b{build}.text.json"


def set_files(manifest: dict[str, Any], build: int, where: Path) -> dict[str, str]:
    """The text and image files a set manifest names: path inside the set folder to SHA-256."""
    if manifest.get("build") != build or isinstance(manifest.get("build"), bool):
        raise ReleaseError(f"the set manifest is not for dataset build {build}: {where}")
    files = manifest.get("files")
    if not isinstance(files, dict):
        raise ReleaseError(f"the set manifest has no files member: {where}")
    named: dict[str, str] = {}
    for key, digest in files.items():
        if not isinstance(key, str) or not key.startswith("text_images/"):
            continue
        path = key[len("text_images/") :]
        if path != text_name(build) and IMAGE_PATH.fullmatch(path) is None:
            raise ReleaseError(f"the set manifest names a file outside the set's layout: {key!r}")
        if not isinstance(digest, str) or SHA256.fullmatch(digest) is None:
            raise ReleaseError(f"the set manifest gives no lower-case SHA-256 for {key!r}")
        named[path] = digest
    if text_name(build) not in named:
        raise ReleaseError(f"the set manifest does not name {text_name(build)}: {where}")
    return named


def listed(paths: list[str]) -> str:
    shown = ", ".join(paths[:NAMED_IN_MESSAGE])
    more = len(paths) - NAMED_IN_MESSAGE
    return f"{len(paths)} ({shown}{f', and {more} more' if more > 0 else ''})"


def shipped_files(resources: Path) -> list[str]:
    """Every file under the resources folder, as a path relative to it."""
    found: list[str] = []
    for folder, _, names in os.walk(resources):
        for name in names:
            found.append((Path(folder) / name).relative_to(resources).as_posix())
    return sorted(found)


def check_set(repo_root: Path) -> dict[str, Any]:
    """Raise `ReleaseError` unless the installer would carry the complete set; else describe it."""
    build, numbers = dataset_build(repo_root)
    resources = repo_root / RESOURCES
    set_dir = resources / f"b{build}"
    if not set_dir.is_dir():
        raise ReleaseError(
            f"the text and image set of dataset build {build} is not in {RESOURCES.as_posix()}/b{build}; "
            f"copy a published set in with: python tools/release/check_gamedata_set.py --copy-from <folder b{build}>"
        )
    manifest_path = set_dir / MANIFEST_NAME
    manifest = load_json(manifest_path)
    named = set_files(manifest, build, manifest_path)

    numbers_key = f"numbers/{numbers.name}"
    files = manifest["files"]
    if files.get(numbers_key) != sha256_file(numbers):
        raise ReleaseError(
            "the set was not built by the pipeline run that built the numbers file compiled into the app "
            f"(SHA-256 of {numbers.name} differs from the set manifest)"
        )

    missing: list[str] = []
    changed: list[str] = []
    total = manifest_path.stat().st_size
    for path, digest in sorted(named.items()):
        target = set_dir / path
        if target.is_symlink() or not target.is_file():
            missing.append(path)
            continue
        try:
            data = target.read_bytes()
        except OSError as exc:
            raise ReleaseError(f"could not read {path}: {exc}") from exc
        if sha256_bytes(data) != digest:
            changed.append(path)
            continue
        total += len(data)
        if path == text_name(build):
            try:
                text = json.loads(data.decode("utf-8"))
            except (UnicodeError, json.JSONDecodeError) as exc:
                raise ReleaseError(f"{path} is not JSON: {exc}") from exc
            if not isinstance(text, dict) or text.get("build") != build:
                raise ReleaseError(f"{path} is not for dataset build {build}")
        elif not data.startswith(PNG_SIGNATURE):
            raise ReleaseError(f"{path} is not a PNG file")
    if missing:
        raise ReleaseError(f"files of the set are missing: {listed(missing)}")
    if changed:
        raise ReleaseError(f"files of the set differ from the SHA-256 in the set manifest: {listed(changed)}")

    allowed = {README_NAME, f"b{build}/{MANIFEST_NAME}", *(f"b{build}/{path}" for path in named)}
    extra = [path for path in shipped_files(resources) if path not in allowed]
    if extra:
        raise ReleaseError(
            f"files in {RESOURCES.as_posix()} would be shipped but the set manifest does not name them: {listed(extra)}"
        )

    run_id = manifest.get("run_id")
    tool_commit = manifest.get("tool_commit")
    return {
        "build": build,
        "files": len(named),
        "bytes": total,
        "manifest_sha256": sha256_file(manifest_path),
        "run_id": run_id if isinstance(run_id, str) else None,
        "tool_commit": tool_commit if isinstance(tool_commit, str) else None,
    }


def describe(report: dict[str, Any]) -> str:
    return (
        f"build {report['build']}, {report['files']} files, {report['bytes']} bytes, "
        f"manifest sha256 {report['manifest_sha256']}, run {report['run_id']}, tool commit {report['tool_commit']}"
    )


def copy_set(source: Path, repo_root: Path) -> Path:
    """Copy the manifest and the files it names from a published set folder into place."""
    build, _ = dataset_build(repo_root)
    resources = repo_root / RESOURCES
    set_dir = resources / f"b{build}"
    if set_dir.exists():
        raise ReleaseError(
            f"{RESOURCES.as_posix()}/b{build} already exists; this tool never overwrites or deletes a set. "
            "Run it without --copy-from to check the set that is there"
        )
    if not resources.is_dir():
        raise ReleaseError(f"the resources folder is missing: {RESOURCES.as_posix()}")
    if not source.is_dir():
        raise ReleaseError(f"--copy-from is not a folder: {source}")
    manifest_path = source / MANIFEST_NAME
    named = set_files(load_json(manifest_path), build, manifest_path)

    incoming = resources / f"b{build}.incoming-{os.getpid()}"
    try:
        incoming.mkdir()
        shutil.copyfile(manifest_path, incoming / MANIFEST_NAME)
        for path in sorted(named):
            origin = source / path
            if origin.is_symlink() or not origin.is_file():
                raise ReleaseError(f"the source set lacks a file its manifest names: {path}")
            target = incoming / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(origin, target)
        incoming.rename(set_dir)
    except OSError as exc:
        shutil.rmtree(incoming, ignore_errors=True)
        raise ReleaseError(f"could not copy the set: {exc}") from exc
    except ReleaseError:
        # Only the folder this call made is removed.
        shutil.rmtree(incoming, ignore_errors=True)
        raise
    return set_dir


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--copy-from",
        type=Path,
        help="a published set folder b<build> (manifest.json, the text file, images/) to copy in before the check",
    )
    args = parser.parse_args(argv)
    try:
        if args.copy_from is not None:
            copied = copy_set(args.copy_from, REPO_ROOT)
            print(f"copied: {copied}")
        print(f"GAMEDATA_SET: pass: {describe(check_set(REPO_ROOT))}")
        return 0
    except ReleaseError as exc:
        print(f"refusing: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
