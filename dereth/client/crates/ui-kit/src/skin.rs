//! What a skin changes besides its pictures and fonts: the colors the interface draws its text,
//! grounds and gauges with, and whether its gauges are drawn as blocks. Read from the skin's own
//! file ([`SKIN`]); art without one is drawn exactly as the interface asks.
//!
//! A color is named by the one the interface draws with, so a skin needs no list of names kept in
//! step with the interface. Only text, flat grounds and gauges are recolored: a picture (an item's
//! or a spell's icon among them) is never touched.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

use crate::draw::Argb;

/// The skin's file, beside its manifest.
pub const SKIN: &str = "skin.json";

/// A skin's file as it is written.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct File {
    text: BTreeMap<String, String>,
    grounds: BTreeMap<String, String>,
    gauges: BTreeMap<String, String>,
    blocks: Option<Blocks>,
}

/// A gauge drawn as a row of blocks, in layout units.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Blocks {
    /// How wide a block is.
    pub width: f32,
    /// How wide the gap after it is.
    pub gap: f32,
}

/// What a skin changes besides its pictures and fonts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Skin {
    text: HashMap<u32, u32>,
    grounds: HashMap<u32, u32>,
    gauges: HashMap<u32, u32>,
    blocks: Option<Blocks>,
}

/// `#RRGGBB` as a number.
fn rgb(s: &str) -> Result<u32, String> {
    s.strip_prefix('#')
        .filter(|h| h.len() == 6 && h.is_ascii())
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .ok_or_else(|| format!("{SKIN}: \"{s}\" is not a color like #5CFF9D"))
}

fn table(written: &BTreeMap<String, String>) -> Result<HashMap<u32, u32>, String> {
    written
        .iter()
        .map(|(from, to)| Ok((rgb(from)?, rgb(to)?)))
        .collect()
}

/// `color` as `table` has it, its alpha kept.
fn mapped(table: &HashMap<u32, u32>, color: Argb) -> Argb {
    table
        .get(&(color & 0x00FF_FFFF))
        .map_or(color, |to| (color & 0xFF00_0000) | to)
}

impl Skin {
    /// The skin in `bytes`.
    ///
    /// # Errors
    /// When the bytes are not a skin's file, a color in it does not read, or its blocks have no
    /// width.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let file: File = serde_json::from_slice(bytes).map_err(|e| format!("{SKIN}: {e}"))?;
        if let Some(b) = file.blocks {
            let fits = |v: f32| (0.5..=100.0).contains(&v);
            if !fits(b.width) || !fits(b.gap) {
                return Err(format!(
                    "{SKIN}: a gauge's blocks and gaps are 0.5 to 100 wide"
                ));
            }
        }
        Ok(Self {
            text: table(&file.text)?,
            grounds: table(&file.grounds)?,
            gauges: table(&file.gauges)?,
            blocks: file.blocks,
        })
    }

    /// The color to draw text in where the interface asks for `color`.
    #[must_use]
    pub fn text(&self, color: Argb) -> Argb {
        mapped(&self.text, color)
    }

    /// The color to draw a flat ground in where the interface asks for `color`.
    #[must_use]
    pub fn ground(&self, color: Argb) -> Argb {
        mapped(&self.grounds, color)
    }

    /// The color to fill a gauge with where the interface asks for `color`.
    #[must_use]
    pub fn gauge(&self, color: Argb) -> Argb {
        mapped(&self.gauges, color)
    }

    /// The blocks gauges are drawn as, when they are.
    #[must_use]
    pub fn blocks(&self) -> Option<Blocks> {
        self.blocks
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use super::*;

    #[test]
    fn a_skin_s_colors_take_the_place_of_the_interface_s_and_keep_their_alpha() {
        let skin =
            Skin::parse(br##"{"text": {"#EEE1C5": "#C9FFE0"}, "gauges": {"#78D85A": "#FF7A6B"}}"##)
                .unwrap();
        assert_eq!(skin.text(0x80EE_E1C5), 0x80C9_FFE0);
        assert_eq!(skin.gauge(0xFF78_D85A), 0xFFFF_7A6B);
        assert_eq!(skin.text(0xFF12_3456), 0xFF12_3456, "a color not named");
        assert_eq!(skin.ground(0xFFEE_E1C5), 0xFFEE_E1C5, "text's alone");
    }

    #[test]
    fn a_skin_that_does_not_read_is_refused_with_what_is_wrong() {
        for (bytes, says) in [
            (&br#"nonsense"#[..], "skin.json"),
            (br##"{"text": {"cream": "#C9FFE0"}}"##, "cream"),
            (br#"{"blocks": {"width": 0, "gap": 2}}"#, "blocks"),
        ] {
            let why = Skin::parse(bytes).unwrap_err();
            assert!(why.contains(says), "{why}");
        }
        assert_eq!(Skin::parse(b"{}").unwrap(), Skin::default());
    }
}
