"""Recovery-route compatibility check (UPDATE-004 slice).

All records and hashes below are SYNTHETIC fixtures, not real releases.
Evidence class: synthetic only; no native or live evidence.
"""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

RELEASE_TOOLS = Path(__file__).resolve().parents[1] / "release"
sys.path.insert(0, str(RELEASE_TOOLS))

from promote_check import check_recovery_target  # noqa: E402

H1, H2, H3 = "a" * 64, "b" * 64, "c" * 64


def record() -> dict:
    # SYNTHETIC: versions and data versions are invented for the test.
    return {
        "record_version": 1,
        "releases": [
            {"version": "1.0.0", "installer_sha256": H1, "data_version": 1, "min_compatible_data_version": 1},
            {"version": "1.1.0", "installer_sha256": H2, "data_version": 2, "min_compatible_data_version": 1},
            {"version": "1.2.0", "installer_sha256": H3, "data_version": 3, "min_compatible_data_version": 3},
        ],
    }


class RecoveryTargetTests(unittest.TestCase):
    def check(self, current: str, data: int, target: str, sha: str | None = None, rec=None):
        return check_recovery_target(rec if rec is not None else record(), current, data, target, sha)

    def test_higher_compatible_emergency_version_passes(self) -> None:
        self.assertEqual(self.check("1.0.0", 1, "1.1.0", H2), [])

    def test_same_version_repair_passes_when_hash_matches(self) -> None:
        self.assertEqual(self.check("1.1.0", 2, "1.1.0", H2), [])

    def test_downgrade_is_refused_even_if_data_compatible(self) -> None:
        reasons = self.check("1.1.0", 2, "1.0.0", H1)
        self.assertTrue(any("downgrade" in r for r in reasons), reasons)

    def test_target_not_in_record_is_refused(self) -> None:
        reasons = self.check("1.0.0", 1, "9.9.9")
        self.assertTrue(any("not a known approved release" in r for r in reasons), reasons)

    def test_empty_record_refuses_everything(self) -> None:
        reasons = self.check("1.0.0", 1, "1.1.0", rec={"record_version": 1, "releases": []})
        self.assertTrue(reasons)

    def test_artifact_hash_mismatch_is_refused(self) -> None:
        reasons = self.check("1.0.0", 1, "1.1.0", H3)
        self.assertTrue(any("SHA-256" in r for r in reasons), reasons)

    def test_data_older_than_min_compatible_is_refused(self) -> None:
        reasons = self.check("1.0.0", 2, "1.2.0", H3)
        self.assertTrue(any("data version" in r and "below" in r for r in reasons), reasons)

    def test_data_newer_than_target_understands_is_refused(self) -> None:
        reasons = self.check("1.2.0", 3, "1.2.0", H3, rec=_with(data_version_of_target=2))
        self.assertTrue(any("newer" in r for r in reasons), reasons)

    def test_malformed_record_is_refused(self) -> None:
        bad = record()
        bad["releases"][1]["min_compatible_data_version"] = "one"
        reasons = self.check("1.0.0", 1, "1.1.0", H2, rec=bad)
        self.assertTrue(any("malformed" in r for r in reasons), reasons)

    def test_invalid_semver_is_refused(self) -> None:
        reasons = self.check("1.0.0", 1, "not-a-version")
        self.assertTrue(reasons)


def _with(data_version_of_target: int) -> dict:
    rec = record()
    rec["releases"][2]["data_version"] = data_version_of_target
    rec["releases"][2]["min_compatible_data_version"] = 1
    return rec


if __name__ == "__main__":
    unittest.main()
