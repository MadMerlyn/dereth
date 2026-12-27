//! The HUD as Phosphor arranges it: a terminal's framed boxes. The experience is at the top left,
//! the selection at the top middle, the menu at the top right, the log at the bottom left, the
//! radar at the bottom right, and between them one box holding the vitals, the stance and the
//! shortcuts. What each shows and does is Horizon's own ([`super`]); this says where.
//!
//! With the pad the box in the middle gives way to the cross hotbars.

use dereth_client_contract::options::status_bars;

use super::{colours, grouped, Hud};
use crate::art::Family;
use crate::draw::Rect;
use crate::ui::game::GameState;
use crate::ui::kit::{self, Ctx};
use crate::ui::paint::{Align, Painter, TextStyle};
use crate::ui::Outcome;

/// How far the boxes stand from the screen's edges, in layout units.
pub const MARGIN: f32 = 16.0;
/// The least room between two boxes along the foot of the screen.
const BETWEEN: f32 = 22.0;
/// The middle box's width: twelve slots with room at each end for the spell bar's arrows.
const FOOT_WIDTH: f32 = 602.0;
/// The room inside a box, from its edge to what it holds.
const PAD: f32 = 26.0;
/// The middle box's height, and how much the spell bar adds to it.
const FOOT_HEIGHT: f32 = 164.0;
const SPELL_BAR: f32 = 48.0;
/// The radar's box.
const RADAR: (f32, f32) = (240.0, 258.0);
/// The log's width and height until the player sizes it.
const LOG: (f32, f32) = (628.0, 286.0);
/// The experience's box, and the selection's.
const EXPERIENCE: (f32, f32) = (428.0, 112.0);
const TARGET: (f32, f32) = (506.0, 76.0);

/// Where the boxes are on `screen` at `k` pixels a layout unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boxes {
    screen: (f32, f32),
    k: f32,
}

impl Boxes {
    #[must_use]
    pub const fn new(screen: (f32, f32), k: f32) -> Self {
        Self { screen, k }
    }

    /// The box in the middle of the foot, taller while the `magic` stance shows the spell bar:
    /// centered, unless the log or the radar needs the room.
    #[must_use]
    pub fn foot(&self, magic: bool) -> Rect {
        let k = self.k;
        let (w, h) = (
            FOOT_WIDTH * k,
            (FOOT_HEIGHT + if magic { SPELL_BAR } else { 0.0 }) * k,
        );
        let most = self.radar().x - BETWEEN * k - w;
        let past_log = (MARGIN + LOG.0 + BETWEEN) * k;
        let x = (self.screen.0 / 2.0 - w / 2.0).max(past_log).min(most);
        Rect::new(x.round(), (self.screen.1 - MARGIN * k - h).round(), w, h)
    }

    #[must_use]
    pub fn radar(&self) -> Rect {
        let k = self.k;
        let (w, h) = (RADAR.0 * k, RADAR.1 * k);
        Rect::new(
            (self.screen.0 - MARGIN * k - w).round(),
            (self.screen.1 - MARGIN * k - h).round(),
            w,
            h,
        )
    }

    /// The log at its first size, its foot where it stays however tall the player makes it.
    #[must_use]
    pub fn log(&self) -> Rect {
        let k = self.k;
        let x = (MARGIN * k).round();
        let w = (LOG.0 * k).min(self.foot(false).x - BETWEEN * k - x);
        let h = LOG.1 * k;
        Rect::new(
            x,
            (self.screen.1 - MARGIN * k - h).round(),
            w.max(200.0 * k),
            h,
        )
    }

    /// The highest the log's top may go: under the experience's box.
    #[must_use]
    pub fn log_ceiling(&self) -> f32 {
        self.experience().bottom() + 8.0 * self.k
    }

    #[must_use]
    pub fn experience(&self) -> Rect {
        let (k, at) = (self.k, (MARGIN * self.k).round());
        Rect::new(at, at, EXPERIENCE.0 * k, EXPERIENCE.1 * k)
    }

    /// The end of the experience's box the plugins' buttons stand in until the player moves them.
    #[must_use]
    pub fn plugin_bar(&self) -> (f32, f32) {
        let r = self.experience();
        (r.x + 196.0 * self.k, r.bottom() - 36.0 * self.k)
    }

    #[must_use]
    pub fn target(&self) -> Rect {
        let k = self.k;
        let w = TARGET.0 * k;
        // Between the experience and the menu, in the middle where there is room.
        let x = (self.screen.0 / 2.0 - w / 2.0).max(self.experience().right() + 8.0 * k);
        Rect::new(x.round(), (MARGIN * k).round(), w, TARGET.1 * k)
    }

    /// The menu's plate for `count` buttons.
    #[must_use]
    pub fn menu(&self, count: usize) -> Rect {
        let foot = dereth_ui_kit::hud::menu_plate(self.screen, self.k, count, MARGIN);
        Rect::new(foot.x, (MARGIN * self.k).round(), foot.w, foot.h)
    }

    /// Where the line of the world's name, the clock and the link starts, under the menu.
    #[must_use]
    pub fn link_line(&self) -> f32 {
        self.menu(1).bottom() + 8.0 * self.k
    }

    /// Where the row of effects starts, under that line.
    #[must_use]
    pub fn status_row(&self) -> f32 {
        self.link_line() + 30.0 * self.k
    }

    /// Where a stack on the ground is split: over the middle box.
    #[must_use]
    pub fn split(&self) -> Rect {
        let (k, foot) = (self.k, self.foot(true));
        let w = 360.0 * k;
        Rect::new(
            foot.x + foot.w / 2.0 - w / 2.0,
            foot.y - 78.0 * k,
            w,
            40.0 * k,
        )
    }

    /// Where the stance's row is in the middle box: its button, the power bar and the three
    /// attack heights.
    #[must_use]
    pub fn stance(&self, magic: bool) -> (Rect, Rect, [Rect; 3]) {
        let (k, foot) = (self.k, self.foot(magic));
        let (left, right) = (foot.x + PAD * k, foot.right() - PAD * k);
        let y = foot.y + 70.0 * k;
        let h = 28.0 * k;
        let toggle = Rect::new(left, y, 84.0 * k, h);
        let (w, gap) = (64.0 * k, 4.0 * k);
        let heights = [2.0, 1.0, 0.0]
            .map(|from_end: f32| Rect::new(right - w - from_end * (w + gap), y, w, h));
        let bar = Rect::new(
            toggle.right() + 10.0 * k,
            y,
            heights[0].x - toggle.right() - 20.0 * k,
            h,
        );
        (toggle, bar, heights)
    }

    /// The jump's charge: over the middle box.
    #[must_use]
    pub fn jump(&self, magic: bool) -> Rect {
        let (k, foot) = (self.k, self.foot(magic));
        Rect::new(foot.x, foot.y - 30.0 * k, foot.w, 24.0 * k)
    }

    /// The first slot's left edge, and the shortcuts' top; the spell bar is a row above.
    #[must_use]
    pub fn slots(&self, magic: bool) -> (f32, f32) {
        let (k, foot) = (self.k, self.foot(magic));
        (foot.x + PAD * k, foot.bottom() - 56.0 * k)
    }
}

/// A box of the console's: the frame its windows have.
pub fn framed(p: &mut Painter<'_>, r: Rect) {
    kit::panel(p, r, 1.0);
}

impl Hud {
    /// The middle box: the vitals over the stance over the shortcuts, less what a plugin hides.
    pub(super) fn console_foot(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        out: &mut Outcome,
    ) {
        let magic = state.combat_mode == dereth_client_contract::combat_mode::MAGIC;
        let foot = Boxes::new(p.screen, p.scale).foot(magic);
        framed(p, foot);
        if ctx.over_quiet(&foot) && ctx.input.pressed[1] {
            ctx.input.captured = true;
        }
        if !self.retail_hidden.contains("parameter") {
            self.console_vitals(p, ctx, state, foot);
        }
        if !self.retail_hidden.contains("stance") {
            self.stance_gauge(p, ctx, state, out);
        }
        if !self.retail_hidden.contains("hotbars") {
            self.hotbars(p, ctx, state, out);
        }
    }

    /// Health, stamina and mana along the top of the box, each its name, its number and its bar
    /// in its own color.
    #[allow(clippy::cast_precision_loss)]
    fn console_vitals(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
        foot: Rect,
    ) {
        let k = p.scale;
        self.follow_vitals(ctx, state);
        let [health, stamina, mana] = colours::vitals([0xFF78_D85A, 0xFFF0_C050, 0xFFF0_80D8]);
        let vitals = [
            ("Health", state.health, health, self.shown[0]),
            ("Stamina", state.stamina, stamina, self.shown[2]),
            ("Mana", state.mana, mana, self.shown[1]),
        ];
        let gap = 14.0 * k;
        let w = (foot.w - 2.0 * PAD * k - 2.0 * gap) / 3.0;
        for (i, (name, v, colour, shown)) in vitals.into_iter().enumerate() {
            let x = foot.x + PAD * k + i as f32 * (w + gap);
            let bright = p.art.skin().gauge(colour);
            let label = TextStyle::new(Family::Numerals, 14.0, bright);
            let size = if status_bars::large_numbers() {
                24.0
            } else {
                16.0
            };
            let number = TextStyle::new(Family::BarNumbers, size, bright);
            let foot_of_text = foot.y + 33.0 * k;
            let base = |p: &Painter<'_>, s: &TextStyle| {
                p.letter_band(s).map_or(p.line_height(s), |(_, base)| base)
            };
            let top = foot_of_text - base(p, &label);
            p.text(&label, x, top, &name.to_uppercase());
            let n = v.current.to_string();
            let nw = p.measure(&number, &n);
            let top = foot_of_text - base(p, &number);
            p.text(&number, x + w - nw, top, &n);
            let bar = Rect::new(x, foot.y + 32.0 * k, w, 32.0 * k);
            if !kit::own_gauge_layers(p, bar, &[(shown, 0xB0E8_DCC8), (v.ratio(), colour)]) {
                kit::gauge(p, bar.inset(8.0 * k), v.ratio(), colour);
            }
            if ctx.over(&Rect::new(x, foot.y + 8.0 * k, w, 54.0 * k)) {
                self.tip(name, vec![format!("{} / {}", v.current, v.max)]);
            }
        }
    }

    /// The experience's box: the level, how far through it the player is, and what there is to
    /// spend, with room for the plugins' buttons beside it.
    pub(super) fn console_experience(
        &mut self,
        p: &mut Painter<'_>,
        ctx: &mut Ctx<'_>,
        state: &GameState,
    ) {
        use dereth_ui_kit::hud::{Experience, EXPERIENCE as FILL};
        let k = p.scale;
        let r = Boxes::new(p.screen, k).experience();
        framed(p, r);
        let e = Experience {
            level: Some(state.level),
            into: state.xp_this,
            span: state.xp_next,
            total: state.total_xp,
            to_spend: None,
        };
        let inside = Rect::new(r.x + 15.0 * k, r.y, r.w - 30.0 * k, r.h);
        let level = TextStyle::new(Family::Heading, 24.0, 0xFFFF_FFFF);
        p.text(
            &level,
            inside.x,
            r.y + 10.0 * k,
            &format!("LV {:02}", state.level),
        );
        let figures = TextStyle::new(Family::Numerals, 16.0, FILL);
        let text = match (state.xp_this, state.xp_next) {
            (Some(into), Some(span)) => format!("{} / {} XP", grouped(into), grouped(span)),
            _ => format!("{} XP", grouped(state.total_xp)),
        };
        p.text_in(
            &figures,
            Rect::new(inside.x, r.y + 14.0 * k, inside.w, 22.0 * k),
            Align::Right,
            &text,
        );
        let bar = Rect::new(inside.x, r.y + 38.0 * k, inside.w, 22.0 * k);
        if !kit::own_gauge(p, bar, e.fill(), FILL) {
            kit::gauge(p, bar.inset(6.0 * k), e.fill(), FILL);
        }
        if state.unassigned_xp > 0 {
            // In the color of what the player gains.
            let spend = TextStyle::new(Family::Numerals, 16.0, 0xFFFF_DE73);
            p.text(
                &spend,
                inside.x,
                r.y + 76.0 * k,
                &format!("{} XP to spend", grouped(state.unassigned_xp)),
            );
        }
        if ctx.over(&r) {
            self.tip(
                "Experience",
                vec![
                    format!("Total {}", grouped(state.total_xp)),
                    format!("Unassigned {}", grouped(state.unassigned_xp)),
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (this client's own interface, not a behaviour of the retail client)
    use super::*;

    /// At every size of window each interface scale is offered on, no two boxes of the console
    /// meet and none leaves the screen.
    #[test]
    fn the_boxes_stand_apart_and_on_the_screen() {
        for (screen, k) in [
            ((1920.0, 1080.0), 1.0),
            ((2560.0, 1440.0), 1.0),
            ((2160.0, 1296.0), 1.5),
            ((2560.0, 1440.0), 1.5),
            ((3440.0, 1440.0), 1.5),
            ((3840.0, 2160.0), 2.0),
        ] {
            let b = Boxes::new(screen, k);
            for magic in [false, true] {
                let all = [
                    ("experience", b.experience()),
                    ("target", b.target()),
                    ("menu", b.menu(7)),
                    ("log", b.log()),
                    ("foot", b.foot(magic)),
                    ("radar", b.radar()),
                ];
                for (i, (name, r)) in all.iter().enumerate() {
                    assert!(
                        r.x >= 0.0 && r.y >= 0.0 && r.right() <= screen.0 && r.bottom() <= screen.1,
                        "{name} leaves {screen:?} at {k}: {r:?}"
                    );
                    for (other, o) in &all[i + 1..] {
                        assert_eq!(
                            r.intersect(o),
                            None,
                            "{name} and {other} on {screen:?} at {k}"
                        );
                    }
                }
            }
            let tallest = b.log().bottom() - b.log_ceiling();
            assert!(
                tallest > screen.1 * 0.7,
                "the log reaches past half the screen: {tallest} of {screen:?}"
            );
        }
    }
}
