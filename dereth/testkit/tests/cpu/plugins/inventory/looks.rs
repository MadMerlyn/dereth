//! Inventory's items by their colours and their models: a look saved in Tank found on every
//! character, items that go with another, what was recorded without a look, the model beside a
//! chosen item, and a host that reads no looks.

use dereth_plugin_api::layout::{self, Cells, Metrics};
use dereth_plugin_api::HostCapability;
use dereth_plugin_host::PluginFiles;
use dereth_rules::weenie::item_type;
use dereth_testkit::plugins::{plugin_id, read_package, PluginRun, ScriptedObject};

use super::super::samples;
use super::super::tank::held;
use super::{inventory_run, no_errors, node, pick, said, SharedStorage, INVENTORY};

const TANK: &str = "network.dereth.tank";

/// Greys about 3 apart (within the default 5) and about 7.7 apart (past it, within 8), and two
/// colours unlike them.
const GREY: u32 = 0x0400_0001;
const NEAR: u32 = 0x0400_0002;
const FAR: u32 = 0x0400_0003;
const BLUE: u32 = 0x0400_0004;
const RED: u32 = 0x0400_0005;

#[derive(Debug)]
struct Colours;

impl dereth_plugin_host::gamedata::PluginGameData for Colours {
    fn read_cell(&self, _: u32) -> Option<Vec<u8>> {
        None
    }

    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        let color: u32 = match id {
            GREY => 0xFF80_8080,
            NEAR => 0xFF88_8888,
            FAR => 0xFF94_9494,
            BLUE => 0xFF24_4DA4,
            RED => 0xFFA0_1810,
            _ => return None,
        };
        let mut bytes = id.to_le_bytes().to_vec();
        bytes.extend(64_u32.to_le_bytes());
        for _ in 0..64 {
            bytes.extend(color.to_le_bytes());
        }
        Some(bytes)
    }
}

/// An item of the pack, its place on the body, and its dyes.
type Dressed = (u32, &'static str, u32, u32, &'static [u32]);

const CHEST: u32 = 0x200;
const LEGS: u32 = 0x2000;
const FEET: u32 = 0x100;

const ALICE: [Dressed; 7] = [
    (
        0x8000_2001,
        "Amuli Coat",
        item_type::ARMOR,
        CHEST,
        &[GREY, BLUE],
    ),
    (
        0x8000_2002,
        "Amuli Leggings",
        item_type::ARMOR,
        LEGS,
        &[GREY, BLUE],
    ),
    (
        0x8000_2003,
        "Near Coat",
        item_type::ARMOR,
        CHEST,
        &[NEAR, BLUE],
    ),
    (
        0x8000_2004,
        "Far Coat",
        item_type::ARMOR,
        CHEST,
        &[FAR, BLUE],
    ),
    (
        0x8000_2005,
        "Grey Boots",
        item_type::ARMOR,
        FEET,
        &[GREY, RED],
    ),
    (0x8000_2006, "Plain Helm", item_type::ARMOR, 0x1, &[]),
    (
        0x8000_2007,
        "Grey Ring",
        item_type::JEWELRY,
        0x4_0000,
        &[GREY, BLUE],
    ),
];

/// A client of `character` in `run`, holding `things`, scanned; with Tank when `tank`.
fn client(
    mut run: PluginRun,
    storage: &SharedStorage,
    character: &str,
    things: &[Dressed],
    tank: bool,
) -> PluginRun {
    run = run.with_game_data(Box::new(Colours));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    if tank {
        run = run
            .with_storage(Box::new(storage.clone()))
            .with_files(Box::new(storage.1.clone()));
        run.load(read_package(&samples().join("tank")));
    }
    let objects = things
        .iter()
        .map(|&(id, name, class, place, _)| ScriptedObject {
            locations: Some(place),
            // The coat is worn, for a set of gear to keep.
            worn: id == ALICE[0].0,
            ..held(id, name, class)
        })
        .collect();
    let mut run = inventory_run(run, storage, character, objects);
    for &(id, _, _, _, dyes) in things {
        run.dye(id, dyes);
        run.shape(id, 0x0200_0001);
    }
    run.advance(1.0);
    run.type_line("/inv scan");
    run.advance(12.0);
    run
}

fn told(run: &mut PluginRun, line: &str) -> Vec<String> {
    let from = said(run).len();
    run.type_line(line);
    run.advance(1.5);
    said(run)[from..].to_vec()
}

/// The names of the matches said, in order.
fn names(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .skip(1)
        .filter_map(|l| {
            let rest = l.split_once("  ")?.1;
            Some(rest.split(" (").next()?.to_owned())
        })
        .collect()
}

fn record(storage: &SharedStorage, name: &str) -> (String, String) {
    let path = storage
        .1
        .paths()
        .into_iter()
        .find(|p| p.ends_with(&format!("/c-{name}.txt")))
        .expect("a record");
    let text = storage.1.text(&path).expect("its text");
    (path, text)
}

/// Behaviour: none (experimental plugin: a look saved in Tank is found on every character, closest
/// first, and with Tank gone by the copy kept).
#[test]
#[ignore = "needs a Tank that keeps saved looks, which the official one does not: run against MadTank"]
fn a_saved_look_is_found_on_every_character() {
    let storage = SharedStorage::default();
    let mut alice = client(PluginRun::new(), &storage, "Alice", &ALICE, true);
    let (_, text) = record(&storage, "alice");
    assert!(text.starts_with("dereth-inventory 2\n"), "{text}");
    // Items dyed and shaped alike share one look.
    assert!(text.contains("\nlooks\t"), "{text}");
    assert_eq!(
        told(&mut alice, "/inv look")[0],
        "No looks are saved. Select a dyed item: /tank look save <name>."
    );
    alice.select(ALICE[0].0);
    alice.type_line("/tank look save GSA");
    alice.advance(1.0);
    assert_eq!(told(&mut alice, "/inv look"), ["Looks: GSA"]);
    let got = told(&mut alice, "/inv look gsa");
    assert_eq!(got[0], "3 match GSA within 5.", "{got:#?}");
    assert_eq!(names(&got), ["Amuli Coat", "Amuli Leggings", "Near Coat"]);
    let got = told(&mut alice, "/inv look GSA within 8");
    assert_eq!(
        names(&got),
        ["Amuli Coat", "Amuli Leggings", "Near Coat", "Far Coat"]
    );
    assert_eq!(
        told(&mut alice, "/inv look Nobody"),
        ["No look is saved as Nobody. Saved: GSA."]
    );
    no_errors(&alice);
    alice.unload(INVENTORY);
    alice.unload(TANK);

    // Another character's client, without Tank: the copy kept, and Alice not logged in.
    let mut bob = client(PluginRun::new(), &storage, "Bob", &[], false);
    let got = told(&mut bob, "/inv look GSA");
    assert_eq!(got[0], "3 match GSA within 5.", "{got:#?}");
    assert!(got[1].contains("(Alice, "), "{got:#?}");
    no_errors(&bob);
}

/// Behaviour: none (experimental plugin: what goes with an item leaves it out; one shared colour
/// is enough only when asked; a chosen row shows its model, and its colours can be saved as a
/// look).
#[test]
#[ignore = "needs a Tank that keeps saved looks, which the official one does not: run against MadTank"]
fn colours_are_matched_and_a_chosen_item_shows_its_model() {
    let storage = SharedStorage::default();
    let mut alice = client(PluginRun::new(), &storage, "Alice", &ALICE, true);
    alice.select(ALICE[0].0);
    let got = told(&mut alice, "/inv match");
    assert_eq!(got[0], "2 match Amuli Coat within 5.", "{got:#?}");
    assert_eq!(names(&got), ["Amuli Leggings", "Near Coat"]);
    let got = told(&mut alice, "/inv match within 8");
    assert_eq!(names(&got), ["Amuli Leggings", "Near Coat", "Far Coat"]);

    alice.type_line("/inv");
    alice.advance(1.0);
    alice.set(INVENTORY, "main.colors", true.into());
    alice.advance(0.5);
    alice.set(INVENTORY, "main.find", "amuli coat".into());
    alice.click(INVENTORY, "main.search");
    alice.advance(1.0);
    assert!(
        !node(&alice, "model_find").contains("look="),
        "nothing chosen yet"
    );
    pick(&mut alice, "results", 1);
    alice.advance(0.5);
    let shown = node(&alice, "model_find");
    assert!(shown.contains("look="), "{shown}");

    // Same colours, with the words emptied: the boots have only one of the two.
    alice.set(INVENTORY, "main.find", "".into());
    alice.click(INVENTORY, "main.match_find");
    alice.advance(1.0);
    assert!(
        node(&alice, "found").contains("2 match Amuli Coat within 5."),
        "{}",
        node(&alice, "found")
    );
    assert!(!node(&alice, "results").contains("Grey Boots"));
    assert!(
        !node(&alice, "model_find").contains("look="),
        "new rows, nothing chosen"
    );

    // Again from the coat, one shared colour enough.
    alice.set(INVENTORY, "main.find", "amuli coat".into());
    alice.click(INVENTORY, "main.search");
    alice.advance(1.0);
    pick(&mut alice, "results", 1);
    alice.set(INVENTORY, "main.find", "".into());
    alice.set(INVENTORY, "main.how", "Shares a color".into());
    alice.click(INVENTORY, "main.match_find");
    alice.advance(1.0);
    let rows = node(&alice, "results");
    assert!(
        rows.contains("Grey Boots") && rows.contains("Shared"),
        "{rows}"
    );

    // Only on the feet.
    alice.set(INVENTORY, "main.find", "amuli coat".into());
    alice.click(INVENTORY, "main.search");
    alice.advance(1.0);
    pick(&mut alice, "results", 1);
    alice.set(INVENTORY, "main.find", "".into());
    alice.set(INVENTORY, "main.place", "Feet".into());
    alice.click(INVENTORY, "main.match_find");
    alice.advance(1.0);
    assert!(
        node(&alice, "found").contains("1 match"),
        "{}",
        node(&alice, "found")
    );

    // Saved as a look by Tank, at the player's click.
    pick(&mut alice, "results", 1);
    alice.set(INVENTORY, "main.lookname", "Boots".into());
    alice.click(INVENTORY, "main.savelook");
    alice.advance(1.0);
    let saved = storage
        .1
        .clone()
        .read(plugin_id(TANK), "profiles/saved.looks")
        .map(|b| String::from_utf8(b).expect("text"))
        .unwrap_or_default();
    assert!(
        saved.contains("look \"Boots\"") && saved.contains("item \"Grey Boots\""),
        "{saved}\n{}",
        node(&alice, "found")
    );

    // Models turned off: the box is emptied; matching stays.
    alice.type_line("/inv set Models off");
    alice.advance(0.5);
    assert!(!node(&alice, "model_find").contains("look="));
    no_errors(&alice);
}

/// Behaviour: none (experimental plugin: a list recorded before looks still loads; its items are
/// counted as not compared and say to scan).
#[test]
#[ignore = "needs a Tank that keeps saved looks, which the official one does not: run against MadTank"]
fn a_list_without_looks_is_not_called_no_match() {
    let storage = SharedStorage::default();
    let mut alice = client(PluginRun::new(), &storage, "Alice", &ALICE[..1], true);
    alice.select(ALICE[0].0);
    alice.type_line("/tank look save GSA");
    alice.advance(1.0);
    // Carol's list as the version before wrote it: the fields, then eight ratings.
    let (path, text) = record(&storage, "alice");
    let world = text.lines().nth(2).expect("a world");
    let item =
        ["9", "Old Coat", "Armor", "1", "1", "", "", "512", "", "1"].join("\t") + &"\t".repeat(17);
    let old = format!("dereth-inventory 1\nCarol\n{world}\n100\n\n0\n{item}\nend\t1\n");
    storage.1.put(&path.replace("c-alice", "c-carol"), &old);
    alice.type_line("/inv refresh");
    alice.advance(1.0);
    let got = told(&mut alice, "/inv look GSA");
    assert_eq!(
        got[0], "1 match GSA within 5. 1 not compared: no colors recorded. Scan now on Carol (1).",
        "{got:#?}"
    );
    alice.type_line("/inv");
    alice.advance(1.0);
    alice.set(INVENTORY, "main.find", "old coat".into());
    alice.click(INVENTORY, "main.search");
    alice.advance(1.0);
    pick(&mut alice, "results", 1);
    alice.advance(0.5);
    assert!(
        node(&alice, "model_find").contains("Scan this character"),
        "{}",
        node(&alice, "model_find")
    );
    no_errors(&alice);
}

/// Behaviour: none (experimental plugin: on a host that reads no looks the window and the files
/// are as they were).
#[test]
fn a_host_without_looks_keeps_the_window_and_the_files_as_before() {
    let storage = SharedStorage::default();
    let run = PluginRun::with_config(|c| c.capabilities.retain(|x| *x != HostCapability::UiModel));
    let mut alice = client(run, &storage, "Alice", &ALICE, false);
    let (_, text) = record(&storage, "alice");
    assert!(text.starts_with("dereth-inventory 1\n"), "{text}");
    alice.type_line("/inv");
    alice.advance(1.0);
    let dump = alice.ui_dump();
    for gone in [
        "#model_find",
        "#model_browse",
        "#colors",
        "#look",
        "#how",
        "#savelook",
        "#gearpieces",
        "#match_suits",
        "#swatch",
    ] {
        assert!(!dump.contains(gone), "{gone}:\n{dump}");
    }
    assert_eq!(
        told(&mut alice, "/inv look"),
        ["this client cannot compare colors"]
    );
    no_errors(&alice);
}

/// Behaviour: none (experimental plugin: a look saved by Tank on another client is found by one
/// already running; and a set's piece shows its model).
#[test]
#[ignore = "needs a Tank that keeps saved looks, which the official one does not: run against MadTank"]
fn a_look_saved_on_another_client_is_heard_and_a_sets_piece_shows_its_model() {
    let storage = SharedStorage::default();
    let mut alice = client(PluginRun::new(), &storage, "Alice", &ALICE, true);
    assert_eq!(told(&mut alice, "/inv look").len(), 1);
    assert!(said(&alice).last().expect("a line").starts_with("No looks"));
    let mut bob = client(PluginRun::new(), &storage, "Bob", &ALICE[4..5], true);
    bob.select(ALICE[4].0);
    bob.type_line("/tank look save Boots");
    bob.advance(1.0);
    assert_eq!(told(&mut alice, "/inv look"), ["Looks: Boots"]);

    // Gear: the chest piece worn is kept as a set and chosen.
    alice.type_line("/inv gear save mine");
    alice.type_line("/inv");
    alice.advance(1.0);
    pick(&mut alice, "gear", 1);
    alice.advance(0.5);
    pick(&mut alice, "gearpieces", 1);
    alice.advance(0.5);
    let shown = node(&alice, "model_gear");
    assert!(shown.contains("look="), "{shown}");
    no_errors(&alice);
}

/// The least width and height the main window's nodes ask for, in the units of a host with no
/// display (a cell 7 wide): a window is never narrower than this.
fn least(run: &mut PluginRun) -> (f32, f32) {
    let metrics = Metrics::reference();
    let windows = run.host().windows();
    let (_, _, window) = windows
        .iter()
        .find(|(plugin, window, _)| plugin == INVENTORY && window == "main")
        .expect("the window");
    let want = layout::want(&window.tree, &metrics, &Cells(metrics.cell));
    (want.w.least, want.h.least)
}

/// An item line of a list as the version before wrote it, with every fact and twelve spells.
fn long_item() -> String {
    let fields = [
        "9",
        "Exceedingly Long Named Covenant Breastplate of the Unyielding Sentinel's Vigil",
        "Armor",
        "1",
        "1",
        "1250000",
        "2400",
        "512",
        "7.25",
        "1",
        "640",
        "16",
        "375",
        "10",
        "55",
        "1",
        "7",
        "",
        "180",
        // The ratings.
        "12",
        "11",
        "10",
        "9",
        "8",
        "7",
        "6",
        "5",
    ];
    let mut line = fields.join("\t");
    for n in 1..=12 {
        line.push_str(&format!(
            "\tLegendary Impenetrability of the Unbroken Bulwark, Verse {n}"
        ));
    }
    line
}

/// Behaviour: none (experimental plugin: a chosen item's facts are listed a row each, and neither
/// they nor the characters not compared change the window's size).
#[test]
#[ignore = "needs a Tank that keeps saved looks, which the official one does not: run against MadTank"]
fn a_chosen_items_details_never_change_the_windows_size() {
    let storage = SharedStorage::default();
    let mut alice = client(PluginRun::new(), &storage, "Alice", &ALICE, true);
    alice.select(ALICE[0].0);
    alice.type_line("/tank look save GSA");
    alice.advance(1.0);
    let (path, text) = record(&storage, "alice");
    let world = text.lines().nth(2).expect("a world").to_owned();
    for n in 0..40 {
        let name = format!("Mulecharacterwithalongname{n:02}");
        let old = format!(
            "dereth-inventory 1\n{name}\n{world}\n100\n\n0\n{}\nend\t1\n",
            long_item()
        );
        storage.1.put(
            &path.replace("c-alice", &format!("c-{}", name.to_lowercase())),
            &old,
        );
    }
    alice.type_line("/inv refresh");
    alice.advance(1.0);
    alice.type_line("/inv");
    alice.advance(1.0);
    let before = least(&mut alice);
    let same = |run: &mut PluginRun, after: &str| assert_eq!(least(run), before, "after {after}");

    // Find: the item with the most to say.
    alice.set(INVENTORY, "main.find", "covenant".into());
    alice.click(INVENTORY, "main.search");
    alice.advance(2.0);
    pick(&mut alice, "results", 1);
    alice.advance(0.5);
    let shown = node(&alice, "detail_find");
    for fact in [
        "Held by",
        "Set",
        "Armor",
        "Damage",
        "Work",
        "Tinkered",
        "Ratings",
        "Wield",
        "Lore",
        "Attuned",
        "Value",
        "Burden",
        "[\"\",\"12\"]",
    ] {
        assert!(shown.contains(fact), "no {fact}: {shown}");
    }
    same(&mut alice, "choosing on Find");

    // Forty characters not compared: three named, the rest on the Characters page.
    alice.set(INVENTORY, "main.colors", true.into());
    alice.advance(0.5);
    alice.set(INVENTORY, "main.find", "".into());
    alice.set(INVENTORY, "main.look", "GSA".into());
    alice.click(INVENTORY, "main.search");
    alice.advance(20.0);
    let status = node(&alice, "found");
    assert!(status.contains("40 not compared"), "{status}");
    assert!(status.contains("and 37 more"), "{status}");
    assert!(!status.contains("longname03"), "{status}");
    assert!(node(&alice, "uncompared").contains("longname39"));
    // A new search empties the details.
    let cleared = node(&alice, "detail_find");
    assert!(!cleared.contains("Held by"), "{cleared}");
    same(&mut alice, "the colour search");

    // Suits: the long item is in the best suit.
    alice.set(INVENTORY, "main.SuitSpells", "Impenetrability".into());
    alice.click(INVENTORY, "main.build");
    alice.advance(20.0);
    pick(&mut alice, "suitpieces", 1);
    alice.advance(0.5);
    let shown = node(&alice, "detail_suits");
    assert!(shown.contains("Held by"), "{shown}");
    same(&mut alice, "choosing on Suits");
    pick(&mut alice, "suits", 1);
    alice.advance(0.5);
    let cleared = node(&alice, "detail_suits");
    assert!(!cleared.contains("Held by"), "{cleared}");

    // Gear: a piece of a kept set, with what was logged of it.
    alice.set(INVENTORY, "main.gearname", "melee".into());
    alice.click(INVENTORY, "main.gearsave");
    alice.advance(0.5);
    pick(&mut alice, "gear", 1);
    pick(&mut alice, "gearpieces", 1);
    alice.advance(2.0);
    let shown = node(&alice, "detail_gear");
    assert!(
        shown.contains("Amuli Coat") && shown.contains("Where"),
        "{shown}"
    );
    same(&mut alice, "choosing on Gear");
    no_errors(&alice);
}
