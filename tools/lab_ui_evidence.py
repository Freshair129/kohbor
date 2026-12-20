#!/usr/bin/env python3
"""Verify and locally pack Kohbor LAB-003 UI evidence sets.

The index hashes the compact JSON bytes of each line without its LF. This tool
uses the checked-in LAB-003 schemas and never uses JSON names as filesystem
paths; folder names and image file names are found by scanning their parents.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import stat
import sys
import tempfile
from dataclasses import dataclass, field
from functools import lru_cache
from pathlib import Path
from typing import Any, BinaryIO, Callable


RUN_PATTERN = re.compile(
    r"[0-9]{8}T[0-9]{6}Z-uie-([0-9a-f]{9}|nosha)(-dirty)?-[0-9a-hjkmnp-tv-z]{5}\Z"
)
EVIDENCE_PATTERN = re.compile(
    r"([0-9]{8}T[0-9]{6}Z-uie-([0-9a-f]{9}|nosha)(-dirty)?-[0-9a-hjkmnp-tv-z]{5})\.e([0-9]{4,6})\Z"
)
SHA256_PATTERN = re.compile(r"[a-f0-9]{64}\Z")
SCHEMA_DIR = (
    Path(__file__).resolve().parent.parent
    / "apps"
    / "desktop"
    / "src-tauri"
    / "src"
    / "lab_ui_evidence"
    / "schema"
)
MESSAGE = "This detects accidental damage and renaming; it is not a signature."

STATUS_OK = "verified"
STATUS_UNINDEXED = "saved-not-indexed"
STATUS_MISSING = "missing file"
STATUS_HASH = "hash mismatch"

ROLE_SLUGS = {
    "dota_monitor": "dota-monitor",
    "kohbor_monitor": "kohbor-monitor",
    "shared_monitor": "shared-monitor",
    "kohbor_view": "kohbor-view",
}
TRIGGER_SOURCES = {
    "phase_changed": "host",
    "draft_screen_changed": "host",
    "idle_headline_changed": "renderer",
    "live_layout_changed": "renderer",
    "window_settled": "host",
    "popover_opened": "renderer",
    "topology_changed": "host",
    "state_disagreement": "host",
    "renderer_silent": "host",
    "manual": "manual",
    "interval": "timer",
}
EXPECTED_ROLES = {
    "two_monitor_split": {"dota_monitor", "kohbor_monitor", "kohbor_view"},
    "single_monitor_shared": {"shared_monitor", "kohbor_view"},
    "multi_monitor_same": {"shared_monitor", "kohbor_view"},
    "kohbor_only": {"dota_monitor", "kohbor_monitor", "kohbor_view"},
    "dota_only": {"dota_monitor", "kohbor_monitor", "kohbor_view"},
    "neither": {"dota_monitor", "kohbor_monitor", "shared_monitor", "kohbor_view"},
    "unknown": set(),
}


class RecordError(ValueError):
    """A JSON record is malformed or violates the checked-in LAB schema."""


class IoSafetyError(OSError):
    """A candidate path is not a regular, non-reparse file or directory."""


@dataclass
class FileDigest:
    name: str
    path: Path
    byte_size: int
    sha256: str


@dataclass
class SetVerification:
    evidence_id: str | None
    status: str
    detail: str
    folder_name: str | None = None
    folder_path: Path | None = field(default=None, repr=False)
    set_json_bytes: bytes | None = field(default=None, repr=False)
    set_sha256: str | None = None
    record: dict[str, Any] | None = field(default=None, repr=False)
    files: list[FileDigest] = field(default_factory=list, repr=False)
    index_n: int | None = None

    def to_json(self) -> dict[str, Any]:
        return {
            "evidence_id": self.evidence_id,
            "status": self.status,
            "detail": self.detail,
            "folder": self.folder_name,
            "index_line": self.index_n,
            "set_sha256": self.set_sha256,
        }


@dataclass
class IndexEntry:
    line_n: int
    record: dict[str, Any]
    raw: bytes
    end_offset: int


@dataclass
class RunVerification:
    run_folder: Path
    run_id: str | None
    status: str
    detail: str
    manifest_ok: bool = False
    run_json_bytes: bytes | None = field(default=None, repr=False)
    index_bytes: bytes | None = field(default=None, repr=False)
    valid_lines: list[IndexEntry] = field(default_factory=list, repr=False)
    set_results: list[SetVerification] = field(default_factory=list)
    partial_folders: list[str] = field(default_factory=list)
    truncated_tail_line: int | None = None
    chain_broken_line: int | None = None

    def to_json(self) -> dict[str, Any]:
        return {
            "run": {
                "run_id": self.run_id,
                "status": self.status,
                "detail": self.detail,
                "verified_index_lines": len(self.valid_lines),
                "truncated_tail_line": self.truncated_tail_line,
                "chain_broken_line": self.chain_broken_line,
            },
            "sets": [item.to_json() for item in self.set_results],
            "incomplete_partials": list(self.partial_folders),
            "message": MESSAGE,
        }

    def render_text(self) -> str:
        lines = [f"RUN {self.run_id or '(unknown)'}: {self.status} - {self.detail}"]
        for item in self.set_results:
            identity = item.evidence_id or "(unknown evidence_id)"
            line = f"SET {identity}: {item.status} - {item.detail}"
            if item.index_n is not None:
                line += f" (index line {item.index_n})"
            lines.append(line)
        for folder in self.partial_folders:
            lines.append(f"INCOMPLETE {folder}: .partial folder; not verified (informational)")
        verified = sum(item.status == STATUS_OK for item in self.set_results)
        unindexed = sum(item.status == STATUS_UNINDEXED for item in self.set_results)
        failed = sum(item.status not in {STATUS_OK, STATUS_UNINDEXED} for item in self.set_results)
        tail = f"; truncated tail at line {self.truncated_tail_line}" if self.truncated_tail_line is not None else ""
        lines.append(
            f"SUMMARY: run {self.status}; {verified} verified, {unindexed} saved-not-indexed, "
            f"{failed} failed, {len(self.partial_folders)} incomplete partial folder(s){tail}. {MESSAGE}"
        )
        return "\n".join(lines)

    def exits_successfully(self) -> bool:
        return (
            self.status == STATUS_OK
            and self.truncated_tail_line is None
            and all(item.status == STATUS_OK for item in self.set_results)
        )


@lru_cache(maxsize=1)
def _load_schemas() -> tuple[dict[str, Any], dict[str, Any], dict[str, Any], dict[str, Any]]:
    names = ("defs.json", "run.json", "set.json", "index-line.json")
    documents: list[dict[str, Any]] = []
    for name in names:
        path = SCHEMA_DIR / name
        try:
            value = _decode_json(path.read_bytes())
        except (OSError, RecordError) as exc:
            raise RecordError(f"cannot load LAB-003 schema {name}: {exc}") from exc
        if not isinstance(value, dict):
            raise RecordError(f"LAB-003 schema {name} is not an object")
        documents.append(value)
    return documents[0], documents[1], documents[2], documents[3]


def _object_without_duplicates(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise RecordError(f"duplicate JSON property {key!r}")
        result[key] = value
    return result


def _reject_json_constant(value: str) -> None:
    raise RecordError(f"non-JSON numeric constant {value}")


def _decode_json(raw: bytes) -> Any:
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise RecordError("JSON is not UTF-8") from exc
    try:
        return json.loads(
            text,
            object_pairs_hook=_object_without_duplicates,
            parse_constant=_reject_json_constant,
        )
    except RecordError:
        raise
    except Exception as exc:
        raise RecordError(f"invalid JSON: {exc}") from exc


def _pointer(document: Any, fragment: str) -> Any:
    if not fragment:
        return document
    if not fragment.startswith("/"):
        raise RecordError(f"unsupported schema fragment #{fragment}")
    value = document
    for token in fragment[1:].split("/"):
        token = token.replace("~1", "/").replace("~0", "~")
        if isinstance(value, list):
            try:
                value = value[int(token)]
            except (ValueError, IndexError) as exc:
                raise RecordError(f"unresolved schema pointer #{fragment}") from exc
        elif isinstance(value, dict) and token in value:
            value = value[token]
        else:
            raise RecordError(f"unresolved schema pointer #{fragment}")
    return value


def _schema_type_matches(value: Any, expected: str) -> bool:
    if expected == "object":
        return isinstance(value, dict)
    if expected == "array":
        return isinstance(value, list)
    if expected == "string":
        return isinstance(value, str)
    if expected == "boolean":
        return isinstance(value, bool)
    if expected == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if expected == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    if expected == "null":
        return value is None
    raise RecordError(f"unsupported schema type {expected!r}")


def _json_equal(left: Any, right: Any) -> bool:
    if isinstance(left, bool) != isinstance(right, bool):
        return False
    if isinstance(left, (int, float)) and not isinstance(left, bool):
        return isinstance(right, (int, float)) and not isinstance(right, bool) and left == right
    if isinstance(left, list) and isinstance(right, list):
        return len(left) == len(right) and all(_json_equal(a, b) for a, b in zip(left, right))
    if isinstance(left, dict) and isinstance(right, dict):
        return left.keys() == right.keys() and all(_json_equal(left[key], right[key]) for key in left)
    return type(left) is type(right) and left == right


def _validate_schema(
    value: Any,
    schema: dict[str, Any],
    root: dict[str, Any],
    defs: dict[str, Any],
    path: str,
) -> None:
    ref = schema.get("$ref")
    if ref is not None:
        if not isinstance(ref, str):
            raise RecordError(f"{path}: invalid schema reference")
        resource, marker, fragment = ref.partition("#")
        if not marker:
            raise RecordError(f"{path}: unsupported schema reference {ref!r}")
        if resource in {"", "run", "set", "index-line"}:
            target = root
        elif resource in {"defs", "defs.json"}:
            target = defs
        else:
            raise RecordError(f"{path}: unsupported schema resource {resource!r}")
        target_schema = _pointer(target, fragment)
        if not isinstance(target_schema, dict):
            raise RecordError(f"{path}: schema reference is not an object")
        _validate_schema(value, target_schema, target, defs, path)

    expected = schema.get("type")
    if expected is not None:
        types = expected if isinstance(expected, list) else [expected]
        if not any(_schema_type_matches(value, kind) for kind in types):
            raise RecordError(f"{path}: expected type {expected!r}")
    if "const" in schema and not _json_equal(value, schema["const"]):
        raise RecordError(f"{path}: value does not match const")
    if "enum" in schema and not any(_json_equal(value, allowed) for allowed in schema["enum"]):
        raise RecordError(f"{path}: value is outside the allowed enum")
    pattern = schema.get("pattern")
    if pattern is not None and isinstance(value, str) and re.search(pattern, value) is None:
        raise RecordError(f"{path}: string does not match its pattern")
    if schema.get("format") == "date-time" and isinstance(value, str) and not _valid_utc(value):
        raise RecordError(f"{path}: invalid date-time")

    if isinstance(value, dict):
        required = schema.get("required", [])
        if not isinstance(required, list) or any(not isinstance(item, str) for item in required):
            raise RecordError(f"{path}: invalid required list in schema")
        missing = [name for name in required if name not in value]
        if missing:
            raise RecordError(f"{path}: missing required property {missing[0]!r}")
        properties = schema.get("properties", {})
        if not isinstance(properties, dict):
            raise RecordError(f"{path}: invalid properties in schema")
        for name, child_schema in properties.items():
            if name in value:
                _validate_schema(value[name], child_schema, root, defs, f"{path}.{name}")
        additional = schema.get("additionalProperties", True)
        for name in value.keys() - properties.keys():
            if additional is False:
                raise RecordError(f"{path}: unexpected property {name!r}")
            if isinstance(additional, dict):
                _validate_schema(value[name], additional, root, defs, f"{path}.{name}")
    if isinstance(value, list):
        if len(value) < schema.get("minItems", 0):
            raise RecordError(f"{path}: too few array items")
        item_schema = schema.get("items")
        if isinstance(item_schema, dict):
            for index, item in enumerate(value):
                _validate_schema(item, item_schema, root, defs, f"{path}[{index}]")
        if schema.get("uniqueItems") is True:
            encoded = [json.dumps(item, sort_keys=True, separators=(",", ":")) for item in value]
            if len(encoded) != len(set(encoded)):
                raise RecordError(f"{path}: array items are not unique")
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        if "minimum" in schema and value < schema["minimum"]:
            raise RecordError(f"{path}: number is below its minimum")
        if "maximum" in schema and value > schema["maximum"]:
            raise RecordError(f"{path}: number is above its maximum")
        if "exclusiveMinimum" in schema and value <= schema["exclusiveMinimum"]:
            raise RecordError(f"{path}: number is not above its exclusive minimum")

    for keyword in ("anyOf", "oneOf"):
        choices = schema.get(keyword)
        if choices is None:
            continue
        matched = 0
        for choice in choices:
            try:
                _validate_schema(value, choice, root, defs, path)
            except RecordError:
                continue
            matched += 1
        if (keyword == "anyOf" and matched == 0) or (keyword == "oneOf" and matched != 1):
            raise RecordError(f"{path}: value does not match {keyword}")


def _valid_sha256(value: Any) -> bool:
    return isinstance(value, str) and SHA256_PATTERN.fullmatch(value) is not None


def _run_parts(value: Any) -> tuple[str, bool] | None:
    if not isinstance(value, str):
        return None
    match = RUN_PATTERN.fullmatch(value)
    if match is None:
        return None
    return match.group(1), match.group(2) is not None


def _evidence_parts(value: Any) -> tuple[str, int] | None:
    if not isinstance(value, str):
        return None
    match = EVIDENCE_PATTERN.fullmatch(value)
    if match is None:
        return None
    seq = int(match.group(4))
    if not 1 <= seq <= 999_999:
        return None
    return match.group(1), seq


def _safe_segment(value: Any) -> bool:
    if (
        not isinstance(value, str)
        or not value
        or value in {".", ".."}
        or ".." in value
        or value.endswith((".", " "))
        or not value.isascii()
        or re.fullmatch(r"[A-Za-z0-9._-]+", value) is None
    ):
        return False
    stem = value.split(".", 1)[0].lower()
    numbered_device = len(stem) == 4 and stem[:3] in {"com", "lpt"} and stem[3] in "123456789"
    return stem not in {"con", "prn", "aux", "nul"} and not numbered_device


def _valid_utc(value: str) -> bool:
    match = re.fullmatch(
        r"([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.([0-9]+))?(Z|[+-][0-9]{2}:[0-9]{2})",
        value,
    )
    if match is None:
        return False
    year, month, day, hour, minute, second = (int(match.group(i)) for i in range(1, 7))
    leap = year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
    month_days = (31, 29 if leap else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)
    if not 1 <= month <= 12 or not 1 <= day <= month_days[month - 1]:
        return False
    if hour > 23 or minute > 59 or second > 60:
        return False
    zone = match.group(8)
    if zone != "Z":
        return int(zone[1:3]) <= 23 and int(zone[4:6]) <= 59
    return True


def _validate_topology(value: dict[str, Any], path: str) -> None:
    if not isinstance(value, dict) or not isinstance(value.get("topology_seq"), int) or isinstance(value.get("topology_seq"), bool) or value["topology_seq"] < 1:
        raise RecordError(f"{path}: topology sequence must be positive")
    monitors = value.get("monitors")
    count = value.get("monitor_count")
    if count is not None and count != len(monitors):
        raise RecordError(f"{path}: monitor_count does not match monitors")
    for monitor in monitors:
        rect = monitor["rect"]
        if rect["width"] == 0 or rect["height"] == 0:
            raise RecordError(f"{path}: monitor dimensions must be positive")
        roles = monitor["roles"]
        if len(roles) != len(set(roles)):
            raise RecordError(f"{path}: monitor roles are repeated")
        scale = monitor["scale_factor"]
        if scale is not None and scale <= 0:
            raise RecordError(f"{path}: monitor scale must be positive")


def _validate_run_model(record: dict[str, Any]) -> None:
    run_id = record["run_id"]
    parts = _run_parts(run_id)
    if parts is None:
        raise RecordError("run_id does not match the LAB-003 grammar")
    build = record["build"]
    git_sha = build["git_sha_short"]
    dirty = build["git_dirty"]
    expected_sha, expected_dirty = parts
    if expected_sha == "nosha":
        if git_sha is not None or dirty is not None or expected_dirty:
            raise RecordError("run_id and null build identity disagree")
    elif git_sha != expected_sha or dirty is not expected_dirty:
        raise RecordError("run_id and build short SHA or dirty flag disagree")
    exe_hash = build["exe_sha256"]
    if build["exe_sha256_state"] == "hashed":
        if not _valid_sha256(exe_hash):
            raise RecordError("hashed exe_sha256 is invalid")
    elif exe_hash is not None:
        raise RecordError("unreadable exe_sha256 must be null")
    machine_tag = record["machine"]["machine_tag"]
    if machine_tag is not None and re.fullmatch(r"[a-f0-9]{8}", machine_tag) is None:
        raise RecordError("machine_tag is invalid")
    first_log_file = record["log"]["first_log_file"]
    if first_log_file is not None and (
        "/" in first_log_file or "\\" in first_log_file or first_log_file in {".", ".."}
    ):
        raise RecordError("log.first_log_file must be a file name, not a path")
    _validate_topology(record["topology_at_start"], "topology_at_start")


def _validate_run_record(record: Any, defs: dict[str, Any], schema: dict[str, Any]) -> str:
    if not isinstance(record, dict):
        raise RecordError("run.json is not an object")
    _validate_schema(record, schema, schema, defs, "run.json")
    _validate_run_model(record)
    return record["run_id"]


def _validate_set_model(record: dict[str, Any]) -> None:
    evidence_id = record["evidence_id"]
    evidence_parts = _evidence_parts(evidence_id)
    if evidence_parts is None:
        raise RecordError("evidence_id does not match the LAB-003 grammar")
    run_id, seq = evidence_parts
    if record["run_id"] != run_id or record["seq"] != seq:
        raise RecordError("set run_id, evidence_id, and seq disagree")
    if evidence_id != f"{run_id}.e{seq:04d}":
        raise RecordError("evidence_id is not the zero-padded id for seq")
    if not _safe_segment(record["folder"]):
        raise RecordError("set folder is not a safe path segment")
    triggers = record["triggers"]
    if not triggers:
        raise RecordError("set has no trigger")
    last_trigger_ms = -1
    for trigger in triggers:
        kind = trigger["kind"]
        if kind == "interval" or trigger["source"] != TRIGGER_SOURCES[kind]:
            raise RecordError("set trigger is disabled or has a mismatched source")
        if trigger["fired_mono_ms"] < last_trigger_ms:
            raise RecordError("set triggers are not in firing order")
        last_trigger_ms = trigger["fired_mono_ms"]

    topology = record["topology"]
    _validate_topology(topology, "topology")
    roles: list[str] = []
    for artifact in record["artifacts"]:
        role = artifact["role"]
        if not _safe_segment(artifact["file"]):
            raise RecordError("artifact file is not a safe path segment")
        if artifact["artifact_id"] != f"{evidence_id}.{ROLE_SLUGS[role]}":
            raise RecordError("artifact_id does not match evidence_id and role")
        if not _valid_sha256(artifact["sha256"]):
            raise RecordError("artifact SHA-256 is invalid")
        if artifact["format"] != "png" or artifact["byte_size"] <= 0:
            raise RecordError("artifact format or byte_size is invalid")
        if artifact["pixel_width"] <= 0 or artifact["pixel_height"] <= 0:
            raise RecordError("artifact dimensions must be positive")
        if artifact["pixel_check"]["all_black"] or artifact["pixel_check"]["single_colour"]:
            raise RecordError("saved artifact failed its pixel check")
        for name in ("monitor_rect", "source_rect"):
            rect = artifact[name]
            if rect is not None and (rect["width"] == 0 or rect["height"] == 0):
                raise RecordError(f"artifact {name} dimensions must be positive")
        scale = artifact["scale_factor"]
        if scale is not None and scale <= 0:
            raise RecordError("artifact scale factor must be positive")
        if role in roles:
            raise RecordError("artifact role is repeated")
        roles.append(role)

    unavailable_roles: list[str] = []
    for unavailable in record["unavailable"]:
        role = unavailable["target"]
        if role in ROLE_SLUGS:
            if role in unavailable_roles:
                raise RecordError("unavailable artifact role is repeated")
            if role in roles:
                raise RecordError("artifact cannot be both saved and unavailable")
            unavailable_roles.append(role)
    expected = EXPECTED_ROLES[topology["class"]]
    if expected - set(roles) - set(unavailable_roles):
        raise RecordError("an expected artifact role is neither saved nor unavailable")
    if topology["class"] != "unknown" and (set(roles) | set(unavailable_roles)) - expected:
        raise RecordError("artifact role is invalid for the topology")
    if topology["class"] == "neither" and record["artifacts"]:
        raise RecordError("neither topology cannot have image artifacts")

    renderer = record["state"]["renderer"]
    if renderer["source"] != "renderer_reported":
        raise RecordError("renderer source must remain explicitly reported")
    report_fields = (
        "report_seq", "report_age_ms", "page", "field_kind", "idle_headline", "layout_mode",
        "arrangement", "card_form", "card_sections", "too_small", "second_monitor_setting",
        "pinned_side", "popover", "measured_box", "viewport", "phase_seen", "host_lost", "locale",
    )
    has_report = any(renderer[name] is not None for name in report_fields)
    if renderer["report_state"] == "never" and has_report:
        raise RecordError("never renderer report must have null report fields")
    if renderer["report_state"] in {"fresh", "stale"} and any(
        renderer[name] is None for name in ("report_seq", "report_age_ms", "page")
    ):
        raise RecordError("reported renderer state needs sequence, age, and page")
    if not _valid_utc(record["captured_at_utc"]):
        raise RecordError("captured_at_utc is invalid")
    budget = record["budget"]
    if budget["total_cap_bytes"] == 0 or budget["total_bytes_after"] > budget["total_cap_bytes"]:
        raise RecordError("budget snapshot is invalid")


def _validate_set_record(record: Any, defs: dict[str, Any], schema: dict[str, Any]) -> str:
    if not isinstance(record, dict):
        raise RecordError("set.json is not an object")
    for_comment = dict(record)
    has_comment = "$comment" in for_comment
    comment = for_comment.pop("$comment", None)
    if has_comment and not isinstance(comment, str):
        raise RecordError("top-level $comment must be a string")
    _validate_schema(for_comment, schema, schema, defs, "set.json")
    _validate_set_model(for_comment)
    return for_comment["evidence_id"]


INDEX_VARIANTS: dict[str, tuple[set[str], set[str]]] = {
    "run_started": ({"run_json_sha256"}, {"run_json_sha256"}),
    "set_saved": (
        {"evidence_id", "seq", "folder", "set_sha256", "trigger", "topology_class", "host_phase", "artifacts", "unavailable", "bytes", "skipped_since_last"},
        {"evidence_id", "seq", "folder", "set_sha256", "trigger", "topology_class", "host_phase", "idle_headline", "layout", "artifacts", "unavailable", "bytes", "skipped_since_last"},
    ),
    "set_failed": ({"seq", "code"}, {"seq", "code"}),
    "capture_paused": ({"by"}, {"by"}),
    "capture_resumed": ({"by"}, {"by"}),
    "topology_changed": ({"topology_seq", "class"}, {"topology_seq", "class"}),
    "flap_suppressed": ({"pair", "count", "suppress_ms"}, {"pair", "count", "suppress_ms"}),
    "run_budget_reached": ({"which"}, {"which"}),
    "cap_reached": ({"total_bytes", "cap_bytes"}, {"total_bytes", "cap_bytes"}),
    "partial_removed": ({"of_run_id", "folder"}, {"of_run_id", "folder"}),
    "run_closed": ({"sets", "bytes", "skipped_total"}, {"sets", "bytes", "skipped_total"}),
}
INDEX_COMMON = {"type", "v", "n", "run_id", "at_utc", "mono_ms", "prev_sha256"}


def _is_int(value: Any, minimum: int = 0) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= minimum


def _index_map(value: Any) -> bool:
    return isinstance(value, dict) and all(isinstance(key, str) and _is_int(count) for key, count in value.items())


def _decode_index_line(record: Any) -> str:
    if not isinstance(record, dict):
        raise RecordError("index line is not an object")
    kind = record.get("type")
    if not isinstance(kind, str) or kind not in INDEX_VARIANTS:
        raise RecordError("index type cannot be deserialized")
    required, optional = INDEX_VARIANTS[kind]
    allowed = INDEX_COMMON | optional
    missing = (INDEX_COMMON | required) - record.keys()
    if missing:
        raise RecordError(f"index line is missing {sorted(missing)[0]}")
    if record.keys() - allowed:
        raise RecordError(f"index line has unknown property {sorted(record.keys() - allowed)[0]}")
    if not _is_int(record["v"]) or not _is_int(record["n"]) or not _is_int(record["mono_ms"]):
        raise RecordError("index common integer cannot be deserialized")
    if not isinstance(record["run_id"], str) or _run_parts(record["run_id"]) is None:
        raise RecordError("index run_id cannot be deserialized")
    if not isinstance(record["at_utc"], str) or not isinstance(record["prev_sha256"], str):
        raise RecordError("index common string cannot be deserialized")

    integer_fields = {
        "set_saved": ("seq", "artifacts", "unavailable", "bytes"),
        "set_failed": ("seq",),
        "topology_changed": ("topology_seq",),
        "flap_suppressed": ("count", "suppress_ms"),
        "cap_reached": ("total_bytes", "cap_bytes"),
        "run_closed": ("sets", "bytes"),
    }
    for name in integer_fields.get(kind, ()):
        if not _is_int(record.get(name)):
            raise RecordError(f"index {name} cannot be deserialized")
    string_fields = {
        "run_started": ("run_json_sha256",),
        "set_saved": ("folder", "set_sha256", "trigger", "topology_class"),
        "set_failed": ("code",),
        "topology_changed": ("class",),
        "flap_suppressed": ("pair",),
        "partial_removed": ("folder",),
    }
    for name in string_fields.get(kind, ()):
        if not isinstance(record.get(name), str):
            raise RecordError(f"index {name} cannot be deserialized")
    if kind == "set_saved":
        if _evidence_parts(record.get("evidence_id")) is None:
            raise RecordError("index evidence_id cannot be deserialized")
        for name in ("host_phase", "idle_headline", "layout"):
            if name in record and record[name] is not None and not isinstance(record[name], str):
                raise RecordError(f"index {name} cannot be deserialized")
        if not _index_map(record["skipped_since_last"]):
            raise RecordError("index skipped_since_last cannot be deserialized")
    if kind in {"capture_paused", "capture_resumed"} and record.get("by") not in {"owner", "cap", "error"}:
        raise RecordError("index pause reason cannot be deserialized")
    if kind == "run_budget_reached" and record.get("which") not in {"auto_sets", "manual_sets", "bytes"}:
        raise RecordError("index budget reason cannot be deserialized")
    if kind == "partial_removed" and (
        not isinstance(record.get("of_run_id"), str) or _run_parts(record["of_run_id"]) is None
    ):
        raise RecordError("index of_run_id cannot be deserialized")
    if kind == "run_closed" and not _index_map(record["skipped_total"]):
        raise RecordError("index skipped_total cannot be deserialized")
    return kind


def _validate_index_model(record: dict[str, Any], kind: str) -> None:
    if record["v"] != 1 or record["n"] == 0 or not _valid_sha256(record["prev_sha256"]):
        raise RecordError("index common fields are invalid")
    if not _valid_utc(record["at_utc"]):
        raise RecordError("index at_utc is invalid")
    if kind == "run_started":
        if not _valid_sha256(record["run_json_sha256"]) or record["run_json_sha256"] != record["prev_sha256"]:
            raise RecordError("run_started hash must bind run.json")
    elif kind == "set_saved":
        seq = record["seq"]
        evidence = _evidence_parts(record["evidence_id"])
        if (
            seq == 0
            or evidence != (record["run_id"], seq)
            or record["evidence_id"] != f"{record['run_id']}.e{seq:04d}"
        ):
            raise RecordError("set_saved evidence_id and sequence disagree")
        if not _safe_segment(record["folder"]) or not _valid_sha256(record["set_sha256"]):
            raise RecordError("set_saved folder or set hash is invalid")
        if record["host_phase"] == "":
            raise RecordError("set_saved host_phase is empty")
        if any(record.get(name) == "" for name in ("idle_headline", "layout")):
            raise RecordError("set_saved optional label is empty")
    elif kind == "set_failed":
        if record["seq"] == 0 or not record["code"]:
            raise RecordError("set_failed fields are invalid")
    elif kind == "partial_removed" and not _safe_segment(record["folder"]):
        raise RecordError("partial_removed folder is unsafe")
    elif kind == "flap_suppressed" and record["count"] == 0:
        raise RecordError("flap_suppressed count must be positive")


def _is_reparse_point(info: os.stat_result) -> bool:
    reparse_flag = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
    return bool(getattr(info, "st_file_attributes", 0) & reparse_flag)


def _is_real_directory(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    return stat.S_ISDIR(info.st_mode) and not _is_reparse_point(info)


def _is_regular_path(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    return stat.S_ISREG(info.st_mode) and not _is_reparse_point(info)


def _absolute_path_chain(path: Path, root: Path) -> tuple[Path, Path, list[Path], str]:
    root_path = Path(os.path.abspath(os.fspath(root)))
    path_path = Path(os.path.abspath(os.fspath(path)))
    try:
        relative = path_path.relative_to(root_path)
    except ValueError as exc:
        raise IoSafetyError(f"{path.name!r}: path is outside the run folder") from exc
    if not relative.parts:
        raise IoSafetyError(".: expected a file path below the run folder")
    chain = [root_path]
    current = root_path
    for part in relative.parts:
        current = current / part
        chain.append(current)
    return root_path, path_path, chain, relative.as_posix()


def _check_path_components(
    path: Path,
    root: Path,
    *,
    lstat: Callable[[str | os.PathLike[str]], os.stat_result] = os.lstat,
) -> tuple[Path, Path, str]:
    root_path, path_path, chain, relative = _absolute_path_chain(path, root)
    for index, component in enumerate(chain):
        label = "." if index == 0 else Path(*component.relative_to(root_path).parts).as_posix()
        try:
            info = lstat(component)
        except OSError as exc:
            raise IoSafetyError(f"{label}: cannot inspect path component: {exc}") from exc
        if stat.S_ISLNK(info.st_mode) or _is_reparse_point(info):
            raise IoSafetyError(f"{label}: symlink or reparse point is not allowed")
        if index < len(chain) - 1 and not stat.S_ISDIR(info.st_mode):
            raise IoSafetyError(f"{label}: path component is not a directory")
    return root_path, path_path, relative


def _realpath_is_inside(path: Path, root: Path) -> bool:
    real_path = os.path.normcase(os.path.realpath(os.fspath(path)))
    real_root = os.path.normcase(os.path.realpath(os.fspath(root)))
    try:
        return os.path.commonpath((real_root, real_path)) == real_root
    except ValueError:
        return False


def _open_regular_file(path: Path, root: Path | None = None) -> BinaryIO:
    if root is None:
        path_path = Path(os.path.abspath(os.fspath(path)))
        relative = path_path.name
        if not _is_regular_path(path_path):
            raise IoSafetyError(f"{relative!r} is not a regular, non-reparse file")
        root_path = None
    else:
        root_path, path_path, relative = _check_path_components(path, root)
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
    try:
        descriptor = os.open(str(path_path), flags)
    except OSError as exc:
        raise IoSafetyError(f"{relative}: cannot safely open file: {exc}") from exc
    try:
        opened_info = os.fstat(descriptor)
        try:
            path_info = os.lstat(path_path)
        except OSError as exc:
            raise IoSafetyError(f"{relative}: cannot inspect path after opening: {exc}") from exc
        if not os.path.samestat(opened_info, path_info):
            raise IoSafetyError(f"{relative}: file identity changed while opening")
        if (
            not stat.S_ISREG(opened_info.st_mode)
            or stat.S_ISLNK(path_info.st_mode)
            or _is_reparse_point(opened_info)
            or _is_reparse_point(path_info)
        ):
            raise IoSafetyError(f"{relative}: path is not a regular, non-reparse file")
        if root_path is not None:
            _check_path_components(path_path, root_path)
            if not _realpath_is_inside(path_path, root_path):
                raise IoSafetyError(f"{relative}: resolved path is outside the run folder")
        return os.fdopen(descriptor, "rb")
    except BaseException:
        os.close(descriptor)
        raise


def _read_regular_file(path: Path, root: Path | None = None) -> bytes:
    with _open_regular_file(path, root) as handle:
        return handle.read()


def _hash_regular_file(path: Path, root: Path | None = None) -> tuple[int, str]:
    size = 0
    digest = hashlib.sha256()
    with _open_regular_file(path, root) as handle:
        while True:
            chunk = handle.read(1024 * 1024)
            if not chunk:
                break
            size += len(chunk)
            digest.update(chunk)
    return size, digest.hexdigest()


def _scan_set_folder(
    folder: Path,
    run_folder: Path,
    run_id: str | None,
    defs: dict[str, Any],
    set_schema: dict[str, Any],
) -> SetVerification:
    candidate = SetVerification(None, STATUS_HASH, "set record has not been checked", folder.name, folder)
    if not _is_real_directory(folder):
        candidate.detail = "set folder is not a real directory"
        return candidate
    set_json_path = folder / "set.json"
    try:
        raw = _read_regular_file(set_json_path, run_folder)
    except OSError as exc:
        candidate.status = STATUS_MISSING
        candidate.detail = f"set.json is missing or unsafe: {exc}"
        return candidate
    candidate.set_json_bytes = raw
    candidate.set_sha256 = hashlib.sha256(raw).hexdigest()
    try:
        record = _decode_json(raw)
        if isinstance(record, dict) and isinstance(record.get("evidence_id"), str):
            candidate.evidence_id = record["evidence_id"]
        _validate_set_record(record, defs, set_schema)
        if run_id is not None and record["run_id"] != run_id:
            raise RecordError("set run_id does not match its run folder")
        candidate.record = record
    except RecordError as exc:
        candidate.status = STATUS_HASH
        candidate.detail = f"invalid set.json: {exc}"
        return candidate

    try:
        children = sorted(folder.iterdir(), key=lambda item: item.name.casefold())
    except OSError as exc:
        candidate.status = STATUS_MISSING
        candidate.detail = f"cannot scan set folder: {exc}"
        return candidate
    files: list[FileDigest] = []
    for child in children:
        if child.name == "set.json":
            continue
        if not _safe_segment(child.name):
            candidate.status = STATUS_HASH
            candidate.detail = "set folder contains an unsafe file name"
            return candidate
        try:
            info = child.lstat()
        except OSError as exc:
            candidate.status = STATUS_MISSING
            candidate.detail = f"cannot inspect set entry {child.name!r}: {exc}"
            return candidate
        if not stat.S_ISREG(info.st_mode) or _is_reparse_point(info):
            candidate.status = STATUS_HASH
            relative = child.relative_to(run_folder).as_posix()
            if stat.S_ISLNK(info.st_mode) or _is_reparse_point(info):
                candidate.detail = f"unsafe path {relative}: symlink or reparse point is not allowed"
            else:
                candidate.detail = f"set entry {relative} is not a regular file"
            return candidate
        try:
            size, digest = _hash_regular_file(child, run_folder)
        except OSError as exc:
            candidate.status = STATUS_MISSING
            candidate.detail = f"cannot read set entry {child.name!r}: {exc}"
            return candidate
        files.append(FileDigest(child.name, child, size, digest))
    candidate.files = files
    for artifact in candidate.record["artifacts"]:
        matched = any(
            item.sha256 == artifact["sha256"] and item.byte_size == artifact["byte_size"]
            for item in candidate.files
        )
        if not matched:
            named = next((item for item in candidate.files if item.name == artifact["file"]), None)
            if named is not None:
                candidate.status = STATUS_HASH
                candidate.detail = f"artifact hint {artifact['file']!r} has different bytes"
            else:
                candidate.status = STATUS_MISSING
                candidate.detail = f"no file with artifact SHA-256 {artifact['sha256']} and byte_size was found"
            return candidate
    candidate.status = STATUS_UNINDEXED
    candidate.detail = "valid set.json and artifacts; no verified set_saved index line mentions it"
    return candidate


def _split_index_lines(raw: bytes) -> list[tuple[bytes, int, int]]:
    if not raw:
        return []
    pieces = raw.split(b"\n")
    has_final_lf = raw.endswith(b"\n")
    count = len(pieces) - 1 if has_final_lf else len(pieces)
    entries: list[tuple[bytes, int, int]] = []
    offset = 0
    for index, line in enumerate(pieces[:count]):
        end = offset + len(line) + (1 if index < len(pieces) - 1 else 0)
        entries.append((line, index + 1, end))
        offset = end
    return entries


def _scan_set_dirs(run_folder: Path, run_id: str | None) -> tuple[list[SetVerification], list[str]]:
    sets_path = run_folder / "sets"
    try:
        sets_info = sets_path.lstat()
    except OSError:
        return [], []
    if stat.S_ISLNK(sets_info.st_mode) or _is_reparse_point(sets_info):
        return [SetVerification(None, STATUS_HASH, "unsafe path sets: symlink or reparse point is not allowed")], []
    if not stat.S_ISDIR(sets_info.st_mode):
        return [SetVerification(None, STATUS_HASH, "unsafe path sets: not a directory")], []
    defs, _, set_schema, _ = _load_schemas()
    results: list[SetVerification] = []
    partials: list[str] = []
    try:
        children = sorted(sets_path.iterdir(), key=lambda item: item.name.casefold())
    except OSError as exc:
        return [SetVerification(None, STATUS_MISSING, f"cannot scan sets folder: {exc}")], []
    for child in children:
        try:
            info = child.lstat()
        except OSError:
            continue
        if stat.S_ISLNK(info.st_mode) or _is_reparse_point(info):
            results.append(
                SetVerification(
                    None,
                    STATUS_HASH,
                    f"unsafe path sets/{child.name}: symlink or reparse point is not allowed",
                    child.name,
                )
            )
            continue
        if child.name.endswith(".partial"):
            partials.append(child.name)
            continue
        if stat.S_ISDIR(info.st_mode):
            results.append(_scan_set_folder(child, run_folder, run_id, defs, set_schema))
    return results, partials


def _finish_run_status(result: RunVerification) -> None:
    if result.chain_broken_line is not None:
        result.status = f"chain broken at line {result.chain_broken_line}"
        if not result.detail:
            result.detail = f"index chain is not verified from line {result.chain_broken_line} onward"
        return
    if not result.manifest_ok:
        if result.status not in {STATUS_MISSING, STATUS_HASH}:
            result.status = STATUS_HASH
        if not result.detail:
            result.detail = "run.json did not validate and bind to index line 1"
        return
    bad_set = next((item for item in result.set_results if item.status in {STATUS_MISSING, STATUS_HASH}), None)
    if bad_set is not None:
        result.status = bad_set.status
        result.detail = bad_set.detail
        return
    if any(item.status == STATUS_UNINDEXED for item in result.set_results):
        result.status = STATUS_UNINDEXED
        result.detail = "all indexed sets verify; one or more complete set folders were saved before an index append"
        return
    result.status = STATUS_OK
    result.detail = f"{len(result.valid_lines)} index line(s) verified"
    if result.truncated_tail_line is not None:
        result.detail += f"; invalid final tail at line {result.truncated_tail_line} was ignored"


def verify_run(run_folder: str | os.PathLike[str]) -> RunVerification:
    folder = Path(run_folder).expanduser().absolute()
    result = RunVerification(folder, None, STATUS_MISSING, "run folder is missing or is not a real directory")
    if not _is_real_directory(folder):
        return result
    try:
        run_bytes = _read_regular_file(folder / "run.json", folder)
    except OSError as exc:
        result.detail = f"run.json is missing or unsafe: {exc}"
        result.set_results, result.partial_folders = _scan_set_dirs(folder, None)
        _finish_run_status(result)
        return result
    result.run_json_bytes = run_bytes
    try:
        run_record = _decode_json(run_bytes)
        defs, run_schema, _, index_schema = _load_schemas()
        result.run_id = _validate_run_record(run_record, defs, run_schema)
    except RecordError as exc:
        result.status = STATUS_HASH
        result.detail = f"run.json failed validation: {exc}"
        result.set_results, result.partial_folders = _scan_set_dirs(folder, result.run_id)
        _finish_run_status(result)
        return result

    run_hash = hashlib.sha256(run_bytes).hexdigest()
    try:
        index_bytes = _read_regular_file(folder / "index.jsonl", folder)
    except OSError as exc:
        result.status = STATUS_MISSING
        result.detail = f"index.jsonl is missing or unsafe: {exc}"
        result.manifest_ok = False
        result.set_results, result.partial_folders = _scan_set_dirs(folder, result.run_id)
        _finish_run_status(result)
        return result
    result.index_bytes = index_bytes
    defs, _, _, index_schema = _load_schemas()
    line_segments = _split_index_lines(index_bytes)
    expected_previous: str | None = None
    expected_run_id: str | None = None
    parsed_set_lines: list[tuple[IndexEntry, str]] = []
    untrusted_set_refs: list[tuple[int, str]] = []
    manifest_error: str | None = None

    for raw_line, physical_n, end_offset in line_segments:
        try:
            line_record = _decode_json(raw_line)
            kind = _decode_index_line(line_record)
        except RecordError as exc:
            if physical_n == len(line_segments):
                result.truncated_tail_line = physical_n
                break
            result.chain_broken_line = physical_n
            result.detail = f"line {physical_n} cannot be decoded: {exc}"
            break

        try:
            _validate_schema(line_record, index_schema, index_schema, defs, f"index line {physical_n}")
            _validate_index_model(line_record, kind)
        except RecordError as exc:
            result.chain_broken_line = physical_n
            result.detail = f"line {physical_n} is an invalid index record: {exc}"
            break

        if line_record["n"] != physical_n:
            result.chain_broken_line = physical_n
            result.detail = f"line {physical_n} carries n={line_record['n']} (expected {physical_n})"
            break
        if expected_run_id is not None and line_record["run_id"] != expected_run_id:
            result.chain_broken_line = physical_n
            result.detail = f"line {physical_n} belongs to a different run_id"
            break
        if expected_run_id is None and kind != "run_started":
            result.chain_broken_line = physical_n
            result.detail = "index line 1 is not run_started"
            break
        if expected_previous is not None and line_record["prev_sha256"] != expected_previous:
            result.chain_broken_line = physical_n
            result.detail = f"line {physical_n} prev_sha256 does not hash the previous line bytes"
            break
        if expected_previous is None:
            if line_record["run_json_sha256"] != run_hash or line_record["prev_sha256"] != run_hash:
                manifest_error = "run.json SHA-256 does not equal run_json_sha256 and prev_sha256 of index line 1"
            if line_record["run_id"] != result.run_id:
                manifest_error = "run_id in run.json does not match index line 1"
            expected_run_id = line_record["run_id"]
        entry = IndexEntry(physical_n, line_record, raw_line, end_offset)
        result.valid_lines.append(entry)
        if kind == "set_saved":
            parsed_set_lines.append((entry, line_record["evidence_id"]))
        expected_previous = hashlib.sha256(raw_line).hexdigest()

    if not line_segments:
        result.chain_broken_line = 1
        result.detail = "index.jsonl has no run_started line"
    elif not result.valid_lines or result.valid_lines[0].line_n != 1:
        result.chain_broken_line = 1
        result.detail = "index.jsonl has no valid run_started line"

    result.manifest_ok = manifest_error is None and bool(result.valid_lines)
    if manifest_error is not None:
        result.status = STATUS_HASH
        result.detail = manifest_error
    result.set_results, result.partial_folders = _scan_set_dirs(folder, result.run_id)
    by_evidence: dict[str, list[SetVerification]] = {}
    for item in result.set_results:
        if item.evidence_id is not None:
            by_evidence.setdefault(item.evidence_id, []).append(item)
    for entry, evidence_id in parsed_set_lines:
        if entry not in result.valid_lines:
            continue
        candidates = by_evidence.get(evidence_id, [])
        if not candidates:
            result.set_results.append(
                SetVerification(evidence_id, STATUS_MISSING, "no set.json with this evidence_id was found by content", index_n=entry.line_n)
            )
            continue
        if len(candidates) != 1:
            for candidate in candidates:
                candidate.status = STATUS_HASH
                candidate.detail = "more than one set.json carries this evidence_id"
                candidate.index_n = entry.line_n
            continue
        candidate = candidates[0]
        candidate.index_n = entry.line_n
        if candidate.status != STATUS_UNINDEXED:
            continue
        record = candidate.record or {}
        if candidate.set_sha256 != entry.record["set_sha256"]:
            candidate.status = STATUS_HASH
            candidate.detail = "set.json SHA-256 does not equal set_sha256 in set_saved"
            continue
        evidence = _evidence_parts(evidence_id)
        if (
            record.get("run_id") != result.run_id
            or evidence is None
            or record.get("evidence_id") != evidence_id
            or record.get("seq") != evidence[1]
            or entry.record.get("run_id") != result.run_id
            or entry.record.get("seq") != evidence[1]
        ):
            candidate.status = STATUS_HASH
            candidate.detail = "run_id, evidence_id, or seq does not match the run and index line"
            continue
        bad_artifact: tuple[str, str] | None = None
        for artifact in record["artifacts"]:
            matched = any(
                item.sha256 == artifact["sha256"] and item.byte_size == artifact["byte_size"]
                for item in candidate.files
            )
            if not matched:
                named = next((item for item in candidate.files if item.name == artifact["file"]), None)
                if named is not None:
                    bad_artifact = (STATUS_HASH, f"artifact hint {artifact['file']!r} has different bytes")
                else:
                    bad_artifact = (STATUS_MISSING, f"no file with artifact SHA-256 {artifact['sha256']} and byte_size was found")
                break
        if bad_artifact is not None:
            candidate.status, candidate.detail = bad_artifact
        else:
            candidate.status = STATUS_OK
            candidate.detail = "set.json and every artifact match their recorded hashes and sizes"

    if result.chain_broken_line is not None:
        # Keep the content ID of a decodable broken-line record for its per-set result.
        for raw_line, physical_n, _ in line_segments:
            if physical_n < result.chain_broken_line:
                continue
            try:
                line_record = _decode_json(raw_line)
                if _decode_index_line(line_record) == "set_saved":
                    untrusted_set_refs.append((physical_n, line_record["evidence_id"]))
            except (RecordError, KeyError):
                continue
        # A syntactically valid line after the first break is not trusted either.
        for line_n, evidence_id in untrusted_set_refs:
            for candidate in by_evidence.get(evidence_id, []):
                if candidate.index_n is None or candidate.index_n >= result.chain_broken_line:
                    candidate.status = f"chain broken at line {result.chain_broken_line}"
                    candidate.detail = "the set_saved reference is at or after the first broken chain line"
                    candidate.index_n = line_n
            if not by_evidence.get(evidence_id):
                result.set_results.append(
                    SetVerification(
                        evidence_id,
                        f"chain broken at line {result.chain_broken_line}",
                        "the set_saved reference is at or after the first broken chain line",
                        index_n=line_n,
                    )
                )
    _finish_run_status(result)
    return result


def _find_run_folders(root: Path) -> list[Path]:
    if not _is_real_directory(root):
        return []
    if _is_regular_path(root / "run.json"):
        return [root]
    runs_dir = root / "runs"
    base = runs_dir if _is_real_directory(runs_dir) else root
    try:
        children = sorted(base.iterdir(), key=lambda item: item.name.casefold())
    except OSError:
        return []
    return [
        child
        for child in children
        if _is_real_directory(child) and _is_regular_path(child / "run.json")
    ]


def _find_evidence_id(root: Path, evidence_id: str) -> list[Path]:
    matches: list[Path] = []
    for run_folder in _find_run_folders(root):
        sets_dir = run_folder / "sets"
        if not _is_real_directory(sets_dir):
            continue
        try:
            children = list(sets_dir.iterdir())
        except OSError:
            continue
        for child in children:
            try:
                info = child.lstat()
            except OSError:
                continue
            if not stat.S_ISDIR(info.st_mode) or _is_reparse_point(info) or child.name.endswith(".partial"):
                continue
            try:
                record = _decode_json(_read_regular_file(child / "set.json", run_folder))
            except (OSError, RecordError):
                continue
            if isinstance(record, dict) and record.get("evidence_id") == evidence_id:
                matches.append(run_folder)
    return matches


def _inside_git_worktree(path: Path) -> bool:
    try:
        resolved = path.resolve(strict=False)
    except OSError:
        resolved = path.absolute()
    for parent in (resolved, *resolved.parents):
        if os.path.lexists(parent / ".git"):
            return True
    return False


def _write_bytes_exclusive(path: Path, raw: bytes) -> None:
    with path.open("xb") as handle:
        handle.write(raw)


def _copy_checked(source: Path, target: Path, expected: FileDigest, root: Path) -> None:
    digest = hashlib.sha256()
    total = 0
    with _open_regular_file(source, root) as reader, target.open("xb") as writer:
        while True:
            chunk = reader.read(1024 * 1024)
            if not chunk:
                break
            writer.write(chunk)
            digest.update(chunk)
            total += len(chunk)
    if total != expected.byte_size or digest.hexdigest() != expected.sha256:
        raise RecordError(f"source file {expected.name!r} changed after verification")


def _pack_text(
    verification: RunVerification,
    target_set: SetVerification,
    copied_hashes: dict[str, str],
) -> str:
    lines = [
        "Kohbor LAB-003 UI evidence verification",
        f"Run: {verification.run_id}",
        f"Run result: {verification.status} - {verification.detail}",
        f"Evidence id: {target_set.evidence_id}",
        f"Set result: {target_set.status} - {target_set.detail} (index line {target_set.index_n})",
        f"Set SHA-256: {target_set.set_sha256}",
        "Copied file SHA-256 values (VERIFY.txt is generated from this list):",
    ]
    for name in sorted(copied_hashes):
        lines.append(f"{copied_hashes[name]}  {name}")
    lines.append(MESSAGE)
    return "\n".join(lines) + "\n"


def pack_evidence(evidence_id: str, root: str | os.PathLike[str], out: str | os.PathLike[str]) -> tuple[int, str]:
    if _evidence_parts(evidence_id) is None:
        return 2, "pack: evidence_id does not match the LAB-003 grammar"
    root_path = Path(root).expanduser().absolute()
    matches = _find_evidence_id(root_path, evidence_id)
    if len(matches) != 1:
        return 2, "pack: evidence_id was not found exactly once by set.json content"
    verification = verify_run(matches[0])
    target_set = next(
        (item for item in verification.set_results if item.evidence_id == evidence_id and item.index_n is not None),
        None,
    )
    if target_set is None or target_set.status != STATUS_OK or target_set.index_n is None:
        return 2, "pack: the target set is not verified through its set_saved index line"
    target_entry = next((item for item in verification.valid_lines if item.line_n == target_set.index_n), None)
    if target_entry is None or target_entry.record.get("type") != "set_saved":
        return 2, "pack: target index line is outside the verified chain prefix"
    if not verification.manifest_ok:
        return 2, "pack: run.json does not verify against index line 1"
    if verification.chain_broken_line is not None and verification.chain_broken_line <= target_set.index_n:
        return 2, f"pack: index chain is broken at or before line {target_set.index_n}"
    target_parts = _evidence_parts(evidence_id)
    if target_parts is None:
        return 2, "pack: evidence_id does not match the LAB-003 grammar"
    earlier_unindexed = []
    for item in verification.set_results:
        item_parts = _evidence_parts(item.evidence_id)
        if (
            item.index_n is None
            and item.status == STATUS_UNINDEXED
            and item_parts is not None
            and item_parts[0] == verification.run_id
            and item_parts[1] <= target_parts[1]
        ):
            earlier_unindexed.append(item)
    earlier_bad = [
        item
        for item in verification.set_results
        if item.index_n is not None and item.index_n <= target_set.index_n and item.status != STATUS_OK
    ] + earlier_unindexed
    if earlier_bad:
        return 2, f"pack: set {earlier_bad[0].evidence_id} is not verified before the requested set"
    if verification.run_json_bytes is None or verification.index_bytes is None or target_set.set_json_bytes is None:
        return 2, "pack: verified source bytes are unavailable"

    out_path = Path(out).expanduser().absolute()
    resolved_out = out_path.resolve(strict=False)
    target = resolved_out / evidence_id
    if _inside_git_worktree(target):
        return 2, "pack: target is inside a git work tree"
    if os.path.lexists(target):
        return 2, f"pack: target already exists: {target}"
    try:
        resolved_out.mkdir(parents=True, exist_ok=True)
        if os.path.lexists(target):
            return 2, f"pack: target already exists: {target}"
        stage = Path(tempfile.mkdtemp(prefix=f".{evidence_id}.tmp-", dir=str(resolved_out)))
    except OSError as exc:
        return 2, f"pack: cannot create output folder: {exc}"

    copied_hashes: dict[str, str] = {}
    prefix = verification.index_bytes[: target_entry.end_offset]
    try:
        (stage / "set").mkdir()
        _write_bytes_exclusive(stage / "run.json", verification.run_json_bytes)
        _write_bytes_exclusive(stage / "index.jsonl", prefix)
        copied_hashes["run.json"] = hashlib.sha256(verification.run_json_bytes).hexdigest()
        copied_hashes["index.jsonl"] = hashlib.sha256(prefix).hexdigest()
        copied_hashes["set/set.json"] = hashlib.sha256(target_set.set_json_bytes).hexdigest()
        _write_bytes_exclusive(stage / "set" / "set.json", target_set.set_json_bytes)
        for source in target_set.files:
            if not _safe_segment(source.name):
                raise RecordError(f"unsafe source file name {source.name!r}")
            relative = f"set/{source.name}"
            _copy_checked(source.path, stage / "set" / source.name, source, verification.run_folder)
            copied_hashes[relative] = source.sha256
        report = _pack_text(verification, target_set, copied_hashes)
        _write_bytes_exclusive(stage / "VERIFY.txt", report.encode("utf-8"))
        stage.rename(target)
    except (OSError, RecordError) as exc:
        try:
            shutil.rmtree(stage)
        except OSError:
            pass
        return 2, f"pack: could not safely create evidence pack: {exc}"
    return 0, f"Packed: {target}\nImages are unredacted. Decide before this folder leaves the machine."


def _default_out() -> str:
    return f"F:/kohbor-coord/evidence/ui-evidence-{dt.date.today():%Y%m%d}"


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Verify or locally pack LAB-003 UI evidence.")
    subparsers = parser.add_subparsers(dest="command", required=True)
    verify_parser = subparsers.add_parser("verify", help="verify one run folder")
    verify_parser.add_argument("run_folder", type=Path)
    verify_parser.add_argument("--json", action="store_true", help="print the result as JSON")
    pack_parser = subparsers.add_parser("pack", help="pack one indexed evidence set locally")
    pack_parser.add_argument("evidence_id")
    pack_parser.add_argument("--root", type=Path, required=True, help="evidence root or run folder")
    pack_parser.add_argument("--out", type=Path, default=Path(_default_out()), help="output parent folder")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "verify":
        result = verify_run(args.run_folder)
        if args.json:
            print(json.dumps(result.to_json(), ensure_ascii=False, indent=2))
        else:
            print(result.render_text())
        return 0 if result.exits_successfully() else 1
    code, output = pack_evidence(args.evidence_id, args.root, args.out)
    print(output)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
