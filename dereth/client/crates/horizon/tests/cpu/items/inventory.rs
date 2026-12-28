//! The inventory's tiles do what the game's item lists do: a drag lands on a slot, a pack or the
//! character, and a double-click uses the item.
//!
//! Behaviour: none (this client's own interface, not a behaviour of the retail client)

use dereth_client_contract::view::DropTarget;
use dereth_client_contract::UiRequest;
use dereth_horizon::draw::Rect;
use dereth_horizon::pad::{PadDriver, PadSettings};
use dereth_horizon::ui::game::{GameState, Item};
use dereth_horizon::ui::input::PadHints;
use dereth_horizon::ui::kit::Drop;
use dereth_horizon::ui::panels::WindowId;
use dereth_input::pad::{PadButton, PadState};
use dereth_primitives::ObjectId;

use crate::Harness;

const ME: ObjectId = ObjectId(0x5000_0001);
const POTION: ObjectId = ObjectId(0x8000_0010);
const HELM: ObjectId = ObjectId(0x8000_0011);
const SACK: ObjectId = ObjectId(0x8000_0012);

fn item(id: ObjectId, name: &str) -> Item {
    Item {
        id,
        name: name.into(),
        ac_icon: None,
        underlay: None,
        overlay: None,
        stack: Some(1),
        worn: 0,
        equip_locations: 0,
        coverage: 0,
        wield: dereth_client_contract::view::WieldFacts::default(),
        value: 0,
        offered: false,
        mark: None,
        attuned: false,
        wcid: 0,
        container: false,
        decoration: None,
        cooldown: None,
    }
}

fn carrying() -> GameState {
    GameState {
        in_world: true,
        name: "Tester".into(),
        player_id: Some(ME),
        pack: vec![item(POTION, "Potion"), item(HELM, "Helm")],
        side_packs: vec![(item(SACK, "Sack"), Vec::new())],
        ..GameState::default()
    }
}

fn centre(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// The rectangle of the last drop zone asking for `target`.
fn zone(h: &Harness, target: impl Fn(&DropTarget) -> bool) -> Rect {
    h.ui.drops
        .iter()
        .rev()
        .find(|(_, t)| matches!(t, Some(Drop::Target(d)) if target(d)))
        .map(|(r, _)| *r)
        .expect("the zone is on screen")
}

/// The rectangle of the last drop zone that puts on what is dropped: the figure's (`None`) or
/// a slot's.
fn equip_zone(h: &Harness, at: Option<u32>) -> Rect {
    h.ui.drops
        .iter()
        .rev()
        .find(|(_, t)| *t == Some(Drop::Equip(at)))
        .map(|(r, _)| *r)
        .expect("the zone is on screen")
}

fn said(requests: &[UiRequest], words: &str) -> bool {
    requests
        .iter()
        .any(|r| matches!(r, UiRequest::DisplayChatText { text, .. } if text == words))
}

fn slot(index: u32) -> impl Fn(&DropTarget) -> bool {
    move |t| matches!(t, DropTarget::ItemListSlot { index: i, container, .. } if *i == index && *container == ME)
}

fn drag(h: &mut Harness, state: &GameState, from: (f32, f32), to: (f32, f32)) -> Vec<UiRequest> {
    h.move_to(from.0, from.1);
    h.press();
    h.frame(state);
    h.move_to(to.0, to.1);
    h.frame(state);
    h.release();
    h.frame(state).requests
}

fn open(windows: &[WindowId]) -> (Harness, GameState) {
    let state = carrying();
    let mut h = Harness::new(Default::default());
    for w in windows {
        h.ui.windows.open(*w, -1.0);
    }
    h.frame(&state);
    h.frame(&state);
    (h, state)
}

#[test]
fn a_drag_onto_another_slot_places_the_item_there() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let from = centre(zone(&h, slot(0)));
    let to = centre(zone(&h, slot(1)));
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.iter().any(|r| matches!(
            r,
            UiRequest::DragDrop { item, target: DropTarget::ItemListSlot { index: 1, under: Some(u), .. } }
                if *item == POTION && *u == HELM
        )),
        "{requests:?}"
    );
}

#[test]
fn a_drag_onto_a_side_packs_tab_puts_the_item_in_that_pack() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let from = centre(zone(&h, slot(0)));
    let to = centre(zone(&h, |t| *t == DropTarget::Container(SACK)));
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.contains(&UiRequest::DragDrop {
            item: POTION,
            target: DropTarget::Container(SACK)
        }),
        "{requests:?}"
    );
}

#[test]
fn what_is_dropped_is_selected() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let from = centre(zone(&h, slot(0)));
    let to = centre(zone(&h, |t| *t == DropTarget::Container(SACK)));
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.contains(&UiRequest::Select(POTION)),
        "{requests:?}"
    );
    // Let go over the world too.
    let (mut h, state) = open(&[WindowId::Inventory]);
    let from = centre(zone(&h, slot(0)));
    let requests = drag(&mut h, &state, from, (300.0, 500.0));
    assert!(
        requests.contains(&UiRequest::DragDrop {
            item: POTION,
            target: DropTarget::World
        }) && requests.contains(&UiRequest::Select(POTION)),
        "{requests:?}"
    );
}

#[test]
fn a_drag_onto_the_character_wears_the_item() {
    let (mut h, mut state) = open(&[WindowId::Character, WindowId::Inventory]);
    state.pack[1].equip_locations = dereth_rules::slots::loc::HEAD_WEAR;
    let from = centre(zone(&h, slot(1)));
    let to = centre(equip_zone(&h, None));
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.iter().any(|r| matches!(r, UiRequest::DragDrop { item, target: DropTarget::EquipCanvas } if *item == HELM)),
        "{requests:?}"
    );
}

#[test]
fn a_double_click_on_a_tile_uses_the_item() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let (x, y) = centre(zone(&h, slot(0)));
    h.move_to(x, y);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    h.press();
    h.input.double = true;
    let out = h.frame(&state);
    assert!(
        out.requests.contains(&UiRequest::Use(POTION)),
        "{:?}",
        out.requests
    );
}

/// The pad's A held (`down`) or not this frame with the focus `at`, as gamepad mode drives the
/// interface with it, and then the interface's frame: what it asked for.
fn pad_a(
    h: &mut Harness,
    state: &GameState,
    pad: &mut (PadDriver, bool),
    down: bool,
    at: (f32, f32),
) -> Vec<UiRequest> {
    let mut buttons = PadState::default();
    buttons.set(PadButton::South, down);
    let step = pad
        .0
        .step(Some(buttons), &PadSettings::default(), 1.0 / 60.0);
    h.move_to(at.0, at.1);
    dereth_horizon::pad::confirm(&step, &mut pad.1, &mut h.input, &mut h.ui.drag);
    if h.ui.drag.is_none() {
        pad.1 = false;
    }
    h.input.pad.carrying = pad.1;
    h.frame(state).requests
}

#[test]
fn with_the_pad_an_item_picked_up_where_another_was_put_down_from_is_carried_not_used() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    h.input.pad.mode = Some(PadHints::Cursor);
    let first = centre(zone(&h, slot(0)));
    let second = centre(zone(&h, slot(1)));
    let mut pad = (PadDriver::default(), false);
    // The potion lifted from the first place, carried to the second and put down: it is moved
    // and selected.
    pad_a(&mut h, &state, &mut pad, true, first);
    pad_a(&mut h, &state, &mut pad, false, first);
    assert!(pad.1, "carried");
    pad_a(&mut h, &state, &mut pad, false, second);
    let put = pad_a(&mut h, &state, &mut pad, true, second);
    assert!(
        put.iter()
            .any(|r| matches!(r, UiRequest::DragDrop { item, .. } if *item == POTION))
            && put.contains(&UiRequest::Select(POTION)),
        "{put:?}"
    );
    pad_a(&mut h, &state, &mut pad, false, second);
    // The game has moved it: the helm is first now, and A there lifts the helm.
    let moved = GameState {
        pack: vec![item(HELM, "Helm"), item(POTION, "Potion")],
        ..carrying()
    };
    h.frame(&moved);
    let press = pad_a(&mut h, &moved, &mut pad, true, first);
    assert!(
        !press
            .iter()
            .any(|r| matches!(r, UiRequest::Use(_) | UiRequest::ExecuteTargetItem(_))),
        "a second press where the first was is no double-click: {press:?}"
    );
    pad_a(&mut h, &moved, &mut pad, false, first);
    assert!(
        pad.1
            && h.ui
                .drag
                .as_ref()
                .is_some_and(|d| d.item == HELM && d.active),
        "the helm is carried"
    );
}

#[test]
fn an_item_dropped_on_the_salvage_window_is_offered_to_it() {
    let (mut h, mut state) = open(&[WindowId::Inventory]);
    state.salvage = Some((ObjectId(0x8000_0099), Vec::new()));
    h.frame(&state);
    h.frame(&state);
    let from = centre(zone(&h, slot(0)));
    let to =
        h.ui.drops
            .iter()
            .rev()
            .find(|(_, d)| *d == Some(Drop::Salvage))
            .map(|(r, _)| centre(*r))
            .expect("the salvage window takes drops");
    h.move_to(from.0, from.1);
    h.press();
    h.frame(&state);
    h.move_to(to.0, to.1);
    h.frame(&state);
    h.release();
    let out = h.frame(&state);
    assert!(
        out.requests.contains(&UiRequest::SalvageList(
            dereth_client_contract::panels::salvage::SalvageAction::Add(POTION)
        )),
        "{:?}",
        out.requests
    );
}

#[test]
fn a_drag_onto_the_shortcut_bar_makes_a_shortcut_in_that_slot() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let from = centre(zone(&h, slot(0)));
    let to =
        h.ui.hud
            .drop_slots
            .iter()
            .find(|(_, s)| *s == 3)
            .map(|(r, _)| centre(*r))
            .expect("shortcut slot 3 is on screen");
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.contains(&UiRequest::DragDrop {
            item: POTION,
            target: DropTarget::ShortcutSlot(3)
        }),
        "{requests:?}"
    );
}

#[test]
fn a_click_on_a_tile_selects_its_item() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let (x, y) = centre(zone(&h, slot(1)));
    h.move_to(x, y);
    h.press();
    let pressed = h.frame(&state).requests;
    assert!(
        !pressed.contains(&UiRequest::Select(HELM)),
        "the press alone selects nothing: it may be the start of a drag"
    );
    h.release();
    let released = h.frame(&state).requests;
    assert!(released.contains(&UiRequest::Select(HELM)), "{released:?}");
}

#[test]
fn the_grid_shows_whole_rows_above_the_foot_and_scrolls_to_the_rest() {
    let mut state = carrying();
    state.pack_capacity = Some(102);
    state.pack = (0..102)
        .map(|n| item(ObjectId(0x8000_1000 + n), "Gem"))
        .collect();
    let mut h = Harness::new(Default::default());
    h.ui.windows.open(WindowId::Inventory, -1.0);
    h.frame(&state);
    h.frame(&state);
    let slots: Vec<Rect> =
        h.ui.drops
            .iter()
            .filter(|(_, t)| matches!(t, Some(Drop::Target(DropTarget::ItemListSlot { .. }))))
            .map(|(r, _)| *r)
            .collect();
    let lowest = slots.iter().map(|r| r.bottom()).fold(0.0, f32::max);
    let highest = slots.iter().map(|r| r.y).fold(f32::MAX, f32::min);
    let rows_shown = slots.len() / 8;
    assert!(
        rows_shown < 13,
        "a pack of 102 is more than one screen of rows"
    );
    assert_eq!(slots.len() % 8, 0, "only whole rows are shown");
    // The wheel over the grid brings the last row up, and it is drawn whole too.
    h.move_to(centre(slots[0]).0, centre(slots[0]).1);
    for _ in 0..20 {
        h.input.wheel = -1.0;
        h.frame(&state);
    }
    let scrolled: Vec<Rect> = h
        .ui
        .drops
        .iter()
        .filter(|(_, t)| matches!(t, Some(Drop::Target(DropTarget::ItemListSlot { index, .. })) if *index >= 96))
        .map(|(r, _)| *r)
        .collect();
    assert!(!scrolled.is_empty(), "the last row is reached");
    for r in &scrolled {
        assert!(r.y >= highest - 0.5 && r.bottom() <= lowest + 0.5, "{r:?}");
    }
}

#[test]
fn the_burden_is_worded_as_a_percentage() {
    assert_eq!(dereth_horizon::ui::panels::burden_percent(0.5), "50%");
    assert_eq!(dereth_horizon::ui::panels::burden_percent(1.234), "123%");
}

#[test]
fn a_weapon_dropped_on_the_shield_slot_is_asked_for_there_for_the_other_hand() {
    let shield = dereth_rules::slots::loc::SHIELD;
    let (mut h, mut state) = open(&[WindowId::Character, WindowId::Inventory]);
    state.era = Some(dereth_primitives::EraFeatures::ALL);
    state.pack[0].equip_locations = dereth_rules::slots::loc::MELEE_WEAPON;
    let from = centre(zone(&h, slot(0)));
    let to = centre(equip_zone(&h, Some(shield)));
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.iter().any(|r| matches!(
            r,
            UiRequest::DragDrop { item, target: DropTarget::EquipLocation { mask, .. } }
                if *item == POTION && *mask == shield
        )),
        "{requests:?}"
    );
}

#[test]
fn every_equipment_slot_takes_what_fits_it_and_refuses_the_rest() {
    use dereth_rules::slots::loc;
    let words = dereth_client_contract::panels::inventory::CANNOT_PUT_THAT_ITEM_THERE;
    for place in [
        loc::NECK_WEAR,
        loc::TRINKET_ONE,
        loc::CLOAK,
        loc::WRIST_WEAR_LEFT,
        loc::WRIST_WEAR_RIGHT,
        loc::FINGER_WEAR_LEFT,
        loc::FINGER_WEAR_RIGHT,
        loc::WEAPON_READY_SLOT,
        loc::MISSILE_AMMO,
        loc::SIGIL_ONE,
        loc::SIGIL_TWO,
        loc::SIGIL_THREE,
    ] {
        let (mut h, mut state) = open(&[]);
        state.sigil_slots = 7;
        state.era = Some(dereth_primitives::EraFeatures::ALL);
        h.ui.windows.toggle(WindowId::Character, -1.0);
        h.ui.windows.toggle(WindowId::Inventory, -1.0);
        h.frame(&state);
        h.frame(&state);
        state.pack[0].equip_locations = match place {
            loc::WRIST_WEAR_LEFT | loc::WRIST_WEAR_RIGHT => loc::WRIST_WEAR,
            loc::FINGER_WEAR_LEFT | loc::FINGER_WEAR_RIGHT => loc::FINGER_WEAR,
            loc::WEAPON_READY_SLOT => loc::MELEE_WEAPON,
            other => other,
        };
        let from = centre(zone(&h, slot(0)));
        let to = centre(equip_zone(&h, Some(place)));
        let requests = drag(&mut h, &state, from, to);
        let asked = requests.iter().find_map(|r| match r {
            // A cloak is worn, as the game wears it.
            UiRequest::DragDrop {
                item,
                target: DropTarget::EquipCanvas,
            } if *item == POTION && place == loc::CLOAK => Some((place, 0)),
            UiRequest::DragDrop {
                item,
                target: DropTarget::EquipLocation { mask, side },
            } if *item == POTION => Some((*mask, *side)),
            _ => None,
        });
        let (mask, side) = asked.unwrap_or_else(|| panic!("{place:#x}: {requests:?}"));
        assert!(
            mask & place != 0 || place == loc::WEAPON_READY_SLOT,
            "{place:#x}: {mask:#x}"
        );
        // Rings and bracelets go on the side dropped on.
        let expected = match place {
            loc::WRIST_WEAR_LEFT | loc::FINGER_WEAR_LEFT => 1,
            loc::WRIST_WEAR_RIGHT | loc::FINGER_WEAR_RIGHT => 2,
            _ => 0,
        };
        assert_eq!(side, expected, "{place:#x}");
        // The helm fits none of these.
        state.pack[1].equip_locations = loc::HEAD_WEAR;
        h.frame(&state);
        let from = centre(zone(&h, slot(1)));
        let to = centre(equip_zone(&h, Some(place)));
        let requests = drag(&mut h, &state, from, to);
        assert!(said(&requests, words), "{place:#x}: {requests:?}");
        assert!(
            !requests
                .iter()
                .any(|r| matches!(r, UiRequest::DragDrop { .. })),
            "{place:#x}: {requests:?}"
        );
    }
}

#[test]
fn the_figure_takes_a_weapon_and_refuses_what_cannot_be_worn_or_wielded() {
    let words = dereth_client_contract::panels::inventory::CANNOT_PUT_THAT_ITEM_THERE;
    let (mut h, mut state) = open(&[WindowId::Character, WindowId::Inventory]);
    state.pack[0].equip_locations = dereth_rules::slots::loc::MELEE_WEAPON;
    let from = centre(zone(&h, slot(0)));
    let to = centre(equip_zone(&h, None));
    let requests = drag(&mut h, &state, from, to);
    assert!(
        requests.iter().any(|r| matches!(
            r,
            UiRequest::DragDrop { item, target: DropTarget::EquipLocation { .. } } if *item == POTION
        )),
        "{requests:?}"
    );
    let from = centre(zone(&h, slot(1)));
    let requests = drag(&mut h, &state, from, to);
    assert!(said(&requests, words), "{requests:?}");
}

#[test]
fn a_double_click_on_equipment_with_something_in_its_way_takes_that_off_first() {
    let (mut h, mut state) = open(&[WindowId::Inventory]);
    let head = dereth_rules::slots::loc::HEAD_WEAR;
    state.pack_capacity = Some(102);
    state.pack[0].equip_locations = head;
    let mut old = item(ObjectId(0x8000_0099), "Old Helm");
    old.equip_locations = head;
    old.worn = head;
    state.equipped = vec![old.clone()];
    let (x, y) = centre(zone(&h, slot(0)));
    h.move_to(x, y);
    h.press();
    h.input.double = true;
    let requests = h.frame(&state).requests;
    assert!(
        requests.iter().any(|r| matches!(
            r,
            UiRequest::DragDrop { item, target: DropTarget::Container(c) }
                if *item == old.id && *c == ME
        )),
        "{requests:?}"
    );
    assert!(!requests.contains(&UiRequest::Use(POTION)), "{requests:?}");
}

#[test]
fn with_one_inventory_window_the_inventory_is_the_character_window_with_the_packs_under_the_figure()
{
    let (mut h, state) = open(&[]);
    h.ui.options.one_inventory = true;
    h.frame(&state);
    h.ui.windows.toggle(WindowId::Inventory, -1.0);
    h.frame(&state);
    h.frame(&state);
    let rects = h.ui.windows.rects(1.0);
    assert_eq!(
        rects.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [WindowId::Character]
    );
    let window = rects[0].1;
    assert!(window.w < 450.0, "one column: {window:?}");
    assert!(window.h > 800.0, "tall, for the pack's rows: {window:?}");
    // The open pack takes a drop, inside the window and below its middle.
    assert!(
        h.ui.drops
            .iter()
            .any(|(r, d)| matches!(d, Some(Drop::Target(_)))
                && window.contains(r.x, r.y)
                && r.y > window.y + window.h / 2.0),
        "{:?}",
        h.ui.drops
    );
    // The Skills tab, third of the four along the top, puts the packs away.
    let packs_shown = |h: &Harness| {
        h.ui.drops
            .iter()
            .any(|(r, d)| matches!(d, Some(Drop::Target(_))) && window.contains(r.x, r.y))
    };
    h.move_to(window.x + 252.0, window.y + 45.0);
    h.press();
    h.frame(&state);
    h.release();
    h.frame(&state);
    h.frame(&state);
    assert!(!packs_shown(&h), "{:?}", h.ui.drops);
    // Asked for again, the Inventory turns back to them and the window stays.
    h.ui.windows.toggle(WindowId::Inventory, -1.0);
    h.frame(&state);
    h.frame(&state);
    assert!(h.ui.windows.is_open(WindowId::Character));
    assert!(packs_shown(&h), "{:?}", h.ui.drops);
    h.ui.windows.toggle(WindowId::Inventory, -1.0);
    assert!(!h.ui.windows.is_open(WindowId::Character));
}

#[test]
fn a_mark_key_marks_the_thing_under_the_pointer() {
    let (mut h, state) = open(&[WindowId::Inventory]);
    let (x, y) = centre(zone(&h, slot(0)));
    h.move_to(x, y);
    h.frame(&state);
    h.input
        .actions
        .push(dereth_client_contract::actions::dereth::MARK_TO_KEEP.0);
    let requests = h.frame(&state).requests;
    assert!(
        requests.contains(&UiRequest::MarkItems {
            items: vec![POTION],
            mark: Some(dereth_client_contract::ItemMark::Keep),
        }),
        "{requests:?}"
    );
}

#[test]
fn a_shift_click_offers_a_thing_in_the_open_trade() {
    let (mut h, mut state) = open(&[WindowId::Inventory]);
    state.trade = Some(dereth_client_contract::view::TradeView {
        open: true,
        ..Default::default()
    });
    h.frame(&state);
    h.frame(&state);
    let (x, y) = centre(zone(&h, slot(0)));
    h.move_to(x, y);
    h.input.shift = true;
    h.press();
    let mut requests = h.frame(&state).requests;
    h.release();
    requests.extend(h.frame(&state).requests);
    assert!(
        requests.contains(&UiRequest::TradeAddItem {
            item: POTION,
            position: 0
        }),
        "{requests:?}"
    );
}
