#!/usr/bin/env python3
"""UI-027 AC-2: replay a recorded GSI capture through the real last-seen tracker and print a summary.

The tracker is the Rust module crates/kohbor-gsi/src/last_seen.rs; this script only runs the example
crates/kohbor-gsi/examples/last_seen_replay.rs (debug profile, never release) and passes the corpus path.

  python -I -B tools/last_seen_replay.py CORPUS.jsonl [--target-dir DIR]

Each corpus line is one JSON object with the payload under "body". The example reads only map.game_state,
map.clock_time, map.matchid, player.team_name and the four minimap hero fields; it never reads, prints or stores
the `auth` field. The summary on stdout holds counts only. Keep the output outside the repository.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--target-dir", type=Path, help="CARGO_TARGET_DIR (debug builds only)")
    args = parser.parse_args(argv)
    if not args.corpus.is_file():
        print("last_seen_replay: corpus file not found", file=sys.stderr)
        return 2
    env = dict(os.environ)
    if args.target_dir:
        env["CARGO_TARGET_DIR"] = str(args.target_dir)
    command = ["cargo", "run", "--quiet", "-p", "kohbor-gsi", "--example", "last_seen_replay", "--", str(args.corpus)]
    return subprocess.call(command, cwd=ROOT, env=env)


if __name__ == "__main__":
    sys.exit(main())
