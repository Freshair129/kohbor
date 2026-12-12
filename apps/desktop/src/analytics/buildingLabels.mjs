const LANES = Object.freeze({
  top: "เลนบน",
  mid: "เลนกลาง",
  bot: "เลนล่าง",
});

const TOWER_ID = /^(?:dota_)?(?:goodguys|badguys)_tower([1-4])(?:_(top|mid|bot))?$/;
const RAX_ID = /^(?:dota_)?(?:goodguys|badguys|good|bad)_rax_(melee|range|ranged)_(top|mid|bot)$/;
const FILLER_ID = /^(?:dota_)?(?:goodguys|badguys|good|bad)_filler(?:_(top|mid|bot))?$/;
const ANCIENT_IDS = new Set([
  "dota_goodguys_fort", "goodguys_fort", "good_fort",
  "dota_badguys_fort", "badguys_fort", "bad_fort",
]);

/** Convert known Dota building ids into concise labels while preserving unknown ids. */
export function buildingLabel(value) {
  if (typeof value !== "string" || value.trim().length === 0) return "—";
  const id = value.trim().toLowerCase();

  const tower = TOWER_ID.exec(id);
  if (tower) return `ป้อมระดับ ${tower[1]} · ${LANES[tower[2]] ?? "—"}`;

  const rax = RAX_ID.exec(id);
  if (rax) {
    const kind = rax[1] === "melee" ? "ประชิด" : "ระยะไกล";
    return `ค่ายทหาร${kind} · ${LANES[rax[2]]}`;
  }

  if (ANCIENT_IDS.has(id)) return "Ancient (ป้อมหลัก)";

  const filler = FILLER_ID.exec(id);
  if (filler) return `อาคารเสริม${filler[1] ? ` · ${LANES[filler[1]]}` : ""}`;

  return `${value.trim()} · —`;
}

/** A destroyed-at value is seekable only when it is a finite game-clock time. */
export function isSeekableBuildingTime(value) {
  return typeof value === "number" && Number.isFinite(value) && value >= 0;
}

/** Return a sorted copy, preserving source order for tied or unavailable times. */
export function sortBuildingsByDestroyedAt(buildings) {
  return buildings
    .map((building, index) => ({ building, index }))
    .sort((left, right) => {
      const leftTime = isSeekableBuildingTime(left.building?.destroyed_at_s) ? left.building.destroyed_at_s : null;
      const rightTime = isSeekableBuildingTime(right.building?.destroyed_at_s) ? right.building.destroyed_at_s : null;
      if (leftTime === null && rightTime === null) return left.index - right.index;
      if (leftTime === null) return 1;
      if (rightTime === null) return -1;
      return leftTime - rightTime || left.index - right.index;
    })
    .map(({ building }) => building);
}
