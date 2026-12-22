"""Stage, sign and upload one game-data set for one Dota build (UPDATE-006, UPDATE-007).

  python -I -B tools/gamedata/publish_set.py stage --build 7045 --sequence 1 --out DIR
        [--text FILE] [--numbers FILE] [--images DIR]
  python -I -B tools/gamedata/publish_set.py sign  --out DIR --secret-key FILE --build 7045 --sequence 1
  python -I -B tools/gamedata/publish_set.py upload --out DIR --build 7045 [--dry-run]

The layout is the one the app asks for (crates/kohbor-gamedata/src/sync.rs):
``v1/b<build>/manifest.json`` and, next to it, the files the manifest names.

- ``stage`` copies the files under their contract names, measures them and writes
  ``body.bin`` (the bytes the signature covers: the rule of contracts/game-data-manifest.schema.json)
  and ``manifest.unsigned.json``. It never reads a key.
- ``sign`` runs the ``minisign`` program, which asks for the key password on the terminal. The
  password and the secret key never pass through this script; it prints no key material. The
  trusted comment is ASCII (the contract rejects a tab, so the Tauri signer cannot be used).
- ``upload`` sends the folder to the public Storage bucket ``game-data`` with
  ``SUPABASE_URL`` and ``SUPABASE_SERVICE_KEY`` from the environment (never printed). Uploading
  is the owner's act. ``--dry-run`` lists what would be sent.

After ``sign``, check the folder with the app's own verifier before any upload:
  cargo run -p kohbor-gamedata --example verify_publish --offline -- DIR/v1/b<build> <build> <public key>

Standard library only. Evidence class: source/synthetic (tools/tests/test_gamedata_publish_set.py).
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

LAYOUT = "v1"
BUCKET = "game-data"
SCHEMA = "kohbor.game-data-manifest/1"
IMAGE_PREFIX = "images/"
IMAGE_SUFFIX = "__portrait_landscape.png"
UNIT_ID = re.compile(r"^[a-z0-9_]{1,96}$")
PNG_MAGIC = b"\x89PNG\r\n\x1a\n"
# The same numbers as crates/kohbor-gamedata/src/lib.rs; the Rust verifier is the authority.
MAX_BYTES = {"numbers": 256 * 1024, "text": 1024 * 1024, "image": 512 * 1024}
MAX_BUILD_BYTES = 8 * 1024 * 1024
MAX_FILES = 256
MAX_MANIFEST_BYTES = 64 * 1024


class PublishError(Exception):
    pass


def signed_body(value) -> str:
    """The signed-body rule: sorted keys, no whitespace, printable ASCII strings, plain integers."""
    if isinstance(value, dict):
        return "{" + ",".join(f"{signed_body(name)}:{signed_body(value[name])}" for name in sorted(value)) + "}"
    if isinstance(value, list):
        return "[" + ",".join(signed_body(item) for item in value) + "]"
    if isinstance(value, str):
        if not all(0x20 <= ord(char) <= 0x7E and char not in '"\\' for char in value):
            raise PublishError(f"string outside the signed-body rule: {value!r}")
        return f'"{value}"'
    if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
        return str(value)
    raise PublishError(f"value outside the signed-body rule: {value!r}")


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def utc_now() -> str:
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def entry_for(name: str, kind: str, data: bytes, build: int) -> dict:
    if len(data) > MAX_BYTES[kind]:
        raise PublishError(f"{name}: {len(data)} bytes is over the {MAX_BYTES[kind]}-byte cap of a {kind} file")
    if len(data) == 0:
        raise PublishError(f"{name}: empty file")
    if kind == "image" and not data.startswith(PNG_MAGIC):
        raise PublishError(f"{name}: not a PNG")
    if kind in ("text", "numbers"):
        try:
            value = json.loads(data.decode("utf-8"))
        except (UnicodeDecodeError, ValueError) as error:
            raise PublishError(f"{name}: not UTF-8 JSON ({error})") from error
        # The app rejects a file whose own `build` is not the manifest's build (FileOtherBuild).
        if not isinstance(value, dict) or value.get("build") != build or isinstance(value.get("build"), bool):
            raise PublishError(f"{name}: the file must be a JSON object whose \"build\" is {build}")
    return {"name": name, "kind": kind, "sha256": sha256_hex(data), "bytes": len(data)}


def image_name(path: Path) -> str:
    name = IMAGE_PREFIX + path.name
    unit = path.name[: -len(IMAGE_SUFFIX)] if path.name.endswith(IMAGE_SUFFIX) else ""
    if not UNIT_ID.match(unit):
        raise PublishError(f"{path.name}: an image must be named <unit id>{IMAGE_SUFFIX} (lower case, digits, underscore)")
    return name


def collect(build: int, text: Path | None, numbers: Path | None, images: Path | None) -> list[tuple[str, str, Path]]:
    """(contract name, kind, source path) for every input, in a stable order."""
    items: list[tuple[str, str, Path]] = []
    if text is not None:
        items.append((f"gamedata-b{build}.text.json", "text", text))
    if numbers is not None:
        items.append((f"cooldowns-b{build}.numbers.json", "numbers", numbers))
    if images is not None:
        pngs = sorted(images.glob("*.png"), key=lambda path: path.name)
        items.extend((image_name(path), "image", path) for path in pngs)
    if not items:
        raise PublishError("nothing to stage: give --text, --numbers or --images")
    return items


def build_dir(out: Path, build: int) -> Path:
    return out / LAYOUT / f"b{build}"


def stage(out: Path, build: int, sequence: int, text: Path | None, numbers: Path | None,
          images: Path | None, published_at: str | None = None) -> dict:
    if not 1 <= build <= 999_999 or not 1 <= sequence <= 2_147_483_647:
        raise PublishError("build or sequence out of range")
    items = collect(build, text, numbers, images)
    if len(items) > MAX_FILES:
        raise PublishError(f"{len(items)} files is over the {MAX_FILES}-file cap of one manifest")
    target = build_dir(out, build)
    if target.exists():
        raise PublishError(f"{target} already exists; a published sequence is never rewritten, use a new --out")
    files = []
    for name, kind, source in items:
        data = source.read_bytes()
        files.append(entry_for(name, kind, data, build))
        destination = target / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    total = sum(entry["bytes"] for entry in files)
    if total > MAX_BUILD_BYTES:
        raise PublishError(f"the files total {total} bytes, over the {MAX_BUILD_BYTES}-byte cap of one build")
    members = {
        "schema": SCHEMA,
        "build": build,
        "sequence": sequence,
        "published_at": published_at or utc_now(),
        "files": files,
    }
    body = signed_body(members).encode("ascii")
    (out / "body.bin").write_bytes(body)
    (out / "manifest.unsigned.json").write_text(json.dumps(members, indent=2, ensure_ascii=True) + "\n", encoding="utf-8")
    return members


def minisign_command(secret_key: Path, body: Path, signature: Path, comment: str, program: str = "minisign") -> list[str]:
    return [program, "-S", "-s", str(secret_key), "-m", str(body), "-x", str(signature), "-t", comment]


def sign(out: Path, build: int, sequence: int, secret_key: Path, program: str = "minisign", run=subprocess.run) -> Path:
    unsigned = out / "manifest.unsigned.json"
    body_file = out / "body.bin"
    members = json.loads(unsigned.read_text(encoding="utf-8"))
    if members.get("build") != build or members.get("sequence") != sequence:
        raise PublishError("build or sequence differs from the staged manifest")
    if signed_body(members).encode("ascii") != body_file.read_bytes():
        raise PublishError("body.bin does not match manifest.unsigned.json; stage again")
    if not secret_key.is_file():
        raise PublishError("the secret key file does not exist")
    if shutil.which(program) is None and run is subprocess.run:
        raise PublishError(f"{program} was not found; install minisign and run this in your own terminal")
    signature = out / "body.minisig"
    if signature.exists():
        signature.unlink()
    comment = f"build {build} sequence {sequence}"
    result = run(minisign_command(secret_key, body_file, signature, comment, program), check=False)
    if getattr(result, "returncode", 1) != 0 or not signature.is_file():
        raise PublishError("signing failed; nothing was written")
    text = signature.read_text(encoding="utf-8").replace("\r\n", "\n")
    manifest = dict(members)
    manifest["signature"] = {"format": "minisign", "minisig": text}
    raw = json.dumps(manifest, indent=2, ensure_ascii=True) + "\n"
    if len(raw.encode("ascii")) > MAX_MANIFEST_BYTES:
        raise PublishError("the signed manifest is over the 64 KiB manifest cap")
    path = build_dir(out, build) / "manifest.json"
    path.write_text(raw, encoding="ascii", newline="\n")
    return path


def upload_plan(out: Path, build: int) -> list[tuple[str, Path]]:
    root = build_dir(out, build)
    manifest = root / "manifest.json"
    if not manifest.is_file():
        raise PublishError("no signed manifest.json; run sign first")
    files = sorted(path for path in root.rglob("*") if path.is_file() and path != manifest)
    plan = [(f"{LAYOUT}/b{build}/{path.relative_to(root).as_posix()}", path) for path in files]
    # The manifest goes last: a client never sees a manifest whose files are not there yet.
    plan.append((f"{LAYOUT}/b{build}/manifest.json", manifest))
    return plan


def put(base: str, key: str, object_path: str, file: Path) -> None:
    quoted = urllib.parse.quote(object_path, safe="/")
    content_type = "application/json" if file.suffix == ".json" else "image/png"
    request = urllib.request.Request(
        f"{base}/storage/v1/object/{BUCKET}/{quoted}",
        data=file.read_bytes(),
        method="POST",
        headers={"Authorization": f"Bearer {key}", "apikey": key, "Content-Type": content_type, "x-upsert": "true"},
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        response.read()


def upload(out: Path, build: int, dry_run: bool, put_file=put) -> int:
    plan = upload_plan(out, build)
    if dry_run:
        for object_path, _ in plan:
            print(f"would upload {BUCKET}/{object_path}")
        print(f"{len(plan)} objects, nothing sent")
        return 0
    base = os.environ.get("SUPABASE_URL", "").rstrip("/")
    key = os.environ.get("SUPABASE_SERVICE_KEY", "")
    if not base.startswith("https://") or not key:
        raise PublishError("set SUPABASE_URL (https) and SUPABASE_SERVICE_KEY in the environment")
    failed = 0
    for object_path, file in plan:
        try:
            put_file(base, key, object_path, file)
        except (urllib.error.URLError, OSError) as error:
            failed += 1
            print(f"FAILED {object_path}: {type(error).__name__}", file=sys.stderr)
    print(f"uploaded {len(plan) - failed}/{len(plan)} objects")
    return 1 if failed else 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    st = sub.add_parser("stage")
    st.add_argument("--build", type=int, required=True)
    st.add_argument("--sequence", type=int, required=True)
    st.add_argument("--out", type=Path, required=True)
    st.add_argument("--text", type=Path)
    st.add_argument("--numbers", type=Path)
    st.add_argument("--images", type=Path)
    sg = sub.add_parser("sign")
    sg.add_argument("--out", type=Path, required=True)
    sg.add_argument("--build", type=int, required=True)
    sg.add_argument("--sequence", type=int, required=True)
    sg.add_argument("--secret-key", type=Path, required=True)
    up = sub.add_parser("upload")
    up.add_argument("--out", type=Path, required=True)
    up.add_argument("--build", type=int, required=True)
    up.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.command == "stage":
            members = stage(args.out, args.build, args.sequence, args.text, args.numbers, args.images)
            print(f"staged {len(members['files'])} files, {sum(f['bytes'] for f in members['files'])} bytes -> {build_dir(args.out, args.build)}")
            return 0
        if args.command == "sign":
            path = sign(args.out, args.build, args.sequence, args.secret_key)
            print(f"signed manifest written: {path}")
            return 0
        return upload(args.out, args.build, args.dry_run)
    except PublishError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
