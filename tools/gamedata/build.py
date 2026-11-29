#!/usr/bin/env python3
"""Kohbor game dataset pipeline (ELT), one run per game build. Standard library only (Python 3.14+ for zstd).

  python tools/gamedata/build.py run [--game DIR] [--out-root DIR] [--patch-label 7.42] [--publish]
  python tools/gamedata/build.py transform RUN_DIR      # re-run T on an existing raw layer into a new run

Layout: <out-root>/<build>/<run-id>/{raw,normalized,curated}/ plus run.json. Default out-root is
F:/kohbor-coord/datasets (outside git; override with KOHBOR_GAMEDATA_OUT). ``--publish`` copies the numbers bundle
into apps/desktop/src/assets/game-data/<patch>/ and the text+images profile into the gitignored
apps/desktop/src-tauri/resources/gamedata/b<build>/ . Nothing is written to the game folder.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import uuid
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import curate  # noqa: E402
import extract  # noqa: E402
import normalize  # noqa: E402

REPO = HERE.parents[1]
RULES = REPO / "apps/desktop/src/assets/game-data/7.42/rules.json"
DEFAULT_OUT = Path(os.environ.get("KOHBOR_GAMEDATA_OUT", "F:/kohbor-coord/datasets"))


def now() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def tool_commit() -> str:
    try:
        head = subprocess.run(["git", "-C", str(REPO), "rev-parse", "HEAD"], capture_output=True, text=True,
                              check=True).stdout.strip()
        dirty = subprocess.run(["git", "-C", str(REPO), "status", "--porcelain", "--", "tools/gamedata"],
                               capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"
    return head + ("+dirty" if dirty else "")


def load_rules() -> tuple[dict, str]:
    data = RULES.read_bytes()
    return json.loads(data.decode("utf-8")), hashlib.sha256(data).hexdigest()


def transform(run_dir: Path, raw_dir: Path, run: dict) -> dict:
    rules, rules_sha = load_rules()
    extract.verify_raw(raw_dir)
    counts = normalize.normalize(raw_dir, run_dir / "normalized", run, rules, curate.kinds_for(rules))
    manifest = curate.curate(run_dir / "normalized", run_dir / "curated", rules,
                             RULES.relative_to(REPO).as_posix(), rules_sha, run)
    run["finished_at"] = now()
    run["state"] = "review"
    run["normalized_counts"] = counts
    (run_dir / "run.json").write_text(json.dumps(run, indent=1), encoding="utf-8")
    return manifest


def new_run(build: int, patch_label: str, started: str) -> dict:
    return {"run_id": str(uuid.uuid4()), "build_id": build, "tool_commit": tool_commit(), "started_at": started,
            "finished_at": None, "state": "running", "patch_label": patch_label,
            "patch_label_source": "rules.json patch field (Kohbor); the game files carry only the build number",
            "patch_confidence": "unknown"}


def publish(run_dir: Path, manifest: dict) -> list[str]:
    build, patch = manifest["build"], manifest["patch"]
    curated = run_dir / "curated"
    numbers_target = REPO / "apps/desktop/src/assets/game-data" / patch / f"gamedata-b{build}.numbers.json"
    shutil.copyfile(curated / "numbers" / numbers_target.name, numbers_target)
    assets_target = REPO / "apps/desktop/src-tauri/resources/gamedata" / f"b{build}"
    shutil.copytree(curated / "text_images", assets_target, dirs_exist_ok=True)
    shutil.copyfile(curated / "manifest.json", assets_target / "manifest.json")
    return [str(numbers_target), str(assets_target)]


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    run_p = sub.add_parser("run")
    run_p.add_argument("--game", type=Path)
    run_p.add_argument("--out-root", type=Path, default=DEFAULT_OUT)
    run_p.add_argument("--patch-label", default=None, help="defaults to rules.json 'patch'")
    run_p.add_argument("--publish", action="store_true")
    tr_p = sub.add_parser("transform")
    tr_p.add_argument("run_dir", type=Path)
    tr_p.add_argument("--publish", action="store_true")
    args = parser.parse_args(argv)

    if args.cmd == "run":
        game = args.game or extract.locate_game()
        if game is None:
            print("Dota 2 install not found", file=sys.stderr)
            return 2
        rules, _ = load_rules()
        started = now()
        staging = args.out_root / "_staging" / uuid.uuid4().hex
        scope = curate.scope_ids(rules)

        def portrait_units(units_text: str) -> list[str]:
            names = {n for n, v in normalize.keyvalues.parse(units_text).object("DOTAUnits").entries
                     if isinstance(v, normalize.keyvalues.KvObject)}
            return sorted({curate.resolve(s, names) for s in scope} - {None})

        manifest = extract.extract(Path(game), staging / "raw", portrait_units)
        run = new_run(manifest["build"], args.patch_label or rules.get("patch"), started)
        run_dir = args.out_root / str(manifest["build"]) / run["run_id"]
        run_dir.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(staging), str(run_dir))
        try:
            (args.out_root / "_staging").rmdir()  # only if empty
        except OSError:
            pass
        run["raw_manifest_sha256"] = hashlib.sha256((run_dir / "raw/manifest.json").read_bytes()).hexdigest()
    else:
        run_dir = args.run_dir.resolve()
        old = json.loads((run_dir / "run.json").read_text(encoding="utf-8"))
        run = new_run(old["build_id"], old["patch_label"], now())
        run["transform_of"] = old["run_id"]
        run["raw_manifest_sha256"] = old["raw_manifest_sha256"]
        new_dir = run_dir.parent / run["run_id"]
        new_dir.mkdir()
        (new_dir / "raw_ref.txt").write_text(str(run_dir / "raw"), encoding="utf-8")
        raw = run_dir / "raw"
        manifest = transform(new_dir, raw, run)
        print(json.dumps({"run_id": run["run_id"], "run_dir": str(new_dir), **{k: manifest[k] for k in ("units", "abilities", "images", "counts")}}, indent=1))
        if args.publish:
            print("published:", publish(new_dir, manifest))
        return 0
    manifest = transform(run_dir, run_dir / "raw", run)
    print(json.dumps({"run_id": run["run_id"], "run_dir": str(run_dir), **{k: manifest[k] for k in ("units", "abilities", "images", "counts")}}, indent=1))
    if args.publish:
        print("published:", publish(run_dir, manifest))
    return 0


if __name__ == "__main__":
    sys.exit(main())
