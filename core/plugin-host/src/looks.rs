//! An item's colours, and the saved looks a loot profile compares them with.
//!
//! The server describes each item's dyes as palettes laid over areas of a base palette. The
//! colours themselves are in the game's data files, and are read only when a plugin asks. One dye
//! is darker over one area than another, so two palettes are always compared over the same area.

use std::collections::HashMap;
use std::fmt::Write as _;

use dereth_assets::material::Palette;
use dereth_assets::Decode;
use dereth_client_model::World;
use dereth_plugin_api::model::ModelLook;
use dereth_primitives::num::math;
use dereth_primitives::{DataId, ObjectId};

use crate::gamedata::{PluginGameData, Read};

/// How close a look must be when a rule does not say.
pub const DEFAULT_WITHIN: f64 = 5.0;

/// The entries of a whole palette.
const WHOLE: u32 = 2048;

/// One dyed area of an item: the palette laid over `count` entries from `offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Area {
    pub offset: u32,
    pub count: u32,
    pub palette: u32,
}

/// A dye as the game sends it (`offset` and `length` in eights, 0 the whole palette).
fn area(palette: u32, offset: u8, length: u8) -> Area {
    Area {
        offset: u32::from(offset) * 8,
        count: match length {
            0 => WHOLE,
            n => u32::from(n) * 8,
        },
        palette,
    }
}

/// The dyed areas of `item`, in the order the server lists them.
#[must_use]
pub fn areas(world: &World, item: ObjectId) -> Vec<Area> {
    world.weenie(item).map_or_else(Vec::new, |w| {
        w.palettes
            .iter()
            .map(|s| area(s.sub_id, s.offset, s.num_colors))
            .collect()
    })
}

/// The dyed areas a saved look holds: what [`areas`] answered of the item it was read from.
#[must_use]
pub fn areas_of(look: &ModelLook) -> Vec<Area> {
    look.colors
        .iter()
        .map(|&(palette, offset, length)| area(palette, offset, length))
        .collect()
}

/// What `item` is drawn from, or `None` where no description has named its setup.
#[must_use]
pub fn model(world: &World, item: ObjectId) -> Option<ModelLook> {
    let w = world.weenie(item)?;
    let m = &w.model;
    let look = ModelLook {
        setup: m.setup,
        scale: m.scale,
        palette: m.palette,
        colors: w
            .palettes
            .iter()
            .map(|s| (s.sub_id, s.offset, s.num_colors))
            .collect(),
        textures: m
            .textures
            .iter()
            .map(|c| (c.part_index, c.old_tex_id, c.new_tex_id))
            .collect(),
        parts: m.parts.iter().map(|c| (c.part_index, c.part_id)).collect(),
    };
    // Only what would read back: a scale or an id the node would refuse is no look.
    ModelLook::from_value(&look.to_value())
}

/// The colours read so far, each palette's over an area worked out once.
#[derive(Debug, Default)]
pub struct Cache {
    colours: HashMap<Area, Option<[u8; 3]>>,
}

impl Cache {
    /// The typical colour of an area: the average of the palette's entries there. `None` when the
    /// data files do not have it (or, where they are read a little at a time, not yet).
    pub fn colour(&mut self, data: &dyn PluginGameData, now: f64, area: Area) -> Option<[u8; 3]> {
        if let Some(c) = self.colours.get(&area) {
            return *c;
        }
        let colour = match data.portal_now(area.palette, now) {
            Read::Bytes(bytes) => average(area, &bytes),
            Read::Absent => None,
            Read::Pending => return None,
        };
        self.colours.insert(area, colour);
        colour
    }
}

fn average(area: Area, bytes: &[u8]) -> Option<[u8; 3]> {
    let palette = Palette::decode_payload(DataId(area.palette), bytes).ok()?;
    let entries = palette
        .colors_argb
        .get(area.offset as usize..)?
        .iter()
        .take(area.count as usize);
    let mut sum = [0_u64; 3];
    let mut n = 0_u64;
    for c in entries {
        let [_, r, g, b] = c.to_be_bytes();
        for (total, part) in sum.iter_mut().zip([r, g, b]) {
            *total += u64::from(part);
        }
        n += 1;
    }
    (n > 0).then(|| sum.map(|t| u8::try_from((t + n / 2) / n).unwrap_or(u8::MAX)))
}

/// A colour as `RRGGBB`.
#[must_use]
pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

/// The colour in CIELAB, where equal distances look about equally different.
fn lab(colour: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = colour.map(|v| {
        let v = f64::from(v) / 255.0;
        if v > 0.040_45 {
            math::pow((v + 0.055) / 1.055, 2.4)
        } else {
            v / 12.92
        }
    });
    let f = |t: f64| {
        if t > 0.008_856 {
            math::cbrt(t)
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.950_47);
    let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.088_83);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// How different two colours look: 0 the same, about 2 hard to tell apart, 50 and more unlike.
#[must_use]
pub fn difference(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (lab(a), lab(b));
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// One piece saved under a look's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub name: String,
    pub areas: Vec<Area>,
}

/// A look: its name and the pieces saved under it, any of which an item may match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub name: String,
    pub pieces: Vec<Piece>,
}

/// The saved looks, as their file holds them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looks(pub Vec<Look>);

/// What an item's closeness to a look was measured by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// A piece dyed over the same areas: each area with the same area.
    Areas,
    /// A different piece: the main colours of each.
    MainColours,
}

/// The palettes covering the most of a piece, at most two, each with the areas it covers.
fn main_colours(areas: &[Area]) -> Vec<(u32, Vec<Area>)> {
    let mut by_palette: Vec<(u32, Vec<Area>)> = Vec::new();
    for a in areas {
        match by_palette.iter_mut().find(|(p, _)| *p == a.palette) {
            Some((_, held)) => held.push(*a),
            None => by_palette.push((a.palette, vec![*a])),
        }
    }
    // A stable sort: of two covering as much, the one the server lists first.
    by_palette
        .sort_by_key(|(_, held)| std::cmp::Reverse(held.iter().map(|a| a.count).sum::<u32>()));
    by_palette.truncate(2);
    by_palette
}

/// How different `palette` looks from what `area` is dyed with, over that area.
fn over(
    cache: &mut Cache,
    data: &dyn PluginGameData,
    now: f64,
    area: Area,
    palette: u32,
) -> Option<f64> {
    if palette == area.palette {
        return Some(0.0);
    }
    let here = cache.colour(data, now, area)?;
    let there = cache.colour(data, now, Area { palette, ..area })?;
    Some(difference(here, there))
}

/// How far the item dyed as `item` is from one saved piece.
fn from_piece(
    cache: &mut Cache,
    data: &dyn PluginGameData,
    now: f64,
    item: &[Area],
    piece: &[Area],
) -> Option<(f64, By)> {
    if item.is_empty() || piece.is_empty() {
        return None;
    }
    let at = |a: &Area| {
        piece
            .iter()
            .find(|p| (p.offset, p.count) == (a.offset, a.count))
    };
    if item.len() == piece.len() && item.iter().all(|a| at(a).is_some()) {
        let mut most = 0.0_f64;
        for a in item {
            most = most.max(over(cache, data, now, *a, at(a)?.palette)?);
        }
        return Some((most, By::Areas));
    }
    let (mine, theirs) = (main_colours(item), main_colours(piece));
    let table = differences(cache, data, now, &mine, &theirs)?;
    // Every main colour of either has to find one like it in the other.
    let nearest = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::MAX, f64::min);
    let mine_found = table.iter().map(|row| nearest(&mut row.iter().copied()));
    let theirs_found = (0..theirs.len()).map(|j| nearest(&mut table.iter().map(|row| row[j])));
    Some((
        mine_found.chain(theirs_found).fold(0.0, f64::max),
        By::MainColours,
    ))
}

/// The palettes of one item and the areas each covers.
type MainColours = [(u32, Vec<Area>)];

/// Each of the item's main colours against each of the piece's, over the item's areas.
fn differences(
    cache: &mut Cache,
    data: &dyn PluginGameData,
    now: f64,
    mine: &MainColours,
    theirs: &MainColours,
) -> Option<Vec<Vec<f64>>> {
    let mut table = Vec::with_capacity(mine.len());
    for (_, held) in mine {
        let mut row = Vec::with_capacity(theirs.len());
        for (palette, _) in theirs {
            let (mut sum, mut entries) = (0.0, 0.0);
            for a in held {
                sum += over(cache, data, now, *a, *palette)? * f64::from(a.count);
                entries += f64::from(a.count);
            }
            row.push(sum / entries);
        }
        table.push(row);
    }
    Some(table)
}

/// How one item's colours go with another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// As `looks like`: the main colours of each are found in the other.
    Same,
    /// One main colour of each is enough.
    Shares,
}

/// How far `item` is from `like`, as `how` counts it; with [`How::Shares`], also the colour of
/// the item's that came closest. `None` when either has no dyes or a colour cannot be read.
pub fn match_colours(
    cache: &mut Cache,
    data: &dyn PluginGameData,
    now: f64,
    item: &[Area],
    like: &[Area],
    how: How,
) -> Option<(f64, Option<[u8; 3]>)> {
    if how == How::Same {
        return from_piece(cache, data, now, item, like).map(|(d, _)| (d, None));
    }
    if item.is_empty() || like.is_empty() {
        return None;
    }
    let (mine, theirs) = (main_colours(item), main_colours(like));
    let table = differences(cache, data, now, &mine, &theirs)?;
    let (distance, row) = table
        .iter()
        .enumerate()
        .flat_map(|(i, row)| row.iter().map(move |d| (*d, i)))
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let largest = mine[row].1.iter().max_by_key(|a| a.count)?;
    Some((distance, cache.colour(data, now, *largest)))
}

impl Looks {
    /// Read the file's text. A line that is not one of its three kinds is left out.
    #[must_use]
    pub fn read(text: &str) -> Self {
        let mut looks = Self::default();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("look ") {
                looks.0.push(Look {
                    name: unquote(name).to_owned(),
                    pieces: Vec::new(),
                });
            } else if let Some(name) = line.strip_prefix("item ") {
                if let Some(look) = looks.0.last_mut() {
                    look.pieces.push(Piece {
                        name: unquote(name).to_owned(),
                        areas: Vec::new(),
                    });
                }
            } else if let Some(rest) = line.strip_prefix("area ") {
                let mut words = rest.split_whitespace();
                let area = (|| {
                    Some(Area {
                        offset: words.next()?.parse().ok()?,
                        count: words.next()?.parse().ok()?,
                        palette: u32::from_str_radix(words.next()?, 16).ok()?,
                    })
                })();
                if let (Some(area), Some(piece)) =
                    (area, looks.0.last_mut().and_then(|l| l.pieces.last_mut()))
                {
                    piece.areas.push(area);
                }
            }
        }
        looks
    }

    /// The file's text; `colour` gives the `RRGGBB` written beside each area, for the reader.
    #[must_use]
    pub fn write(&self, mut colour: impl FnMut(Area) -> Option<[u8; 3]>) -> String {
        let mut text = "# Saved looks, for `looks like \"name\"` in a loot profile. Each area is: its first\n\
                        # palette entry, how many entries, the palette, and the colour that makes.\n"
            .to_owned();
        for look in &self.0 {
            let _ = writeln!(text, "look \"{}\"", look.name);
            for piece in &look.pieces {
                let _ = writeln!(text, "    item \"{}\"", piece.name);
                for a in &piece.areas {
                    let shown = colour(*a).map(hex).unwrap_or_default();
                    let line = format!(
                        "        area {} {} {:08X} {shown}",
                        a.offset, a.count, a.palette
                    );
                    let _ = writeln!(text, "{}", line.trim_end());
                }
            }
        }
        text
    }

    /// The look of that name, whatever its case.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Look> {
        self.0.iter().find(|l| l.name.eq_ignore_ascii_case(name))
    }

    /// Add a piece under `name`, unless one dyed just so is there.
    pub fn save(&mut self, name: &str, piece: Piece) {
        let found = self
            .0
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(name));
        let at = found.unwrap_or_else(|| {
            self.0.push(Look {
                name: name.to_owned(),
                pieces: Vec::new(),
            });
            self.0.len() - 1
        });
        if !self.0[at].pieces.iter().any(|p| p.areas == piece.areas) {
            self.0[at].pieces.push(piece);
        }
    }

    /// Forget a look; whether there was one.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|l| !l.name.eq_ignore_ascii_case(name));
        self.0.len() < before
    }

    /// How far `item` is from the closest piece of a look, and by what. `None` when the look is
    /// not saved, the item has no dyes, or the colours cannot be read.
    pub fn distance(
        &self,
        cache: &mut Cache,
        data: &dyn PluginGameData,
        now: f64,
        name: &str,
        item: &[Area],
    ) -> Option<(f64, By)> {
        self.get(name)?
            .pieces
            .iter()
            .filter_map(|p| from_piece(cache, data, now, item, &p.areas))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}

#[cfg(test)]
mod tests;
