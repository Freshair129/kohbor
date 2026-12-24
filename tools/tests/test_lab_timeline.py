"""Synthetic tests for tools/lab_timeline.py. All files stay in temp dirs."""

from __future__ import annotations

import contextlib
import datetime as dt
import gzip
import hashlib
import io
import json
import os
import re
import shutil
import sqlite3
import sys
import tempfile
import unittest
import zlib
from pathlib import Path
from types import SimpleNamespace

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import lab_timeline as lt  # noqa: E402
import test_lab_ui_evidence as ui_fixtures  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
T0 = 1_797_747_780_000  # 2026-12-20T06:23:00Z, before the synthetic UI sets
END = 1_797_855_600_000  # after the last synthetic UI set
RUN = "20261220T062000Z-rec-7c1a92fc6-a1b2c"
CAPTURE = f"{RUN}.m01"
MATCH = "8000000001"
STEAM = "76561198000000001"
SECRETS = ("SECRETTOKEN", "PlayerNick", "OtherNick", "ChatText", STEAM, "99887766", "LogName", "winuser",
           "ReplayNick", "ReplayHeroName")
LIVE = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
PICK = "DOTA_GAMERULES_STATE_HERO_SELECTION"


def body(clock: int, state: str = LIVE, match_id: str | None = MATCH, **extra: object) -> dict:
    game = {"clock_time": clock, "game_state": state, "paused": False}
    if match_id is not None:
        game["matchid"] = match_id
    return {
        "provider": {"version": 48, "timestamp": clock},
        "map": game,
        "hero": {"name": "npc_dota_hero_lina", "level": 1},
        "player": {"team_name": "radiant", "gold": 600},
        **extra,
    }


def packet(seq: int, offset_ms: int, content: dict) -> str:
    return json.dumps({"seq": seq, "ts_utc_ms": T0 + offset_ms, "mono_ms": offset_ms, "body": content})


def log_line(offset_ms: int, module: str, event: str, fields: dict | None = None, msg: str = "prose") -> str:
    stamp = dt.datetime(1970, 1, 1) + dt.timedelta(milliseconds=T0 + offset_ms)
    return json.dumps({
        "ts": stamp.isoformat(timespec="milliseconds") + "Z", "level": "info", "module": module,
        "event": event, "msg": msg, "fields": fields or {}, "v": "test", "commit": "7c1a92fc6"})


BUILD = {"client_version": 6000, "server_version": 6000, "source_revision": 9000000,
         "version_date": "Dec 20 2026", "version_time": "10:00:00", "steam_build_id": 100}
FOOTER = {"ended_utc_ms": END, "stop_reason": "game_left", "packets_written": 3, "packets_dropped": 0,
          "dota_build_at_end": BUILD}


class TimelineTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = Path(tempfile.mkdtemp(prefix="lab-timeline-test-")).resolve()
        self.addCleanup(shutil.rmtree, self.temp, True)
        self.data = self.temp / "data"
        self.data.mkdir()
        self.db_path = self.data / "lab" / "match-recorder" / "kohbor-lab.db"

    # --- fixtures ---

    def write(self, relative: str, content: object) -> Path:
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(content, list):
            content = "".join(line + "\n" for line in content)
        elif not isinstance(content, str):
            content = json.dumps(content)
        path.write_bytes(content.encode("utf-8"))
        return path

    def record(self, packets: list[str] | str, capture_id: str = CAPTURE, footer: dict | None = FOOTER,
               header_changes: dict | None = None) -> None:
        folder = f"lab/match-recorder/matches/{capture_id}"
        header = {
            "schema": "kohbor.match-recording", "schema_version": 1, "capture_id": capture_id,
            "run_id": capture_id.rsplit(".", 1)[0], "ui_run_id": None, "started_utc_ms": T0,
            "started_mono_ms": 0,
            "kohbor_build": {"app_version": "0.1.0", "git_sha_short": "7c1a92fc6", "git_dirty": False,
                             "build_date": None, "profile": "debug", "features": {"lab": True, "demo": False},
                             "exe_sha256": "a" * 64},
            "dota_build": {"state": "read", **BUILD}, "os_build": None, **(header_changes or {}),
        }
        self.write(f"{folder}/header.json", header)
        self.write(f"{folder}/gsi.jsonl", packets)
        if footer is not None:
            self.write(f"{folder}/footer.json", footer)

    def log(self, *lines: str) -> None:
        self.write("logs/kohbor-20261220-062000.log", [log_line(-1000, "app", "started"), *lines])

    def ui_run(self) -> None:
        runs = self.data / "lab" / "ui-evidence" / "runs"
        ui_fixtures.EvidenceToolTests.build_run(SimpleNamespace(temp=runs, run_counter=0), ui_fixtures.RUN_ID)

    def replay(self) -> None:
        folder = f"replays/{MATCH}"
        self.write(f"{folder}/manifest.json", {"schema": "3.3", "match_id": int(MATCH)})
        hero = {"id": "npc_dota_hero_lina", "name": "ReplayHeroName", "pid": 0, "team": 2, "color": "#fff",
                "pos": [[1, 2], [3, 4]], "hp": [5, 6], "mhp": [7, 7], "mp": [1, 1], "mmp": [2, 2],
                "lvl": [1, 1], "alive": [1, 0], "eco": {"name": "ReplayNick", "gold": [1, 2]}}
        self.write(f"{folder}/match.json", {
            "meta": {"match_id": int(MATCH), "build_num": 6000, "winner": "radiant", "draft": []},
            "t0": 90.0, "t1": 91.0, "heroes": [hero], "names": {"0": "ReplayNick"},
            "deaths": [{"t": 91.5, "hero": "npc_dota_hero_lina", "killer": "ReplayNick", "gold_lost": 30}]})
        self.write(f"{folder}/world.json", {"heroes": {"npc_dota_hero_lina": {"t": [90]}}, "tracks": []})

    # --- helpers ---

    def run_tool(self, *arguments: str) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = lt.main([arguments[0], "--data-dir", str(self.data), *arguments[1:]])
        self.assertNotIn(str(self.temp), out.getvalue())
        return code, out.getvalue()

    def build(self) -> str:
        code, text = self.run_tool("build")
        self.assertEqual(code, 0, text)
        return text

    def rows(self, sql: str) -> list[tuple]:
        with contextlib.closing(sqlite3.connect(self.db_path)) as db:
            return db.execute(sql).fetchall()

    def outcomes(self, *ids: str) -> dict[str, str]:
        code, text = self.run_tool("report", *ids)
        self.assertEqual(code, 0, text)
        self.assertNotRegex(text, r"\b(PASS|FAIL|PASSED|FAILED)\b")
        return dict(self.rows("SELECT criterion_id, outcome FROM ac_check"))

    def compressed_record(self, data: bytes, footer: dict | None = FOOTER) -> Path:
        """A version 2 recording: the packets are one gzip stream."""
        self.record([], footer=footer, header_changes={"schema_version": 2})
        folder = self.data / f"lab/match-recorder/matches/{CAPTURE}"
        (folder / "gsi.jsonl").unlink()
        path = folder / "gsi.jsonl.gz"
        path.write_bytes(data)
        return path

    def gsi_ingest(self) -> list[tuple]:
        return self.rows("SELECT rows_loaded, rows_rejected, bytes, sha256 FROM ingest_file WHERE kind='gsi'")

    # --- tests ---

    def test_reads_a_compressed_recording(self) -> None:
        text = "".join(packet(seq, 500 + seq, body(seq)) + "\n" for seq in range(3))
        path = self.compressed_record(gzip.compress(text.encode("utf-8")))
        self.build()
        self.assertEqual(self.rows("SELECT COUNT(*) FROM gsi_packet"), [(3,)])
        stored = path.read_bytes()
        self.assertEqual(self.gsi_ingest(), [(3, 0, len(stored), hashlib.sha256(stored).hexdigest())])

    def test_a_cut_off_compressed_recording_keeps_every_flushed_packet(self) -> None:
        stream = zlib.compressobj(6, zlib.DEFLATED, 31)
        data = b"".join(
            stream.compress((packet(seq, 500 + seq, body(seq)) + "\n").encode("utf-8"))
            + stream.flush(zlib.Z_SYNC_FLUSH)
            for seq in range(3))
        self.compressed_record(data, footer=None)
        self.build()
        self.assertEqual(self.rows("SELECT COUNT(*) FROM gsi_packet"), [(3,)])
        self.assertEqual(self.gsi_ingest()[0][:2], (3, 1))

    def test_a_damaged_compressed_recording_is_counted_as_rejected(self) -> None:
        self.compressed_record(b"not a gzip stream", footer=None)
        self.build()
        self.assertEqual(self.rows("SELECT COUNT(*) FROM gsi_packet"), [(0,)])
        self.assertEqual(self.gsi_ingest()[0][:2], (0, 1))

    def test_ingests_all_four_sources(self) -> None:
        self.ui_run()
        self.record([
            packet(0, 500, body(-80, PICK)),
            packet(1, 70_500, body(89)),
            packet(2, 71_500, body(90, hero={"name": "npc_dota_hero_lina"})),
        ], header_changes={"ui_run_id": ui_fixtures.RUN_ID})
        self.log(log_line(72_000, "objectives", "objective_alert_shown",
                          {"kind": "bounty_rune", "kinds": "bounty_rune", "lead_s": "15", "tone": "info"}),
                 log_line(73_000, "audio", "clip_played", {"event_id": "bounty_rune_soon", "outcome": "admitted"}))
        self.replay()
        self.build()

        self.assertEqual(self.rows("SELECT match_id, hero, team, gsi_provider_version, has_footer,"
                                   " packets_dropped, dota_build_state FROM capture"),
                         [(MATCH, "npc_dota_hero_lina", "radiant", 48, 1, 0, "read")])
        self.assertEqual(self.rows("SELECT COUNT(*) FROM gsi_packet"), [(3,)])
        self.assertIn(("hero.level", "removed", None),
                      self.rows("SELECT path, op, value FROM gsi_change JOIN gsi_field USING (field_id)"))
        self.assertEqual(self.rows("SELECT COUNT(*) FROM gsi_field WHERE path='provider.timestamp'"), [(0,)])
        self.assertEqual(self.rows("SELECT alert_type, kind, lead_s, event_id FROM v_alert ORDER BY ts_utc_ms"),
                         [("objective", "bounty_rune", "15", None), ("audio", None, None, "bounty_rune_soon")])
        self.assertEqual(self.rows("SELECT COUNT(*), SUM(capture_id IS NOT NULL) FROM ui_set"), [(3, 3)])
        self.assertEqual(self.rows("SELECT game_clock FROM ui_set ORDER BY ts_utc_ms"), [(89,), (None,), (None,)])
        self.assertGreater(self.rows("SELECT COUNT(*) FROM ui_artifact")[0][0], 0)
        self.assertEqual(self.rows("SELECT state, winner FROM replay"), [("parsed", "radiant")])
        self.assertEqual(self.rows("SELECT game_clock, x, alive FROM replay_sample ORDER BY game_clock"),
                         [(90, 1.0, 1), (91, 3.0, 0)])
        self.assertEqual(self.rows("SELECT is_own FROM replay_hero"), [(1,)])
        self.assertEqual(self.rows("SELECT killer, gold_lost FROM replay_death"), [(None, 30)])
        self.assertEqual(sorted({row[0] for row in self.rows("SELECT kind FROM ingest_file")}),
                         ["app_log", "footer", "gsi", "header", "replay_bundle", "ui_set"])
        self.assertEqual(self.rows("SELECT SUM(rows_rejected) FROM ingest_file"), [(0,)])
        self.assertEqual({row[0] for row in self.rows("SELECT source FROM v_timeline")},
                         {"gsi", "log", "ui", "replay"})

        code, text = self.run_tool("query", "--from", "89", "--to", "91")
        self.assertEqual(code, 0, text)
        for expected in ("UNVERIFIED", "objectives/objective_alert_shown", "death/npc_dota_hero_lina",
                         "idle_headline_changed"):
            self.assertIn(expected, text)
        code, text = self.run_tool("query", "--source", "log", "--kind", "audio/*", "--capture", CAPTURE)
        self.assertEqual(len([line for line in text.splitlines() if line.startswith(RUN)]), 1, text)
        self.assertEqual(self.outcomes("ALERT-008", "UI-012", "LAB-003", "UI-002", "UI-016", "LAB-004"), {
            "ALERT-008": "signal_seen", "LAB-003": "signal_seen", "UI-002": "signal_seen",
            "UI-016": "signal_seen", "UI-012": "signal_not_seen", "LAB-004": "signal_seen",
        })

    def test_redacts_again_at_load(self) -> None:
        dirty = body(1, player={"steamid": STEAM, "name": "PlayerNick", "team_name": "radiant"},
                     auth={"token": "SECRETTOKEN"}, chat={"message": "ChatText"},
                     allplayers={"p1": {"name": "OtherNick", "accountid": "99887766"}},
                     note="C:\\Users\\winuser\\x", number=int(STEAM),
                     minimap={"o0": {"name": "npc_dota_hero_luna"}, "o1": {"name": "MapNick"}})
        self.record([packet(0, 100, dirty)])
        self.log(log_line(200, "app", "x", {"token": "SECRETTOKEN", "player_name": "LogName",
                                            "nested": [{"account_id": "99887766"}], "detail": f"id {STEAM}"},
                          msg=f"at C:\\Users\\winuser\\file for {STEAM}"))
        self.replay()
        self.build()
        stored = self.db_path.read_bytes()
        outputs = self.run_tool("query")[1] + self.run_tool("report", "LAB-004")[1]
        for secret in SECRETS:
            self.assertNotIn(secret.encode(), stored, secret)
            self.assertNotIn(secret, outputs, secret)
        self.assertIn(b"npc_dota_hero_lina", stored)
        self.assertIn(b"npc_dota_hero_luna", stored)
        self.assertNotIn(b"MapNick", stored)

    def test_match_id_is_hidden_unless_asked(self) -> None:
        self.record([packet(0, 100, body(1))])
        self.log(log_line(200, "app", "x", {"match_id": MATCH, "detail": f"match {MATCH}"}))
        self.build()
        hidden = self.run_tool("query")[1] + self.run_tool("report", "LAB-004")[1]
        self.assertNotIn(MATCH, hidden)
        self.assertIn(MATCH, self.run_tool("query", "--show-match-id")[1])
        self.assertIn(MATCH, self.run_tool("report", "--show-match-id", "LAB-004")[1])

    def test_bad_lines_are_counted(self) -> None:
        good = packet(0, 100, body(1))
        self.record(good + "\nnot json\n" + good + "\n" + '{"seq": 5, "ts_utc_ms": 1')
        self.record([packet(0, 100, body(1))], capture_id=f"{RUN}.m02", footer=None,
                    header_changes={"schema": "something-else"})
        self.log("broken", log_line(100, "app", "x"), '{"ts": "yesterday"}')
        text = self.build()
        self.assertEqual(dict(self.rows("SELECT kind, SUM(rows_rejected) FROM ingest_file"
                                        " GROUP BY kind HAVING SUM(rows_rejected) > 0")),
                         {"gsi": 4, "header": 1, "app_log": 2})
        self.assertIn("rejected input lines or files 7", text)
        self.assertEqual(self.rows("SELECT capture_id, has_footer FROM capture"), [(CAPTURE, 1)])
        self.assertEqual(self.rows("SELECT COUNT(*) FROM gsi_packet"), [(1,)])

    def test_recording_without_footer_and_without_match_id(self) -> None:
        self.record([packet(0, 100, body(1, match_id=None)), packet(1, 4_000, body(2, match_id="0"))],
                    footer=None)
        self.replay()
        self.build()
        self.assertEqual(self.rows("SELECT match_id, has_footer, packets_dropped, stop_reason,"
                                   " ended_utc_ms, dota_build_state FROM capture"),
                         [(None, 0, None, None, T0 + 4_000, "read")])
        self.assertEqual(self.rows("SELECT COUNT(*) FROM dota_match"), [(0,)])
        self.assertEqual(self.rows("SELECT COUNT(*) FROM replay"), [(0,)])

    def test_dota_build_state(self) -> None:
        changed = FOOTER | {"dota_build_at_end": BUILD | {"client_version": 6001}}
        failed = FOOTER | {"dota_build_at_end": {"client_version": None}}
        self.record([], footer=changed)
        self.record([], capture_id=f"{RUN}.m02", footer=failed)
        self.record([], capture_id=f"{RUN}.m03", header_changes={"dota_build": {"state": "unavailable"}})
        self.build()
        self.assertEqual([row[0] for row in self.rows("SELECT dota_build_state FROM capture ORDER BY capture_id")],
                         ["changed_during_capture", "unavailable", "unavailable"])

    def test_game_clock_needs_a_packet_within_five_seconds(self) -> None:
        self.record([packet(0, 1_000, body(10))])
        self.log(log_line(999, "app", "before"), log_line(6_000, "app", "edge"), log_line(6_001, "app", "late"))
        self.build()
        self.assertEqual(self.rows("SELECT event, game_clock, clock_gap_ms FROM log_event"
                                   " WHERE capture_id IS NOT NULL ORDER BY ts_utc_ms"),
                         [("before", None, None), ("edge", 10, 5_000), ("late", None, 5_001)])

    def test_each_outcome(self) -> None:
        self.record([packet(0, 1_000, body(10)), packet(1, 2_000, body(100))])
        self.log(log_line(1_500, "lab", "match_recording_started"))
        self.build()
        self.assertEqual(self.outcomes("LAB-004", "AC-ALERT-008", "UI-012", "ALERT-006", "ALERT-001", "LAB-003"), {
            "LAB-004": "signal_seen",
            "ALERT-008": "signal_not_seen",
            "UI-012": "not_run",  # no hero selection in the recording
            "ALERT-006": "needs_owner",  # the condition cannot be read
            "ALERT-001": "needs_owner",  # not mapped
            "LAB-003": "not_run",  # UI evidence was off
        })

    def test_signals_filter_on_log_fields(self) -> None:
        self.record([packet(0, 1_000, body(-80, PICK))])
        self.log(log_line(1_100, "capture_host", "draft_bar_identified", {"identified": 0, "slots": 10}),
                 log_line(1_200, "audio", "clip_dropped", {"outcome": "no_clip"}))
        self.build()
        self.assertEqual(self.outcomes("UI-012", "MEDIA-002"),
                         {"UI-012": "signal_not_seen", "MEDIA-002": "needs_owner"})
        self.log(log_line(1_100, "capture_host", "draft_bar_identified", {"identified": 7, "slots": 10}),
                 log_line(1_200, "audio", "clip_dropped", {"outcome": "channel_busy"}))
        self.build()
        self.assertEqual(self.outcomes("UI-012", "MEDIA-002"),
                         {"UI-012": "signal_seen", "MEDIA-002": "signal_seen"})

    def test_outcomes_when_the_log_does_not_cover_the_recording(self) -> None:
        self.record([packet(0, 1_000, body(-80, PICK))])
        self.build()
        self.assertEqual(self.outcomes("ALERT-008", "UI-012"), {"ALERT-008": "not_run", "UI-012": "needs_owner"})

    def test_report_without_recordings_and_unknown_id(self) -> None:
        self.build()
        code, text = self.run_tool("report", "LAB-004")
        self.assertEqual(code, 0, text)
        self.assertIn("not_run", text)
        code, text = self.run_tool("report", "NOPE-999")
        self.assertEqual(code, 2)
        self.assertIn("not a requirement id", text)

    def test_signal_ids_are_requirement_ids(self) -> None:
        requirements = json.loads((REPO_ROOT / "contracts" / "requirements.json").read_text(encoding="utf-8"))
        signals = json.loads(lt.SIGNALS_PATH.read_text(encoding="utf-8"))["criteria"]
        self.assertLessEqual(set(signals), {row["id"] for row in requirements["requirements"]})
        self.assertNotRegex(lt.SIGNALS_PATH.read_text(encoding="utf-8"), r"\b(PASS|FAIL)\b")

    def test_view_gsi_paths_are_registered(self) -> None:
        registered = set()
        for name in ("gsi-read-paths.json", "gsi-captured-paths.json"):
            rows = json.loads((REPO_ROOT / "docs" / "data" / name).read_text(encoding="utf-8"))
            registered |= {row["path"] for row in rows}
        used = set(re.findall(r"'\$\.([A-Za-z0-9_.]+)'", lt.SCHEMA_PATH.read_text(encoding="utf-8")))
        self.assertIn("player.gold", used)
        self.assertEqual(used - registered, set())

    def test_schema_constraints(self) -> None:
        self.record([packet(0, 100, body(1))])
        self.build()
        refused = (
            "INSERT INTO dota_match VALUES ('local-1')",
            "INSERT INTO dota_match VALUES ('0')",
            "INSERT INTO capture (capture_id, run_id, dota_build_state, started_utc_ms, has_footer)"
            " VALUES ('x', 'no-such-run', 'unavailable', 1, 0)",
            "UPDATE capture SET dota_build_id=NULL",
            "UPDATE capture SET has_footer=0",
            "INSERT INTO ac_check SELECT capture_id, 'LAB-004', 'PASS', '1', '[]' FROM capture",
            "UPDATE gsi_packet SET body='not json'",
        )
        with contextlib.closing(sqlite3.connect(self.db_path)) as db:
            db.execute("PRAGMA foreign_keys=ON")
            for sql in refused:
                with self.assertRaises(sqlite3.IntegrityError, msg=sql):
                    db.execute(sql)
            db.execute("DELETE FROM run")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM gsi_change").fetchone(), (0,))

    def test_rebuild_replaces_and_leaves_no_temporary_file(self) -> None:
        self.record([packet(0, 100, body(1))])
        self.build()
        self.build()
        self.assertEqual(self.rows("SELECT COUNT(*) FROM capture"), [(1,)])
        self.assertEqual(sorted(p.name for p in self.db_path.parent.iterdir()), ["kohbor-lab.db", "matches"])

    def test_refuses_a_database_inside_a_work_tree_or_over_another_file(self) -> None:
        tree = self.temp / "tree"
        (tree / ".git").mkdir(parents=True)
        code, text = self.run_tool("build", "--db", str(tree / "out" / "lab.db"))
        self.assertEqual(code, 2)
        self.assertIn("work tree", text)
        self.assertFalse((tree / "out").exists())
        other = self.write("notes.txt", "keep me")
        code, text = self.run_tool("build", "--db", str(other))
        self.assertEqual(code, 2)
        self.assertEqual(other.read_text(encoding="utf-8"), "keep me")

    @unittest.skipUnless(os.name == "nt", "directory junctions are a Windows feature")
    def test_does_not_follow_a_junction_out_of_the_data_directory(self) -> None:
        import _winapi

        self.record([packet(0, 100, body(1))])
        outside = self.temp / "outside"
        shutil.move(self.data / "lab" / "match-recorder" / "matches" / CAPTURE, outside)
        link = self.data / "lab" / "match-recorder" / "matches" / CAPTURE
        _winapi.CreateJunction(str(outside), str(link))
        self.addCleanup(os.rmdir, link)
        self.build()
        self.assertEqual(self.rows("SELECT COUNT(*) FROM capture"), [(0,)])
        self.assertEqual(self.rows("SELECT rows_rejected FROM ingest_file"), [(1,)])


if __name__ == "__main__":
    unittest.main()
