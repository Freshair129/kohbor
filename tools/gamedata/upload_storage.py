"""Upload one game dataset run to Supabase Storage (stdlib only).

  python tools/gamedata/upload_storage.py RUN_DIR [--raw-run RAW_RUN_DIR] [--dry-run]

Buckets (created by the lead, see DATA-MODEL.md section 6):
  game-raw  (private): raw/<build>/<raw_run_id>/<path>, replay/<build>/<run_id>/<path>
  game-data (public) : assets/<sha256>.<ext>, datasets/<build>/<run_id>/<curated path>, datasets/index.json

Environment: SUPABASE_URL (project URL) and SUPABASE_SERVICE_KEY (never printed).
Uploads use x-upsert, so re-running is safe. Files whose remote copy already has the same
size are still re-sent (Storage has no cheap hash check); the run is small.
"""
from __future__ import annotations

import argparse
import json
import mimetypes
import os
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

RAW_BUCKET = "game-raw"
DATA_BUCKET = "game-data"


def plan(run_dir: Path, raw_run_dir: Path | None) -> list[tuple[str, str, Path]]:
    run = json.loads((run_dir / "run.json").read_text(encoding="utf-8"))
    build, run_id = str(run["build_id"]), run["run_id"]
    raw_dir = run_dir / "raw"
    if not raw_dir.is_dir():
        if raw_run_dir is None:
            ref = run_dir / "raw_ref.txt"
            if ref.is_file():
                raw_run_dir = Path(ref.read_text(encoding="utf-8").strip()).parent
        raw_dir = raw_run_dir / "raw" if raw_run_dir else None
    raw_run_id = raw_dir.parent.name if raw_dir else None
    out: list[tuple[str, str, Path]] = []
    if raw_dir and raw_dir.is_dir():
        for f in sorted(p for p in raw_dir.rglob("*") if p.is_file()):
            out.append((RAW_BUCKET, f"raw/{build}/{raw_run_id}/{f.relative_to(raw_dir).as_posix()}", f))
    rep = run_dir / "replay"
    if rep.is_dir():
        for f in sorted(p for p in rep.rglob("*") if p.is_file()):
            out.append((RAW_BUCKET, f"replay/{build}/{run_id}/{f.relative_to(rep).as_posix()}", f))
    assets = run_dir / "normalized" / "assets"
    if assets.is_dir():
        for f in sorted(p for p in assets.iterdir() if p.is_file()):
            out.append((DATA_BUCKET, f"assets/{f.name}", f))
    cur = run_dir / "curated"
    for f in sorted(p for p in cur.rglob("*") if p.is_file()):
        out.append((DATA_BUCKET, f"datasets/{build}/{run_id}/{f.relative_to(cur).as_posix()}", f))
    return out


def upload(base: str, key: str, bucket: str, path: str, file: Path) -> None:
    url = f"{base}/storage/v1/object/{bucket}/{urllib.parse.quote(path)}"
    ctype = mimetypes.guess_type(file.name)[0] or "application/octet-stream"
    req = urllib.request.Request(url, data=file.read_bytes(), method="POST", headers={
        "apikey": key, "Authorization": f"Bearer {key}", "Content-Type": ctype,
        "x-upsert": "true", "Cache-Control": "max-age=31536000" if path.startswith("assets/") else "max-age=300"})
    with urllib.request.urlopen(req, timeout=120) as r:
        r.read()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("run_dir", type=Path)
    ap.add_argument("--raw-run", type=Path)
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    items = plan(a.run_dir, a.raw_run)
    total = sum(f.stat().st_size for _, _, f in items)
    print(f"{len(items)} files, {total / 1e6:.1f} MB")
    if a.dry_run:
        for b, p, _ in items[:5]:
            print(" ", b, p)
        return 0
    base = os.environ.get("SUPABASE_URL", "").rstrip("/")
    key = os.environ.get("SUPABASE_SERVICE_KEY", "")
    if not base.startswith("https://") or not key:
        print("SUPABASE_URL and SUPABASE_SERVICE_KEY are required", file=sys.stderr)
        return 2
    failed = 0
    for i, (b, p, f) in enumerate(items, 1):
        try:
            upload(base, key, b, p, f)
        except urllib.error.HTTPError as e:
            failed += 1
            print(f"FAIL {b}/{p}: HTTP {e.code} {e.read()[:200]!r}", file=sys.stderr)
            if failed >= 3 and i <= 3:
                return 1
        if i % 50 == 0:
            print(f"  {i}/{len(items)}")
    index = {"builds": {}}
    run = json.loads((a.run_dir / "run.json").read_text(encoding="utf-8"))
    index["builds"][str(run["build_id"])] = {"run_id": run["run_id"], "patch_label": run.get("patch_label"),
                                             "patch_confidence": run.get("patch_confidence"),
                                             "path": f"datasets/{run['build_id']}/{run['run_id']}/"}
    tmp = a.run_dir / "index.upload.json"
    tmp.write_text(json.dumps(index, indent=1), encoding="utf-8")
    try:
        upload(base, key, DATA_BUCKET, "datasets/index.json", tmp)
    finally:
        tmp.unlink(missing_ok=True)
    print(f"uploaded {len(items) - failed}/{len(items)} files + datasets/index.json; failed {failed}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
