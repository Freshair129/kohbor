"""Check that stable promotion reuses the candidate's exact signed bytes."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from release_common import (
    ReleaseError,
    candidate_metadata,
    compare_semver,
    sha256_bytes,
)

DEFAULT_COMPAT_RECORD = Path(__file__).resolve().with_name("release_compat.json")


def _is_int(value: object) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def check_recovery_target(
    record: object,
    current_version: str,
    current_data_version: int,
    target_version: str,
    target_installer_sha256: str | None = None,
) -> list[str]:
    """Return reasons a rollback/repair target must be refused (empty list: allowed).

    Rules (docs/operations/RUNBOOK.md Rollback; DGM-018): the target must be a retained
    approved release in the compatibility record; a lower version is never assumed
    acceptable (a new higher emergency version is the route); the data version in use
    must lie within the target's declared data-version range.
    """
    releases = record.get("releases") if isinstance(record, dict) else None
    if not isinstance(releases, list):
        return ["compatibility record is malformed: releases is not a list"]
    if not _is_int(current_data_version):
        return ["current data version is not a non-negative integer"]
    try:
        direction = compare_semver(target_version, current_version)
    except ReleaseError as exc:
        return [str(exc)]
    reasons: list[str] = []
    if direction < 0:
        reasons.append(
            f"downgrade to {target_version} from {current_version} refused: "
            "release a new higher emergency version instead"
        )
    entries = [r for r in releases if isinstance(r, dict) and r.get("version") == target_version]
    if not entries:
        reasons.append(f"target {target_version} is not a known approved release in the compatibility record")
        return reasons
    if len(entries) > 1:
        reasons.append(f"compatibility record is malformed: duplicate entry for {target_version}")
        return reasons
    entry = entries[0]
    low, high, sha = entry.get("min_compatible_data_version"), entry.get("data_version"), entry.get("installer_sha256")
    if not (_is_int(low) and _is_int(high) and low <= high and isinstance(sha, str) and sha):
        reasons.append(f"compatibility record entry for {target_version} is malformed")
        return reasons
    if target_installer_sha256 is None or target_installer_sha256 != sha:
        reasons.append(f"target installer SHA-256 does not match the approved record for {target_version}")
    if current_data_version < low:
        reasons.append(
            f"data version {current_data_version} is below the minimum compatible {low} for {target_version}"
        )
    if current_data_version > high:
        reasons.append(
            f"data version {current_data_version} is newer than {high}, the newest {target_version} declares"
        )
    return reasons


def check_promotion(candidate_dir: Path, stable_dir: Path) -> list[str]:
    candidate_dir = candidate_dir.resolve()
    stable_dir = stable_dir.resolve()
    metadata = candidate_metadata(candidate_dir)
    version = metadata["version"]
    reasons: list[str] = []
    for kind in ("installer", "signature"):
        name = metadata[f"{kind}_file"]
        candidate_file = candidate_dir / name
        stable_file = stable_dir / name
        if not stable_file.is_file():
            reasons.append(f"stable {kind} file is missing: {name}")
            continue
        if not candidate_file.is_file():
            reasons.append(f"candidate {kind} file is missing: {name}")

    candidate_manifest = candidate_dir / "latest.json"
    stable_manifest = stable_dir / "latest.json"
    if not candidate_manifest.is_file():
        reasons.append("candidate latest.json is missing")
    if not stable_manifest.is_file():
        reasons.append("stable latest.json is missing")
    required_paths = [
        candidate_dir / metadata["installer_file"],
        stable_dir / metadata["installer_file"],
        candidate_dir / metadata["signature_file"],
        stable_dir / metadata["signature_file"],
        candidate_manifest,
        stable_manifest,
    ]
    if any(not path.is_file() for path in required_paths):
        return reasons
    try:
        manifest_bytes = (required_paths[4].read_bytes(), required_paths[5].read_bytes())
        reasons = compare_promotion_bytes(
            version,
            required_paths[0].read_bytes(),
            required_paths[1].read_bytes(),
            required_paths[2].read_bytes(),
            required_paths[3].read_bytes(),
            *manifest_bytes,
        )
        if manifest_bytes[0] != manifest_bytes[1]:
            reasons.append("stable latest.json does not match candidate latest.json bytes")
        return reasons
    except OSError as exc:
        raise ReleaseError(f"could not read promotion artifacts: {exc}") from exc


def compare_promotion_bytes(
    version: str,
    candidate_installer: bytes,
    stable_installer: bytes,
    candidate_signature: bytes,
    stable_signature: bytes,
    candidate_manifest: bytes,
    stable_manifest: bytes,
) -> list[str]:
    reasons: list[str] = []
    if sha256_bytes(candidate_installer) != sha256_bytes(stable_installer):
        reasons.append("stable installer SHA-256 does not match candidate")
    if sha256_bytes(candidate_signature) != sha256_bytes(stable_signature):
        reasons.append("stable signature SHA-256 does not match candidate")
    for label, raw_manifest, raw_signature in (
        ("candidate", candidate_manifest, candidate_signature),
        ("stable", stable_manifest, stable_signature),
    ):
        try:
            manifest = json.loads(raw_manifest.decode("utf-8"))
        except (UnicodeError, json.JSONDecodeError):
            reasons.append(f"{label} latest.json is not valid UTF-8 JSON")
            continue
        platforms = manifest.get("platforms") if isinstance(manifest, dict) else None
        windows = platforms.get("windows-x86_64") if isinstance(platforms, dict) else None
        signature = windows.get("signature") if isinstance(windows, dict) else None
        if not isinstance(manifest, dict) or manifest.get("version") != version:
            reasons.append(f"{label} latest.json version does not match the candidate")
        try:
            signature_matches = isinstance(signature, str) and signature.encode("utf-8") == raw_signature
        except UnicodeError:
            signature_matches = False
        if not signature_matches:
            reasons.append(f"{label} latest.json signature does not match the .sig file")
    return reasons


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate_dir", type=Path, nargs="?")
    parser.add_argument("stable_dir", type=Path, nargs="?")
    parser.add_argument("--recovery", action="store_true", help="check a rollback/repair target instead")
    parser.add_argument("--record", type=Path, default=DEFAULT_COMPAT_RECORD)
    parser.add_argument("--current-version")
    parser.add_argument("--current-data-version", type=int)
    parser.add_argument("--target-version")
    parser.add_argument("--target-installer", type=Path)
    args = parser.parse_args(argv)
    if args.recovery:
        need = (args.current_version, args.current_data_version, args.target_version, args.target_installer)
        if any(v is None for v in need):
            parser.error("--recovery needs --current-version, --current-data-version, --target-version, --target-installer")
        try:
            record = json.loads(args.record.read_text(encoding="utf-8"))
            digest = sha256_bytes(args.target_installer.read_bytes())
        except (OSError, UnicodeError, json.JSONDecodeError) as exc:
            print(f"recovery refused: could not read inputs: {exc}", file=sys.stderr)
            return 2
        reasons = check_recovery_target(
            record, args.current_version, args.current_data_version, args.target_version, digest
        )
        for reason in reasons:
            print(f"recovery refused: {reason}", file=sys.stderr)
        if reasons:
            return 1
        print("recovery check passed: target is approved, not a downgrade, and data-compatible")
        return 0
    if args.candidate_dir is None or args.stable_dir is None:
        parser.error("candidate_dir and stable_dir are required")
    try:
        reasons = check_promotion(args.candidate_dir, args.stable_dir)
    except ReleaseError as exc:
        print(f"promotion refused: {exc}", file=sys.stderr)
        return 2
    if reasons:
        for reason in reasons:
            print(f"promotion refused: {reason}", file=sys.stderr)
        return 1
    print("promotion check passed: installer and .sig SHA-256 match; latest.json signature matches .sig")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
