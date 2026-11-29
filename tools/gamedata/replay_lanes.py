#!/usr/bin/env python3
"""Lane-wave observations measured from a local Dota 2 replay (river point, travel time, clash).

The map entity data gives each lane's route (spawner + path_corner chain, ``lane_paths``) but nothing marks the
river. This step measures it from a replay of the same game build:

1. ``collect`` (needs the pinned gem-dota, see tools/replay_export/PIN.json; run with that interpreter): reads
   one ``.dem`` up to a game time and writes only lane/siege creep tracks (entity index, team, tick, game time,
   x, y, z, life state, networked move speed). No player, account, chat or hero data is read into the output.
2. ``measure`` (standard library only): projects every creep sample onto the pipeline's lane polylines and
   derives, per lane and side,
   - the river band along the route, from the creeps' own height (z): the terrain shows a lane level and a river
     bed level; a route bin is "river" when the median z of the samples in it is below the midpoint of the two
     levels. ``river_entry`` is the first river bin from the spawner, ``river_exit`` the last, ``river_mid`` the
     midpoint of the two (the lane's river midpoint, the reference point of ``rules.json lane.paths``);
   - per wave, the time the wave's first creep reaches the entry and the midpoint (travel = that time minus the
     wave's spawn time), and the lead creep's ground and route speed from its first move to the river entry;
   - per wave, the clash: the first tick at which a creep of this wave and a creep of the opposing wave in the same
     lane are within the melee creep's attack range (``attack_range`` from the dataset's unit_versions).

Values are ``derived`` from one or a few replays; they are measurements, not game-file facts. Nothing here
downloads a replay or contacts a network service.

  <gem python> tools/gamedata/replay_lanes.py collect --dem X.dem --out samples.json [--until-s 600]
  python tools/gamedata/replay_lanes.py measure --samples a.json [--samples b.json] --run-dir RUN_DIR --out obs.json
"""

from __future__ import annotations

import argparse
import bisect
import hashlib
import json
import math
import statistics
import sys
from pathlib import Path

SAMPLES_SCHEMA = "kohbor.lane-creep-samples.v1"
OBS_SCHEMA = "kohbor.lane-observations.v1"
COLLECTOR_VERSION = 1
OFFSET = 16384.0
TEAMS = {2: "radiant", 3: "dire"}
LANES = ("top", "mid", "bot")
CREEP_CLASSES = ("CDOTA_BaseNPC_Creep_Lane", "CDOTA_BaseNPC_Creep_Siege")

BIN = 32.0              # route-distance bin for the river profile (world units)
LATERAL_MAX = 300.0     # a sample further than this from the lane polyline is off the lane (pulled, blocked away)
SPAWN_MATCH_MAX = 400.0  # a creep's first position must be this close to its lane's spawner
WAVE_EVERY_S = 30.0
WAVE_TOLERANCE_S = 2.0  # first move within this of (wave-1)*30 s


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


# ------------------------------------------------------------------------------------------------ collect (gem)

def collect(dem: Path, until_s: float) -> dict:
    """Parse ``dem`` with the pinned gem-dota and return the creep-sample document."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "replay_export"))
    import pin  # noqa: PLC0415 - only under the gem interpreter

    problems = pin.verify_installed()
    if problems:
        raise SystemExit("gem-dota pin check failed: " + "; ".join(problems))
    from gem.parser import ReplayParser  # noqa: PLC0415

    parser = ReplayParser(str(dem))
    ents: dict[tuple[int, int], dict] = {}

    def position(e):
        cells = [e.get_uint32(f"CBodyComponent.m_cell{a}") for a in "XYZ"]
        vecs = [e.get_float32(f"CBodyComponent.m_vec{a}") for a in "XYZ"]
        if None in cells or None in vecs:
            return None
        return [round(c * 128 + v - OFFSET, 2) for c, v in zip(cells, vecs)]

    def on_entity(e, _op):
        cls = e.get_class_name()
        if cls == "CDOTAGamerulesProxy":
            now = parser.game_clock.game_time_at(parser.tick)
            if now is not None and now > until_s:
                parser.stop_after_tick(parser.tick)
            return
        if cls not in CREEP_CLASSES:
            return
        key = (e.get_index(), e.get_serial())
        row = ents.get(key)
        if row is None:
            row = ents[key] = {"idx": key[0], "serial": key[1], "cls": cls, "team": e.get_int32("m_iTeamNum"),
                               "max_health": e.get_int32("m_iMaxHealth"),
                               "attack_capabilities": e.get_int32("m_iAttackCapabilities"), "s": []}
        pos = position(e)
        if pos is None:
            return
        sample = [parser.tick, *pos, e.get_int32("m_lifeState"), e.get_int32("m_iMoveSpeed")]
        if not row["s"] or row["s"][-1][1:] != sample[1:]:
            row["s"].append(sample)

    parser.on_entity(on_entity)
    parser.parse()
    clock = parser.game_clock
    if clock.game_start_tick is None:
        raise SystemExit("the replay has no game start; cannot place samples on the game clock")
    for row in ents.values():
        # [tick, game_s, x, y, z, life, move_speed]
        row["s"] = [[s[0], round(clock.game_time_at(s[0]), 4), *s[1:]] for s in row["s"]]
    stem = dem.stem
    match_id = int(stem) if stem.isdigit() else None
    if match_id is not None and parser.match_id and match_id % (1 << 32) != parser.match_id % (1 << 32):
        raise SystemExit(f"file name {stem} does not match the replay's match id")
    import importlib.metadata as md  # noqa: PLC0415

    return {
        "schema": SAMPLES_SCHEMA, "collector_version": COLLECTOR_VERSION,
        "replay": {"match_id": match_id, "file_name": dem.name, "dem_sha256": sha256_file(dem),
                   "game_build": parser.game_build, "game_build_source": "CSVCMsg_ServerInfo.game_dir /dota_v<build>/"},
        "parser": {"distribution": "gem-dota", "version": md.version("gem-dota"),
                   "record_sha256": pin.load_pin()["record_sha256"]},
        "until_game_s": until_s, "game_start_tick": clock.game_start_tick,
        "pauses": [[p.start_tick, p.end_tick] for p in clock.pauses],
        "sample_fields": ["tick", "game_s", "x", "y", "z", "life_state", "move_speed"],
        "entities": sorted(ents.values(), key=lambda r: (r["s"][0][0] if r["s"] else 0, r["idx"])),
    }


# ------------------------------------------------------------------------------------------------ geometry

class Route:
    """A lane polyline with cumulative 2D distance from its first point (the spawner)."""

    def __init__(self, points: list[list[float]]):
        self.points = [(float(p[0]), float(p[1])) for p in points]
        self.cum = [0.0]
        for a, b in zip(self.points, self.points[1:]):
            self.cum.append(self.cum[-1] + math.dist(a, b))
        self.length = self.cum[-1]

    def project(self, x: float, y: float) -> tuple[float, float]:
        """Return (route distance of the nearest point on the polyline, lateral distance to it)."""
        best = (math.inf, 0.0)
        for i, (a, b) in enumerate(zip(self.points, self.points[1:])):
            dx, dy = b[0] - a[0], b[1] - a[1]
            seg2 = dx * dx + dy * dy
            u = 0.0 if seg2 == 0 else max(0.0, min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / seg2))
            px, py = a[0] + u * dx, a[1] + u * dy
            lat = math.hypot(x - px, y - py)
            if lat < best[0]:
                best = (lat, self.cum[i] + u * math.sqrt(seg2))
        return best[1], best[0]

    def point_at(self, s: float) -> list[float]:
        s = max(0.0, min(self.length, s))
        i = max(0, min(len(self.points) - 2, bisect.bisect_right(self.cum, s) - 1))
        seg = self.cum[i + 1] - self.cum[i]
        u = 0.0 if seg == 0 else (s - self.cum[i]) / seg
        a, b = self.points[i], self.points[i + 1]
        return [round(a[0] + u * (b[0] - a[0]), 1), round(a[1] + u * (b[1] - a[1]), 1)]


# ------------------------------------------------------------------------------------------------ measure

def _median(values):
    return statistics.median(values) if values else None


def _r(value, digits=1):
    return None if value is None else round(value, digits)


def assign_creeps(doc: dict, routes: dict[tuple[str, str], Route]) -> list[dict]:
    """Attach side, lane and wave to each creep that started at a lane spawner at a wave time."""
    out = []
    for ent in doc["entities"]:
        side = TEAMS.get(ent["team"])
        samples = ent["s"]
        if side is None or len(samples) < 2:
            continue
        x0, y0 = samples[0][2], samples[0][3]
        lane, gap = min(((ln, math.dist((x0, y0), routes[(ln, side)].points[0])) for ln in LANES
                         if (ln, side) in routes), key=lambda t: t[1], default=(None, math.inf))
        if lane is None or gap > SPAWN_MATCH_MAX:
            continue
        moved = next((s for s in samples[1:] if math.dist(s[2:4], (x0, y0)) > 1.0), None)
        if moved is None:
            continue
        # the move started at the sample before the first displaced one
        start = samples[samples.index(moved) - 1]
        t_move = start[1] if start is not samples[0] else moved[1]
        wave = round(t_move / WAVE_EVERY_S) + 1
        if wave < 1 or abs(t_move - (wave - 1) * WAVE_EVERY_S) > WAVE_TOLERANCE_S:
            continue
        route = routes[(lane, side)]
        proj = []
        for s in samples:
            rs, lat = route.project(s[2], s[3])
            proj.append((s[0], s[1], s[2], s[3], s[4], s[5], rs, lat, s[6]))  # ..., life, route_s, lateral, move_speed
        out.append({"side": side, "lane": lane, "wave": wave, "t_move": t_move, "ranged": ent.get("attack_capabilities") == 2,
                    "cls": ent["cls"], "samples": proj})
    return out


def river_profile(creeps: list[dict], route: Route, lane: str) -> dict:
    """River band along ``route`` from the z of every on-lane creep sample of that lane (both teams)."""
    bins: dict[int, list[float]] = {}
    all_z = []
    for c in creeps:
        if c["lane"] != lane:
            continue
        for s in c["samples"]:
            if s[5] != 0:
                continue
            rs, lat = route.project(s[2], s[3])
            if lat > LATERAL_MAX:
                continue
            bins.setdefault(int(rs // BIN), []).append(s[4])
            all_z.append(round(s[4]))
    if not bins:
        return {"status": "unknown", "reason": "NO_SAMPLES"}
    medians = {b: statistics.median(v) for b, v in bins.items()}
    lane_level = statistics.mode(all_z)
    bed_level = min(medians.values())
    if lane_level - bed_level < 32:
        return {"status": "unknown", "reason": "NO_RIVER_DEPRESSION", "lane_level_z": lane_level, "bed_level_z": bed_level}
    threshold = (lane_level + bed_level) / 2
    low = sorted(b for b, m in medians.items() if m < threshold)
    # the contiguous run that holds the lowest bin
    lowest = min(medians, key=lambda b: medians[b])
    run = [lowest]
    while run[0] - 1 in low:
        run.insert(0, run[0] - 1)
    while run[-1] + 1 in low:
        run.append(run[-1] + 1)
    before, after = run[0] - 1, run[-1] + 1
    closed = before in medians and medians[before] >= threshold and after in medians and medians[after] >= threshold
    out = {"lane_level_z": lane_level, "bed_level_z": round(bed_level, 1), "threshold_z": round(threshold, 1),
           "entry": run[0] * BIN, "exit": (run[-1] + 1) * BIN, "bins": len(run), "samples": sum(len(bins[b]) for b in run)}
    if not closed:
        return {**out, "status": "unknown", "reason": "RIVER_BAND_NOT_CLOSED"}
    out["mid"] = (out["entry"] + out["exit"]) / 2
    out["status"] = "derived"
    return out


def _first_reach(samples, target: float):
    """Interpolated game time at which a creep's route distance first reaches ``target`` (on-lane, alive)."""
    prev = None
    for s in samples:
        if s[5] != 0 or s[7] > LATERAL_MAX:
            prev = None
            continue
        if s[6] >= target:
            if prev is None or s[6] == prev[6]:
                return s[1], s
            u = (target - prev[6]) / (s[6] - prev[6])
            return prev[1] + u * (s[1] - prev[1]), s
        prev = s
    return None, None


def _speeds(samples, t0: float, t1: float) -> dict:
    run = [s for s in samples if t0 <= s[1] <= t1 and s[5] == 0]
    if len(run) < 2 or t1 <= t0:
        return {"ground": None, "route": None}
    ground = sum(math.dist(a[2:4], b[2:4]) for a, b in zip(run, run[1:]))
    dt = run[-1][1] - run[0][1]
    return {"ground": ground / dt if dt > 0 else None, "route": (run[-1][6] - run[0][6]) / dt if dt > 0 else None}


def _position_at(samples, tick: int):
    ticks = [s[0] for s in samples]
    i = bisect.bisect_right(ticks, tick) - 1
    if i < 0:
        return None
    s = samples[i]
    return None if s[5] != 0 else s


def clash(own: list[dict], other: list[dict], contact: float, window_s: float = 90.0):
    """First tick at which any creep of ``own`` and of ``other`` (alive) are within ``contact`` units."""
    if not own or not other:
        return None
    t0 = min(c["t_move"] for c in own + other)
    clock = {s[0]: s[1] for c in own + other for s in c["samples"]}
    ticks = sorted(tk for tk, gs in clock.items() if t0 <= gs <= t0 + window_s)
    for tick in ticks:
        a = [p for p in (_position_at(c["samples"], tick) for c in own) if p]
        b = [p for p in (_position_at(c["samples"], tick) for c in other) if p]
        best = None
        for p in a:
            for q in b:
                d = math.dist(p[2:4], q[2:4])
                if best is None or d < best[0]:
                    best = (d, p, q)
        if best and best[0] <= contact:
            _, p, q = best
            return {"tick": tick, "game_s": clock[tick],
                    "position": [round((p[2] + q[2]) / 2, 1), round((p[3] + q[3]) / 2, 1)], "distance": round(best[0], 1)}
    return None


def _sustained(creep, start_after_s: float = 1.0, span_s: float = 10.0):
    """Ground speed of one creep over [first move + 1 s, + 11 s] while alive and on lane (excludes the start-up)."""
    t0 = creep["t_move"] + start_after_s
    run = [s for s in creep["samples"] if t0 <= s[1] <= t0 + span_s and s[5] == 0 and s[7] <= LATERAL_MAX]
    if len(run) < 2 or run[-1][1] - run[0][1] < span_s / 2:
        return None
    return sum(math.dist(a[2:4], b[2:4]) for a, b in zip(run, run[1:])) / (run[-1][1] - run[0][1])


def measure_one(doc: dict, routes: dict, profiles: dict, contact: float, waves: list[int]) -> list[dict]:
    creeps = assign_creeps(doc, routes)
    rows = []
    by = {}
    for c in creeps:
        by.setdefault((c["lane"], c["side"], c["wave"]), []).append(c)
    for wave in waves:
        spawn = (wave - 1) * WAVE_EVERY_S
        for lane in LANES:
            pair = {side: by.get((lane, side, wave), []) for side in TEAMS.values()}
            meet = clash(pair["radiant"], pair["dire"], contact)
            meet_tick = meet["tick"] if meet else None
            for side, group in pair.items():
                route, prof = routes.get((lane, side)), profiles.get((lane, side), {})
                row = {"lane": lane, "side": side, "wave": wave, "spawn_s": spawn, "creeps": len(group)}
                if not group or route is None:
                    rows.append({**row, "status": "unknown", "reason": "WAVE_NOT_IN_REPLAY"})
                    continue
                row["sustained_ground_speed"] = _r(max((v for v in (_sustained(c) for c in group) if v is not None),
                                                       default=None))
                if meet:
                    s_meet, lat = route.project(*meet["position"])
                    row["clash"] = {"game_s": _r(meet["game_s"], 2), "after_spawn_s": _r(meet["game_s"] - spawn, 2),
                                    "position": meet["position"], "route_distance": _r(s_meet), "lateral": _r(lat),
                                    "pair_distance": meet["distance"]}
                else:
                    row["clash"] = None
                for key in ("entry", "mid"):
                    if prof.get(key) is None:
                        row[f"river_{key}"] = None
                        continue
                    hits = [(t, s, c) for c in group for t, s in [_first_reach(c["samples"], prof[key])] if t is not None]
                    if not hits:
                        row[f"river_{key}"] = {"reached": False, "reason": "NOT_REACHED_IN_WINDOW"}
                        continue
                    t, s, c = min(hits, key=lambda h: h[0])
                    before_clash = meet_tick is None or s[0] <= meet_tick
                    rec = {"reached": True, "game_s": _r(t, 2), "travel_s": _r(t - c["t_move"], 2),
                           "route_distance": _r(prof[key]), "before_clash": before_clash,
                           "lead_ranged": c["ranged"], "lead_move_start_s": _r(c["t_move"], 2)}
                    sp = _speeds(c["samples"], c["t_move"], t)
                    rec["ground_distance"] = _r(sp["ground"] * (t - c["t_move"])) if sp["ground"] else None
                    if key == "entry":
                        rec["ground_speed"] = _r(sp["ground"])
                        rec["route_speed"] = _r(sp["route"])
                        rec["networked_move_speed"] = sorted({x[8] for x in c["samples"] if c["t_move"] <= x[1] <= t} - {None}) or None
                    row[f"river_{key}"] = rec
                row["status"] = "derived"
                rows.append(row)
    return rows


def measure(docs: list[dict], lane_paths: list[dict], unit_versions: list[dict], build: int,
            waves: list[int] | None = None) -> dict:
    """Return the lane-observation document for ``docs`` (creep-sample documents of build ``build``)."""
    for doc in docs:
        if doc.get("schema") != SAMPLES_SCHEMA:
            raise ValueError("not a lane creep sample document")
        if doc["replay"]["game_build"] != build:
            raise ValueError(f"replay {doc['replay']['match_id']} is build {doc['replay']['game_build']}, dataset is {build}")
    routes = {(p["lane"], p["side"]): Route(p["polyline"]) for p in lane_paths if p.get("polyline")}
    melee = {u["unit_name"]: u for u in unit_versions}
    contact_vals = {melee[n]["attack_range"] for n in ("npc_dota_creep_goodguys_melee", "npc_dota_creep_badguys_melee")
                    if n in melee and isinstance(melee[n].get("attack_range"), (int, float))}
    if len(contact_vals) != 1:
        raise ValueError("melee creep attack_range is missing or differs between sides")
    contact = float(contact_vals.pop())
    move_speed = {side: melee.get(f"npc_dota_creep_{tag}_melee", {}).get("move_speed")
                  for side, tag in (("radiant", "goodguys"), ("dire", "badguys"))}
    waves = waves or list(range(1, 19))
    # pooled river profile (a property of the map) from every replay
    pooled = []
    for doc in docs:
        pooled.extend(assign_creeps(doc, routes))
    profiles = {key: river_profile(pooled, route, key[0]) for key, route in routes.items()}
    for key, prof in profiles.items():
        if prof.get("status") == "derived":
            route = routes[key]
            prof["entry_point"], prof["mid_point"], prof["exit_point"] = (route.point_at(prof[k]) for k in ("entry", "mid", "exit"))
    per_replay = []
    for doc in docs:
        rows = measure_one(doc, routes, profiles, contact, waves)
        for row in rows:
            ent = row.get("river_entry")
            if ent and ent.get("reached") and ent.get("route_speed") and move_speed.get(row["side"]):
                ent["route_speed_vs_move_speed"] = round(ent["route_speed"] / move_speed[row["side"]], 3)
                ent["ground_speed_vs_move_speed"] = round(ent["ground_speed"] / move_speed[row["side"]], 3)
        per_replay.append({"match_id": doc["replay"]["match_id"], "dem_sha256": doc["replay"]["dem_sha256"],
                           "game_build": doc["replay"]["game_build"], "parser": doc["parser"],
                           "collector_version": doc["collector_version"], "rows": rows})
    return {"schema": OBS_SCHEMA, "build": build, "contact_distance": contact,
            "contact_distance_source": "unit_versions attack_range of npc_dota_creep_{goodguys,badguys}_melee",
            "move_speed": move_speed, "waves": waves,
            "method": {
                "river": "route bins of %d units along the lane polyline; z = median creep z of on-lane samples (lateral <= %d) "
                         "pooled over all replays; lane level = mode of creep z, bed = lowest bin median, threshold = their "
                         "midpoint; river = contiguous bins below threshold around the lowest bin, closed by higher bins on "
                         "both sides; entry/exit = band ends, mid = their midpoint" % (BIN, LATERAL_MAX),
                "reach": "first interpolated time any creep of the wave reaches the route distance (alive, on lane); travel = "
                         "that time minus the lead creep's first move (the wave spawn)",
                "clash": "first replay tick at which an alive creep of the wave and one of the opposing wave of the same lane "
                         "are within the melee creep attack range (horizontal distance between unit origins)",
                "speed": "lead creep from first move to river entry: ground = summed 2D displacement / time, route = "
                         "route-distance gain / time; sustained = fastest wave creep's ground speed over [first move + 1 s, "
                         "+ 11 s] (excludes start-up, before any clash in every observed wave)",
            },
            "river": {f"{k[0]}.{k[1]}": v for k, v in sorted(profiles.items())},
            "replays": per_replay}


def summarize(obs: dict, early_waves=(1, 2, 3, 4)) -> dict:
    """Medians over replays: travel and clash over ``early_waves``, sustained speed per wave over all measured waves."""
    out = {}
    for lane in LANES:
        lane_out = {}
        clash_s, clash_pos = [], []
        for side in TEAMS.values():
            prof = obs["river"].get(f"{lane}.{side}", {})
            rows = [r for rep in obs["replays"] for r in rep["rows"] if r["lane"] == lane and r["side"] == side
                    and r.get("status") == "derived"]
            early = [r for r in rows if r["wave"] in early_waves]

            def reached(key, group):
                return [r[key] for r in group if (r.get(key) or {}).get("reached") and r[key]["before_clash"]]

            entry, mid = reached("river_entry", early), reached("river_mid", early)
            speed_by_wave = {}
            for r in rows:
                if r.get("sustained_ground_speed") is not None:
                    speed_by_wave.setdefault(r["wave"], []).append(r["sustained_ground_speed"])
            lane_out[side] = {
                "river": prof,
                "early_waves": list(early_waves), "early_rows": len(early),
                "river_entry_travel_s": _r(_median([e["travel_s"] for e in entry]), 2), "river_entry_n": len(entry),
                "river_mid_travel_s": _r(_median([m["travel_s"] for m in mid]), 2), "river_mid_n": len(mid),
                "river_mid_not_reached_before_clash": len(early) - len(mid),
                "ground_speed_to_entry": _r(_median([e["ground_speed"] for e in entry if e.get("ground_speed")])),
                "ground_distance_to_entry": _r(_median([e["ground_distance"] for e in entry if e.get("ground_distance")])),
                "ground_distance_to_mid": _r(_median([m["ground_distance"] for m in mid if m.get("ground_distance")])),
                "sustained_speed_by_wave": {w: _r(_median(v)) for w, v in sorted(speed_by_wave.items())},
                "clash_route_distance": _r(_median([r["clash"]["route_distance"] for r in early if r.get("clash")])),
            }
            if side == "radiant":
                for r in early:
                    if r.get("clash"):
                        clash_s.append(r["clash"]["after_spawn_s"])
                        clash_pos.append(r["clash"]["position"])
        lane_out["clash"] = {"after_spawn_s": _r(_median(clash_s), 2), "n": len(clash_s),
                             "min_s": min(clash_s, default=None), "max_s": max(clash_s, default=None),
                             "position": ([_r(_median([p[0] for p in clash_pos])), _r(_median([p[1] for p in clash_pos]))]
                                          if clash_pos else None)}
        out[lane] = lane_out
    return out


def replay_refs(obs: dict) -> list[dict]:
    return [{"match_id": r["match_id"], "dem_sha256": r["dem_sha256"], "game_build": r["game_build"],
             "parser": r["parser"], "collector_version": r["collector_version"]} for r in obs["replays"]]


def apply_to_paths(paths: list[dict], obs: dict, summary: dict) -> list[dict]:
    """Return ``lane_paths`` rows with the measured river point, travel time and clash (or the reason they are null)."""
    refs = replay_refs(obs)
    out = []
    for row in paths:
        row = dict(row)
        lane_sum = summary.get(row["lane"], {})
        side_sum = lane_sum.get(row["side"])
        if side_sum is None or row.get("polyline") is None:
            out.append(row)
            continue
        prof = side_sum["river"]
        row["observation"] = {"replays": refs, "status": "derived", "method": obs["method"],
                              "single_measurement": len(refs) == 1, "replay_count": len(refs)}
        if prof.get("status") == "derived":
            row.update({"length_to_river": prof["mid"], "river_entry_route_distance": prof["entry"],
                        "river_exit_route_distance": prof["exit"], "river_mid_point": prof["mid_point"],
                        "river_levels_z": {"lane": prof["lane_level_z"], "bed": prof["bed_level_z"],
                                           "threshold": prof["threshold_z"]},
                        "length_to_river_status": "derived", "reason": None})
        else:
            row.update({"length_to_river": None, "length_to_river_status": "unknown", "reason": prof.get("reason", "NO_SAMPLES")})
        if side_sum["river_mid_travel_s"] is not None:
            row.update({"observed_travel_s": side_sum["river_mid_travel_s"], "observed_travel_n": side_sum["river_mid_n"],
                        "observed_travel_reason": None})
        else:
            row.update({"observed_travel_s": None, "observed_travel_n": 0,
                        "observed_travel_reason": "WAVE_MEETS_ENEMY_BEFORE_RIVER" if side_sum["early_rows"] else "NO_SAMPLES"})
        row["river_entry_travel_s"] = side_sum["river_entry_travel_s"]
        row["river_entry_travel_n"] = side_sum["river_entry_n"]
        row["observed_waves"] = side_sum["early_waves"]
        row["ground_speed_to_entry"] = side_sum["ground_speed_to_entry"]
        row["sustained_speed_by_wave"] = side_sum["sustained_speed_by_wave"]
        clash_sum = lane_sum.get("clash", {})
        row["clash"] = {"after_spawn_s": clash_sum.get("after_spawn_s"), "n": clash_sum.get("n"),
                        "min_s": clash_sum.get("min_s"), "max_s": clash_sum.get("max_s"),
                        "position": clash_sum.get("position"), "route_distance": side_sum["clash_route_distance"]}
        out.append(row)
    return out


def lane_observation_rows(obs: dict, run_id: str) -> list[dict]:
    """Flat per-replay, per-wave rows for the normalized ``lane_observations`` table."""
    rows = []
    for rep in obs["replays"]:
        for r in rep["rows"]:
            rows.append({"run_id": run_id, "build_id": obs["build"], "match_id": rep["match_id"],
                         "dem_sha256": rep["dem_sha256"], **r})
    return rows


def speed_runs(by_wave: dict, move_speed, tolerance: float = 3.0) -> list[dict]:
    """Group consecutive waves whose sustained speed stays within ``tolerance`` of the run's first wave."""
    runs: list[dict] = []
    for wave in sorted(int(w) for w in by_wave):
        v = by_wave.get(wave, by_wave.get(str(wave)))
        if v is None:
            continue
        if runs and runs[-1]["last_wave"] == wave - 1 and abs(v - runs[-1]["values"][0]) <= tolerance:
            runs[-1]["values"].append(v)
            runs[-1]["last_wave"] = wave
        else:
            runs.append({"first_wave": wave, "last_wave": wave, "values": [v]})
    out = []
    for r in runs:
        speed = round(statistics.median(r["values"]), 1)
        out.append({"first_wave": r["first_wave"], "last_wave": r["last_wave"], "ground_speed": speed,
                    "vs_move_speed": round(speed / move_speed, 3) if move_speed else None})
    return out


def rules_paths(obs: dict, summary: dict, previous: dict | None = None) -> dict:
    """The ``rules.json lane.paths`` block: measured values only, null with a reason otherwise."""
    block = {"reference_point": (previous or {}).get("reference_point", "river_midpoint_of_lane")}
    n = len(obs["replays"])
    for lane in LANES:
        lane_sum = summary[lane]
        block[lane] = {}
        for side in TEAMS.values():
            s = lane_sum[side]
            prof = s["river"]
            measured = prof.get("status") == "derived"
            entry = {
                "length_to_river": prof["mid"] if measured else None,
                "observed_travel_s": s["river_mid_travel_s"],
                "reason": None if measured and s["river_mid_travel_s"] is not None else (
                    "wave_meets_enemy_before_river" if measured else (prof.get("reason") or "no_samples").lower()),
                "status": "derived" if measured else "unknown",
                "observed_n": s["river_mid_n"],
                "river_entry": {"route_distance": prof.get("entry"), "observed_travel_s": s["river_entry_travel_s"],
                                "observed_n": s["river_entry_n"]},
                "walked_distance_to_river": s["ground_distance_to_mid"],
                "speed_by_waves": speed_runs(s["sustained_speed_by_wave"], obs["move_speed"].get(side)),
            }
            block[lane][side] = entry
        c = lane_sum["clash"]
        block[lane]["clash"] = {
            "observed_s": c["after_spawn_s"], "reason": None if c["after_spawn_s"] is not None else "no_samples",
            "status": "derived" if c["after_spawn_s"] is not None else "unknown", "observed_n": c["n"],
            "range_s": [c["min_s"], c["max_s"]] if c["n"] else None, "position": c["position"],
            "route_distance": {side: lane_sum[side]["clash_route_distance"] for side in TEAMS.values()},
            "waves": lane_sum["radiant"]["early_waves"],
        }
    block["single_measurement"] = n == 1
    block["replay_count"] = n
    return block


def rules_source(obs: dict) -> dict:
    return {"source": "replay.measurement", "build": obs["build"], "tool": "tools/gamedata/replay_lanes.py",
            "replays": [{"match_id": r["match_id"], "dem_sha256": r["dem_sha256"], "game_build": r["game_build"]}
                        for r in obs["replays"]],
            "parser": obs["replays"][0]["parser"] if obs["replays"] else None,
            "method": obs["method"], "contact_distance": obs["contact_distance"],
            "note": "Derived from %d replay(s) of build %d; medians over waves %s. Route distances are along the dataset "
                    "lane polyline from the spawner origin (it includes the step back to the first path_corner that "
                    "creeps do not walk); walked_distance_to_river is the lead creep's own 2D path." % (
                        len(obs["replays"]), obs["build"], "1-4")}


def write_rules(path: Path, obs: dict, summary: dict) -> None:
    rules = json.loads(path.read_text(encoding="utf-8"))
    lane = rules["lane"]
    lane["paths"] = rules_paths(obs, summary, lane.get("paths"))
    observed = {}
    for ln in LANES:
        for side in TEAMS.values():
            observed[f"{ln}.{side}"] = lane["paths"][ln][side]["speed_by_waves"]
    modifiers = lane.get("speed_modifiers", {})
    networked = sorted({v for rep in obs["replays"] for r in rep["rows"]
                        for v in ((r.get("river_entry") or {}).get("networked_move_speed") or [])})
    modifiers["observed"] = {"status": "derived", "move_speed": obs["move_speed"], "by_lane_side": observed,
                             "networked_move_speed_values": networked,
                             "note": "Sustained ground speed of each wave's fastest creep 1-11 s after its spawn, median over "
                                     "replays; networked_move_speed_values lists the replay's m_iMoveSpeed values seen on "
                                     "the lead creeps up to the river entry."}
    lane["speed_modifiers"] = modifiers
    rules.setdefault("sources", {})["lane_paths"] = rules_source(obs)
    path.write_text(json.dumps(rules, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


# ------------------------------------------------------------------------------------------------ CLI

def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("collect")
    c.add_argument("--dem", type=Path, required=True)
    c.add_argument("--out", type=Path, required=True)
    c.add_argument("--until-s", type=float, default=600.0)
    m = sub.add_parser("measure")
    m.add_argument("--samples", type=Path, action="append", required=True)
    m.add_argument("--run-dir", type=Path, required=True)
    m.add_argument("--out", type=Path, required=True)
    m.add_argument("--write-rules", type=Path, help="update this rules.json lane.paths / speed_modifiers.observed")
    args = ap.parse_args(argv)
    if args.cmd == "collect":
        doc = collect(args.dem, args.until_s)
        args.out.write_text(json.dumps(doc, separators=(",", ":")), encoding="utf-8")
        print(json.dumps(doc["replay"]))
        return 0
    norm = args.run_dir / "normalized"
    run = json.loads((args.run_dir / "run.json").read_text(encoding="utf-8"))
    docs = [json.loads(p.read_text(encoding="utf-8")) for p in args.samples]
    obs = measure(docs, json.loads((norm / "lane_paths.json").read_text(encoding="utf-8")),
                  json.loads((norm / "unit_versions.json").read_text(encoding="utf-8")), run["build_id"])
    obs["summary"] = summarize(obs)
    args.out.write_text(json.dumps(obs, indent=1), encoding="utf-8")
    if args.write_rules:
        write_rules(args.write_rules, obs, obs["summary"])
    print(json.dumps(obs["summary"], indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
