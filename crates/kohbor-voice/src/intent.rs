use std::collections::BTreeSet;

pub type HeroId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportSource {
    UserReported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerItem {
    Bkb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Carry,
}

/// How the hero in a timer command was named; kept so the host can read it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetVia {
    Name,
    RoleCarry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    StartEnemyItemTimer {
        item: TimerItem,
        hero_id: HeroId,
        via: TargetVia,
        source: ReportSource,
    },
    StartEnemyUltTimer {
        hero_id: HeroId,
        via: TargetVia,
        source: ReportSource,
    },
    AskItemAdvice,
    AskSituation,
    AskManaForCombo,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskBackReason {
    AmbiguousHero,
    AmbiguousCarry,
    NoCarryKnown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingCommand {
    ItemTimer(TimerItem),
    UltTimer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeroNameOutcome {
    Enemy(HeroId),
    NotAnEnemy(HeroId),
    Ambiguous(Vec<HeroId>),
    NotAHeroName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Intent(Intent),
    /// Grammar matched but the slot cannot be resolved without guessing. `candidates` are hero
    /// ids (sorted and deduplicated); empty for `NoCarryKnown`.
    AskBack {
        reason: AskBackReason,
        candidates: Vec<HeroId>,
        command: PendingCommand,
    },
    /// The named hero resolved to exactly one id, but that id is not in `known_enemies`.
    NotAnEnemy {
        hero_id: HeroId,
    },
    NotUnderstood,
}

/// Injected. Each entry is `(alias, hero_id)`; the alias must already be normalized.
pub trait AliasTable {
    fn aliases(&self) -> Vec<(String, HeroId)>;
}

/// Injected static, reviewed role tags (a reference fact, not an observation).
pub trait RoleTags {
    fn has_role(&self, hero_id: &str, role: Role) -> bool;
}

pub struct IntentContext<'a> {
    pub aliases: &'a dyn AliasTable,
    pub role_tags: &'a dyn RoleTags,
    /// Hero ids currently known on the enemy team (unknown slots are simply absent).
    pub known_enemies: &'a [HeroId],
}

pub const HERO_MAX_EDIT: usize = 1;
pub const HERO_FUZZY_MIN_CHARS: usize = 5;

// Inputs beyond this size are rejected before phrase or alias matching.
const MAX_NORMALISED_CHARS: usize = 200;

const POLITE_PARTICLES: &[&str] = &["ครับ", "ค่ะ", "คะ"];
const ITEM_ADVICE_PHRASES: &[&str] =
    &["ออกอะไรดี", "ตอนนี้ออกอะไรดี", "ควรออกอะไรดี", "ตอนนี้ควรออกอะไรดี"];
const SITUATION_PHRASES: &[&str] = &["วิเคราะห์สถานการณ์", "ช่วยวิเคราะห์สถานการณ์"];
const MANA_PHRASES: &[&str] = &["มานาพอคอมโบไหม", "มานาพอคอมโบมั้ย"];
const CANCEL_PHRASES: &[&str] = &["ไม่ใช่", "ยกเลิก"];
const SIDE_MARKERS: &[&str] = &["ฝั่งนู้น", "ฝั่งนั้น", "ฝั่งโน้น"];
const ROLE_CARRY_WORDS: &[&str] = &["carry", "แครี่", "แคร์รี่", "แครี"];
const ITEM_WORDS: &[&str] = &["bkb", "บีเคบี", "แบล็คคิงบาร์", "แบล็กคิงบาร์", "blackkingbar"];
const ULT_WORDS: &[&str] = &["อัลติ", "อัลติเมท", "ult", "ultimate"];

pub fn normalize(text: &str) -> String {
    let mut filtered = Vec::new();
    for ch in text.chars() {
        let code = ch as u32;
        let mapped = if (0x0E50..=0x0E59).contains(&code) {
            char::from(b'0' + (code - 0x0E50) as u8)
        } else {
            ch
        };

        if mapped.is_ascii_alphanumeric() {
            filtered.push(mapped.to_ascii_lowercase());
        } else if is_kept_thai(mapped) {
            filtered.push(mapped);
        }
    }

    let mut folded = Vec::with_capacity(filtered.len());
    let mut input = filtered.into_iter().peekable();
    while let Some(ch) = input.next() {
        if ch == '\u{0E4D}' && input.peek() == Some(&'\u{0E32}') {
            input.next();
            folded.push('\u{0E33}');
        } else {
            folded.push(ch);
        }
    }

    // std has no NFC support and this crate may not take a dependency. This implements
    // canonical ordering for the Thai subset only. The Unicode ccc values are 9 (U+0E3A),
    // 103 (U+0E38/U+0E39), and 107 (U+0E48..=U+0E4B), checked with unicodedata on
    // 2026-12-14. Every other Thai mark has ccc 0 and is never moved. A tone placed before
    // an above-vowel remains in its input order.
    let mut ordered = Vec::with_capacity(folded.len());
    let mut index = 0;
    while index < folded.len() {
        if !is_thai_combining_mark(folded[index]) {
            ordered.push(folded[index]);
            index += 1;
            continue;
        }

        let start = index;
        while index < folded.len() && is_thai_combining_mark(folded[index]) {
            index += 1;
        }
        for class in [9_u8, 103, 107] {
            ordered.extend(
                folded[start..index]
                    .iter()
                    .copied()
                    .filter(|mark| thai_combining_class(*mark) == class),
            );
        }
    }

    ordered.into_iter().collect()
}

pub fn parse_intent(transcript: &str, ctx: &IntentContext<'_>) -> Outcome {
    let normalized = normalize(transcript);
    if normalized.is_empty()
        || normalized.chars().take(MAX_NORMALISED_CHARS + 1).count() > MAX_NORMALISED_CHARS
    {
        return Outcome::NotUnderstood;
    }

    let normalized = strip_one_polite_particle(&normalized);
    if normalized.is_empty() {
        return Outcome::NotUnderstood;
    }

    if matches_text(&normalized, ITEM_ADVICE_PHRASES) {
        return Outcome::Intent(Intent::AskItemAdvice);
    }
    if matches_text(&normalized, SITUATION_PHRASES) {
        return Outcome::Intent(Intent::AskSituation);
    }
    if matches_text(&normalized, MANA_PHRASES) {
        return Outcome::Intent(Intent::AskManaForCombo);
    }
    if matches_text(&normalized, CANCEL_PHRASES) {
        return Outcome::Intent(Intent::Cancel);
    }

    parse_timer_command(&normalized, ctx).unwrap_or(Outcome::NotUnderstood)
}

fn is_kept_thai(ch: char) -> bool {
    let code = ch as u32;
    matches!(code, 0x0E01..=0x0E3A | 0x0E40..=0x0E4E) && code != 0x0E2F && code != 0x0E46
}

fn is_thai_combining_mark(ch: char) -> bool {
    thai_combining_class(ch) != 0
}

fn thai_combining_class(ch: char) -> u8 {
    match ch as u32 {
        0x0E3A => 9,
        0x0E38..=0x0E39 => 103,
        0x0E48..=0x0E4B => 107,
        _ => 0,
    }
}

fn strip_one_polite_particle(text: &str) -> String {
    for particle in POLITE_PARTICLES {
        let particle = normalize(particle);
        if let Some(prefix) = text.strip_suffix(particle.as_str()) {
            if !prefix.is_empty() {
                return prefix.to_owned();
            }
        }
    }
    text.to_owned()
}

fn matches_text(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        let phrase = normalize(phrase);
        text == phrase.as_str()
    })
}

fn matches_chars(text: &[char], phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        let phrase = normalize(phrase).chars().collect::<Vec<_>>();
        text == phrase.as_slice()
    })
}

fn strip_prefix_normalized<'a>(text: &'a [char], prefix: &str) -> Option<&'a [char]> {
    let prefix = normalize(prefix).chars().collect::<Vec<_>>();
    text.strip_prefix(prefix.as_slice())
}

fn strip_suffix_normalized<'a>(text: &'a [char], suffix: &str) -> Option<&'a [char]> {
    let suffix = normalize(suffix).chars().collect::<Vec<_>>();
    text.strip_suffix(suffix.as_slice())
}

#[derive(Clone, Copy)]
enum TimerKind {
    Item,
    Ultimate,
}

fn find_first_side(chars: &[char]) -> Option<(usize, usize)> {
    let mut first_match = None;
    for marker in SIDE_MARKERS {
        let marker = normalize(marker).chars().collect::<Vec<_>>();
        for (start, window) in chars.windows(marker.len()).enumerate().skip(1) {
            if window == marker.as_slice() {
                match first_match {
                    None => first_match = Some((start, marker.len())),
                    Some((best_start, _)) if start < best_start => {
                        first_match = Some((start, marker.len()))
                    }
                    Some(_) => {}
                }
                break;
            }
        }
    }
    first_match
}

fn parse_timer_kind(rest: &[char]) -> Option<TimerKind> {
    let rest = strip_prefix_normalized(rest, "ใช้").unwrap_or(rest);
    let word = strip_suffix_normalized(rest, "แล้ว")?;

    if matches_chars(word, ITEM_WORDS) {
        Some(TimerKind::Item)
    } else if matches_chars(word, ULT_WORDS) {
        Some(TimerKind::Ultimate)
    } else {
        None
    }
}

fn parse_timer_command(normalized: &str, ctx: &IntentContext<'_>) -> Option<Outcome> {
    let chars = normalized.chars().collect::<Vec<_>>();
    let (side_start, side_length) = find_first_side(&chars)?;
    let side_end = side_start + side_length;
    let who = &chars[..side_start];
    let kind = parse_timer_kind(&chars[side_end..])?;

    if matches_chars(who, ROLE_CARRY_WORDS) {
        Some(resolve_carry(kind, ctx))
    } else {
        let name = who.iter().collect::<String>();
        Some(resolve_named_hero(&name, kind, ctx))
    }
}

fn timer_intent(hero_id: HeroId, kind: TimerKind, via: TargetVia) -> Outcome {
    let source = ReportSource::UserReported;
    match kind {
        TimerKind::Item => Outcome::Intent(Intent::StartEnemyItemTimer {
            item: TimerItem::Bkb,
            hero_id,
            via,
            source,
        }),
        TimerKind::Ultimate => Outcome::Intent(Intent::StartEnemyUltTimer {
            hero_id,
            via,
            source,
        }),
    }
}

fn resolve_carry(kind: TimerKind, ctx: &IntentContext<'_>) -> Outcome {
    let known_ids = ctx.known_enemies.iter().cloned().collect::<BTreeSet<_>>();
    let candidates = known_ids
        .into_iter()
        .filter(|hero_id| ctx.role_tags.has_role(hero_id, Role::Carry))
        .collect::<Vec<_>>();

    match candidates.as_slice() {
        [] => Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates,
            command: pending_command(kind),
        },
        [hero_id] => timer_intent(hero_id.clone(), kind, TargetVia::RoleCarry),
        _ => Outcome::AskBack {
            reason: AskBackReason::AmbiguousCarry,
            candidates,
            command: pending_command(kind),
        },
    }
}

fn resolve_named_hero(name: &str, kind: TimerKind, ctx: &IntentContext<'_>) -> Outcome {
    match resolve_matched_hero(name, ctx) {
        HeroNameOutcome::Enemy(hero_id) => timer_intent(hero_id, kind, TargetVia::Name),
        HeroNameOutcome::NotAnEnemy(hero_id) => Outcome::NotAnEnemy { hero_id },
        HeroNameOutcome::Ambiguous(candidates) => Outcome::AskBack {
            reason: AskBackReason::AmbiguousHero,
            candidates,
            command: pending_command(kind),
        },
        HeroNameOutcome::NotAHeroName => Outcome::NotUnderstood,
    }
}

fn resolve_matched_hero(name: &str, ctx: &IntentContext<'_>) -> HeroNameOutcome {
    let Some(ids) = match_named_ids(name, ctx) else {
        return HeroNameOutcome::NotAHeroName;
    };
    resolve_named_ids(ids, ctx)
}

fn match_named_ids(name: &str, ctx: &IntentContext<'_>) -> Option<BTreeSet<HeroId>> {
    let aliases = ctx.aliases.aliases();
    let exact_ids = aliases
        .iter()
        .filter(|(alias, _)| alias.as_str() == name)
        .map(|(_, hero_id)| hero_id.clone())
        .collect::<BTreeSet<_>>();
    if !exact_ids.is_empty() {
        return Some(exact_ids);
    }

    if name.chars().count() < HERO_FUZZY_MIN_CHARS {
        return None;
    }

    let mut best_distance = None;
    let mut fuzzy_ids = BTreeSet::new();
    for (alias, hero_id) in aliases {
        let Some(distance) = edit_distance_at_most_one(name, &alias) else {
            continue;
        };
        match best_distance {
            None => {
                best_distance = Some(distance);
                fuzzy_ids.insert(hero_id);
            }
            Some(best) if distance < best => {
                best_distance = Some(distance);
                fuzzy_ids.clear();
                fuzzy_ids.insert(hero_id);
            }
            Some(best) if distance == best => {
                fuzzy_ids.insert(hero_id);
            }
            Some(_) => {}
        }
    }

    (!fuzzy_ids.is_empty()).then_some(fuzzy_ids)
}

fn edit_distance_at_most_one(left: &str, right: &str) -> Option<usize> {
    let left_len = left.chars().count();
    let right_len = right.chars().count();
    if left_len.abs_diff(right_len) > HERO_MAX_EDIT {
        return None;
    }

    let left = left.chars().collect::<Vec<_>>();
    let right = right.chars().collect::<Vec<_>>();
    let (mut left_index, mut right_index, mut distance) = (0, 0, 0);

    while left_index < left.len() && right_index < right.len() {
        if left[left_index] == right[right_index] {
            left_index += 1;
            right_index += 1;
            continue;
        }

        distance += 1;
        if distance > HERO_MAX_EDIT {
            return None;
        }
        if left.len() > right.len() {
            left_index += 1;
        } else if right.len() > left.len() {
            right_index += 1;
        } else {
            left_index += 1;
            right_index += 1;
        }
    }

    if left_index < left.len() || right_index < right.len() {
        distance += 1;
    }
    if distance <= HERO_MAX_EDIT {
        Some(distance)
    } else {
        None
    }
}

fn resolve_named_ids(ids: BTreeSet<HeroId>, ctx: &IntentContext<'_>) -> HeroNameOutcome {
    if ids.len() > 1 {
        return HeroNameOutcome::Ambiguous(ids.into_iter().collect());
    }

    match ids.into_iter().next() {
        Some(hero_id) if ctx.known_enemies.iter().any(|known| known == &hero_id) => {
            HeroNameOutcome::Enemy(hero_id)
        }
        Some(hero_id) => HeroNameOutcome::NotAnEnemy(hero_id),
        None => HeroNameOutcome::NotAHeroName,
    }
}

fn pending_command(kind: TimerKind) -> PendingCommand {
    match kind {
        TimerKind::Item => PendingCommand::ItemTimer(TimerItem::Bkb),
        TimerKind::Ultimate => PendingCommand::UltTimer,
    }
}

pub fn resolve_hero_name(transcript: &str, ctx: &IntentContext<'_>) -> HeroNameOutcome {
    let mut normalized = normalize(transcript);
    if normalized.is_empty()
        || normalized.chars().take(MAX_NORMALISED_CHARS + 1).count() > MAX_NORMALISED_CHARS
    {
        return HeroNameOutcome::NotAHeroName;
    }

    for marker in SIDE_MARKERS {
        let marker = normalize(marker);
        if let Some(without_marker) = normalized.strip_prefix(&marker) {
            normalized = without_marker.to_owned();
            break;
        }
    }
    for marker in SIDE_MARKERS {
        let marker = normalize(marker);
        if let Some(without_marker) = normalized.strip_suffix(&marker) {
            normalized = without_marker.to_owned();
            break;
        }
    }

    if normalized.is_empty() || matches_text(&normalized, ROLE_CARRY_WORDS) {
        return HeroNameOutcome::NotAHeroName;
    }

    resolve_matched_hero(&normalized, ctx)
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let left_chars = a.chars().collect::<Vec<_>>();
    let right_chars = b.chars().collect::<Vec<_>>();
    let mut previous = (0..=right_chars.len()).collect::<Vec<usize>>();
    let mut current = vec![0; right_chars.len() + 1];

    for (left_index, left_char) in left_chars.iter().enumerate() {
        current[0] = left_index + 1;
        for (right_index, right_char) in right_chars.iter().enumerate() {
            let substitution_cost = if left_char == right_char { 0 } else { 1 };
            current[right_index + 1] = (previous[right_index + 1] + 1)
                .min(current[right_index] + 1)
                .min(previous[right_index] + substitution_cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }

    previous[right_chars.len()]
}
