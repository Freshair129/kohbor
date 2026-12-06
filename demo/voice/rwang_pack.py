"""DEMO ONLY: validation and staging logic for the rwang announcer pack (stdlib only).

The pack (synthetic voice rwang, INTERNAL DEMO ONLY, not for distribution, licence/provenance unresolved) and its audio live
outside git (F:\\kohbor-demo\\packs). This module never reads or writes the repository's contracts and never touches an
app data dir other than a demo run dir under the demo root. Installation into the media store needs the running app
(Packs page); this module only verifies and stages the file next to the DEMO data dir.
"""
import argparse
import hashlib
import io
import json
import os
import shutil
import sys
import wave
import zipfile
from pathlib import Path

REQUIRED_NOTICE = "INTERNAL DEMO ONLY"
NOTICE_PHRASES = ("synthetic voice rwang", "INTERNAL DEMO ONLY", "not for distribution", "licence/provenance unresolved")
MAX_ZIP_BYTES = 64 * 1024 * 1024


class PackError(Exception):
    pass


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def check_pack_hash(path, expected_sha256, expected_size=None):
    path = Path(path)
    if not path.is_file():
        raise PackError(f"pack file not found: {path}")
    size = path.stat().st_size
    if size > MAX_ZIP_BYTES:
        raise PackError("pack file is larger than the demo limit")
    if expected_size is not None and size != expected_size:
        raise PackError(f"pack size {size} != expected {expected_size}")
    actual = sha256_file(path)
    if actual != expected_sha256:
        raise PackError(f"pack sha256 {actual} != expected {expected_sha256}")
    return actual


def default_real_data_dirs():
    out = []
    for var in ("APPDATA", "LOCALAPPDATA"):
        base = os.environ.get(var)
        if base:
            out.append(Path(base) / "io.github.freshair129.kohbor")
    return out


def _inside(child, parent):
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def resolve_demo_data_dir(data_dir, demo_root, real_dirs=None):
    """Accept only an existing directory strictly inside <demo_root>/run. Never the owner's real app data dir."""
    data_dir = Path(data_dir)
    if not data_dir.is_absolute():
        raise PackError("data dir must be an absolute path")
    resolved = data_dir.resolve()
    run_root = (Path(demo_root) / "run").resolve()
    if resolved == run_root or not _inside(resolved, run_root):
        raise PackError(f"refused: {resolved} is not a demo run dir under {run_root}")
    for real in (real_dirs if real_dirs is not None else default_real_data_dirs()):
        real = Path(real).resolve()
        if resolved == real or _inside(resolved, real) or _inside(real, resolved):
            raise PackError("refused: that is the real app data dir")
    if not resolved.is_dir():
        raise PackError(f"demo data dir does not exist: {resolved}")
    return resolved


def check_mapping(mapping, catalog):
    notice = mapping.get("notice", "")
    for phrase in NOTICE_PHRASES:
        if phrase not in notice:
            raise PackError(f"mapping notice must contain '{phrase}'")
    pack = mapping.get("pack") or {}
    if not pack.get("file", "").endswith(".zip") or len(pack.get("sha256", "")) != 64:
        raise PackError("mapping pack file/sha256 missing")
    by_id = {e["id"]: e for e in catalog.get("events", [])}
    seen_events, seen_clips = set(), set()
    events = mapping.get("events")
    if not events:
        raise PackError("mapping has no events")
    for item in events:
        ev, clip, text = item.get("event_id"), item.get("clip_id"), item.get("text", "")
        entry = by_id.get(ev)
        if entry is None:
            raise PackError(f"unknown event id: {ev}")
        if entry.get("critical_media_required"):
            raise PackError(f"critical event {ev} needs owner authorization; not allowed in the demo pack")
        if entry.get("status") != "active" or not entry.get("media_mappable"):
            raise PackError(f"event {ev} is not active and mappable")
        if ev in seen_events:
            raise PackError(f"duplicate event {ev}")
        if not clip or clip in seen_clips:
            raise PackError(f"missing or duplicate clip id for {ev}")
        if not text.strip():
            raise PackError(f"empty text for {ev}")
        seen_events.add(ev)
        seen_clips.add(clip)
    for item in mapping.get("blocked_critical", []):
        entry = by_id.get(item.get("event_id"))
        if entry is None or not entry.get("critical_media_required"):
            raise PackError("blocked_critical must list critical events only")
        if item["event_id"] in seen_events:
            raise PackError("a blocked event is also in the pack")


def check_zip_matches_mapping(zip_path, mapping):
    try:
        z = zipfile.ZipFile(zip_path)
    except (zipfile.BadZipFile, OSError) as exc:
        raise PackError(f"not a readable zip: {exc}")
    with z:
        try:
            descriptor = json.loads(z.read("descriptor.json").decode("utf-8"))
        except (KeyError, ValueError) as exc:
            raise PackError(f"descriptor.json unreadable: {exc}")
        events = sorted(b["event_id"] for b in descriptor.get("bindings", []))
        want = sorted(e["event_id"] for e in mapping["events"])
        if events != want:
            raise PackError(f"pack events {events} differ from mapping {want}")
        description = (descriptor.get("presentation") or {}).get("description", "")
        if REQUIRED_NOTICE not in description:
            raise PackError("pack presentation.description must state INTERNAL DEMO ONLY")
        listed = {f["path"]: f for f in descriptor.get("files", [])}
        for binding in descriptor["bindings"]:
            for variant in binding["variants"]:
                path = variant["mixed_audio_path"]
                if path not in listed:
                    raise PackError(f"{path} not in files[]")
        for path, meta in listed.items():
            data = z.read(path)
            if sha256_bytes(data) != meta["sha256"] or len(data) != meta["size_bytes"]:
                raise PackError(f"payload digest/size mismatch: {path}")
            if meta.get("role") == "mixed_audio":
                try:
                    with wave.open(io.BytesIO(data)) as w:
                        profile = (w.getframerate(), w.getnchannels(), w.getsampwidth())
                except (wave.Error, EOFError) as exc:
                    raise PackError(f"{path} is not a readable WAV: {exc}")
                if profile != (48000, 1, 2):
                    raise PackError(f"{path} is not mono 48 kHz PCM16: {profile}")
    return {"events": events, "files": len(listed)}


def stage_pack(zip_path, mapping, catalog, data_dir, demo_root, real_dirs=None):
    """Verify everything first; only then copy the zip to <data_dir>/import. Idempotent."""
    check_mapping(mapping, catalog)
    dest_dir = resolve_demo_data_dir(data_dir, demo_root, real_dirs)
    pack = mapping["pack"]
    sha = check_pack_hash(zip_path, pack["sha256"], pack.get("size_bytes"))
    info = check_zip_matches_mapping(zip_path, mapping)
    target_dir = dest_dir / "import"
    target = target_dir / pack["file"]
    if target.is_file():
        if sha256_file(target) == sha:
            return {"action": "already-staged", "target": str(target), "sha256": sha, **info}
        action = "replaced-corrupt"
    else:
        action = "copied"
    target_dir.mkdir(parents=True, exist_ok=True)
    tmp = target.with_suffix(".part")
    shutil.copyfile(zip_path, tmp)
    os.replace(tmp, target)
    if sha256_file(target) != sha:
        raise PackError("staged copy does not match after copy")
    return {"action": action, "target": str(target), "sha256": sha, **info}


def main(argv=None):
    ap = argparse.ArgumentParser(description="DEMO ONLY: verify and stage the rwang announcer pack")
    ap.add_argument("--zip", required=True)
    ap.add_argument("--mapping", required=True)
    ap.add_argument("--catalog", required=True)
    ap.add_argument("--data-dir", required=True)
    ap.add_argument("--demo-root", required=True)
    args = ap.parse_args(argv)
    try:
        mapping = json.loads(Path(args.mapping).read_text(encoding="utf-8"))
        catalog = json.loads(Path(args.catalog).read_text(encoding="utf-8"))
        result = stage_pack(args.zip, mapping, catalog, args.data_dir, args.demo_root)
    except (PackError, OSError, ValueError, KeyError) as exc:
        print(f"REFUSED: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(result, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
