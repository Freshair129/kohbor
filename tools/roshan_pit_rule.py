#!/usr/bin/env python3
"""Re-measure the Roshan pit rule and rune-spot positions from a local replay library.

Read-only. Usage: python tools/roshan_pit_rule.py <replays dir> [--patch 7.42]
The directory holds one folder per match with manifest.json, match.json and
world.json. Prints an aggregate summary only; no match ids are printed.
Method (docs/design/MINIMAP-RUNE-ROSHAN-OVERLAY.md): decode k=rosh tracks
(world.qu per delta, half-second time deltas), first exit from a 100-unit circle
around the source pit and arrival into the destination circle (linear
interpolation), joined to the nearest meta.daynight edge.
"""
import argparse, collections, json, math, os, statistics, sys

PIT = {"x": (-3192, 2392), "y": (2864, -2768)}
RADIUS = 100


def load(path):
    with open(path, encoding="utf8") as handle:
        return json.load(handle)


def decode(track, qu):
    t, x, y = track["t0"], 0, 0
    points = []
    for dt, dx, dy in zip(*track["p"]):
        t += dt * 0.5
        x += dx
        y += dy
        points.append((t, x * qu, y * qu))
    return points


def pit_of(point):
    for name, (px, py) in PIT.items():
        if math.hypot(point[1] - px, point[2] - py) < RADIUS:
            return name
    return None


def crossing(a, b, centre):
    da = math.hypot(a[1] - centre[0], a[2] - centre[1])
    db = math.hypot(b[1] - centre[0], b[2] - centre[1])
    fraction = (RADIUS - da) / (db - da) if db != da else 0
    return a[0] + fraction * (b[0] - a[0])


def transitions(points):
    found, current, last_inside = [], pit_of(points[0]), 0
    if current is None:
        last_inside = None
    for index in range(1, len(points)):
        state = pit_of(points[index])
        if not state:
            continue
        if current and state != current and last_inside is not None:
            start = crossing(points[last_inside], points[last_inside + 1], PIT[current])
            arrival = crossing(points[index], points[index - 1], PIT[state])
            found.append((current, state, start, arrival))
        current, last_inside = state, index
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("replays", help="replay library directory (read only)")
    parser.add_argument("--patch", default="7.42", help="manifest patch to include (default 7.42)")
    args = parser.parse_args()

    offsets, walks, first_starts, builds = [], [], [], collections.Counter()
    mismatches = bundles = 0
    rune_positions = collections.Counter()
    bounty_first_second = power_events = 0
    for name in sorted(os.listdir(args.replays)):
        base = os.path.join(args.replays, name)
        if not os.path.exists(os.path.join(base, "manifest.json")) or not os.path.exists(os.path.join(base, "world.json")):
            continue
        manifest = load(os.path.join(base, "manifest.json"))
        if manifest.get("patch") != args.patch:
            continue
        meta = load(os.path.join(base, "match.json"))["meta"]
        world = load(os.path.join(base, "world.json"))
        bundles += 1
        builds[meta.get("build_num")] += 1
        edges = [(t, phase) for t, phase in meta["daynight"][1:]]
        starts = []
        for track in world["tracks"]:
            if track.get("k") != "rosh":
                continue
            for src, dst, start, arrival in transitions(decode(track, world["qu"])):
                edge = min(edges, key=lambda e: abs(e[0] - start))
                if abs(edge[0] - start) > 20 or (src, dst, edge[1]) not in (("x", "y", "night"), ("y", "x", "day")):
                    mismatches += 1
                    continue
                offsets.append(start - edge[0])
                walks.append(arrival - start)
                starts.append(start)
        if starts:
            first_starts.append(min(starts))
        for rune in world["runes"]:
            if rune["type"] == "Bounty" and rune["t0"] <= 1.0:
                bounty_first_second += 1
                rune_positions[("bounty", rune["x"], rune["y"])] += 1
            elif rune["type"] != "Bounty" and rune["t0"] >= 360:
                power_events += 1
                rune_positions[("power", rune["x"], rune["y"])] += 1
    if not walks:
        print("no transitions found")
        return 1
    print(f"bundles={bundles} patch={args.patch} builds={dict(sorted(builds.items()))}")
    print(f"transitions n={len(walks)} unmatched_or_inconsistent={mismatches}")
    print(f"switch-start offset median={statistics.median(offsets):.2f} range=[{min(offsets):.2f}, {max(offsets):.2f}]")
    print(f"walk median={statistics.median(walks):.2f} range=[{min(walks):.2f}, {max(walks):.2f}]")
    print(f"first switch per bundle range=[{min(first_starts):.2f}, {max(first_starts):.2f}]")
    print(f"rune events: bounty(first second)={bounty_first_second} power-rune events from 6:00 (all outcomes)={power_events}")
    for key, count in sorted(rune_positions.items()):
        print(f"  {key[0]} world=({key[1]}, {key[2]}) events={count}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
