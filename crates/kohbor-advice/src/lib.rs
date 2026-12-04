//! Closed cloud-context projection (ADVICE-003).
//!
//! Pure: no network, no client, no clock. The projection reads only allow-listed paths of the
//! in-memory local state, one by one, into a purpose-built output type. It never serializes the
//! local state and redacts afterwards. A value that is missing, of the wrong type or out of the
//! schema range becomes unknown (`None`, serialized as `null`), never 0 or a default.
//! Contract: contracts/cloud-context.schema.json (read-only here; `tests/schema_drift.rs` guards it).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Raw {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Map(BTreeMap<String, Raw>),
}

pub const SCHEMA_VERSION: &str = "1.0.0";
pub const TOP_FIELDS: &[&str] = &["schema_version", "phase", "own", "team_score"];
pub const OWN_FIELDS: &[&str] = &[
    "hero_id",
    "level",
    "kills",
    "deaths",
    "assists",
    "net_worth",
    "gold",
    "hp_percent",
    "mana_percent",
];
pub const TEAM_FIELDS: &[&str] = &["radiant", "dire"];
pub const PHASES: &[&str] = &["pregame", "early", "mid", "late", "postgame", "unknown"];

const MAX_INT: i64 = 9_007_199_254_740_991;
const HERO_PREFIX: &str = "npc_dota_hero_";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Pregame,
    Early,
    Mid,
    Late,
    Postgame,
    Unknown,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Pregame => "pregame",
            Phase::Early => "early",
            Phase::Mid => "mid",
            Phase::Late => "late",
            Phase::Postgame => "postgame",
            Phase::Unknown => "unknown",
        }
    }
    fn parse(s: &str) -> Phase {
        match s {
            "pregame" => Phase::Pregame,
            "early" => Phase::Early,
            "mid" => Phase::Mid,
            "late" => Phase::Late,
            "postgame" => Phase::Postgame,
            _ => Phase::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OwnStats {
    pub hero_id: Option<String>,
    pub level: Option<i64>,
    pub kills: Option<i64>,
    pub deaths: Option<i64>,
    pub assists: Option<i64>,
    pub net_worth: Option<i64>,
    pub gold: Option<i64>,
    pub hp_percent: Option<f64>,
    pub mana_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TeamScore {
    pub radiant: Option<i64>,
    pub dire: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CloudContext {
    pub phase: Phase,
    pub own: OwnStats,
    pub team_score: TeamScore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionError {
    /// Cloud consent is off: nothing is built.
    ConsentOff,
    /// The local state is not a map.
    InvalidInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation(pub String);

fn valid_hero(s: &str) -> bool {
    match s.strip_prefix(HERO_PREFIX) {
        Some(t) => {
            (1..=100).contains(&t.len())
                && t.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        }
        None => false,
    }
}
fn int_in(v: i64, min: i64, max: i64) -> Option<i64> {
    (min..=max).contains(&v).then_some(v)
}
fn pct_in(v: f64) -> Option<f64> {
    (v.is_finite() && (0.0..=100.0).contains(&v)).then_some(v)
}

fn get<'a>(m: &'a BTreeMap<String, Raw>, k: &str) -> Option<&'a Raw> {
    m.get(k)
}
fn get_int(m: &BTreeMap<String, Raw>, k: &str, min: i64, max: i64) -> Option<i64> {
    match get(m, k) {
        Some(Raw::Int(v)) => int_in(*v, min, max),
        _ => None,
    }
}
fn get_pct(m: &BTreeMap<String, Raw>, k: &str) -> Option<f64> {
    match get(m, k) {
        Some(Raw::Int(v)) => pct_in(*v as f64),
        Some(Raw::Float(v)) => pct_in(*v),
        _ => None,
    }
}
fn sub<'a>(m: &'a BTreeMap<String, Raw>, k: &str) -> Option<&'a BTreeMap<String, Raw>> {
    match m.get(k) {
        Some(Raw::Map(x)) => Some(x),
        _ => None,
    }
}

/// Build the closed projection. Consent is checked first; with consent off nothing is read.
pub fn build(state: &Raw, consent: bool) -> Result<CloudContext, ProjectionError> {
    if !consent {
        return Err(ProjectionError::ConsentOff);
    }
    let Raw::Map(top) = state else {
        return Err(ProjectionError::InvalidInput);
    };
    let phase = match get(top, "phase") {
        Some(Raw::Text(s)) => Phase::parse(s),
        _ => Phase::Unknown,
    };
    let empty = BTreeMap::new();
    let own_in = sub(top, "own").unwrap_or(&empty);
    let team_in = sub(top, "team_score").unwrap_or(&empty);
    let own = OwnStats {
        hero_id: match get(own_in, "hero_id") {
            Some(Raw::Text(s)) if valid_hero(s) => Some(s.clone()),
            _ => None,
        },
        level: get_int(own_in, "level", 1, 30),
        kills: get_int(own_in, "kills", 0, MAX_INT),
        deaths: get_int(own_in, "deaths", 0, MAX_INT),
        assists: get_int(own_in, "assists", 0, MAX_INT),
        net_worth: get_int(own_in, "net_worth", 0, MAX_INT),
        gold: get_int(own_in, "gold", 0, MAX_INT),
        hp_percent: get_pct(own_in, "hp_percent"),
        mana_percent: get_pct(own_in, "mana_percent"),
    };
    let team_score = TeamScore {
        radiant: get_int(team_in, "radiant", 0, MAX_INT),
        dire: get_int(team_in, "dire", 0, MAX_INT),
    };
    Ok(CloudContext {
        phase,
        own,
        team_score,
    })
}

fn oi(v: Option<i64>) -> Raw {
    v.map_or(Raw::Null, Raw::Int)
}
fn of(v: Option<f64>) -> Raw {
    v.map_or(Raw::Null, Raw::Float)
}
fn m(items: Vec<(&str, Raw)>) -> Raw {
    Raw::Map(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl CloudContext {
    /// Wire form. The destructuring below has no `..`: adding a field to the output types
    /// fails to compile until it is handled here (and then `tests/schema_drift.rs` checks it
    /// against the schema).
    pub fn to_raw(&self) -> Raw {
        let CloudContext {
            phase,
            own,
            team_score,
        } = self;
        let OwnStats {
            hero_id,
            level,
            kills,
            deaths,
            assists,
            net_worth,
            gold,
            hp_percent,
            mana_percent,
        } = own;
        let TeamScore { radiant, dire } = team_score;
        m(vec![
            ("schema_version", Raw::Text(SCHEMA_VERSION.to_string())),
            ("phase", Raw::Text(phase.as_str().to_string())),
            (
                "own",
                m(vec![
                    ("hero_id", hero_id.clone().map_or(Raw::Null, Raw::Text)),
                    ("level", oi(*level)),
                    ("kills", oi(*kills)),
                    ("deaths", oi(*deaths)),
                    ("assists", oi(*assists)),
                    ("net_worth", oi(*net_worth)),
                    ("gold", oi(*gold)),
                    ("hp_percent", of(*hp_percent)),
                    ("mana_percent", of(*mana_percent)),
                ]),
            ),
            (
                "team_score",
                m(vec![("radiant", oi(*radiant)), ("dire", oi(*dire))]),
            ),
        ])
    }

    /// Compact JSON text of the wire form (keys in sorted order). Hero ids are validated
    /// to `[a-z0-9_]`, so no string escaping is needed.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        write_json(&self.to_raw(), &mut out);
        out
    }
}

fn write_json(r: &Raw, out: &mut String) {
    match r {
        Raw::Null => out.push_str("null"),
        Raw::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Raw::Int(i) => out.push_str(&i.to_string()),
        Raw::Float(f) => {
            if f.is_finite() {
                out.push_str(&format!("{f:?}"));
            } else {
                out.push_str("null");
            }
        }
        Raw::Text(s) => {
            out.push('"');
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Raw::Map(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(&Raw::Text(k.clone()), out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

fn exact_keys(map: &BTreeMap<String, Raw>, allowed: &[&str], at: &str) -> Result<(), Violation> {
    for k in map.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(Violation(format!("{at}: field not in allow-list: {k}")));
        }
    }
    for k in allowed {
        if !map.contains_key(*k) {
            return Err(Violation(format!("{at}: required field missing: {k}")));
        }
    }
    Ok(())
}

fn check_int(v: &Raw, min: i64, max: i64, at: &str) -> Result<(), Violation> {
    match v {
        Raw::Null => Ok(()),
        Raw::Int(i) if int_in(*i, min, max).is_some() => Ok(()),
        _ => Err(Violation(format!("{at}: not null or integer {min}..{max}"))),
    }
}

/// Hand-written check of a wire value against the schema: exact key sets at every level
/// (extra fields rejected, required fields present), `schema_version`, phase enum, types and ranges.
pub fn validate_wire(wire: &Raw) -> Result<(), Violation> {
    let Raw::Map(top) = wire else {
        return Err(Violation("root: not an object".into()));
    };
    exact_keys(top, TOP_FIELDS, "root")?;
    match top.get("schema_version") {
        Some(Raw::Text(s)) if s == SCHEMA_VERSION => {}
        _ => return Err(Violation("schema_version: must equal 1.0.0".into())),
    }
    match top.get("phase") {
        Some(Raw::Text(s)) if PHASES.contains(&s.as_str()) => {}
        _ => return Err(Violation("phase: not in enum".into())),
    }
    let Some(Raw::Map(own)) = top.get("own") else {
        return Err(Violation("own: not an object".into()));
    };
    exact_keys(own, OWN_FIELDS, "own")?;
    match own.get("hero_id") {
        Some(Raw::Null) => {}
        Some(Raw::Text(s)) if valid_hero(s) => {}
        _ => return Err(Violation("own.hero_id: bad value".into())),
    }
    check_int(&own["level"], 1, 30, "own.level")?;
    for k in ["kills", "deaths", "assists", "net_worth", "gold"] {
        check_int(&own[k], 0, MAX_INT, &format!("own.{k}"))?;
    }
    for k in ["hp_percent", "mana_percent"] {
        match &own[k] {
            Raw::Null => {}
            Raw::Int(i) if pct_in(*i as f64).is_some() => {}
            Raw::Float(f) if pct_in(*f).is_some() => {}
            _ => return Err(Violation(format!("own.{k}: not null or number 0..100"))),
        }
    }
    let Some(Raw::Map(team)) = top.get("team_score") else {
        return Err(Violation("team_score: not an object".into()));
    };
    exact_keys(team, TEAM_FIELDS, "team_score")?;
    for k in TEAM_FIELDS {
        check_int(&team[*k], 0, MAX_INT, &format!("team_score.{k}"))?;
    }
    Ok(())
}
