//! Inventory's Browse page: each character's items and everyone's, by kind, order and words; the
//! list kept up as characters are recorded and forgotten; its row limit; and the window's layout
//! at the sizes a player gives it.

use dereth_plugin_host::LocalBus;
use dereth_testkit::plugins::{PluginRun, ScriptedObject};

use super::{
    client, file_of, gear_piece, inventory_run, no_errors, node, pick, thing, told, SharedStorage,
    INVENTORY, WORLD,
};

/// An item of a list: name, class, count, where ("worn" or a pack), value and burden.
type Item<'a> = (&'a str, &'a str, u32, &'a str, u32, u32);

const MULE: [Item; 8] = [
    ("Buckler", "Armor", 1, "worn", 100, 200),
    ("apple", "Food", 5, "1", 10, 5),
    ("Dagger", "MeleeWeapon", 1, "2", 500, 100),
    ("Bow", "MissileWeapon", 1, "1", 50, 900),
    ("Shirt", "Clothing", 1, "worn", 5, 50),
    ("Ring", "Jewelry", 1, "1", 9000, 10),
    ("Salvaged Iron", "Salvage", 1, "3", 300, 1),
    ("Wand", "WandStaffOrb", 1, "3", 20, 150),
];

/// Writes `name`'s list of `items`, recorded at `at`.
fn put(storage: &SharedStorage, name: &str, at: u64, items: &[Item]) {
    let mut text = format!("dereth-inventory 1\n{name}\n{WORLD}\n{at}\n\n0\n");
    for (i, (item, class, count, place, value, burden)) in items.iter().enumerate() {
        // The other eleven fields of nineteen, and eight ratings, empty.
        text.push_str(&format!(
            "{}\t{item}\t{class}\t{count}\t{place}\t{value}\t{burden}{}\n",
            i + 1,
            "\t".repeat(20)
        ));
    }
    text.push_str(&format!("end\t{}\n", items.len()));
    storage.1.put(&file_of(WORLD, name), &text);
}

/// A client of Alice, holding `things`, its window opened on Browse.
fn alice(storage: &SharedStorage, things: Vec<ScriptedObject>) -> PluginRun {
    let mut run = client(storage, None, "Alice", things);
    open(&mut run, "/inv");
    run
}

fn open(run: &mut PluginRun, line: &str) {
    run.type_line(line);
    run.advance(2.0);
}

/// The rows of the list `name`.
fn rows(run: &PluginRun, name: &str) -> Vec<Vec<String>> {
    let line = node(run, name);
    let json = line.split(" rows=").nth(1).expect("rows");
    let value: serde_json::Value = serde_json::Deserializer::from_str(json)
        .into_iter()
        .next()
        .expect("a value")
        .expect("json");
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    row.as_array()
                        .expect("cells")
                        .iter()
                        .map(|c| c.as_str().map_or_else(|| c.to_string(), str::to_owned))
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

fn names(run: &PluginRun) -> Vec<String> {
    rows(run, "things")
        .into_iter()
        .map(|mut r| r.remove(0))
        .collect()
}

fn set(run: &mut PluginRun, node: &str, value: &str) {
    run.set(INVENTORY, &format!("main.{node}"), value.into());
    run.advance(1.0);
}

/// The row of the list `name` whose first cell is `first`, from 1.
fn row_of(run: &PluginRun, name: &str, first: &str) -> i64 {
    let at = rows(run, name)
        .iter()
        .position(|r| r[0] == first)
        .unwrap_or_else(|| panic!("no {first} in {name}"));
    i64::try_from(at).expect("few") + 1
}

fn choose_row(run: &mut PluginRun, name: &str, first: &str) {
    let row = row_of(run, name, first);
    pick(run, name, row);
    run.advance(1.0);
}

/// Behaviour: none (experimental plugin: the Browse page opens on the one playing, without a
/// search; each kind, order, the words typed, Everyone and a character with nothing).
#[test]
fn browse_shows_each_kind_in_each_order_and_everyone() {
    let storage = SharedStorage::default();
    put(&storage, "Mule", 100, &MULE);
    put(&storage, "Empty", 200, &[]);
    let mut run = alice(&storage, vec![thing(0x8000_3001, "Cheese")]);
    assert_eq!(names(&run), ["Cheese"]);
    assert_eq!(
        rows(&run, "people"),
        [
            vec!["Everyone", "9"],
            vec!["Alice", "1"],
            vec!["Empty", "0"],
            vec!["Mule", "8"]
        ]
    );
    assert!(node(&run, "people").contains("selected=2"));
    assert!(node(&run, "browsestate").contains("Alice: recorded "));
    assert!(node(&run, "tabs").contains("selected=1"));

    choose_row(&mut run, "people", "Mule");
    assert_eq!(
        names(&run),
        [
            "Buckler",
            "Shirt",
            "apple",
            "Bow",
            "Ring",
            "Dagger",
            "Salvaged Iron",
            "Wand"
        ]
    );
    assert_eq!(rows(&run, "things")[2], ["apple", "5", "main pack"]);
    assert!(node(&run, "browsestate").contains("Mule: recorded 19"));

    for (sort, expect) in [
        (
            "Name",
            [
                "apple",
                "Bow",
                "Buckler",
                "Dagger",
                "Ring",
                "Salvaged Iron",
                "Shirt",
                "Wand",
            ],
        ),
        (
            "Value",
            [
                "Ring",
                "Dagger",
                "Salvaged Iron",
                "Buckler",
                "Bow",
                "Wand",
                "apple",
                "Shirt",
            ],
        ),
        (
            "Burden",
            [
                "Bow",
                "Buckler",
                "Wand",
                "Dagger",
                "Shirt",
                "Ring",
                "apple",
                "Salvaged Iron",
            ],
        ),
    ] {
        set(&mut run, "sort", sort);
        assert_eq!(names(&run), expect, "{sort}");
    }
    set(&mut run, "sort", "Where");

    for (show, expect) in [
        ("Worn", &["Buckler", "Shirt"][..]),
        ("Weapons", &["Bow", "Dagger", "Wand"]),
        ("Armor", &["Buckler"]),
        ("Clothing", &["Shirt"]),
        ("Jewelry", &["Ring"]),
        ("Salvage", &["Salvaged Iron"]),
        ("Other", &["apple"]),
    ] {
        set(&mut run, "show", show);
        assert_eq!(names(&run), expect, "{show}");
    }
    set(&mut run, "show", "Everything");

    // The words narrow as they are typed, and with the kind.
    set(&mut run, "filter", "a");
    assert_eq!(names(&run), ["apple", "Dagger", "Salvaged Iron", "Wand"]);
    set(&mut run, "filter", "IRON sal");
    assert_eq!(names(&run), ["Salvaged Iron"]);
    assert!(node(&run, "browsestate").contains("1 of 8 shown."));
    set(&mut run, "filter", "zzz");
    assert!(names(&run).is_empty());
    set(&mut run, "filter", "");

    choose_row(&mut run, "people", "Everyone");
    assert!(node(&run, "things").contains("Character"));
    assert_eq!(names(&run).len(), 9);
    set(&mut run, "sort", "Name");
    assert_eq!(
        rows(&run, "things")[3],
        ["Cheese", "1", "main pack", "Alice"]
    );
    assert!(node(&run, "browsestate").contains("3 characters. Oldest list: Mule"));

    choose_row(&mut run, "people", "Empty");
    assert!(names(&run).is_empty());
    assert!(node(&run, "browsestate").contains("No items."));

    open(&mut run, "/inv browse mULE");
    assert_eq!(names(&run).len(), 8);
    assert!(node(&run, "people").contains("selected=4"));
    open(&mut run, "/inv browse everyone");
    assert_eq!(names(&run).len(), 9);
    assert_eq!(told(&mut run, "/inv browse Nobody"), ["no log of Nobody"]);
    // The choices are kept while the plugin is loaded.
    open(&mut run, "/inv");
    assert!(node(&run, "sort").contains("value=\"Name\""));
    assert_eq!(names(&run).len(), 9);
    no_errors(&run);
}

/// Behaviour: none (experimental plugin: an item chosen on Browse shows its details and model and
/// finds what matches it; the Characters page opens a character here).
#[test]
fn an_item_chosen_on_browse_shows_as_on_find() {
    let storage = SharedStorage::default();
    put(&storage, "Mule", 100, &MULE);
    let mut run = alice(&storage, vec![thing(0x8000_3001, "Cheese")]);

    run.choose(INVENTORY, "main.tabs", vec![3]);
    choose_row(&mut run, "chars", "Mule");
    run.click(INVENTORY, "main.browsechar");
    run.advance(1.0);
    assert!(node(&run, "tabs").contains("selected=1"));
    assert_eq!(names(&run).len(), 8);

    choose_row(&mut run, "things", "Ring");
    let detail = node(&run, "detail_browse");
    assert!(
        detail.contains("Held by") && detail.contains("Mule") && detail.contains("9,000"),
        "{detail}"
    );
    assert!(node(&run, "model_browse").contains("Scan this character"));
    assert!(node(&run, "match_browse").contains("enabled=true"));
    // Another sort keeps the item chosen.
    set(&mut run, "sort", "Value");
    assert!(node(&run, "things").contains("selected=1"));
    assert!(node(&run, "detail_browse").contains("9,000"));
    // Left out by the filter, it is no longer chosen.
    set(&mut run, "filter", "bow");
    assert!(!node(&run, "detail_browse").contains("9,000"));
    assert!(node(&run, "match_browse").contains("enabled=false"));

    set(&mut run, "filter", "");
    choose_row(&mut run, "things", "Ring");
    run.click(INVENTORY, "main.match_browse");
    run.advance(1.0);
    assert!(node(&run, "tabs").contains("selected=2"));
    assert!(node(&run, "found").contains("Ring has no colors recorded"));
    no_errors(&run);
}

/// Behaviour: none (experimental plugin: a list shown is read again when another client records
/// its character, keeping the item chosen; a forgotten character goes from it).
#[test]
fn browse_follows_another_client_and_a_forgotten_character() {
    let storage = SharedStorage::default();
    let bus = LocalBus::new();
    let mut run = client(
        &storage,
        Some(&bus),
        "Alice",
        vec![thing(0x8000_3001, "Apple")],
    );
    let many: Vec<ScriptedObject> = (0..40)
        .map(|i| thing(0x8000_3100 + i, &format!("Bread {i:02}")))
        .collect();
    let mut bob = client(&storage, Some(&bus), "Bob", many);
    run.advance(1.0);
    open(&mut run, "/inv browse bob");
    assert_eq!(names(&run).len(), 40);
    choose_row(&mut run, "things", "Bread 07");
    let list = node(&run, "things");
    let id = list.split_whitespace().nth(1).expect("an id").to_owned();

    bob.spawn(vec![thing(0x8000_3200, "Acorn")]);
    bob.advance(8.0);
    run.advance(2.0);
    assert_eq!(names(&run)[0], "Acorn");
    let list = node(&run, "things");
    // The same list (so it keeps its scroll), with the same item chosen.
    assert_eq!(list.split_whitespace().nth(1), Some(id.as_str()));
    assert!(list.contains("selected=9"), "{list}");
    assert!(node(&run, "detail_browse").contains("Bread 07"));

    open(&mut run, "/inv forget Bob");
    assert_eq!(names(&run), ["Apple"]);
    assert!(!node(&run, "detail_browse").contains("Bread 07"));
    assert_eq!(rows(&run, "people").len(), 2);
    no_errors(&run);
}

/// Forty characters' lists of 150 items each.
fn forty(storage: &SharedStorage) {
    for c in 0..40 {
        let items: Vec<String> = (0..150)
            .map(|i| format!("Gromnie Hide Coat {c:02}-{i:03}"))
            .collect();
        let items: Vec<Item> = items
            .iter()
            .map(|n| (n.as_str(), "Armor", 1, "2", 100, 100))
            .collect();
        put(storage, &format!("Mulecharacter{c:02}"), 100, &items);
    }
}

/// Behaviour: none (experimental plugin: a list too long to show says how many it hides, and the
/// window stays within its text limit with a long search beside it).
#[test]
fn a_long_list_says_how_many_it_hides() {
    let storage = SharedStorage::default();
    forty(&storage);
    let mut run = alice(&storage, vec![]);
    run.type_line("/inv browse everyone");
    run.advance(30.0);
    let shown = names(&run).len();
    assert!((300..=500).contains(&shown), "{shown}");
    let status = node(&run, "browsestate");
    assert!(
        status.contains(&format!(
            "Showing {shown} of 6000: {} more are hidden. Type in Filter to narrow.",
            6000 - shown
        )),
        "{status}"
    );
    // A search as long beside it.
    set(&mut run, "find", "gromnie");
    run.click(INVENTORY, "main.search");
    run.advance(20.0);
    assert!(node(&run, "found").contains("6000 found"));
    assert!(node(&run, "found").contains("more are hidden. Add words to narrow."));
    set(&mut run, "filter", "07-00");
    run.advance(3.0);
    assert_eq!(names(&run).len(), 10);
    assert!(node(&run, "browsestate").contains("10 of 6000 shown."));
    no_errors(&run);
}

/// A node of a layout dump.
#[derive(Debug, Default)]
struct Laid {
    what: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rows: Option<u32>,
    scrolls: bool,
    children: Vec<Laid>,
}

/// The main window's layout, as a host with no display lays it out.
fn layout(run: &PluginRun) -> Laid {
    let dump = run.layout_dump();
    let mut lines = dump
        .lines()
        .skip_while(|l| *l != format!("window {INVENTORY} main"))
        .skip(1)
        .take_while(|l| !l.starts_with("window network."));
    let mut stack: Vec<(usize, Laid)> = Vec::new();
    for line in &mut lines {
        let depth = (line.len() - line.trim_start().len()) / 2;
        let mut words = line.split_whitespace();
        let mut node = Laid {
            what: words.next().expect("a kind").to_owned(),
            ..Laid::default()
        };
        for word in words {
            if let Some(id) = word.strip_prefix('#') {
                node.what = format!("{} #{id}", node.what);
            } else if let Some(n) = word.strip_prefix("rows=") {
                node.rows = n.parse().ok();
            } else if word.starts_with("scrolls=") {
                node.scrolls = true;
            } else if let Some((x, y)) = word.split_once(',').filter(|_| !word.contains('=')) {
                (node.x, node.y) = (x.parse().expect("x"), y.parse().expect("y"));
            } else if let Some((w, h)) = word.split_once('x').filter(|_| !word.contains('=')) {
                (node.w, node.h) = (w.parse().expect("w"), h.parse().expect("h"));
            }
        }
        while stack.last().is_some_and(|(d, _)| *d >= depth) {
            let (_, done) = stack.pop().expect("one");
            stack.last_mut().expect("a parent").1.children.push(done);
        }
        stack.push((depth, node));
    }
    while stack.len() > 1 {
        let (_, done) = stack.pop().expect("one");
        stack.last_mut().expect("a parent").1.children.push(done);
    }
    stack.pop().expect("the window").1
}

/// Nothing scrolls or overlaps or leaves its container, and each list, details and model can be
/// seen; answers each by its id.
fn check(node: &Laid, size: &str, seen: &mut Vec<(String, f32, f32)>) {
    assert!(!node.scrolls, "{size}: {} scrolls", node.what);
    let paged = node.what.starts_with("tabs");
    for (i, c) in node.children.iter().enumerate() {
        assert!(
            c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= node.w + 0.5 && c.y + c.h <= node.h + 0.5,
            "{size}: {} {c:?} leaves {} {}x{}",
            c.what,
            node.what,
            node.w,
            node.h
        );
        for other in node.children.iter().skip(i + 1).filter(|_| !paged) {
            let apart = c.x + c.w <= other.x
                || other.x + other.w <= c.x
                || c.y + c.h <= other.y
                || other.y + other.h <= c.y;
            assert!(apart, "{size}: {} overlaps {}", c.what, other.what);
        }
        check(c, size, seen);
    }
    if let Some((kind, id)) = node.what.split_once(" #") {
        let id = id.split('~').next().expect("an id").to_owned();
        if kind == "list" {
            let least = if id == "uncompared" { 1 } else { 3 };
            assert!(node.rows >= Some(least), "{size}: {id} {:?}", node.rows);
        }
        if kind == "model" {
            assert!(
                node.w >= 80.0 && (node.w - node.h).abs() < 0.5,
                "{size}: {id} {}x{}",
                node.w,
                node.h
            );
        }
        seen.push((id, node.w, node.h));
    }
}

fn height_of(seen: &[(String, f32, f32)], id: &str) -> f32 {
    seen.iter()
        .find(|(n, _, _)| n == id)
        .unwrap_or_else(|| panic!("no {id}"))
        .2
}

/// Behaviour: none (experimental plugin: at the usual size, the least and a large one, on every
/// page, nothing overlaps and the lists, details and models are all seen; the size is kept).
#[test]
fn the_window_fits_at_every_size_and_keeps_it() {
    let storage = SharedStorage::default();
    put(&storage, "Mule", 100, &MULE);
    let mut run = inventory_run(
        PluginRun::new().with_world_name(WORLD),
        &storage,
        "Alice",
        vec![gear_piece(0x8000_3001, "Cap"), thing(0x8000_3002, "Cheese")],
    );
    run.advance(8.0);
    open(&mut run, "/inv");
    let first = layout(&run);
    assert_eq!((first.w, first.h), (602.0, 640.0));

    // Fill what each page shows.
    choose_row(&mut run, "people", "Mule");
    choose_row(&mut run, "things", "Ring");
    assert_eq!(layout(&run).h, first.h, "choosing changes no size");
    set(&mut run, "find", "e");
    run.click(INVENTORY, "main.search");
    run.advance(1.0);
    pick(&mut run, "results", 1);
    set(&mut run, "gearname", "melee");
    run.click(INVENTORY, "main.gearsave");
    run.click(INVENTORY, "main.build");
    run.advance(3.0);
    assert_eq!(layout(&run).h, first.h);

    let mut measured = Vec::new();
    for colors in [false, true] {
        run.set(INVENTORY, "main.colors", colors.into());
        run.advance(1.0);
        for (size, w, h) in [("usual", 64, 40), ("least", 64, 22), ("large", 120, 70)] {
            run.resize(INVENTORY, "main", w, h);
            run.advance(1.0);
            let window = layout(&run);
            let mut seen = Vec::new();
            let what = format!("{size}, colors {colors}");
            check(&window, &what, &mut seen);
            for id in [
                "things",
                "detail_browse",
                "model_browse",
                "results",
                "detail_find",
                "model_find",
                "suitpieces",
                "detail_suits",
                "model_suits",
                "gearpieces",
                "detail_gear",
                "model_gear",
                "chars",
            ] {
                assert!(height_of(&seen, id) >= 76.0, "{what}: {id}");
            }
            assert_eq!(seen.iter().any(|(n, _, _)| n == "look"), colors);
            if !colors {
                measured.push([
                    height_of(&seen, "things"),
                    height_of(&seen, "detail_browse"),
                    height_of(&seen, "model_browse"),
                ]);
            }
        }
    }
    let [usual, least, large] = [measured[0], measured[1], measured[2]];
    // About ten lines of details, and a model of 160, at the usual size.
    assert!(usual[1] >= 4.0 + 18.0 + 10.0 * 18.0, "{usual:?}");
    assert!((usual[2] - 160.0).abs() < 0.5, "{usual:?}");
    for i in 0..3 {
        assert!(least[i] < usual[i] && usual[i] < large[i], "{measured:?}");
    }
    assert!(large[0] - usual[0] > large[1] - usual[1], "{measured:?}");

    // Kept over a change of tab and a reload.
    run.resize(INVENTORY, "main", 80, 30);
    run.advance(1.0);
    run.choose(INVENTORY, "main.tabs", vec![3]);
    run.advance(1.0);
    let before = layout(&run);
    run.unload(INVENTORY);
    run.load(dereth_testkit::plugins::read_package(
        &super::super::samples().join("inventory"),
    ));
    run.advance(8.0);
    // Filled before the window is asked for.
    assert!(!rows(&run, "things").is_empty());
    assert!(
        run.ui_dump().contains("main open=false"),
        "{}",
        run.ui_dump()
    );
    open(&mut run, "/inv");
    // Still open once the window has been declared again for a new list.
    run.set(INVENTORY, "main.filter", "che".into());
    run.advance(1.0);
    assert!(
        run.ui_dump().contains("main open=true"),
        "{}",
        run.ui_dump()
    );
    let after = layout(&run);
    assert_eq!((after.w, after.h), (before.w, before.h));
    let mut seen = Vec::new();
    check(&after, "after a reload", &mut seen);
    assert!(height_of(&seen, "model_browse") < 160.0);
    no_errors(&run);
}

/// The longest frame with forty characters of 150 items, run by hand:
/// `cargo test --profile test-release -p dereth-testkit --test cpu browse_frames -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a measurement"]
fn browse_frames() {
    let storage = SharedStorage::default();
    forty(&storage);
    let mut run = inventory_run(
        PluginRun::with_config(|c| c.limits.call_budget_ms = 4.0).with_world_name(WORLD),
        &storage,
        "Alice",
        vec![],
    );
    run.advance(12.0);
    let measure = |what: &str, run: &mut PluginRun| {
        let (mut worst, mut busy, mut last) = (0.0_f64, 0.0_f64, 0);
        for i in 0..900 {
            let from = std::time::Instant::now();
            run.frame();
            let ms = from.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(ms);
            busy += ms;
            if ms > 0.3 {
                last = i;
            }
        }
        println!("{what}: longest frame {worst:.2} ms, {busy:.0} ms over {last} frames");
    };
    run.type_line("/inv");
    measure("open", &mut run);
    run.type_line("/inv browse everyone");
    measure("everyone, first", &mut run);
    for (node, value) in [
        ("filter", "0"),
        ("filter", "07-0"),
        ("filter", ""),
        ("sort", "Value"),
        ("show", "Armor"),
    ] {
        run.set(INVENTORY, &format!("main.{node}"), value.into());
        measure(&format!("{node} {value:?}"), &mut run);
    }
    pick(&mut run, "things", 3);
    measure("choose", &mut run);
    let found = names(&run).len();
    println!("{found} rows");
    no_errors(&run);
}
