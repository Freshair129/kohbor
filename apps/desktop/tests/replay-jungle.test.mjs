import assert from "node:assert/strict";
import { test } from "node:test";
import { replayJungleSectionVisible } from "../src/analytics/jungleMapModel.mjs";

test("replay_jungle_section_hidden_below_schema_3_3", () => {
  assert.equal(replayJungleSectionVisible({ manifest: { schema: "3.2" } }), false);
  assert.equal(replayJungleSectionVisible({ manifest: { schema: "3.3" } }), true);
});
