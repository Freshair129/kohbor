//! Leaves out what a recording does not need. A recording exists to show what GSI delivered and when,
//! to set it beside the replay; the replay already holds the world. `previously` and `added` repeat
//! the packet before, and of the minimap marks only the hero marks are compared.

use serde_json::Value;

/// Stated in the header, so a reader never takes a left-out value for an unknown one.
pub(crate) const OMITTED: [&str; 3] = ["previously", "added", "minimap_non_hero"];

pub(crate) fn slim(body: &mut Value) {
    let Some(blocks) = body.as_object_mut() else {
        return;
    };
    blocks.remove("previously");
    blocks.remove("added");
    if let Some(marks) = blocks.get_mut("minimap").and_then(Value::as_object_mut) {
        marks.retain(|_, mark| is_hero(mark));
    }
}

fn is_hero(mark: &Value) -> bool {
    ["unitname", "name"].iter().any(|key| {
        mark.get(key)
            .and_then(Value::as_str)
            .is_some_and(|name| name.starts_with("npc_dota_hero_"))
    })
}
