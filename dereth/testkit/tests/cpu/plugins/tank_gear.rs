//! What the Tank takes a weapon's damage type to be, the side of the power bar it swings on, the
//! weapon it picks for a monster, and the buffs it leaves alone because a stronger one is on.

use dereth_client_model::Request;
use dereth_protocol::qualities::MagicUpdateEnchantment;
use dereth_protocol::types::qualities::{Enchantment, StatMod};
use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::plugins::{ui_event, PluginRun, ScriptedObject, SCRIPTED_PLAYER};

use super::tank::{held, logged, monster, sent_count, tank, tank_in, wand, TANK};
use super::SharedFiles;

const MONSTER: u32 = 0x8000_0080;
const FIRST: u32 = 0x8000_00D1;
const SECOND: u32 = 0x8000_00D2;

const SLASH: i32 = 0x1;
const PIERCE: i32 = 0x2;
const FIRE: i32 = 0x10;
const SLASH_REND: i32 = 0x8;
const PIERCE_REND: i32 = 0x10;
/// Attack types: a thrust and a slash.
const THRUST_SLASH: i32 = 0x6;

/// A melee weapon of damage type `kind` doing `damage`.
fn sword(id: u32, name: &str, kind: i32, damage: i32) -> ScriptedObject {
    ScriptedObject {
        ints: vec![(45, kind), (44, damage), (47, THRUST_SLASH)],
        locations: Some(loc::MELEE_WEAPON),
        ..held(id, name, item_type::MELEE_WEAPON)
    }
}

fn with(mut o: ScriptedObject, key: u32, value: i32) -> ScriptedObject {
    o.ints.retain(|(k, _)| *k != key);
    o.ints.push((key, value));
    o
}

/// Resistance Cleaving of the types `kind`, x2.
fn cleaving(o: ScriptedObject, kind: i32) -> ScriptedObject {
    let mut o = with(o, 263, kind);
    o.floats.push((157, 1.0));
    o
}

fn worn(o: ScriptedObject) -> ScriptedObject {
    ScriptedObject { worn: true, ..o }
}

/// A Tusker (species 8): slash 0.50, pierce 1.00, fire 1.00.
fn tusker(id: u32) -> ScriptedObject {
    ScriptedObject {
        ints: vec![(2, 8)],
        ..monster(id, "Tusker", 42.2, 33.8001)
    }
}

/// A Tank fighting a Tusker with `objects`, after `lines`.
fn fight(mut objects: Vec<ScriptedObject>, lines: &[&str], secs: f64) -> PluginRun {
    objects.push(tusker(MONSTER));
    let (mut run, _) = tank(objects);
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set EnableBuffing false");
    for line in lines {
        run.type_line(line);
    }
    run.type_line("/tank start");
    run.advance(secs);
    run
}

/// The power of the last swing.
fn power(run: &PluginRun) -> f32 {
    run.requests()
        .iter()
        .rev()
        .find_map(|r| match r {
            Request::TargetedMeleeAttack(m) => Some(m.power_level),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no swing: {:#?}", run.console(TANK)))
}

fn wields(run: &PluginRun, item: u32) -> usize {
    sent_count(run, &format!("wield {item:#x} 0x100000"))
}

/// What `/tank why weapon` says of the weapon `name`.
fn why(run: &mut PluginRun, name: &str) -> String {
    run.type_line("/tank why weapon");
    run.advance(3.0);
    let start = format!("[Tank]   {name}: ");
    run.printed()
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix(&start).map(str::to_owned))
        .unwrap_or_else(|| panic!("nothing said of {name}: {:#?}", run.printed()))
}

#[test]
fn a_rend_or_cleaving_decides_a_weapons_type() {
    let both = |id| sword(id, "Blade", SLASH | PIERCE, 20);
    for (weapon, says) in [
        (with(both(FIRST), 179, SLASH_REND), "slash 0.50 (x1 rend"),
        (with(both(FIRST), 179, PIERCE_REND), "pierce 1.00 (x1 rend"),
        (
            cleaving(both(FIRST), SLASH),
            "slash 0.50 (x2 cleaving = 1.00)",
        ),
        (both(FIRST), "pierce 1.00 (low bar = 0.75)"),
        (sword(FIRST, "Blade", FIRE, 20), "fire 1.00,"),
    ] {
        let mut run = fight(vec![worn(weapon)], &[], 5.0);
        let said = why(&mut run, "Blade");
        assert!(said.starts_with(says), "{said} against {says}");
    }
}

#[test]
fn a_rended_sword_is_swung_on_its_side_even_when_tired_or_told_otherwise() {
    let slash = || with(sword(FIRST, "Blade", SLASH | PIERCE, 20), 179, SLASH_REND);
    let tired: &[&str] = &["/tank set Recharge-Norm-Stam 100"];
    for lines in [
        &[][..],
        &["/tank monster damage pierce <DEFAULT>"],
        tired,
        &[
            "/tank set AutoAttackPower false",
            "/tank set AttackPower 10",
        ],
    ] {
        let run = fight(vec![worn(slash())], lines, 6.0);
        assert!(power(&run) >= 0.33, "{lines:?}: {}", power(&run));
    }
    let pierce = with(sword(FIRST, "Blade", SLASH | PIERCE, 20), 179, PIERCE_REND);
    let run = fight(vec![worn(pierce)], &[], 6.0);
    assert!(power(&run) < 0.33, "{}", power(&run));
    // Neither: the side the monster takes more from.
    let run = fight(
        vec![worn(sword(FIRST, "Blade", SLASH | PIERCE, 20))],
        &[],
        6.0,
    );
    assert!(power(&run) < 0.33, "{}", power(&run));
}

#[test]
fn equally_taken_weapons_are_decided_by_damage_and_stay_decided() {
    for (held_damage, other_damage, switches) in [(20, 30, 1), (30, 20, 0), (30, 30, 0)] {
        let mut run = fight(
            vec![
                worn(cleaving(
                    sword(FIRST, "Ken", SLASH | PIERCE, held_damage),
                    SLASH,
                )),
                sword(SECOND, "Fire Sword", FIRE, other_damage),
            ],
            &[],
            20.0,
        );
        assert_eq!(wields(&run, SECOND), switches, "{:#?}", run.console(TANK));
        assert_eq!(wields(&run, FIRST), 0, "{:?}", run.sent());
        // A second of the kind: decided the same, and said once.
        run.remove(MONSTER);
        run.spawn(vec![tusker(MONSTER + 1)]);
        run.advance(10.0);
        assert_eq!(wields(&run, SECOND), switches, "{:?}", run.sent());
        assert_eq!(wields(&run, FIRST), 0, "{:?}", run.sent());
        assert_eq!(
            run.console(TANK)
                .iter()
                .filter(|l| l.contains("weapon: Tusker takes"))
                .count(),
            1,
            "{:#?}",
            run.console(TANK)
        );
        assert!(
            logged(
                &run,
                "weapon: Tusker takes slash 0.50 (x2 cleaving = 1.00), fire 1.00; "
            ),
            "{:#?}",
            run.console(TANK)
        );
    }
}

#[test]
fn fire_replaces_a_slashing_weapon_on_a_tusker() {
    let run = fight(
        vec![
            worn(sword(FIRST, "Scimitar", SLASH, 30)),
            sword(SECOND, "Fire Sword", FIRE, 20),
        ],
        &[],
        8.0,
    );
    assert_eq!(wields(&run, SECOND), 1, "{:#?}", run.console(TANK));
}

#[test]
fn damage_is_read_from_the_weapon_block() {
    // Real weapons send no damage property: 10 is under 60% of 30.
    let block = |id, name, kind: i32, damage| {
        let mut o = sword(id, name, kind, 0);
        o.ints.retain(|(k, _)| *k != 44 && *k != 45);
        o.weapon = Some((kind.cast_unsigned(), damage));
        o
    };
    let mut run = fight(
        vec![
            worn(block(FIRST, "Scimitar", SLASH, 30)),
            block(SECOND, "Fire Stick", FIRE, 10),
        ],
        &[],
        8.0,
    );
    assert_eq!(wields(&run, SECOND), 0, "{:#?}", run.console(TANK));
    let said = why(&mut run, "Fire Stick");
    assert!(said.contains("too little damage (10 against 30)"), "{said}");
}

#[test]
fn a_row_naming_pierce_passes_over_a_slash_rending_sword() {
    let run = fight(
        vec![
            with(
                sword(FIRST, "Rending Blade", SLASH | PIERCE, 40),
                179,
                SLASH_REND,
            ),
            sword(SECOND, "Spear", PIERCE, 10),
        ],
        &[
            "/tank monster damage pierce <DEFAULT>",
            "/tank monster weapon auto <DEFAULT>",
        ],
        8.0,
    );
    // Arming for the hunt may take up the other first; what it fights with is the spear.
    let sent = run.sent();
    let last = sent.iter().rev().find(|s| s.starts_with("wield "));
    assert_eq!(
        last,
        Some(&format!("wield {SECOND:#x} 0x100000")),
        "{:#?}",
        run.console(TANK)
    );
}

#[test]
fn a_multi_strike_weapon_follows_the_servers_attack_types() {
    // A thrust and a double slash (a tachi): the bar decides without a shield, and with one it
    // only thrusts.
    let blade = |attacks| worn(with(sword(FIRST, "Blade", SLASH | PIERCE, 20), 47, attacks));
    let shield = worn(ScriptedObject {
        locations: Some(loc::SHIELD),
        ..held(0x8000_00E0, "Shield", item_type::ARMOR)
    });
    let pierce: &[&str] = &["/tank monster damage pierce <DEFAULT>"];
    let slash: &[&str] = &["/tank monster damage slash <DEFAULT>"];
    let run = fight(vec![blade(0x22)], pierce, 6.0);
    assert!(power(&run) < 0.33, "{}", power(&run));
    let run = fight(vec![blade(0x22)], slash, 6.0);
    assert!(power(&run) >= 0.33, "{}", power(&run));
    let mut run = fight(vec![blade(0x22), shield], slash, 6.0);
    assert!(
        why(&mut run, "Blade").starts_with("pierce 1.00,"),
        "{:#?}",
        run.printed()
    );
    // Double strikes of both kinds, no plain thrust: it only slashes, so the bar is left alone.
    let run = fight(vec![blade(0xA0)], pierce, 6.0);
    assert!((power(&run) - 0.6).abs() < 0.01, "{}", power(&run));
}

/// Strength Self VIII (level 8), VI (level 5) beside the character's level 7, one category.
const EIGHT: u32 = 60;
const SIX: u32 = 61;
const SEVEN: u32 = 2087;

fn buff(id: u32, seconds: f64) -> dereth_client_net::client_session::SessionEvent {
    ui_event(&MagicUpdateEnchantment(Enchantment {
        id,
        category_word: 1,
        duration: seconds,
        smod: StatMod {
            kind: 0x0200_8001,
            key: 1,
            value: 10.0,
        },
        ..Default::default()
    }))
}

/// How often the Tank casts its level 7 buff with `on` already on the character.
fn casts_over(on: &[(u32, f64)]) -> PluginRun {
    let mut run = tank_in(
        PluginRun::new()
            .with_spells(
                &[
                    (EIGHT, "Strength Self VIII", 4),
                    (SIX, "Strength Self VI", 4),
                ],
                false,
            )
            .with_categories(&[(EIGHT, 1), (SIX, 1)])
            .with_power_components(&[(EIGHT, 0xC1), (SIX, 6)]),
        &SharedFiles::default(),
        vec![wand()],
    );
    run.casts_land(true);
    run.set_skill("Creature Enchantment", 400);
    for (id, seconds) in on {
        run.server_says(&[buff(*id, *seconds)]);
    }
    for line in [
        "/tank set EnableNav false",
        "/tank set BuffSpells Strength Self",
        "/tank set IdleBuffTopoff true",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(8.0);
    run
}

#[test]
fn a_stronger_self_buff_is_cast_under_only_as_it_ends() {
    let cast = format!("cast {SEVEN} {SCRIPTED_PLAYER:#x}");
    let count = |run: &PluginRun| {
        run.sent()
            .iter()
            .filter(|s| s.starts_with(&format!("cast {SEVEN}")))
            .count()
    };
    let run = casts_over(&[(EIGHT, 1000.0)]);
    assert_eq!(count(&run), 0, "{cast}: {:#?}", run.console(TANK));
    assert!(
        logged(
            &run,
            "buff: Strength Self left alone: level 8 is on, 7 is the best here"
        ),
        "{:#?}",
        run.console(TANK)
    );
    let run = casts_over(&[(EIGHT, 20.0)]);
    assert_eq!(count(&run), 1, "once: {:#?}", run.console(TANK));
    let run = casts_over(&[(SEVEN, 1000.0)]);
    assert_eq!(count(&run), 1, "as before: {:#?}", run.console(TANK));
    // A long weaker one does not lend the strong one its time.
    let run = casts_over(&[(SIX, 3000.0), (EIGHT, 20.0)]);
    assert_eq!(count(&run), 1, "{:#?}", run.console(TANK));
    // Nor a short strong one take the long weaker one's place in the count.
    let run = casts_over(&[(SIX, 3000.0), (EIGHT, 1000.0)]);
    assert_eq!(count(&run), 0, "{:#?}", run.console(TANK));
    // A worn item's, which does not run out: left when as strong, raised when weaker.
    let run = casts_over(&[(SEVEN, -1.0)]);
    assert_eq!(count(&run), 0, "{:#?}", run.console(TANK));
    let run = casts_over(&[(SIX, -1.0)]);
    assert_eq!(count(&run), 1, "{:#?}", run.console(TANK));
}

#[test]
fn a_stronger_bane_on_armor_is_left_and_looked_at_again() {
    const ARMOR: u32 = 0x8000_00C0;
    const MINE: u32 = 51;
    const THEIRS: u32 = 52;
    const ENCHANTMENT: u32 = 0x8000_0000;
    let piece = ScriptedObject {
        locations: Some(0x0000_0200),
        bitfield: bitfield::ATTACKABLE,
        worn: true,
        spells: vec![THEIRS | ENCHANTMENT],
        ..held(ARMOR, "Breastplate", item_type::ARMOR)
    };
    let start = |lines: &[&str]| {
        let mut run = tank_in(
            PluginRun::new()
                .with_item_spells(&[(MINE, "Impenetrability I")])
                .with_spells(&[(THEIRS, "Impenetrability VIII", 3)], false)
                .with_categories(&[(THEIRS, MINE)])
                .with_power_components(&[(THEIRS, 0xC1)]),
            &SharedFiles::default(),
            vec![piece.clone(), wand()],
        );
        run.casts_land(true);
        for line in ["/tank set EnableNav false", "/tank set BuffSpells Nothing"]
            .iter()
            .chain(lines)
        {
            run.type_line(line);
        }
        run
    };
    let cast = format!("cast {MINE} {ARMOR:#x}");
    let look = format!("appraise {ARMOR:#x}");

    let mut run = start(&["/tank start"]);
    run.advance(60.0);
    assert_eq!(sent_count(&run, &cast), 0, "{:#?}", run.console(TANK));
    // Looked at once for the buff (the other is the Tank's own check of worn items' mana), not
    // again and again.
    assert!(
        (1..=2).contains(&sent_count(&run, &look)),
        "{:?}",
        run.sent()
    );
    assert!(
        logged(
            &run,
            "Impenetrability left alone on Breastplate: level 8 is on, 1 is the best here"
        ),
        "{:#?}",
        run.console(TANK)
    );
    // Gone when next looked at: cast.
    run.remove(ARMOR);
    run.spawn(vec![ScriptedObject {
        spells: Vec::new(),
        ..piece.clone()
    }]);
    run.advance(330.0);
    assert_eq!(sent_count(&run, &cast), 1, "{:#?}", run.console(TANK));

    // A forced rebuff casts whatever is on.
    let mut run = start(&["/tank forcebuff"]);
    run.advance(20.0);
    assert_eq!(sent_count(&run, &cast), 1, "{:#?}", run.console(TANK));
}
