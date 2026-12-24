#!/usr/bin/env python3
"""Turn the Lab full match recorder's files (LAB-004) into SQLite and report signals.

Inputs are opened read-only, links below the data directory are refused and nothing
is sent anywhere. A signal is not an acceptance result. Standard library only.
"""

from __future__ import annotations

import argparse
import bisect
import datetime as dt
import gzip
import hashlib
import json
import os
import re
import sqlite3
import sys
import tempfile
import time
import traceback
import zlib
from pathlib import Path
from typing import Any, Callable, Iterator

sys.dont_write_bytecode = True
TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))  # `python -I` does not add the script's folder
import lab_ui_evidence as uie  # noqa: E402

TOOL_VERSION = "2"
APP_ID = "io.github.freshair129.kohbor"
SCHEMA_PATH = TOOLS / "lab_timeline_schema.sql"
SIGNALS_PATH = TOOLS / "lab_timeline_signals.json"
REQUIREMENTS_PATH = TOOLS.parent / "contracts" / "requirements.json"
CLOCK_GAP_LIMIT_MS = 5_000
REPLAY_NOTE = "replay rows use the replay's own clock; that it equals map.clock_time is UNVERIFIED"

_RUN = r"[0-9]{8}T[0-9]{6}Z-rec-(?:[0-9a-f]{9}|nosha)(?:-dirty)?-[0-9a-z]{5}"
RUN_ID = re.compile(_RUN)
CAPTURE_ID = re.compile(_RUN + r"\.m[0-9]{2,10}")
LOG_NAME = re.compile(r"kohbor-[0-9]{8}-[0-9]{6}\.log")
HERO_ID = re.compile(r"npc_dota_hero_[a-z0-9_]+")
UNIT_ID = re.compile(r"npc_[a-z0-9_]+")
MATCH_ID = re.compile(r"[1-9][0-9]*")
SHA256 = re.compile(r"[0-9a-f]{64}")

# ---------- redaction ----------

# The GSI lists mirror lab_match_recorder/redact.rs; the log needles mirror logging.rs.
GSI_REMOVED = {"auth", "token", "steamid", "steamid64", "steam_id", "accountid", "account_id",
               "message", "wearables", "pro_name", "personaname", "persona_name"}
PLAYER_BLOCKS = {"player", "players", "allplayers"}
GAME_NAME_BLOCKS = {"hero", "items", "abilities"}
LOG_SENSITIVE = ("token", "auth", "key", "secret", "password", "steamid", "steam_id",
                 "account", "name", "chat", "message", "persona")
REPLAY_REMOVED = GSI_REMOVED - {"wearables"} | {"name", "names", "player_name", "playername", "persona", "chat"}
STEAM_ID = re.compile(r"(?<![0-9])7656119[0-9]{10}(?![0-9])")
STEAM_MIN = 76_561_197_960_265_728
PROFILE_PATH = re.compile(r"(?i)([\\/](?:users|home)[\\/]+)(?!<user>)[^\\/\"\r\n]+")
TOKEN_RUN = re.compile(r"[A-Za-z0-9_-]{40,}")
LONG_ID = re.compile(r"(?<![0-9A-Za-z])[0-9]{9,11}(?![0-9A-Za-z])")


def scrub_text(text: str) -> str:
    return PROFILE_PATH.sub(r"\1<user>", STEAM_ID.sub("<redacted>", text))


def scrub_scalar(value: Any) -> Any:
    if isinstance(value, str):
        return scrub_text(value)
    if type(value) is int and STEAM_MIN <= value <= STEAM_MIN + 0xFFFF_FFFF:
        return "<redacted>"
    return value


def scrub_gsi(value: Any, in_player: bool = False, in_minimap: bool = False) -> Any:
    if isinstance(value, list):
        return [scrub_gsi(item, in_player, in_minimap) for item in value]
    if not isinstance(value, dict):
        return scrub_scalar(value)
    is_player = in_player or any(key.lower() in {"steamid", "accountid", "account_id"} for key in value)
    result = {}
    for key, child in value.items():
        unit = isinstance(child, str) and child.startswith("npc_")
        if key.lower() in GSI_REMOVED or STEAM_ID.search(key) or (key == "name" and (is_player or (in_minimap and not unit))):
            continue
        below = key in PLAYER_BLOCKS or (is_player and key not in GAME_NAME_BLOCKS)
        result[key] = scrub_gsi(child, below, in_minimap or key == "minimap")
    return result


def scrub_log_text(text: str) -> str:
    return TOKEN_RUN.sub("[redacted]", scrub_text(text))


def scrub_log(value: Any) -> Any:
    if isinstance(value, dict):
        return {
            scrub_log_text(key): "[redacted]" if any(n in key.lower() for n in LOG_SENSITIVE) else scrub_log(child)
            for key, child in value.items()
        }
    if isinstance(value, list):
        return [scrub_log(item) for item in value]
    return scrub_log_text(value) if isinstance(value, str) else scrub_scalar(value)


def scrub_replay(value: Any) -> Any:
    if isinstance(value, dict):
        return {scrub_text(key): scrub_replay(child) for key, child in value.items()
                if key.lower() not in REPLAY_REMOVED}
    if isinstance(value, list):
        return [scrub_replay(item) for item in value]
    return scrub_scalar(value)


# ---------- small helpers ----------


class ToolError(Exception):
    """A message that is safe to show: it holds no path."""


def is_int(value: Any) -> bool:
    return type(value) is int and -(2**63) <= value < 2**63


def opt_int(value: Any) -> int | None:
    return value if is_int(value) else None


def opt_text(value: Any) -> str | None:
    return scrub_text(value) if isinstance(value, str) else None


def opt_number(value: Any) -> int | float | None:
    return value if type(value) is float or is_int(value) else None


def require(condition: Any) -> None:
    if not condition:
        raise ValueError("unexpected shape")


def dumps(value: Any) -> str:
    text = json.dumps(value, ensure_ascii=False, separators=(",", ":"), allow_nan=False)
    text.encode("utf-8")  # a lone surrogate makes the line bad
    return text


def leaves(node: Any, prefix: str = "") -> Iterator[tuple[str, Any]]:
    items = node.items() if isinstance(node, dict) else enumerate(node)
    for key, value in items:
        path = f"{prefix}{key}"
        if isinstance(value, (dict, list)):
            yield from leaves(value, path + ".")
        else:
            yield path, value


def insert(db: sqlite3.Connection, table: str, verb: str = "INSERT", **values: Any) -> int:
    marks = ",".join("?" * len(values))
    cursor = db.execute(f"{verb} INTO {table} ({','.join(values)}) VALUES ({marks})", list(values.values()))
    return cursor.lastrowid or 0


def get_or_insert(db: sqlite3.Connection, table: str, build_key: str, **values: Any) -> int:
    row = db.execute(f"SELECT {table}_id FROM {table} WHERE build_key=?", (build_key,)).fetchone()
    return row[0] if row else insert(db, table, build_key=build_key, **values)


class Tap:
    """Hashes and counts the bytes of a compressed file as they are read from disk."""

    def __init__(self, source: Any) -> None:
        self.source, self.digest, self.size = source, hashlib.sha256(), 0

    def read(self, count: int = -1) -> bytes:
        chunk = self.source.read(count)
        self.digest.update(chunk)
        self.size += len(chunk)
        return chunk


# ---------- build ----------


class Loader:
    def __init__(self, db: sqlite3.Connection, data_dir: Path) -> None:
        self.db = db
        self.data_dir = data_dir
        self.fields: dict[str, int] = {}
        self.windows: list[tuple[str, str, int, int]] = []
        self.clocks: dict[str, tuple[list[int], list[int | None]]] = {}

    # --- files ---

    def rel(self, path: Path) -> str:
        return path.relative_to(self.data_dir).as_posix().encode("utf-8", "replace").decode("utf-8")

    def note(self, kind: str, path: Path, loaded: int = 0, rejected: int = 0,
             sha256: str = "0" * 64, size: int = 0) -> int:
        self.db.execute(
            "INSERT INTO ingest_file (kind, rel_path, sha256, bytes, rows_loaded, rows_rejected)"
            " VALUES (?,?,?,?,?,?) ON CONFLICT(rel_path) DO UPDATE SET"
            " rows_loaded=excluded.rows_loaded, rows_rejected=rows_rejected+excluded.rows_rejected,"
            " sha256=excluded.sha256, bytes=excluded.bytes",
            (kind, self.rel(path), sha256, size, loaded, rejected))
        return self.db.execute("SELECT file_id FROM ingest_file WHERE rel_path=?", (self.rel(path),)).fetchone()[0]

    def bad_file(self, kind: str, path: Path) -> None:
        self.db.execute("UPDATE ingest_file SET rows_loaded=0, rows_rejected=rows_rejected+1 WHERE rel_path=?",
                        (self.rel(path),))

    def safe_dir(self, path: Path) -> bool:
        try:
            uie._check_path_components(path, self.data_dir)
        except OSError:
            return False
        return uie._is_real_directory(path) and uie._realpath_is_inside(path, self.data_dir)

    def children(self, kind: str, path: Path) -> list[Path]:
        if not os.path.lexists(path):
            return []
        if not self.safe_dir(path):
            self.note(kind, path, rejected=1)
            return []
        return sorted(path.iterdir(), key=lambda item: item.name)

    def document(self, kind: str, path: Path) -> Any:
        """One JSON file, or None after counting it as rejected."""
        try:
            raw = uie._read_regular_file(path, self.data_dir)
        except OSError:
            self.note(kind, path, rejected=1)
            return None
        digest = hashlib.sha256(raw).hexdigest()
        try:
            value = uie._decode_json(raw)
            require(isinstance(value, dict))
        except ValueError:
            self.note(kind, path, rejected=1, sha256=digest, size=len(raw))
            return None
        self.note(kind, path, loaded=1, sha256=digest, size=len(raw))
        return value

    def lines(self, kind: str, path: Path, handle_line: Callable[[int, int, Any], None]) -> None:
        file_id = self.note(kind, path)
        digest = hashlib.sha256()
        size = loaded = rejected = 0
        compressed = path.suffix == ".gz"
        try:
            with uie._open_regular_file(path, self.data_dir) as source:
                tap = Tap(source)
                try:
                    lines = gzip.GzipFile(fileobj=tap, mode="rb") if compressed else source
                    for number, raw in enumerate(lines, start=1):
                        if not compressed:
                            digest.update(raw)
                            size += len(raw)
                        try:
                            handle_line(file_id, number, uie._decode_json(raw))
                            loaded += 1
                        except sqlite3.OperationalError:
                            raise
                        except Exception:  # any bad input line is counted, never dropped silently
                            rejected += 1
                except (EOFError, gzip.BadGzipFile, zlib.error):  # cut off or damaged stream
                    rejected += 1
                if compressed:  # the digest and size describe the file, however far it decompressed
                    while tap.read(1 << 20):
                        pass
                    digest, size = tap.digest, tap.size
        except OSError:
            rejected += 1
        self.note(kind, path, loaded=loaded, rejected=rejected, sha256=digest.hexdigest(), size=size)

    # --- recordings ---

    def load_captures(self) -> None:
        for folder in self.children("header", self.data_dir / "lab" / "match-recorder" / "matches"):
            if not self.safe_dir(folder):
                self.note("header", folder, rejected=1)
                continue
            self.load_capture(folder)
        self.db.execute(
            "UPDATE run SET started_utc_ms=(SELECT MIN(started_utc_ms) FROM capture c WHERE c.run_id=run.run_id),"
            " ended_utc_ms=(SELECT MAX(ended_utc_ms) FROM capture c WHERE c.run_id=run.run_id),"
            " end_reason=(SELECT stop_reason FROM capture c WHERE c.run_id=run.run_id"
            "             ORDER BY started_utc_ms DESC LIMIT 1)")
        self.windows = self.db.execute(
            "SELECT capture_id, run_id, started_utc_ms, COALESCE(ended_utc_ms, started_utc_ms)"
            " FROM capture ORDER BY started_utc_ms").fetchall()

    def load_capture(self, folder: Path) -> None:
        header_path, footer_path = folder / "header.json", folder / "footer.json"
        header = self.document("header", header_path)
        footer = self.document("footer", footer_path) if os.path.lexists(footer_path) else None
        if footer is not None and not (is_int(footer.get("ended_utc_ms")) and isinstance(footer.get("stop_reason"), str)):
            self.bad_file("footer", footer_path)
            footer = None
        capture_id = None
        if header is not None:
            self.db.execute("SAVEPOINT header")
            try:
                capture_id = self.add_capture(header, footer)
            except (ValueError, TypeError, KeyError, sqlite3.IntegrityError, OverflowError):
                self.db.execute("ROLLBACK TO header")
                self.bad_file("header", header_path)
            self.db.execute("RELEASE header")

        gsi_path = folder / "gsi.jsonl.gz"
        if not os.path.lexists(gsi_path):
            gsi_path = folder / "gsi.jsonl"  # schema_version 1 kept the lines as plain text
        if not os.path.lexists(gsi_path):
            return
        if capture_id is None:
            def refuse(*_: Any) -> None:
                raise ValueError("no usable header")
            self.lines("gsi", gsi_path, refuse)
            return
        self.load_packets(capture_id, gsi_path, footer)

    def add_capture(self, header: dict[str, Any], footer: dict[str, Any] | None) -> str:
        require(header.get("schema") == "kohbor.match-recording" and header.get("schema_version") in (1, 2))
        run_id, capture_id, started = header["run_id"], header["capture_id"], header["started_utc_ms"]
        require(RUN_ID.fullmatch(run_id) and CAPTURE_ID.fullmatch(capture_id))
        require(capture_id.startswith(run_id + ".") and is_int(started))

        build = header["kohbor_build"]
        version, profile, features = build["app_version"], build["profile"], build["features"]
        require(isinstance(version, str) and isinstance(features, dict))
        exe = build.get("exe_sha256")
        exe = exe if isinstance(exe, str) and SHA256.fullmatch(exe) else None
        sha, date = opt_text(build.get("git_sha_short")), opt_text(build.get("build_date"))
        dirty = build.get("git_dirty")
        dirty = int(dirty) if isinstance(dirty, bool) else None
        kohbor_id = get_or_insert(
            self.db, "kohbor_build", exe or f"{version}|{sha}|{dirty}|{date}",
            app_version=scrub_text(version), git_sha=sha, git_dirty=dirty, build_date=date,
            profile=profile, features=dumps(features), exe_sha256=exe)

        ui_run = header.get("ui_run_id")
        ui_run = ui_run if isinstance(ui_run, str) and uie.RUN_PATTERN.fullmatch(ui_run) else None
        insert(self.db, "run", "INSERT OR IGNORE", run_id=run_id, kohbor_build_id=kohbor_id,
               started_utc_ms=started, os_build=opt_text(header.get("os_build")))
        self.db.execute("UPDATE run SET ui_run_id=COALESCE(ui_run_id, ?) WHERE run_id=?", (ui_run, run_id))

        dota_id, dota_state = self.dota_build(header.get("dota_build"), footer)
        reason = footer and footer["stop_reason"]
        dropped = opt_int(footer.get("packets_dropped")) if footer else None
        insert(self.db, "capture", capture_id=capture_id, run_id=run_id, dota_build_id=dota_id,
               dota_build_state=dota_state, started_utc_ms=started,
               ended_utc_ms=max(started, footer["ended_utc_ms"]) if footer else None,
               stop_reason=scrub_text(reason) if reason else None,
               has_footer=int(footer is not None), packets_dropped=dropped)
        return capture_id

    def dota_build(self, start: Any, footer: dict[str, Any] | None) -> tuple[int | None, str]:
        keys = ("client_version", "server_version", "source_revision")
        if not isinstance(start, dict) or start.get("state") != "read" or not all(is_int(start.get(k)) for k in keys):
            return None, "unavailable"
        state = "read"
        if footer is not None:
            end = footer.get("dota_build_at_end")
            if not isinstance(end, dict) or not all(is_int(end.get(k)) for k in keys):
                return None, "unavailable"
            if any(start.get(k) != end.get(k) for k in (*keys, "steam_build_id")):
                state = "changed_during_capture"
        steam = opt_int(start.get("steam_build_id"))
        values = {k: start[k] for k in keys}
        build_id = get_or_insert(
            self.db, "dota_build", "|".join(str(v) for v in (*values.values(), steam)), **values,
            version_date=opt_text(start.get("version_date")), version_time=opt_text(start.get("version_time")),
            steam_build_id=steam)
        return build_id, state

    def load_packets(self, capture_id: str, path: Path, footer: dict[str, Any] | None) -> None:
        previous: dict[str, tuple[type, Any]] = {}
        seen: dict[str, Any] = {}
        times: list[tuple[int, int, int | None]] = []

        def packet(_file: int, _line: int, line: Any) -> None:
            require(isinstance(line, dict) and isinstance(line.get("body"), dict))
            seq, ts, mono = line["seq"], line["ts_utc_ms"], line["mono_ms"]
            require(is_int(seq) and is_int(ts) and is_int(mono))
            body = scrub_gsi(line["body"])
            text = dumps(body)
            blocks = {key: value for key, value in body.items() if isinstance(value, dict)}
            game, hero = blocks.get("map", {}), blocks.get("hero", {})
            clock = opt_int(game.get("clock_time"))
            paused = game.get("paused")
            current = {
                name: value for name, value in leaves({k: v for k, v in body.items() if k not in ("previously", "added")})
                if name != "provider.timestamp"
            }
            insert(self.db, "gsi_packet", capture_id=capture_id, seq=seq, ts_utc_ms=ts, mono_ms=mono,
                   game_clock=clock, game_state=opt_text(game.get("game_state")),
                   paused=int(paused) if isinstance(paused, bool) else None, body=text)
            for name, value in current.items():
                if previous.get(name) != (type(value), value):
                    stored = str(value) if type(value) is int and not is_int(value) else value
                    self.change(capture_id, name, seq, "set", stored)
            for name in previous.keys() - current.keys():
                self.change(capture_id, name, seq, "removed", None)
            previous.clear()
            previous.update({name: (type(value), value) for name, value in current.items()})
            times.append((ts, seq, clock))
            match_id = str(game.get("matchid", ""))
            if MATCH_ID.fullmatch(match_id):
                seen.setdefault("match_id", match_id)
            for column, value in (("hero", hero.get("name")),
                                  ("team", blocks.get("player", {}).get("team_name")),
                                  ("gsi_provider_version", opt_int(blocks.get("provider", {}).get("version")))):
                if value is not None and value != "":
                    seen[column] = value if is_int(value) else scrub_text(str(value))

        self.lines("gsi", path, packet)
        times.sort()
        self.clocks[capture_id] = ([row[0] for row in times], [row[2] for row in times])
        if "match_id" in seen:
            insert(self.db, "dota_match", "INSERT OR IGNORE", match_id=seen["match_id"])
        for column, value in seen.items():
            self.db.execute(f"UPDATE capture SET {column}=? WHERE capture_id=?", (value, capture_id))
        if footer is None and times:
            self.db.execute("UPDATE capture SET ended_utc_ms=MAX(started_utc_ms, ?) WHERE capture_id=?",
                            (times[-1][0], capture_id))

    def change(self, capture_id: str, path: str, seq: int, op: str, value: Any) -> None:
        if path not in self.fields:
            self.fields[path] = insert(self.db, "gsi_field", path=path)
        insert(self.db, "gsi_change", capture_id=capture_id, field_id=self.fields[path], seq=seq,
               op=op, value=value)

    # --- app log and UI sets ---

    def locate(self, ts: int) -> tuple[str | None, str | None, int | None, int | None]:
        """(capture_id, run_id, game_clock, clock_gap_ms) of a wall time."""
        for capture_id, run_id, started, ended in reversed(self.windows):
            if started <= ts <= ended:
                stamps, clocks = self.clocks.get(capture_id, ([], []))
                index = bisect.bisect_right(stamps, ts) - 1
                if index < 0:
                    return capture_id, run_id, None, None
                gap = ts - stamps[index]
                return capture_id, run_id, clocks[index] if gap <= CLOCK_GAP_LIMIT_MS else None, gap
        return None, None, None, None

    def load_logs(self) -> None:
        def entry(file_id: int, number: int, line: Any) -> None:
            require(isinstance(line, dict) and isinstance(line.get("fields"), dict))
            require(all(isinstance(line.get(k), str) for k in ("ts", "level", "module", "event", "msg")))
            stamp = dt.datetime.strptime(line["ts"], "%Y-%m-%dT%H:%M:%S.%fZ")
            ts = (stamp - dt.datetime(1970, 1, 1)) // dt.timedelta(milliseconds=1)
            capture_id, run_id, clock, gap = self.locate(ts)
            fields = scrub_log(line["fields"])
            event_id = fields.get("event_id")
            insert(self.db, "log_event", file_id=file_id, line_no=number, run_id=run_id, capture_id=capture_id,
                   ts_utc_ms=ts, game_clock=clock, clock_gap_ms=gap,
                   **{k: scrub_log_text(line[k]) for k in ("level", "module", "event", "msg")},
                   event_id=event_id if isinstance(event_id, str) else None, fields=dumps(fields))

        for path in self.children("app_log", self.data_dir / "logs"):
            if LOG_NAME.fullmatch(path.name):
                self.lines("app_log", path, entry)

    def load_ui(self) -> None:
        for folder in self.children("ui_set", self.data_dir / "lab" / "ui-evidence" / "runs"):
            if not self.safe_dir(folder):
                self.note("ui_set", folder, rejected=1)
                continue
            try:
                run = uie.verify_run(folder)
            except Exception:  # an unreadable run is counted like any other bad input
                self.note("ui_set", folder, rejected=1)
                continue
            if not run.manifest_ok:
                self.note("ui_set", folder / "run.json", rejected=1)
            if run.truncated_tail_line is not None or run.chain_broken_line is not None:
                self.note("ui_set", folder / "index.jsonl", rejected=1)
            for name in run.partial_folders:
                self.note("ui_set", folder / "sets" / name, rejected=1)
            for item in run.set_results:
                path = folder / "sets" / (item.folder_name or item.evidence_id or "unknown") / "set.json"
                size = len(item.set_json_bytes or b"")
                digest = item.set_sha256 or "0" * 64
                if item.status not in (uie.STATUS_OK, uie.STATUS_UNINDEXED) or item.record is None:
                    self.note("ui_set", path, rejected=1, sha256=digest, size=size)
                    continue
                self.db.execute("SAVEPOINT ui")
                try:
                    self.add_ui_set(folder, item)
                    self.note("ui_set", path, loaded=1, sha256=digest, size=size)
                except (ValueError, TypeError, KeyError, StopIteration, sqlite3.IntegrityError, OverflowError):
                    self.db.execute("ROLLBACK TO ui")
                    self.note("ui_set", path, rejected=1, sha256=digest, size=size)
                self.db.execute("RELEASE ui")

    def add_ui_set(self, folder: Path, item: uie.SetVerification) -> None:
        record = item.record or {}
        ts = record["captured_unix_ms"]
        require(is_int(ts))
        capture_id, run_id, clock, _gap = self.locate(ts)
        triggers = [{"kind": t["kind"], "detail": scrub_log(t["detail"])} for t in record["triggers"]]
        renderer = record["state"]["renderer"]
        insert(self.db, "ui_set", set_id=item.evidence_id, run_id=run_id, capture_id=capture_id,
               ui_run_id=record["run_id"], ts_utc_ms=ts, game_clock=clock,
               trigger_kind=triggers[0]["kind"], trigger_detail=dumps(triggers),
               host_phase=record["state"]["host"]["phase"], page=renderer["page"],
               layout_mode=renderer["layout_mode"])
        for artifact in record["artifacts"]:
            found = next(f for f in item.files
                         if f.sha256 == artifact["sha256"] and f.byte_size == artifact["byte_size"])
            insert(self.db, "ui_artifact", set_id=item.evidence_id, artifact_id=artifact["artifact_id"],
                   role=artifact["role"], rel_path=self.rel(folder / "sets" / item.folder_name / found.name),
                   sha256=found.sha256, bytes=found.byte_size)

    # --- replay ---

    def load_replays(self) -> None:
        for (match_id,) in self.db.execute("SELECT match_id FROM dota_match ORDER BY match_id").fetchall():
            folder = self.data_dir / "replays" / match_id
            match_path = folder / "match.json"
            if not os.path.lexists(match_path):
                continue  # no bundle: no replay row
            if not self.safe_dir(folder):
                self.note("replay_bundle", folder, rejected=1)
                continue
            manifest, match, world = (self.document("replay_bundle", folder / name)
                                      for name in ("manifest.json", "match.json", "world.json"))
            self.db.execute("SAVEPOINT replay")
            try:
                require(manifest is not None and match is not None)
                self.add_replay(match_id, manifest, match, world or {})
            except (ValueError, TypeError, KeyError, AttributeError, sqlite3.IntegrityError,
                    OverflowError, RecursionError):
                self.db.execute("ROLLBACK TO replay")
                insert(self.db, "replay", match_id=match_id, state="parse_failed")
                if match is not None:
                    self.bad_file("replay_bundle", match_path)
            self.db.execute("RELEASE replay")

    def add_replay(self, match_id: str, manifest: dict[str, Any], match: dict[str, Any],
                   world: dict[str, Any]) -> None:
        meta, start = match["meta"], match["t0"]
        start = int(start) if type(start) is float and start.is_integer() else start
        require(str(meta["match_id"]) == match_id == str(manifest.get("match_id")) and is_int(start))
        winner, demo = meta.get("winner"), meta.get("dem_sha256")
        insert(self.db, "replay", match_id=match_id, state="parsed", build_num=opt_int(meta.get("build_num")),
               server_build=opt_text(meta.get("server_build")), patch=opt_text(meta.get("patch")),
               engine_version=opt_text(meta.get("engine_version")), bundle_schema=opt_text(meta.get("schema")),
               game_mode=opt_int(meta.get("game_mode")), duration_s=opt_number(meta.get("duration_s")),
               winner=winner if winner in ("radiant", "dire") else None,
               dem_sha256=demo if isinstance(demo, str) and SHA256.fullmatch(demo) else None)

        heroes = match["heroes"]
        require(all(HERO_ID.fullmatch(h["id"]) and is_int(h["pid"]) and is_int(h["team"]) for h in heroes))
        recorded = {row[0] for row in self.db.execute("SELECT hero FROM capture WHERE match_id=?", (match_id,))}
        own = recorded & {h["id"] for h in heroes}
        pids = {}
        for hero in heroes:
            pid = pids[hero["id"]] = hero["pid"]
            insert(self.db, "replay_hero", match_id=match_id, pid=pid, hero=hero["id"], team=hero["team"],
                   is_own=int(hero["id"] in own) if len(own) == 1 else None)
            series = [hero[k] for k in ("pos", "hp", "mhp", "mp", "mmp", "lvl", "alive")]
            require(len({len(values) for values in series}) == 1)
            rows = []
            for index, (pos, hp, mhp, mp, mmp, lvl, alive) in enumerate(zip(*series)):
                x, y = pos if isinstance(pos, list) and len(pos) == 2 else (None, None)
                rows.append((match_id, pid, start + index, *map(opt_number, (x, y, hp, mhp, mp, mmp)),
                             opt_int(lvl), int(alive) if alive in (0, 1) else None))
            self.db.executemany("INSERT INTO replay_sample VALUES (?,?,?,?,?,?,?,?,?,?,?)", rows)
            modelled = {"id", "name", "color", "pid", "team", "pos", "hp", "mhp", "mp", "mmp", "lvl", "alive"}
            for key in sorted(hero.keys() - modelled):
                self.blob(match_id, pid, key, hero[key])

        for death in match["deaths"]:
            require(opt_number(death["t"]) is not None)
            killer = death.get("killer")
            data = {k: death[k] for k in ("last", "by", "win", "hits", "heals", "seen", "out", "bounty",
                                          "gold_lost_reason", "bounty_reason") if k in death}
            insert(self.db, "replay_death", match_id=match_id, pid=pids[death["hero"]], game_clock=death["t"],
                   killer=killer if isinstance(killer, str) and UNIT_ID.fullmatch(killer) else None,
                   gold_lost=opt_int(death.get("gold_lost")), data=dumps(scrub_replay(data)))

        # `names` and `statdb` of match.json are not loaded.
        for key, value in (("draft", meta.get("draft")), ("sampleT", match.get("sampleT")),
                           ("dtick", match.get("dtick")), ("tracks", world.get("tracks")),
                           ("runes", world.get("runes"))):
            if value is not None:
                self.blob(match_id, None, key, value)
        for hero_id, value in world.get("heroes", {}).items():
            if hero_id in pids:
                self.blob(match_id, pids[hero_id], "world", value)

    def blob(self, match_id: str, pid: int | None, name: str, value: Any) -> None:
        insert(self.db, "replay_blob", match_id=match_id, pid=pid, name=scrub_text(name),
               data=dumps(scrub_replay(value)))


def check_database_path(data_dir: Path, db_path: Path) -> None:
    if uie._inside_git_worktree(db_path):
        raise ToolError("the database must not be inside a git work tree")
    for path in (db_path, *db_path.parents):
        if path == data_dir:
            break
        if db_path.is_relative_to(data_dir) and os.path.lexists(path):
            info = os.lstat(path)
            if os.path.islink(path) or uie._is_reparse_point(info):
                raise ToolError("the database path goes through a link")
    if db_path.is_file() and db_path.stat().st_size:
        with db_path.open("rb") as handle:
            if handle.read(16) != b"SQLite format 3\x00":
                raise ToolError("the database path holds a file that is not a database; it is left alone")


def build(data_dir: Path, db_path: Path) -> None:
    check_database_path(data_dir, db_path)
    db_path.parent.mkdir(parents=True, exist_ok=True)
    handle, temporary = tempfile.mkstemp(prefix=".kohbor-lab-", suffix=".tmp", dir=db_path.parent)
    os.close(handle)
    db = None
    try:
        db = sqlite3.connect(temporary, isolation_level=None)
        db.executescript(SCHEMA_PATH.read_text(encoding="utf-8"))
        db.execute("BEGIN")
        insert(db, "schema_info", schema_version=1, built_utc_ms=int(time.time() * 1000), tool_version=TOOL_VERSION)
        loader = Loader(db, data_dir)
        loader.load_captures()
        loader.load_logs()
        loader.load_ui()
        loader.load_replays()
        db.execute("COMMIT")
        counts = [f"{label} {db.execute(sql).fetchone()[0]}" for label, sql in (
            ("recordings", "SELECT COUNT(*) FROM capture"),
            ("GSI payloads", "SELECT COUNT(*) FROM gsi_packet"),
            ("log lines", "SELECT COUNT(*) FROM log_event"),
            ("UI sets", "SELECT COUNT(*) FROM ui_set"),
            ("replays", "SELECT COUNT(*) FROM replay WHERE state='parsed'"),
            ("rejected input lines or files", "SELECT COALESCE(SUM(rows_rejected),0) FROM ingest_file"))]
        db.close()
        Path(f"{db_path}-journal").unlink(missing_ok=True)
        os.replace(temporary, db_path)
    finally:
        if db is not None:
            db.close()
        Path(temporary).unlink(missing_ok=True)
    shown = (f"<data-dir>/{db_path.relative_to(data_dir).as_posix()}"
             if db_path.is_relative_to(data_dir) else db_path.name)
    print(f"built {shown}: " + ", ".join(counts))


# ---------- query ----------


def open_database(db_path: Path, mode: str) -> sqlite3.Connection:
    if not db_path.is_file():
        raise ToolError("no database; run build first")
    return sqlite3.connect(f"{db_path.as_uri()}?mode={mode}", uri=True)


def printable(text: str) -> str:
    return "".join(c if c.isprintable() else "?" for c in text)


def query(db_path: Path, args: argparse.Namespace) -> None:
    db = open_database(db_path, "ro")
    try:
        clauses, values = [], []
        for sql, value in (("capture_id = ?", args.capture), ("game_clock >= ?", args.clock_from),
                           ("game_clock <= ?", args.clock_to), ("source = ?", args.source),
                           ("kind GLOB ?", args.kind)):
            if value is not None:
                clauses.append(sql)
                values.append(value)
        where = " WHERE " + " AND ".join(clauses) if clauses else ""
        known = [] if args.show_match_id else [row[0] for row in db.execute("SELECT match_id FROM dota_match")]
        if args.source in (None, "replay") and db.execute("SELECT 1 FROM replay_death LIMIT 1").fetchone():
            print(f"# {REPLAY_NOTE}")
        print("capture_id\tgame_clock\tutc\tsource\tkind\tdetail")
        for capture_id, clock, ts, source, kind, detail in db.execute(
                "SELECT capture_id, game_clock, ts_utc_ms, source, kind, detail FROM v_timeline"
                f"{where} ORDER BY capture_id, game_clock, ts_utc_ms, source, kind", values):
            if source == "gsi":
                detail = json.dumps(detail, ensure_ascii=False)
            detail = printable(detail or "")
            if not args.show_match_id:
                for match_id in known:
                    detail = detail.replace(match_id, "<match_id>")
                detail = LONG_ID.sub("<id>", detail)
            stamp = "-" if ts is None else (dt.datetime(1970, 1, 1) + dt.timedelta(milliseconds=ts)).isoformat(
                timespec="milliseconds") + "Z"
            print("\t".join((capture_id or "-", "-" if clock is None else str(clock), stamp, source,
                             printable(kind or "-"), detail)))
    finally:
        db.close()


# ---------- report ----------


def log_covers(db: sqlite3.Connection, capture_id: str) -> bool:
    """The kept log reaches back to the start of the recording and has lines inside it."""
    return bool(db.execute(
        "SELECT (SELECT MIN(ts_utc_ms) FROM log_event) <= c.started_utc_ms"
        " AND EXISTS (SELECT 1 FROM log_event WHERE capture_id=c.capture_id)"
        " FROM capture c WHERE capture_id=?", (capture_id,)).fetchone()[0])


def ui_on(db: sqlite3.Connection, capture_id: str) -> bool:
    return bool(db.execute("SELECT r.ui_run_id IS NOT NULL FROM capture JOIN run r USING (run_id)"
                           " WHERE capture_id=?", (capture_id,)).fetchone()[0])


def observe(db: sqlite3.Connection, capture_id: str, signal: dict[str, Any]) -> dict[str, Any]:
    """Count one signal in one recording."""
    values: list[Any] = [capture_id]
    if "log" in signal:
        label = signal["log"]
        sql = ("SELECT COUNT(*), MIN(game_clock), NULL FROM log_event"
               " WHERE capture_id=? AND module=? AND event=?")
        values += label.split("/")
        for operator, key in (("=", "where"), (">=", "min")):
            for field, wanted in signal.get(key, {}).items():
                sql += f" AND fields ->> ? {operator} ?"
                values += [field, wanted]
                label += f" {field}{operator}{wanted}"
    elif "gsi" in signal:
        label = f"gsi {signal['gsi']}"
        sql = ("SELECT COUNT(DISTINCT g.seq), MIN(p.game_clock), NULL FROM gsi_change g"
               " JOIN gsi_field f USING (field_id) JOIN gsi_packet p USING (capture_id, seq)"
               " WHERE g.capture_id=? AND g.op='set' AND (f.path=? OR f.path GLOB ?)")
        values += [signal["gsi"], signal["gsi"] + ".*"]
    else:
        label = f"ui trigger {signal['ui']}"
        sql = ("SELECT COUNT(DISTINCT set_id), MIN(game_clock), MIN(set_id)"
               " FROM ui_set, json_each(ui_set.trigger_detail) t"
               " WHERE capture_id=? AND (? = '*' OR t.value ->> 'kind' = ?)")
        values += [signal["ui"], signal["ui"]]
        if "layout_mode" in signal:
            sql += " AND layout_mode=?"
            values.append(signal["layout_mode"])
            label += f" layout_mode={signal['layout_mode']}"
    count, first_clock, first_set = db.execute(sql, values).fetchone()
    found = {"signal": label, "count": count, "first_clock": first_clock}
    if first_set:
        found["first_set"] = first_set
    return found


def happened(db: sqlite3.Connection, capture_id: str, when: dict[str, Any] | None) -> bool | None:
    """Did the triggering condition occur? None: the recording cannot show it."""
    if when is None:
        return None
    if when.get("ui_evidence_on") and not ui_on(db, capture_id):
        return False
    if "log" in when:
        module, event = when["log"].split("/")
        if db.execute("SELECT 1 FROM log_event WHERE capture_id=? AND module=? AND event=?",
                      (capture_id, module, event)).fetchone():
            return True
        return False if log_covers(db, capture_id) else None
    if when.get("recording"):
        return True
    if not db.execute("SELECT 1 FROM gsi_packet WHERE capture_id=?", (capture_id,)).fetchone():
        return None
    if "gsi_clock" in when:
        low, high = db.execute(
            "SELECT MIN(game_clock), MAX(game_clock) FROM gsi_packet WHERE capture_id=?"
            " AND game_state='DOTA_GAMERULES_STATE_GAME_IN_PROGRESS' AND IFNULL(paused, 0)=0",
            (capture_id,)).fetchone()
        return low is not None and low <= when["gsi_clock"] <= high
    states = when["gsi_state"]
    return bool(db.execute(
        f"SELECT 1 FROM gsi_packet WHERE capture_id=? AND game_state IN ({','.join('?' * len(states))})",
        (capture_id, *states)).fetchone())


def evaluate(db: sqlite3.Connection, capture_id: str, entry: dict[str, Any]) -> tuple[str, list[dict[str, Any]]]:
    seen = [found for found in (observe(db, capture_id, s) for s in entry["signals"]) if found["count"]]
    if seen:
        return "signal_seen", seen
    condition = happened(db, capture_id, entry["when"])
    if condition is False:
        return "not_run", []
    observable = all(
        log_covers(db, capture_id) if "log" in s else ui_on(db, capture_id) if "ui" in s else True
        for s in entry["signals"])
    return ("signal_not_seen" if condition and observable else "needs_owner"), []


def report(db_path: Path, args: argparse.Namespace) -> None:
    signals = json.loads(SIGNALS_PATH.read_text(encoding="utf-8"))["criteria"]
    requirements = json.loads(REQUIREMENTS_PATH.read_text(encoding="utf-8"))["requirements"]
    titles = {row["id"]: row["title"] for row in requirements}
    ids = [text.upper().removeprefix("AC-") for text in args.ids]
    unknown = [text for text in ids if text not in titles]
    if unknown:
        raise ToolError("not a requirement id: " + ", ".join(printable(text) for text in unknown))

    db = open_database(db_path, "rw")
    try:
        print(f"Kohbor Lab timeline report (tool {TOOL_VERSION}). A signal is not an acceptance result.")
        captures = db.execute(
            "SELECT capture_id, hero, duration_s, has_footer, packets_dropped, stop_reason, dota_build_state,"
            " client_version, replay_state, match_id FROM v_capture ORDER BY started_utc_ms, capture_id").fetchall()
        print(f"Recordings: {len(captures)}")
        for (capture_id, hero, seconds, footer, dropped, stop, dota, client, replay, match_id) in captures:
            line = (f"  {capture_id}: hero {hero or 'unknown'}, "
                    f"{'unknown' if seconds is None else seconds} s, footer {'yes' if footer else 'no'}, "
                    f"dropped {'unknown' if dropped is None else dropped}, stop {stop or 'unknown'}, "
                    f"Dota build {dota}{'' if client is None else f' (client {client})'}, "
                    f"replay {replay or 'not on disk'}, "
                    f"app log {'covers it' if log_covers(db, capture_id) else 'does not cover it'}")
            if args.show_match_id:
                line += f", match_id {match_id or 'none'}"
            print(printable(line))
        if any(row[8] == "parsed" for row in captures):
            print(f"Note: {REPLAY_NOTE}.")
        rejected = db.execute("SELECT kind, SUM(rows_rejected) FROM ingest_file GROUP BY kind"
                              " HAVING SUM(rows_rejected) > 0 ORDER BY kind").fetchall()
        print("Rejected input: " + (", ".join(f"{kind} {count}" for kind, count in rejected) or "none"))

        for criterion in dict.fromkeys(ids):
            print(f"\n{criterion}: {titles[criterion]}")
            entry = signals.get(criterion)
            if entry is None:
                print("  needs_owner: no signal is mapped for this id")
            elif not captures:
                print("  not_run: there is no recording")
            for row in captures:
                outcome, evidence = evaluate(db, row[0], entry) if entry else ("needs_owner", [])
                insert(db, "ac_check", "INSERT OR REPLACE", capture_id=row[0], criterion_id=criterion,
                       outcome=outcome, tool_version=TOOL_VERSION, evidence=dumps(evidence))
                if entry:
                    detail = "; ".join(
                        f"{e['signal']} x{e['count']}"
                        + ("" if e["first_clock"] is None else f", first at clock {e['first_clock']}")
                        + (f", e.g. set {e['first_set']}" if "first_set" in e else "")
                        for e in evidence)
                    print(f"  {row[0]}: {outcome}" + (f" ({detail})" if detail else ""))
            if entry:
                print(f"  owner's eyes or ears: {entry['owner']}")
        db.commit()
    finally:
        db.close()


# ---------- command line ----------


def build_parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--data-dir", type=Path, help=f"Kohbor app data directory (default: %%APPDATA%%/{APP_ID})")
    common.add_argument("--db", type=Path, help="database file (default: <data-dir>/lab/match-recorder/kohbor-lab.db)")
    shown = argparse.ArgumentParser(add_help=False)
    shown.add_argument("--show-match-id", action="store_true", help="print match ids (they identify the players)")

    parser = argparse.ArgumentParser(description="Local timeline of Lab match recordings (LAB-004).")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build", parents=[common], help="rebuild the database from the files")
    filters = commands.add_parser("query", parents=[common, shown], help="print the filtered timeline")
    filters.add_argument("--capture", help="capture_id")
    filters.add_argument("--from", dest="clock_from", type=int, help="first game clock second")
    filters.add_argument("--to", dest="clock_to", type=int, help="last game clock second")
    filters.add_argument("--source", choices=("gsi", "log", "ui", "replay"))
    filters.add_argument("--kind", help="GSI path, module/event or UI trigger; * matches any text")
    reporting = commands.add_parser("report", parents=[common, shown], help="look for the signals of requirement ids")
    reporting.add_argument("ids", nargs="+", metavar="ID", help="requirement id, for example ALERT-008")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    try:
        data_dir = args.data_dir
        if data_dir is None:
            if not os.environ.get("APPDATA"):
                raise ToolError("APPDATA is not set; give --data-dir")
            data_dir = Path(os.environ["APPDATA"]) / APP_ID
        data_dir = data_dir.resolve()
        if not data_dir.is_dir():
            raise ToolError("the data directory does not exist")
        db_path = (args.db or data_dir / "lab" / "match-recorder" / "kohbor-lab.db").absolute()
        if args.command == "build":
            build(data_dir, db_path)
        elif args.command == "query":
            query(db_path, args)
        else:
            check_database_path(data_dir, db_path)
            report(db_path, args)
        return 0
    # No message below may carry a path: it can hold the Windows user name.
    except ToolError as error:
        print(f"error: {error}", file=sys.stderr)
    except OSError as error:
        print(f"error: {type(error).__name__}: {error.strerror or 'file error'}", file=sys.stderr)
    except sqlite3.Error as error:
        print(f"error: database: {error}", file=sys.stderr)
    except Exception as error:
        line = traceback.extract_tb(error.__traceback__)[-1].lineno
        print(f"error: {type(error).__name__} at line {line}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
