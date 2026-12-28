//! The docked log outside Phosphor: its foot stays, its top moves by the corner there as high as
//! what is at the top left of the screen, and typing does not shift it.
//!
//! Behaviour: none (experimental Horizon interface)

use dereth_client_contract::chat::interface::window::{
    FLOATY_1, FLOATY_2, FLOATY_3, FLOATY_4, MAIN,
};
use dereth_horizon::draw::Rect;
use dereth_horizon::options::HorizonOptions;
use dereth_horizon::ui::game::{ChatWindow, GameState, Vital};
use dereth_horizon::ui::layout::Placement;

use crate::Harness;

const SCREENS: [(f32, f32); 4] = [
    (1280.0, 720.0),
    (1920.0, 1080.0),
    (2560.0, 1440.0),
    (3840.0, 2160.0),
];

fn in_world() -> GameState {
    GameState {
        in_world: true,
        name: "Tester".into(),
        chat_windows: [MAIN, FLOATY_1, FLOATY_2, FLOATY_3, FLOATY_4]
            .iter()
            .map(|id| ChatWindow {
                id: *id,
                filter: 0,
                title: None,
            })
            .collect(),
        ..GameState::default()
    }
}

fn fellowship_of(n: usize) -> GameState {
    let full = Vital {
        current: 10,
        max: 10,
    };
    let mut state = in_world();
    state.fellowship = (0..n)
        .map(|i| {
            let name = if i == 0 {
                "Tester".to_owned()
            } else {
                format!("Friend {i}")
            };
            (name, full, full, full, i == 0)
        })
        .collect();
    state
}

/// The whole docked window, its tabs and its input strip, shown or not, where it is drawn.
fn whole(h: &Harness) -> Rect {
    let d = h.ui.hud.log.dock;
    let tabs = outline(h).y;
    Rect::new(d.x, tabs, d.w, d.bottom() - tabs)
}

fn outline(h: &Harness) -> Rect {
    h.ui.hud
        .layout
        .outlines
        .iter()
        .find(|(n, _)| n == "chat")
        .map(|(_, r)| *r)
        .expect("the log is drawn")
}

fn settle(h: &mut Harness, state: &GameState) {
    for _ in 0..3 {
        h.frame(state);
    }
}

/// Take the top corner and pull it to the screen's height `y`.
fn pull_to(h: &mut Harness, state: &GameState, y: f32) {
    let grip = h.ui.hud.log.control("Resize 1").expect("the corner");
    // The corner as shown: the log's placement moves and scales what it drew.
    let grip = h.ui.hud.layout.map_rect("chat", grip, scale(h));
    let at = (grip.x + grip.w / 2.0, grip.y + grip.h / 2.0);
    h.move_to(at.0, at.1);
    h.press();
    h.frame(state);
    for _ in 0..4 {
        h.move_to(at.0, y);
        h.frame(state);
    }
    h.release();
    h.frame(state);
    settle(h, state);
}

fn scale(h: &Harness) -> f32 {
    // Auto: shrunk with a screen under 1080p, 100% there, 150% at 1440p, 200% from 4K.
    if h.screen.1 < 1080.0 {
        h.screen.1 / 1080.0
    } else if h.screen.1 < 1728.0 {
        1.0 + 0.5 * f32::from(h.screen.1 >= 1440.0)
    } else {
        2.0
    }
}

/// Within the pixel or so the tabs' art stands inside the window.
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 2.0
}

#[test]
fn the_log_pulled_up_takes_over_half_of_every_screen_and_keeps_its_foot_and_width() {
    let state = in_world();
    for screen in SCREENS {
        let mut h = Harness::new(Default::default());
        h.screen = screen;
        settle(&mut h, &state);
        let before = whole(&h);
        pull_to(&mut h, &state, -500.0);
        let after = whole(&h);
        let k = scale(&h);
        assert!(
            after.h > screen.1 * 0.85,
            "{screen:?}: {after:?} of the screen's height"
        );
        assert!(
            close(after.y, 8.0 + 36.0 * k),
            "{screen:?}: under the top bar {after:?}"
        );
        assert!(
            close(after.bottom(), before.bottom()),
            "{screen:?}: its foot"
        );
        assert!(close(after.w, before.w), "{screen:?}: its width");
    }
}

#[test]
fn starting_and_stopping_typing_does_not_shift_the_log() {
    let state = in_world();
    for screen in SCREENS {
        // Where it starts, moved to the screen's foot, and moved up and made smaller.
        for placement in [None, Some((0.0, 900.0, 1.0)), Some((40.0, -60.0, 0.7))] {
            let mut h = Harness::new(Default::default());
            h.screen = screen;
            if let Some((dx, dy, scale)) = placement {
                h.ui.hud
                    .layout
                    .placements
                    .insert("chat".to_owned(), Placement { dx, dy, scale });
            }
            settle(&mut h, &state);
            pull_to(&mut h, &state, screen.1 * 0.4);
            let shut = (whole(&h), outline(&h).y);
            h.ui.hud.open_chat("hello".into());
            settle(&mut h, &state);
            assert!(h.ui.hud.log.typing());
            let open = (whole(&h), outline(&h).y);
            assert_eq!(shut, open, "{screen:?} {placement:?}");
            h.input.keys.push(dereth_horizon::ui::input::vk::ESCAPE);
            settle(&mut h, &state);
            assert!(!h.ui.hud.log.typing());
            assert_eq!((whole(&h), outline(&h).y), shut, "{screen:?} {placement:?}");
        }
    }
}

#[test]
fn a_log_moved_and_scaled_in_hud_layout_is_pulled_up_with_its_foot_still() {
    let state = in_world();
    for (dx, dy, size) in [(200.0, -120.0, 1.0), (0.0, 0.0, 0.5), (0.0, -100.0, 1.6)] {
        let mut h = Harness::new(Default::default());
        h.ui.hud.layout.placements.insert(
            "chat".to_owned(),
            Placement {
                dx,
                dy,
                scale: size,
            },
        );
        settle(&mut h, &state);
        let foot = outline(&h).y + h.ui.hud.layout.map_rect("chat", h.ui.hud.log.dock, 1.0).h;
        let low = h.ui.hud.log.dock.bottom();
        pull_to(&mut h, &state, -500.0);
        let after = outline(&h);
        assert!(
            close(h.ui.hud.log.dock.bottom(), low),
            "{size}: its foot, {foot}"
        );
        assert!(close(after.y, 44.0), "{size}: up to the ceiling: {after:?}");
    }
}

#[test]
fn the_top_corner_stands_clear_of_the_last_tab() {
    let state = in_world();
    for screen in SCREENS {
        let mut h = Harness::with_built_in_art();
        h.screen = screen;
        settle(&mut h, &state);
        for _ in 0..2 {
            let grip = h.ui.hud.log.control("Resize 1").expect("the corner");
            let last = h.ui.hud.log.control("Global").expect("the last tab");
            assert!(
                last.right() <= grip.x + 0.5,
                "{screen:?}: {last:?} {grip:?}"
            );
            // At its narrowest too.
            let at = (grip.x + grip.w / 2.0, grip.y + grip.h / 2.0);
            h.move_to(at.0, at.1);
            h.press();
            h.frame(&state);
            h.move_to(0.0, at.1);
            h.frame(&state);
            h.release();
            settle(&mut h, &state);
        }
    }
}

#[test]
fn a_tall_log_s_kept_size_comes_back_at_the_next_start() {
    let state = in_world();
    let mut h = Harness::new(Default::default());
    settle(&mut h, &state);
    let foot = h.ui.hud.log.dock.bottom();
    let mut options = HorizonOptions::default();
    options.chat_sizes[0] = Some((500.0, 800.0));
    let mut h = Harness::new(options);
    settle(&mut h, &state);
    let now = whole(&h);
    assert!(close(now.h, 800.0) && close(now.w, 500.0), "{now:?}");
    assert!(close(now.bottom(), foot), "{now:?}");
}

#[test]
fn a_fellowship_s_list_stays_clear_of_the_log_while_the_log_keeps_half_the_screen() {
    // Three rows end well above the middle: the log stops under them.
    let mut h = Harness::new(Default::default());
    let state = fellowship_of(3);
    settle(&mut h, &state);
    pull_to(&mut h, &state, -500.0);
    let list =
        h.ui.hud
            .layout
            .outlines
            .iter()
            .find(|(n, _)| n == "party")
            .map(|(_, r)| *r)
            .expect("the list");
    assert!(
        whole(&h).y >= list.bottom(),
        "{:?} under {list:?}",
        whole(&h)
    );
    // Nine rows reach past the middle: the log still takes half the screen.
    let state = fellowship_of(9);
    settle(&mut h, &state);
    assert!(close(whole(&h).h, 540.0), "{:?}", whole(&h));
}
