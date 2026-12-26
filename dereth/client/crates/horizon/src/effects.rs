//! The two effects the player may turn on: code rain behind the character and the pack, and text
//! that glitches as it comes into view.

use dereth_ui_kit::art::Typeface;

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

/// How long the logout's rain takes to build, and to fade once the world is gone.
const LOGOUT_BUILD_SECONDS: f64 = 1.5;
const LOGOUT_FADE_SECONDS: f64 = 1.0;
/// The longest the rain stays for a logoff that never leaves the world: past a player killer's
/// wait and the fold that follows it.
const LOGOUT_LONGEST_SECONDS: f64 = 60.0;

/// The rain over the whole screen for one logout.
#[derive(Debug, Clone, Copy)]
pub struct LogoutRain {
    since: f64,
    /// When the world was left.
    left: Option<f64>,
}

impl LogoutRain {
    /// `rain` as it stands at `now`: started by a logoff under way (`logging_off`) in the world,
    /// kept while the world folds away, and faded out once the world is left.
    #[must_use]
    pub fn follow(rain: Option<Self>, logging_off: bool, in_world: bool, now: f64) -> Option<Self> {
        if logging_off && in_world {
            return Some(match rain {
                Some(r) if r.left.is_none() => r,
                _ => Self {
                    since: now,
                    left: None,
                },
            });
        }
        let mut rain = rain?;
        if in_world {
            return (rain.left.is_none() && now - rain.since < LOGOUT_LONGEST_SECONDS)
                .then_some(rain);
        }
        let left = *rain.left.get_or_insert(now);
        (now - left < LOGOUT_FADE_SECONDS).then_some(rain)
    }

    /// How strongly it is drawn at `now`, 0 to 1.
    #[must_use]
    pub fn strength(&self, now: f64) -> f32 {
        let built = ((now - self.since) / LOGOUT_BUILD_SECONDS).clamp(0.0, 1.0);
        let faded = self.left.map_or(0.0, |left| {
            ((now - left) / LOGOUT_FADE_SECONDS).clamp(0.0, 1.0)
        });
        #[allow(clippy::cast_possible_truncation)]
        let strength = (built * (1.0 - faded)) as f32;
        strength
    }

    /// Darken the screen and drop the rain over all of it.
    pub fn draw(&self, p: &mut Painter<'_>, now: f64) {
        let strength = self.strength(now);
        let screen = Rect::new(0.0, 0.0, p.screen.0, p.screen.1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let shade = (210.0 * strength) as u32;
        p.fill(screen, shade << 24);
        code_rain(p, screen, now, strength);
    }
}

/// The glyphs that fall, built by `tools/typefaces/rain.py`: half-width katakana and numbers,
/// mirrored.
static GLYPHS: Typeface = Typeface::new(
    "rain",
    &[
        ("fonts.json", include_bytes!("../typefaces/rain/fonts.json")),
        ("font-0.png", include_bytes!("../typefaces/rain/font-0.png")),
    ],
);

/// How many glyphs there are, each named by a character counting from `!`.
const FALLING: u8 = 73;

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
    // Its own glyphs at its own size, whatever font and size the player has text, and never
    // glitched: each changes by itself.
    let (typeface, size, glitch) = (p.art.typeface(), p.art.text_size(), p.art.glitch());
    p.art.set_text(Some(&GLYPHS), size);
    p.art.set_glitch(1.0);
    let points = 13.0 / size;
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
            #[allow(clippy::cast_possible_truncation)]
            let which = (mix(own ^ mix(row) ^ turn) % u32::from(FALLING)) as u8;
            let mut letter = [0; 4];
            let letter = char::from(b'!' + which).encode_utf8(&mut letter);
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
    p.art.set_text(typeface, size);
    p.art.set_glitch(glitch);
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
    fn the_rain_has_every_glyph_it_names_and_leaves_the_text_as_it_found_it() {
        let art = art();
        art.set_text(crate::typeface::Font::Readable.typeface(), 1.15);
        art.set_glitch(0.5);
        drawn(&art, |p| {
            code_rain(p, Rect::new(0.0, 0.0, 100.0, 100.0), 1.0, 1.0);
        });
        assert!((art.text_size() - 1.15).abs() < f32::EPSILON);
        assert!((art.glitch() - 0.5).abs() < f32::EPSILON);
        assert!(art.typeface().is_some_and(|t| std::ptr::eq(
            t,
            crate::typeface::Font::Readable.typeface().expect("its own")
        )));
        art.set_text(Some(&GLYPHS), 1.0);
        let face = art.font(Family::Body, 13.0).expect("a face");
        for which in 0..FALLING {
            let glyph = face.font.glyph(char::from(b'!' + which)).expect("a glyph");
            assert!(art.font_page(&face, glyph.page).is_some());
        }
    }

    #[test]
    fn the_logout_rain_builds_stays_through_the_fold_and_fades_once_the_world_is_left() {
        let follow = LogoutRain::follow;
        assert!(follow(None, false, true, 1.0).is_none());
        let rain = follow(None, true, true, 10.0).expect("started");
        assert!(rain.strength(10.0) < 0.01);
        assert!((rain.strength(12.0) - 1.0).abs() < f32::EPSILON);
        // The request's flag drops as the world starts to fold.
        let rain = follow(Some(rain), false, true, 14.0).expect("kept");
        let rain = follow(Some(rain), false, false, 16.0).expect("fading");
        assert!((rain.strength(16.5) - 0.5).abs() < 0.01);
        assert!(follow(Some(rain), false, false, 17.5).is_none());
        // One that never leaves the world does not rain for good.
        let stuck = follow(None, true, true, 0.0);
        assert!(follow(stuck, false, true, 90.0).is_none());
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
