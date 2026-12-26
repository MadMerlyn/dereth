//! The two effects the player may turn on: code rain behind the character and the pack, and text
//! that glitches as it comes into view.

use crate::art::Family;
use crate::draw::Rect;
use crate::ui::paint::{Painter, TextStyle};

/// How long text takes to resolve out of its glitch.
pub const GLITCH_SECONDS: f64 = 0.45;

/// How far text that came into view at `since` has resolved by `now`: 1, whole, when the effect
/// is off.
#[must_use]
pub fn resolved(on: bool, since: f64, now: f64) -> f32 {
    if !on {
        return 1.0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let at = ((now - since) / GLITCH_SECONDS).clamp(0.0, 1.0) as f32;
    at
}

/// The characters that fall.
const FALLING: &[u8] = b"0123456789ABCDEFGHJKLMNPQRSTUVWXYZ#$%&*+=<>:;?";

fn mix(v: u32) -> u32 {
    let v = v.wrapping_mul(0x9E37_79B1);
    let v = (v ^ (v >> 16)).wrapping_mul(0x85EB_CA6B);
    v ^ (v >> 13)
}

/// Green characters falling inside `area` as they stand at `time`, `strength` (0 to 1) opaque.
/// Drawn before whatever it is to be behind.
pub fn code_rain(p: &mut Painter<'_>, area: Rect, time: f64, strength: f32) {
    let (cell_w, cell_h) = (12.0 * p.scale, 15.0 * p.scale);
    if area.w < cell_w || area.h < cell_h {
        return;
    }
    // Its own size, whatever size the player has text.
    let points = 12.0 / p.art.text_size();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (columns, rows) = ((area.w / cell_w) as u32, (area.h / cell_h).ceil() as u32);
    p.list.push_clip(area);
    for column in 0..columns {
        let own = mix(column + 1);
        let length = 6 + own % 12;
        let period = f64::from(rows + length + own % 9);
        let speed = f64::from(6 + (own >> 8) % 9);
        let fallen = (time * speed + f64::from((own >> 16) % 1000)) % period;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let head = fallen as u32;
        for behind in 0..length.min(head + 1) {
            let row = head - behind;
            if row >= rows {
                continue;
            }
            // Each place changes its character now and then, out of step with its neighbors.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let turn = (time * 3.0 + f64::from(mix(own ^ row) % 100) / 100.0) as u32;
            let which = mix(own ^ mix(row) ^ turn) as usize % FALLING.len();
            let mut letter = [0; 4];
            let letter = char::from(FALLING[which]).encode_utf8(&mut letter);
            #[allow(clippy::cast_precision_loss)]
            let fade = 1.0 - behind as f32 / length as f32;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let alpha = (255.0 * strength * fade) as u32;
            let colour = if behind == 0 {
                0x00D8_FFE4
            } else {
                0x0033_F07A
            };
            let style = TextStyle::new(Family::Body, points, (alpha << 24) | colour);
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (
                area.x + column as f32 * cell_w,
                area.y + row as f32 * cell_h,
            );
            p.text(&style, x.round(), y.round(), letter);
        }
    }
    p.list.pop_clip();
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use std::sync::Arc;

    use super::*;
    use crate::art::Art;
    use crate::draw::DrawList;

    fn art() -> Art {
        Art::new(Arc::new(crate::pieces::Pieces::built_in().unwrap()))
    }

    fn drawn(art: &Art, draw: impl FnOnce(&mut Painter<'_>)) -> DrawList {
        let mut list = DrawList::default();
        draw(&mut Painter {
            list: &mut list,
            art,
            scale: 1.0,
            screen: (800.0, 600.0),
            fade: 1.0,
        });
        list
    }

    #[test]
    fn glitching_text_keeps_its_width_and_ends_as_written() {
        let art = art();
        let style = TextStyle::new(Family::Body, 14.0, 0xFFFF_FFFF);
        let line = || {
            let mut width = 0.0;
            let list = drawn(&art, |p| width = p.text(&style, 10.0, 10.0, "Inventory"));
            let glyphs: Vec<_> = list.quads.iter().map(|q| (q.tex, q.src, q.dst)).collect();
            (width, glyphs)
        };
        let written = line();
        art.set_glitch(0.0);
        let glitched = line();
        assert!((glitched.0 - written.0).abs() < f32::EPSILON);
        assert_ne!(glitched.1, written.1);
        art.set_glitch(1.0);
        assert_eq!(line(), written);
        assert!((resolved(true, 2.0, 2.0)).abs() < f32::EPSILON);
        assert!((resolved(true, 2.0, 9.0) - 1.0).abs() < f32::EPSILON);
        assert!((resolved(false, 2.0, 2.0) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn code_rain_falls_inside_its_area_and_moves() {
        let art = art();
        let area = Rect::new(100.0, 100.0, 200.0, 300.0);
        let at = |time| {
            let list = drawn(&art, |p| code_rain(p, area, time, 1.0));
            list.quads.iter().map(|q| q.dst).collect::<Vec<_>>()
        };
        let first = at(1.0);
        assert!(!first.is_empty());
        // Every letter is held to the area, and starts inside its width.
        let list = drawn(&art, |p| code_rain(p, area, 1.0, 1.0));
        assert!(list
            .quads
            .iter()
            .all(|q| q.clip == Some(area) && q.dst.x >= area.x - 1.0 && q.dst.x < area.right()));
        assert_ne!(at(1.5), first);
    }
}
