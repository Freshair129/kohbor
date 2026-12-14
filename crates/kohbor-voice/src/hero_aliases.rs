//! Bundled, per-build hero alias table and its strict loader.
//!
//! What the table is: the spoken names a player may use for a hero in a timer command, one list
//! per hero id. Every alias is one of three kinds (`source`): `spoken_en` (the repository's own
//! display names), `hand` (a short hand-kept list of nicknames) or `team` (Thai spellings and
//! nicknames the team wrote itself). No alias is copied from the game's localization files, and
//! the loader refuses any other `source`.
//!
//! The aliases are unreviewed (`reviewed` is `false` on every entry) and team-written. The owner
//! chose on 2026-12-15 to use them as they are, so this loader has no reviewed gate and the
//! `reviewed` flag is read but never changes what an alias does. Whether the table is right is a
//! question for evidence from real speech, not for this loader.
//!
//! The text of every alias goes through [`normalize`], the same function the intent module
//! applies to what the player said, so an exact match is a match of normalized text.
//!
//! Each hero also carries a `display_name`: the text a spoken reply uses for it. It is kept apart
//! from the aliases on purpose. An alias is normalized (lower-case, no spaces) so that matching is
//! forgiving, but a normalized name such as `stormspirit` is read badly by a text-to-speech voice.
//! The display name is written as the team spelled it (Thai) or as the repository's own English
//! name with its spaces, and is never normalized or matched; changing it changes no match.
//!
//! A collision (one normalized alias on two heroes) is kept on every matching hero. The intent
//! module then sees more than one candidate and asks the player which hero was meant; the loader
//! never picks one.
//!
//! The JSON is embedded with `include_str!`; nothing is read from disk at run time. The parser
//! is a strict line reader (no external crates, as for [`crate::carry_tags`]): it rejects a wrong
//! schema, a missing or malformed build, unknown keys, duplicate keys, an unknown source, hero
//! ids that are not sorted or repeat, a missing, empty, padded or control-character display name,
//! an alias that normalizes to nothing, broken commas and any text after the document.

use crate::carry_tags::{
    parse_json_bool, parse_json_string, split_key_value_optional, split_trailing_comma,
};
use crate::intent::{normalize, AliasTable, HeroId};
use std::collections::BTreeSet;

const SCHEMA: &str = "kohbor.voice-hero-aliases/2";
const HERO_PREFIX: &str = "npc_dota_hero_";
const GENERATED_FROM_KEYS: &[&str] = &["cooldown_table", "hero_name_ts", "hand_list", "team_list"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AliasSource {
    SpokenEn,
    Hand,
    Team,
}

#[derive(Clone, Debug)]
struct Alias {
    /// Already normalized.
    text: String,
}

#[derive(Clone, Debug)]
struct HeroEntry {
    hero_id: String,
    /// How a spoken reply names the hero. Read as written, never normalized and never matched.
    display_name: String,
    aliases: Vec<Alias>,
}

/// The loaded alias table. Cheap to clone (about 130 heroes).
#[derive(Clone, Debug, Default)]
pub struct StaticHeroAliases {
    build: u64,
    entries: Vec<HeroEntry>,
    /// `(normalized alias, hero id)` in file order, one pair per distinct alias and hero.
    pairs: Vec<(String, HeroId)>,
}

struct Cursor<'a> {
    lines: Vec<&'a str>,
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            lines: source
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect(),
            position: 0,
        }
    }

    fn next(&mut self, what: &str) -> Result<&'a str, String> {
        let line = self
            .lines
            .get(self.position)
            .copied()
            .ok_or_else(|| format!("document ends inside {what}"))?;
        self.position += 1;
        Ok(line)
    }

    fn at_end(&self) -> bool {
        self.position >= self.lines.len()
    }
}

impl StaticHeroAliases {
    /// The embedded per-build table, exactly as shipped.
    pub const BUNDLED_JSON: &'static str = include_str!("../data/hero-aliases.b7024.json");

    /// Parse the embedded table. A test fails when it is malformed; the host degrades to no
    /// aliases instead of stopping.
    pub fn try_bundled() -> Result<Self, String> {
        Self::from_json(Self::BUNDLED_JSON)
    }

    /// The embedded table, or an empty table if it is invalid.
    pub fn bundled() -> Self {
        Self::try_bundled().unwrap_or_default()
    }

    /// Parse the one-key-per-line JSON representation without external crates.
    pub fn from_json(source: &str) -> Result<Self, String> {
        let mut cursor = Cursor::new(source);
        if cursor.next("the document")? != "{" {
            return Err("document must start with an object".to_owned());
        }

        let mut schema_seen = false;
        let mut build: Option<u64> = None;
        let mut generated_seen = false;
        let mut previous_comma: Option<bool> = None;

        let entries = loop {
            let line = cursor.next("the header")?;
            if line == "}" {
                // The root closed before the entries section was read.
                return Err("incomplete hero alias document".to_owned());
            }
            if previous_comma == Some(false) {
                return Err("header fields are missing a comma".to_owned());
            }
            if line == "\"entries\": [" {
                break parse_entries(&mut cursor)?;
            }
            if line == "\"entries\": []" {
                break Vec::new();
            }
            let (key, value) = split_key_value_optional(line)
                .ok_or_else(|| "invalid key/value line".to_owned())?;
            match key {
                "schema" => {
                    if schema_seen {
                        return Err("duplicate schema key".to_owned());
                    }
                    let (comma, raw) = split_trailing_comma(value);
                    if parse_json_string(raw)? != SCHEMA {
                        return Err("wrong schema".to_owned());
                    }
                    schema_seen = true;
                    previous_comma = Some(comma);
                }
                "build" => {
                    if build.is_some() {
                        return Err("duplicate build key".to_owned());
                    }
                    let (comma, raw) = split_trailing_comma(value);
                    build = Some(
                        raw.parse::<u64>()
                            .map_err(|_| "build is not an unsigned integer".to_owned())?,
                    );
                    previous_comma = Some(comma);
                }
                "generated_from" => {
                    if generated_seen {
                        return Err("duplicate generated_from key".to_owned());
                    }
                    if value != "{" {
                        return Err("generated_from must be an object".to_owned());
                    }
                    previous_comma = Some(parse_generated_from(&mut cursor)?);
                    generated_seen = true;
                }
                _ => return Err("unrecognised header key".to_owned()),
            }
        };

        if !schema_seen {
            return Err("missing schema".to_owned());
        }
        let build = build.ok_or_else(|| "missing build".to_owned())?;
        if cursor.next("the document end")? != "}" {
            return Err("document is not closed after entries".to_owned());
        }
        if !cursor.at_end() {
            return Err("content after document".to_owned());
        }

        let mut seen = BTreeSet::new();
        let mut pairs = Vec::new();
        for entry in &entries {
            for alias in &entry.aliases {
                if seen.insert((alias.text.clone(), entry.hero_id.clone())) {
                    pairs.push((alias.text.clone(), entry.hero_id.clone()));
                }
            }
        }
        Ok(Self {
            build,
            entries,
            pairs,
        })
    }

    /// The game build the table was made for.
    pub fn build(&self) -> u64 {
        self.build
    }

    /// Number of heroes listed (including those with no alias).
    pub fn hero_count(&self) -> usize {
        self.entries.len()
    }

    /// The listed hero ids in sorted order.
    pub fn hero_ids(&self) -> Vec<HeroId> {
        self.entries
            .iter()
            .map(|entry| entry.hero_id.clone())
            .collect()
    }

    /// Number of distinct `(alias, hero)` pairs.
    pub fn alias_count(&self) -> usize {
        self.pairs.len()
    }

    /// Number of heroes that have at least one alias written in Thai script.
    pub fn heroes_with_thai_alias(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.aliases.iter().any(|alias| is_thai(&alias.text)))
            .count()
    }

    /// How a spoken reply names a hero: the entry's `display_name`, as written. The generator
    /// chooses it (the team's first Thai spelling, else the English display name with its
    /// spaces, else the id for a hero that is not playable), so a voice reads words instead of
    /// the joined, lower-case matching alias. For an id the table does not hold, the id without
    /// its `npc_dota_hero_` prefix with underscores read as spaces; an id with no prefix is
    /// returned unchanged. The name is only spoken: matching uses the normalized aliases alone.
    /// The table is unreviewed and team-written (see the module note).
    pub fn display_name(&self, hero_id: &str) -> String {
        if let Ok(index) = self
            .entries
            .binary_search_by(|entry| entry.hero_id.as_str().cmp(hero_id))
        {
            return self.entries[index].display_name.clone();
        }
        match hero_id.strip_prefix(HERO_PREFIX) {
            Some(rest) if !rest.is_empty() => rest.replace('_', " "),
            _ => hero_id.to_owned(),
        }
    }
}

impl AliasTable for StaticHeroAliases {
    fn aliases(&self) -> Vec<(String, HeroId)> {
        self.pairs.clone()
    }
}

fn is_thai(text: &str) -> bool {
    text.chars()
        .any(|ch| ('\u{0E00}'..='\u{0E7F}').contains(&ch))
}

/// Reads the `generated_from` object (its opening line is already consumed) and returns whether
/// the closing line carries a comma.
fn parse_generated_from(cursor: &mut Cursor<'_>) -> Result<bool, String> {
    let mut seen = BTreeSet::new();
    let mut previous_comma: Option<bool> = None;
    loop {
        let line = cursor.next("generated_from")?;
        if line == "}" || line == "}," {
            if previous_comma == Some(true) {
                return Err("trailing comma in generated_from".to_owned());
            }
            return Ok(line == "},");
        }
        if previous_comma == Some(false) {
            return Err("generated_from fields are missing a comma".to_owned());
        }
        let (key, value) =
            split_key_value_optional(line).ok_or_else(|| "invalid key/value line".to_owned())?;
        if !GENERATED_FROM_KEYS.contains(&key) {
            return Err("unrecognised generated_from key".to_owned());
        }
        if !seen.insert(key) {
            return Err("duplicate generated_from key".to_owned());
        }
        let (comma, raw) = split_trailing_comma(value);
        parse_json_string(raw)?;
        previous_comma = Some(comma);
    }
}

/// Reads the entries (the `"entries": [` line is already consumed) up to the closing `]`.
fn parse_entries(cursor: &mut Cursor<'_>) -> Result<Vec<HeroEntry>, String> {
    let mut entries: Vec<HeroEntry> = Vec::new();
    let mut previous_comma: Option<bool> = None;
    loop {
        let line = cursor.next("the entries")?;
        match line {
            "]" => {
                if previous_comma == Some(true) {
                    return Err("trailing comma in entries".to_owned());
                }
                return Ok(entries);
            }
            "{" => {
                if previous_comma == Some(false) {
                    return Err("missing comma between entries".to_owned());
                }
                let (entry, comma) = parse_entry(cursor)?;
                if let Some(previous) = entries.last() {
                    if previous.hero_id == entry.hero_id {
                        return Err("duplicate hero id".to_owned());
                    }
                    if previous.hero_id > entry.hero_id {
                        return Err("hero ids are not strictly sorted".to_owned());
                    }
                }
                entries.push(entry);
                previous_comma = Some(comma);
            }
            _ => return Err("unrecognised line in entries".to_owned()),
        }
    }
}

/// Reads one entry (its `{` is already consumed); returns it and whether its closing line has a
/// comma.
fn parse_entry(cursor: &mut Cursor<'_>) -> Result<(HeroEntry, bool), String> {
    let mut hero_id: Option<String> = None;
    let mut display_name: Option<String> = None;
    let mut aliases: Option<Vec<Alias>> = None;
    let mut previous_comma: Option<bool> = None;
    loop {
        let line = cursor.next("an entry")?;
        if line == "}" || line == "}," {
            if previous_comma != Some(false) {
                return Err("invalid entry ending".to_owned());
            }
            let hero_id = hero_id.ok_or_else(|| "entry is missing hero_id".to_owned())?;
            let display_name =
                display_name.ok_or_else(|| "entry is missing display_name".to_owned())?;
            let aliases = aliases.ok_or_else(|| "entry is missing aliases".to_owned())?;
            return Ok((
                HeroEntry {
                    hero_id,
                    display_name,
                    aliases,
                },
                line == "},",
            ));
        }
        if previous_comma == Some(false) {
            return Err("entry fields are missing a comma".to_owned());
        }
        let (key, value) =
            split_key_value_optional(line).ok_or_else(|| "invalid key/value line".to_owned())?;
        let (comma, raw) = split_trailing_comma(value);
        match key {
            "hero_id" => {
                if hero_id.is_some() {
                    return Err("duplicate hero_id key".to_owned());
                }
                let id = parse_json_string(raw)?;
                if !id.starts_with(HERO_PREFIX) || id.len() == HERO_PREFIX.len() {
                    return Err("invalid hero id".to_owned());
                }
                hero_id = Some(id);
                previous_comma = Some(comma);
            }
            "display_name" => {
                if display_name.is_some() {
                    return Err("duplicate display_name key".to_owned());
                }
                let name = parse_json_string(raw)?;
                if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
                    return Err("invalid display_name".to_owned());
                }
                display_name = Some(name);
                previous_comma = Some(comma);
            }
            "aliases" => {
                if aliases.is_some() {
                    return Err("duplicate aliases key".to_owned());
                }
                match raw {
                    "[]" => {
                        aliases = Some(Vec::new());
                        previous_comma = Some(comma);
                    }
                    "[" if !comma => {
                        let (list, closing_comma) = parse_alias_list(cursor)?;
                        aliases = Some(list);
                        previous_comma = Some(closing_comma);
                    }
                    _ => return Err("aliases must be an array".to_owned()),
                }
            }
            _ => return Err("unrecognised entry key".to_owned()),
        }
    }
}

/// Reads an alias array (its `[` is already consumed); returns the aliases and whether the
/// closing line has a comma.
fn parse_alias_list(cursor: &mut Cursor<'_>) -> Result<(Vec<Alias>, bool), String> {
    let mut list = Vec::new();
    let mut previous_comma: Option<bool> = None;
    loop {
        let line = cursor.next("an alias list")?;
        match line {
            "]" | "]," => {
                if previous_comma == Some(true) {
                    return Err("trailing comma in aliases".to_owned());
                }
                return Ok((list, line == "],"));
            }
            "{" => {
                if previous_comma == Some(false) {
                    return Err("missing comma between aliases".to_owned());
                }
                let (alias, comma) = parse_alias(cursor)?;
                list.push(alias);
                previous_comma = Some(comma);
            }
            _ => return Err("unrecognised line in aliases".to_owned()),
        }
    }
}

/// Reads one alias object (its `{` is already consumed).
fn parse_alias(cursor: &mut Cursor<'_>) -> Result<(Alias, bool), String> {
    let mut text: Option<String> = None;
    let mut source: Option<AliasSource> = None;
    let mut reviewed: Option<bool> = None;
    let mut previous_comma: Option<bool> = None;
    loop {
        let line = cursor.next("an alias")?;
        if line == "}" || line == "}," {
            if previous_comma != Some(false) {
                return Err("invalid alias ending".to_owned());
            }
            let text = text.ok_or_else(|| "alias is missing text".to_owned())?;
            // The source is checked (only the three allowed kinds load) but kept nowhere.
            source.ok_or_else(|| "alias is missing source".to_owned())?;
            // `reviewed` is required but never gates the alias (see the module note).
            reviewed.ok_or_else(|| "alias is missing reviewed".to_owned())?;
            return Ok((Alias { text }, line == "},"));
        }
        if previous_comma == Some(false) {
            return Err("alias fields are missing a comma".to_owned());
        }
        let (key, value) =
            split_key_value_optional(line).ok_or_else(|| "invalid key/value line".to_owned())?;
        let (comma, raw) = split_trailing_comma(value);
        match key {
            "text" => {
                if text.is_some() {
                    return Err("duplicate text key".to_owned());
                }
                let normalized = normalize(&parse_json_string(raw)?);
                if normalized.is_empty() {
                    return Err("alias text is empty after normalisation".to_owned());
                }
                text = Some(normalized);
            }
            "source" => {
                if source.is_some() {
                    return Err("duplicate source key".to_owned());
                }
                source = Some(match parse_json_string(raw)?.as_str() {
                    "spoken_en" => AliasSource::SpokenEn,
                    "hand" => AliasSource::Hand,
                    "team" => AliasSource::Team,
                    _ => return Err("unknown alias source".to_owned()),
                });
            }
            "reviewed" => {
                if reviewed.is_some() {
                    return Err("duplicate reviewed key".to_owned());
                }
                reviewed = Some(parse_json_bool(raw)?);
            }
            _ => return Err("unrecognised alias key".to_owned()),
        }
        previous_comma = Some(comma);
    }
}
