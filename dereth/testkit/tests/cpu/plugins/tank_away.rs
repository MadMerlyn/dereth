//! What the Tank does after it leaves the hunt: recalled out, killed, or taken elsewhere; the way
//! back, what it does when there is none, and logging out.

use dereth_plugin_api::Value;
use dereth_plugin_host::PluginFiles;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::plugins::{PluginRun, ScriptedObject};

use super::tank::{logged, tank_in, TANK};
use super::SharedFiles;

const ROUTE: &str =
    "uTank2 NAV 1.2\r\n1\r\n2\r\n0\r\n33.8\r\n42.2\r\n0\r\n0\r\n0\r\n33.8\r\n42.3\r\n0\r\n0\r\n";

/// A Tank in a world that lets plugins log out (or not), running a two-point route outdoors, with
/// `lines` typed before it starts.
fn field(lines: &[&str], may_log_out: bool, objects: Vec<ScriptedObject>) -> PluginRun {
    let files = SharedFiles::default();
    files
        .clone()
        .write(TANK, "routes/field.nav", ROUTE.as_bytes())
        .expect("in memory");
    let mut run = tank_in(PluginRun::new(), &files, objects);
    let session = if may_log_out {
        "session = \"allow\"\n"
    } else {
        ""
    };
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(&format!(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n{session}"
        ))
        .expect("a policy"),
    );
    run.place_player(42.2, 33.8);
    for line in [
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set Route field.nav",
    ]
    .iter()
    .chain(lines)
    {
        run.type_line(line);
    }
    run.type_line("/tank start");
    run.advance(3.0);
    run
}

/// The player types `@ls`, and the recall lands `north` map units up.
fn recall(run: &mut PluginRun, north: f64) {
    run.type_line("@ls");
    run.advance(2.0);
    run.teleport(42.2 + north, 33.8);
}

fn sent_recall(run: &PluginRun) -> bool {
    run.sent()
        .iter()
        .any(|s| s.to_lowercase().contains("lifestone"))
}

fn logged_out(run: &PluginRun) -> bool {
    run.moves().iter().any(|m| m == "log_off")
}

fn said(run: &PluginRun, s: &str) -> bool {
    run.printed().iter().any(|l| l.contains(s))
}

fn until(run: &mut PluginRun, secs: u32, what: &str) {
    for _ in 0..secs * 2 {
        if logged(run, what) {
            return;
        }
        run.advance(0.5);
    }
    panic!("never: {what}\n{:#?}", run.console(TANK));
}

fn show(run: &PluginRun) -> String {
    format!("{:#?} {:#?}", run.console(TANK), run.printed())
}

#[test]
fn a_recall_by_the_player_does_what_when_recalled_out_says() {
    for choice in ["fight", "stop", "logout", "resupply"] {
        let mut run = field(
            &[&format!("/tank set WhenRecalled {choice}")],
            true,
            Vec::new(),
        );
        recall(&mut run, 0.5);
        run.advance(10.0);
        match choice {
            "fight" => assert!(logged(&run, "running without the route"), "{}", show(&run)),
            "stop" => {
                assert!(said(&run, "Stopped: recalled out"), "{}", show(&run));
                assert!(!logged_out(&run), "{}", show(&run));
            }
            "logout" => assert!(logged_out(&run), "{}", show(&run)),
            _ => {
                assert!(said(&run, "Recalled out: resupplying"), "{}", show(&run));
                assert!(said(&run, "No resupply"), "{}", show(&run));
                until(&mut run, 120, "Back. Carrying on.");
                let at = run.player_place().expect("placed");
                assert!((at.0 - 42.2).abs() < 0.15, "{at:?} {}", show(&run));
            }
        }
    }
}

#[test]
fn a_teleport_the_player_did_not_cause_does_what_when_taken_elsewhere_says() {
    for choice in ["fight", "stop", "logout", "back"] {
        let mut run = field(
            &[&format!("/tank set WhenTaken {choice}")],
            true,
            Vec::new(),
        );
        run.teleport(42.7, 33.8);
        run.advance(10.0);
        match choice {
            "fight" => assert!(logged(&run, "running without the route"), "{}", show(&run)),
            "stop" => {
                assert!(said(&run, "Stopped: taken elsewhere"), "{}", show(&run));
                assert!(!logged_out(&run), "{}", show(&run));
            }
            "logout" => assert!(logged_out(&run), "{}", show(&run)),
            _ => {
                assert!(said(&run, "Taken elsewhere: going back"), "{}", show(&run));
                until(&mut run, 120, "Back. Carrying on.");
            }
        }
    }
}

#[test]
fn a_recall_command_while_standing_in_a_portal_counts_as_taken() {
    let portal = ScriptedObject {
        id: 0x8000_7001,
        name: "Portal to Nowhere".into(),
        obj_type: item_type::PORTAL,
        bitfield: bitfield::STUCK,
        place: Some((42.2, 33.8)),
        ..ScriptedObject::default()
    };
    let mut run = field(
        &["/tank set WhenRecalled stop", "/tank set EnableNav false"],
        true,
        vec![portal],
    );
    recall(&mut run, 0.5);
    run.advance(10.0);
    assert!(!said(&run, "Stopped: recalled out"), "{}", show(&run));
    assert!(logged(&run, "running without the route"), "{}", show(&run));
}

#[test]
fn a_move_after_landing_makes_the_tank_wait_and_stay_here_or_stop_calls_it_off() {
    for cancel in ["stay", "stop", "button", "none"] {
        let mut run = field(&["/tank set WhenRecalled resupply"], true, Vec::new());
        recall(&mut run, 0.5);
        run.advance(2.0);
        run.player_moves();
        run.advance(2.0);
        assert!(said(&run, "You're here"), "{}", show(&run));
        run.advance(8.0);
        assert!(!logged(&run, "travelling back"), "{}", show(&run));
        match cancel {
            "stay" => run.type_line("/tank stay"),
            "stop" => run.type_line("/tank stop"),
            "button" => {
                run.type_line("/tank");
                run.advance(0.5);
                run.click(TANK, "main.stay");
            }
            _ => {
                until(&mut run, 120, "Back. Carrying on.");
                continue;
            }
        }
        run.advance(30.0);
        assert!(!logged(&run, "travelling back"), "{}", show(&run));
        assert!(!logged(&run, "Back. Carrying on."), "{}", show(&run));
    }
}

#[test]
fn a_fourth_return_in_thirty_minutes_does_what_if_it_cannot_get_back_says() {
    let mut run = field(&["/tank set WhenTaken back"], true, Vec::new());
    for turn in 1..=4 {
        run.advance(12.0);
        run.teleport(42.7, 33.8);
        if turn < 4 {
            for _ in 0..240 {
                if run
                    .console(TANK)
                    .iter()
                    .filter(|l| l.contains("Back. Carrying on."))
                    .count()
                    == turn
                {
                    break;
                }
                run.advance(0.5);
            }
        }
    }
    run.advance(10.0);
    assert!(
        said(&run, "went back 3 times in 30 minutes"),
        "{}",
        show(&run)
    );
    assert!(said(&run, "Stopped:"), "{}", show(&run));
}

const BELOW: &str = "uTank2 NAV 1.2\r\n1\r\n2\r\n0\r\n33.8\r\n42.2\r\n0\r\n0\r\n0\r\n33.8\r\n42.3\r\n0\r\n0\r\n# Dereth cells 01EF 03DD03DE";

fn inside(cell: u32, north: f64) -> dereth_primitives::Position {
    dereth_plugin_host::places::from_value(
        &Value::map()
            .with("cell", cell)
            .with("x", (33.8 + 101.9) * 240.0 - 192.0)
            .with("y", (42.2 + north + 101.9) * 240.0 - 239.0 * 192.0)
            .with("z", 0.0),
    )
    .expect("inside")
}

/// A Tank patrolling a dungeon, taken out of it with no way back in.
fn lost(lines: &[&str]) -> PluginRun {
    let files = SharedFiles::default();
    files
        .clone()
        .write(TANK, "routes/below.nav", BELOW.as_bytes())
        .expect("in memory");
    let mut run = tank_in(PluginRun::new(), &files, Vec::new());
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\nsession = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.place_player_at(inside(0x01EF_03DD, 0.0));
    for line in [
        "/tank set EnableBuffing false",
        "/tank set Route below.nav",
        "/tank set WhenTaken back",
    ]
    .iter()
    .chain(lines)
    {
        run.type_line(line);
    }
    run.type_line("/tank start");
    run.advance(3.0);
    run.teleport(10.0, 10.0);
    run
}

#[test]
fn with_no_way_back_the_tank_does_what_if_it_cannot_get_back_says() {
    // Stop where it is.
    let mut run = lost(&[]);
    run.advance(60.0);
    assert!(
        said(&run, "Stopped: taken elsewhere and could not get back"),
        "{}",
        show(&run)
    );
    assert!(!logged_out(&run), "{}", show(&run));
    assert!(!sent_recall(&run), "{}", show(&run));

    // A recall that never happens: said, and then stopped, or logged out, where it stands.
    for choice in ["recall", "logout"] {
        let mut run = lost(&[&format!("/tank set IfNoReturn {choice}")]);
        run.advance(180.0);
        assert!(sent_recall(&run), "{}", show(&run));
        assert!(logged(&run, "try 4 of 4"), "{}", show(&run));
        assert!(
            said(&run, "the lifestone recall never worked"),
            "{}",
            show(&run)
        );
        assert_eq!(logged_out(&run), choice == "logout", "{}", show(&run));
    }

    // Interrupted once, then through.
    let mut run = lost(&["/tank set IfNoReturn recall"]);
    until(&mut run, 90, "try 1 of 4");
    // Into the second try.
    run.advance(8.0);
    run.teleport(11.0, 11.0);
    run.advance(5.0);
    assert!(said(&run, "recalled to the lifestone"), "{}", show(&run));
}

#[test]
fn without_leave_to_log_out_the_tank_stops_and_says_so() {
    let mut run = field(&["/tank set WhenTaken logout"], false, Vec::new());
    run.teleport(42.7, 33.8);
    run.advance(10.0);
    assert!(said(&run, "Could not log out"), "{}", show(&run));
    assert!(!logged_out(&run), "{}", show(&run));
    assert!(logged(&run, "stopped: taken elsewhere"), "{}", show(&run));
}

#[test]
fn killed_the_tank_recovers_stops_or_logs_out_and_says_so_again_at_login() {
    for (choice, corpse) in [
        ("recover", true),
        ("stop", true),
        ("stop", false),
        ("logout", true),
        ("logout", false),
    ] {
        let mut run = field(
            &[
                &format!("/tank set WhenKilled {choice}"),
                &format!("/tank set RecoverCorpse {corpse}"),
            ],
            true,
            Vec::new(),
        );
        run.die();
        run.advance(12.0);
        if choice == "recover" {
            assert!(logged(&run, "back for the corpse"), "{}", show(&run));
            assert!(!said(&run, "Stopped:"), "{}", show(&run));
            continue;
        }
        assert!(said(&run, "Stopped: died"), "{}", show(&run));
        assert_eq!(logged_out(&run), choice == "logout", "{}", show(&run));
        run.scripted_logout();
        run.scripted_world("Tester", Vec::new());
        run.advance(1.0);
        let line = run
            .printed()
            .into_iter()
            .find(|l| l.contains("The last run stopped: died"))
            .unwrap_or_else(|| panic!("{}", show(&run)));
        let want = if corpse {
            "A corpse was left at"
        } else {
            "a corpse may be there"
        };
        assert!(line.contains(want), "{line}");
    }
}

#[test]
fn the_new_settings_start_as_the_tank_behaved_and_the_old_death_settings_agree() {
    // A character with none of the new settings saved.
    let mut run = field(&[], true, Vec::new());
    run.type_line("/tank settings");
    run.advance(2.0);
    for line in [
        "WhenRecalled = fight",
        "WhenKilled = recover",
        "WhenTaken = fight",
        "IfNoReturn = stop",
        "ReturnTries = 3",
        "ReturnMinutes = 10",
        "ReturnWait = 15",
    ] {
        assert!(said(&run, line), "{line}: {}", show(&run));
    }
    // An old profile that stops on death shows as stopping, without a logout.
    for (line, shown) in [
        ("/tank set StopMacroOnDeath true", "stop"),
        ("/tank set WhenKilled logout", "logout"),
        ("/tank set StopMacroOnDeath false", "recover"),
        ("/tank set StopMacroOnDeath true", "stop"),
    ] {
        run.type_line(line);
        run.type_line("/tank settings");
        run.advance(2.0);
        let last = run
            .printed()
            .into_iter()
            .rfind(|l| l.contains("WhenKilled = "))
            .expect("listed");
        assert!(last.ends_with(shown), "{line}: {last}");
    }
    run.type_line("/tank set WhenTaken sideways");
    assert!(
        said(&run, "WhenTaken takes back, fight, stop, logout"),
        "{}",
        show(&run)
    );
}

#[test]
fn each_preset_shows_what_it_would_change_before_it_is_applied() {
    let mut run = field(&[], true, Vec::new());
    run.type_line("/tank preset unattended");
    for line in [
        "When recalled out: Keep fighting here -> Resupply and go back",
        "When killed: Recover and go back -> Stop Tank and log out",
        "When taken elsewhere: Keep fighting here -> Go back",
        "If it can't get back: Stop Tank -> Lifestone recall, then log out",
    ] {
        assert!(said(&run, line), "{}", show(&run));
    }
    run.type_line("/tank preset keyboard");
    assert!(
        said(&run, "At the keyboard: nothing to change"),
        "{}",
        show(&run)
    );
    run.type_line("/tank preset unattended apply");
    run.type_line("/tank preset unattended");
    assert!(
        said(&run, "Leave unattended: nothing to change"),
        "{}",
        show(&run)
    );
    // The window's buttons do the same.
    run.type_line("/tank setup");
    run.advance(0.5);
    run.click(TANK, "setup.preset_keyboard");
    run.click(TANK, "setup.preset_apply");
    run.advance(0.5);
    run.type_line("/tank preset keyboard");
    assert_eq!(
        run.printed()
            .iter()
            .filter(|l| l.contains("At the keyboard: nothing to change"))
            .count(),
        2,
        "{}",
        show(&run)
    );
}

#[test]
fn a_trap_in_the_dungeon_is_planned_round_the_second_time_and_stops_the_patrol_the_third() {
    let files = SharedFiles::default();
    files
        .clone()
        .write(TANK, "routes/below.nav", BELOW.as_bytes())
        .expect("in memory");
    let mut run = tank_in(PluginRun::new(), &files, Vec::new());
    run.place_player_at(inside(0x01EF_03DD, 0.0));
    for line in [
        "/tank set EnableBuffing false",
        "/tank set Route below.nav",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(3.0);
    for turn in 1..=3 {
        run.place_player_at(inside(0x01EF_03DD, 0.0));
        run.advance(12.0);
        run.teleport_to(inside(0x01EF_03DE, 0.09));
        run.advance(5.0);
        let marked = logged(&run, "Marked for patrols.");
        assert_eq!(marked, turn >= 2, "{turn}: {}", show(&run));
    }
    assert!(said(&run, "there is no way round it"), "{}", show(&run));
    assert!(!logged(&run, "running without"), "{}", show(&run));
    run.type_line("/tank traps clear");
    assert!(said(&run, "Cleared"), "{}", show(&run));
}

#[test]
fn a_portal_used_just_after_an_outdoor_waypoint_is_not_the_tanks_own() {
    let mut run = field(&["/tank set WhenTaken stop"], true, Vec::new());
    // Stand on the first waypoint so it is reached, then be taken.
    run.place_player(42.2, 33.8);
    run.advance(3.0);
    run.teleport(10.0, 10.0);
    run.advance(5.0);
    assert!(said(&run, "Stopped: taken elsewhere"), "{}", show(&run));
}

#[test]
fn a_resupply_with_no_way_to_its_vendor_or_back_does_what_if_it_cannot_get_back_says() {
    let vendor = ScriptedObject {
        id: 0x8000_7002,
        name: "Ulgrim".into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::VENDOR | bitfield::STUCK,
        place: Some((42.2, 33.8001)),
        ..ScriptedObject::default()
    };
    let mut run = field(&[], true, vec![vendor]);
    run.type_line("/tank vendor set Ulgrim");
    run.type_line("/tank set WhenRecalled resupply");
    run.advance(1.0);
    // Recalled into a dungeon no journey leads out of.
    run.type_line("@ls");
    run.advance(2.0);
    run.teleport_to(inside(0x01EF_03DD, 0.5));
    run.advance(120.0);
    assert!(said(&run, "Recalled out: resupplying"), "{}", show(&run));
    assert!(
        said(&run, "Stopped: the vendor trip failed"),
        "{}",
        show(&run)
    );
}

#[test]
fn a_full_packs_recall_stops_as_before_or_does_what_when_recalled_out_says() {
    for choice in ["fight", "logout"] {
        let mut run = field(&[], true, vec![super::tank::wand()]);
        run.casts_land(true);
        for line in [
            "/tank set RecallSpell 2",
            "/tank set OnFullPack recall",
            "/tank set MinFreeSlots 500",
            "/tank profile basic.utl",
            &format!("/tank set WhenRecalled {choice}"),
            "/tank set EnableLooting true",
        ] {
            run.type_line(line);
        }
        run.advance(20.0);
        assert!(
            logged(&run, "the pack is full: recalling"),
            "{}",
            show(&run)
        );
        assert!(logged(&run, "stopped"), "{}", show(&run));
        assert_eq!(logged_out(&run), choice == "logout", "{}", show(&run));
    }
}

#[test]
fn a_resupply_trades_at_the_vendor_and_goes_back() {
    let vendor = ScriptedObject {
        id: 0x8000_7002,
        name: "Ulgrim".into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::VENDOR | bitfield::STUCK,
        place: Some((42.2, 33.8001)),
        ..ScriptedObject::default()
    };
    let mut run = field(&[], true, vec![vendor]);
    run.type_line("/tank vendor set Ulgrim");
    run.type_line("/tank set WhenRecalled resupply");
    run.advance(1.0);
    recall(&mut run, 0.5);
    until(&mut run, 180, "Back. Carrying on.");
    assert!(logged(&run, "vendor trip to Ulgrim"), "{}", show(&run));
    assert!(!said(&run, "Stopped:"), "{}", show(&run));
}
