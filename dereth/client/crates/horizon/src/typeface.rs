//! The fonts and the text size the player chooses on the Client page.

use dereth_ui_kit::art::Typeface;

static TERMINAL: Typeface = Typeface::new(
    "terminal",
    &[
        (
            "fonts.json",
            include_bytes!("../../../../../skins/Phosphor/fonts.json"),
        ),
        (
            "font-0.png",
            include_bytes!("../../../../../skins/Phosphor/font-0.png"),
        ),
        (
            "font-1.png",
            include_bytes!("../../../../../skins/Phosphor/font-1.png"),
        ),
        (
            "font-2.png",
            include_bytes!("../../../../../skins/Phosphor/font-2.png"),
        ),
        (
            "font-3.png",
            include_bytes!("../../../../../skins/Phosphor/font-3.png"),
        ),
        (
            "font-4.png",
            include_bytes!("../../../../../skins/Phosphor/font-4.png"),
        ),
        (
            "font-5.png",
            include_bytes!("../../../../../skins/Phosphor/font-5.png"),
        ),
    ],
);

static READABLE: Typeface = Typeface::new(
    "readable",
    &[
        (
            "fonts.json",
            include_bytes!("../typefaces/readable/fonts.json"),
        ),
        (
            "font-0.png",
            include_bytes!("../typefaces/readable/font-0.png"),
        ),
        (
            "font-1.png",
            include_bytes!("../typefaces/readable/font-1.png"),
        ),
        (
            "font-2.png",
            include_bytes!("../typefaces/readable/font-2.png"),
        ),
        (
            "font-3.png",
            include_bytes!("../typefaces/readable/font-3.png"),
        ),
        (
            "font-4.png",
            include_bytes!("../typefaces/readable/font-4.png"),
        ),
        (
            "font-5.png",
            include_bytes!("../typefaces/readable/font-5.png"),
        ),
    ],
);

/// The font text is drawn in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Font {
    /// The skin's fonts, or the client's where no skin has any.
    #[default]
    Default,
    /// The Phosphor skins' terminal faces.
    Terminal,
    /// Atkinson Hyperlegible.
    Readable,
}

impl Font {
    /// Every font, in the order the settings offer them.
    pub const ALL: [Self; 3] = [Self::Default, Self::Terminal, Self::Readable];

    /// What the settings page calls it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Terminal => "Terminal",
            Self::Readable => "Readable",
        }
    }

    /// What the settings file calls it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Terminal => "terminal",
            Self::Readable => "readable",
        }
    }

    /// The font the settings file calls `word`.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.word().eq_ignore_ascii_case(word))
    }

    /// The typeface drawn in place of the art's own fonts; `None` for those.
    #[must_use]
    pub fn typeface(self) -> Option<&'static Typeface> {
        match self {
            Self::Default => None,
            Self::Terminal => Some(&TERMINAL),
            Self::Readable => Some(&READABLE),
        }
    }
}

/// The text sizes the settings offer, against the interface's own.
pub const TEXT_SIZES: [f32; 4] = [0.85, 1.0, 1.15, 1.3];

/// The text size a settings file's `word` names, held to the sizes offered.
#[must_use]
pub fn parse_text_size(word: &str) -> Option<f32> {
    word.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(TEXT_SIZES[0], TEXT_SIZES[TEXT_SIZES.len() - 1]))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use std::sync::Arc;

    use super::*;
    use crate::art::{Art, Family};
    use crate::ui::paint::{Painter, TextStyle};

    #[test]
    fn a_chosen_font_and_size_change_how_text_measures_and_the_default_comes_back() {
        let art = Art::new(Arc::new(crate::pieces::Pieces::built_in().unwrap()));
        let style = TextStyle::new(Family::Body, 14.0, 0xFFFF_FFFF);
        let width = || {
            let mut list = crate::draw::DrawList::default();
            let p = Painter {
                list: &mut list,
                art: &art,
                scale: 1.0,
                screen: (800.0, 600.0),
                fade: 1.0,
            };
            p.measure(&style, "The quick brown fox")
        };
        let own = width();
        art.set_text(None, 1.3);
        assert!(width() > own * 1.15, "larger");
        for font in [Font::Terminal, Font::Readable] {
            art.set_text(font.typeface(), 1.0);
            assert!((width() - own).abs() > 0.5, "{font:?} is another face");
        }
        art.set_text(None, 1.0);
        assert!((width() - own).abs() < f32::EPSILON);
    }

    #[test]
    fn every_typeface_draws_every_family_from_pages_it_carries() {
        let art = Art::new(Arc::new(crate::pieces::Pieces::built_in().unwrap()));
        for font in [Font::Terminal, Font::Readable] {
            art.set_text(font.typeface(), 1.0);
            for family in Family::ALL {
                let face = art.font(family, 13.0).expect("a face");
                let glyph = face.font.glyph('A').expect("a letter");
                assert!(
                    art.font_page(&face, glyph.page).is_some(),
                    "{font:?} {family:?}"
                );
            }
        }
    }

    #[test]
    fn the_font_and_text_size_are_read_back_and_an_unusable_one_is_not_taken() {
        let chosen = crate::options::HorizonOptions {
            font: Font::Readable,
            text_size: 1.15,
            ..Default::default()
        };
        let read = crate::options::HorizonOptions::parse(&chosen.to_text());
        assert_eq!(read.font, Font::Readable);
        assert!((read.text_size - 1.15).abs() < f32::EPSILON);
        let read = crate::options::HorizonOptions::parse("font=wingdings\ntext-size=40");
        assert_eq!(read.font, Font::Default);
        assert!((read.text_size - 1.3).abs() < f32::EPSILON);
    }
}
