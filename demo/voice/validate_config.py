#!/usr/bin/env python3
"""DEMO ONLY: check a generated voice-sidecars.json against the rules of apps/desktop/src-tauri/src/voice/config.rs
(a Python mirror, because that loader is crate-private). Exit 0 when the app's loader would accept the file.
Rules mirrored: only the 5 top keys / 2 sidecar keys / 6 timeout keys, size <= 16 KiB, absolute local program that is a
regular file without '..', args are <= 32 strings of <= 1024 bytes without NUL, ollama_addr is 127.0.0.1:<port>,
model non-empty <= 128 bytes without control chars, every timeout an integer 1..=600000."""
import json
import os
import re
import sys

TOP = {"stt", "tts", "ollama_addr", "ollama_model", "timeouts_ms"}
SIDE = {"program", "args"}
TIMEOUTS = {"stt_ms", "tts_clause_ms", "answer_ms", "ollama_connect_ms", "ollama_first_byte_ms", "ollama_total_ms"}


def check(raw, is_file=os.path.isfile):
    """Return a list of problems (empty = accepted)."""
    if len(raw) > 16 * 1024:
        return ["file too large"]
    try:
        v = json.loads(raw.decode("utf-8"))
    except Exception:
        return ["not valid UTF-8 JSON (a BOM also fails the app's parser)"]
    if not isinstance(v, dict) or set(v) != TOP:
        return ["top-level keys must be exactly %s" % sorted(TOP)]
    bad = []
    for role in ("stt", "tts"):
        s = v[role]
        if not isinstance(s, dict) or set(s) != SIDE:
            bad.append("%s: keys must be exactly program,args" % role)
            continue
        p = s["program"]
        if not isinstance(p, str) or not re.match(r"^[A-Za-z]:[\\/]", p) or ".." in re.split(r"[\\/]", p):
            bad.append("%s: program must be an absolute local path without '..'" % role)
        elif not is_file(p):
            bad.append("%s: program is not an existing regular file" % role)
        a = s["args"]
        if not isinstance(a, list) or len(a) > 32 or not all(isinstance(x, str) and len(x.encode()) <= 1024 and "\0" not in x for x in a):
            bad.append("%s: args must be at most 32 plain strings of at most 1024 bytes" % role)
    if not isinstance(v["ollama_addr"], str) or not re.match(r"^127\.0\.0\.1:\d{1,5}$", v["ollama_addr"]):
        bad.append("ollama_addr must be 127.0.0.1:<port> (IPv4 loopback only)")
    m = v["ollama_model"]
    if not isinstance(m, str) or not m.strip() or len(m.encode()) > 128 or any(ord(c) < 32 or ord(c) == 127 for c in m):
        bad.append("ollama_model must be a short printable string")
    t = v["timeouts_ms"]
    if not isinstance(t, dict) or set(t) != TIMEOUTS:
        bad.append("timeouts_ms keys must be exactly %s" % sorted(TIMEOUTS))
    else:
        for k, x in t.items():
            if type(x) is not int or not 1 <= x <= 600000:
                bad.append("timeout %s must be an integer 1..600000" % k)
    return bad


def main(argv):
    if len(argv) != 2:
        print("usage: validate_config.py <voice-sidecars.json>")
        return 2
    with open(argv[1], "rb") as f:
        problems = check(f.read())
    for p in problems:
        print("INVALID:", p)
    if not problems:
        print("OK: accepted by the rules of voice/config.rs (mirror)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
