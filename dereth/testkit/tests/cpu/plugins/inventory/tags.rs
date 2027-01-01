//! Inventory's tags, checklists and send list, in the scripted world: tags following an item to
//! another character, two clients tagging at once, a set with a name needed twice, the window's
//! tagging, arriving items put in their tag's pack, and what a check says before any trade.

use dereth_plugin_host::LocalBus;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER, START_EW, START_NS};

use super::super::tank::held;
use super::{client, no_errors, node, pick, thing, told, SharedStorage};

const GEM: u32 = 0x8000_4001;
const RING: u32 = 0x8000_4002;
const GEM2: u32 = 0x8000_4003;
const APPLE: u32 = 0x8000_4004;

fn has(lines: &[String], want: &str) -> bool {
    lines.iter().any(|l| l.contains(want))
}

/// Behaviour: none (experimental plugin: a tag is the item's, so it is there when the item is on
/// another character, and two clients tagging together each keep what the other did).
#[test]
fn a_tag_follows_its_item_and_two_clients_tag_together() {
    let storage = SharedStorage::default();
    let bus = LocalBus::new();
    let mut alice = client(&storage, Some(&bus), "Alice", vec![thing(GEM, "Gem")]);
    let mut bob = client(&storage, Some(&bus), "Bob", vec![thing(RING, "Ring")]);
    let a = told(&mut alice, "/inv tag hub gem");
    let b = told(&mut bob, "/inv tag hub ring");
    assert!(has(&a, "tagged hub: 1 items"), "{a:#?}");
    assert!(has(&b, "tagged hub: 1 items"), "{b:#?}");
    alice.advance(1.0);
    for run in [&mut alice, &mut bob] {
        let found = told(run, "/inv find tag:hub");
        assert!(has(&found, "Alice: Gem"), "{found:#?}");
        assert!(has(&found, "Bob: Ring"), "{found:#?}");
        assert!(has(&told(run, "/inv tags"), "hub: 2 tagged"));
    }
    no_errors(&alice);
    no_errors(&bob);

    // The gem passes to Carol: the tag is still on it.
    let mut carol = client(&storage, None, "Carol", vec![thing(GEM, "Gem")]);
    let found = told(&mut carol, "/inv find tag:hub");
    assert!(has(&found, "Carol: Gem"), "{found:#?}");
    // A later change by anyone wins over the earlier one.
    assert!(has(&told(&mut carol, "/inv untag hub gem"), "untagged hub"));
    alice.advance(1.0);
    let found = told(&mut alice, "/inv find tag:hub");
    assert!(!has(&found, "Gem"), "{found:#?}");
    no_errors(&carol);
}

/// Behaviour: none (experimental plugin: a set keeps a name twice, each character's checklist
/// says what is missing, tagging from it asks first, and stacked items are not tagged).
#[test]
fn a_set_counts_a_name_twice_and_stacks_are_not_tagged() {
    let storage = SharedStorage::default();
    let mut alice = client(
        &storage,
        None,
        "Alice",
        vec![
            thing(GEM, "Gem"),
            thing(GEM2, "Gem"),
            thing(RING, "Ring"),
            ScriptedObject {
                stack: Some(5),
                max_stack: Some(100),
                ..thing(APPLE, "Apple")
            },
        ],
    );
    told(&mut alice, "/inv tag hub gem");
    told(&mut alice, "/inv tag hub ring");
    let stacked = told(&mut alice, "/inv tag hub apple");
    assert!(
        has(&stacked, "not tagged, as stacked items change id") && has(&stacked, "Apple"),
        "{stacked:#?}"
    );
    let saved = told(&mut alice, "/inv checklist save hub");
    assert!(has(&saved, "set hub: 3 items (Gem x2, Ring)"), "{saved:#?}");

    let mut bob = client(
        &storage,
        None,
        "Bob",
        vec![thing(0x8000_4101, "Gem"), thing(0x8000_4102, "Ring")],
    );
    let list = told(&mut bob, "/inv checklist");
    assert!(
        has(&list, "Bob: hub: 0 of 3, missing Gem x2, Ring"),
        "{list:#?}"
    );
    assert!(has(&list, "Alice: hub: 3 of 3"), "{list:#?}");
    let asked = told(&mut bob, "/inv checklist tag hub");
    assert!(has(&asked, "to tag hub: Gem, Ring"), "{asked:#?}");
    let before = told(&mut bob, "/inv checklist hub");
    assert!(has(&before, "Bob: hub: 0 of 3"), "nothing yet: {before:#?}");
    assert!(has(
        &told(&mut bob, "/inv checklist confirm"),
        "tagged hub: 2 items"
    ));
    let after = told(&mut bob, "/inv checklist hub");
    assert!(has(&after, "Bob: hub: 2 of 3, missing Gem"), "{after:#?}");
    no_errors(&alice);
    no_errors(&bob);
}

/// A player standing `north` metres away.
fn player(id: u32, name: &str, north: f64) -> ScriptedObject {
    ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::PLAYER,
        place: Some((START_NS + north / 240.0, START_EW)),
        ..ScriptedObject::default()
    }
}

/// Behaviour: none (experimental plugin: the list is ordered and "next" stops at its end; only a
/// player of that very name, near, is sent to; a check trades nothing).
#[test]
fn the_send_list_and_a_check() {
    let storage = SharedStorage::default();
    let mut alice = client(
        &storage,
        None,
        "Alice",
        vec![
            thing(GEM, "Gem"),
            ScriptedObject {
                ints: vec![(114, 1)],
                ..thing(RING, "Ring")
            },
            player(0x5000_0002, "Bob", 2.0),
            player(0x5000_0003, "Carol", 50.0),
        ],
    );
    told(&mut alice, "/inv tag hub gem");
    told(&mut alice, "/inv tag hub ring");
    let none = told(&mut alice, "/inv send hub Bob");
    assert!(has(&none, "Bob is not on your send list"), "{none:#?}");
    for name in ["Alice", "Bob", "Carol", "Dan"] {
        told(&mut alice, &format!("/inv sendlist add {name}"));
    }
    let far = told(&mut alice, "/inv check hub Carol");
    assert!(has(&far, "Carol is 50.0 m away"), "{far:#?}");
    let gone = told(&mut alice, "/inv check hub Dan");
    assert!(has(&gone, "Dan is not in sight"), "{gone:#?}");
    alice.type_line("/inv check hub next");
    alice.advance(6.0);
    let lines = super::said(&alice);
    assert!(has(&lines, "1 to send to Bob (2.0 m away)"), "{lines:#?}");
    assert!(has(&lines, "cannot go: Ring (attuned)"), "{lines:#?}");
    assert!(
        has(&lines, "Bob did not answer: room unknown"),
        "{lines:#?}"
    );
    assert!(
        !alice.sent().iter().any(|m| m.starts_with("trade")),
        "a check trades nothing: {:#?}",
        alice.sent()
    );
    no_errors(&alice);

    // Bob is on the list, and after Alice comes Bob; after Dan, nobody.
    let mut dan = client(&storage, None, "Dan", vec![thing(GEM2, "Gem")]);
    let end = told(&mut dan, "/inv send hub next");
    assert!(
        has(&end, "no one is after this character on the send list"),
        "{end:#?}"
    );
    no_errors(&dan);
}

/// Behaviour: none (experimental plugin: rows are ticked and tagged from the window, and the tag
/// shows in the list).
#[test]
fn ticked_rows_are_tagged_from_the_window() {
    let storage = SharedStorage::default();
    let mut alice = client(
        &storage,
        None,
        "Alice",
        vec![thing(GEM, "Gem"), thing(RING, "Ring"), thing(APPLE, "Plum")],
    );
    alice.type_line("/inv");
    alice.advance(2.0);
    alice.set(
        "network.dereth.inventory",
        "main.tagpick_browse",
        true.into(),
    );
    alice.advance(1.0);
    alice.set(
        "network.dereth.inventory",
        "main.tagname_browse",
        "Hub".into(),
    );
    pick(&mut alice, "things", 1);
    alice.advance(1.0);
    pick(&mut alice, "things", 3);
    alice.advance(1.0);
    alice.click("network.dereth.inventory", "main.tagadd_browse");
    alice.advance(2.0);
    assert!(
        has(&super::said(&alice), "tagged hub: 2 items"),
        "{:#?}",
        super::said(&alice)
    );
    let rows = node(&alice, "things");
    assert_eq!(rows.matches("[hub]").count(), 2, "{rows}");
    // Both pages the window gained are there.
    let dump = alice.ui_dump();
    assert!(
        dump.contains("#tagsum") && dump.contains("#sendlist"),
        "{dump}"
    );
    no_errors(&alice);
}

/// Behaviour: none (experimental plugin: an arriving item of the tag goes to the tag's side pack
/// when the setting says so).
#[test]
fn an_arriving_tagged_item_goes_to_its_pack() {
    let storage = SharedStorage::default();
    let mut alice = client(&storage, None, "Alice", vec![thing(GEM, "Gem")]);
    told(&mut alice, "/inv tag hub gem");
    let pack = 0x8000_4200;
    let mut bob = client(
        &storage,
        None,
        "Bob",
        vec![ScriptedObject {
            bitfield: bitfield::OPENABLE,
            ..held(pack, "Pack", item_type::CONTAINER)
        }],
    );
    told(&mut bob, "/inv set TagPacks hub=1");
    bob.spawn(vec![ScriptedObject {
        container: Some(SCRIPTED_PLAYER),
        ..thing(GEM, "Gem")
    }]);
    bob.advance(5.0);
    let moved = bob.sent().iter().any(|m| m.contains(&format!("{pack:#x}")));
    assert!(
        moved,
        "{:#?} {:#?}",
        bob.sent(),
        bob.console(super::INVENTORY)
    );
    no_errors(&bob);
}
