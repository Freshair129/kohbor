//! Post-filter for answer text from the local model: removes raw context field names (snake_case
//! identifiers such as `hp_percent` or `cooldown_remaining_s`) that the model sometimes copies into
//! its answer, so they are never shown or read out by TTS.
//!
//! Deterministic and pure. Rules (each has a test):
//! - a token is an ASCII run of `[a-z0-9_]` that starts with a lowercase letter, has at least one
//!   `_` and no empty segment; a run with an uppercase letter (`Blink_Dagger`) is not a token;
//! - a token used as an attribution (`ตามค่า hp_percent 33`, `based on hp_percent`), or followed by
//!   a number, or not a known key, is dropped with its lead-in (`ตามค่า`, `ค่า`, `based on`, a
//!   joining `and`/`และ`/`,` ...), one pair of quotes or backticks around it, and the number that
//!   directly follows it (`hp_percent 33`, `hp_percent: 33%`);
//! - a known key used as a plain name in the sentence (`Your hp_percent is 49`, `ขาดค่า gold,
//!   hp_percent`) is replaced by its spoken name (`health`, `เลือด`) so the sentence keeps its
//!   meaning; the table is `SPOKEN`;
//! - leftover double spaces, empty brackets and trailing separators are cleaned up;
//! - text with no token is returned untouched;
//!
//! Answer text is never logged here. Working copies made by the filter are overwritten before
//! they are dropped; the answer object itself (redacted Debug, zeroed on drop) is the crate's.

use kohbor_voice::answer::{AnswerReply, AnswerState, AnswerText};

/// Overwrite a string's bytes with zeros in a way the optimizer may not elide, then drop it.
fn wipe(s: String) {
    let mut bytes = s.into_bytes();
    for b in bytes.iter_mut() {
        // SAFETY: `b` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

fn is_run_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// True for a snake_case context key such as `hp_percent`.
fn is_key(run: &str) -> bool {
    let mut chars = run.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    if !run
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return false;
    }
    let mut segments = 0;
    for seg in run.split('_') {
        if seg.is_empty() {
            return false;
        }
        segments += 1;
    }
    segments >= 2
}

/// Lead-ins and joiners removed when they sit right before a removed token. Longest first.
/// `true` = English (ASCII, case-insensitive, needs a word boundary before it).
const LEAD_INS: &[(&str, bool)] = &[
    ("based on the value of", true),
    ("based on the value", true),
    ("based on your", true),
    ("based on the", true),
    ("according to the", true),
    ("the value of", true),
    ("based on", true),
    ("according to", true),
    ("value of", true),
    ("as per", true),
    ("อ้างอิงจากค่า", false),
    ("อ้างอิงจาก", false),
    ("อิงจากค่า", false),
    ("อิงจาก", false),
    ("ตามค่า", false),
    ("จากค่า", false),
    ("per", true),
    ("and", true),
    ("or", true),
    ("&", false),
    (",", false),
    ("และ", false),
    ("หรือ", false),
    ("ค่า", false),
    ("ตาม", false),
    ("จาก", false),
];

/// Known context keys and their spoken names (Thai, English).
const SPOKEN: &[(&str, &str, &str)] = &[
    ("hp_percent", "เลือด", "health"),
    ("mana_percent", "มานา", "mana"),
    ("cooldown_remaining_s", "คูลดาวน์", "cooldown"),
    ("game_time_s", "เวลาในเกม", "game time"),
    ("enemy_items", "ไอเทมของศัตรู", "enemy items"),
    ("win_chance", "โอกาสชนะ", "win chance"),
];

/// Lead-ins that say where a value came from: a key after one of them is always dropped.
const ATTRIBUTIONS: &[&str] = &[
    "based on",
    "according to",
    "as per",
    "อ้างอิงจาก",
    "อิงจาก",
    "ตามค่า",
    "จากค่า",
    "ตาม",
    "จาก",
];

/// Joiners that may sit between two keys of one dropped clause.
const JOINERS: &[&str] = &["and", "or", "&", ",", "และ", "หรือ", "per"];

fn ends_with_word(lower: &str, w: &str) -> bool {
    lower.ends_with(w)
        && !(w.is_ascii()
            && lower[..lower.len() - w.len()]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// True when `out` ends with an attribution lead-in (possibly followed by `the`/`your`/`value of`).
fn after_attribution(out: &str) -> bool {
    let mut lower = out.trim_end().to_ascii_lowercase();
    for w in ["the value of", "the value", "value of", "the", "your"] {
        if ends_with_word(&lower, w) {
            let n = lower.len() - w.len();
            lower.truncate(n);
            lower.truncate(lower.trim_end().len());
            break;
        }
    }
    ATTRIBUTIONS.iter().any(|a| ends_with_word(&lower, a))
}

/// True when `tail` (the text after a dropped key) holds only joiners.
fn only_joiners(tail: &str) -> bool {
    let mut t = tail.trim().to_ascii_lowercase();
    while !t.is_empty() {
        let Some(j) = JOINERS.iter().find(|j| ends_with_word(&t, j)) else {
            return false;
        };
        let n = t.len() - j.len();
        t.truncate(n);
        t.truncate(t.trim_end().len());
    }
    true
}

/// Cut dangling lead-ins off the end of `out` (which has no trailing whitespace).
fn cut_lead_ins(out: &mut String) {
    'again: loop {
        let lower = out.to_ascii_lowercase();
        for (lead, english) in LEAD_INS {
            if !lower.ends_with(lead) {
                continue;
            }
            let start = lower.len() - lead.len();
            if *english
                && lower[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                continue;
            }
            out.truncate(start);
            let kept = out.trim_end().len();
            out.truncate(kept);
            wipe(lower);
            continue 'again;
        }
        wipe(lower);
        return;
    }
}

/// Byte length of a number (`33`, `12.5`, `33%`) at the start of `s` after `[ \t:=]*`, plus the
/// separator, or 0 when there is none. A number glued to letters (`5s`) does not count.
fn number_len(s: &str) -> usize {
    let sep = s
        .find(|c: char| !matches!(c, ' ' | '\t' | ':' | '='))
        .unwrap_or(s.len());
    let rest = &s[sep..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return 0;
    }
    let mut end = digits;
    let b = rest.as_bytes();
    if b.get(end) == Some(&b'.') && b.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end += 1;
        end += rest[end..].bytes().take_while(u8::is_ascii_digit).count();
    }
    if b.get(end) == Some(&b'%') {
        end += 1;
    } else if rest[end..].chars().next().is_some_and(is_run_char) {
        return 0;
    }
    sep + end
}

/// Remove context keys from `text`. `None` when there is none (the text stays as it is);
/// `Some(cleaned)` otherwise (possibly empty).
pub(crate) fn strip_context_keys(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut found = false;
    let mut dropped_at: Option<usize> = None;
    let thai = text.chars().any(|c| ('ก'..='๛').contains(&c));
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap_or(' ');
        if !is_run_char(c) {
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let run_len = text[i..]
            .find(|ch: char| !is_run_char(ch))
            .unwrap_or(text.len() - i);
        let run = &text[i..i + run_len];
        let mut next = i + run_len;
        if !is_key(run) {
            out.push_str(run);
            i = next;
            continue;
        }
        found = true;
        let ws_start = out.trim_end().len();
        let ws = out[ws_start..].to_string();
        out.truncate(ws_start);
        // One pair of quotes or backticks right around the key.
        for q in ['`', '"', '\''] {
            if out.ends_with(q) && text[next..].starts_with(q) {
                out.pop();
                next += q.len_utf8();
                break;
            }
        }
        let num = number_len(&text[next..]);
        let continues_drop = dropped_at.is_some_and(|d| only_joiners(&out[d.min(out.len())..]));
        let spoken = SPOKEN.iter().find(|(k, _, _)| *k == run);
        let alone = out.trim().is_empty() && text[next..].trim().is_empty();
        let as_name = num == 0 && !continues_drop && !alone && !after_attribution(&out);
        match spoken {
            Some((_, th, en)) if as_name => {
                out.push_str(&ws);
                out.push_str(if thai { th } else { en });
            }
            _ => {
                cut_lead_ins(&mut out);
                dropped_at = Some(out.len());
                next += num;
            }
        }
        i = next;
    }
    if !found {
        wipe(out);
        return None;
    }
    Some(tidy(out))
}

/// Remove empty brackets, double spaces, spaces before punctuation and dangling separators.
fn tidy(mut s: String) -> String {
    loop {
        let before = s.len();
        for pair in ["()", "[]", "（）", "( )", "[ ]"] {
            if s.contains(pair) {
                let t = s.replace(pair, "");
                wipe(std::mem::replace(&mut s, t));
            }
        }
        if s.len() == before {
            break;
        }
    }
    let mut t = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.chars() {
        let space = c == ' ' || c == '\t';
        if space && prev_space {
            continue;
        }
        if matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | ')') && t.ends_with(' ') {
            t.pop();
        }
        t.push(c);
        prev_space = space;
    }
    wipe(s);
    let sep = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-' | '–');
    let cleaned = t.trim_matches(sep).to_string();
    wipe(t);
    cleaned
}

/// A cleaned clause that holds no letter or digit is empty.
fn is_blank(s: &str) -> bool {
    !s.chars().any(char::is_alphanumeric)
}

/// Filter a provider reply. A state passes through. An answer with no key is returned as it is;
/// otherwise a new answer holds the cleaned clauses (the old one is zeroed on drop). When nothing
/// is left the reply is `Unavailable`, the state the code already uses for an empty answer.
pub(crate) fn filter_reply(reply: AnswerReply) -> AnswerReply {
    let AnswerReply::Answer(text) = reply else {
        return reply;
    };
    let filtered: Vec<Option<String>> = text
        .clauses()
        .iter()
        .map(|c| strip_context_keys(c))
        .collect();
    if filtered.iter().all(Option::is_none) {
        return AnswerReply::Answer(text);
    }
    let mut clauses = Vec::new();
    for (orig, f) in text.clauses().iter().zip(filtered) {
        match f {
            None => clauses.push(orig.clone()),
            Some(c) if is_blank(&c) => wipe(c),
            Some(c) => clauses.push(c),
        }
    }
    let language = text.language().to_string();
    drop(text);
    if clauses.is_empty() {
        return AnswerReply::State(AnswerState::Unavailable);
    }
    AnswerReply::Answer(AnswerText::new(language, clauses))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> String {
        strip_context_keys(s).unwrap_or_else(|| s.to_string())
    }

    #[test]
    fn the_observed_sentence_loses_the_whole_clause() {
        assert_eq!(
            f("มีเงิน 133 gold และเลือด 33% ควรเล่นอย่างระมัดระวังหรือรักษาเลือดตามค่า hp_percent 33"),
            "มีเงิน 133 gold และเลือด 33% ควรเล่นอย่างระมัดระวังหรือรักษาเลือด"
        );
    }

    #[test]
    fn thai_leads_in_and_the_repeated_number_go_with_the_key() {
        assert_eq!(f("ควรรักษาเลือด จากค่า hp_percent 33 นะ"), "ควรรักษาเลือด นะ");
        assert_eq!(f("เลือดต่ำ ค่า mana_percent: 20%"), "เลือดต่ำ");
        assert_eq!(f("สกิลพร้อมใช้ cooldown_remaining_s 0"), "สกิลพร้อมใช้");
    }

    #[test]
    fn english_leads_in_and_numbers_go_with_the_key() {
        assert_eq!(f("Play it safe, based on hp_percent 33."), "Play it safe.");
        assert_eq!(
            f("Heal up based on the value of hp_percent = 33 now"),
            "Heal up now"
        );
        assert_eq!(f("Wait (cooldown_remaining_s: 12) please"), "Wait please");
        assert_eq!(f("Use `hp_percent` wisely"), "Use health wisely");
        assert_eq!(f("Use `foo_bar` wisely"), "Use wisely");
    }

    #[test]
    fn several_keys_are_all_removed_with_their_joiners() {
        assert_eq!(
            f("Play safe based on hp_percent and mana_percent."),
            "Play safe."
        );
        assert_eq!(
            f("ควรพักก่อน ตามค่า hp_percent 33 และ mana_percent 20 ครับ"),
            "ควรพักก่อน ครับ"
        );
        assert_eq!(
            f("Farm, hp_percent 33, mana_percent 20, then buy items"),
            "Farm, then buy items"
        );
    }

    #[test]
    fn ordinary_text_is_untouched() {
        for s in [
            "คุณมี 133 gold และเลเวล 7",
            "Buy Blink Dagger now, you have 1450 gold",
            "Buy Blink_Dagger or Black_King_Bar",
            "ซื้อ Blink Dagger  ได้เลย",
            "Your hp is 33 and mana 20 percent",
            "snake_Case HP_PERCENT _lead trail_ a__b 3d_model 133_000",
            "",
        ] {
            assert_eq!(strip_context_keys(s), None, "{s}");
        }
    }

    #[test]
    fn a_number_that_is_part_of_the_sentence_stays() {
        assert_eq!(
            f("foo_bar is low, buy 3 items with 1450 gold"),
            "is low, buy 3 items with 1450 gold"
        );
        assert_eq!(f("ใช้ foo_bar 5s แล้ว"), "ใช้ 5s แล้ว");
        assert_eq!(
            f("เหลือ hp_percent เท่านั้น 20 วินาที"),
            "เหลือ เลือด เท่านั้น 20 วินาที"
        );
    }

    #[test]
    fn a_blank_result_is_blank() {
        assert_eq!(f("hp_percent 33"), "");
        assert_eq!(f("ตามค่า hp_percent 33"), "");
        assert!(is_blank(&f("(foo_bar), baz_qux.")));
        assert_eq!(f("hp_percent"), "");
    }

    #[test]
    fn a_known_key_used_as_a_plain_name_is_spoken_not_dropped() {
        assert_eq!(
            f("You have 225 gold. Your hp_percent is 49, so do not play safe."),
            "You have 225 gold. Your health is 49, so do not play safe."
        );
        assert_eq!(
            f("ขาดค่า gold, hp_percent และ mana_percent"),
            "ขาดค่า gold, เลือด และ มานา"
        );
        assert_eq!(f("CONTEXT ไม่มีค่า win_chance."), "CONTEXT ไม่มีค่า โอกาสชนะ.");
        assert_eq!(
            f("I am missing your gold, level, items, hp_percent, and mana_percent."),
            "I am missing your gold, level, items, health, and mana."
        );
        // an unknown key is dropped even without a number
        assert_eq!(
            f("No, your ultimate tidehunter_ravage is on cooldown for 59 seconds."),
            "No, your ultimate is on cooldown for 59 seconds."
        );
    }

    use kohbor_voice::answer::AnswerText;

    fn answer_of(c: &[&str]) -> AnswerReply {
        AnswerReply::Answer(AnswerText::new(
            "th".to_string(),
            c.iter().map(|s| s.to_string()).collect(),
        ))
    }

    fn clauses_of(r: &AnswerReply) -> Vec<String> {
        match r {
            AnswerReply::Answer(a) => a.clauses().to_vec(),
            AnswerReply::State(_) => panic!("state"),
        }
    }

    #[test]
    fn a_reply_with_a_key_is_rewritten_and_one_without_is_kept() {
        let r = filter_reply(answer_of(&["ควรพัก ตามค่า hp_percent 33", "เลือด 33%"]));
        assert_eq!(clauses_of(&r), vec!["ควรพัก", "เลือด 33%"]);
        let r = filter_reply(answer_of(&["Buy Blink Dagger"]));
        assert_eq!(clauses_of(&r), vec!["Buy Blink Dagger"]);
        if let AnswerReply::Answer(a) = &r {
            assert_eq!(a.language(), "th");
        }
    }

    #[test]
    fn an_answer_that_is_empty_after_filtering_is_unavailable_not_raw() {
        let r = filter_reply(answer_of(&["ตามค่า hp_percent 33"]));
        assert!(matches!(r, AnswerReply::State(AnswerState::Unavailable)));
        let r = filter_reply(answer_of(&["foo_bar", "baz_qux 20"]));
        assert!(matches!(r, AnswerReply::State(AnswerState::Unavailable)));
        // one blank clause is dropped, the other stays
        let r = filter_reply(answer_of(&["foo_bar", "ควรพัก"]));
        assert_eq!(clauses_of(&r), vec!["ควรพัก"]);
    }

    #[test]
    fn states_pass_through() {
        let r = filter_reply(AnswerReply::State(AnswerState::Timeout));
        assert!(matches!(r, AnswerReply::State(AnswerState::Timeout)));
    }

    #[test]
    fn debug_of_a_filtered_answer_stays_redacted() {
        let r = filter_reply(answer_of(&["secret words hp_percent 33"]));
        let d = format!("{r:?}");
        assert!(d.contains("<redacted>"), "{d}");
        assert!(!d.contains("secret") && !d.contains("hp_percent"), "{d}");
    }
}
