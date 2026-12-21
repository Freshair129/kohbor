/** Strip column for one enemy slot: an unknown hero renders flat (no buttons, no hover) with a "?" marker. */
export function slotPresentation(row) {
  const slot = Number.isInteger(row?.slot) ? row.slot : 0;
  const known = typeof row?.heroId === "string" && row.heroId.length > 0;
  return known
    ? { known: true, className: "enemy-timer-slot", label: `ศัตรู ${slot + 1}`, marker: null }
    : { known: false, className: "enemy-timer-slot is-empty", label: `ศัตรู ${slot + 1} ไม่ทราบฮีโร่`, marker: "?" };
}

export function estimatedUltimateLevel(gameClockSeconds) {
  // Kohbor has no per-minute hero-level observations in its reviewed replay data yet.
  return Number.isInteger(gameClockSeconds) && gameClockSeconds >= 0 ? 1 : null;
}

export function formatTimer(seconds) {
  if (!Number.isInteger(seconds) || seconds < 0) return "—";
  return String(seconds);
}

export function timerCell({ cooldown, timer }) {
  if (!Number.isInteger(cooldown) || cooldown <= 0) return { enabled: false, state: "unknown", label: "ไม่มีข้อมูลคูลดาวน์" };
  if (!timer) return { enabled: true, state: "idle", label: "เริ่มจับเวลา" };
  if (timer.state === "estimated_ready") return { enabled: true, state: "estimated_ready", label: "คาดว่าพร้อม" };
  if (timer.state !== "running" || !Number.isInteger(timer.remaining_s)) return { enabled: false, state: "unknown", label: "สถานะไม่ทราบ" };
  return { enabled: true, state: "running", label: formatTimer(timer.remaining_s) };
}

/** Where the ult level came from: "manual" (owner), "scoreboard" (held floor) or "default" (unmeasured guess). */
export function levelSource(value) {
  return value === "manual" || value === "scoreboard" ? value : "default";
}

/** Badge text on an idle ult cell. A guessed level is never shown as a number. */
export function ultBadge(level, source) {
  return levelSource(source) === "default" || !Number.isInteger(level) ? "L?" : `L${level}`;
}

/** Short Thai level note for the title/aria text. Only a manual choice is stated without a caveat. */
export function levelNote(level, source) {
  const kind = levelSource(source);
  if (kind === "manual") return `ระดับ ${level} (ตั้งเอง)`;
  if (kind === "scoreboard") return `ระดับ ${level} (ประเมิน จากสกอร์บอร์ดล่าสุด)`;
  return "ระดับไม่ทราบ (ประเมิน)";
}

/** Text shown inside the cell under the icon. */
export function cellBadge({ kind, cell, level, source }) {
  if (cell.state === "running") return cell.label;
  if (cell.state === "estimated_ready") return "✓พร้อม";
  if (cell.state === "idle" && kind === "ult") return ultBadge(level, source);
  return "";
}

/** Left click only starts an idle or expired timer; a running timer ignores it. */
export function clickAction(cell) {
  return cell.state === "idle" || cell.state === "estimated_ready" ? "start" : "none";
}

/** Right click cancels any timer that exists; on an idle ult cell it cycles the level instead. */
export function contextAction({ kind, cell }) {
  if (cell.state === "running" || cell.state === "estimated_ready") return "reset";
  if (cell.state === "idle" && kind === "ult") return "cycle-level";
  return "none";
}

export function nextLevel(level) {
  return Number.isInteger(level) && level >= 1 && level <= 3 ? (level % 3) + 1 : 1;
}

/** Thai suffix for every cell title when the cooldown table is an older build's estimate; "" for an exact table. */
export function estimateSuffix(tableBuild) {
  return Number.isInteger(tableBuild) ? ` · ประเมินจากบิลด์ ${tableBuild}` : "";
}

/** Thai suffix for a player-reported timer; other sources add no note. */
export function timerSourceNote(source) {
  return source === "user_reported" ? " · รายงานโดยผู้เล่น (ประเมิน)" : "";
}

/** Suffix for a table delivery supplied (UPDATE-006); the bundled table adds none and an estimate has its own note. */
export function tableSourceNote(source) {
  if (source === "delivered") return " · ตารางที่ดาวน์โหลดแล้ว";
  if (source === "cached") return " · ตารางที่ดาวน์โหลดไว้ก่อนหน้า";
  return "";
}

/** Strip-level marker for an estimated table: a "≈" glyph per cell plus its explanation, or null when exact/unknown. */
export function estimateMarker({ estimated, tableBuild, installedBuild }) {
  if (estimated !== true || !Number.isInteger(tableBuild)) return null;
  const installed = Number.isInteger(installedBuild) ? `, ติดตั้ง ${installedBuild}` : "";
  return { glyph: "≈", title: `ตารางคูลดาวน์ประเมินจากบิลด์ ${tableBuild}${installed}` };
}

/** Title (hover) and aria text for a cell: state, level caveat and the mouse gestures. */
export function cellTitle({ kind, cell, level, source, estimatedFromBuild, timerSource, tableSource }) {
  const title = cellTitleBase({ kind, cell, level, source });
  return title + estimateSuffix(estimatedFromBuild) + tableSourceNote(tableSource) + timerSourceNote(timerSource);
}

function cellTitleBase({ kind, cell, level, source }) {
  if (cell.state === "unknown") return cell.label;
  const parts = [cell.state === "running" ? `เหลือ ${cell.label} วินาที` : cell.label];
  if (kind === "ult") parts.push(levelNote(level, source));
  if (cell.state === "idle") parts.push("คลิกซ้าย: เริ่มนับ");
  else if (cell.state === "estimated_ready") parts.push("คลิกซ้าย: เริ่มนับใหม่", "คลิกขวา: ยกเลิก");
  else parts.push("คลิกขวา: ยกเลิก");
  if (kind === "ult" && cell.state === "idle") parts.push("คลิกขวา: เปลี่ยนระดับ");
  return parts.join(" · ");
}
