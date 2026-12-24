//! Leaves out what a recording does not need. A recording exists to show what GSI delivered and when,
//! to set it beside the replay. `previously` and `added` repeat the packet before. Of the minimap marks
//! it keeps the heroes (where players were) and the lane creeps (where each wave was).

use serde_json::Value;

/// Stated in the header, so a reader never takes a left-out value for an unknown one.
pub(crate) const OMITTED: [&str; 3] = ["previously", "added", "minimap_non_hero_non_lane_creep"];

pub(crate) fn slim(body: &mut Value) {
    let Some(blocks) = body.as_object_mut() else {
        return;
    };
    blocks.remove("previously");
    blocks.remove("added");
    if let Some(marks) = blocks.get_mut("minimap").and_then(Value::as_object_mut) {
        marks.retain(|_, mark| is_kept(mark));
    }
}

const KEPT_UNIT_PREFIXES: [&str; 5] = [
    "npc_dota_hero_",
    "npc_dota_creep_goodguys_",
    "npc_dota_creep_badguys_",
    "npc_dota_goodguys_siege",
    "npc_dota_badguys_siege",
];

fn is_kept(mark: &Value) -> bool {
    ["unitname", "name"].iter().any(|key| {
        mark.get(key).and_then(Value::as_str).is_some_and(|name| {
            KEPT_UNIT_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
    })
}
