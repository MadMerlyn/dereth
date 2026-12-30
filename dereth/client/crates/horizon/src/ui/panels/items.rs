//! What an item tile does, wherever it is (a pack, the character's gear, a chest), the stack
//! splitter, and the loot window over a chest or corpse on the ground.
//!
//! A tile does what the game's item lists do: a click selects the item, a drag carries it (to
//! another slot, a pack, the character to wear it, a chest, the shortcut bar or the world), a
//! double-click uses it, and a right-click examines it. While a use is waiting for its target, a
//! click on a tile gives it that target.

use dereth_client_contract::view::{DropTarget, ItemMark};
use dereth_client_contract::UiRequest;
use dereth_primitives::ObjectId;

use super::{split, WindowId, Windows};
use crate::art::Family;
use crate::draw::Rect;
use crate::ui::game::{GameState, Item};
use crate::ui::kit::{self, Ctx};
use crate::ui::paint::{Painter, TextStyle};
use crate::ui::Outcome;

/// The gauge along an item tile's foot: its track, and its fill.
pub const STRUCTURE_TRACK: u32 = 0xFF00_0000;
pub const STRUCTURE_FILL: u32 = 0xFF7C_D8F8;

/// The wash over a tile whose thing the game is still busy with.
pub const WAITING_WASH: u32 = 0xA010_0C08;

/// The wash over a marked tile, when it has one, and the frame round it: gray to sell, red to
/// salvage, and a frame alone for what is kept.
#[must_use]
pub const fn mark_colours(mark: ItemMark) -> (Option<u32>, u32) {
    match mark {
        ItemMark::Sell => (Some(0x9070_7070), 0xFFB8_B8B8),
        ItemMark::Salvage => (Some(0x70C0_2020), 0xFFF0_4038),
        ItemMark::Keep => (None, 0xFF48_A8F0),
    }
}

/// Whether the game is still busy with `item`: moving, dropping, giving or using it.
#[must_use]
pub fn waiting(item: &Item) -> bool {
    item.decoration.as_ref().is_some_and(|d| d.waiting)
}

/// How much of its structure `item` has, as a share of the most it holds; `None` for a thing
/// that has none.
#[must_use]
pub fn structure(item: &Item) -> Option<f32> {
    let d = item.decoration.as_ref()?;
    #[allow(clippy::cast_precision_loss)]
    (d.max_structure > 0).then(|| (d.structure as f32 / d.max_structure as f32).clamp(0.0, 1.0))
}

/// The share the gauge along `item`'s tile shows: its structure while it is not full; `None`
/// for a full one, which shows no gauge.
#[must_use]
pub fn gauge(item: &Item) -> Option<f32> {
    let d = item.decoration.as_ref()?;
    structure(item).filter(|_| d.structure < d.max_structure)
}

/// How full a thing that fills is (a salvage bag), or how much is left of one that is used up:
/// its units in the tile's corner, over a gauge along its foot when it is not full.
pub(super) fn structure_gauge(p: &mut Painter<'_>, r: Rect, it: &Item) {
    if structure(it).is_none() {
        return;
    }
    let k = p.scale;
    // A framed bar thick enough to read, but not on a full one.
    if let Some(full) = gauge(it) {
        let bar = Rect::new(r.x + 3.0 * k, r.y + r.w - 9.0 * k, r.w - 6.0 * k, 6.0 * k);
        p.fill(bar.inset(-k), STRUCTURE_TRACK);
        p.fill(bar, 0xFF30_3030);
        p.fill(Rect::new(bar.x, bar.y, bar.w * full, bar.h), STRUCTURE_FILL);
    }
    if let Some(d) = it.decoration.as_ref() {
        let style = TextStyle::new(Family::Body, 11.0, 0xFFFF_FFFF).edge(0xFF00_0000);
        p.text(
            &style,
            r.x + 3.0 * k,
            r.y + 1.0 * k,
            &d.structure.to_string(),
        );
    }
}

impl Windows {
    /// What a mark key asks: the thing under the pointer, else the one selected, when it is one
    /// that can be marked.
    pub(crate) fn mark_request(&self, state: &GameState, asked: ItemMark) -> Option<UiRequest> {
        let id = self
            .hovered_item
            .or_else(|| state.target.as_ref().map(|t| t.id))?;
        let item = state
            .pack
            .iter()
            .chain(state.side_packs.iter().flat_map(|(_, items)| items.iter()))
            .find(|i| i.id == id)?;
        super::pad_items::can_mark(state, item).then(|| super::pad_items::toggle_mark(item, asked))
    }

    /// One item tile: drawn as the game composes it, and answering the pointer as its lists do.
    pub(super) fn item_tile(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        r: Rect,
        item: Option<&Item>,
        out: &mut Outcome,
    ) {
        // What the pad has picked up stands empty in its slot while it is carried.
        let carried = ctx.input.pad.carrying
            && item.is_some_and(|it| ctx.drag.as_ref().is_some_and(|d| d.item == it.id));
        let item = item.filter(|_| !carried);
        if let Some(it) = item {
            if ctx.input.hover(&r) {
                self.hovered_item = Some(it.id);
            }
            if ctx.input.double_clicked(&r) {
                // The first press of the pair started a drag that never moved; it goes.
                *ctx.drag = None;
                self.use_item(state, it, ctx.time, out);
                self.item_slot(p, ctx, r, item);
                return;
            }
            if ctx.input.right_clicked(&r) {
                // In gamepad mode, X on an item opens what can be done with it.
                if ctx.input.pad.mode.is_some() {
                    self.open_item_menu(it, r);
                } else {
                    out.requests.push(UiRequest::Select(it.id));
                    out.requests.push(UiRequest::Examine(it.id));
                }
            }
        }
        let pressed = self.item_slot(p, ctx, r, item);
        if let Some(it) = item {
            // A thing the game is still moving, dropping, giving or using is dimmed until it
            // answers, as its own tiles ghost one.
            if let Some(mark) = it.mark {
                let tile = Rect::new(r.x, r.y, r.w, r.w);
                let (wash, frame) = mark_colours(mark);
                if let Some(wash) = wash {
                    p.fill(tile.inset(3.0 * r.w / 48.0), wash);
                }
                p.outline(tile.inset(2.0 * r.w / 48.0), 2.0 * p.scale, frame);
            }
            if waiting(it) || it.offered {
                p.fill(Rect::new(r.x, r.y, r.w, r.w), WAITING_WASH);
            }
            if state.target.as_ref().is_some_and(|t| t.id == it.id) {
                kit::selected_tile(p, Rect::new(r.x, r.y, r.w, r.w));
            }
            structure_gauge(p, r, it);
        }
        if pressed {
            if let Some(it) = item {
                if state.targeting {
                    out.requests.push(UiRequest::ExecuteTargetItem(it.id));
                } else if ctx.input.shift
                    && !ctx.input.alt
                    && !ctx.input.ctrl
                    && (state.trade.is_some() || state.shop.is_some())
                    && super::pad_items::can_mark(state, it)
                {
                    // Shift and a click put a thing on the trade's offer or the vendor's sell
                    // list, as a drag there does; one already on a list stays as it is.
                    if !it.offered {
                        if let Some(trade) = &state.trade {
                            out.requests.push(UiRequest::TradeAddItem {
                                item: it.id,
                                position: u32::try_from(trade.self_rows.len()).unwrap_or(0),
                            });
                        } else {
                            self.vendor_tab = 1;
                            out.requests
                                .push(UiRequest::VendorAddToSell { item: it.id });
                        }
                    }
                } else if (ctx.input.alt || ctx.input.ctrl) && super::pad_items::can_mark(state, it)
                {
                    // Alt and a click mark a thing to sell, Ctrl and a click to keep; either
                    // again takes the mark off.
                    let asked = if ctx.input.alt {
                        ItemMark::Sell
                    } else {
                        ItemMark::Keep
                    };
                    out.requests.push(super::pad_items::toggle_mark(it, asked));
                } else {
                    *ctx.drag = Some(crate::ui::Drag {
                        item: it.id,
                        look: Some(it.clone()),
                        spell_look: None,
                        from_shortcut: None,
                        icon: it.ac_icon,
                        origin: ctx.input.mouse,
                        active: false,
                        on_click: Some(UiRequest::Select(it.id)),
                        spell: None,
                        from_spell_slot: None,
                        component: false,
                        stance: None,
                        command: None,
                    });
                }
            }
        }
    }

    /// What a drop on slot `index` of `container`'s grid asks for: the item placed there, in
    /// front of whatever is in that slot now, as the game's item lists place a drop.
    pub(super) fn slot_drop(
        ctx: &Ctx<'_>,
        state: &GameState,
        container: ObjectId,
        items: &[Item],
        index: usize,
    ) -> DropTarget {
        let dragged = ctx.drag.as_ref().map(|d| d.item);
        let dragged_is_container = dragged.is_some_and(|id| {
            state.side_packs.iter().any(|(pack, _)| pack.id == id)
                || state.loot_items().any(|i| i.id == id && i.container)
        });
        let index = index.min(items.len());
        // With the pad, a thing carried further along its own pack takes the slot it is put
        // down on, what was there moving along after it: the game places a drop in front of
        // the slot's thing once the carried one has left its old place, so the place asked for
        // is one further on.
        let old = dragged.and_then(|d| items.iter().position(|i| i.id == d));
        let place = if ctx.input.pad.mode.is_some() && old.is_some_and(|o| o < index) {
            (index + 1).min(items.len())
        } else {
            index
        };
        DropTarget::ItemListSlot {
            container,
            under: items.get(index).map(|i| i.id),
            index: u32::try_from(place).unwrap_or(0),
            num_ui_items: u32::try_from(items.len()).unwrap_or(0),
            dragged_is_container,
            container_list: false,
        }
    }

    /// The split follows the selection, as the game's toolbar seeds it: a newly selected stack
    /// (or one whose size changed) is split whole, and anything else is one. A stack is split
    /// wherever it is: in a pack, worn, in a chest or corpse, or on the ground.
    pub(super) fn follow_split(&mut self, state: &GameState, out: &mut Outcome) {
        let stack = state.target.as_ref().and_then(|t| {
            let n = t.look.as_ref().and_then(|l| l.stack).or_else(|| {
                state
                    .pack
                    .iter()
                    .chain(state.side_packs.iter().flat_map(|(_, items)| items.iter()))
                    .chain(state.equipped.iter())
                    .chain(state.loot_items())
                    .find(|i| i.id == t.id)
                    .and_then(|i| i.stack)
            })?;
            (n > 1).then_some((t.id, n))
        });
        let (next, request) = split::follow(stack, self.split);
        if next != self.split {
            self.split = next;
            if self.typing_field == split::FIELD {
                self.typing_field = 0;
            }
        }
        out.requests.extend(request);
    }

    /// Put the keyboard in the stack splitter's number, while there is a stack to split: what is
    /// typed next is the number, in place of the one shown.
    pub fn focus_splitter(&mut self) {
        if self.split.is_some() {
            self.typing_field = split::FIELD;
            self.split_typed.clear();
        }
    }

    /// The stack splitter, while a stack is selected: how many a drag of it moves, from one to
    /// the whole stack, set on the slider, typed, or stepped with the wheel over either.
    pub(super) fn split_row(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        r: Rect,
        out: &mut Outcome,
    ) {
        let Some((id, amount, max)) = self.split else {
            return;
        };
        let k = p.scale;
        let label = TextStyle::new(Family::Body, 12.0, ctx.colours.dim()).edge(ctx.colours.edge());
        let value = TextStyle::new(Family::Body, 13.0, ctx.colours.text()).edge(ctx.colours.edge());
        p.text(&label, r.x, r.y + 5.0 * k, "Split");
        let all = Rect::new(r.right() - 44.0 * k, r.y, 44.0 * k, r.h);
        let of = format!("/ {max}");
        let of_w = p.measure(&value, &of);
        let typed = Rect::new(all.x - 18.0 * k - of_w - 64.0 * k, r.y, 64.0 * k, r.h);
        let track = Rect::new(
            r.x + 44.0 * k,
            r.y,
            (typed.x - 12.0 * k - (r.x + 44.0 * k)).max(20.0 * k),
            r.h,
        );
        let mut next = amount;
        // The slider: one at the left, the whole stack at the right.
        #[allow(clippy::cast_precision_loss)]
        let t = if max > 1 {
            (amount - 1) as f32 / (max - 1) as f32
        } else {
            1.0
        };
        if let Some(t) = kit::track_slider(p, ctx, track, t) {
            next = split::at(t, max);
        }
        // The box shows the split, but while it is being typed in.
        if self.typing_field != split::FIELD {
            self.split_typed = amount.to_string();
        }
        // Enter takes the count and lets the keyboard go, for the keys of the world.
        if kit::text_box(
            p,
            ctx,
            typed,
            &mut self.split_typed,
            &mut self.typing_field,
            split::FIELD,
        ) {
            self.typing_field = 0;
        }
        if self.typing_field == split::FIELD {
            self.split_typed.retain(|c| c.is_ascii_digit());
            if let Some(n) = split::typed(&self.split_typed, max) {
                next = n;
            }
        }
        p.text(&value, typed.right() + 6.0 * k, r.y + 4.0 * k, &of);
        if kit::button(p, ctx, all, "All", amount < max) {
            next = max;
        }
        // The wheel over the slider or the box steps by one, or ten with Shift.
        if (ctx.input.hover(&track) || ctx.input.hover(&typed)) && ctx.input.wheel != 0.0 {
            let step = if ctx.input.shift { 10 } else { 1 };
            next = if ctx.input.wheel > 0.0 {
                amount.saturating_add(step).min(max)
            } else {
                amount.saturating_sub(step).max(1)
            };
            ctx.input.wheel = 0.0;
        }
        if next != amount {
            self.split = Some((id, next, max));
            out.requests
                .push(UiRequest::StackSliderChanged { split: next, max });
        }
    }

    /// Whether the stack being split is one of `items`.
    pub(super) fn splitting_one_of(&self, items: &[Item]) -> bool {
        self.split
            .is_some_and(|(id, _, _)| items.iter().any(|i| i.id == id))
    }

    /// The loot window follows the chest or corpse the game has open on the ground: it opens
    /// with one, closes when the game closes it, and closing it closes the chest.
    pub(super) fn follow_loot(&mut self, ctx: &mut Ctx<'_>, state: &GameState, out: &mut Outcome) {
        let ground = state.loot.as_ref().map(|(id, _, _)| *id);
        match (ground, self.loot_open) {
            (Some(id), open) if open != Some(id) => {
                self.open(WindowId::Loot, ctx.time);
                self.loot_open = Some(id);
                self.loot_pack = None;
            }
            (None, Some(_)) => {
                self.close(WindowId::Loot);
                self.loot_open = None;
            }
            (Some(id), Some(_)) if !self.is_open(WindowId::Loot) => {
                out.requests.push(UiRequest::CloseExternalContainer(id));
                self.loot_open = None;
            }
            _ => {}
        }
    }

    /// The height of the loot window's body, in layout units, that shows the open chest's or
    /// corpse's items: the row of its packs, if it holds any, and one row for each row of the
    /// items shown, up to six (the grid scrolls through the rest). `room` is the width the tiles
    /// have. None while nothing is open.
    pub(super) fn loot_body_height(&self, state: &GameState, room: f32) -> Option<f32> {
        state.loot.as_ref()?;
        let items = self.loot_shown(state);
        let cols = loot_columns(room);
        let pitch = LOOT_SLOT + LOOT_GAP;
        #[allow(clippy::cast_precision_loss)]
        let rows = items.len().max(1).div_ceil(cols).min(6) as f32;
        let packs = if state.loot_packs.is_empty() {
            0.0
        } else {
            #[allow(clippy::cast_precision_loss)]
            let pack_rows = (1 + state.loot_packs.len()).div_ceil(cols) as f32;
            pack_rows * pitch - LOOT_GAP + LOOT_PACKS_GAP
        };
        let foot = if self.splitting_one_of(items) {
            LOOT_SPLIT_FOOT
        } else {
            LOOT_FOOT
        };
        Some(LOOT_HEAD + packs + rows * pitch + foot)
    }

    /// The pack of the chest whose items the loot window shows, while it is still in the chest;
    /// `None` while the window shows the chest's own.
    pub(super) fn loot_pack_open<'s>(&self, state: &'s GameState) -> Option<&'s (Item, Vec<Item>)> {
        let open = self.loot_pack?;
        state.loot_packs.iter().find(|(pack, _)| pack.id == open)
    }

    /// The items the loot window shows: the open pack's, or the chest's own loose ones.
    pub(super) fn loot_shown<'s>(&self, state: &'s GameState) -> &'s [Item] {
        match self.loot_pack_open(state) {
            Some((_, items)) => items,
            None => state.loot.as_ref().map_or(&[], |(_, _, items)| items),
        }
    }

    /// One tile of the row over a chest that holds packs: the chest itself (`pack` is `None`) or
    /// one of its packs, framed while the grid shows its items. A click shows them, a drop goes
    /// into it, and a pack is dragged, used and examined as the items are.
    #[allow(clippy::too_many_arguments)]
    fn loot_pack_tile(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        r: Rect,
        chest: ObjectId,
        pack: Option<&Item>,
        out: &mut Outcome,
    ) {
        let look = pack.or_else(|| state.looks.iter().find(|l| l.id == chest));
        let id = pack.map_or(chest, |i| i.id);
        let chosen = ctx.input.pressed[0] && ctx.over_quiet(&r);
        // With the pad, confirming on a pack shows it; only the mouse drags it.
        if pack.is_some() && ctx.input.pad.mode.is_none() {
            self.item_tile(p, ctx, state, r, pack, out);
        } else {
            self.item_slot(p, ctx, r, look);
            if ctx.input.right_clicked(&r) {
                if let Some(it) = pack {
                    self.open_item_menu(it, r);
                } else {
                    out.requests.push(UiRequest::Select(chest));
                    out.requests.push(UiRequest::Examine(chest));
                }
            }
        }
        ctx.drops.push((r, Some(DropTarget::Container(id).into())));
        if chosen {
            self.loot_pack = pack.map(|i| i.id);
        }
        if self.loot_pack_open(state).map(|(i, _)| i.id) == pack.map(|i| i.id) {
            p.outline(r, 2.0 * p.scale, 0xFFF0_C860);
        }
    }

    /// The chest's contents as a grid: take an item by dragging it to a pack (or double-click
    /// to use it), put one in by dropping it here. A chest that holds packs has a row of tiles
    /// over the grid, itself and each pack, and the grid shows the items of the one chosen.
    pub(super) fn loot(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        body: Rect,
        out: &mut Outcome,
    ) {
        let k = p.scale;
        let Some((chest, name, _)) = &state.loot else {
            return;
        };
        let title = TextStyle::new(Family::Body, 15.0, 0xFFFF_FFFF).edge(ctx.colours.edge());
        p.text(&title, body.x + 8.0 * k, body.y + 4.0 * k, name);
        let slot = LOOT_SLOT * k;
        let gap = LOOT_GAP * k;
        // The tiles keep clear of the scrollbar, there or not, so they do not move when it comes.
        let room = body.w - kit::scrollbar_width(p).unwrap_or(4.0) * k;
        let cols = loot_columns(room / k);
        #[allow(clippy::cast_precision_loss)]
        let grid_w = cols as f32 * (slot + gap) - gap;
        // Centred, and never out past the body's left edge (the frames stand a little outside
        // their tiles).
        let x0 = body.x + ((room - grid_w) / 2.0).max(4.0 * k);
        let mut y0 = body.y + LOOT_HEAD * k;
        if !state.loot_packs.is_empty() {
            let mut tiles = Vec::with_capacity(1 + state.loot_packs.len());
            let packs = std::iter::once(None).chain(state.loot_packs.iter().map(|(i, _)| Some(i)));
            for (i, pack) in packs.enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let r = Rect::new(
                    x0 + (i % cols) as f32 * (slot + gap),
                    y0 + (i / cols) as f32 * (slot + gap),
                    slot,
                    slot,
                );
                self.loot_pack_tile(p, ctx, state, r, *chest, pack, out);
                tiles.push(r);
            }
            y0 = tiles.last().map_or(y0, |r| r.bottom() + LOOT_PACKS_GAP * k);
            // The pad's shoulder buttons step through the packs.
            let at = state
                .loot_packs
                .iter()
                .position(|(pack, _)| Some(pack.id) == self.loot_pack)
                .map_or(0, |i| i + 1);
            ctx.input.nav.steps(tiles, at);
        }
        let id = self.loot_pack_open(state).map_or(*chest, |(i, _)| i.id);
        let items = self.loot_shown(state);
        // The splitter at the foot while the stack being split is in here.
        let splitting = self.splitting_one_of(items);
        let foot = if splitting {
            LOOT_SPLIT_FOOT
        } else {
            LOOT_FOOT
        };
        // Whole rows only: the grid stops above the foot, and scrolls through the rest.
        let pitch = slot + gap;
        let height = body.bottom() - y0 - foot * k;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let shown_rows = ((height + gap) / pitch).floor().max(1.0) as usize;
        #[allow(clippy::cast_precision_loss)]
        let area = Rect::new(body.x, y0, body.w, shown_rows as f32 * pitch - gap);
        ctx.drops
            .push((area, Some(DropTarget::Container(id).into())));
        let rows = items.len().div_ceil(cols).max(shown_rows.min(4));
        if self.loot_scroll.0 != Some(id) {
            self.loot_scroll = (Some(id), 0.0);
        }
        #[allow(clippy::cast_precision_loss)]
        let offset = kit::scroll(
            p,
            ctx,
            area,
            rows as f32 * pitch - gap,
            &mut self.loot_scroll.1,
        );
        // The clip leaves the tiles' frames, which stand a little outside them, whole.
        let margin = 4.0 * k;
        p.list.push_clip(Rect::new(
            area.x - margin,
            area.y - margin,
            area.w + 2.0 * margin,
            area.h + 2.0 * margin,
        ));
        for i in 0..rows * cols {
            let (c, r) = (i % cols, i / cols);
            #[allow(clippy::cast_precision_loss)]
            let rect = Rect::new(
                x0 + c as f32 * pitch,
                y0 + r as f32 * pitch - offset,
                slot,
                slot + 2.0 * k,
            );
            if rect.bottom() < area.y {
                ctx.input.nav.note_hidden(rect);
                continue;
            }
            if rect.y > area.bottom() {
                ctx.input.nav.note_hidden(rect);
                break;
            }
            // A tile half out of sight takes a drop only where it shows, not over the packs.
            if let Some(seen) = rect.intersect(&area) {
                ctx.drops
                    .push((seen, Some(Self::slot_drop(ctx, state, id, items, i).into())));
            }
            self.item_tile(p, ctx, state, rect, items.get(i), out);
        }
        p.list.pop_clip();
        if splitting {
            self.split_row(
                p,
                ctx,
                Rect::new(
                    body.x + 8.0 * k,
                    body.bottom() - 54.0 * k,
                    body.w - 16.0 * k,
                    24.0 * k,
                ),
                out,
            );
        }
        let small = TextStyle::new(Family::Body, 12.0, ctx.colours.dim()).edge(ctx.colours.edge());
        let n = items.len();
        p.text(
            &small,
            body.x + 8.0 * k,
            body.bottom() - 20.0 * k,
            &format!("{n} item{}", if n == 1 { "" } else { "s" }),
        );
    }
}

/// The loot window's tiles and the gap between them, the chest's name above them, and what
/// stands below: the count of items, and the splitter while a stack is being split.
const LOOT_SLOT: f32 = 44.0;
const LOOT_GAP: f32 = 6.0;
const LOOT_HEAD: f32 = 36.0;
const LOOT_FOOT: f32 = 26.0;
const LOOT_SPLIT_FOOT: f32 = 60.0;
/// What stands between the row of a chest's packs and the items under it.
const LOOT_PACKS_GAP: f32 = 12.0;

/// As many columns as fit `width` of a loot body with room for the frames round the tiles, up
/// to eight.
fn loot_columns(width: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cols = ((width - 6.0 + LOOT_GAP) / (LOOT_SLOT + LOOT_GAP)).floor() as usize;
    cols.clamp(1, 8)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use super::*;
    use dereth_client_contract::view::SlotDecoration;

    fn with_structure(structure: u32, max_structure: u32) -> Item {
        Item {
            decoration: Some(SlotDecoration {
                structure,
                max_structure,
                ..SlotDecoration::default()
            }),
            ..Item::default()
        }
    }

    #[test]
    fn an_item_tile_shows_a_gauge_only_while_it_is_not_full() {
        assert_eq!(gauge(&with_structure(25, 100)), Some(0.25));
        assert_eq!(gauge(&with_structure(0, 100)), Some(0.0), "empty");
        assert_eq!(gauge(&with_structure(100, 100)), None, "full");
        assert_eq!(gauge(&with_structure(120, 100)), None, "over full");
        assert_eq!(gauge(&with_structure(5, 0)), None, "nothing to fill");
        assert_eq!(gauge(&Item::default()), None);
        assert_eq!(
            structure(&with_structure(100, 100)),
            Some(1.0),
            "a full one still has its count"
        );
    }
}
