"""Tests for the lane replay measurement (tools/gamedata/replay_lanes.py), standard library only.

Synthetic creep tracks only; no test reads a replay or the installed game. Evidence class: source/synthetic.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "gamedata"))

import records as R  # noqa: E402
import replay_lanes as L  # noqa: E402

sys.path.remove(str(ROOT / "tools" / "gamedata"))
for _name in ("replay_lanes", "records"):
    sys.modules.pop(_name, None)

LENGTH = 2048.0
RIVER = (896.0, 1152.0)  # x range of the synthetic river (bin-aligned for both directions)
TICKS_PER_S = 30
START_TICK = 3000  # game time 0


def ground_z(x: float) -> float:
    return 0.0 if RIVER[0] <= x < RIVER[1] else 128.0


def creep(idx: int, team: int, wave: int, speed: float, until_s: float, x0: float | None = None, lateral: float = 0.0):
    """A creep created 20 s before its wave, standing at its spawner, then walking along y=lateral at ``speed``."""
    direction = 1.0 if team == 2 else -1.0
    x0 = (0.0 if team == 2 else LENGTH) if x0 is None else x0
    spawn = (wave - 1) * 30.0
    samples = []
    created = spawn - 20.0
    samples.append([START_TICK + round(created * TICKS_PER_S), round(created, 4), x0, lateral, ground_z(x0), 0, 325])
    t = spawn
    while t <= until_s:
        x = min(LENGTH, max(0.0, x0 + direction * speed * (t - spawn)))
        samples.append([START_TICK + round(t * TICKS_PER_S), round(t, 4), round(x, 2), lateral, ground_z(x), 0, 325])
        t += 2 / TICKS_PER_S
    return {"idx": idx, "serial": 1, "cls": "CDOTA_BaseNPC_Creep_Lane", "team": team, "max_health": 550,
            "attack_capabilities": 1, "s": samples}


def doc(entities, build=7000):
    return {"schema": L.SAMPLES_SCHEMA, "collector_version": L.COLLECTOR_VERSION,
            "replay": {"match_id": 1, "file_name": "1.dem", "dem_sha256": "ab" * 32, "game_build": build,
                       "game_build_source": "synthetic"},
            "parser": {"distribution": "gem-dota", "version": "0", "record_sha256": "00"},
            "until_game_s": 120, "game_start_tick": START_TICK, "pauses": [], "entities": entities}


def lane_paths():
    rows = []
    for lane, y in (("mid", 0.0), ("top", 5000.0)):
        rows.append({"lane": lane, "side": "radiant", "polyline": [[0, y, 128], [LENGTH, y, 128]], "route_length_2d": LENGTH})
        rows.append({"lane": lane, "side": "dire", "polyline": [[LENGTH, y, 128], [0, y, 128]], "route_length_2d": LENGTH})
    return rows


UNITS = [{"unit_name": "npc_dota_creep_goodguys_melee", "attack_range": 100, "move_speed": 100},
         {"unit_name": "npc_dota_creep_badguys_melee", "attack_range": 100, "move_speed": 100}]


class RouteTests(unittest.TestCase):
    def test_projection_and_point(self):
        r = L.Route([[0, 0], [100, 0], [100, 100]])
        self.assertEqual(r.length, 200)
        self.assertEqual(r.project(50, 10), (50, 10))
        s, lat = r.project(110, 50)
        self.assertEqual((s, lat), (150, 10))
        self.assertEqual(r.point_at(150), [100.0, 50.0])


class MeasureTests(unittest.TestCase):
    def measure(self, entities, **kw):
        return L.measure([doc(entities)], lane_paths(), UNITS, 7000, waves=[1, 2], **kw)

    def test_river_band_reach_and_clash(self):
        obs = self.measure([creep(1, 2, 1, 100, 25), creep(2, 3, 1, 100, 25)])
        river = obs["river"]["mid.radiant"]
        self.assertEqual(river["status"], "derived")
        self.assertEqual((river["entry"], river["exit"], river["mid"]), (896.0, 1152.0, 1024.0))
        self.assertEqual((river["lane_level_z"], river["bed_level_z"], river["threshold_z"]), (128, 0.0, 64.0))
        rows = {(r["lane"], r["side"], r["wave"]): r for r in obs["replays"][0]["rows"]}
        rad = rows[("mid", "radiant", 1)]
        # 896 units at 100 u/s from the first move at 0 s
        self.assertAlmostEqual(rad["river_entry"]["travel_s"], 8.96, places=1)
        self.assertTrue(rad["river_entry"]["before_clash"])
        self.assertAlmostEqual(rad["river_entry"]["ground_speed"], 100, delta=0.5)
        # the waves close at 200 u/s from 2048 apart: within 100 units at 9.74 s, before the midpoint (10.24 s)
        self.assertAlmostEqual(rad["clash"]["after_spawn_s"], 9.74, delta=0.07)
        self.assertAlmostEqual(rad["clash"]["position"][0], 1024, delta=8)
        self.assertFalse(rad["river_mid"]["before_clash"])
        self.assertAlmostEqual(rad["sustained_ground_speed"], 100, delta=0.5)
        summary = L.summarize(obs, early_waves=(1,))
        self.assertIsNone(summary["mid"]["radiant"]["river_mid_travel_s"])
        self.assertEqual(summary["mid"]["radiant"]["river_mid_not_reached_before_clash"], 1)
        self.assertEqual(summary["mid"]["clash"]["n"], 1)

    def test_unopposed_wave_reaches_midpoint_and_wave_two_is_assigned(self):
        # a faster radiant wave 2 alone in its lane: no clash, the midpoint is observed
        obs = self.measure([creep(1, 2, 1, 100, 25), creep(2, 3, 1, 100, 25), creep(3, 2, 2, 120, 60)])
        rows = {(r["lane"], r["side"], r["wave"]): r for r in obs["replays"][0]["rows"]}
        w2 = rows[("mid", "radiant", 2)]
        self.assertIsNone(w2["clash"])
        self.assertTrue(w2["river_mid"]["before_clash"])
        self.assertAlmostEqual(w2["river_mid"]["travel_s"], 1024 / 120, delta=0.07)
        self.assertEqual(rows[("mid", "dire", 2)]["status"], "unknown")
        summary = L.summarize(obs, early_waves=(1, 2))
        self.assertAlmostEqual(summary["mid"]["radiant"]["river_mid_travel_s"], 8.53, delta=0.07)
        self.assertEqual(summary["mid"]["radiant"]["sustained_speed_by_wave"][2], 120.0)

    def test_band_not_closed_and_no_depression_stay_unknown(self):
        # the creep stops inside the river: no bank on the far side
        short = creep(1, 2, 1, 100, 10)
        obs = self.measure([short])
        self.assertEqual(obs["river"]["mid.radiant"]["status"], "unknown")
        self.assertEqual(obs["river"]["mid.radiant"]["reason"], "RIVER_BAND_NOT_CLOSED")
        flat = creep(2, 2, 1, 100, 25, lateral=5000.0)  # top lane is flat: no z below the lane level
        for s in flat["s"]:
            s[4] = 128.0
        obs = self.measure([flat])
        self.assertEqual(obs["river"]["top.radiant"]["reason"], "NO_RIVER_DEPRESSION")
        self.assertIsNone(obs["river"]["top.radiant"].get("mid"))

    def test_off_lane_and_off_schedule_creeps_are_ignored(self):
        late = creep(1, 2, 1, 100, 25)
        for s in late["s"][1:]:
            s[1] += 7.0  # first move at 7 s: not a wave time
        far = creep(2, 2, 1, 100, 25, x0=900.0)  # not at a spawner
        obs = self.measure([late, far])
        self.assertTrue(all(r["status"] == "unknown" for r in obs["replays"][0]["rows"]))

    def test_build_mismatch_and_missing_attack_range_fail(self):
        with self.assertRaises(ValueError):
            L.measure([doc([], build=6999)], lane_paths(), UNITS, 7000)
        with self.assertRaises(ValueError):
            L.measure([doc([])], lane_paths(), [{"unit_name": "npc_dota_creep_goodguys_melee"}], 7000)

    def test_apply_to_paths_fills_measured_values_and_reasons(self):
        obs = self.measure([creep(1, 2, 1, 100, 25), creep(2, 3, 1, 100, 25)])
        summary = L.summarize(obs, early_waves=(1,))
        rows = {(r["lane"], r["side"]): r for r in L.apply_to_paths(lane_paths(), obs, summary)}
        mid = rows[("mid", "radiant")]
        self.assertEqual(mid["length_to_river"], 1024.0)
        self.assertEqual(mid["length_to_river_status"], "derived")
        self.assertIsNone(mid["observed_travel_s"])
        self.assertEqual(mid["observed_travel_reason"], "WAVE_MEETS_ENEMY_BEFORE_RIVER")
        self.assertIn(mid["observed_travel_reason"], R.REASONS)
        self.assertAlmostEqual(mid["river_entry_travel_s"], 8.96, delta=0.07)
        self.assertTrue(mid["observation"]["single_measurement"])
        top = rows[("top", "radiant")]
        self.assertIsNone(top["length_to_river"])
        self.assertIn(top["reason"], R.REASONS)
        flat = L.lane_observation_rows(obs, "run")
        self.assertTrue(all(r["dem_sha256"] == "ab" * 32 for r in flat))

    def test_speed_runs_split_where_the_speed_changes(self):
        runs = L.speed_runs({"1": 344.1, "2": 343.5, "3": 344.0, "4": 325.0, "6": 325.2}, 325)
        self.assertEqual([(r["first_wave"], r["last_wave"], r["ground_speed"]) for r in runs],
                         [(1, 3, 344.0), (4, 4, 325.0), (6, 6, 325.2)])
        self.assertEqual(runs[0]["vs_move_speed"], 1.058)

    def test_rules_block_and_writer_keep_unmeasured_values_null(self):
        obs = self.measure([creep(1, 2, 1, 100, 25), creep(2, 3, 1, 100, 25)])
        summary = L.summarize(obs, early_waves=(1,))
        block = L.rules_paths(obs, summary, {"reference_point": "river_midpoint_of_lane"})
        mid = block["mid"]["radiant"]
        self.assertEqual((mid["length_to_river"], mid["observed_travel_s"], mid["reason"]),
                         (1024.0, None, "wave_meets_enemy_before_river"))
        top = block["top"]["radiant"]
        self.assertEqual((top["length_to_river"], top["observed_travel_s"], top["status"]), (None, None, "unknown"))
        self.assertTrue(top["reason"])
        self.assertAlmostEqual(block["mid"]["clash"]["observed_s"], 9.74, delta=0.07)
        self.assertIsNone(block["top"]["clash"]["observed_s"])
        self.assertTrue(block["single_measurement"])
        import json
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rules.json"
            path.write_text(json.dumps({"lane": {"paths": {"reference_point": "river_midpoint_of_lane"},
                                                 "speed_modifiers": {"status": "unverified"}}, "sources": {}}),
                            encoding="utf-8")
            L.write_rules(path, obs, summary)
            rules = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(rules["lane"]["speed_modifiers"]["status"], "unverified")
        self.assertEqual(rules["lane"]["speed_modifiers"]["observed"]["networked_move_speed_values"], [325])
        self.assertEqual(rules["sources"]["lane_paths"]["source"], "replay.measurement")
        self.assertEqual(rules["sources"]["lane_paths"]["replays"][0]["dem_sha256"], "ab" * 32)


if __name__ == "__main__":
    unittest.main()
