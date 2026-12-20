use kohbor_voice::intent::{
    edit_distance, normalize, parse_intent, resolve_hero_name, AliasTable, AskBackReason, HeroId,
    HeroNameOutcome, Intent, IntentContext, Outcome, PendingCommand, ReportSource, Role, RoleTags,
    TargetVia, TimerItem,
};

const STORM: &str = "npc_dota_hero_storm_spirit";
const PHANTOM: &str = "npc_dota_hero_phantom_assassin";
const JUGGERNAUT: &str = "npc_dota_hero_juggernaut";
const SNIPER: &str = "npc_dota_hero_sniper";
const FAKE_A: &str = "npc_dota_hero_fake_a";
const FAKE_B: &str = "npc_dota_hero_fake_b";
const FAKE_CARRY: &str = "npc_dota_hero_fake_carry";

#[derive(Clone, Debug, PartialEq, Eq)]
struct FakeAliases {
    entries: Vec<(String, HeroId)>,
}

impl FakeAliases {
    fn standard(reverse: bool) -> Self {
        let mut entries = [
            ("stormspirit", STORM),
            ("สตอร์มสปิริต", STORM),
            ("phantomassassin", PHANTOM),
            ("แฟนทอมแอสซาซิน", PHANTOM),
            ("juggernaut", JUGGERNAUT),
            ("จักเกอร์นอต", JUGGERNAUT),
            ("twinblade", FAKE_A),
            ("twinblade", FAKE_B),
            ("pa", PHANTOM),
            ("fakecarry", FAKE_CARRY),
        ]
        .into_iter()
        .map(|(alias, hero_id)| (normalize(alias), hero_id.to_owned()))
        .collect::<Vec<_>>();
        if reverse {
            entries.reverse();
        }
        Self { entries }
    }
}

impl AliasTable for FakeAliases {
    fn aliases(&self) -> Vec<(String, HeroId)> {
        self.entries.clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FakeRoleTags;

impl RoleTags for FakeRoleTags {
    fn has_role(&self, hero_id: &str, role: Role) -> bool {
        role == Role::Carry && (hero_id == PHANTOM || hero_id == JUGGERNAUT)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fixture {
    aliases: FakeAliases,
    role_tags: FakeRoleTags,
    known_enemies: Vec<HeroId>,
}

impl Fixture {
    fn new(known_enemies: &[&str]) -> Self {
        Self::with_alias_order(known_enemies, false)
    }

    fn with_alias_order(known_enemies: &[&str], reverse_aliases: bool) -> Self {
        Self {
            aliases: FakeAliases::standard(reverse_aliases),
            role_tags: FakeRoleTags,
            known_enemies: known_enemies
                .iter()
                .map(|hero_id| (*hero_id).to_owned())
                .collect(),
        }
    }

    fn with_aliases(known_enemies: &[&str], aliases: FakeAliases) -> Self {
        Self {
            aliases,
            role_tags: FakeRoleTags,
            known_enemies: known_enemies
                .iter()
                .map(|hero_id| (*hero_id).to_owned())
                .collect(),
        }
    }

    fn context(&self) -> IntentContext<'_> {
        IntentContext {
            aliases: &self.aliases,
            role_tags: &self.role_tags,
            known_enemies: &self.known_enemies,
        }
    }
}

fn parse(fixture: &Fixture, transcript: &str) -> Outcome {
    parse_intent(transcript, &fixture.context())
}

fn item_timer(hero_id: &str, via: TargetVia) -> Outcome {
    Outcome::Intent(Intent::StartEnemyItemTimer {
        item: TimerItem::Bkb,
        hero_id: hero_id.to_owned(),
        via,
        source: ReportSource::UserReported,
    })
}

fn ult_timer(hero_id: &str, via: TargetVia) -> Outcome {
    Outcome::Intent(Intent::StartEnemyUltTimer {
        hero_id: hero_id.to_owned(),
        via,
        source: ReportSource::UserReported,
    })
}

// ===== Canonical owner sentences =====

#[test]
fn all_ten_owner_sentences_produce_their_required_outcomes() {
    let cases: [(&str, &[&str], Outcome); 10] = [
        (
            "carry ฝั่งนู้น BKB แล้ว",
            &[STORM, PHANTOM, SNIPER],
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "Storm Spirit ฝั่งนู้น อัลติแล้ว",
            &[STORM],
            ult_timer(STORM, TargetVia::Name),
        ),
        ("ออกอะไรดี", &[], Outcome::Intent(Intent::AskItemAdvice)),
        (
            "วิเคราะห์สถานการณ์",
            &[],
            Outcome::Intent(Intent::AskSituation),
        ),
        (
            "มานาพอคอมโบไหม",
            &[],
            Outcome::Intent(Intent::AskManaForCombo),
        ),
        (
            "carry ฝั่งนู้นใช้ BKB แล้ว",
            &[STORM, PHANTOM, SNIPER],
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "Phantom Assassin ฝั่งนู้น อัลติแล้ว",
            &[PHANTOM],
            ult_timer(PHANTOM, TargetVia::Name),
        ),
        (
            "Juggernaut ฝั่งนู้น อัลติแล้ว",
            &[JUGGERNAUT],
            ult_timer(JUGGERNAUT, TargetVia::Name),
        ),
        (
            "ตอนนี้ควรออกอะไรดี",
            &[],
            Outcome::Intent(Intent::AskItemAdvice),
        ),
        (
            "มานาพอคอมโบไหม",
            &[],
            Outcome::Intent(Intent::AskManaForCombo),
        ),
    ];

    let mut mismatches = Vec::new();
    for (index, (sentence, known_enemies, expected)) in cases.into_iter().enumerate() {
        if parse(&Fixture::new(known_enemies), sentence) != expected {
            mismatches.push(index + 1);
        }
    }
    assert!(
        mismatches.is_empty(),
        "owner sentence cases with wrong outcomes: {mismatches:?}"
    );
}

// ===== Normalization and positive grammar variants =====

#[test]
fn normalize_keeps_ascii_letters_lowercases_and_maps_thai_digits() {
    assert_eq!(normalize("A Z ๑๒๓"), "az123");
    assert_eq!(normalize("๐๑๒๓๔๕๖๗๘๙"), "0123456789");
}

#[test]
fn normalize_drops_punctuation_format_characters_emoji_and_other_scripts() {
    assert_eq!(
        normalize(" A,!?\u{200B}B\u{200C}C\u{200D}D\u{FEFF}E 😀 Ж"),
        "abcde"
    );
}

#[test]
fn normalize_drops_thai_repetition_and_abbreviation_marks() {
    assert_eq!(normalize("abcฯๆ"), "abc");
}

#[test]
fn normalize_folds_decomposed_sara_am_to_composed_sara_am() {
    assert_eq!(normalize("นํา"), "นำ");
}

#[test]
fn normalize_orders_lower_vowel_before_tone_mark() {
    assert_eq!(normalize("กุ่"), "กุ่");
    assert_eq!(normalize("กฺุ่"), "กฺุ่");
}

#[test]
fn normalize_is_idempotent_for_mixed_and_decomposed_text() {
    for input in ["A๑นํา", "กุ่", "ฝั่งนู้น", "😀abc", ""] {
        let once = normalize(input);
        assert_eq!(normalize(&once), once);
    }
}

#[test]
fn spacing_punctuation_case_and_thai_alias_variants_match() {
    let fixture = Fixture::new(&[STORM, PHANTOM, SNIPER]);
    let cases = [
        (
            "  carry   ฝั่งนู้น BKB  แล้ว ",
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "carry ฝั่งนู้น BKB แล้ว!",
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "CARRY ฝั่งนู้น bkb แล้ว",
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        ("สตอร์มสปิริต ฝั่งนู้น อัลติแล้ว", ult_timer(STORM, TargetVia::Name)),
        (
            "แฟนทอมแอสซาซิน ฝั่งนู้น อัลติแล้ว",
            ult_timer(PHANTOM, TargetVia::Name),
        ),
    ];

    let mut mismatches = Vec::new();
    for (index, (text, expected)) in cases.into_iter().enumerate() {
        if parse(&fixture, text) != expected {
            mismatches.push(index);
        }
    }
    // Juggernaut must be a known enemy for the Thai alias to produce a timer (own fixture: with
    // him in the list the carry-word cases above would see two carries).
    let with_jug = Fixture::new(&[STORM, JUGGERNAUT]);
    if parse(&with_jug, "จักเกอร์นอต ฝั่งนู้น อัลติแล้ว") != ult_timer(JUGGERNAUT, TargetVia::Name)
    {
        mismatches.push(5);
    }
    assert!(
        mismatches.is_empty(),
        "positive alias cases failed: {mismatches:?}"
    );
}

#[test]
fn side_item_and_ult_synonyms_match_the_closed_grammar() {
    let carry_context = Fixture::new(&[PHANTOM]);
    let hero_context = Fixture::new(&[STORM]);
    let side_and_item_cases = [
        "carry ฝั่งนั้น บีเคบี แล้ว",
        "carry ฝั่งโน้น แบล็คคิงบาร์ แล้ว",
        "carry ฝั่งนู้น แบล็กคิงบาร์ แล้ว",
        "carry ฝั่งนั้น blackkingbar แล้ว",
    ];
    let mut mismatches = Vec::new();
    for (index, text) in side_and_item_cases.into_iter().enumerate() {
        if parse(&carry_context, text) != item_timer(PHANTOM, TargetVia::RoleCarry) {
            mismatches.push(index);
        }
    }

    let ult_cases = [
        "Storm Spirit ฝั่งนู้น อัลติแล้ว",
        "Storm Spirit ฝั่งนั้น อัลติเมทแล้ว",
        "Storm Spirit ฝั่งโน้น ult แล้ว",
        "Storm Spirit ฝั่งนู้น ultimate แล้ว",
    ];
    for (index, text) in ult_cases.into_iter().enumerate() {
        if parse(&hero_context, text) != ult_timer(STORM, TargetVia::Name) {
            mismatches.push(index + side_and_item_cases.len());
        }
    }
    assert!(
        mismatches.is_empty(),
        "synonym cases failed: {mismatches:?}"
    );
}

#[test]
fn optional_use_word_polite_particles_and_mixed_scripts_are_accepted() {
    let fixture = Fixture::new(&[STORM, PHANTOM, SNIPER]);
    let cases = [
        (
            "carry ฝั่งนู้น ใช้ BKB แล้วครับ",
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "carry ฝั่งนั้น BKB แล้วค่ะ",
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "carry ฝั่งโน้น BKB แล้วคะ",
            item_timer(PHANTOM, TargetVia::RoleCarry),
        ),
        (
            "StOrM SpIrIt ฝั่งนั้น ใช้ Ultimate แล้วค่ะ",
            ult_timer(STORM, TargetVia::Name),
        ),
        ("ออกอะไรดีครับ", Outcome::Intent(Intent::AskItemAdvice)),
    ];
    let mut mismatches = Vec::new();
    for (index, (text, expected)) in cases.into_iter().enumerate() {
        if parse(&fixture, text) != expected {
            mismatches.push(index);
        }
    }
    assert!(
        mismatches.is_empty(),
        "positive phrase cases failed: {mismatches:?}"
    );
}

#[test]
fn fixed_question_phrases_map_to_their_typed_intents() {
    let fixture = Fixture::new(&[]);
    let cases = [
        ("ออกอะไรดี", Outcome::Intent(Intent::AskItemAdvice)),
        ("ตอนนี้ออกอะไรดี", Outcome::Intent(Intent::AskItemAdvice)),
        ("ควรออกอะไรดี", Outcome::Intent(Intent::AskItemAdvice)),
        ("ตอนนี้ควรออกอะไรดี", Outcome::Intent(Intent::AskItemAdvice)),
        ("วิเคราะห์สถานการณ์", Outcome::Intent(Intent::AskSituation)),
        ("ช่วยวิเคราะห์สถานการณ์", Outcome::Intent(Intent::AskSituation)),
        ("มานาพอคอมโบไหม", Outcome::Intent(Intent::AskManaForCombo)),
        ("มานาพอคอมโบมั้ย", Outcome::Intent(Intent::AskManaForCombo)),
    ];
    let mut mismatches = Vec::new();
    for (index, (text, expected)) in cases.into_iter().enumerate() {
        if parse(&fixture, text) != expected {
            mismatches.push(index);
        }
    }
    assert!(
        mismatches.is_empty(),
        "fixed question cases failed: {mismatches:?}"
    );
}

#[test]
fn cancel_phrases_are_recognized_without_extra_words() {
    let fixture = Fixture::new(&[]);
    for text in ["ไม่ใช่", "ยกเลิก", "ไม่ใช่ครับ"] {
        assert_eq!(parse(&fixture, text), Outcome::Intent(Intent::Cancel));
    }
}

// ===== Fuzzy hero-name resolution =====

#[test]
fn one_edit_in_a_long_hero_name_resolves_to_the_enemy() {
    let fixture = Fixture::new(&[STORM]);
    assert_eq!(
        parse(&fixture, "Stormspirt ฝั่งนู้น อัลติแล้ว"),
        ult_timer(STORM, TargetVia::Name)
    );
}

#[test]
fn two_edits_do_not_resolve_a_hero_name() {
    let fixture = Fixture::new(&[STORM]);
    assert_eq!(
        parse(&fixture, "Starmspxrit ฝั่งนู้น อัลติแล้ว"),
        Outcome::NotUnderstood
    );
}

#[test]
fn fuzzy_matching_is_disabled_for_aliases_shorter_than_five_characters() {
    let fixture = Fixture::new(&[PHANTOM]);
    assert_eq!(parse(&fixture, "pb ฝั่งนู้น อัลติแล้ว"), Outcome::NotUnderstood);
}

#[test]
fn equal_best_fuzzy_hero_matches_ask_back_with_sorted_ids() {
    let fixture = Fixture::new(&[FAKE_A, FAKE_B]);
    assert_eq!(
        parse(&fixture, "twinblada ฝั่งนู้น อัลติแล้ว"),
        Outcome::AskBack {
            reason: AskBackReason::AmbiguousHero,
            candidates: vec![FAKE_A.to_owned(), FAKE_B.to_owned()],
            command: PendingCommand::UltTimer,
        }
    );
}

#[test]
fn exact_alias_match_precedes_nearby_fuzzy_aliases() {
    let mut aliases = FakeAliases::standard(false);
    aliases
        .entries
        .push((normalize("stormspiritx"), FAKE_B.to_owned()));
    let fixture = Fixture::with_aliases(&[STORM, FAKE_B], aliases);
    assert_eq!(
        parse(&fixture, "Storm Spirit ฝั่งนู้น อัลติแล้ว"),
        ult_timer(STORM, TargetVia::Name)
    );
}

#[test]
fn fuzzy_resolution_keeps_only_ids_at_the_smallest_distance() {
    let mut aliases = FakeAliases::standard(false);
    aliases
        .entries
        .push((normalize("starmspxrt"), FAKE_B.to_owned()));
    let fixture = Fixture::with_aliases(&[STORM, FAKE_B], aliases);
    assert_eq!(
        parse(&fixture, "Stormspirt ฝั่งนู้น อัลติแล้ว"),
        ult_timer(STORM, TargetVia::Name)
    );
}

#[test]
fn fuzzy_matching_never_changes_fixed_phrases_or_item_and_ult_words() {
    let fixture = Fixture::new(&[STORM, PHANTOM]);
    for text in [
        "ออกอะไรดีม",
        "มานาพอคอมโบไหมม",
        "carry ฝั่งนู้น BKP แล้ว",
        "carrry ฝั่งนู้น BKB แล้ว",
        "Storm Spirit ฝั่งนู้น อัลตีแล้ว",
        "Storm Spirit ฝั่งนู๊น อัลติแล้ว",
    ] {
        assert_eq!(parse(&fixture, text), Outcome::NotUnderstood);
    }
}

// ===== Carry and hero-slot resolution =====

#[test]
fn carry_resolves_only_when_exactly_one_known_enemy_has_the_static_tag() {
    let fixture = Fixture::new(&[STORM, PHANTOM, SNIPER]);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        item_timer(PHANTOM, TargetVia::RoleCarry)
    );
}

#[test]
fn role_words_do_not_resolve_through_an_alias_with_the_same_text() {
    let mut aliases = FakeAliases::standard(false);
    aliases
        .entries
        .push((normalize("carry"), FAKE_A.to_owned()));
    let fixture = Fixture::with_aliases(&[PHANTOM, FAKE_A], aliases);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        item_timer(PHANTOM, TargetVia::RoleCarry)
    );
}

#[test]
fn multiple_known_carries_ask_back_with_sorted_deduplicated_candidates() {
    let fixture = Fixture::new(&[PHANTOM, JUGGERNAUT, PHANTOM]);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        Outcome::AskBack {
            reason: AskBackReason::AmbiguousCarry,
            candidates: vec![JUGGERNAUT.to_owned(), PHANTOM.to_owned()],
            command: PendingCommand::ItemTimer(TimerItem::Bkb),
        }
    );
}

#[test]
fn no_known_carry_returns_an_empty_no_carry_ask_back() {
    let fixture = Fixture::new(&[STORM, SNIPER]);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates: Vec::new(),
            command: PendingCommand::ItemTimer(TimerItem::Bkb),
        }
    );
}

#[test]
fn empty_enemy_list_returns_no_carry_known() {
    let fixture = Fixture::new(&[]);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates: Vec::new(),
            command: PendingCommand::ItemTimer(TimerItem::Bkb),
        }
    );
}

#[test]
fn carry_tagged_heroes_absent_from_known_enemies_are_ignored() {
    let fixture = Fixture::new(&[STORM]);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates: Vec::new(),
            command: PendingCommand::ItemTimer(TimerItem::Bkb),
        }
    );
}

#[test]
fn duplicate_known_enemy_ids_count_as_one_carry() {
    let fixture = Fixture::new(&[PHANTOM, PHANTOM]);
    assert_eq!(
        parse(&fixture, "carry ฝั่งนู้น BKB แล้ว"),
        item_timer(PHANTOM, TargetVia::RoleCarry)
    );
}

#[test]
fn ask_back_retains_the_interrupted_timer_kind_for_all_timer_ambiguities() {
    for (text, roster, expected_reason, command, candidates) in [
        (
            "Twinblade ฝั่งนู้น BKB แล้ว",
            &[FAKE_A, FAKE_B][..],
            AskBackReason::AmbiguousHero,
            PendingCommand::ItemTimer(TimerItem::Bkb),
            vec![FAKE_A, FAKE_B],
        ),
        (
            "Twinblade ฝั่งนู้น อัลติแล้ว",
            &[FAKE_A, FAKE_B][..],
            AskBackReason::AmbiguousHero,
            PendingCommand::UltTimer,
            vec![FAKE_A, FAKE_B],
        ),
        (
            "carry ฝั่งนู้น BKB แล้ว",
            &[PHANTOM, JUGGERNAUT][..],
            AskBackReason::AmbiguousCarry,
            PendingCommand::ItemTimer(TimerItem::Bkb),
            vec![JUGGERNAUT, PHANTOM],
        ),
        (
            "carry ฝั่งนู้น อัลติแล้ว",
            &[PHANTOM, JUGGERNAUT][..],
            AskBackReason::AmbiguousCarry,
            PendingCommand::UltTimer,
            vec![JUGGERNAUT, PHANTOM],
        ),
        (
            "carry ฝั่งนู้น BKB แล้ว",
            &[STORM][..],
            AskBackReason::NoCarryKnown,
            PendingCommand::ItemTimer(TimerItem::Bkb),
            vec![],
        ),
        (
            "carry ฝั่งนู้น อัลติแล้ว",
            &[STORM][..],
            AskBackReason::NoCarryKnown,
            PendingCommand::UltTimer,
            vec![],
        ),
    ] {
        let fixture = Fixture::new(roster);
        assert_eq!(
            parse(&fixture, text),
            Outcome::AskBack {
                reason: expected_reason,
                candidates: candidates.into_iter().map(str::to_owned).collect(),
                command,
            },
            "{text}"
        );
    }
}

#[test]
fn resolve_hero_name_reuses_exact_fuzzy_enemy_and_side_marker_matching() {
    let fixture = Fixture::new(&[STORM]);
    for text in ["Storm Spirit", "Stormspirt", "Storm Spirit ฝั่งนู้น"] {
        assert_eq!(
            resolve_hero_name(text, &fixture.context()),
            HeroNameOutcome::Enemy(STORM.to_owned()),
            "{text}"
        );
    }
}

#[test]
fn resolve_hero_name_distinguishes_not_enemy_and_sorted_ambiguous_aliases() {
    let not_enemy = Fixture::new(&[]);
    assert_eq!(
        resolve_hero_name("PA", &not_enemy.context()),
        HeroNameOutcome::NotAnEnemy(PHANTOM.to_owned())
    );
    let ambiguous = Fixture::with_aliases(
        &[FAKE_B, FAKE_A],
        FakeAliases {
            entries: vec![
                (normalize("twinblade"), FAKE_B.to_owned()),
                (normalize("twinblade"), FAKE_A.to_owned()),
                (normalize("twinblade"), FAKE_A.to_owned()),
            ],
        },
    );
    assert_eq!(
        resolve_hero_name("Twinblade", &ambiguous.context()),
        HeroNameOutcome::Ambiguous(vec![FAKE_A.to_owned(), FAKE_B.to_owned()])
    );
}

#[test]
fn resolve_hero_name_rejects_role_command_empty_whitespace_and_unknown_text() {
    let fixture = Fixture::new(&[STORM]);
    for text in [
        "carry",
        "แครี่",
        "Storm Spirit ฝั่งนู้น BKB แล้ว",
        "",
        "   ",
        "unknownword",
    ] {
        assert_eq!(
            resolve_hero_name(text, &fixture.context()),
            HeroNameOutcome::NotAHeroName,
            "{text:?}"
        );
    }
}

#[test]
fn exact_name_match_resolves_before_enemy_membership_check() {
    let fixture = Fixture::new(&[PHANTOM]);
    assert_eq!(
        parse(&fixture, "Storm Spirit ฝั่งนู้น อัลติแล้ว"),
        Outcome::NotAnEnemy {
            hero_id: STORM.to_owned(),
        }
    );
}

#[test]
fn exact_alias_for_two_hero_ids_asks_back_with_sorted_candidates() {
    let fixture = Fixture::new(&[FAKE_A, FAKE_B]);
    assert_eq!(
        parse(&fixture, "twinblade ฝั่งนู้น อัลติแล้ว"),
        Outcome::AskBack {
            reason: AskBackReason::AmbiguousHero,
            candidates: vec![FAKE_A.to_owned(), FAKE_B.to_owned()],
            command: PendingCommand::UltTimer,
        }
    );
}

#[test]
fn duplicate_alias_entries_for_one_hero_do_not_create_ambiguity() {
    let mut aliases = FakeAliases::standard(false);
    aliases
        .entries
        .push((normalize("stormspirit"), STORM.to_owned()));
    let fixture = Fixture::with_aliases(&[STORM], aliases);
    assert_eq!(
        parse(&fixture, "Storm Spirit ฝั่งนู้น อัลติแล้ว"),
        ult_timer(STORM, TargetVia::Name)
    );
}

#[test]
fn unknown_hero_names_never_guess_an_intent() {
    let fixture = Fixture::new(&[PHANTOM]);
    assert_eq!(
        parse(&fixture, "unknownhero ฝั่งนู้น อัลติแล้ว"),
        Outcome::NotUnderstood
    );
}

#[test]
fn hero_aliases_containing_the_word_carry_are_not_role_words() {
    let fixture = Fixture::new(&[FAKE_CARRY]);
    assert_eq!(
        parse(&fixture, "fakecarry ฝั่งนู้น BKB แล้ว"),
        item_timer(FAKE_CARRY, TargetVia::Name)
    );
}

// ===== Closed-grammar rejection and bounded input =====

#[test]
fn empty_whitespace_punctuation_and_incomplete_phrases_are_not_understood() {
    let fixture = Fixture::new(&[STORM, PHANTOM]);
    for text in [
        "",
        "   ",
        "?!",
        "carry",
        "BKB",
        "อัลติ",
        "carry BKB แล้ว",
        "carry ฝั่งนู้น BKB",
        "ฝั่งนู้น BKB แล้ว",
        "BKB แล้ว carry ฝั่งนู้น",
        "carry ฝั่งนู้น ใช้ แล้ว",
        "carry ฝั่งนู้น blink แล้ว",
    ] {
        assert_eq!(parse(&fixture, text), Outcome::NotUnderstood);
    }
}

#[test]
fn extra_words_wrong_order_and_unknown_fixed_phrases_are_not_understood() {
    let fixture = Fixture::new(&[STORM, PHANTOM]);
    for text in [
        "ไม่ใช่ BKB",
        "ยกเลิกทั้งหมด",
        "ออกอะไรดีไหม",
        "ออกอะไร",
        "วิเคราะห์",
        "มานาพอไหม",
        "what should I buy",
        "Storm Spirit ฝั่งนู้น ultimate",
        "Storm Spirit ฝั่งนู้น ใช้ แล้ว",
        "Storm Spirit BKB แล้ว",
        "carry ฝั่งนี้ BKB แล้ว",
        "แล้ว BKB ฝั่งนู้น carry",
        "Storm Spirit ฝั่งนู้น อัลติแล้ว please",
        "cаrry ฝั่งนู้น BKB แล้ว",
        "Phantom Assassin ฝั่งนู้น อัลตีแล้ว",
    ] {
        assert_eq!(parse(&fixture, text), Outcome::NotUnderstood);
    }
}

#[test]
fn long_garbage_emoji_and_mixed_scripts_do_not_panic_or_guess() {
    let fixture = Fixture::new(&[]);
    let long_garbage = "x".repeat(100_000);
    for text in ["😀🧙🏽‍♀️", "你好Ж🙂", "cаrry", long_garbage.as_str()] {
        assert_eq!(parse(&fixture, text), Outcome::NotUnderstood);
    }
}

// ===== Determinism, purity and redaction =====

#[test]
fn repeated_parse_calls_are_deterministic_and_do_not_mutate_fakes() {
    let fixture = Fixture::new(&[JUGGERNAUT, PHANTOM, PHANTOM]);
    let before = fixture.clone();
    let context = fixture.context();
    let first = parse_intent("carry ฝั่งนู้น BKB แล้ว", &context);
    for _ in 0..100 {
        assert_eq!(parse_intent("carry ฝั่งนู้น BKB แล้ว", &context), first);
    }
    assert_eq!(
        fixture, before,
        "injected test fakes changed during parsing"
    );
}

#[test]
fn alias_vector_order_does_not_change_the_result() {
    let forward = Fixture::with_alias_order(&[STORM], false);
    let reverse = Fixture::with_alias_order(&[STORM], true);
    let sentence = "Storm Spirit ฝั่งนู้น อัลติแล้ว";
    assert_eq!(parse(&forward, sentence), parse(&reverse, sentence));
}

#[test]
fn known_enemy_order_does_not_change_candidate_order_or_outcome() {
    let first = Fixture::new(&[PHANTOM, JUGGERNAUT]);
    let reversed = Fixture::new(&[JUGGERNAUT, PHANTOM]);
    let sentence = "carry ฝั่งนู้น BKB แล้ว";
    assert_eq!(parse(&first, sentence), parse(&reversed, sentence));
}

#[test]
fn outcomes_contain_typed_intents_and_hero_ids_without_transcript_text() {
    let marker = "uniqueleakmarker";
    let marker_hero = "npc_dota_hero_fake_marker";
    let mut aliases = FakeAliases::standard(false);
    aliases
        .entries
        .push((normalize(marker), marker_hero.to_owned()));
    let fixture = Fixture::with_aliases(&[marker_hero], aliases);
    let outcome = parse(&fixture, "uniqueleakmarker ฝั่งนู้น ultimate แล้ว");
    let debug = format!("{outcome:?}");
    assert!(
        !debug.contains(marker),
        "debug output leaked transcript text"
    );
    match outcome {
        Outcome::Intent(Intent::StartEnemyUltTimer {
            hero_id,
            via: TargetVia::Name,
            source: ReportSource::UserReported,
        }) => assert_eq!(hero_id, marker_hero),
        _ => panic!("expected a named user-reported ultimate timer intent"),
    }
}

// ===== Character-based edit distance =====

#[test]
fn edit_distance_handles_empty_equal_and_basic_edits() {
    assert_eq!(edit_distance("", ""), 0);
    assert_eq!(edit_distance("same", "same"), 0);
    assert_eq!(edit_distance("cat", "cats"), 1);
    assert_eq!(edit_distance("cats", "cat"), 1);
    assert_eq!(edit_distance("cat", "cut"), 1);
}

#[test]
fn edit_distance_counts_thai_characters_instead_of_utf8_bytes() {
    assert_eq!(edit_distance("กข", "กค"), 1);
    assert_eq!(edit_distance("ก", "กข"), 1);
}

// ===== Structural guarantees =====

#[test]
fn voice_crate_manifest_has_no_dependencies_or_forbidden_crate_links() {
    let manifest = include_str!("../Cargo.toml");
    for forbidden in ["kohbor-vision", "kohbor-risk", "kohbor-gsi"] {
        assert!(!manifest.contains(forbidden));
    }

    let mut in_dependencies = false;
    let mut found_dependencies = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_dependencies {
                break;
            }
            in_dependencies = trimmed == "[dependencies]";
            found_dependencies |= in_dependencies;
            continue;
        }
        if in_dependencies && !trimmed.is_empty() && !trimmed.starts_with('#') {
            panic!("unexpected dependency entry in voice crate manifest");
        }
    }
    assert!(
        found_dependencies,
        "manifest must declare a dependencies table"
    );
}

#[test]
fn intent_module_source_has_no_io_clock_logging_or_forbidden_crate_access() {
    let source = include_str!("../src/intent.rs");
    for forbidden in [
        "std::fs",
        "std::net",
        "std::time",
        "Instant",
        "SystemTime",
        "println!",
        "eprintln!",
        "dbg!",
        "log::",
        "tracing",
        "kohbor_vision",
        "kohbor_risk",
        "kohbor_gsi",
        "enemy_timers",
        "unsafe",
    ] {
        assert!(
            !source.contains(forbidden),
            "intent module contains a forbidden token"
        );
    }
}

// ===== Thai mark-order regression tests (stage 1: tests only) =====

#[test]
fn normalize_preserves_correct_thai_mark_order() {
    // Visible forms: ขี้, เลี้ยง, ที่, กั้น, ก็, กุ่.
    let cases = [
        ("\u{0E02}\u{0E35}\u{0E49}", "\u{0E02}\u{0E35}\u{0E49}"),
        (
            "เ\u{0E25}\u{0E35}\u{0E49}\u{0E22}\u{0E07}",
            "เ\u{0E25}\u{0E35}\u{0E49}\u{0E22}\u{0E07}",
        ),
        ("\u{0E17}\u{0E35}\u{0E48}", "\u{0E17}\u{0E35}\u{0E48}"),
        (
            "\u{0E01}\u{0E31}\u{0E49}\u{0E19}",
            "\u{0E01}\u{0E31}\u{0E49}\u{0E19}",
        ),
        ("\u{0E01}\u{0E47}", "\u{0E01}\u{0E47}"),
        ("\u{0E01}\u{0E38}\u{0E48}", "\u{0E01}\u{0E38}\u{0E48}"),
    ];

    for (input, expected) in cases {
        let actual = normalize(input);
        assert_eq!(
            actual, expected,
            "correct Thai spelling changed: before={input:?}, after={actual:?}"
        );
    }
}

#[test]
fn normalize_leaves_tone_before_above_vowel_unchanged_and_does_not_repair() {
    // These sequences are deliberately left unchanged; we do not repair their order.
    let inputs = [
        "\u{0E02}\u{0E49}\u{0E35}",
        "\u{0E15}\u{0E49}\u{0E35}",
        "\u{0E01}\u{0E49}\u{0E31}\u{0E19}",
        "\u{0E19}\u{0E49}\u{0E4D}",
    ];

    for input in inputs {
        assert_eq!(normalize(input), input);
    }
}

#[test]
fn normalize_leaves_valid_tone_before_sara_am_untouched_and_keeps_the_fold() {
    // Visible forms: น้ํา (น้ำ), ก่ํา, นํา -> นำ.
    for input in ["\u{0E19}\u{0E49}\u{0E33}", "\u{0E01}\u{0E48}\u{0E33}"] {
        let actual = normalize(input);
        assert_eq!(
            actual, input,
            "valid tone before sara am changed: before={input:?}, after={actual:?}"
        );
    }
    assert_eq!(
        normalize("\u{0E19}\u{0E4D}\u{0E32}"),
        "\u{0E19}\u{0E33}",
        "decomposed sara am should still fold"
    );
}

#[test]
fn normalize_canonically_orders_nonzero_class_runs_without_crossing_starters() {
    // Visible forms: กุ่ -> กุ่, กุ่ -> กุ่, กฺุ่ -> กฺุ่,
    // กฺุ่ -> กฺุ่, ก์ุ -> ก์ุ, ก่์ิ -> ก่์ิ.
    let cases = [
        ("\u{0E01}\u{0E38}\u{0E48}", "\u{0E01}\u{0E38}\u{0E48}"),
        ("\u{0E01}\u{0E48}\u{0E38}", "\u{0E01}\u{0E38}\u{0E48}"),
        (
            "\u{0E01}\u{0E3A}\u{0E38}\u{0E48}",
            "\u{0E01}\u{0E3A}\u{0E38}\u{0E48}",
        ),
        (
            "\u{0E01}\u{0E48}\u{0E38}\u{0E3A}",
            "\u{0E01}\u{0E3A}\u{0E38}\u{0E48}",
        ),
        ("\u{0E01}\u{0E39}\u{0E49}", "\u{0E01}\u{0E39}\u{0E49}"),
        ("\u{0E01}\u{0E4C}\u{0E38}", "\u{0E01}\u{0E4C}\u{0E38}"),
        (
            "\u{0E01}\u{0E48}\u{0E4C}\u{0E34}",
            "\u{0E01}\u{0E48}\u{0E4C}\u{0E34}",
        ),
    ];

    for (input, expected) in cases {
        let actual = normalize(input);
        assert_eq!(
            actual, expected,
            "canonical ordering mismatch: before={input:?}, after={actual:?}"
        );
    }
}

#[test]
fn normalize_is_idempotent_for_thai_order_ascii_digits_and_unrepaired_input() {
    // Visible examples include ขี้/ข้ี, กั้น/ก้ัน, น้ำ, กุ่/กุ่, and mixed text.
    let inputs = [
        "\u{0E02}\u{0E35}\u{0E49}",
        "\u{0E02}\u{0E49}\u{0E35}",
        "เ\u{0E25}\u{0E35}\u{0E49}\u{0E22}\u{0E07}",
        "\u{0E17}\u{0E35}\u{0E48}",
        "\u{0E01}\u{0E31}\u{0E49}\u{0E19}",
        "\u{0E01}\u{0E49}\u{0E31}\u{0E19}",
        "\u{0E01}\u{0E47}",
        "\u{0E01}\u{0E38}\u{0E48}",
        "\u{0E01}\u{0E48}\u{0E38}",
        "\u{0E01}\u{0E3A}\u{0E38}\u{0E48}",
        "\u{0E01}\u{0E48}\u{0E38}\u{0E3A}",
        "\u{0E01}\u{0E4C}\u{0E38}",
        "\u{0E19}\u{0E49}\u{0E33}",
        "\u{0E19}\u{0E4D}\u{0E32}",
        "ASCII Z 123",
        "\u{0E02}\u{0E49}\u{0E35} ASCII ๑๒๓",
        "\u{0E1A}\u{0E32}\u{0E27}\u{0E15}\u{0E49}\u{0E35}",
        "",
    ];

    for input in inputs {
        let once = normalize(input);
        assert_eq!(
            normalize(&once),
            once,
            "normalization was not idempotent: input={input:?}, once={once:?}"
        );
    }
}

#[test]
fn normalize_preserves_real_spoken_phrases_and_removes_inserted_spacing() {
    // Visible phrases: มานาพอคอมโบไหม, วิเคราะห์สถานการณ์, ออกอะไรดี.
    let cases = [
        (
            "\u{0E21}\u{0E32}\u{0E19}\u{0E32}\u{0E1E}\u{0E2D}\u{0E04}\u{0E2D}\u{0E21}\u{0E42}\u{0E1A}\u{0E44}\u{0E2B}\u{0E21}",
            "\u{0E21}\u{0E32}\u{0E19}\u{0E32}\u{0E1E}\u{0E2D}\u{0E04}\u{0E2D}\u{0E21}\u{0E42}\u{0E1A}\u{0E44}\u{0E2B}\u{0E21}",
            "\u{0E21}\u{0E32}\u{0E19}\u{0E32} \u{0E1E}\u{0E2D}\u{0E04}\u{0E2D}\u{0E21}\u{0E42}\u{0E1A}\u{0E44}\u{0E2B}\u{0E21}?",
        ),
        (
            "\u{0E27}\u{0E34}\u{0E40}\u{0E04}\u{0E23}\u{0E32}\u{0E30}\u{0E2B}\u{0E4C}\u{0E2A}\u{0E16}\u{0E32}\u{0E19}\u{0E01}\u{0E32}\u{0E23}\u{0E13}\u{0E4C}",
            "\u{0E27}\u{0E34}\u{0E40}\u{0E04}\u{0E23}\u{0E32}\u{0E30}\u{0E2B}\u{0E4C}\u{0E2A}\u{0E16}\u{0E32}\u{0E19}\u{0E01}\u{0E32}\u{0E23}\u{0E13}\u{0E4C}",
            "\u{0E27}\u{0E34}\u{0E40}\u{0E04}\u{0E23}\u{0E32}\u{0E30}\u{0E2B}\u{0E4C} \u{0E2A}\u{0E16}\u{0E32}\u{0E19}\u{0E01}\u{0E32}\u{0E23}\u{0E13}\u{0E4C}?",
        ),
        (
            "\u{0E2D}\u{0E01}\u{0E2D}\u{0E30}\u{0E44}\u{0E23}\u{0E14}\u{0E35}",
            "\u{0E2D}\u{0E01}\u{0E2D}\u{0E30}\u{0E44}\u{0E23}\u{0E14}\u{0E35}",
            "\u{0E2D}\u{0E01} \u{0E2D}\u{0E30}\u{0E44}\u{0E23} \u{0E14}\u{0E35}?",
        ),
    ];

    for (expected, correct_input, spaced_input) in cases {
        let correct_actual = normalize(correct_input);
        assert_eq!(
            correct_actual, expected,
            "spoken phrase changed: before={correct_input:?}, after={correct_actual:?}"
        );
        let spaced_actual = normalize(spaced_input);
        assert_eq!(
            spaced_actual, expected,
            "spaced spoken phrase changed: before={spaced_input:?}, after={spaced_actual:?}"
        );
    }
}

#[test]
fn normalize_keeps_everyday_correct_spellings_as_fixed_points() {
    // Visible words: ใช้, นี้, ที่, ปี, สี่, เสี้ยน, กรุณา, ผู้ตี, ชั่วโมง.
    let words = [
        "ใ\u{0E0A}\u{0E49}",
        "\u{0E19}\u{0E35}\u{0E49}",
        "\u{0E17}\u{0E35}\u{0E48}",
        "\u{0E1B}\u{0E35}",
        "\u{0E2A}\u{0E35}\u{0E48}",
        "เ\u{0E2A}\u{0E35}\u{0E49}\u{0E22}\u{0E19}",
        "\u{0E01}\u{0E23}\u{0E38}\u{0E13}\u{0E32}",
        "\u{0E1C}\u{0E39}\u{0E49}\u{0E15}\u{0E35}",
        "\u{0E0A}\u{0E31}\u{0E48}\u{0E27}\u{0E42}\u{0E21}\u{0E07}",
    ];

    for word in words {
        let actual = normalize(word);
        assert_eq!(
            actual, word,
            "everyday correct spelling changed: before={word:?}, after={actual:?}"
        );
    }
}

#[test]
fn intent_matches_each_hero_alias_spelling_only_in_the_same_spelling() {
    // The two spellings do NOT meet: each stored spelling matches itself only.
    let misordered_alias = "\u{0E1A}\u{0E32}\u{0E27}\u{0E15}\u{0E49}\u{0E35}";
    let correct_alias = "\u{0E1A}\u{0E32}\u{0E27}\u{0E15}\u{0E35}\u{0E49}";
    let hero_id = "npc_dota_hero_fake_thai_alias";
    let expected = ult_timer(hero_id, TargetVia::Name);
    let correct_command = format!(
        "{correct_alias} \u{0E1D}\u{0E31}\u{0E48}\u{0E07}\u{0E19}\u{0E39}\u{0E49}\u{0E19} \u{0E2D}\u{0E31}\u{0E25}\u{0E15}\u{0E34}\u{0E41}\u{0E25}\u{0E49}\u{0E27}"
    );
    let misordered_command = format!(
        "{misordered_alias} \u{0E1D}\u{0E31}\u{0E48}\u{0E07}\u{0E19}\u{0E39}\u{0E49}\u{0E19} \u{0E2D}\u{0E31}\u{0E25}\u{0E15}\u{0E34}\u{0E41}\u{0E25}\u{0E49}\u{0E27}"
    );

    for (stored_alias, matching_command, other_command) in [
        (
            correct_alias,
            correct_command.as_str(),
            misordered_command.as_str(),
        ),
        (
            misordered_alias,
            misordered_command.as_str(),
            correct_command.as_str(),
        ),
    ] {
        let aliases = FakeAliases {
            entries: vec![(normalize(stored_alias), hero_id.to_owned())],
        };
        let fixture = Fixture::with_aliases(&[hero_id], aliases);
        assert_eq!(parse(&fixture, matching_command), expected);
        assert_eq!(parse(&fixture, other_command), Outcome::NotUnderstood);
    }
}
