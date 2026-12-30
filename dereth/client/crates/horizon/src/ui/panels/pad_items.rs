//! What gamepad mode adds to the item windows: X on an item (or a pack, or a thing in an open
//! chest or corpse) opens a small menu of what can be done with it, and a split is a box of its
//! own, driven by the pad.

use dereth_client_contract::panels::salvage::SalvageAction;
use dereth_client_contract::view::{DropTarget, ItemMark};
use dereth_client_contract::UiRequest;
use dereth_primitives::ObjectId;
use dereth_rules::slots::loc;

use super::{WindowId, Windows};
use crate::art::Family;
use crate::draw::Rect;
use crate::ui::game::{GameState, Item, Relation};
use crate::ui::kit::{self, Ctx};
use crate::ui::nav::PanelKind;
use crate::ui::paint::{Align, Painter, TextStyle};
use crate::ui::Outcome;

/// The salvaging tool's weenie class.
pub const UST: u32 = 20646;

/// The salvaging skill's name, as the character window lists it.
const SALVAGING: &str = "Salvaging";

/// An entry of the item menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemAct {
    Use,
    Equip,
    Unequip,
    Give,
    Drop,
    /// Put into the chest or corpse open.
    Put,
    /// Take out of the chest or corpse open, into the main pack.
    Take,
    /// Pick up a thing on the ground, into the main pack.
    PickUp,
    Split,
    Sell,
    /// Mark it to sell later.
    MarkSale,
    /// Mark it to be kept from selling and salvaging.
    MarkKeep,
    Unmark,
    Salvage,
    Examine,
    SetToHotbar,
    /// Pick a pack up to put it down at another place among the packs.
    Move,
    /// Open a container in the world (use it).
    Open,
    /// Put what a pack holds on the shop's list.
    SellContents,
    /// Make it the selection (nothing else the pad does to an item selects it).
    SetAsTarget,
}

impl ItemAct {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Use => "Use",
            Self::Move => "Move",
            Self::Open => "Open",
            Self::SellContents => "Sell Contents",
            Self::SetAsTarget => "Set as Target",
            Self::Equip => "Equip",
            Self::Unequip => "Unequip",
            Self::MarkSale => "Mark to Sell",
            Self::MarkKeep => "Keep",
            Self::Unmark => "Unmark",
            Self::Give => "Give",
            Self::Drop => "Drop",
            Self::Put => "Put",
            Self::Take => "Take",
            Self::PickUp => "Pick Up",
            Self::Split => "Split",
            Self::Sell => "Sell",
            Self::Salvage => "Salvage",
            Self::Examine => "Examine",
            Self::SetToHotbar => "Set to Hotbar",
        }
    }
}

/// The item menu, open on an item.
#[derive(Debug, Clone)]
pub struct ItemMenu {
    pub item: Item,
    /// The tile it was opened from, which it stands beside.
    pub at: Rect,
    /// Opened on the selection in the world rather than on an item in a window.
    pub world: bool,
}

/// What can be done with the selection in the world:
/// - a container (a corpse, a chest, a pack on the ground) is opened, picked up where it can be
///   (a pack), and examined;
/// - a thing on the ground is picked up and examined;
/// - anything else (a person, a creature, a door, a portal) is used and examined.
#[must_use]
pub fn world_acts(state: &GameState) -> Vec<(ItemAct, bool)> {
    let mut v = Vec::new();
    if state.target_container {
        v.push((ItemAct::Open, true));
        if !state.target_stuck {
            v.push((ItemAct::PickUp, true));
        }
    } else if state.target_pickable {
        v.push((ItemAct::PickUp, true));
    } else {
        v.push((ItemAct::Use, true));
    }
    v.push((ItemAct::Examine, true));
    v
}

/// Where the item menu is opened, which changes what it offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Situation {
    /// A shop is open: things can be sold.
    pub shop: bool,
    /// The salvage window is open.
    pub salvaging: bool,
}

/// The places on the body that hold one thing each: the head, hands and feet, and armour's
/// places (chest, abdomen, arms, legs). Clothing worn under armour (shirts, trousers) is left
/// out: what it covers says what is in its way.
const BODY: u32 = loc::HEAD_WEAR | loc::HAND_WEAR | loc::FOOT_WEAR | loc::ARMOR;

/// Said when what would come off has nowhere to go.
pub const NO_ROOM: &str = "Your packs are full: nothing was taken off";
/// Said when a second thing is put on while the last is still going on.
pub const STILL_CHANGING: &str = "You can only move or use one item at a time";
/// Said when a thing would not go on and what came off for it is put back.
pub const PUTTING_BACK: &str = "That would not go on: putting your things back on";

/// The chat channel the game's own refusals are said on.
const REFUSALS: u32 = 0x1A;

/// A line of the interface's own in the chat, as the game says a refusal.
#[must_use]
pub fn say(text: impl Into<String>) -> UiRequest {
    UiRequest::DisplayChatText {
        feedback: dereth_client_contract::feedback::Feedback::WARNING,
        channel: REFUSALS,
        text: text.into(),
    }
}

/// Every item carried or worn.
fn owned(state: &GameState) -> impl Iterator<Item = &Item> {
    state
        .pack
        .iter()
        .chain(state.side_packs.iter().flat_map(|(_, items)| items.iter()))
        .chain(state.equipped.iter())
}

/// Whether `item` is carried in a pack, rather than worn or lying somewhere else.
#[must_use]
pub fn in_packs(state: &GameState, item: &Item) -> bool {
    state
        .pack
        .iter()
        .chain(state.side_packs.iter().flat_map(|(_, items)| items.iter()))
        .any(|i| i.id == item.id)
}

fn dual_wield(state: &GameState) -> bool {
    state.era.is_some_and(|f| f.dual_wield)
}

/// Whether `item` can be dropped on the slot of `slot`: it is worn or wielded there, or it is a
/// weapon for the other hand on the shield's slot in a world with dual wield.
#[must_use]
pub fn fits(state: &GameState, item: &Item, slot: u32) -> bool {
    item.equip_locations & slot != 0
        || (slot == loc::SHIELD
            && dual_wield(state)
            && item.equip_locations & loc::MELEE_WEAPON != 0)
}

/// Where `item` goes when put on, dropped on the slot `at` (`None` for the figure, a
/// double-click or the menu): the places asked for, and the side of a ring or bracelet.
///
/// A ring or bracelet goes on the side it is dropped on; else on an empty side, the right one
/// first; else it takes the place of the right one.
#[must_use]
pub fn place(state: &GameState, item: &Item, at: Option<u32>) -> (u32, u32) {
    let valid = item.equip_locations;
    let at = at.unwrap_or(0);
    if valid & loc::WEARABLE != 0 {
        return (valid, 0);
    }
    for (pair, left, right) in [
        (loc::WRIST_WEAR, loc::WRIST_WEAR_LEFT, loc::WRIST_WEAR_RIGHT),
        (
            loc::FINGER_WEAR,
            loc::FINGER_WEAR_LEFT,
            loc::FINGER_WEAR_RIGHT,
        ),
    ] {
        if valid & pair == 0 {
            continue;
        }
        let free =
            |side: u32| valid & side != 0 && !state.equipped.iter().any(|e| e.worn & side != 0);
        let side = if at & valid & pair != 0 {
            at & valid & pair
        } else if free(right) {
            right
        } else if free(left) {
            left
        } else if valid & right != 0 {
            right
        } else {
            left
        };
        return (side, if side == left { 1 } else { 2 });
    }
    if valid & loc::MELEE_WEAPON != 0
        && dual_wield(state)
        && (at == loc::SHIELD || item.wield.left_hand)
    {
        return (loc::SHIELD, 0);
    }
    for mask in [loc::SHIELD, loc::MISSILE_AMMO, loc::WEAPON_READY_SLOT] {
        if valid & mask != 0 {
            return (valid & mask, 0);
        }
    }
    (if valid & at != 0 { valid & at } else { valid }, 0)
}

/// The request that puts `item` on at `(mask, side)`: what is worn goes on the figure, where the
/// game puts it in every place it covers; what is wielded or hung on goes to its slot.
fn put_on(item: &Item, (mask, side): (u32, u32)) -> UiRequest {
    UiRequest::DragDrop {
        item: item.id,
        target: if item.equip_locations & loc::WEARABLE != 0 {
            DropTarget::EquipCanvas
        } else {
            DropTarget::EquipLocation { mask, side }
        },
    }
}

/// Whether two stacks of one thing are joined rather than one taking the other's place.
fn joins(worn: &Item, item: &Item) -> bool {
    worn.wcid == item.wcid && (worn.stack.unwrap_or(0) > 1 || item.stack.unwrap_or(0) > 1)
}

/// What has to come off before `item` goes on at `at`, in the order it comes off, by the
/// game's rules:
/// - clothing and armour: whatever covers a part of the body `item` covers, or holds one of its
///   places on the body (a shirt and the armour over it cover different things);
/// - a ring or bracelet: what is on the side it goes to;
/// - ammunition: the other ammunition (more of the same is joined to it);
/// - a shield, or a weapon for the other hand: what is in the shield's place;
/// - a weapon: what is held, with the shield where the weapon rules one out and the ammunition
///   where it is the wrong kind;
/// - anything else: what is in its place.
#[must_use]
pub fn blockers(state: &GameState, item: &Item, at: Option<u32>) -> Vec<ObjectId> {
    let others = || {
        state
            .equipped
            .iter()
            .filter(|e| e.id != item.id && e.worn != 0)
    };
    let in_places = |places: u32| -> Vec<ObjectId> {
        others()
            .filter(|e| e.worn & places != 0)
            .map(|e| e.id)
            .collect()
    };
    let valid = item.equip_locations;
    if valid & loc::WEARABLE != 0 {
        let places = valid & (BODY | loc::CLOAK);
        return others()
            .filter(|e| e.worn & loc::WEARABLE != 0)
            .filter(|e| e.coverage & item.coverage != 0 || e.worn & places != 0)
            .map(|e| e.id)
            .collect();
    }
    let (mask, _) = place(state, item, at);
    if mask & loc::MISSILE_AMMO != 0 {
        return others()
            .filter(|e| e.worn & loc::MISSILE_AMMO != 0 && !joins(e, item))
            .map(|e| e.id)
            .collect();
    }
    if mask & loc::WEAPON_READY_SLOT == 0 {
        return in_places(mask);
    }
    let mut off = Vec::new();
    if item.wield.blocks_shield {
        off.extend(in_places(loc::SHIELD));
    }
    let ammo = item.wield.ammo_type;
    if ammo != 0 {
        off.extend(
            others()
                .filter(|e| e.worn & loc::MISSILE_AMMO != 0 && e.wield.ammo_type != ammo)
                .map(|e| e.id),
        );
    }
    off.extend(
        others()
            .filter(|e| e.worn & loc::WEAPON_READY_SLOT != 0 && !joins(e, item))
            .map(|e| e.id),
    );
    off
}

/// The packs with room, the main pack first, and how many more things each holds.
fn room(state: &GameState) -> Vec<(ObjectId, usize)> {
    let free = |capacity: u32, held: usize| {
        usize::try_from(capacity)
            .unwrap_or(usize::MAX)
            .saturating_sub(held)
    };
    let main = state.player_id.map(|me| {
        (
            me,
            free(state.pack_capacity.unwrap_or(102), state.pack.len()),
        )
    });
    main.into_iter()
        .chain(state.side_packs.iter().filter_map(|(pack, items)| {
            let capacity = u32::try_from(pack.decoration?.items_capacity).ok()?;
            Some((pack.id, free(capacity, items.len())))
        }))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// The request that takes `id` off into a pack with room.
fn take_off(state: &GameState, id: ObjectId) -> UiRequest {
    UiRequest::DragDrop {
        item: id,
        target: room(state)
            .first()
            .map_or(DropTarget::BackpackButton, |(pack, _)| {
                DropTarget::Container(*pack)
            }),
    }
}

/// Where a swap has got to.
#[derive(Debug, Clone, PartialEq)]
enum Stage {
    /// Taking off what is in the way, one thing at a time: the game takes no second move
    /// until the first is answered.
    Off(usize),
    /// The new thing is on its way.
    On,
    /// It would not go on: what was worn before goes back, one thing at a time.
    Back(Vec<(ObjectId, u32)>),
}

/// A thing to put on in place of others, while the moves go on.
#[derive(Debug, Clone, PartialEq)]
pub struct EquipWaiting {
    item: ObjectId,
    wcid: u32,
    /// The request that puts it on.
    wear: UiRequest,
    off: Vec<ObjectId>,
    /// What was worn when it was asked for, and where.
    worn_before: Vec<(ObjectId, u32)>,
    stage: Stage,
    /// When the move under way was asked for.
    since: f64,
    /// The game has shown the thing under way as moving.
    moving: bool,
    /// When it stopped showing that without having moved.
    stopped: Option<f64>,
}

/// How long a move is waited for, how long one that never shows as moving is, and how long
/// after the game stops showing it as moving its place is waited on, in seconds.
const EQUIP_WAIT: f64 = 5.0;
const EQUIP_WAIT_MOVING: f64 = 10.0;
const REFUSED_WAIT: f64 = 0.5;

fn is_worn(state: &GameState, id: ObjectId) -> bool {
    state.equipped.iter().any(|e| e.id == id && e.worn != 0)
}

impl EquipWaiting {
    /// A move has been asked for: wait for it afresh.
    fn asked(&mut self, now: f64) {
        self.since = now;
        self.moving = false;
        self.stopped = None;
    }

    /// Whether the move of `id` under way is not going to happen.
    fn refused(&mut self, state: &GameState, id: ObjectId, now: f64) -> bool {
        let moving = owned(state)
            .find(|i| i.id == id)
            .is_some_and(crate::ui::panels::items::waiting);
        if moving {
            self.moving = true;
            self.stopped = None;
            now - self.since >= EQUIP_WAIT_MOVING
        } else if self.moving {
            now - *self.stopped.get_or_insert(now) >= REFUSED_WAIT
        } else {
            now - self.since >= EQUIP_WAIT
        }
    }

    /// The new thing did not go on, or something would not come off: put back what was worn.
    fn put_back(&mut self, state: &GameState, now: f64) -> (Vec<UiRequest>, bool) {
        let mut back: Vec<(ObjectId, u32)> = self
            .worn_before
            .iter()
            .copied()
            .filter(|(id, _)| *id != self.item && !is_worn(state, *id))
            .collect();
        // The weapon first: a shield or ammunition goes back beside it.
        back.sort_by_key(|(_, worn)| worn & loc::WEAPON_READY_SLOT == 0);
        let mut requests = Vec::new();
        if !back.is_empty() {
            requests.push(say(PUTTING_BACK));
        }
        let more = self.send_back(state, back, now, &mut requests);
        (requests, more)
    }

    /// Ask for the first of `back` to be put on again.
    fn send_back(
        &mut self,
        state: &GameState,
        mut back: Vec<(ObjectId, u32)>,
        now: f64,
        requests: &mut Vec<UiRequest>,
    ) -> bool {
        while let Some(&(id, worn)) = back.first() {
            let Some(item) = owned(state).find(|i| i.id == id) else {
                back.remove(0);
                continue;
            };
            let side = if worn & (loc::WRIST_WEAR_LEFT | loc::FINGER_WEAR_LEFT) != 0 {
                1
            } else if worn & (loc::WRIST_WEAR_RIGHT | loc::FINGER_WEAR_RIGHT) != 0 {
                2
            } else {
                0
            };
            requests.push(put_on(item, (worn, side)));
            self.stage = Stage::Back(back);
            self.asked(now);
            return true;
        }
        false
    }
}

/// Put `item` on, dropped on the slot `at` (`None` for the figure, a double-click or the menu),
/// taking off what is in the way first and putting it back if `item` will not go on (see
/// [`equip_step`]). With nothing in the way, or for a thing already worn, not carried, or that
/// the game would refuse whatever came off, it is the game's own request and nothing more.
#[must_use]
pub fn equip(
    state: &GameState,
    item: &Item,
    at: Option<u32>,
    now: f64,
) -> (Vec<UiRequest>, Option<EquipWaiting>) {
    let wear = put_on(item, place(state, item, at));
    if item.worn != 0 || item.wield.refused || !in_packs(state, item) {
        return (vec![wear], None);
    }
    let off = blockers(state, item, at);
    if off.is_empty() {
        return (vec![wear], None);
    }
    if room(state).iter().map(|(_, n)| *n).sum::<usize>() < off.len() {
        return (vec![say(NO_ROOM)], None);
    }
    (
        vec![take_off(state, off[0])],
        Some(EquipWaiting {
            item: item.id,
            wcid: item.wcid,
            wear,
            off,
            worn_before: state.equipped.iter().map(|e| (e.id, e.worn)).collect(),
            stage: Stage::Off(0),
            since: now,
            moving: false,
            stopped: None,
        }),
    )
}

/// A swap a frame later: the requests now due, and whether there is more to do.
pub fn equip_step(
    state: &GameState,
    waiting: &mut EquipWaiting,
    now: f64,
) -> (Vec<UiRequest>, bool) {
    match waiting.stage.clone() {
        Stage::Off(n) => {
            // The new thing has gone from the packs (dropped, or the character has left).
            if !owned(state).any(|i| i.id == waiting.item) {
                return waiting.put_back(state, now);
            }
            let id = waiting.off[n];
            if is_worn(state, id) {
                if waiting.refused(state, id, now) {
                    return waiting.put_back(state, now);
                }
                return (Vec::new(), true);
            }
            waiting.asked(now);
            if let Some(&next) = waiting.off.get(n + 1) {
                waiting.stage = Stage::Off(n + 1);
                (vec![take_off(state, next)], true)
            } else {
                waiting.stage = Stage::On;
                (vec![waiting.wear.clone()], true)
            }
        }
        Stage::On => {
            // Part of a stack goes on as a new object of the same kind.
            let on = is_worn(state, waiting.item)
                || (!owned(state).any(|i| i.id == waiting.item)
                    && state.equipped.iter().any(|e| e.wcid == waiting.wcid));
            if on {
                return (Vec::new(), false);
            }
            if waiting.refused(state, waiting.item, now) {
                return waiting.put_back(state, now);
            }
            (Vec::new(), true)
        }
        Stage::Back(mut back) => {
            let Some(&(id, _)) = back.first() else {
                return (Vec::new(), false);
            };
            let mut requests = Vec::new();
            if !is_worn(state, id) {
                if !waiting.refused(state, id, now) {
                    return (Vec::new(), true);
                }
                if let Some(item) = owned(state).find(|i| i.id == id) {
                    requests.push(say(format!("Could not put {} back on", item.name)));
                }
            }
            back.remove(0);
            let more = waiting.send_back(state, back, now, &mut requests);
            (requests, more)
        }
    }
}

/// Mark `id` as `asked`; asked for the mark it has, the mark comes off.
#[must_use]
pub fn toggle_mark(item: &Item, asked: ItemMark) -> UiRequest {
    UiRequest::MarkItems {
        items: vec![item.id],
        mark: (item.mark != Some(asked)).then_some(asked),
    }
}

/// Marked things being moved out of the main pack into the side packs, one at a time: the
/// game takes the next move once the last is done.
#[derive(Debug, Clone, PartialEq)]
pub struct Stow {
    /// The pack asked for; the others take what it has no room for.
    pub into: Option<ObjectId>,
    pub items: Vec<ObjectId>,
    /// The thing on its way, and when it was asked for.
    pub sent: Option<(ObjectId, f64)>,
}

/// How long a move is waited for before going on to the next.
const STOW_WAIT: f64 = 3.0;

/// What in the main pack is marked to sell or salvage, and so can be stowed.
#[must_use]
pub fn stowable(state: &GameState) -> Vec<ObjectId> {
    state
        .pack
        .iter()
        .filter(|i| {
            matches!(i.mark, Some(ItemMark::Sell | ItemMark::Salvage)) && !i.container && !i.offered
        })
        .map(|i| i.id)
        .collect()
}

/// The side pack a stowed thing goes to: `into` while it has room, else the first that has.
#[must_use]
pub fn stow_room(state: &GameState, into: Option<ObjectId>) -> Option<ObjectId> {
    let room = |(pack, items): &&(Item, Vec<Item>)| {
        pack.decoration
            .is_some_and(|d| usize::try_from(d.items_capacity).is_ok_and(|c| items.len() < c))
    };
    state
        .side_packs
        .iter()
        .filter(|(p, _)| Some(p.id) == into)
        .find(room)
        .or_else(|| state.side_packs.iter().find(room))
        .map(|(p, _)| p.id)
}

/// The next step of `stow`: the move to ask for, if one is due, and whether there is more to do.
pub fn stow_step(state: &GameState, stow: &mut Stow, now: f64) -> (Option<UiRequest>, bool) {
    if let Some((item, since)) = stow.sent {
        if state.pack.iter().any(|i| i.id == item) && now - since < STOW_WAIT {
            return (None, true);
        }
        stow.sent = None;
    }
    let left = stowable(state);
    while let Some(item) = stow.items.pop() {
        if !left.contains(&item) {
            continue;
        }
        let Some(pack) = stow_room(state, stow.into) else {
            return (None, false);
        };
        stow.sent = Some((item, now));
        return (
            Some(UiRequest::DragDrop {
                item,
                target: DropTarget::Container(pack),
            }),
            true,
        );
    }
    (None, false)
}

/// The Ust the character carries, if it carries one.
#[must_use]
pub fn ust(state: &GameState) -> Option<ObjectId> {
    state
        .pack
        .iter()
        .chain(state.side_packs.iter().flat_map(|(_, items)| items.iter()))
        .find(|i| i.wcid == UST)
        .map(|i| i.id)
}

/// Whether the character can salvage now: the salvage window is open, or salvaging is trained
/// and an Ust is carried.
#[must_use]
pub fn can_salvage(state: &GameState, salvaging: bool) -> bool {
    salvaging
        || (ust(state).is_some()
            && state
                .skills
                .iter()
                .any(|s| s.name == SALVAGING && s.training >= 2))
}

/// What can be done with `item` now, and whether each can be chosen.
///
/// A thing in the chest or corpse open is taken or examined. Anything else is used (not a pack),
/// worn or wielded (where its description says it can be) or taken off, given (greyed until a
/// person is selected, and when it is attuned), dropped (put in the chest or corpse open, while
/// one is; greyed when attuned), split (a stack), sold (to the shop open), salvaged (when the
/// character can salvage; not a focus, which holds nothing), examined, or set to a cross hotbar.
/// What is worn is not given, dropped or salvaged.
#[must_use]
pub fn acts(state: &GameState, item: &Item, at: Situation) -> Vec<(ItemAct, bool)> {
    if state.loot_items().any(|i| i.id == item.id) {
        return vec![(ItemAct::Take, true), (ItemAct::Examine, true)];
    }
    let mut v = Vec::new();
    // The main pack is the character itself; what is worn or can be is put on and taken off
    // rather than used.
    let main_pack = state.player_id == Some(item.id)
        || state.main_pack.as_ref().is_some_and(|m| m.id == item.id);
    let equipment = item.worn != 0 || item.equip_locations != 0;
    if !item.container && !equipment {
        v.push((ItemAct::Use, true));
    }
    if item.worn != 0 {
        v.push((ItemAct::Unequip, true));
    } else if item.equip_locations != 0 {
        v.push((ItemAct::Equip, true));
    }
    // What is worn is taken off first: it is not given, dropped or salvaged from where it is.
    let worn = item.worn != 0;
    if !worn && !main_pack {
        // An attuned item keeps both entries, greyed: what is learned of it later (on examining
        // it) never takes entries away.
        let to_person = state.target.as_ref().is_some_and(|t| {
            t.id != item.id && matches!(t.relation, Relation::Npc | Relation::Player)
        });
        v.push((ItemAct::Give, to_person && !item.attuned));
        v.push((
            if state.loot.is_some() {
                ItemAct::Put
            } else {
                ItemAct::Drop
            },
            !item.attuned,
        ));
    }
    if item.stack.is_some_and(|n| n > 1) {
        v.push((ItemAct::Split, true));
    }
    // A pack or a focus beside the main pack can be moved to another place among them.
    if item.container && !main_pack && state.side_packs.iter().any(|(p, _)| p.id == item.id) {
        v.push((ItemAct::Move, true));
    }
    // To the shop open: a pack with things in it puts its things on the list, as the game does
    // with a pack dropped on the list (the pack itself is sold empty).
    if at.shop && !worn {
        let full = state
            .side_packs
            .iter()
            .any(|(p, items)| p.id == item.id && !items.is_empty());
        v.push((
            if full {
                ItemAct::SellContents
            } else {
                ItemAct::Sell
            },
            true,
        ));
    }
    if can_mark(state, item) {
        if item.mark.is_some() {
            v.push((ItemAct::Unmark, true));
        }
        if item.mark != Some(ItemMark::Sell) {
            v.push((ItemAct::MarkSale, true));
        }
        if item.mark != Some(ItemMark::Keep) {
            v.push((ItemAct::MarkKeep, true));
        }
    }
    let focus = item.container
        && item
            .decoration
            .as_ref()
            .is_some_and(|d| d.items_capacity == 0);
    if !worn && !focus && item.wcid != UST && can_salvage(state, at.salvaging) {
        v.push((ItemAct::Salvage, true));
    }
    v.push((ItemAct::Examine, true));
    v.push((ItemAct::SetAsTarget, true));
    v.push((ItemAct::SetToHotbar, true));
    v
}

/// Whether `item` can be marked: carried in a pack, and no pack itself.
#[must_use]
pub fn can_mark(state: &GameState, item: &Item) -> bool {
    !item.container
        && state
            .pack
            .iter()
            .chain(state.side_packs.iter().flat_map(|(_, items)| items.iter()))
            .any(|i| i.id == item.id)
}

/// The name the pad's split box is known by.
pub const SPLIT: &str = "Split";

/// Where a split puts what it takes off `item`: the first empty place after the things in
/// `item`'s own pack, as a drop of part of the stack there does.
#[must_use]
pub fn split_place(state: &GameState, item: &Item) -> DropTarget {
    let packs = std::iter::once((state.player_id.unwrap_or_default(), &state.pack))
        .chain(state.side_packs.iter().map(|(p, items)| (p.id, items)));
    for (container, items) in packs {
        if items.iter().any(|i| i.id == item.id) {
            let n = u32::try_from(items.len()).unwrap_or(0);
            return DropTarget::ItemListSlot {
                container,
                under: None,
                index: n,
                num_ui_items: n,
                dragged_is_container: false,
                container_list: false,
            };
        }
    }
    DropTarget::BackpackButton
}

/// The width of the item menu, and a row's height, in layout units.
const MENU_W: f32 = 190.0;
const ROW_H: f32 = 26.0;

impl Windows {
    /// Open the item menu on `item`, drawn at `at`.
    pub(super) fn open_item_menu(&mut self, item: &Item, at: Rect) {
        self.item_menu = Some(ItemMenu {
            item: item.clone(),
            at,
            world: false,
        });
    }

    /// Open the item menu on the selection in the world.
    /// Open the item menu on the selection in the world, hanging from `at` (where it stands on
    /// screen), or a little right of the middle of the screen where that is not known.
    pub fn open_world_menu(&mut self, target: &crate::ui::game::Target, at: Option<(f32, f32)>) {
        let mut item = target.look.clone().unwrap_or_else(|| Item {
            name: target.name.clone(),
            ..Item::default()
        });
        item.id = target.id;
        self.item_menu = Some(ItemMenu {
            item,
            at: at.map_or_else(Rect::default, |(x, y)| {
                Rect::new(x - 20.0, y - 20.0, 40.0, 40.0)
            }),
            world: true,
        });
    }

    /// The item menu and the split box, over every window, while one is open; and a salvage
    /// waiting for the salvage window to open.
    pub(super) fn pad_item_boxes(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        out: &mut Outcome,
    ) {
        self.pad_box = None;
        if let Some(mut waiting) = self.equip_waiting.take() {
            let (requests, more) = equip_step(state, &mut waiting, ctx.time);
            out.requests.extend(requests);
            if more {
                self.equip_waiting = Some(waiting);
            }
        }
        if let Some(mut stow) = self.stow.take() {
            let (request, more) = stow_step(state, &mut stow, ctx.time);
            out.requests.extend(request);
            if more {
                self.stow = Some(stow);
            }
        }
        if let Some(item) = self
            .salvage_waiting
            .filter(|_| self.is_open(WindowId::Salvage))
        {
            self.salvage_waiting = None;
            out.requests
                .push(UiRequest::SalvageList(SalvageAction::Add(item)));
        }
        self.item_menu_box(p, ctx, state, out);
        self.split_box(p, ctx, state, out);
    }

    /// Use `item`: an Ust used while the salvage window is open closes it instead.
    pub(super) fn use_item(&mut self, state: &GameState, item: &Item, now: f64, out: &mut Outcome) {
        if item.wcid == UST && self.is_open(WindowId::Salvage) {
            out.requests
                .push(UiRequest::SalvageList(SalvageAction::Close));
            self.toggle(WindowId::Salvage, now);
            return;
        }
        // Equipment in the packs is swapped for what is in its way; with nothing there, it is
        // used, as the game does.
        if !state.targeting
            && item.worn == 0
            && item.equip_locations != 0
            && !item.container
            && !item.wield.refused
            && in_packs(state, item)
            && !blockers(state, item, None).is_empty()
        {
            self.put_on(state, item, None, now, out);
            return;
        }
        out.requests.push(if state.targeting {
            UiRequest::ExecuteTargetItem(item.id)
        } else {
            UiRequest::Use(item.id)
        });
    }

    /// Put `item` on, dropped on the slot `at` (see [`equip`]), one swap at a time.
    fn put_on(
        &mut self,
        state: &GameState,
        item: &Item,
        at: Option<u32>,
        now: f64,
        out: &mut Outcome,
    ) {
        if self.equip_waiting.is_some() {
            out.requests.push(say(STILL_CHANGING));
            return;
        }
        let (requests, waiting) = equip(state, item, at, now);
        out.requests.extend(requests);
        self.equip_waiting = waiting;
    }

    /// `item` was dropped on the figure (`at` is `None`) or on the slot of `at`. A thing that
    /// does not go there is refused in the game's words.
    pub fn equip_dropped(
        &mut self,
        state: &GameState,
        item: &Item,
        at: Option<u32>,
        now: f64,
        out: &mut Outcome,
    ) {
        if !at.map_or(item.equip_locations != 0, |slot| fits(state, item, slot)) {
            out.requests.push(say(
                dereth_client_contract::panels::inventory::CANNOT_PUT_THAT_ITEM_THERE,
            ));
            return;
        }
        self.put_on(state, item, at, now, out);
    }

    /// The item menu: a small list on the soft notice ground beside the item, the item's name
    /// over its rows, the row the focus is on lit as a hotbar slot's name is. The pad's cancel,
    /// or the focus leaving it, closes it.
    fn item_menu_box(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        out: &mut Outcome,
    ) {
        let Some(menu) = self.item_menu.clone() else {
            return;
        };
        let k = p.scale;
        let at = Situation {
            shop: self.is_open(WindowId::Vendor),
            salvaging: self.is_open(WindowId::Salvage),
        };
        let list = if menu.world {
            world_acts(state)
        } else {
            acts(state, &menu.item, at)
        };
        // Drawn as a dropdown's open list hanging from the item: the same plain dark ground,
        // rows and highlight, under the item (over it where there is no room below); for the
        // selection in the world, a little right of the middle of the screen.
        let row_h = ROW_H * k;
        #[allow(clippy::cast_precision_loss)]
        let h = row_h * list.len() as f32 + 6.0 * k;
        let w = (MENU_W * k).max(menu.at.w);
        let (x, y) = if menu.world && menu.at.w <= 0.0 {
            (p.screen.0 / 2.0 + 60.0 * k, p.screen.1 / 2.0 - h / 2.0)
        } else {
            let below = menu.at.bottom() + 2.0 * k;
            let y = if below + h <= p.screen.1 || menu.at.y - h - 2.0 * k < 0.0 {
                below
            } else {
                menu.at.y - h - 2.0 * k
            };
            (menu.at.x.min(p.screen.0 - w), y)
        };
        let rect = Rect::new(x, y, w, h);
        self.pad_box = Some(rect);
        if ctx
            .input
            .pad
            .close
            .is_some_and(|r| (r.x - rect.x).abs() < 1.0 && (r.y - rect.y).abs() < 1.0)
        {
            ctx.input.pad.close = None;
            self.item_menu = None;
            return;
        }
        ctx.input.nav.layer(rect, "Item Menu", PanelKind::Window);
        p.fill(rect, 0xFF12_161C);
        kit::plain_ground(p, rect);
        let row_style =
            TextStyle::new(Family::Body, 13.0, ctx.colours.text()).edge(ctx.colours.edge());
        let off = row_style.colour(ctx.colours.dim());
        let mut chosen = None;
        for (i, (act, enabled)) in list.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let r = Rect::new(
                x + 3.0 * k,
                y + 3.0 * k + i as f32 * row_h,
                w - 6.0 * k,
                row_h,
            );
            // An entry that cannot be chosen now shows greyed; the focus can rest on it, but it
            // does nothing.
            let over = if *enabled {
                ctx.over(&r)
            } else {
                ctx.stop(&r);
                false
            };
            // The focus starts on the first thing that can be chosen.
            if *enabled && list[..i].iter().all(|(_, e)| !e) {
                ctx.input.nav.home(r);
            }
            if over && *enabled {
                crate::ui::pregame::list_highlight(p, r, true);
            }
            p.text_in(
                if *enabled { &row_style } else { &off },
                r.offset(8.0 * k, 0.0),
                Align::Left,
                act.label(),
            );
            if *enabled && over && ctx.input.clicked(&r) {
                chosen = Some(*act);
            }
        }
        if ctx.input.hover(&rect) && (ctx.input.pressed[0] || ctx.input.pressed[1]) {
            ctx.input.captured = true;
        }
        ctx.input.nav.end_layer();
        let Some(act) = chosen else {
            return;
        };
        self.item_menu = None;
        let it = &menu.item;
        let id = it.id;
        match act {
            ItemAct::Use if menu.world => out.requests.push(UiRequest::Use(id)),
            ItemAct::Use | ItemAct::Open => self.use_item(state, it, ctx.time, out),
            ItemAct::PickUp => out.actions.push(crate::ui::hud::ACTION_PICK_UP),
            // Where a double-click would put it, with what is in the way taken off first.
            ItemAct::Equip => self.put_on(state, it, None, ctx.time, out),
            ItemAct::Unequip | ItemAct::Take => out.requests.push(UiRequest::DragDrop {
                item: id,
                target: DropTarget::BackpackButton,
            }),
            ItemAct::Give => {
                if let Some(t) = &state.target {
                    out.requests.push(UiRequest::GiveTo {
                        item: id,
                        target: t.id,
                        amount: it.stack.unwrap_or(1),
                    });
                }
            }
            ItemAct::Drop => out.requests.push(UiRequest::PutInWorld(id)),
            ItemAct::Put => {
                // Into the pack of the chest that is open; a pack goes in the chest itself.
                let chest = state.loot.as_ref().map(|(chest, _, _)| *chest);
                let open = self.loot_pack_open(state).map(|(pack, _)| pack.id);
                if let Some(into) = open.filter(|_| !it.container).or(chest) {
                    out.requests.push(UiRequest::DragDrop {
                        item: id,
                        target: DropTarget::Container(into),
                    });
                }
            }
            ItemAct::Move => self.moving_pack = Some(id),
            ItemAct::SetAsTarget => out.requests.push(UiRequest::Select(id)),
            ItemAct::Split => {
                let n = it.stack.unwrap_or(1);
                self.split_box = Some((it.clone(), (n / 2).max(1)));
            }
            ItemAct::Sell | ItemAct::SellContents => {
                out.requests.push(UiRequest::VendorAddToSell { item: id });
            }
            ItemAct::MarkSale | ItemAct::MarkKeep | ItemAct::Unmark => {
                out.requests.push(UiRequest::MarkItems {
                    items: vec![id],
                    mark: match act {
                        ItemAct::MarkSale => Some(ItemMark::Sell),
                        ItemAct::MarkKeep => Some(ItemMark::Keep),
                        _ => None,
                    },
                });
            }
            // Into the salvage window; with it shut, the Ust opens it and the item goes in once
            // it is up.
            ItemAct::Salvage => {
                if self.is_open(WindowId::Salvage) {
                    out.requests
                        .push(UiRequest::SalvageList(SalvageAction::Add(id)));
                } else if let Some(ust) = ust(state) {
                    out.requests.push(UiRequest::Use(ust));
                    self.salvage_waiting = Some(id);
                }
            }
            ItemAct::Examine => {
                out.requests.push(UiRequest::Select(id));
                out.requests.push(UiRequest::Examine(id));
            }
            // The main pack stands for the character: bound, it is what an armed use goes on.
            ItemAct::SetToHotbar => {
                use crate::ui::hud::cross::CrossBind;
                let me = state.main_pack.as_ref().is_some_and(|m| m.id == id)
                    || state.player_id == Some(id);
                out.bind_to_hotbar = Some(if me {
                    CrossBind::Myself
                } else {
                    CrossBind::Item(id)
                });
            }
        }
    }

    /// The pad's split box over every window: a small frame with the stack's name, the amount
    /// split off of the whole, a slider for it, and Split and Cancel. The d-pad's left and right
    /// move the amount by one, the shoulders by ten; Split puts that many in a stack of their own
    /// beside the rest, in the same pack.
    fn split_box(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        out: &mut Outcome,
    ) {
        let Some((item, amount)) = self.split_box.clone() else {
            return;
        };
        let max = item.stack.unwrap_or(1).max(1);
        let k = p.scale;
        let (sw, sh) = p.screen;
        let (w, h) = (300.0 * k, 118.0 * k);
        let r = Rect::new(sw / 2.0 - w / 2.0, sh / 2.0 - h / 2.0, w, h);
        self.pad_box = Some(r);
        ctx.input.nav.layer(r, SPLIT, PanelKind::Box);
        p.fill(r, 0xFF12_161C);
        kit::plain_ground(p, r);
        let mut next = amount;
        let by = std::mem::take(&mut ctx.input.pad.nudge);
        if by != 0 {
            next = u32::try_from((i64::from(next) + i64::from(by)).clamp(1, i64::from(max)))
                .unwrap_or(1);
        }
        let text = TextStyle::new(Family::Body, 13.0, ctx.colours.text()).edge(ctx.colours.edge());
        let num = TextStyle::new(Family::Numerals, 18.0, 0xFFEE_E1C5).edge(0xFF00_0000);
        let line = Rect::new(r.x + 10.0 * k, r.y + 6.0 * k, r.w - 20.0 * k, 22.0 * k);
        let name = p.fit(&text, &item.name, line.w - 90.0 * k);
        p.text_in(&text, line, Align::Left, &name);
        p.text_in(&num, line, Align::Right, &format!("{next} / {max}"));
        #[allow(clippy::cast_precision_loss)]
        let t = if max > 1 {
            (next - 1) as f32 / (max - 1) as f32
        } else {
            1.0
        };
        let track = Rect::new(r.x + 12.0 * k, r.y + 34.0 * k, r.w - 24.0 * k, 22.0 * k);
        if let Some(t) = kit::track_slider(p, ctx, track, t) {
            next = super::split::at(t, max);
        }
        let bw = 120.0 * k;
        let by = r.bottom() - 40.0 * k;
        let split = Rect::new(r.x + r.w / 2.0 - bw - 5.0 * k, by, bw, 30.0 * k);
        let cancel = Rect::new(r.x + r.w / 2.0 + 5.0 * k, by, bw, 30.0 * k);
        ctx.input.nav.home(split);
        if kit::button(p, ctx, split, "Split", true) {
            out.requests
                .push(UiRequest::StackSliderChanged { split: next, max });
            out.requests.push(UiRequest::DragDrop {
                item: item.id,
                target: split_place(state, &item),
            });
            self.split_box = None;
            ctx.input.nav.end_layer();
            return;
        }
        let cancelled = kit::button(p, ctx, cancel, "Cancel", true);
        ctx.input.nav.cancel(cancel);
        if ctx.input.hover(&r) && (ctx.input.pressed[0] || ctx.input.pressed[1]) {
            ctx.input.captured = true;
        }
        ctx.input.nav.end_layer();
        if cancelled {
            self.split_box = None;
            return;
        }
        self.split_box = Some((item, next));
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (this client's own pad support)
    use super::*;
    use crate::ui::game::Target;
    use dereth_primitives::ObjectId;

    fn item(stack: Option<u32>, worn: u32, container: bool) -> Item {
        Item {
            id: ObjectId(0x8000_0010),
            name: "Thing".into(),
            stack,
            worn,
            container,
            ..Item::default()
        }
    }

    fn names(v: &[(ItemAct, bool)]) -> Vec<ItemAct> {
        v.iter().map(|(a, _)| *a).collect()
    }

    const NONE: Situation = Situation {
        shop: false,
        salvaging: false,
    };
    const SHOP: Situation = Situation {
        shop: true,
        salvaging: false,
    };

    #[test]
    fn the_item_menu_offers_only_what_applies_and_greys_give_with_nobody_to_give_to() {
        let state = GameState::default();
        let plain = acts(&state, &item(None, 0, false), NONE);
        assert_eq!(
            names(&plain),
            [
                ItemAct::Use,
                ItemAct::Give,
                ItemAct::Drop,
                ItemAct::Examine,
                ItemAct::SetAsTarget,
                ItemAct::SetToHotbar
            ],
            "nothing says it can be worn: no Equip"
        );
        assert!(
            plain.contains(&(ItemAct::Give, false)),
            "Give shown, greyed"
        );
        let mut sword = item(None, 0, false);
        sword.equip_locations = 0x0010_0000;
        assert!(acts(&state, &sword, NONE).contains(&(ItemAct::Equip, true)));
        let worn = names(&acts(&state, &item(None, 4, false), NONE));
        assert!(worn.contains(&ItemAct::Unequip) && !worn.contains(&ItemAct::Equip));
        assert!(
            !worn.contains(&ItemAct::Give)
                && !worn.contains(&ItemAct::Drop)
                && !worn.contains(&ItemAct::Salvage),
            "what is worn is not given, dropped or salvaged"
        );
        let stack = names(&acts(&state, &item(Some(5), 0, false), SHOP));
        assert!(stack.contains(&ItemAct::Split) && stack.contains(&ItemAct::Sell));
        let pack = names(&acts(&state, &item(None, 0, true), NONE));
        assert!(!pack.contains(&ItemAct::Use) && !pack.contains(&ItemAct::Equip));
        let with_npc = GameState {
            target: Some(Target {
                id: ObjectId(0x5000_0001),
                relation: Relation::Npc,
                ..Target::default()
            }),
            ..GameState::default()
        };
        assert!(acts(&with_npc, &item(None, 0, false), NONE).contains(&(ItemAct::Give, true)));
    }

    #[test]
    fn an_attuned_item_shows_drop_and_give_greyed() {
        let mut bound = item(None, 0, false);
        bound.attuned = true;
        let v = acts(&GameState::default(), &bound, NONE);
        assert!(v.contains(&(ItemAct::Drop, false)) && v.contains(&(ItemAct::Give, false)));
        assert!(names(&v).contains(&ItemAct::Use) && names(&v).contains(&ItemAct::Examine));
    }

    #[test]
    fn with_a_chest_or_corpse_open_its_things_are_taken_and_drop_becomes_put() {
        let mut state = GameState::default();
        let mut inside = item(None, 0, false);
        inside.id = ObjectId(0x8000_0099);
        state.loot = Some((ObjectId(0x8000_0090), "Corpse".into(), vec![inside.clone()]));
        assert_eq!(
            names(&acts(&state, &inside, NONE)),
            [ItemAct::Take, ItemAct::Examine]
        );
        let carried = names(&acts(&state, &item(None, 0, false), NONE));
        assert!(carried.contains(&ItemAct::Put) && !carried.contains(&ItemAct::Drop));
    }

    #[test]
    fn salvage_is_offered_only_to_a_trained_salvager_carrying_an_ust() {
        let mut ust_item = item(None, 0, false);
        ust_item.id = ObjectId(0x8000_0077);
        ust_item.wcid = UST;
        let mut state = GameState {
            pack: vec![ust_item.clone()],
            ..GameState::default()
        };
        let thing = item(None, 0, false);
        assert!(
            !names(&acts(&state, &thing, NONE)).contains(&ItemAct::Salvage),
            "salvaging not trained"
        );
        state.skills.push(crate::ui::game::Skill {
            name: SALVAGING.into(),
            training: 2,
            ..crate::ui::game::Skill::default()
        });
        assert!(names(&acts(&state, &thing, NONE)).contains(&ItemAct::Salvage));
        assert!(
            !names(&acts(&state, &ust_item, NONE)).contains(&ItemAct::Salvage),
            "the Ust is not salvaged"
        );
        state.pack.clear();
        assert!(
            !names(&acts(&state, &thing, NONE)).contains(&ItemAct::Salvage),
            "no Ust"
        );
        let open = Situation {
            shop: false,
            salvaging: true,
        };
        assert!(names(&acts(&state, &thing, open)).contains(&ItemAct::Salvage));
    }

    #[test]
    fn a_selection_in_the_world_offers_what_its_kind_allows() {
        let mut state = GameState::default();
        assert_eq!(
            names(&world_acts(&state)),
            [ItemAct::Use, ItemAct::Examine],
            "a person, a door"
        );
        state.target_pickable = true;
        assert_eq!(
            names(&world_acts(&state)),
            [ItemAct::PickUp, ItemAct::Examine],
            "a thing on the ground"
        );
        state.target_pickable = false;
        state.target_container = true;
        assert_eq!(
            names(&world_acts(&state)),
            [ItemAct::Open, ItemAct::PickUp, ItemAct::Examine],
            "a pack on the ground"
        );
        state.target_stuck = true;
        assert_eq!(
            names(&world_acts(&state)),
            [ItemAct::Open, ItemAct::Examine],
            "a corpse, a chest"
        );
    }

    fn worn(id: u32, places: u32) -> Item {
        Item {
            id: ObjectId(id),
            worn: places,
            equip_locations: places,
            ..Item::default()
        }
    }

    /// Chest, abdomen armour: a breastplate. Chest and both arm armours: a coat.
    const PLATE: u32 = 0x200 | 0x400;
    const COAT: u32 = 0x200 | 0x800 | 0x1000;
    const ME: ObjectId = ObjectId(0x5000_0001);
    const NEW: u32 = 0x20;

    /// A thing to put on, not worn.
    fn loose(id: u32, places: u32) -> Item {
        Item {
            worn: 0,
            ..worn(id, places)
        }
    }

    /// Wearing `equipped`, with `new` in the main pack and room to spare.
    fn wearing(equipped: Vec<Item>, new: &Item) -> GameState {
        GameState {
            player_id: Some(ME),
            pack_capacity: Some(102),
            pack: vec![new.clone()],
            equipped,
            ..GameState::default()
        }
    }

    fn off(item: u32) -> UiRequest {
        UiRequest::DragDrop {
            item: ObjectId(item),
            target: DropTarget::Container(ME),
        }
    }

    fn canvas(item: u32) -> UiRequest {
        UiRequest::DragDrop {
            item: ObjectId(item),
            target: DropTarget::EquipCanvas,
        }
    }

    fn at(item: u32, mask: u32, side: u32) -> UiRequest {
        UiRequest::DragDrop {
            item: ObjectId(item),
            target: DropTarget::EquipLocation { mask, side },
        }
    }

    /// The server takes `id` off into the main pack.
    fn taken_off(state: &mut GameState, id: u32) {
        let i = state.equipped.iter().position(|e| e.id.0 == id).unwrap();
        let mut item = state.equipped.remove(i);
        item.worn = 0;
        state.pack.push(item);
    }

    /// The server puts `id` on at `places`.
    fn put_on_at(state: &mut GameState, id: u32, places: u32) {
        let i = state.pack.iter().position(|e| e.id.0 == id).unwrap();
        let mut item = state.pack.remove(i);
        item.worn = places;
        state.equipped.push(item);
    }

    #[test]
    fn armour_covering_several_places_takes_off_each_piece_in_turn_then_goes_on() {
        let new = loose(NEW, COAT);
        let mut state = wearing(
            vec![worn(0x10, PLATE), worn(0x11, 0x1000), worn(0x30, 0x8000)],
            &new,
        );
        let (requests, waiting) = equip(&state, &new, None, 1.0);
        assert_eq!(requests, [off(0x10)], "one move at a time");
        let mut waiting = waiting.expect("it waits");
        assert_eq!(equip_step(&state, &mut waiting, 2.0), (Vec::new(), true));
        taken_off(&mut state, 0x10);
        assert_eq!(
            equip_step(&state, &mut waiting, 2.5),
            (vec![off(0x11)], true)
        );
        taken_off(&mut state, 0x11);
        assert_eq!(
            equip_step(&state, &mut waiting, 3.0),
            (vec![canvas(NEW)], true)
        );
        put_on_at(&mut state, NEW, COAT);
        assert_eq!(equip_step(&state, &mut waiting, 3.5), (Vec::new(), false));
    }

    #[test]
    fn what_covers_another_part_of_the_body_stays_on() {
        // A shirt under a breastplate shares no place or covered part with it, nor do trousers
        // with a tunic that only shares a place under them.
        let mut plate = worn(0x10, PLATE);
        plate.coverage = 0x400;
        let mut shirt = loose(NEW, 0x2 | 0x8);
        shirt.coverage = 0x8;
        let state = wearing(vec![plate], &shirt);
        assert_eq!(blockers(&state, &shirt, None), []);
        assert_eq!(equip(&state, &shirt, None, 1.0).0, [canvas(NEW)]);
        // A second shirt covering the same part takes its place.
        let mut old = worn(0x11, 0x2);
        old.coverage = 0x8;
        let state = wearing(vec![old], &shirt);
        assert_eq!(blockers(&state, &shirt, None), [ObjectId(0x11)]);
    }

    #[test]
    fn a_ring_takes_an_empty_side_first_and_with_both_full_the_right_or_the_side_dropped_on() {
        use dereth_rules::slots::loc::{
            FINGER_WEAR as PAIR, FINGER_WEAR_LEFT as LEFT, FINGER_WEAR_RIGHT as RIGHT,
        };
        let new = loose(NEW, PAIR);
        let state = wearing(vec![], &new);
        assert_eq!(equip(&state, &new, None, 1.0).0, [at(NEW, RIGHT, 2)]);
        let state = wearing(vec![worn(0x10, RIGHT)], &new);
        assert_eq!(equip(&state, &new, None, 1.0).0, [at(NEW, LEFT, 1)]);
        assert_eq!(blockers(&state, &new, None), []);
        let state = wearing(vec![worn(0x10, RIGHT), worn(0x11, LEFT)], &new);
        assert_eq!(blockers(&state, &new, None), [ObjectId(0x10)]);
        assert_eq!(blockers(&state, &new, Some(LEFT)), [ObjectId(0x11)]);
        assert_eq!(equip(&state, &new, Some(LEFT), 1.0).0, [off(0x11)]);
    }

    #[test]
    fn jewellery_trinkets_and_cloaks_replace_what_is_in_their_place() {
        use dereth_rules::slots::loc;
        for place in [loc::NECK_WEAR, loc::TRINKET_ONE, loc::CLOAK, loc::SIGIL_TWO] {
            let new = loose(NEW, place);
            let state = wearing(vec![worn(0x10, place), worn(0x11, loc::HEAD_WEAR)], &new);
            assert_eq!(blockers(&state, &new, None), [ObjectId(0x10)], "{place:#x}");
        }
    }

    #[test]
    fn a_two_hander_or_a_bow_takes_off_the_shield_and_the_wrong_ammunition() {
        use dereth_rules::slots::loc;
        let mut arrows = worn(0x12, loc::MISSILE_AMMO);
        arrows.wield.ammo_type = 1;
        let equipped = vec![
            worn(0x10, loc::MELEE_WEAPON),
            worn(0x11, loc::SHIELD),
            arrows,
        ];
        let mut crossbow = loose(NEW, loc::MISSILE_WEAPON);
        crossbow.wield.blocks_shield = true;
        crossbow.wield.ammo_type = 2;
        let state = wearing(equipped.clone(), &crossbow);
        assert_eq!(
            blockers(&state, &crossbow, None),
            [ObjectId(0x11), ObjectId(0x12), ObjectId(0x10)]
        );
        // A one-handed weapon takes only the weapon's place.
        let sword = loose(NEW, loc::MELEE_WEAPON);
        let state = wearing(equipped.clone(), &sword);
        assert_eq!(blockers(&state, &sword, None), [ObjectId(0x10)]);
        // More of the same ammunition joins it; other ammunition takes its place.
        let mut more = loose(NEW, loc::MISSILE_AMMO);
        more.stack = Some(50);
        let state = wearing(equipped.clone(), &more);
        assert_eq!(blockers(&state, &more, None), []);
        more.wcid = 7;
        assert_eq!(blockers(&state, &more, None), [ObjectId(0x12)]);
    }

    #[test]
    fn what_the_game_would_refuse_takes_nothing_off() {
        use dereth_rules::slots::loc;
        let mut shield = loose(NEW, loc::SHIELD);
        shield.wield.refused = true;
        let state = wearing(vec![worn(0x10, loc::SHIELD)], &shield);
        let (requests, waiting) = equip(&state, &shield, None, 1.0);
        assert_eq!(requests, [at(NEW, loc::SHIELD, 0)]);
        assert!(waiting.is_none(), "the game says why");
    }

    #[test]
    fn with_the_packs_full_nothing_changes_and_it_is_said() {
        let new = loose(NEW, COAT);
        let mut state = wearing(vec![worn(0x10, PLATE), worn(0x11, 0x1000)], &new);
        // Room for one of the two that would come off.
        state.pack_capacity = Some(2);
        let (requests, waiting) = equip(&state, &new, None, 1.0);
        assert_eq!(requests, [say(NO_ROOM)]);
        assert!(waiting.is_none());
        state.pack_capacity = Some(3);
        assert!(equip(&state, &new, None, 1.0).1.is_some());
    }

    #[test]
    fn a_thing_that_will_not_go_on_has_the_old_ones_put_back_one_at_a_time() {
        let new = loose(NEW, COAT);
        let mut state = wearing(vec![worn(0x10, PLATE), worn(0x11, 0x1000)], &new);
        let mut waiting = equip(&state, &new, None, 1.0).1.expect("it waits");
        taken_off(&mut state, 0x10);
        let _ = equip_step(&state, &mut waiting, 2.0);
        taken_off(&mut state, 0x11);
        assert_eq!(
            equip_step(&state, &mut waiting, 3.0),
            (vec![canvas(NEW)], true)
        );
        assert_eq!(equip_step(&state, &mut waiting, 4.0), (Vec::new(), true));
        assert_eq!(
            equip_step(&state, &mut waiting, 9.0),
            (vec![say(PUTTING_BACK), canvas(0x10)], true)
        );
        put_on_at(&mut state, 0x10, PLATE);
        assert_eq!(
            equip_step(&state, &mut waiting, 9.5),
            (vec![canvas(0x11)], true)
        );
        put_on_at(&mut state, 0x11, 0x1000);
        assert_eq!(equip_step(&state, &mut waiting, 10.0), (Vec::new(), false));
    }

    #[test]
    fn a_piece_that_will_not_come_off_leaves_things_as_they_were() {
        use dereth_rules::slots::loc;
        let new = loose(NEW, loc::MELEE_WEAPON);
        let state = wearing(vec![worn(0x10, loc::MELEE_WEAPON)], &new);
        let mut waiting = equip(&state, &new, None, 1.0).1.expect("it waits");
        assert_eq!(equip_step(&state, &mut waiting, 9.0), (Vec::new(), false));
    }

    #[test]
    fn equipment_is_put_on_not_used_the_main_pack_is_kept_and_a_side_pack_can_be_moved() {
        let mut sword = item(None, 0, false);
        sword.equip_locations = 0x0010_0000;
        let state = GameState {
            player_id: Some(ObjectId(0x5000_0001)),
            side_packs: vec![(item(None, 0, true), Vec::new())],
            ..GameState::default()
        };
        let v = names(&acts(&state, &sword, NONE));
        assert!(!v.contains(&ItemAct::Use) && v.contains(&ItemAct::Equip));
        let worn = names(&acts(&state, &worn(0x11, 0x200), NONE));
        assert!(
            !worn.contains(&ItemAct::Use),
            "what is worn is taken off, not used"
        );
        let mut main = item(None, 0, true);
        main.id = ObjectId(0x5000_0001);
        let main = names(&acts(&state, &main, NONE));
        assert!(
            !main.contains(&ItemAct::Give)
                && !main.contains(&ItemAct::Drop)
                && !main.contains(&ItemAct::Move),
            "{main:?}"
        );
        let side = names(&acts(&state, &item(None, 0, true), NONE));
        assert!(side.contains(&ItemAct::Move));
    }

    #[test]
    fn a_pack_moved_is_put_down_on_the_row_of_packs_at_its_new_place() {
        let pack = |id: u32| {
            let mut p = item(None, 0, true);
            p.id = ObjectId(id);
            (p, Vec::new())
        };
        let state = GameState {
            player_id: Some(ObjectId(0x5000_0001)),
            side_packs: vec![pack(0x10), pack(0x11), pack(0x12)],
            ..GameState::default()
        };
        // The third pack to the first place beside the main pack (the column's second).
        assert_eq!(
            crate::ui::panels::pack_move(&state, ObjectId(0x12), 1),
            UiRequest::DragDrop {
                item: ObjectId(0x12),
                target: DropTarget::ItemListSlot {
                    container: ObjectId(0x5000_0001),
                    under: Some(ObjectId(0x10)),
                    index: 0,
                    num_ui_items: 3,
                    dragged_is_container: true,
                    container_list: true,
                },
            }
        );
    }

    #[test]
    fn a_pack_moved_down_to_the_last_place_takes_it() {
        let pack = |id: u32| {
            let mut p = item(None, 0, true);
            p.id = ObjectId(id);
            (p, Vec::new())
        };
        let state = GameState {
            player_id: Some(ObjectId(0x5000_0001)),
            side_packs: vec![pack(0x10), pack(0x11), pack(0x12)],
            ..GameState::default()
        };
        let UiRequest::DragDrop {
            target: DropTarget::ItemListSlot { index, under, .. },
            ..
        } = crate::ui::panels::pack_move(&state, ObjectId(0x10), 3)
        else {
            panic!("a drop on the row of packs");
        };
        assert_eq!((index, under), (3, Some(ObjectId(0x12))), "after the last");
    }
}
