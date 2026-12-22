#!/usr/bin/env python3
"""Write the signed test vectors of crates/kohbor-gamedata.

Usage: ``python -I -B tools/gamedata/manifest_test_vectors.py [--check]``.

The vectors are game-data manifests (contracts/game-data-manifest.schema.json) signed in the
minisign format with TEST keys. The test keys are derived from the fixed public seeds below,
so anyone can rebuild them: they protect nothing, the app trusts none of them, and they are
not the owner's data key. No key of the owner is read, made or stored by this tool.

The signature code is the reference Ed25519 of RFC 8032 section 6 in plain Python, so the
tool needs no package. It is slow and not constant-time: use it for test vectors only.
The output is deterministic; ``--check`` fails when the file on disk differs.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "crates" / "kohbor-gamedata" / "tests" / "vectors" / "manifest-vectors.json"

SCHEMA = "kohbor.game-data-manifest/1"
BUILD = 6997
SEQUENCE = 5
PUBLISHED_AT = "2026-12-21T00:00:00Z"

# --------------------------------------------------------------------------------------------
# Ed25519 (RFC 8032 section 6, reference code)

P = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
D = -121665 * pow(121666, P - 2, P) % P
SQRT_M1 = pow(2, (P - 1) // 4, P)


def _point_add(a, b):
    aa = (a[1] - a[0]) * (b[1] - b[0]) % P
    bb = (a[1] + a[0]) * (b[1] + b[0]) % P
    cc = 2 * a[3] * b[3] * D % P
    dd = 2 * a[2] * b[2] % P
    e, f, g, h = bb - aa, dd - cc, dd + cc, bb + aa
    return (e * f % P, g * h % P, f * g % P, e * h % P)


def _point_mul(scalar, point):
    result = (0, 1, 1, 0)
    while scalar > 0:
        if scalar & 1:
            result = _point_add(result, point)
        point = _point_add(point, point)
        scalar >>= 1
    return result


def _recover_x(y, sign):
    x2 = (y * y - 1) * pow(D * y * y + 1, P - 2, P) % P
    x = pow(x2, (P + 3) // 8, P)
    if (x * x - x2) % P != 0:
        x = x * SQRT_M1 % P
    if (x * x - x2) % P != 0:
        raise ValueError("no square root")
    if (x & 1) != sign:
        x = P - x
    return x


_GY = 4 * pow(5, P - 2, P) % P
_GX = _recover_x(_GY, 0)
BASE = (_GX, _GY, 1, _GX * _GY % P)


def _compress(point):
    z_inv = pow(point[2], P - 2, P)
    x = point[0] * z_inv % P
    y = point[1] * z_inv % P
    return int.to_bytes(y | ((x & 1) << 255), 32, "little")


def _expand(seed: bytes):
    digest = hashlib.sha512(seed).digest()
    scalar = int.from_bytes(digest[:32], "little")
    scalar &= (1 << 254) - 8
    scalar |= 1 << 254
    return scalar, digest[32:]


def ed25519_public(seed: bytes) -> bytes:
    scalar, _ = _expand(seed)
    return _compress(_point_mul(scalar, BASE))


def ed25519_sign(seed: bytes, message: bytes) -> bytes:
    scalar, prefix = _expand(seed)
    public = _compress(_point_mul(scalar, BASE))
    r = int.from_bytes(hashlib.sha512(prefix + message).digest(), "little") % L
    r_point = _compress(_point_mul(r, BASE))
    h = int.from_bytes(hashlib.sha512(r_point + public + message).digest(), "little") % L
    s = (r + h * scalar) % L
    return r_point + int.to_bytes(s, 32, "little")


def _self_check() -> None:
    """RFC 8032 section 7.1, test 1 and test 2."""
    seed = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    assert ed25519_public(seed).hex() == "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    assert ed25519_sign(seed, b"").hex() == (
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    )
    seed = bytes.fromhex("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb")
    assert ed25519_sign(seed, b"\x72").hex() == (
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da"
        "085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"
    )


# --------------------------------------------------------------------------------------------
# minisign format


class TestKey:
    """A minisign key pair derived from a public seed text. Not a trust root."""

    def __init__(self, label: str, key_id: bytes | None = None) -> None:
        self.seed = hashlib.sha256(label.encode("ascii")).digest()
        self.public = ed25519_public(self.seed)
        self.key_id = key_id or hashlib.sha256(b"key id of " + label.encode("ascii")).digest()[:8]

    def public_base64(self) -> str:
        return base64.b64encode(b"Ed" + self.key_id + self.public).decode("ascii")

    def minisig(self, message: bytes, trusted_comment: str, prehashed: bool = True) -> str:
        if prehashed:
            signature = ed25519_sign(self.seed, hashlib.blake2b(message, digest_size=64).digest())
            algorithm = b"ED"
        else:
            signature = ed25519_sign(self.seed, message)
            algorithm = b"Ed"
        global_signature = ed25519_sign(self.seed, signature + trusted_comment.encode("ascii"))
        return (
            "untrusted comment: Kohbor game-data TEST key, not a trust root\n"
            + base64.b64encode(algorithm + self.key_id + signature).decode("ascii")
            + "\ntrusted comment: "
            + trusted_comment
            + "\n"
            + base64.b64encode(global_signature).decode("ascii")
            + "\n"
        )


# --------------------------------------------------------------------------------------------
# Signed body (the rule of contracts/game-data-manifest.schema.json)


def signed_body(value) -> str:
    if isinstance(value, dict):
        return "{" + ",".join(f"{signed_body(name)}:{signed_body(value[name])}" for name in sorted(value)) + "}"
    if isinstance(value, list):
        return "[" + ",".join(signed_body(item) for item in value) + "]"
    if isinstance(value, str):
        if not all(0x20 <= ord(char) <= 0x7E and char not in '"\\' for char in value):
            raise ValueError(f"string outside the signed-body rule: {value!r}")
        return f'"{value}"'
    if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
        return str(value)
    raise ValueError(f"value outside the signed-body rule: {value!r}")


def sign_manifest(members: dict, key: TestKey, prehashed: bool = True) -> str:
    body = signed_body(members).encode("ascii")
    manifest = dict(members)
    manifest["signature"] = {
        "format": "minisign",
        "minisig": key.minisig(body, f"build {members.get('build')} sequence {members.get('sequence')}", prehashed),
    }
    # Indented on purpose: the signature covers the signed body, not these bytes.
    return json.dumps(manifest, ensure_ascii=True, indent=2) + "\n"


# --------------------------------------------------------------------------------------------
# Cases


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


TEXT_FILE = b'{"build":6997,"units":{}}'
NUMBERS_FILE = b'{"build":6997,"heroes":[]}'
IMAGE_A = bytes([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) + b"synthetic image a"
IMAGE_B = bytes([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) + b"synthetic image b"
# A later publish of the same build, for the delivery-round tests: a new text file, one portrait
# unchanged, one changed, and one new unit whose portrait has the bytes of an existing one.
TEXT_NEXT = b'{"build":6997,"units":{"next":1}}'
IMAGE_C = bytes([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) + b"synthetic image c"
KOBOLD = "images/npc_dota_neutral_kobold__portrait_landscape.png"
ALPHA_WOLF = "images/npc_dota_neutral_alpha_wolf__portrait_landscape.png"
HARPY_SCOUT = "images/npc_dota_neutral_harpy_scout__portrait_landscape.png"
# A publish whose files have the size and SHA-256 the manifest gives and still fail their
# content check: a text file for another build, a portrait that is no PNG, a table that is no
# JSON object. One portrait is sound.
TEXT_OTHER_BUILD = b'{"build":6998,"units":{}}'
NOT_A_PNG = b"GIF89a synthetic, not a png"
NUMBERS_NOT_AN_OBJECT = b"[6997]"


def entry(name: str, kind: str, data: bytes) -> dict:
    return {"name": name, "kind": kind, "sha256": sha(data), "bytes": len(data)}


def image(index: int, size: int = 20000) -> dict:
    return {
        "name": f"images/npc_dota_synthetic_{index}__portrait_landscape.png",
        "kind": "image",
        "sha256": sha(f"image {index}".encode("ascii")),
        "bytes": size,
    }


def base_files(build: int = BUILD) -> list[dict]:
    return [
        entry(f"gamedata-b{build}.text.json", "text", TEXT_FILE),
        entry("images/npc_dota_neutral_kobold__portrait_landscape.png", "image", IMAGE_A),
        entry("images/npc_dota_neutral_alpha_wolf__portrait_landscape.png", "image", IMAGE_B),
        entry(f"cooldowns-b{build}.numbers.json", "numbers", NUMBERS_FILE),
    ]


def next_files(build: int = BUILD) -> list[dict]:
    return [
        entry(f"gamedata-b{build}.text.json", "text", TEXT_NEXT),
        entry(KOBOLD, "image", IMAGE_A),
        entry(ALPHA_WOLF, "image", IMAGE_C),
        entry(HARPY_SCOUT, "image", IMAGE_A),
        entry(f"cooldowns-b{build}.numbers.json", "numbers", NUMBERS_FILE),
    ]


def broken_files(build: int = BUILD) -> list[dict]:
    return [
        entry(f"gamedata-b{build}.text.json", "text", TEXT_OTHER_BUILD),
        entry(KOBOLD, "image", NOT_A_PNG),
        entry(ALPHA_WOLF, "image", IMAGE_B),
        entry(f"cooldowns-b{build}.numbers.json", "numbers", NUMBERS_NOT_AN_OBJECT),
    ]


def base_members(**changes) -> dict:
    members = {
        "schema": SCHEMA,
        "build": BUILD,
        "sequence": SEQUENCE,
        "published_at": PUBLISHED_AT,
        "files": base_files(),
    }
    members.update(changes)
    return members


def with_file(index: int, **changes) -> dict:
    files = base_files()
    files[index] = {**files[index], **changes}
    return base_members(files=files)


def with_first_file(**changes) -> dict:
    return with_file(0, **changes)


def image_named(unit_id: str) -> dict:
    return with_file(1, name=f"images/{unit_id}__portrait_landscape.png")


def build_vectors() -> dict:
    key = TestKey("Kohbor game-data TEST key 1, not a trust root")
    other = TestKey("Kohbor game-data TEST key 2, not a trust root")
    impostor = TestKey("Kohbor game-data TEST key 3, not a trust root", key_id=key.key_id)

    cases: list[dict] = []

    def case(name, members, expect, requested_build=BUILD, cached_sequence=None, signer=key, prehashed=True):
        cases.append({
            "name": name,
            "requested_build": requested_build,
            "cached_sequence": cached_sequence,
            "expect": expect,
            "manifest": sign_manifest(members, signer, prehashed),
        })

    without_published = base_members()
    del without_published["published_at"]
    extra_file_member = base_files()
    extra_file_member[1] = {**extra_file_member[1], "note": "x"}
    missing_file_member = base_files()
    del missing_file_member[1]["bytes"]
    duplicate = base_files() + [base_files()[1]]

    case("valid", base_members(), "ok")
    case("valid_no_cache_first_sequence", base_members(sequence=1), "ok")
    case("valid_same_sequence_as_cache", base_members(), "ok", cached_sequence=SEQUENCE)
    case("valid_higher_sequence_than_cache", base_members(), "ok", cached_sequence=SEQUENCE - 1)
    case("valid_256_files", base_members(files=[image(index) for index in range(256)]), "ok")
    case("valid_total_at_cap", base_members(files=[image(index, 524288) for index in range(16)]), "ok")
    case("valid_build_lowest", base_members(build=1, files=base_files(1)), "ok", requested_build=1)
    case("valid_build_highest", base_members(build=999999, files=base_files(999999)), "ok", requested_build=999999)
    case("valid_sequence_highest", base_members(sequence=2147483647), "ok")
    case("valid_text_at_cap", with_file(0, bytes=1048576), "ok")
    case("valid_numbers_at_cap", with_file(3, bytes=262144), "ok")
    case("valid_image_at_cap", with_file(1, bytes=524288), "ok")
    case("lower_sequence_than_cache", base_members(), "lower_sequence", cached_sequence=SEQUENCE + 1)
    case("other_build_requested", base_members(), "other_build", requested_build=7041)
    case("other_build_before_lower_sequence", base_members(), "other_build", requested_build=7041, cached_sequence=SEQUENCE + 1)
    case("signed_by_unknown_key", base_members(), "unknown_key", signer=other)
    case("signed_by_wrong_key_with_known_id", base_members(), "bad_signature", signer=impostor)
    case("legacy_signature_not_prehashed", base_members(), "bad_signature", prehashed=False)

    case("unknown_member", base_members(note="x"), "manifest_contract")
    case("missing_member", without_published, "manifest_contract")
    case("wrong_schema", base_members(schema="kohbor.game-data-manifest/2"), "manifest_contract")
    case("build_zero", base_members(build=0), "manifest_contract", requested_build=0)
    case("build_above_range", base_members(build=1000000), "manifest_contract", requested_build=1000000)
    case("build_as_string", base_members(build="6997"), "manifest_contract")
    case("sequence_zero", base_members(sequence=0), "manifest_contract")
    case("sequence_above_range", base_members(sequence=2147483648), "manifest_contract")
    case("published_at_wrong_form", base_members(published_at="2026-12-21 00:00:00"), "manifest_contract")
    case("published_at_wrong_end", base_members(published_at="2026-12-21T00:00:00+"), "manifest_contract")
    case("published_at_letter", base_members(published_at="2026-1a-21T00:00:00Z"), "manifest_contract")
    case("published_at_trailing", base_members(published_at="2026-12-21T00:00:00ZZ"), "manifest_contract")
    case("files_empty", base_members(files=[]), "manifest_contract")
    case("files_not_an_array", base_members(files="none"), "manifest_contract")
    case("files_257", base_members(files=[image(index) for index in range(257)]), "manifest_contract")

    case("file_extra_member", base_members(files=extra_file_member), "file_entry")
    case("file_missing_member", base_members(files=missing_file_member), "file_entry")
    case("file_not_an_object", base_members(files=["gamedata-b6997.text.json"]), "file_entry")
    case("file_unknown_kind", with_first_file(kind="audio"), "file_entry")
    case("file_name_of_another_kind", with_first_file(name="images/npc_dota_neutral_kobold__portrait_landscape.png"), "file_entry")
    case("file_name_of_another_build", with_first_file(name="gamedata-b7000.text.json"), "file_entry")
    case("file_name_with_folder", with_first_file(name="text/gamedata-b6997.text.json"), "file_entry")
    case("numbers_name_of_another_build", with_file(3, name="cooldowns-b7000.numbers.json"), "file_entry")
    case("numbers_entry_with_text_name", base_members(files=[{**base_files()[3], "name": "gamedata-b6997.text.json"}]), "file_entry")
    case("text_entry_with_numbers_name", base_members(files=[{**base_files()[0], "name": "cooldowns-b6997.numbers.json"}]), "file_entry")
    case("image_name_dash", image_named("npc-kobold"), "file_entry")
    case("image_name_space", image_named("npc kobold"), "file_entry")
    case("image_name_dot", image_named("npc.kobold"), "file_entry")
    case("image_name_colon", image_named("c:kobold"), "file_entry")
    case("image_name_nested", image_named("a/b"), "file_entry")
    case("image_name_traversal", with_first_file(kind="image", name="images/../x__portrait_landscape.png"), "file_entry")
    case("image_name_upper_case", with_first_file(kind="image", name="images/NPC_Kobold__portrait_landscape.png"), "file_entry")
    case("image_name_other_suffix", with_first_file(kind="image", name="images/npc_dota_neutral_kobold__portrait_selection.png"), "file_entry")
    case("image_name_empty_unit", with_first_file(kind="image", name="images/__portrait_landscape.png"), "file_entry")
    case("image_name_long_unit", with_first_file(kind="image", name="images/" + "a" * 97 + "__portrait_landscape.png"), "file_entry")
    case("sha256_upper_case", with_first_file(sha256=sha(TEXT_FILE).upper()), "file_entry")
    case("sha256_short", with_first_file(sha256=sha(TEXT_FILE)[:62]), "file_entry")
    case("bytes_zero", with_first_file(bytes=0), "file_entry")
    case("bytes_as_string", with_first_file(bytes="25"), "file_entry")
    case("text_above_cap", with_first_file(bytes=1048577), "file_entry")
    case("image_above_cap", base_members(files=[image(0, 524289)]), "file_entry")
    case("numbers_above_cap", base_members(files=[{**base_files()[3], "bytes": 262145}]), "file_entry")
    case("duplicate_file", base_members(files=duplicate), "duplicate_file")
    case("total_above_cap", base_members(files=[image(index, 524288) for index in range(16)] + [image(16, 1)]), "total_too_large")

    return {
        "note": "Synthetic. TEST keys derived from public seeds by tools/gamedata/manifest_test_vectors.py; "
                "the app trusts none of them and none is the owner's data key. Do not edit by hand.",
        "test_public_key": key.public_base64(),
        "other_test_public_key": other.public_base64(),
        "valid_signed_body": signed_body(base_members()),
        "files": {
            f"gamedata-b{BUILD}.text.json": TEXT_FILE.decode("ascii"),
            f"cooldowns-b{BUILD}.numbers.json": NUMBERS_FILE.decode("ascii"),
            "images/npc_dota_neutral_kobold__portrait_landscape.png": IMAGE_A.hex(),
            "images/npc_dota_neutral_alpha_wolf__portrait_landscape.png": IMAGE_B.hex(),
        },
        "next": {
            "manifest": sign_manifest(base_members(sequence=SEQUENCE + 1, files=next_files()), key),
            "files": {
                f"gamedata-b{BUILD}.text.json": TEXT_NEXT.decode("ascii"),
                f"cooldowns-b{BUILD}.numbers.json": NUMBERS_FILE.decode("ascii"),
                KOBOLD: IMAGE_A.hex(),
                ALPHA_WOLF: IMAGE_C.hex(),
                HARPY_SCOUT: IMAGE_A.hex(),
            },
        },
        "broken": {
            "manifest": sign_manifest(base_members(sequence=SEQUENCE + 2, files=broken_files()), key),
            "files": {
                f"gamedata-b{BUILD}.text.json": TEXT_OTHER_BUILD.decode("ascii"),
                f"cooldowns-b{BUILD}.numbers.json": NUMBERS_NOT_AN_OBJECT.decode("ascii"),
                KOBOLD: NOT_A_PNG.hex(),
                ALPHA_WOLF: IMAGE_B.hex(),
            },
        },
        "cases": cases,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="fail when the file on disk differs")
    args = parser.parse_args()

    _self_check()
    text = json.dumps(build_vectors(), ensure_ascii=True, indent=1) + "\n"
    if args.check:
        current = OUTPUT.read_text(encoding="utf-8") if OUTPUT.exists() else ""
        if current.replace("\r\n", "\n") != text:
            print(f"STALE: {OUTPUT.relative_to(ROOT)} differs from the generator output")
            return 1
        print(f"OK: {OUTPUT.relative_to(ROOT)} matches the generator output")
        return 0
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"Wrote {len(json.loads(text)['cases'])} cases to {OUTPUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
