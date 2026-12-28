//! A window left somewhere is kept there: across sessions, on a smaller screen or at another
//! scale, until HUD Layout's Reset.
//!
//! Behaviour: none (experimental Horizon interface)

use dereth_horizon::draw::Rect;
use dereth_horizon::options::HorizonOptions;
use dereth_horizon::ui::game::GameState;
use dereth_horizon::ui::panels::WindowId;

use crate::Harness;

fn in_world() -> GameState {
    GameState {
        in_world: true,
        name: "Tester".into(),
        ..GameState::default()
    }
}

/// The interface with `options`, `id` open on it, and what it has drawn.
fn open(options: HorizonOptions, id: WindowId) -> Harness {
    let mut h = Harness::new(options);
    let state = in_world();
    h.frame(&state);
    h.ui.windows.toggle(id, -1.0);
    h.frame(&state);
    h.frame(&state);
    h
}

fn window(h: &Harness, id: WindowId, scale: f32) -> Rect {
    h.ui.windows
        .rects(scale)
        .into_iter()
        .find(|(w, _)| *w == id)
        .map(|(_, r)| r)
        .expect("the window is open")
}

/// Drag `id` by its title bar by `(dx, dy)`: the settings asked to be kept.
fn drag_by(h: &mut Harness, id: WindowId, (dx, dy): (f32, f32)) -> Vec<(String, String)> {
    let state = in_world();
    let r = window(h, id, 1.0);
    let at = (r.x + 60.0, r.y + 10.0);
    let mut kept = Vec::new();
    h.move_to(at.0, at.1);
    h.press();
    kept.extend(h.frame(&state).settings);
    h.move_to(at.0 + dx, at.1 + dy);
    kept.extend(h.frame(&state).settings);
    h.release();
    kept.extend(h.frame(&state).settings);
    kept
}

/// The options a settings file holding `kept` reads as.
fn read_back(kept: &[(String, String)]) -> HorizonOptions {
    let text: String = kept.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    HorizonOptions::parse(&text)
}

#[test]
fn a_window_dragged_somewhere_is_there_again_the_next_session() {
    for id in [WindowId::Character, WindowId::Inventory, WindowId::Map] {
        let mut h = open(HorizonOptions::default(), id);
        let from = window(&h, id, 1.0);
        let kept = drag_by(&mut h, id, (40.0, 30.0));
        let to = window(&h, id, 1.0);
        assert!(
            (to.x - from.x - 40.0).abs() < 1.0,
            "{id:?}: {from:?} {to:?}"
        );
        assert_eq!(kept.len(), 1, "{id:?}: {kept:?}");
        let options = read_back(&kept);
        // As the settings file writes it, and reads it again.
        assert_eq!(
            HorizonOptions::parse(&options.to_text()).window_places,
            options.window_places
        );
        let h = open(options, id);
        let again = window(&h, id, 1.0);
        assert!(
            (again.x - to.x).abs() < 1.0 && (again.y - to.y).abs() < 1.0,
            "{id:?}: {to:?} {again:?}"
        );
    }
}

#[test]
fn a_press_on_a_title_bar_that_goes_nowhere_keeps_nothing() {
    let mut h = open(HorizonOptions::default(), WindowId::Map);
    assert_eq!(drag_by(&mut h, WindowId::Map, (0.0, 0.0)), []);
}

#[test]
fn a_kept_window_stays_on_a_smaller_screen_and_at_a_larger_scale() {
    let id = WindowId::Inventory;
    let options = read_back(&[("window-inventory-at".into(), "1700,900".into())]);
    for (screen, scale) in [((1280.0, 720.0), None), ((1920.0, 1080.0), Some(1.5))] {
        let mut h = Harness::new(HorizonOptions {
            scale,
            ..options.clone()
        });
        h.screen = screen;
        let state = in_world();
        h.frame(&state);
        h.ui.windows.toggle(id, -1.0);
        h.frame(&state);
        h.frame(&state);
        let k = h.ui.layout_scale(screen);
        let r = window(&h, id, k);
        assert!(r.x >= 0.0 && r.y >= 0.0, "{r:?}");
        assert!(r.w >= screen.0 || r.right() <= screen.0 + 0.5, "{r:?}");
        assert!(r.h >= screen.1 || r.bottom() <= screen.1 + 0.5, "{r:?}");
    }
    // Back on the larger screen, it is where it was left, as near as it fits.
    let h = open(options, id);
    let r = window(&h, id, 1.0);
    assert!((r.right() - 1920.0).abs() < 1.0, "{r:?}");
}

#[test]
fn resetting_the_hud_layout_puts_the_windows_back_and_save_forgets_their_places() {
    let id = WindowId::Map;
    let state = in_world();
    let first = window(&open(HorizonOptions::default(), id), id, 1.0);
    let options = read_back(&[("window-map-at".into(), "20,30".into())]);
    let mut h = open(options, id);
    assert!((window(&h, id, 1.0).x - 20.0).abs() < 1.0);
    h.ui.windows.toggle(WindowId::Layout, -1.0);
    h.frame(&state);
    // What the Reset button does, then Close without saving: the place comes back.
    h.ui.windows.reset_places();
    h.frame(&state);
    h.frame(&state);
    assert!((window(&h, id, 1.0).x - first.x).abs() < 1.0);
    h.ui.windows.toggle(WindowId::Layout, -1.0);
    h.frame(&state);
    h.frame(&state);
    assert!((window(&h, id, 1.0).x - 20.0).abs() < 1.0);
    // Reset and Save: the settings' place is forgotten.
    h.ui.windows.toggle(WindowId::Layout, -1.0);
    h.frame(&state);
    h.ui.windows.reset_places();
    h.ui.windows.save_places();
    let kept = h.frame(&state).settings;
    assert!(
        kept.contains(&("window-map-at".into(), String::new())),
        "{kept:?}"
    );
}
