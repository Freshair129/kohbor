"""The everyday gate must accept what it always accepted; only --sprint-exit adds enforcement (owner decision 5, 2026-11-13)."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import gate  # noqa: E402


class SprintExitTests(unittest.TestCase):
    def test_everyday_gate_adds_no_enforcement(self) -> None:
        self.assertEqual(gate.sprint_exit_args(False), {"domains": [], "agents": [], "scope": []})

    def test_sprint_exit_enforces_exactly_the_three_checks_of_the_decision(self) -> None:
        extra = gate.sprint_exit_args(True)
        self.assertEqual(extra["domains"], ["--fail-on-stale"])
        self.assertEqual(extra["agents"], ["--enforce"])
        self.assertEqual(extra["scope"], ["--enforce", "--include-done"])

    def test_the_flag_is_off_by_default(self) -> None:
        with mock.patch.object(sys, "argv", ["gate.py", "--quick"]):
            self.assertFalse(gate.parse_args().sprint_exit)
        with mock.patch.object(sys, "argv", ["gate.py", "--quick", "--sprint-exit"]):
            self.assertTrue(gate.parse_args().sprint_exit)

    def test_run_records_stay_report_only_in_both_modes(self) -> None:
        source = (Path(gate.__file__)).read_text(encoding="utf-8")
        self.assertIn('"run_record.py"), "check"]', source)
        self.assertNotIn('"run_record.py"), "check", "--enforce"', source)


class ReleaseFeatureTests(unittest.TestCase):
    """The feature set of a release build is checked only on request: what the everyday gate accepts is the owner's decision."""

    FEATURES = "lab,updater,required-signin"

    def flags(self, *argv: str) -> object:
        with mock.patch.object(sys, "argv", ["gate.py", *argv]):
            return gate.parse_args()

    def test_the_everyday_gate_runs_the_same_rust_checks_as_before(self) -> None:
        self.assertFalse(self.flags().release_features)
        self.assertEqual(
            gate.cargo_build_checks(rust_lint=False, release_features=False),
            [("Rust clippy/check", gate.rust_lint_command()), ("Rust workspace tests", ["{tool:cargo}", "test", "--workspace"])],
        )
        self.assertEqual(
            gate.cargo_build_checks(rust_lint=True, release_features=False), [("Rust clippy/check", gate.rust_lint_command())]
        )

    def test_the_flag_adds_clippy_and_tests_with_the_release_features(self) -> None:
        self.assertTrue(self.flags("--release-features").release_features)
        extra = gate.cargo_build_checks(rust_lint=False, release_features=True)[2:]
        self.assertEqual(
            extra,
            [
                (
                    "Rust clippy (release features)",
                    ["{tool:cargo}", "clippy", "-p", "kohbor-desktop", "--all-targets", "--features", self.FEATURES, "--", "-D", "warnings"],
                ),
                ("Rust tests (release features)", ["{tool:cargo}", "test", "-p", "kohbor-desktop", "--lib", "--features", self.FEATURES]),
            ],
        )

    def test_the_flag_needs_a_mode_that_builds_and_tests(self) -> None:
        for mode in ("--quick", "--rust-lint"):
            with self.subTest(mode=mode), mock.patch("sys.stderr"), self.assertRaises(SystemExit):
                self.flags(mode, "--release-features")
        self.assertTrue(self.flags("--rust-only", "--release-features").release_features)

    def checks_run_by_main(self, *argv: str) -> list[tuple[str, list[str]]]:
        """Names and arguments of the checks main() starts, with every check replaced by a recorder."""
        started: list[tuple[str, list[str]]] = []

        def record(results: list, log_path: object, log: object, *, name: str, args: list[str], **_: object) -> None:
            started.append((name, args))

        with (
            tempfile.TemporaryDirectory() as temp,
            mock.patch.object(gate, "external_temp_dir", return_value=Path(temp)),
            mock.patch.object(sys, "argv", ["gate.py", "--rust-only", *argv]),
            mock.patch.object(gate, "run_check", record),
            mock.patch.object(gate, "cargo_target_dir", return_value=(Path("unused"), "")),
            mock.patch.object(gate, "cargo_lane_lock", lambda target: contextlib.nullcontext()),
            mock.patch.object(gate.shutil, "which", return_value="cargo"),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            gate.main()
        return started

    def test_main_passes_the_flag_on(self) -> None:
        for argv, on in (((), False), (("--release-features",), True)):
            with self.subTest(argv=argv):
                self.assertEqual(self.checks_run_by_main(*argv)[1:], gate.cargo_build_checks(rust_lint=False, release_features=on))

    def test_the_features_are_those_of_the_release_build(self) -> None:
        source = (Path(gate.__file__).parent / "release" / "build_candidate.py").read_text(encoding="utf-8")
        self.assertIn(f'"{self.FEATURES}"', source)
        self.assertEqual(gate.RELEASE_FEATURES, self.FEATURES)


if __name__ == "__main__":
    unittest.main()
