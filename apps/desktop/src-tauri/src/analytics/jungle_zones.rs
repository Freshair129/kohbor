use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct ZoneId(String);

impl ZoneId {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug)]
struct ReferenceCamp {
    #[cfg_attr(not(test), allow(dead_code))]
    // only the tests read id/size; kept to mirror the source file
    id: u64,
    x: i32,
    y: i32,
    zone: String,
    #[cfg_attr(not(test), allow(dead_code))]
    // only the tests read id/size; kept to mirror the source file
    size: String,
}

// One patch-scoped data file feeds the renderer and this host lookup, so camp positions have one home.
// The source file contains the parsed 7.42 replay positions, their size, and the owner-defined zone.
const JUNGLE_DATA_742: &str = include_str!("../../../src/assets/game-data/7.42/rules.json");
static CAMPS_742: OnceLock<Vec<ReferenceCamp>> = OnceLock::new();

fn reference_camps_742() -> &'static [ReferenceCamp] {
    CAMPS_742.get_or_init(|| {
        let data: Value =
            serde_json::from_str(JUNGLE_DATA_742).expect("embedded 7.42 jungle data is valid JSON");
        data.get("camps")
            .and_then(Value::as_array)
            .expect("embedded 7.42 jungle data contains camp rows")
            .iter()
            .map(|camp| ReferenceCamp {
                id: camp
                    .get("id")
                    .and_then(Value::as_u64)
                    .expect("camp id is an unsigned integer"),
                x: camp
                    .get("x")
                    .and_then(Value::as_i64)
                    .and_then(|value| i32::try_from(value).ok())
                    .expect("camp x is an i32"),
                y: camp
                    .get("y")
                    .and_then(Value::as_i64)
                    .and_then(|value| i32::try_from(value).ok())
                    .expect("camp y is an i32"),
                zone: camp
                    .get("zone")
                    .and_then(Value::as_str)
                    .expect("camp zone is text")
                    .to_owned(),
                size: camp
                    .get("size")
                    .and_then(Value::as_str)
                    .expect("camp size is text")
                    .to_owned(),
            })
            .collect()
    })
}

pub(crate) fn zone_for_camp(camp_id: u64, bundle_camps: &Value) -> Option<ZoneId> {
    let camp = bundle_camps
        .as_array()?
        .iter()
        .find(|camp| camp.get("id").and_then(Value::as_u64) == Some(camp_id))?;
    let x = camp.get("x")?.as_i64()? as f64;
    let y = camp.get("y")?.as_i64()? as f64;
    let mut nearest = reference_camps_742()
        .iter()
        .map(|reference| {
            let dx = x - f64::from(reference.x);
            let dy = y - f64::from(reference.y);
            (dx.hypot(dy), reference)
        })
        .collect::<Vec<_>>();
    nearest.sort_by(|left, right| left.0.total_cmp(&right.0));
    let &(distance, camp) = nearest.first()?;
    let next_distance = nearest.get(1)?.0;
    (distance <= 600.0 && next_distance - distance > 600.0).then(|| ZoneId(camp.zone.clone()))
}

pub(crate) fn zone_names() -> BTreeMap<String, String> {
    [
        ("R1", "ป่า Radiant 1"),
        ("R2", "ป่า Radiant 2"),
        ("R3", "ป่า Radiant 3"),
        ("R4", "ป่า Radiant 4"),
        ("R5", "ป่า Radiant 5"),
        ("R6", "ป่า Radiant 6"),
        ("D1", "ป่า Dire 1"),
        ("D2", "ป่า Dire 2"),
        ("D3", "ป่า Dire 3"),
        ("D4", "ป่า Dire 4"),
        ("D5", "ป่า Dire 5"),
    ]
    .into_iter()
    .map(|(id, name)| (id.to_owned(), format!("{name} ({id})")))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{reference_camps_742, zone_for_camp, zone_names};
    use serde_json::json;

    #[test]
    fn v742_reference_table_exposes_size_for_every_camp() {
        let camps = reference_camps_742();
        assert_eq!(camps.len(), 28);
        assert!(camps
            .iter()
            .all(|camp| matches!(camp.size.as_str(), "small" | "medium" | "large" | "ancient")));
        assert_eq!(
            camps.iter().find(|camp| camp.id == 0).unwrap().size,
            "large"
        );
    }

    #[test]
    fn v742_reference_camps_map_to_the_owner_zones() {
        let camps = json!([
            {"id": 3, "x": -5024, "y": -96, "type": "small"},
            {"id": 20, "x": 3392, "y": -1408, "type": "medium"},
            {"id": 15, "x": 336, "y": 7696, "type": "large"}
        ]);
        assert_eq!(zone_for_camp(3, &camps).unwrap().as_str(), "R1");
        assert_eq!(zone_for_camp(20, &camps).unwrap().as_str(), "D1");
        assert_eq!(zone_for_camp(15, &camps).unwrap().as_str(), "D4");
        assert_eq!(zone_names()["R1"], "ป่า Radiant 1 (R1)");
    }

    #[test]
    fn camp_outside_the_600_unit_radius_is_unmapped() {
        let camps = json!([{"id": 5, "x": -4423, "y": -96, "type": "small"}]);
        assert!(zone_for_camp(5, &camps).is_none());
    }

    #[test]
    fn close_second_nearest_reference_is_ambiguous() {
        let camps = json!([{"id": 9, "x": -8181, "y": -1138, "type": "small"}]);
        assert!(zone_for_camp(9, &camps).is_none());
    }

    #[test]
    fn runtime_camp_ids_are_resolved_by_position_not_reference_id() {
        let camps = json!([
            {"id": 88, "x": 1224, "y": 4176, "type": "small"},
            {"id": 3, "x": 8000, "y": 5000, "type": "large"}
        ]);
        assert_eq!(zone_for_camp(88, &camps).unwrap().as_str(), "D3");
        assert!(zone_for_camp(3, &camps).is_none());
    }
}
