//! The HUD as Phosphor arranges it: the log grows upward from its foot, the shortcuts and the
//! menu answer where they stand now, and each element keeps to its box.
//!
//! Behaviour: none (experimental Horizon interface)

use dereth_client_contract::UiRequest;
use dereth_horizon::draw::Rect;
use dereth_horizon::options::HorizonOptions;
use dereth_horizon::ui::game::{GameState, Shortcut};
use dereth_horizon::ui::panels::WindowId;

use crate::Harness;

fn phosphor() -> Harness {
    Harness::new(HorizonOptions {
        console: true,
        ..HorizonOptions::default()
    })
}

fn in_world() -> GameState {
    GameState {
        in_world: true,
        name: "Tester".into(),
        ..GameState::default()
    }
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn outline(h: &Harness, name: &str) -> Rect {
    h.ui.hud
        .layout
        .outlines
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| *r)
        .expect("the element is drawn")
}

#[test]
fn the_log_s_top_corner_dragged_up_makes_it_taller_than_half_the_screen_and_no_wider() {
    let state = in_world();
    let mut h = phosphor();
    h.frame(&state);
    let before = outline(&h, "chat");
    let grip = middle(h.ui.hud.log.control("Resize 1").expect("the corner"));
    h.move_to(grip.0, grip.1);
    h.press();
    h.frame(&state);
    h.move_to(grip.0, grip.1 - 500.0);
    h.frame(&state);
    h.release();
    let out = h.frame(&state);
    h.frame(&state);
    let after = outline(&h, "chat");
    assert!(after.h > 1080.0 / 2.0, "{after:?}");
    assert!(
        (after.bottom() - before.bottom()).abs() < 1.5,
        "its foot stays"
    );
    assert!((after.w - before.w).abs() < 1.5, "no wider");
    assert!(
        out.settings.iter().any(|(name, _)| name.contains("size")),
        "the size is kept: {:?}",
        out.settings
    );
    // Dragged past the top of the screen, it stops under the experience.
    let grip = middle(h.ui.hud.log.control("Resize 1").expect("the corner"));
    h.move_to(grip.0, grip.1);
    h.press();
    h.frame(&state);
    h.move_to(grip.0, -300.0);
    h.frame(&state);
    h.release();
    h.frame(&state);
    h.frame(&state);
    assert!(outline(&h, "chat").y >= outline(&h, "exp").bottom());
}

#[test]
fn a_shortcut_is_used_from_its_slot_in_the_box() {
    let mut state = in_world();
    state.combat_mode = 2;
    state.shortcuts = vec![Shortcut {
        index: 3,
        name: "Bolt".into(),
        object: None,
        spell: Some(7),
        ac_icon: None,
        cooldown: None,
        look: None,
    }];
    let mut h = phosphor();
    h.frame(&state);
    let (slot, _) = *h
        .ui
        .hud
        .drop_slots
        .iter()
        .find(|(_, n)| *n == 3)
        .expect("the slot");
    let foot = outline(&h, "foot");
    assert_eq!(slot.intersect(&foot), Some(slot), "inside the box");
    let at = middle(slot);
    h.move_to(at.0, at.1);
    h.press();
    let pressed = h.frame(&state);
    h.release();
    let released = h.frame(&state);
    assert!(
        pressed
            .requests
            .iter()
            .chain(&released.requests)
            .any(|r| matches!(r, UiRequest::CastSpell { spell_id: 7 })),
        "{:?}",
        pressed.requests
    );
}

#[test]
fn the_menu_at_the_top_opens_its_windows() {
    let state = in_world();
    let mut h = Harness::with_built_in_art();
    h.ui.options.console = true;
    h.frame(&state);
    let menu = outline(&h, "menu");
    assert!(menu.bottom() < 540.0, "at the top: {menu:?}");
    // The third button, the spellbook's.
    let spellbook = dereth_ui_kit::hud::menu_button(menu, 1.0, 2);
    let at = middle(spellbook);
    h.move_to(at.0, at.1);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    assert!(h.ui.windows.is_open(WindowId::Actions));
}

#[test]
fn the_hotbars_padlock_stands_inside_the_box_and_locks_them() {
    let state = in_world();
    let mut h = phosphor();
    h.frame(&state);
    h.frame(&state);
    let foot = outline(&h, "foot");
    h.move_to(foot.x + 13.0, foot.bottom() - 34.0);
    h.press();
    let out = h.frame(&state);
    assert!(
        out.settings
            .iter()
            .any(|(name, value)| name == "lock-hotbars" && value == "true"),
        "{:?}",
        out.settings
    );
}

#[test]
fn the_log_s_falling_glyphs_are_the_interface_s_own_and_can_be_turned_off() {
    let state = in_world();
    let mut h = phosphor();
    h.frame(&state);
    assert!(h.ui.hud.log.rain_strip.is_some());
    h.ui.options.chat_rain = false;
    h.frame(&state);
    assert!(h.ui.hud.log.rain_strip.is_none());
}

#[test]
fn the_waiting_line_has_no_blinking_cursor_and_a_click_on_it_still_opens_it() {
    let state = in_world();
    let mut h = phosphor();
    h.ui.options.chat_rain = false;
    h.frame(&state);
    h.frame(&state);
    let drawn = h.list.quads.len();
    // Two seconds, four blinks' halves: nothing comes or goes.
    for _ in 0..120 {
        h.frame(&state);
        assert_eq!(h.list.quads.len(), drawn);
    }
    assert!(!h.ui.hud.log.typing());
    let log = outline(&h, "chat");
    h.move_to(log.x + 60.0, log.bottom() - 16.0);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    assert!(h.ui.hud.log.typing(), "the line is open");
}
