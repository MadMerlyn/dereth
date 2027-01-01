//! The Inventory sample: Mag-Tools' inventory tools. A log of each character's items kept for the
//! world and searched from another character, the line of what an appraised item is, partial
//! stacks merged, items put in the packs their rules name, a set of gear put on again, trading by
//! a vendor's own profile, and the best suit built from every character's gear; each run from
//! `dereth/plugins/inventory` in a scripted world.

use std::cell::RefCell;
use std::rc::Rc;

use dereth_plugin_host::{
    LocalBus, MemoryFiles, MemoryStorage, Package, PluginFiles, PluginPeers, PluginStorage,
};
use dereth_rules::weenie::item_type;
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{
    read_package, PluginRun, ScriptedObject, ScriptedVendor, SCRIPTED_PLAYER, START_EW, START_NS,
};

use super::samples;
use super::tank::{held, inside};
use super::tank_items::{rule, utl};

dereth_testkit::scenarios! {
    scenario_the_inventory_logs_each_character_and_finds_items_across_them => the_inventory_logs_each_character_and_finds_items_across_them ["plugins.samples.the-inventory-logs-each-character-and-finds-items-across-them"],
    scenario_the_inventory_stacks_packs_puts_gear_on_again_and_trades_by_a_vendors_profile => the_inventory_stacks_packs_puts_gear_on_again_and_trades_by_a_vendors_profile ["plugins.samples.the-inventory-stacks-packs-puts-gear-on-again-and-trades-by-a-vendors-profile"],
    scenario_the_suit_builder_finds_the_best_suit_across_characters_with_its_locks => the_suit_builder_finds_the_best_suit_across_characters_with_its_locks ["plugins.samples.the-suit-builder-finds-the-best-suit-across-characters-with-its-locks"],
}

mod browse;
mod looks;
mod send;
mod tags;

pub(crate) const INVENTORY: &str = "network.dereth.inventory";

/// The plugins' data folders, shared between runs: what was written is counted, and writes can be
/// refused.
#[derive(Debug, Default, Clone)]
pub(crate) struct Files(Rc<RefCell<Folder>>);

#[derive(Debug, Default)]
struct Folder {
    files: MemoryFiles,
    writes: Vec<String>,
    refuse: bool,
}

impl Files {
    fn put(&self, path: &str, text: &str) {
        self.0
            .borrow_mut()
            .files
            .write(INVENTORY, path, text.as_bytes())
            .expect("in memory");
    }

    fn text(&self, path: &str) -> Option<String> {
        self.0
            .borrow_mut()
            .files
            .read(INVENTORY, path)
            .map(|b| String::from_utf8(b).expect("text"))
    }

    fn paths(&self) -> Vec<String> {
        self.0.borrow_mut().files.list(INVENTORY)
    }

    fn writes(&self) -> usize {
        self.0.borrow().writes.len()
    }
}

impl PluginFiles for Files {
    fn list(&mut self, plugin: &str) -> Vec<String> {
        self.0.borrow_mut().files.list(plugin)
    }
    fn read(&mut self, plugin: &str, path: &str) -> Option<Vec<u8>> {
        self.0.borrow_mut().files.read(plugin, path)
    }
    fn write(&mut self, plugin: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        let mut folder = self.0.borrow_mut();
        if folder.refuse {
            return Err("the disk is full".into());
        }
        folder.writes.push(path.to_owned());
        folder.files.write(plugin, path, bytes)
    }
}

/// Stores and data folders kept between runs: a run given a clone opens what another saved.
#[derive(Debug, Default, Clone)]
pub(crate) struct SharedStorage(Rc<RefCell<MemoryStorage>>, Files);

impl PluginStorage for SharedStorage {
    fn load(&mut self, plugin: &str, scope: &str) -> Option<String> {
        self.0.borrow_mut().load(plugin, scope)
    }
    fn save(&mut self, plugin: &str, scope: &str, text: &str) {
        self.0.borrow_mut().save(plugin, scope, text);
    }
}

/// The lines the plugin printed to the chat, its prefix taken off.
pub(crate) fn said(run: &PluginRun) -> Vec<String> {
    run.printed()
        .iter()
        .filter_map(|l| l.strip_prefix("[Inventory] ").map(str::to_owned))
        .collect()
}

pub(crate) fn no_errors(run: &PluginRun) {
    let console = run.console(INVENTORY);
    assert!(
        !console.iter().any(|l| l.starts_with("error")),
        "{console:#?}"
    );
    assert_eq!(run.status(INVENTORY), "running", "{console:#?}");
}

/// The id of the main window's node `name` as it is now (a list filled anew is numbered), and its
/// line in the dump.
fn found_node(run: &PluginRun, name: &str) -> (String, String) {
    let dump = run.ui_dump();
    dump.lines()
        .find_map(|line| {
            let id = line.split_whitespace().nth(1)?.strip_prefix('#')?;
            (id.split('~').next() == Some(name)).then(|| (id.to_owned(), line.to_owned()))
        })
        .unwrap_or_else(|| panic!("no #{name}:\n{dump}"))
}

/// The window node's line in the dump.
pub(crate) fn node(run: &PluginRun, name: &str) -> String {
    found_node(run, name).1
}

/// The player chooses row `row` of the list `name`.
pub(crate) fn pick(run: &mut PluginRun, name: &str, row: i64) {
    let path = format!("main.{}", found_node(run, name).0);
    run.choose(INVENTORY, &path, vec![row]);
}

/// An Inventory run of `character` holding `objects`, its stores in `storage`.
pub(crate) fn inventory_run(
    run: PluginRun,
    storage: &SharedStorage,
    character: &str,
    objects: Vec<ScriptedObject>,
) -> PluginRun {
    let mut run = run
        .with_storage(Box::new(storage.clone()))
        .with_files(Box::new(storage.1.clone()));
    run.load(read_package(&samples().join("inventory")));
    run.scripted_world(character, objects);
    run
}

/// One character's items logged, its log kept for the world, and searched from another
/// character's client: by a word of the name (both characters' rings), by a spell's words (only
/// the ring with Epic Strength) and by its set's name (the breastplate, worn); a logged item's
/// line names its spell, its rating and its value; and an item the player has selected says what
/// it is when its appraisal comes.
fn the_inventory_logs_each_character_and_finds_items_across_them() {
    const GOLD: u32 = 0x8000_0E01;
    const PLATE: u32 = 0x8000_0E02;
    const MOTES: u32 = 0x8000_0E03;
    const SILVER: u32 = 0x8000_0E11;
    let storage = SharedStorage::default();
    let spells = [(4001, "Epic Strength", 4)];
    let mut alice = inventory_run(
        PluginRun::new().with_spells(&spells, false),
        &storage,
        "Alice",
        vec![
            ScriptedObject {
                value: 5000,
                ints: vec![(370, 2)],
                spells: vec![4001],
                ..held(GOLD, "Gold Ring", item_type::JEWELRY)
            },
            ScriptedObject {
                locations: Some(0x0000_0200),
                worn: true,
                ints: vec![(28, 500), (265, 16)],
                ..held(PLATE, "Breastplate", item_type::ARMOR)
            },
            ScriptedObject {
                stack: Some(5),
                max_stack: Some(100),
                ..held(MOTES, "Pyreal Mote", item_type::MISC)
            },
        ],
    );
    alice.advance(10.0);
    assert!(
        alice
            .console(INVENTORY)
            .iter()
            .any(|l| l == "logged Alice: 3 items"),
        "{:#?}",
        alice.console(INVENTORY)
    );
    no_errors(&alice);
    alice.unload(INVENTORY);

    let mut bob = inventory_run(
        PluginRun::new().with_spells(&spells, false),
        &storage,
        "Bob",
        vec![ScriptedObject {
            value: 3000,
            ints: vec![(372, 1)],
            ..held(SILVER, "Silver Ring", item_type::JEWELRY)
        }],
    );
    // Selected before its appraisal comes: its line is said when it does.
    bob.select(SILVER);
    bob.advance(6.0);
    let lines = said(&bob);
    assert!(
        lines
            .iter()
            .any(|l| l == "Silver Ring: Crit 1; Value 3,000"),
        "{lines:#?}"
    );
    for (find, expect) in [
        (
            "/inv find ring",
            &[
                "2 found",
                "Alice: Gold Ring (main pack)",
                "Bob: Silver Ring (main pack)",
            ][..],
        ),
        (
            "/inv find epic strength",
            &["1 found", "Alice: Gold Ring (main pack)"][..],
        ),
        (
            "/inv find defender",
            &["1 found", "Alice: Breastplate (worn)"][..],
        ),
        (
            "/inv find mote",
            &["1 found", "Alice: Pyreal Mote x5 (main pack)"][..],
        ),
    ] {
        let from = said(&bob).len();
        bob.type_line(find);
        bob.advance(0.5);
        let got = said(&bob)[from..].to_vec();
        assert_eq!(got, expect, "{find}");
    }
    let from = said(&bob).len();
    bob.type_line("/inv info gold ring");
    bob.advance(0.5);
    assert_eq!(
        said(&bob)[from..],
        ["Alice: Gold Ring: Epic Strength; Dmg 2; Value 5,000"]
    );
    let from = said(&bob).len();
    bob.type_line("/inv info breastplate");
    bob.advance(0.5);
    assert_eq!(
        said(&bob)[from..],
        ["Alice: Breastplate: AL 500; Set: Defender's"]
    );
    no_errors(&bob);
    note_asserted("plugins.samples.the-inventory-logs-each-character-and-finds-items-across-them");
}

/// The everyday tools: `/inv stack` merges the two partial stacks of tapers into one; with a pack
/// rule for tapers, `/inv pack` puts them in the side pack; a set of gear kept while worn is put
/// on again after a piece came off; and with AutoTrade on, opening a vendor sells what the
/// vendor's own profile sells (the dagger) and buys what its Keep # rule keeps up to its count.
fn the_inventory_stacks_packs_puts_gear_on_again_and_trades_by_a_vendors_profile() {
    const TAPER_A: u32 = 0x8000_0E21;
    const TAPER_B: u32 = 0x8000_0E22;
    const SIDE: u32 = 0x8000_0E23;
    const PLATE: u32 = 0x8000_0E24;
    const HELM: u32 = 0x8000_0E25;
    const DAGGER: u32 = 0x8000_0E26;
    const VENDOR: u32 = 0x8000_0E30;
    const STOCK_TAPER: u32 = 0x8000_0E31;
    let mut files = Files::default();
    files
        .write(
            INVENTORY,
            "vendors/Tester the Shopkeeper.utl",
            utl(
                &[
                    rule("Junk", 3, None, &[(7, &["1"])]),
                    rule("Tapers", 10, Some(50), &[(1, &["Prismatic Taper", "1"])]),
                ],
                "",
            )
            .as_bytes(),
        )
        .expect("in memory");
    // A plugin of the test's own, taking a piece of gear off when typed to.
    let hands = Package {
        origin: "hands".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.hands\"\nname = \"Hands\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n[permissions]\n\"act.interactive\" = \"Takes gear off when typed to.\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                format!(
                    "commands.add(\"takeoff\", \"\", function() task.spawn(function() print(pawait(items.unwield({HELM}))) end) end)\n"
                )
                .into_bytes(),
            ),
        ]
        .into(),
    };
    let storage = SharedStorage(Rc::default(), files.clone());
    let mut run = PluginRun::new().with_files(Box::new(files.clone()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(hands);
    let taper = |id: u32, n: u16| ScriptedObject {
        stack: Some(n),
        max_stack: Some(100),
        value: 5,
        ..held(id, "Prismatic Taper", item_type::SPELL_COMPONENTS)
    };
    let mut run = inventory_run(
        run,
        &storage,
        "Alice",
        vec![
            taper(TAPER_A, 10),
            taper(TAPER_B, 20),
            held(SIDE, "Backpack", item_type::CONTAINER),
            ScriptedObject {
                locations: Some(0x0000_0200),
                worn: true,
                ..held(PLATE, "Breastplate", item_type::ARMOR)
            },
            ScriptedObject {
                locations: Some(0x0000_0001),
                worn: true,
                ..held(HELM, "Helm", item_type::ARMOR)
            },
            ScriptedObject {
                value: 50,
                ..held(DAGGER, "Rusty Dagger", item_type::MELEE_WEAPON)
            },
            ScriptedObject {
                id: VENDOR,
                name: "Tester the Shopkeeper".into(),
                obj_type: item_type::CREATURE,
                place: Some((START_NS, START_EW + 0.5 / 240.0)),
                vendor: Some(ScriptedVendor {
                    buys: item_type::MELEE_WEAPON,
                    ..Default::default()
                }),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                value: 5,
                max_stack: Some(1000),
                ..inside(
                    STOCK_TAPER,
                    "Prismatic Taper",
                    item_type::SPELL_COMPONENTS,
                    VENDOR,
                )
            },
        ],
    );
    run.advance(1.0);
    let tapers = |run: &PluginRun| {
        run.held_items()
            .into_iter()
            .filter(|(_, name, _)| name == "Prismatic Taper")
            .map(|(id, _, n)| (id, n))
            .collect::<Vec<_>>()
    };
    run.type_line("/inv stack");
    run.advance(3.0);
    assert_eq!(
        tapers(&run),
        [(TAPER_B, 30)],
        "{:#?}",
        run.console(INVENTORY)
    );
    run.type_line("/inv set PackRules Taper=2");
    run.type_line("/inv pack");
    run.advance(3.0);
    assert_eq!(
        run.container_of(TAPER_B),
        Some(SIDE),
        "{:#?}",
        run.console(INVENTORY)
    );
    // Gear: kept while worn, a piece taken off, put on again.
    run.type_line("/inv gear save fight");
    run.type_line("/takeoff");
    run.advance(2.0);
    assert_eq!(run.container_of(HELM), Some(SCRIPTED_PLAYER));
    run.type_line("/inv gear wear fight");
    run.advance(3.0);
    let lines = said(&run);
    assert!(
        lines.iter().any(|l| l == "set fight: 2 items"),
        "{lines:#?}"
    );
    assert!(
        lines.iter().any(|l| l == "set fight: 1 put on"),
        "{lines:#?}"
    );
    assert!(
        run.sent()
            .iter()
            .any(|l| l == &format!("wield {HELM:#x} 0x1")),
        "{:?}",
        run.sent()
    );
    // Trading by the vendor's own profile, as its wares show.
    run.set_coins(1000);
    run.type_line("/inv set AutoTrade on");
    run.player_uses(VENDOR);
    run.advance(6.0);
    assert!(
        run.sent()
            .contains(&format!("vendor_sell {VENDOR:#x} {DAGGER:#x}")),
        "the dagger sold, nothing else: {:?}",
        run.sent()
    );
    assert!(!run.held_items().iter().any(|(id, _, _)| *id == DAGGER));
    let held_tapers: u32 = tapers(&run).iter().map(|(_, n)| n).sum();
    assert_eq!(held_tapers, 50, "{:#?}", run.console(INVENTORY));
    let lines = said(&run);
    assert!(
        lines.iter().any(|l| l.starts_with(
            "traded with Tester the Shopkeeper: sold 1 items, bought 20 Prismatic Taper"
        )),
        "{lines:#?}"
    );
    no_errors(&run);
    note_asserted(
        "plugins.samples.the-inventory-stacks-packs-puts-gear-on-again-and-trades-by-a-vendors-profile",
    );
}

/// The suit builder, as SuitBuilder builds one: from two characters' logged gear, the best suit
/// for the second by the spells and the set asked for. Three pieces of the set (the helm and
/// breastplate of the first character, the gauntlets of the second) with the rings' Legendary
/// Strength and Minor Invulnerability beat the hauberk's Major Invulnerability and its armor
/// (it covers the breastplate's places and the upper arms, so not both); the bracelet attuned to
/// the first character, and the leggings that take a higher level than the second has, are left
/// out. With the hauberk locked, it is in the suit; the pieces the second character holds are put
/// on, and the rest said to be held by the first.
fn the_suit_builder_finds_the_best_suit_across_characters_with_its_locks() {
    const HELM: u32 = 0x8000_0F01;
    const PLATE: u32 = 0x8000_0F02;
    const HAUBERK: u32 = 0x8000_0F03;
    const GOLD: u32 = 0x8000_0F04;
    const SILVER: u32 = 0x8000_0F05;
    const BRACELET: u32 = 0x8000_0F06;
    const GAUNTLETS: u32 = 0x8000_0F11;
    const LEGGINGS: u32 = 0x8000_0F12;
    let spells = [
        (4101, "Epic Strength", 4),
        (4102, "Major Invulnerability", 4),
        (4103, "Legendary Strength", 4),
        (4104, "Minor Invulnerability", 4),
        (4105, "Epic Invulnerability", 4),
    ];
    let gear = |id: u32,
                name: &str,
                obj_type: u32,
                locations: u32,
                ints: &[(u32, i32)],
                spells: &[u32]| {
        ScriptedObject {
            locations: Some(locations),
            ints: ints.to_vec(),
            spells: spells.to_vec(),
            ..held(id, name, obj_type)
        }
    };
    let storage = SharedStorage::default();
    let mut alice = inventory_run(
        PluginRun::new().with_spells(&spells, false),
        &storage,
        "Alice",
        vec![
            gear(
                HELM,
                "Defender Helm",
                item_type::ARMOR,
                0x1,
                &[(28, 500), (265, 16)],
                &[4101],
            ),
            gear(
                PLATE,
                "Defender Breastplate",
                item_type::ARMOR,
                0x600,
                &[(28, 500), (265, 16), (370, 1)],
                &[],
            ),
            gear(
                HAUBERK,
                "Plain Hauberk",
                item_type::ARMOR,
                0xE00,
                &[(28, 900)],
                &[4102],
            ),
            gear(
                GOLD,
                "Gold Ring",
                item_type::JEWELRY,
                0xC_0000,
                &[(374, 2)],
                &[4103],
            ),
            gear(
                SILVER,
                "Silver Ring",
                item_type::JEWELRY,
                0xC_0000,
                &[],
                &[4104],
            ),
            gear(
                BRACELET,
                "Bound Bracelet",
                item_type::JEWELRY,
                0x3_0000,
                &[(114, 1)],
                &[4105],
            ),
        ],
    );
    alice.advance(12.0);
    no_errors(&alice);
    alice.unload(INVENTORY);

    let mut bob = inventory_run(
        PluginRun::new().with_spells(&spells, false),
        &storage,
        "Bob",
        vec![
            gear(
                GAUNTLETS,
                "Defender Gauntlets",
                item_type::ARMOR,
                0x20,
                &[(28, 400), (265, 16)],
                &[],
            ),
            gear(
                LEGGINGS,
                "Heavy Leggings",
                item_type::ARMOR,
                0x6000,
                &[(28, 600), (158, 7), (160, 200)],
                &[],
            ),
        ],
    );
    bob.set_player_int(25, 100);
    bob.advance(10.0);
    let build = |run: &mut PluginRun| {
        let from = said(run).len();
        run.type_line("/inv suit");
        run.advance(3.0);
        said(run)[from..].to_vec()
    };
    bob.type_line("/inv set SuitSpells Strength, Invulnerability");
    bob.type_line("/inv set SuitSet Defender");
    let lines = build(&mut bob);
    assert!(
        lines[0].starts_with("6 pieces from 2 characters; "),
        "{lines:#?}"
    );
    assert_eq!(
        lines[1..],
        [
            "best: 3 of Defender's; Minor Invulnerability, Legendary Strength; ratings 3; armor 1900",
            "  Head: Defender Helm (Alice)",
            "  Chest, Abdomen: Defender Breastplate (Alice)",
            "  Hands: Defender Gauntlets (Bob)",
            "  Left finger: Gold Ring (Alice)",
            "  Right finger: Silver Ring (Alice)",
        ],
        "{lines:#?}"
    );
    // The hauberk locked into every suit.
    let from = said(&bob).len();
    bob.type_line("/inv suit lock hauberk");
    bob.advance(0.5);
    assert_eq!(
        said(&bob)[from..],
        ["locked Plain Hauberk (Alice) into every suit"]
    );
    let lines = build(&mut bob);
    assert_eq!(
        lines[1..3],
        [
            "best: 2 of Defender's; Major Invulnerability, Legendary Strength; ratings 2; armor 3600",
            "  Chest, Abdomen, Upper arms: Plain Hauberk (Alice)",
        ],
        "{lines:#?}"
    );
    let from = said(&bob).len();
    bob.type_line("/inv suit wear");
    bob.advance(3.0);
    let lines = said(&bob)[from..].to_vec();
    assert_eq!(
        lines,
        ["suit 1: 1 put on; held by others: Plain Hauberk (Alice), Defender Helm (Alice), Gold Ring (Alice), Silver Ring (Alice)"],
    );
    assert!(
        bob.sent()
            .iter()
            .any(|l| l.starts_with(&format!("wield {GAUNTLETS:#x}"))),
        "{:?}",
        bob.sent()
    );
    no_errors(&bob);
    note_asserted(
        "plugins.samples.the-suit-builder-finds-the-best-suit-across-characters-with-its-locks",
    );
}

const WORLD: &str = "Testland";
const MAIN_PACK: u32 = item_type::MISC;

/// The file the plugin keeps a character in: small letters and digits as they are, every other
/// byte `_xx`, the character's name without its capitals.
fn file_of(world: &str, name: &str) -> String {
    let safe = |s: &str| {
        s.bytes()
            .map(|b| {
                if b.is_ascii_lowercase() || b.is_ascii_digit() {
                    char::from(b).to_string()
                } else {
                    format!("_{b:02x}")
                }
            })
            .collect::<String>()
    };
    format!(
        "characters/w-{}/c-{}.txt",
        safe(world),
        safe(&name.to_ascii_lowercase())
    )
}

/// A file of the plugin's format, holding items of these names.
fn list_file(name: &str, world: &str, at: u64, items: &[&str]) -> String {
    let mut text = format!("dereth-inventory 1\n{name}\n{world}\n{at}\n\n0\n");
    for (i, item) in items.iter().enumerate() {
        // Nineteen fields and eight ratings.
        text.push_str(&format!("{i}\t{item}{}\n", "\t".repeat(25)));
    }
    text.push_str(&format!("end\t{}\n", items.len()));
    text
}

fn thing(id: u32, name: &str) -> ScriptedObject {
    held(id, name, MAIN_PACK)
}

fn gear_piece(id: u32, name: &str) -> ScriptedObject {
    ScriptedObject {
        locations: Some(0x0000_0001),
        ..held(id, name, item_type::ARMOR)
    }
}

/// A client of `character` in `world`, on the bus when one is given, run long enough to record.
fn client_in(
    world: &str,
    storage: &SharedStorage,
    bus: Option<&LocalBus>,
    character: &str,
    objects: Vec<ScriptedObject>,
) -> PluginRun {
    let mut run = PluginRun::new().with_world_name(world);
    if let Some(bus) = bus {
        run = run.with_peers(Box::new(bus.endpoint()));
    }
    let mut run = inventory_run(run, storage, character, objects);
    run.advance(8.0);
    run
}

fn client(
    storage: &SharedStorage,
    bus: Option<&LocalBus>,
    character: &str,
    objects: Vec<ScriptedObject>,
) -> PluginRun {
    client_in(WORLD, storage, bus, character, objects)
}

/// What the plugin says to a typed line.
fn told(run: &mut PluginRun, line: &str) -> Vec<String> {
    let from = said(run).len();
    run.type_line(line);
    run.advance(1.0);
    said(run)[from..].to_vec()
}

/// The names `/inv chars` lists, with each one's count of items.
fn chars(run: &mut PluginRun) -> Vec<String> {
    // The scripted character's level is 0.
    told(run, "/inv chars")
        .into_iter()
        .map(|l| l.trim_end_matches(", level 0").to_owned())
        .collect()
}

fn appraisals(run: &PluginRun) -> usize {
    run.sent()
        .iter()
        .filter(|l| l.starts_with("appraise "))
        .count()
}

/// Behaviour: none (two clients open together keep each other's lists).
#[test]
fn two_clients_open_together_keep_and_see_each_others_lists() {
    let storage = SharedStorage::default();
    let bus = LocalBus::new();
    let mut alice = client(
        &storage,
        Some(&bus),
        "Alice",
        vec![thing(0x8000_1001, "Apple")],
    );
    let mut bob = client(
        &storage,
        Some(&bus),
        "Bob",
        vec![thing(0x8000_1002, "Bread")],
    );
    alice.advance(1.0);
    let both = ["Alice: 1 items", "Bob: 1 items"];
    assert_eq!(chars(&mut alice), both);
    assert_eq!(chars(&mut bob), both);
    // A change in one is heard by the other.
    alice.spawn(vec![thing(0x8000_1003, "Cheese")]);
    alice.advance(8.0);
    bob.advance(1.0);
    assert_eq!(
        told(&mut bob, "/inv find cheese"),
        ["1 found", "Alice: Cheese (main pack)"]
    );
    bob.spawn(vec![thing(0x8000_1005, "Fig")]);
    bob.advance(8.0);
    alice.advance(1.0);
    let now = ["Alice: 2 items", "Bob: 2 items"];
    assert_eq!(chars(&mut alice), now);
    assert_eq!(chars(&mut bob), now);
    // Logged out and back in, neither is lost.
    alice.unload(INVENTORY);
    bob.spawn(vec![thing(0x8000_1004, "Date")]);
    bob.advance(8.0);
    bob.unload(INVENTORY);
    let mut alice = client(
        &storage,
        Some(&bus),
        "Alice",
        vec![thing(0x8000_1001, "Apple")],
    );
    let now = ["Alice: 1 items", "Bob: 3 items"];
    assert_eq!(chars(&mut alice), now);
    no_errors(&alice);
    // Each client wrote only its own file.
    assert_eq!(
        storage.1.paths(),
        [file_of(WORLD, "Alice"), file_of(WORLD, "Bob")]
    );
}

/// Behaviour: none (without messages, the files are read again on Refresh).
#[test]
fn without_messages_a_change_shows_on_refresh() {
    let storage = SharedStorage::default();
    let mut alice = client(&storage, None, "Alice", vec![thing(0x8000_1011, "Apple")]);
    let mut bob = client(&storage, None, "Bob", vec![]);
    alice.spawn(vec![thing(0x8000_1012, "Cheese")]);
    alice.advance(8.0);
    assert_eq!(told(&mut bob, "/inv find cheese"), ["0 found"]);
    assert_eq!(told(&mut bob, "/inv refresh"), ["2 characters logged"]);
    assert_eq!(told(&mut bob, "/inv find cheese")[0], "1 found");
    alice.spawn(vec![thing(0x8000_1013, "Date")]);
    alice.advance(8.0);
    bob.type_line("/inv");
    bob.advance(0.5);
    bob.click(INVENTORY, "main.reread");
    bob.advance(1.0);
    assert_eq!(told(&mut bob, "/inv find date")[0], "1 found");
    // Opening the window reads them too.
    alice.spawn(vec![thing(0x8000_1014, "Elderberry")]);
    alice.advance(8.0);
    bob.type_line("/inv");
    bob.advance(1.0);
    assert_eq!(told(&mut bob, "/inv find elderberry")[0], "1 found");
    no_errors(&bob);
}

/// Behaviour: none (the lists of the world store move into files once, the newer copy winning).
#[test]
fn the_old_store_moves_into_files_and_a_newer_file_wins() {
    let storage = SharedStorage::default();
    let entry =
        |name: &str, at: u32| format!(r#"{{"name":"{name}","level":5,"items":1,"at":{at}}}"#);
    let record = |name: &str, at: u32, item: &str| {
        format!(
            r#""inv:{}":{{"name":"{name}","at":{at},"level":5,"items":[{{"id":7,"n":"{item}","k":1,"w":1,"ap":true,"al":10,"r":{{"dmg":2}},"sp":["Epic Strength"],"rq":{{"t":7,"d":50}},"v":1500}}]}}"#,
            name.to_lowercase()
        )
    };
    let old = format!(
        r#"{{"inv_characters":[{},{},{}],{},{},{}}}"#,
        entry("Old One", 1000),
        entry("Old Two", 1000),
        entry("Old Three", 1000),
        record("Old One", 1000, "Ancient Helm"),
        record("Old Two", 1000, "Stale Boots"),
        record("Old Three", 1000, "Stored Gloves"),
    );
    storage
        .0
        .borrow_mut()
        .save(INVENTORY, &format!("world:{WORLD}"), &old);
    storage.1.put(
        &file_of(WORLD, "Old Two"),
        &list_file("Old Two", WORLD, 2000, &["Fresh Boots"]),
    );
    storage.1.put(
        &file_of(WORLD, "Old Three"),
        &list_file("Old Three", WORLD, 500, &["Older Gloves"]),
    );
    let bus = LocalBus::new();
    let mut alice = inventory_run(
        PluginRun::new()
            .with_world_name(WORLD)
            .with_peers(Box::new(bus.endpoint())),
        &storage,
        "Alice",
        vec![],
    );
    let mut bob = inventory_run(
        PluginRun::new()
            .with_world_name(WORLD)
            .with_peers(Box::new(bus.endpoint())),
        &storage,
        "Bob",
        vec![],
    );
    for _ in 0..16 {
        alice.advance(0.5);
        bob.advance(0.5);
    }
    let all = [
        "Alice: 0 items",
        "Bob: 0 items",
        "Old One: 1 items, level 5",
        "Old Three: 1 items, level 5",
        "Old Two: 1 items",
    ];
    assert_eq!(chars(&mut alice), all);
    assert_eq!(chars(&mut bob), all);
    assert_eq!(
        told(&mut bob, "/inv info ancient helm"),
        ["Old One: Ancient Helm: AL 10; Epic Strength; Dmg 2; Wield: level 50; Value 1,500"]
    );
    assert_eq!(
        told(&mut bob, "/inv find boots")[1],
        "Old Two: Fresh Boots (main pack)"
    );
    assert_eq!(
        told(&mut bob, "/inv find gloves")[1],
        "Old Three: Stored Gloves (main pack)"
    );
    // The store is left as it was.
    assert_eq!(
        storage
            .0
            .borrow_mut()
            .load(INVENTORY, &format!("world:{WORLD}")),
        Some(old)
    );
    no_errors(&alice);
    no_errors(&bob);
}

/// Behaviour: none (a damaged file leaves the others and the last good copy).
#[test]
fn a_damaged_file_affects_no_other_character() {
    let storage = SharedStorage::default();
    let good = list_file("Good", WORLD, 100, &["Lamp"]);
    let cut = list_file("Cut", WORLD, 100, &["Rope"]);
    storage.1.put(&file_of(WORLD, "Good"), &good);
    storage.1.put(&file_of(WORLD, "Cut"), &cut[..cut.len() - 3]);
    storage.1.put(&file_of(WORLD, "Empty"), "");
    storage.1.put(
        &file_of(WORLD, "Future"),
        &list_file("Future", WORLD, 100, &["Orb"]).replace("inventory 1", "inventory 9"),
    );
    let mut alice = client(&storage, None, "Alice", vec![]);
    alice.advance(3.0);
    assert_eq!(chars(&mut alice), ["Alice: 0 items", "Good: 1 items"]);
    assert_eq!(
        storage.1.text(&file_of(WORLD, "Cut")).as_deref(),
        Some(&cut[..cut.len() - 3])
    );
    // A file half written after it was read keeps what was read; written whole, it is taken.
    storage.1.put(&file_of(WORLD, "Good"), &good[..20]);
    alice.type_line("/inv refresh");
    alice.advance(3.0);
    assert_eq!(chars(&mut alice), ["Alice: 0 items", "Good: 1 items"]);
    storage.1.put(&file_of(WORLD, "Cut"), &cut);
    alice.type_line("/inv refresh");
    alice.advance(3.0);
    assert_eq!(
        chars(&mut alice),
        ["Alice: 0 items", "Cut: 1 items", "Good: 1 items"]
    );
    no_errors(&alice);
}

/// Behaviour: none (a write that fails is logged and the list kept in memory).
#[test]
fn a_failed_write_is_logged_and_the_list_kept() {
    let storage = SharedStorage::default();
    storage.1 .0.borrow_mut().refuse = true;
    let mut alice = client(&storage, None, "Alice", vec![thing(0x8000_1021, "Apple")]);
    assert!(
        said(&alice)
            .iter()
            .any(|l| l.starts_with("could not save the list of Alice: ")),
        "{:#?}",
        said(&alice)
    );
    alice.type_line("/inv refresh");
    alice.advance(2.0);
    assert_eq!(chars(&mut alice), ["Alice: 1 items"]);
    no_errors(&alice);
}

/// Behaviour: none (a forgotten character is gone everywhere until it enters the world again).
#[test]
fn a_forgotten_character_is_gone_until_it_logs_in_again() {
    let storage = SharedStorage::default();
    let bus = LocalBus::new();
    let mut alice = client(
        &storage,
        Some(&bus),
        "Alice",
        vec![thing(0x8000_1031, "Apple")],
    );
    let mut bob = client(&storage, Some(&bus), "Bob", vec![]);
    assert_eq!(told(&mut bob, "/inv forget alice"), ["forgot alice"]);
    assert_eq!(chars(&mut bob), ["Bob: 0 items"]);
    assert_eq!(told(&mut bob, "/inv forget alice"), ["no log of alice"]);
    alice.advance(1.0);
    assert_eq!(chars(&mut alice), ["Bob: 0 items"]);
    // A change in the forgotten character's own client does not bring it back.
    alice.spawn(vec![thing(0x8000_1032, "Cheese")]);
    alice.advance(8.0);
    bob.advance(1.0);
    assert_eq!(chars(&mut bob), ["Bob: 0 items"]);
    alice.unload(INVENTORY);
    let alice = client(
        &storage,
        Some(&bus),
        "Alice",
        vec![thing(0x8000_1031, "Apple")],
    );
    bob.advance(1.0);
    assert_eq!(chars(&mut bob), ["Alice: 1 items", "Bob: 0 items"]);
    no_errors(&alice);
    no_errors(&bob);
}

/// Behaviour: none (odd names make distinct, valid file names, and worlds stay apart).
#[test]
fn odd_names_and_two_worlds_stay_apart() {
    let storage = SharedStorage::default();
    let names = [
        "O'Brien the Bold",
        "Ann-Marie",
        "Ann Marie",
        "+Admin",
        "McDUFF",
        "CON",
        "Nul",
    ];
    for (i, name) in names.iter().enumerate() {
        let id = 0x8000_1100 + u32::try_from(i).expect("small");
        client(&storage, None, name, vec![thing(id, "Token")]).unload(INVENTORY);
    }
    let paths = storage.1.paths();
    assert_eq!(paths.len(), names.len(), "{paths:?}");
    for name in names {
        assert!(paths.contains(&file_of(WORLD, name)), "{name}: {paths:?}");
    }
    let mut viewer = client(&storage, None, "Zed", vec![]);
    let mut expect: Vec<String> = names
        .iter()
        .chain(&["Zed"])
        .map(|n| format!("{n}: {} items", u8::from(*n != "Zed")))
        .collect();
    expect.sort();
    assert_eq!(chars(&mut viewer), expect);
    // One name on two worlds, and worlds that differ only in capitals.
    for (world, item) in [("Alpha", "Sun"), ("Beta", "Moon"), ("alpha", "Star")] {
        client_in(
            world,
            &storage,
            None,
            "Twin",
            vec![thing(0x8000_1200, item)],
        )
        .unload(INVENTORY);
    }
    for (world, item) in [("Alpha", "Sun"), ("Beta", "Moon"), ("alpha", "Star")] {
        let mut run = client_in(
            world,
            &storage,
            None,
            "Twin",
            vec![thing(0x8000_1200, item)],
        );
        assert_eq!(chars(&mut run), ["Twin: 1 items"], "{world}");
        assert_eq!(
            told(&mut run, "/inv find sun")[0] == "1 found",
            item == "Sun"
        );
        no_errors(&run);
    }
}

/// Behaviour: none (with Auto scan off nothing is recorded, appraised, written or told).
#[test]
fn auto_scan_off_records_nothing_until_asked() {
    let storage = SharedStorage::default();
    let bus = LocalBus::new();
    let mut spy = bus.endpoint();
    let taper = |id: u32| ScriptedObject {
        stack: Some(10),
        max_stack: Some(100),
        ..held(id, "Prismatic Taper", item_type::SPELL_COMPONENTS)
    };
    // A plugin of the test's own, appraising an item when typed to.
    let assess = Package {
        origin: "assess".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.assess\"\nname = \"Assess\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n[permissions]\n\"act.interactive\" = \"Appraises when typed to.\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                b"commands.add(\"assess\", \"\", function() task.spawn(function() pawait(act.appraise(0x80001042)) end) end)\n"
                    .to_vec(),
            ),
        ]
        .into(),
    };
    let mut run = PluginRun::new()
        .with_world_name(WORLD)
        .with_peers(Box::new(bus.endpoint()));
    run.load(assess);
    let mut alice = inventory_run(
        run,
        &storage,
        "Alice",
        vec![
            thing(0x8000_1041, "Apple"),
            taper(0x8000_1046),
            taper(0x8000_1047),
        ],
    );
    alice.advance(8.0);
    assert_eq!(told(&mut alice, "/inv auto off"), ["Auto scan: Off"]);
    spy.receive();
    let writes = storage.1.writes();
    let asked = appraisals(&alice);
    alice.spawn(vec![
        gear_piece(0x8000_1042, "Loot Helm"),
        thing(0x8000_1043, "Cheese"),
    ]);
    // Stacking works as before, and takes an item away.
    alice.type_line("/inv stack");
    alice.type_line("/assess");
    alice.advance(70.0);
    assert_eq!(appraisals(&alice), asked + 1);
    assert_eq!(alice.held_items().len(), 4, "{:?}", alice.held_items());
    let asked = appraisals(&alice);
    assert_eq!(storage.1.writes(), writes);
    assert_eq!(appraisals(&alice), asked);
    assert_eq!(spy.receive(), []);
    // The last list stays searchable.
    assert_eq!(told(&mut alice, "/inv find apple")[0], "1 found");
    // Kept across a reload.
    alice.unload(INVENTORY);
    let objects = || {
        vec![
            gear_piece(0x8000_1042, "Loot Helm"),
            gear_piece(0x8000_1044, "Loot Cap"),
            thing(0x8000_1043, "Cheese"),
        ]
    };
    let mut alice = client(&storage, Some(&bus), "Alice", objects());
    alice.advance(8.0);
    assert_eq!(storage.1.writes(), writes);
    assert_eq!(appraisals(&alice), 0);
    assert_eq!(spy.receive(), []);
    // Scan now appraises, writes once and says how many.
    let lines = told(&mut alice, "/inv scan");
    alice.advance(8.0);
    assert_eq!(appraisals(&alice), 2, "{lines:#?}");
    assert_eq!(storage.1.writes(), writes + 1);
    assert_eq!(spy.receive().len(), 1);
    assert!(said(&alice).iter().any(|l| l == "logged Alice: 3 items"));
    // Scan now writes even when nothing changed.
    alice.type_line("/inv");
    alice.advance(1.0);
    alice.click(INVENTORY, "main.scan");
    alice.advance(3.0);
    assert_eq!(storage.1.writes(), writes + 2);
    // Turned back on, the current items are recorded at once.
    alice.spawn(vec![thing(0x8000_1045, "Date")]);
    alice.advance(8.0);
    assert_eq!(storage.1.writes(), writes + 2);
    assert_eq!(
        told(&mut alice, "/inv auto"),
        ["Auto scan: On", "logged Alice: 4 items"]
    );
    assert_eq!(storage.1.writes(), writes + 3);
    no_errors(&alice);
}

/// Behaviour: none (turning Auto scan off drops a scan half done).
#[test]
fn turning_auto_scan_off_drops_a_scan_half_done() {
    let storage = SharedStorage::default();
    let mut alice = client(&storage, None, "Alice", vec![]);
    assert_eq!(told(&mut alice, "/inv auto off"), ["Auto scan: Off"]);
    let writes = storage.1.writes();
    alice.spawn(
        (0..12)
            .map(|i| gear_piece(0x8000_1060 + i, "Helm"))
            .collect(),
    );
    alice.type_line("/inv scan");
    alice.advance(1.0);
    let asked = appraisals(&alice);
    assert!((1..12).contains(&asked), "{asked}");
    alice.type_line("/inv auto off");
    alice.advance(10.0);
    assert_eq!(appraisals(&alice), asked);
    assert_eq!(storage.1.writes(), writes);
    no_errors(&alice);
}

/// Behaviour: none (a batch of appraisals is written once when it is done).
#[test]
fn a_batch_of_appraisals_is_written_once() {
    let storage = SharedStorage::default();
    let mut alice = client(&storage, None, "Alice", vec![]);
    let writes = storage.1.writes();
    alice.spawn(
        (0..40)
            .map(|i| gear_piece(0x8000_1080 + i, "Helm"))
            .collect(),
    );
    alice.advance(9.0);
    assert!(appraisals(&alice) < 40);
    assert_eq!(storage.1.writes(), writes);
    alice.advance(12.0);
    assert_eq!(appraisals(&alice), 40);
    assert_eq!(storage.1.writes(), writes + 1);
    // One long enough is written as it goes, never twice within a minute.
    let writes = storage.1.writes();
    alice.spawn(
        (0..300)
            .map(|i| gear_piece(0x8000_2000 + i, "Cap"))
            .collect(),
    );
    let (mut at, mut seen) = (Vec::new(), writes);
    for second in 0..220 {
        alice.advance(1.0);
        if storage.1.writes() > seen {
            seen = storage.1.writes();
            if appraisals(&alice) < 340 {
                at.push(second);
            }
        }
    }
    assert_eq!(appraisals(&alice), 340);
    assert!(!at.is_empty(), "written while it goes");
    assert!(at.windows(2).all(|w| w[1] - w[0] >= 59), "{at:?}");
    no_errors(&alice);
}

/// Behaviour: none (a list that is as it was is not written again).
#[test]
fn an_unchanged_list_is_not_written_again() {
    let storage = SharedStorage::default();
    let objects = || vec![thing(0x8000_1091, "Apple")];
    client(&storage, None, "Alice", objects()).unload(INVENTORY);
    let writes = storage.1.writes();
    let mut alice = client(&storage, None, "Alice", objects());
    alice.advance(8.0);
    assert_eq!(storage.1.writes(), writes);
    assert_eq!(chars(&mut alice), ["Alice: 1 items"]);
    no_errors(&alice);
}
