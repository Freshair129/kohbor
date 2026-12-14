//! Bundled, per-build carry role tags.

use std::collections::BTreeMap;

use crate::intent::{Role, RoleTags};

#[derive(Clone, Debug, Default)]
pub struct StaticCarryTags {
    entries: BTreeMap<String, CarryTag>,
}

#[derive(Clone, Debug)]
struct CarryTag {
    carry: bool,
    reviewed: bool,
}

#[derive(Default)]
struct EntryBuilder {
    hero_id: Option<String>,
    carry: Option<bool>,
    source_seen: bool,
    reviewed: Option<bool>,
    last_field_comma: bool,
    field_count: usize,
}

impl StaticCarryTags {
    /// Parse the one-key-per-line JSON representation without external crates.
    pub fn from_json(source: &str) -> Result<Self, String> {
        let mut tags = Self::default();
        let mut schema_seen = false;
        let mut saw_root = false;
        let mut header_depth = 1_usize;
        let mut saw_entries = false;
        let mut in_entries = false;
        let mut entries_closed = false;
        let mut root_closed = false;
        let mut current: Option<EntryBuilder> = None;
        let mut previous_entry_comma: Option<bool> = None;
        let mut previous_id: Option<String> = None;

        for raw_line in source.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if root_closed {
                return Err("content after document".to_owned());
            }

            if !saw_root {
                if line != "{" {
                    return Err("document must start with an object".to_owned());
                }
                saw_root = true;
                continue;
            }

            if let Some(entry) = current.as_mut() {
                if line == "}" || line == "}," {
                    if entry.field_count == 0 || entry.last_field_comma {
                        return Err("invalid entry ending".to_owned());
                    }
                    let hero_id = entry
                        .hero_id
                        .take()
                        .ok_or_else(|| "entry is missing hero_id".to_owned())?;
                    let carry = entry
                        .carry
                        .ok_or_else(|| "entry is missing carry".to_owned())?;
                    if !entry.source_seen {
                        return Err("entry is missing source".to_owned());
                    }
                    let reviewed = entry
                        .reviewed
                        .ok_or_else(|| "entry is missing reviewed".to_owned())?;
                    if previous_id
                        .as_ref()
                        .is_some_and(|previous| previous >= &hero_id)
                    {
                        return Err("hero ids are not strictly sorted".to_owned());
                    }
                    previous_id = Some(hero_id.clone());
                    tags.entries.insert(hero_id, CarryTag { carry, reviewed });
                    previous_entry_comma = Some(line == "},");
                    current = None;
                    continue;
                }

                if entry.field_count > 0 && !entry.last_field_comma {
                    return Err("entry fields are missing a comma".to_owned());
                }
                let (key, value) = split_key_value(line)?;
                let (comma, raw_value) = split_trailing_comma(value);
                match key {
                    "hero_id" => {
                        if entry.hero_id.is_some() {
                            return Err("duplicate hero_id key".to_owned());
                        }
                        entry.hero_id = Some(parse_json_string(raw_value)?);
                    }
                    "carry" => {
                        if entry.carry.is_some() {
                            return Err("duplicate carry key".to_owned());
                        }
                        entry.carry = Some(parse_json_bool(raw_value)?);
                    }
                    "source" => {
                        if entry.source_seen {
                            return Err("duplicate source key".to_owned());
                        }
                        let _ = parse_json_string(raw_value)?;
                        entry.source_seen = true;
                    }
                    "reviewed" => {
                        if entry.reviewed.is_some() {
                            return Err("duplicate reviewed key".to_owned());
                        }
                        entry.reviewed = Some(parse_json_bool(raw_value)?);
                    }
                    _ => return Err("unrecognised entry key".to_owned()),
                }
                entry.last_field_comma = comma;
                entry.field_count += 1;
                continue;
            }

            if entries_closed && !in_entries {
                if line == "}" {
                    root_closed = true;
                    continue;
                }
                return Err("unrecognised line after entries".to_owned());
            }

            if in_entries {
                if line == "{" {
                    if previous_entry_comma == Some(false) {
                        return Err("missing comma between entries".to_owned());
                    }
                    previous_entry_comma = None;
                    current = Some(EntryBuilder::default());
                    continue;
                }
                if line == "]" {
                    if previous_entry_comma == Some(true) {
                        return Err("trailing comma in entries".to_owned());
                    }
                    entries_closed = true;
                    in_entries = false;
                    continue;
                }
                return Err("unrecognised line in entries".to_owned());
            }

            if line == "\"entries\": [" {
                if header_depth != 1 {
                    return Err("entries start inside a header block".to_owned());
                }
                saw_entries = true;
                in_entries = true;
                continue;
            }
            if line == "\"entries\": []," || line == "\"entries\": []" {
                if header_depth != 1 {
                    return Err("entries start inside a header block".to_owned());
                }
                saw_entries = true;
                entries_closed = true;
                continue;
            }
            if line == "{" || line == "\"files\": [" {
                header_depth += 1;
                validate_header_line(line)?;
                continue;
            }
            if matches!(line, "}" | "}," | "]" | "],") {
                if header_depth <= 1 {
                    return Err("document closed before entries".to_owned());
                }
                header_depth -= 1;
                validate_header_line(line)?;
                continue;
            }

            if let Some((key, value)) = split_key_value_optional(line) {
                if key == "schema" {
                    if header_depth != 1 {
                        return Err("schema is not at the document root".to_owned());
                    }
                    if schema_seen {
                        return Err("duplicate schema key".to_owned());
                    }
                    let (comma, raw_value) = split_trailing_comma(value);
                    if !comma || parse_json_string(raw_value)? != "kohbor.voice-carry-tags/1" {
                        return Err("wrong schema".to_owned());
                    }
                    schema_seen = true;
                }
                if matches!(key, "rule_counts" | "generated_from") && value == "{" {
                    header_depth += 1;
                }
            }
            validate_header_line(line)?;
        }

        if !saw_root || !schema_seen || !saw_entries || !entries_closed || !root_closed {
            return Err("incomplete carry tag document".to_owned());
        }
        Ok(tags)
    }

    /// The embedded per-build table, exactly as shipped.
    pub const BUNDLED_JSON: &'static str = include_str!("../data/hero-carry-tags.b7024.json");

    /// Parse the embedded table. A test fails when it is malformed; the host degrades to no
    /// carry tags instead of stopping.
    pub fn try_bundled() -> Result<Self, String> {
        Self::from_json(Self::BUNDLED_JSON)
    }

    /// Load the bundled table, falling back to an empty table if it is invalid.
    pub fn bundled() -> Self {
        Self::try_bundled().unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn reviewed_count(&self) -> usize {
        self.entries.values().filter(|entry| entry.reviewed).count()
    }
}

impl RoleTags for StaticCarryTags {
    fn has_role(&self, hero_id: &str, role: Role) -> bool {
        match role {
            Role::Carry => self
                .entries
                .get(hero_id)
                .is_some_and(|entry| entry.carry && entry.reviewed),
        }
    }
}

fn split_key_value(line: &str) -> Result<(&str, &str), String> {
    split_key_value_optional(line).ok_or_else(|| "invalid key/value line".to_owned())
}

pub(crate) fn split_key_value_optional(line: &str) -> Option<(&str, &str)> {
    let (raw_key, value) = line.split_once(": ")?;
    let key = raw_key.strip_prefix('"')?.strip_suffix('"')?;
    Some((key, value))
}

pub(crate) fn split_trailing_comma(value: &str) -> (bool, &str) {
    match value.strip_suffix(',') {
        Some(raw_value) => (true, raw_value),
        None => (false, value),
    }
}

pub(crate) fn parse_json_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err("invalid boolean".to_owned()),
    }
}

pub(crate) fn parse_json_string(value: &str) -> Result<String, String> {
    let mut chars = value.chars().peekable();
    if chars.next() != Some('"') {
        return Err("invalid string".to_owned());
    }
    let mut result = String::new();
    loop {
        match chars.next() {
            Some('"') => {
                if chars.next().is_none() {
                    return Ok(result);
                }
                return Err("trailing data after string".to_owned());
            }
            Some('\\') => match chars.next() {
                Some('"') => result.push('"'),
                Some('\\') => result.push('\\'),
                Some('/') => result.push('/'),
                Some('b') => result.push('\u{0008}'),
                Some('f') => result.push('\u{000c}'),
                Some('n') => result.push('\n'),
                Some('r') => result.push('\r'),
                Some('t') => result.push('\t'),
                Some('u') => {
                    let first = read_hex_quad(&mut chars)?;
                    let scalar = if (0xd800..=0xdbff).contains(&first) {
                        if chars.next() != Some('\\') || chars.next() != Some('u') {
                            return Err("invalid unicode surrogate".to_owned());
                        }
                        let second = read_hex_quad(&mut chars)?;
                        if !(0xdc00..=0xdfff).contains(&second) {
                            return Err("invalid unicode surrogate".to_owned());
                        }
                        0x10000 + (((first as u32 - 0xd800) << 10) | (second as u32 - 0xdc00))
                    } else if (0xdc00..=0xdfff).contains(&first) {
                        return Err("invalid unicode surrogate".to_owned());
                    } else {
                        first as u32
                    };
                    result.push(
                        char::from_u32(scalar)
                            .ok_or_else(|| "invalid unicode code point".to_owned())?,
                    );
                }
                _ => return Err("invalid string escape".to_owned()),
            },
            Some(ch) if ch.is_control() => return Err("control character in string".to_owned()),
            Some(ch) => result.push(ch),
            None => return Err("unterminated string".to_owned()),
        }
    }
}

fn read_hex_quad(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<u16, String> {
    let mut value = 0_u16;
    for _ in 0..4 {
        let digit = chars
            .next()
            .and_then(|ch| ch.to_digit(16))
            .ok_or_else(|| "invalid unicode escape".to_owned())?;
        value = (value << 4) | digit as u16;
    }
    Ok(value)
}

fn parse_header_string(value: &str) -> Result<(), String> {
    let (_, raw_value) = split_trailing_comma(value);
    let _ = parse_json_string(raw_value)?;
    Ok(())
}

fn parse_header_integer(value: &str) -> Result<(), String> {
    let (_, raw_value) = split_trailing_comma(value);
    if raw_value.parse::<u64>().is_err() {
        return Err("invalid header integer".to_owned());
    }
    Ok(())
}

fn validate_header_line(line: &str) -> Result<(), String> {
    if matches!(line, "{" | "}" | "}," | "[" | "]" | "],") {
        return Ok(());
    }
    if matches!(
        line,
        "\"rule_counts\": {"
            | "\"generated_from\": {"
            | "\"files\": ["
            | "\"files\": [],"
            | "\"files\": []"
    ) {
        return Ok(());
    }

    let (key, value) = split_key_value(line)?;
    match key {
        "schema" => parse_header_string(value),
        "rule" | "cooldown_table" | "hero_scripts" | "file" | "sha256" | "note" => {
            parse_header_string(value)
        }
        "build" | "min_level" | "level_3" | "level_ge_2" | "any_level" => {
            parse_header_integer(value)
        }
        _ => Err("unrecognised header line".to_owned()),
    }
}
