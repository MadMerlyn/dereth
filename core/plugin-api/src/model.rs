//! What a `model` node draws: an item's look as plain numbers, the shape `items.model` answers
//! and a plugin may save.
//!
//! ```text
//! { setup, scale, palette,
//!   colors = { { palette, offset, length }, ... },
//!   textures = { { part, old, new }, ... },
//!   parts = { { part, model }, ... } }
//! ```
//!
//! The numbers name records of the player's own game files; nothing of those records crosses to
//! the plugin. Anything else than this shape reads as no look.

use crate::value::Value;

/// The most dyes, texture changes and part changes one look may name.
pub const MAX_CHANGES: usize = 256;

/// The kind of game record an id names, by its top byte.
const GFX_OBJ: u32 = 0x01;
const SETUP: u32 = 0x02;
const PALETTE: u32 = 0x04;
const TEXTURE: u32 = 0x05;
const PALETTE_SET: u32 = 0x0F;

/// An item's look.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelLook {
    pub setup: u32,
    pub scale: f32,
    /// The palette the dyes are laid over, 0 for none.
    pub palette: u32,
    /// Each dye: the palette, and the area it is laid over as the game sends it (in eights of an
    /// entry, a length of 0 for the whole palette).
    pub colors: Vec<(u32, u8, u8)>,
    /// Each texture change: the part, the texture it has and the one it takes.
    pub textures: Vec<(u8, u32, u32)>,
    /// Each part change: the part and the model it takes.
    pub parts: Vec<(u8, u32)>,
}

fn id(v: &Value, kinds: &[u32]) -> Option<u32> {
    let id = u32::try_from(v.as_i64()?).ok()?;
    kinds.contains(&(id >> 24)).then_some(id)
}

fn byte(v: &Value) -> Option<u8> {
    u8::try_from(v.as_i64()?).ok()
}

/// A list of rows of `N` values each; a list left out, or an empty table, is no rows.
fn rows<const N: usize>(v: &Value) -> Option<Vec<[&Value; N]>> {
    if v.is_nil() || v.as_map().is_some_and(std::collections::BTreeMap::is_empty) {
        return Some(Vec::new());
    }
    let list = v.as_list()?;
    if list.len() > MAX_CHANGES {
        return None;
    }
    list.iter()
        .map(|row| {
            let row = row.as_list()?;
            (row.len() == N).then(|| std::array::from_fn(|i| &row[i]))
        })
        .collect()
}

impl ModelLook {
    /// The look `v` holds, or `None` for anything that is not one.
    #[must_use]
    pub fn from_value(v: &Value) -> Option<Self> {
        v.as_map()?;
        let scale = match v.get("scale") {
            s if s.is_nil() => 1.0,
            s => s.as_f64()?,
        };
        if !(0.01..=100.0).contains(&scale) {
            return None;
        }
        let palette = match v.get("palette") {
            p if p.is_nil() || p.as_i64() == Some(0) => 0,
            p => id(p, &[PALETTE])?,
        };
        #[allow(clippy::cast_possible_truncation)] // within 0.01 and 100
        let scale = scale as f32;
        Some(Self {
            setup: id(v.get("setup"), &[SETUP])?,
            scale,
            palette,
            colors: rows::<3>(v.get("colors"))?
                .into_iter()
                .map(|[p, o, n]| Some((id(p, &[PALETTE, PALETTE_SET])?, byte(o)?, byte(n)?)))
                .collect::<Option<_>>()?,
            textures: rows::<3>(v.get("textures"))?
                .into_iter()
                .map(|[p, a, b]| Some((byte(p)?, id(a, &[TEXTURE])?, id(b, &[TEXTURE])?)))
                .collect::<Option<_>>()?,
            parts: rows::<2>(v.get("parts"))?
                .into_iter()
                .map(|[p, m]| Some((byte(p)?, id(m, &[GFX_OBJ])?)))
                .collect::<Option<_>>()?,
        })
    }

    /// The look as the data [`Self::from_value`] reads.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let n = |v: u32| Value::Int(i64::from(v));
        let b = |v: u8| Value::Int(i64::from(v));
        Value::map()
            .with("setup", n(self.setup))
            .with("scale", f64::from(self.scale))
            .with("palette", n(self.palette))
            .with(
                "colors",
                Value::List(
                    self.colors
                        .iter()
                        .map(|&(p, o, l)| Value::List(vec![n(p), b(o), b(l)]))
                        .collect(),
                ),
            )
            .with(
                "textures",
                Value::List(
                    self.textures
                        .iter()
                        .map(|&(p, a, c)| Value::List(vec![b(p), n(a), n(c)]))
                        .collect(),
                ),
            )
            .with(
                "parts",
                Value::List(
                    self.parts
                        .iter()
                        .map(|&(p, m)| Value::List(vec![b(p), n(m)]))
                        .collect(),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ModelLook, MAX_CHANGES};
    use crate::value::Value;

    fn look() -> ModelLook {
        ModelLook {
            setup: 0x0200_0124,
            scale: 1.5,
            palette: 0x0400_007E,
            colors: vec![(0x0400_1234, 24, 8)],
            textures: vec![(0, 0x0500_0001, 0x0500_0002)],
            parts: vec![(0, 0x0100_0ABC)],
        }
    }

    #[test]
    fn a_look_reads_back_as_it_was_written() {
        assert_eq!(ModelLook::from_value(&look().to_value()), Some(look()));
        let bare = Value::map().with("setup", 0x0200_0001_i64);
        let read = ModelLook::from_value(&bare).expect("a setup alone is a look");
        assert_eq!((read.scale, read.palette, read.parts.len()), (1.0, 0, 0));
    }

    #[test]
    fn anything_else_reads_as_no_look() {
        let good = look().to_value();
        let bad = [
            Value::Nil,
            Value::from("0x02000124"),
            Value::map(),
            Value::map().with("setup", 0x0100_0001_i64),
            Value::map().with("setup", -1_i64),
            good.clone().with("scale", 0.0),
            good.clone().with("scale", f64::NAN),
            good.clone().with("palette", 7_i64),
            good.clone().with("colors", "red"),
            good.clone()
                .with("colors", Value::List(vec![Value::List(vec![])])),
            good.clone().with(
                "parts",
                Value::List(vec![
                    Value::List(vec![0_i64.into(), 0x0100_0001_i64.into()]);
                    MAX_CHANGES + 1
                ]),
            ),
        ];
        for v in bad {
            assert_eq!(ModelLook::from_value(&v), None, "{v:?}");
        }
    }
}
