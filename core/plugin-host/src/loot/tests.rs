//! The loot profile reader and matcher, over hand-built items.
//!
//! Behaviour: plugins.loot.profile-rules (the rules are tried in file order and the first whose
//! requirements all hold decides; an item needs an appraisal only when no earlier rule decides it
//! from what every client sees).

use dereth_client_model::{Weenie, World};
use dereth_primitives::ObjectId;
use dereth_protocol::archive::PackedHash;
use dereth_protocol::types::AppraisalProfile;
use dereth_rules::weenie::item_type;

use super::{Character, LootAction, Profile};

/// A rule: its name, its action code, and its requirements, each a type and its body's lines.
type RuleSpec<'a> = (&'a str, i32, &'a [(i32, &'a [&'a str])]);

/// A version-1 profile of `rules`, with the length of each requirement's body before it.
fn utl(rules: &[RuleSpec<'_>]) -> String {
    let mut out = format!("UTL\r\n1\r\n{}\r\n", rules.len());
    for (name, action, reqs) in rules {
        out.push_str(&format!("{name}\r\n\r\n{};{action}", 0));
        for (ty, _) in *reqs {
            out.push_str(&format!(";{ty}"));
        }
        out.push_str("\r\n");
        for (_, lines) in *reqs {
            let body: String = lines.iter().map(|l| format!("{l}\r\n")).collect();
            out.push_str(&format!("{}\r\n{body}", body.len()));
        }
    }
    out
}

fn item(w: &mut World, id: u32, name: &str, ty: u32, value: u32) -> ObjectId {
    let oid = ObjectId(id);
    let mut it = Weenie::new(oid);
    it.pwd.name = name.to_owned();
    it.pwd.obj_type = ty;
    it.pwd.value = Some(value);
    it.valid = true;
    w.tables.weenies.insert(oid, it);
    oid
}

fn appraise(w: &mut World, id: ObjectId, ints: &[(u32, i32)], spells: &[u32]) {
    let p = AppraisalProfile {
        success_flag: 1,
        spell_book: Some(spells.to_vec()),
        tables: dereth_protocol::types::PropertyTables {
            ints: Some(PackedHash {
                entries: ints.to_vec(),
                ..PackedHash::default()
            }),
            ..Default::default()
        },
        ..AppraisalProfile::default()
    };
    w.appraisal.set(id, p);
}

#[test]
fn the_first_rule_an_item_meets_decides_and_an_item_no_rule_meets_is_left() {
    let text = utl(&[
        // Value (19) at least 5000: keep.
        ("Valuable", 1, &[(3, &["5000", "19"])]),
        // Any melee weapon (class 1) with workmanship (105) at least 8: salvage.
        ("Good salvage", 2, &[(7, &["1"]), (3, &["8", "105"])]),
        // Any gem: keep up to 3.
        ("Gems", 10, &[(7, &["11"])]),
    ]);
    let text = text.replacen("Gems\r\n\r\n0;10;7\r\n", "Gems\r\n\r\n0;10;7\r\n3\r\n", 1);
    let p = Profile::read(&text).expect("the profile reads");
    assert_eq!(p.rules.len(), 3);
    let mut w = World::new();
    let ch = Character::default();
    let rich = item(&mut w, 1, "Gold Ring", item_type::JEWELRY, 9000);
    let sword = item(&mut w, 2, "Sword", item_type::MELEE_WEAPON, 100);
    let gem = item(&mut w, 3, "Opal", item_type::GEM, 10);
    let junk = item(&mut w, 4, "Rag", item_type::CLOTHING, 5);
    assert_eq!(
        p.classify(&w, &ch, rich).map(|r| r.action),
        Some(LootAction::Keep)
    );
    assert_eq!(
        p.classify(&w, &ch, gem).map(|r| r.action),
        Some(LootAction::KeepUpTo(3))
    );
    assert!(p.classify(&w, &ch, junk).is_none());
    // The sword's workmanship is known only from an appraisal.
    assert!(p.classify(&w, &ch, sword).is_none());
    assert!(p.needs_appraisal(&w, &ch, sword));
    appraise(&mut w, sword, &[(105, 9)], &[]);
    assert!(!p.needs_appraisal(&w, &ch, sword));
    assert_eq!(
        p.classify(&w, &ch, sword).map(|r| r.name.as_str()),
        Some("Good salvage")
    );
}

#[test]
fn an_item_decided_from_what_every_client_sees_is_never_appraised() {
    let p = Profile::read(&utl(&[
        ("Valuable", 1, &[(3, &["5000", "19"])]),
        ("Spells", 1, &[(0, &["Epic"])]),
    ]))
    .expect("reads");
    let mut w = World::new();
    let ch = Character::default();
    let rich = item(&mut w, 1, "Idol", item_type::MISC, 6000);
    let plain = item(&mut w, 2, "Stick", item_type::MISC, 1);
    assert!(!p.needs_appraisal(&w, &ch, rich), "the first rule decides");
    assert!(
        !p.needs_appraisal(&w, &ch, plain),
        "not magical, so no spell can match"
    );
    let mut magic = w.weenie(plain).cloned().expect("item");
    magic.pwd.effects = Some(1);
    w.tables.weenies.insert(plain, magic);
    assert!(
        p.needs_appraisal(&w, &ch, plain),
        "a magical item's spells need an appraisal"
    );
}

#[test]
fn spell_and_character_requirements_read_the_named_spells_and_the_character() {
    let p = Profile::read(&utl(&[
        ("Two majors", 1, &[(9, &["^Major", "Armor", "2"])]),
        ("High level only", 3, &[(1002, &["100"]), (7, &["11"])]),
    ]))
    .expect("reads");
    let mut w = World::new();
    let wand = item(&mut w, 1, "Wand", item_type::CASTER, 1);
    appraise(&mut w, wand, &[], &[10, 11, 12]);
    let mut ch = Character::default();
    ch.spell_names.insert(10, "Major Strength".into());
    ch.spell_names.insert(11, "Major Armor".into());
    ch.spell_names.insert(12, "Major Focus".into());
    assert!(
        p.classify(&w, &ch, wand).is_some(),
        "two majors that are not Armor"
    );
    ch.spell_names.insert(12, "Minor Focus".into());
    assert!(p.classify(&w, &ch, wand).is_none());
    let gem = item(&mut w, 2, "Opal", item_type::GEM, 1);
    assert!(p.classify(&w, &ch, gem).is_none());
    ch.level = 120;
    assert_eq!(
        p.classify(&w, &ch, gem).map(|r| r.action),
        Some(LootAction::Sell)
    );
}

#[test]
fn a_version_zero_profile_and_an_unknown_requirement_read_and_a_broken_one_does_not() {
    let v0 = "1\r\nOld\r\n0;1;3\r\n100\r\n19\r\n";
    let p = Profile::read(v0).expect("version 0 reads");
    assert_eq!(p.rules[0].name, "Old");
    // A requirement type the reader does not know is skipped by its length and never matches.
    let text = utl(&[("Future", 1, &[(4242, &["x", "y"])])]);
    let p = Profile::read(&text).expect("an unknown requirement is skipped");
    let mut w = World::new();
    let any = item(&mut w, 1, "Thing", item_type::MISC, 1);
    assert!(p.classify(&w, &Character::default(), any).is_none());
    assert!(
        Profile::read("UTL\r\n2\r\n0\r\n").is_err(),
        "a newer file version"
    );
    assert!(Profile::read("rules\r\n").is_err());
}

#[test]
fn a_profile_whose_line_ends_were_changed_reads_the_same() {
    // An unknown requirement among them is skipped by the same lines either way.
    let crlf = utl(&[
        ("Valuable", 1, &[(3, &["5000", "19"]), (4242, &["10"])]),
        ("Gems", 2, &[(7, &["11"]), (0, &["Major"])]),
    ]);
    let lf = crlf.replace("\r\n", "\n");
    let a = Profile::read(&crlf).expect("reads");
    let b = Profile::read(&lf).expect("reads with bare line feeds");
    let names = |p: &Profile| {
        p.rules
            .iter()
            .map(|r| (r.name.clone(), r.action, r.reqs.len()))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&a), names(&b));
}

/// Each rule's requirements read back in plain words, in the profile's order, for a window that
/// shows the profile: a value, a class, a spell's name, the character's level; a rule switched
/// on in the editor adds nothing, and a colour, which is not read, says so.
#[test]
fn a_rules_requirements_read_back_in_plain_words() {
    let text = utl(&[
        ("Valuables", 1, &[(3, &["2500", "19"])]),
        ("Gems", 1, &[(7, &["11"]), (9999, &["false"])]),
        (
            "Majors",
            1,
            &[
                (0, &["Major"]),
                (1002, &["50"]),
                (14, &["1", "2", "3", "4", "5"]),
            ],
        ),
    ]);
    let p = Profile::read(&text).expect("the profile reads");
    let words: Vec<Vec<String>> = p.rules.iter().map(super::Rule::conditions).collect();
    assert_eq!(
        words,
        [
            vec!["its value at least 2500".to_owned()],
            vec!["its class is gem".to_owned()],
            vec![
                "a spell whose name matches \"Major\"".to_owned(),
                "the character's level at least 50".to_owned(),
                "a requirement this client does not read (never matches)".to_owned(),
            ],
        ]
    );
}

/// A profile's salvage combining block, after its rules, reads as the default ranges and each
/// material's own (a single workmanship standing for itself); a profile with an empty block has
/// no ranges, and one with none has no salvage combining.
#[test]
fn a_profiles_salvage_combine_ranges_read_after_its_rules() {
    let rules = utl(&[("Salvage", 2, &[(7, &["1"])])]);
    let body = "1\r\n1-9,10\r\n2\r\n64\r\n1-6, 7,8,9,10\r\n57\r\n3-1\r\n";
    let text = format!("{rules}SalvageCombine\r\n{}\r\n{body}", body.len());
    let p = Profile::read(&text).expect("the profile reads");
    assert_eq!(p.rules.len(), 1);
    let s = p.salvage_combine.expect("a salvage combining block");
    assert_eq!(s.default, [(1, 9), (10, 10)]);
    assert_eq!(
        s.materials,
        [
            (64, vec![(1, 6), (7, 7), (8, 8), (9, 9), (10, 10)]),
            (57, vec![(1, 3)]),
        ]
    );
    let empty = format!("{rules}SalvageCombine\r\n8\r\n1\r\n\r\n0\r\n");
    let s = Profile::read(&empty)
        .expect("reads")
        .salvage_combine
        .expect("a block");
    assert!(s.default.is_empty() && s.materials.is_empty());
    assert!(Profile::read(&rules)
        .expect("reads")
        .salvage_combine
        .is_none());
}

#[test]
fn a_profile_written_as_text_makes_the_rules_of_the_same_utl_profile() {
    let same = |written: &str, rules: &[RuleSpec<'_>]| {
        let a = Profile::read(written).expect("the text reads");
        let b = Profile::read(&utl(rules)).expect("the utl reads");
        assert_eq!(
            format!("{:?}", a.rules),
            format!("{:?}", b.rules),
            "{written}"
        );
    };
    same(
        "# a comment\nkeep \"Rich gems\"\n    class = Gem\n    value >= 30,000\n\n\
         salvage Garnet\n\tmaterial = black garnet\n\tworkmanship >= 7\n\
         sell \"Valuables\"\n    value >= 15000\n    burden <= 210\n",
        &[
            ("Rich gems", 1, &[(7, &["11"]), (3, &["30000", "19"])]),
            (
                "Garnet",
                2,
                &[(12, &["15", "131"]), (5, &["7", "167772169"])],
            ),
            ("Valuables", 3, &[(3, &["15000", "19"]), (2, &["210", "5"])]),
        ],
    );
    same(
        "keep Shield\n  class = armor\n  slots has 0x200000\n  armor level >= 200\n\
         keep Spells\n  spells >= 2\n  spell ~ \"Legendary|Epic\"\n  name ~ Ring = gold\n  \
         spells ~ \"Major\" !~ \"Ward\" >= 1\n  number 9999 != 3\n",
        &[
            (
                "Shield",
                1,
                &[
                    (7, &["2"]),
                    (11, &["2097152", "218103822"]),
                    (3, &["200", "28"]),
                ],
            ),
            (
                "Spells",
                1,
                &[
                    (8, &["2"]),
                    (0, &["Legendary|Epic"]),
                    (1, &["Ring = gold", "1"]),
                    (9, &["Major", "Ward", "1"]),
                    (13, &["3", "9999"]),
                ],
            ),
        ],
    );
}

#[test]
fn a_text_profile_names_the_line_it_does_not_read() {
    for (written, line) in [
        ("keep A\n  value > 5\n", 2),
        ("keep A\nvalue >= 5\n", 1),
        ("keep A\n  value >= 5\nhoard B\n", 3),
        ("keep A\n  material = Cheese\n", 2),
        ("  value >= 5\n", 1),
    ] {
        let e = Profile::read(written).expect_err(written);
        assert!(e.0.ends_with(&format!("(line {line})")), "{written}: {e}");
    }
    let p =
        Profile::read("\u{feff}keep-up-to 3 Kits\n  always\ncombine 1-6, 7\ncombine Steel: 1-10\n")
            .expect("reads");
    assert_eq!(p.rules[0].action, LootAction::KeepUpTo(3));
    assert_eq!(p.rules[0].name, "Kits");
    let c = p.salvage_combine.expect("a combining block");
    assert_eq!(c.default, [(1, 6), (7, 7)]);
    assert_eq!(c.materials, [(64, vec![(1, 10)])]);
}

#[test]
fn an_exact_palette_requirement_reads_the_item_s_own_dyes() {
    // The area's place in the item's list, then the palette, as VTank writes type 17.
    let p = Profile::read(&utl(&[("Trim", 1, &[(17, &["1", "1163"])])])).unwrap();
    let mut w = World::new();
    let ch = Character::default();
    let dyed = |w: &mut World, id: u32, palettes: &[u32]| {
        let oid = item(w, id, "Coat", item_type::ARMOR, 1);
        w.tables.weenies.get_mut(oid).unwrap().palettes = palettes
            .iter()
            .map(|&sub_id| dereth_protocol::types::Subpalette {
                sub_id,
                offset: 0,
                num_colors: 1,
            })
            .collect();
        oid
    };
    // 0x0400048B, whose low three bytes are 1163.
    let has = dyed(&mut w, 1, &[0x0400_0001, 0x0400_048B]);
    let elsewhere = dyed(&mut w, 2, &[0x0400_048B, 0x0400_0001]);
    let short = dyed(&mut w, 3, &[0x0400_048B]);
    assert!(p.classify(&w, &ch, has).is_some());
    assert!(p.classify(&w, &ch, elsewhere).is_none(), "another area");
    assert!(p.classify(&w, &ch, short).is_none(), "no such area");
    assert!(!p.needs_appraisal(&w, &ch, elsewhere));
    // The similar color requirements stay unread.
    let similar = utl(&[("Near", 1, &[(14, &["1", "2", "3", "10", "0.1"])])]);
    assert!(Profile::read(&similar)
        .unwrap()
        .classify(&w, &ch, has)
        .is_none());
}

/// Whether a rule whose one condition is that the name matches `pattern` takes an item of `name`.
fn named(pattern: &str, name: &str) -> bool {
    let p = Profile::read(&utl(&[("P", 1, &[(1, &[pattern, "1"])])])).unwrap();
    let mut w = World::new();
    let id = item(&mut w, 1, name, item_type::ARMOR, 1);
    p.classify(&w, &Character::default(), id).is_some()
}

#[test]
fn look_around_and_back_references_are_read() {
    for (pattern, yes, no) in [
        (r"^((?!Olthoi).)*$", "Celdon Helm", "Olthoi Helm"),
        (r"^(?!Olthoi ).*Helm$", "Iron Helm", "Olthoi Helm"),
        (r"(?<=Greater )Shadow", "Greater Shadow", "Lesser Shadow"),
        (r"(?<!Greater )Shadow", "Lesser Shadow", "Greater Shadow"),
        (r"^(\w+) \1$", "Gem Gem", "Gem Ring"),
        // Case matters, as it does for a pattern `regex` takes.
        (r"^(?=Ring)", "Ring", "ring"),
        // .NET reads an escaped angle bracket as the bracket.
        (r"\<Rare\>", "a <Rare> thing", "a Rare thing"),
    ] {
        assert!(named(pattern, yes), "{pattern} against {yes}");
        assert!(!named(pattern, no), "{pattern} against {no}");
    }
}

#[test]
fn a_pattern_no_library_reads_is_plain_text_and_is_named() {
    let p = Profile::read(&utl(&[("Odd", 1, &[(1, &["+5 (Ring", "1"])])])).unwrap();
    let mut w = World::new();
    let ch = Character::default();
    let has = item(&mut w, 1, "A +5 (Ring) of luck", item_type::JEWELRY, 1);
    assert!(p.classify(&w, &ch, has).is_some());
    let problems = p.problems();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].0, "Odd");
    assert!(problems[0].1.contains("plain text"), "{}", problems[0].1);
}

#[test]
fn a_pattern_that_would_run_too_long_is_given_up() {
    // The back-reference sends it to the library that goes back over its steps, and the nested
    // repetition makes those steps grow with each letter.
    let bad = r"^(a|a)*(b)\2$";
    let p = Profile::read(&utl(&[
        ("Slow", 1, &[(1, &[bad, "1"])]),
        ("Rest", 2, &[(1, &["^a", "1"])]),
    ]))
    .unwrap();
    let mut w = World::new();
    let ch = Character::default();
    let long = item(&mut w, 1, &"a".repeat(64), item_type::MISC, 1);
    assert_eq!(p.classify(&w, &ch, long).unwrap().name, "Rest");
    let problems = p.problems();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].0, "Slow");
    assert!(problems[0].1.contains("too long"), "{}", problems[0].1);
    // It is not tried again, even on a string it could have matched.
    let short = item(&mut w, 2, "abb", item_type::MISC, 1);
    assert_eq!(p.classify(&w, &ch, short).unwrap().name, "Rest");
    // An exclusion that cannot be tried excludes.
    let spells = Profile::read(&utl(&[("Spells", 1, &[(9, &["a", bad, "1"])])])).unwrap();
    let aaa = item(&mut w, 3, "Wand", item_type::CASTER, 1);
    appraise(&mut w, aaa, &[], &[7]);
    let mut ch = Character::default();
    ch.spell_names.insert(7, "a".repeat(64));
    assert!(spells.classify(&w, &ch, aaa).is_none());
}

/// A made-up profile as big as the big ones players have: 1,600 rules over 300 different
/// patterns, three in four of them switched off.
fn big() -> String {
    let patterns: Vec<String> = (0..300)
        .map(|n| match n % 10 {
            0 => format!("^((?!Kind{n}).)*$"),
            1 => format!("^(Epic|Major|Legendary) (Thing {n}|Other {n})"),
            _ => format!("^Thing {n}( of .*)?$"),
        })
        .collect();
    let mut out = String::from("UTL\r\n1\r\n1600\r\n");
    for r in 0..1600 {
        let lines = [patterns[r % 300].clone(), "1".to_owned()];
        let off = if r % 4 == 0 { "false" } else { "true" };
        out.push_str(&format!("rule {r}\r\n\r\n0;1;1;9999\r\n"));
        for body in [lines.join("\r\n"), off.to_owned()] {
            let body = format!("{body}\r\n");
            out.push_str(&format!("{}\r\n{body}", body.len()));
        }
    }
    out
}

#[test]
fn a_big_profile_compiles_each_pattern_of_its_live_rules_once_and_in_shares() {
    let p = Profile::read(&big()).unwrap();
    assert_eq!(p.rules.len(), 1600);
    assert_eq!(p.rules.iter().filter(|r| !r.off()).count(), 400);
    // Rules 0, 4, 8 and so on are on, which meet 75 of the 300 patterns.
    let mut calls = 0;
    let mut left = usize::MAX;
    while left > 0 {
        // One pattern a call.
        let now = p.prepare(|| true);
        assert!(now < left);
        left = now;
        calls += 1;
    }
    assert_eq!(calls, 75);
    assert_eq!(p.prepare(|| true), 0);
    // A rule switched off is listed with its conditions.
    assert_eq!(p.rules[1].conditions().len(), 2);
    assert!(p.problems().is_empty());
}

/// What an appraisal of a made-up item says.
#[derive(Default)]
struct Figures<'a> {
    ints: &'a [(u32, i32)],
    floats: &'a [(u32, f64)],
    spells: &'a [u32],
    /// Max damage, variance, damage bonus and attack bonus.
    weapon: Option<(i32, f64, f64, f64)>,
}

/// An enchantment on the item, as an appraisal lists it.
const fn on(spell: u32) -> u32 {
    spell | 0x8000_0000
}

/// An item of `ty` appraised as `f`, and a world holding it.
fn figured(ty: u32, f: &Figures<'_>) -> (World, ObjectId) {
    let mut w = World::new();
    let id = item(&mut w, 1, "Thing", ty, 1);
    let p = AppraisalProfile {
        success_flag: 1,
        spell_book: Some(f.spells.to_vec()),
        tables: dereth_protocol::types::PropertyTables {
            ints: Some(PackedHash {
                entries: f.ints.to_vec(),
                ..PackedHash::default()
            }),
            floats: Some(PackedHash {
                entries: f.floats.to_vec(),
                ..PackedHash::default()
            }),
            ..Default::default()
        },
        weapon_profile: f.weapon.map(|(damage, variance, bonus, attack)| {
            dereth_protocol::types::WeaponProfile {
                weapon_damage: damage,
                damage_variance: variance,
                damage_mod: bonus,
                weapon_offense: attack,
                ..Default::default()
            }
        }),
        ..AppraisalProfile::default()
    };
    w.appraisal.set(id, p);
    (w, id)
}

fn takes(condition: &str, w: &World, id: ObjectId) -> bool {
    Profile::read(&format!("keep A\n    {condition}\n"))
        .expect(condition)
        .classify(w, &Character::default(), id)
        .is_some()
}

/// Whether the figure `condition` names, at least `v`, is `v` to two places.
fn comes_to(condition: &str, v: f64, w: &World, id: ObjectId) -> bool {
    takes(&format!("{condition} >= {}", v - 0.005), w, id)
        && !takes(&format!("{condition} >= {}", v + 0.005), w, id)
}

#[test]
fn a_missile_weapons_buffed_damage() {
    const LEGENDARY_BLOOD_THIRST: u32 = 6089;
    for (bonus, plain, with) in [
        (2.40, 68.67, 78.67),
        (2.65, 77.0, 87.0),
        (2.60, 75.33, 85.33),
    ] {
        for (spells, want) in [(&[][..], plain), (&[LEGENDARY_BLOOD_THIRST][..], with)] {
            let (w, id) = figured(
                item_type::MISSILE_WEAPON,
                &Figures {
                    ints: &[(204, 22)],
                    spells,
                    // A max damage of 0 is a figure the item has.
                    weapon: Some((0, 0.0, bonus, 1.0)),
                    ..Figures::default()
                },
            );
            assert!(comes_to("missile damage", want, &w, id), "{bonus} {want}");
        }
    }
    // Without one of its three figures it is -1.
    let (w, id) = figured(
        item_type::MISSILE_WEAPON,
        &Figures {
            weapon: Some((0, 0.0, 2.4, 1.0)),
            ..Figures::default()
        },
    );
    assert!(takes("missile damage >= -1", &w, id));
    assert!(!takes("missile damage >= 0", &w, id));
    // No other kind of item is ever taken by it.
    let (w, id) = figured(item_type::ARMOR, &Figures::default());
    assert!(!takes("missile damage >= -5", &w, id));
}

#[test]
fn buffed_figures_add_an_items_own_cantrips() {
    let weapon = |ty, f: &Figures<'_>| figured(ty, f);
    // Melee defense 1.20 with Legendary Defender is 1.29, and at least 1.29.
    let (w, id) = weapon(
        item_type::MELEE_WEAPON,
        &Figures {
            floats: &[(29, 1.20)],
            spells: &[6091],
            ..Figures::default()
        },
    );
    assert!(takes("buffed melee defense >= 1.29", &w, id));
    assert!(!takes("buffed melee defense >= 1.30", &w, id));
    // Elemental damage 1.18 with Legendary Spirit Thirst is 1.25.
    let (w, id) = weapon(
        item_type::CASTER,
        &Figures {
            floats: &[(152, 1.18)],
            spells: &[6098],
            ..Figures::default()
        },
    );
    assert!(takes("buffed elemental damage >= 1.25", &w, id));
    assert!(!takes("buffed elemental damage >= 1.26", &w, id));
    // Max damage 74: Legendary Blood Thirst makes it 84, a Blood Drinker of its own nothing.
    for (spell, want) in [(6089, 84.0), (1616, 74.0), (2096, 74.0)] {
        let (w, id) = weapon(
            item_type::MELEE_WEAPON,
            &Figures {
                spells: &[spell],
                weapon: Some((74, 0.5, 0.0, 1.0)),
                ..Figures::default()
            },
        );
        assert!(comes_to("buffed max damage", want, &w, id), "{spell}");
    }
    // Attack 1.10 with Heart Thirst, armor 300 with Impenetrability.
    let (w, id) = weapon(
        item_type::MELEE_WEAPON,
        &Figures {
            spells: &[2591],
            weapon: Some((10, 0.0, 0.0, 1.10)),
            ..Figures::default()
        },
    );
    assert!(comes_to("buffed attack bonus", 1.15, &w, id));
    let (w, id) = weapon(
        item_type::ARMOR,
        &Figures {
            ints: &[(28, 300)],
            spells: &[4667],
            ..Figures::default()
        },
    );
    assert!(comes_to("buffed armor level", 360.0, &w, id));
    // Hermetic Link's factor is added, on an item with no mana conversion of its own too.
    let (w, id) = weapon(
        item_type::CASTER,
        &Figures {
            spells: &[6087],
            ..Figures::default()
        },
    );
    assert!(comes_to("buffed mana conversion", 1.30, &w, id));
}

#[test]
fn an_enchantment_on_the_item_is_taken_away() {
    // A Blood Drinker VIII (24) on it and its own Epic Blood Thirst (7), itself in effect: of 105
    // the item's own is 74, and as buffed 81.
    let (w, id) = figured(
        item_type::MELEE_WEAPON,
        &Figures {
            spells: &[4661, on(4395), on(4661)],
            weapon: Some((105, 0.0, 0.0, 1.0)),
            ..Figures::default()
        },
    );
    assert!(comes_to("buffed max damage", 81.0, &w, id));
    // A harmful one is given back: Brittlemail VI took 200.
    let (w, id) = figured(
        item_type::ARMOR,
        &Figures {
            ints: &[(28, 100)],
            spells: &[on(1492)],
            ..Figures::default()
        },
    );
    assert!(comes_to("buffed armor level", 300.0, &w, id));
    // Mana conversion is divided by the factor of a spell on it.
    let (w, id) = figured(
        item_type::CASTER,
        &Figures {
            floats: &[(144, 0.18)],
            spells: &[on(1480)],
            ..Figures::default()
        },
    );
    assert!(comes_to("buffed mana conversion", 0.1125, &w, id));
}

#[test]
fn middle_damage_total_ratings_and_missing_figures() {
    // (50 + 6089's 10) x (2 - 0.4) / 2 = 48.
    let (w, id) = figured(
        item_type::MELEE_WEAPON,
        &Figures {
            spells: &[6089],
            weapon: Some((50, 0.4, 0.0, 1.0)),
            ..Figures::default()
        },
    );
    assert!(comes_to("middle damage", 48.0, &w, id));
    let (w, id) = figured(
        item_type::MISC,
        &Figures {
            ints: &[(370, 10), (374, 7), (379, 3), (378, 100)],
            ..Figures::default()
        },
    );
    assert!(comes_to("total ratings", 20.0, &w, id));
    assert!(!takes("middle damage >= 0", &w, id), "not a weapon");
    let (w, id) = figured(item_type::ARMOR, &Figures::default());
    assert!(takes("total ratings >= -1", &w, id));
    assert!(!takes("total ratings >= 0", &w, id));
    for missing in [
        "buffed max damage",
        "buffed armor level",
        "buffed attack bonus",
    ] {
        assert!(!takes(&format!("{missing} >= 1"), &w, id), "{missing}");
        assert!(takes(&format!("{missing} >= 0"), &w, id), "{missing}");
    }
}

#[test]
fn the_buffed_requirements_of_a_utl_profile_and_what_is_appraised_for_them() {
    let p = Profile::read(&utl(&[
        ("Missile", 1, &[(2001, &["60"])]),
        ("Middle", 1, &[(2000, &["40"])]),
        ("Whole", 1, &[(2003, &["84", "218103842"])]),
        ("Fraction", 1, &[(2005, &["1.29", "29"])]),
        ("Rated", 1, &[(2007, &["20"])]),
    ]))
    .unwrap();
    let words: Vec<String> = p.rules.iter().flat_map(super::Rule::conditions).collect();
    assert_eq!(
        words,
        [
            "its missile damage at least 60",
            "its middle damage at least 40",
            "its buffed max damage at least 84",
            "its buffed melee defense at least 1.29",
            "its total ratings at least 20",
        ]
    );
    assert!(p.cannot_work(&crate::looks::Looks::default()).is_empty());
    let mut w = World::new();
    let ch = Character::default();
    for (i, ty) in [
        item_type::MELEE_WEAPON,
        item_type::MISSILE_WEAPON,
        item_type::GEM,
    ]
    .into_iter()
    .enumerate()
    {
        let id = item(&mut w, 1 + u32::try_from(i).unwrap(), "Thing", ty, 1);
        assert!(p.needs_appraisal(&w, &ch, id));
        assert!(p.classify(&w, &ch, id).is_none(), "not appraised yet");
    }
    // The weapon rules alone rule out any other item at once.
    for (rule, melee, missile) in [(2001, false, true), (2000, true, true)] {
        let p = Profile::read(&utl(&[("W", 1, &[(rule, &["1"])])])).unwrap();
        assert_eq!(p.needs_appraisal(&w, &ch, ObjectId(1)), melee);
        assert_eq!(p.needs_appraisal(&w, &ch, ObjectId(2)), missile);
        assert!(!p.needs_appraisal(&w, &ch, ObjectId(3)));
    }
}

#[test]
fn a_text_profile_names_a_palette_and_checking_names_what_cannot_work() {
    let p = Profile::read("keep Coat\n    palette 1 = 1163\n").unwrap();
    assert_eq!(p.rules[0].conditions(), ["palette 1 is 1163"]);
    let mut p_utl = utl(&[
        ("Tinkered", 1, &[(2008, &["1", "2", "3"])]),
        ("Similar", 1, &[(14, &["1", "2", "3", "10", "0.1"])]),
        ("Heading", 1, &[(1, &["do not edit", "1"])]),
        ("Off", 1, &[(2006, &["1"]), (9999, &["true"])]),
    ]);
    let read = Profile::read(&p_utl).unwrap();
    let looks = crate::looks::Looks::default();
    let names: Vec<&str> = read.cannot_work(&looks).iter().map(|(r, _)| *r).collect();
    assert_eq!(names, ["Tinkered", "Similar"]);
    p_utl = "keep Look\n    looks like \"Nobody\"\nkeep Odd\n    name ~ +5 (\n".to_owned();
    let read = Profile::read(&p_utl).unwrap();
    read.prepare(|| false);
    assert_eq!(read.cannot_work(&looks).len(), 2);
}

#[test]
fn attack_and_damage_bonus_are_the_appraisals_weapon_figures() {
    // A shop Shortbow as appraised: its damage modifier of +50% is in the weapon block only.
    let bow = Figures {
        ints: &[(5, 140), (19, 180), (98, 1), (353, 8)],
        floats: &[(29, 1.0)],
        weapon: Some((0, 0.0, 1.5, 1.08)),
        ..Figures::default()
    };
    let (w, id) = figured(item_type::MISSILE_WEAPON, &bow);
    assert!(takes("damage bonus >= 1.5", &w, id));
    assert!(!takes("damage bonus >= 1.51", &w, id));
    assert!(takes("damage bonus <= 1.5", &w, id));
    assert!(!takes("damage bonus <= 1.49", &w, id));
    assert!(comes_to("attack bonus", 1.08, &w, id));
    assert!(takes("max damage >= 0", &w, id));
    assert!(
        !takes("missile damage >= 0", &w, id),
        "no elemental damage bonus"
    );
    // A `.utl` rule keeps the number it was written with.
    let p = Profile::read(&utl(&[
        ("Table", 1, &[(5, &["1.5", "63"])]),
        ("Weapon", 1, &[(5, &["1.5", "167772174"])]),
        ("Attack", 1, &[(5, &["1.08", "167772172"])]),
    ]))
    .unwrap();
    let words: Vec<String> = p.rules.iter().flat_map(super::Rule::conditions).collect();
    assert_eq!(
        words,
        [
            "its fraction property 63 at least 1.5",
            "its damage bonus at least 1.5",
            "its attack bonus at least 1.08",
        ]
    );
    let taken = p.classify(&w, &Character::default(), id).expect("a rule");
    assert_eq!(taken.name, "Weapon");
}

#[test]
fn a_bonus_named_in_words_waits_for_an_appraisal() {
    let mut w = World::new();
    let id = item(&mut w, 1, "Shortbow", item_type::MISSILE_WEAPON, 1);
    for condition in ["damage bonus >= 1.5", "attack bonus >= 1.0"] {
        let p = Profile::read(&format!("keep A\n    {condition}\n")).unwrap();
        assert!(
            p.needs_appraisal(&w, &Character::default(), id),
            "{condition}"
        );
    }
    let (w, id) = figured(item_type::MISSILE_WEAPON, &Figures::default());
    assert!(!takes("damage bonus >= 0.01", &w, id), "no weapon block");
}

#[test]
fn damage_is_max_damage_and_an_item_without_it_matches_neither() {
    let weapon = Figures {
        weapon: Some((24, 0.5, 1.0, 1.0)),
        ..Figures::default()
    };
    let (w, id) = figured(item_type::MELEE_WEAPON, &weapon);
    for name in ["damage", "max damage"] {
        for (condition, taken) in [
            (">= 24", true),
            (">= 25", false),
            ("<= 24", true),
            ("<= 10", false),
            ("= 24", true),
            ("!= 24", false),
        ] {
            assert_eq!(
                takes(&format!("{name} {condition}"), &w, id),
                taken,
                "{name} {condition}"
            );
        }
    }
    let (w, id) = figured(item_type::ARMOR, &Figures::default());
    for name in ["damage", "max damage"] {
        for condition in [">= 1", "<= 10", "<= 0", "= 0", "!= 5"] {
            assert!(
                !takes(&format!("{name} {condition}"), &w, id),
                "{name} {condition}"
            );
        }
    }
    assert_eq!(
        super::text::number_name(super::buffed::MAX_DAMAGE),
        Some("max damage")
    );
    assert_eq!(super::text::number_name(44), None);
}
