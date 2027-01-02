//! The Navigator sample's corpse list: where each character on this computer left its corpse,
//! and which are still there. Each runs the sample from `dereth/plugins/navigator` in a scripted
//! world, two clients sharing one data folder where two characters are needed.

use dereth_client_net::client_session::SessionEvent;
use dereth_plugin_api::HostCapability;
use dereth_plugin_host::PluginFiles;
use dereth_protocol::comms::CommunicationTextboxString;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{
    read_package, ui_event, PluginRun, ScriptedObject, SharedFiles, START_EW, START_NS,
};
use dereth_testkit::scripted_travel::ScriptedPortal;

dereth_testkit::scenarios! {
    scenario_the_navigator_lists_the_corpses_outdoors_and_in_a_dungeon => the_navigator_lists_the_corpses_outdoors_and_in_a_dungeon ["plugins.samples.the-navigator-lists-where-the-character-left-its-corpses"],
    scenario_a_death_heard_after_the_lifestone_is_listed_where_the_character_fell => a_death_heard_after_the_lifestone_is_listed_where_the_character_fell ["plugins.samples.the-navigator-lists-where-the-character-left-its-corpses"],
    scenario_a_death_that_drops_nothing_is_not_listed_and_five_are_kept => a_death_that_drops_nothing_is_not_listed_and_five_are_kept ["plugins.samples.the-navigator-lists-where-the-character-left-its-corpses"],
    scenario_characters_see_each_others_corpses_and_recover_them => characters_see_each_others_corpses_and_recover_them ["plugins.samples.the-navigators-corpses-are-seen-and-recovered-by-every-character-on-the-computer"],
    scenario_an_emptied_corpse_leaves_the_other_listed_and_a_partly_emptied_one_says_so => an_emptied_corpse_leaves_the_other_listed_and_a_partly_emptied_one_says_so ["plugins.samples.the-navigator-takes-a-corpse-off-the-list-once-it-is-done-with"],
    scenario_a_corpse_past_its_time_or_not_where_it_fell_is_taken_off_the_list => a_corpse_past_its_time_or_not_where_it_fell_is_taken_off_the_list ["plugins.samples.the-navigator-takes-a-corpse-off-the-list-once-it-is-done-with"],
    scenario_the_corpses_are_kept_across_a_restart_for_their_world_and_a_broken_file_is_passed_over => the_corpses_are_kept_across_a_restart_for_their_world_and_a_broken_file_is_passed_over ["plugins.samples.the-navigators-corpses-are-seen-and-recovered-by-every-character-on-the-computer"],
    scenario_the_corpses_need_no_map_and_no_journeys => the_corpses_need_no_map_and_no_journeys ["plugins.samples.the-navigator-lists-where-the-character-left-its-corpses"],
}

const ID: &str = "network.dereth.navigator";
const NOW: i64 = 1_800_000_000;
const RETAINED: &str = "You have retained all your items. You do not need to recover your corpse!";
const BODY: u32 = 0x8000_6000;

fn north(meters: f64) -> f64 {
    START_NS + meters / 240.0
}

fn start(
    mut run: PluginRun,
    files: &SharedFiles,
    world: &str,
    name: &str,
    id: u32,
    time: i64,
) -> PluginRun {
    run = run
        .with_files(Box::new(files.clone()))
        .with_world_name(world)
        .with_player_id(id);
    run.load(read_package(
        &dereth_testkit::conformance::workspace_root().join("dereth/plugins/navigator"),
    ));
    run.scripted_world(name, Vec::new());
    run.set_unix_time(time);
    // Level 40: a corpse lasts 200 minutes.
    run.set_player_int(25, 40);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.advance(1.0);
    run
}

fn client(files: &SharedFiles, name: &str, id: u32) -> PluginRun {
    start(PluginRun::new(), files, "Here", name, id, NOW)
}

fn alice(files: &SharedFiles) -> PluginRun {
    client(files, "Alice", 0x5000_0001)
}

fn bob(files: &SharedFiles) -> PluginRun {
    client(files, "Bob", 0x5000_0002)
}

/// The character dies where it stands and, a moment later, is at the lifestone, alive.
fn die(run: &mut PluginRun) {
    run.set_vitals((0, 100), (100, 100), (100, 100));
    run.die();
    run.advance(1.0);
    run.teleport(north(-2000.0), START_EW);
    run.set_vitals((50, 100), (100, 100), (100, 100));
    run.advance(4.0);
}

fn die_at(run: &mut PluginRun, meters: f64) {
    run.teleport(north(meters), START_EW);
    run.advance(1.0);
    die(run);
}

fn told(run: &mut PluginRun, line: &str) -> Vec<String> {
    let from = run.printed().len();
    run.type_line(line);
    run.advance(0.5);
    run.printed()
        .into_iter()
        .skip(from)
        .map(|l| l.trim_start_matches("[Nav] ").to_owned())
        .collect()
}

/// The corpses `/corpses` lists, headings aside.
fn listed(run: &mut PluginRun) -> Vec<String> {
    told(run, "/corpses")
        .into_iter()
        .filter(|l| l.starts_with(' '))
        .map(|l| l.trim_start().to_owned())
        .collect()
}

/// A corpse of `owner` lying `meters` north of the start, holding `items` things.
fn body(id: u32, owner: &str, meters: f64, items: u32) -> Vec<ScriptedObject> {
    let mut out = vec![ScriptedObject {
        id,
        name: format!("Corpse of {owner}"),
        obj_type: item_type::CONTAINER,
        bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
        place: Some((north(meters), START_EW)),
        ..ScriptedObject::default()
    }];
    for i in 1..=items {
        out.push(ScriptedObject {
            id: id + i,
            name: "Boots".into(),
            obj_type: item_type::ARMOR,
            container: Some(id),
            ..ScriptedObject::default()
        });
    }
    out
}

fn no_errors(run: &PluginRun) {
    let console = run.console(ID);
    assert!(!console.iter().any(|l| l.contains("error")), "{console:#?}");
}

fn portals() -> Vec<ScriptedPortal> {
    vec![ScriptedPortal {
        name: "Drudge Hideout".into(),
        class: 2068,
        at: dereth_plugin_host::places::from_coords(START_NS, START_EW + 0.05, 0.0)
            .expect("on the map"),
        to: in_the_dungeon(10.0),
        source: dereth_navigation::EdgeSource::Published,
        refuses: false,
    }]
}

fn in_the_dungeon(x: f64) -> dereth_primitives::Position {
    dereth_plugin_host::places::from_value(
        &dereth_plugin_api::Value::map()
            .with("cell", 0x019E_0114_u32)
            .with("x", x)
            .with("y", -40.0)
            .with("z", 0.0),
    )
    .expect("a cell place")
}

/// Each death is listed with where, how long ago and how long is left, a dungeon by the name its
/// portals give it; a number makes that corpse the destination, marked on the map, and the
/// window has a Corpses section only while there is one.
fn the_navigator_lists_the_corpses_outdoors_and_in_a_dungeon() {
    let files = SharedFiles::default();
    let mut run = alice(&files);
    run.scripted_portals(&portals(), Vec::new());
    assert_eq!(told(&mut run, "/corpses"), ["No corpses."]);
    run.type_line("/nav");
    assert!(!run.ui_dump().contains("Corpses"), "{}", run.ui_dump());

    let from = run.printed().len();
    die(&mut run);
    assert!(
        run.printed()[from..]
            .iter()
            .any(|l| l == "[Nav] Your corpse is at 42.2N 33.8E. /corpses lists your corpses."),
        "{:?}",
        run.printed()
    );
    run.teleport_to(in_the_dungeon(10.0));
    run.advance(1.0);
    run.set_unix_time(NOW + 720);
    die(&mut run);
    run.set_unix_time(NOW + 790);
    assert_eq!(
        told(&mut run, "/corpses"),
        [
            "Your corpses:",
            " 1. Drudge Hideout, 1 min ago, about 3 h 20 min left",
            " 2. 42.2N 33.8E, 13 min ago, about 3 h 10 min left",
        ]
    );
    assert_eq!(told(&mut run, "/nav corpses"), told(&mut run, "/corpses"));
    assert!(
        run.overlays().contains("Your corpse (2)"),
        "{}",
        run.overlays()
    );
    assert!(run.ui_dump().contains("Corpses"), "{}", run.ui_dump());
    assert!(
        run.moves().is_empty(),
        "nothing walks unasked: {:?}",
        run.moves()
    );

    assert_eq!(
        told(&mut run, "/corpses 2"),
        ["Destination: your corpse at 42.2N 33.8E."]
    );
    assert!(
        run.overlays()
            .contains("label=\"your corpse at 42.2N 33.8E\""),
        "{}",
        run.overlays()
    );
    assert!(run.moves().is_empty(), "{:?}", run.moves());
    // Going to one in a dungeon goes in through its portal.
    run.place_player(START_NS, START_EW);
    run.type_line("/corpses go 1");
    run.advance(15.0);
    assert!(run.player_place().is_none(), "{:?}", run.moves());
    assert_eq!(told(&mut run, "/corpses 7"), ["No corpse 7."]);
    assert_eq!(told(&mut run, "/corpses help").len(), 5);

    // The window's buttons act on the row picked.
    run.choose(ID, "main.corpses", vec![3]);
    run.click(ID, "main.corpse_forget");
    run.advance(0.5);
    assert_eq!(listed(&mut run).len(), 1);
    told(&mut run, "/corpses forget all");
    assert_eq!(told(&mut run, "/corpses"), ["No corpses."]);
    assert!(!run.ui_dump().contains("Corpses"), "{}", run.ui_dump());
    assert!(
        !run.overlays().contains("Your corpse ("),
        "{}",
        run.overlays()
    );
    no_errors(&run);
    note_asserted("plugins.samples.the-navigator-lists-where-the-character-left-its-corpses");
}

/// The place is the one from before the trip to the lifestone, whether the health was seen to run
/// out or the death is only heard of once the character is there.
fn a_death_heard_after_the_lifestone_is_listed_where_the_character_fell() {
    let files = SharedFiles::default();
    let mut run = alice(&files);
    run.teleport(north(500.0), START_EW);
    run.advance(40.0);
    // Health seen to run out, the count of deaths heard after the move.
    run.set_vitals((0, 100), (100, 100), (100, 100));
    run.teleport(north(-2000.0), START_EW);
    run.set_vitals((50, 100), (100, 100), (100, 100));
    run.die();
    run.advance(4.0);
    // Health never seen to run out: the place before the teleport.
    run.teleport(north(900.0), START_EW);
    run.advance(40.0);
    run.teleport(north(-2000.0), START_EW);
    run.die();
    run.advance(4.0);
    let lines = listed(&mut run);
    assert!(
        lines[0].starts_with("1. 46.0N 33.8E,") && lines[1].starts_with("2. 44.3N 33.8E,"),
        "{lines:?}"
    );
    note_asserted("plugins.samples.the-navigator-lists-where-the-character-left-its-corpses");
}

/// A death the game says dropped nothing is not listed or announced; of six, the newest five are
/// kept.
fn a_death_that_drops_nothing_is_not_listed_and_five_are_kept() {
    let files = SharedFiles::default();
    let mut run = alice(&files);
    let from = run.printed().len();
    run.set_vitals((0, 100), (100, 100), (100, 100));
    run.die();
    let kept: SessionEvent = ui_event(&CommunicationTextboxString {
        text: RETAINED.into(),
        text_type: 0,
    });
    run.server_says(&[kept]);
    run.advance(6.0);
    assert!(
        !run.printed()[from..].iter().any(|l| l.contains("/corpses")),
        "{:?}",
        run.printed()
    );
    assert_eq!(told(&mut run, "/corpses"), ["No corpses."]);
    run.set_vitals((50, 100), (100, 100), (100, 100));
    run.advance(4.0);
    for i in 1..=6 {
        run.set_unix_time(NOW + i64::from(i) * 60);
        die_at(&mut run, f64::from(i) * 240.0);
    }
    let lines = listed(&mut run);
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(
        lines[0].starts_with("1. 48.2N") && lines[4].starts_with("5. 44.2N"),
        "the first death is the one dropped: {lines:?}"
    );
    no_errors(&run);
    note_asserted("plugins.samples.the-navigator-lists-where-the-character-left-its-corpses");
}

/// Two clients dying in the same moment each keep their own file and see each other's corpses;
/// a character that opens and empties another's takes it off both lists without writing the
/// other's file.
fn characters_see_each_others_corpses_and_recover_them() {
    let mut files = SharedFiles::default();
    let mut a = alice(&files);
    let mut b = bob(&files);
    for run in [&mut a, &mut b] {
        run.set_vitals((0, 100), (100, 100), (100, 100));
        run.die();
    }
    for run in [&mut a, &mut b] {
        run.advance(4.0);
        run.set_vitals((50, 100), (100, 100), (100, 100));
        run.advance(6.0);
    }
    assert_eq!(
        files.list(ID),
        [
            "corpses/w-here/c-alice.txt".to_owned(),
            "corpses/w-here/c-bob.txt".to_owned()
        ]
    );
    let seen = told(&mut b, "/corpses");
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert_eq!(
        (seen[0].as_str(), seen[2].as_str()),
        ("Your corpses:", "Alice:")
    );

    let alices = files.read(ID, "corpses/w-here/c-alice.txt");
    b.spawn(body(BODY, "Alice", 0.0, 1));
    b.player_uses(BODY);
    b.advance(1.5);
    b.remove(BODY + 1);
    b.advance(1.0);
    assert_eq!(listed(&mut b).len(), 1, "{:?}", b.console(ID));
    assert_eq!(files.read(ID, "corpses/w-here/c-alice.txt"), alices);
    a.advance(6.0);
    let lines = told(&mut a, "/corpses");
    assert_eq!(lines.len(), 2, "only Bob's is left: {lines:?}");
    assert_eq!(lines[0], "Bob:");

    // Forgetting another's takes it off by this character's own file too.
    let bobs = files.read(ID, "corpses/w-here/c-bob.txt");
    told(&mut a, "/corpses forget 1");
    assert_eq!(told(&mut a, "/corpses"), ["No corpses."]);
    assert_eq!(files.read(ID, "corpses/w-here/c-bob.txt"), bobs);
    no_errors(&a);
    no_errors(&b);
    note_asserted(
        "plugins.samples.the-navigators-corpses-are-seen-and-recovered-by-every-character-on-the-computer",
    );
}

/// Of two corpses of one character near each other, emptying one leaves the other; one with
/// something taken and something left says it is partly emptied.
fn an_emptied_corpse_leaves_the_other_listed_and_a_partly_emptied_one_says_so() {
    let files = SharedFiles::default();
    let mut run = alice(&files);
    run.teleport_to(in_the_dungeon(10.0));
    run.advance(1.0);
    die(&mut run);
    run.teleport_to(in_the_dungeon(16.0));
    run.advance(1.0);
    run.set_unix_time(NOW + 300);
    die(&mut run);
    run.teleport_to(in_the_dungeon(10.0));
    let mut first = body(BODY, "Alice", 0.0, 2);
    first[0].place = None;
    run.spawn(first);
    run.place_object_at(BODY, in_the_dungeon(10.0));
    run.player_uses(BODY);
    run.advance(1.5);
    assert_eq!(listed(&mut run).len(), 2);
    run.remove(BODY + 1);
    run.advance(1.0);
    let lines = listed(&mut run);
    assert!(
        lines[1].ends_with("partly emptied") && !lines[0].ends_with("partly emptied"),
        "the older is the one opened: {lines:?}"
    );
    run.remove(BODY + 2);
    run.advance(1.0);
    let lines = listed(&mut run);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("just now") || lines[0].contains("min ago"));
    // Looked into again, the emptied body takes nothing else off the list.
    run.advance(12.0);
    assert_eq!(listed(&mut run).len(), 1);
    no_errors(&run);
    note_asserted("plugins.samples.the-navigator-takes-a-corpse-off-the-list-once-it-is-done-with");
}

/// Past its time a corpse is "probably gone", and an hour later off the list; one not there when
/// the character stands by the spot is taken off, and one that is there is not.
fn a_corpse_past_its_time_or_not_where_it_fell_is_taken_off_the_list() {
    let files = SharedFiles::default();
    let mut run = alice(&files);
    die(&mut run);
    run.set_unix_time(NOW + 200 * 60 + 60);
    let lines = listed(&mut run);
    assert!(lines[0].ends_with("probably gone"), "{lines:?}");
    run.set_unix_time(NOW + 260 * 60 + 60);
    assert_eq!(told(&mut run, "/corpses"), ["No corpses."]);

    die_at(&mut run, 480.0);
    run.set_unix_time(NOW + 262 * 60 + 60);
    run.spawn(body(BODY, "Alice", 480.0, 1));
    run.teleport(north(481.0), START_EW);
    run.advance(15.0);
    assert_eq!(listed(&mut run).len(), 1, "the body is there");
    run.remove(BODY);
    let from = run.printed().len();
    run.advance(15.0);
    assert!(
        run.printed()[from..]
            .iter()
            .any(|l| l == "[Nav] Your corpse at 44.2N 33.8E is not there any more."),
        "{:?}",
        run.printed()
    );
    assert_eq!(told(&mut run, "/corpses"), ["No corpses."]);
    no_errors(&run);
    note_asserted("plugins.samples.the-navigator-takes-a-corpse-off-the-list-once-it-is-done-with");
}

/// The list is read again by a client started afresh, is each world's own, and a file broken or
/// half written is passed over: another's until it is whole, the character's own kept aside.
fn the_corpses_are_kept_across_a_restart_for_their_world_and_a_broken_file_is_passed_over() {
    let mut files = SharedFiles::default();
    let mut run = alice(&files);
    die(&mut run);
    drop(run);
    let mut run = alice(&files);
    assert_eq!(listed(&mut run).len(), 1);
    let mut elsewhere = start(PluginRun::new(), &files, "There", "Bob", 0x5000_0002, NOW);
    assert_eq!(told(&mut elsewhere, "/corpses"), ["No corpses."]);

    let path = "corpses/w-here/c-alice.txt";
    let whole = files.read(ID, path).expect("written");
    let mut b = bob(&files);
    assert_eq!(listed(&mut b).len(), 1);
    files
        .write(ID, path, &whole[..whole.len() - 12])
        .expect("in memory");
    assert_eq!(listed(&mut b).len(), 1, "what was read before is kept");
    files
        .write(ID, "corpses/w-here/c-eve.txt", b"nonsense")
        .expect("in memory");
    assert_eq!(listed(&mut b).len(), 1);
    no_errors(&b);

    let mut run = alice(&files);
    assert_eq!(told(&mut run, "/corpses"), ["No corpses."]);
    assert!(
        files.read(ID, &format!("{path}.bad")).is_some(),
        "the broken list is kept aside"
    );
    note_asserted(
        "plugins.samples.the-navigators-corpses-are-seen-and-recovered-by-every-character-on-the-computer",
    );
}

/// With no map, no markers and no journeys the list and the destination work, and Go walks.
fn the_corpses_need_no_map_and_no_journeys() {
    let files = SharedFiles::default();
    let bare = PluginRun::with_config(|c| {
        c.capabilities.retain(|k| {
            !matches!(
                k,
                HostCapability::NavJourney
                    | HostCapability::OverlayMap
                    | HostCapability::OverlayWorld
                    | HostCapability::MapClicks
                    | HostCapability::GameData
            )
        });
    });
    let mut run = start(bare, &files, "Here", "Alice", 0x5000_0001, NOW);
    run.set_vitals((0, 100), (100, 100), (100, 100));
    run.die();
    run.advance(4.0);
    run.set_vitals((50, 100), (100, 100), (100, 100));
    run.place_player(north(-20.0), START_EW);
    assert_eq!(listed(&mut run).len(), 1);
    run.type_line("/corpses go 1");
    run.advance(15.0);
    let (ns, _, _) = run.player_place().expect("outdoors");
    assert!((ns - START_NS).abs() * 240.0 <= 3.5, "{ns}");
    no_errors(&run);
    note_asserted("plugins.samples.the-navigator-lists-where-the-character-left-its-corpses");
}
