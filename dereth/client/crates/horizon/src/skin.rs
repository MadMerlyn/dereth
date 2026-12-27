//! A skin the player chose: files of their own in place of the art the client carries. A skin is a
//! folder in the `skins` folder beside the preferences, named by the settings file's `skin`, and
//! holds its own pieces, fonts and colors ([`dereth_ui_kit::skin::SKIN`]), any or all of them.
//!
//! Files that only make sense together are taken together or not at all: the pieces' manifest with
//! its atlases, and the fonts' table with its glyph pages. What a skin lacks, or holds and cannot
//! be read, is the client's own.

use std::path::{Path, PathBuf};

use dereth_client_runtime::platform::files;
use dereth_ui_kit::skin::{Skin, SKIN};

use crate::pieces::{
    atlas_path, decode_png, font_page_path, FontTable, Manifest, Pieces, FONTS, MANIFEST,
};

/// The folder the skins are in, beside the preferences.
pub const FOLDER: &str = "skins";

/// The most a skin's file may hold, in bytes.
const LARGEST: usize = 64 * 1024 * 1024;

/// Whether `name` is one folder's name, and not a way to another place.
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

/// The folder of the skin `name`, for the preferences in `settings`.
#[must_use]
pub fn folder(settings: &Path, name: &str) -> Option<PathBuf> {
    is_name(name).then(|| settings.join(FOLDER).join(name))
}

/// A skin's file by its name, wherever the skin is kept.
type Read<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// The pieces in `dir`: its atlases, with its own manifest or laid out as the client's are.
fn pieces(read: Read<'_>, own: &Pieces) -> Result<Vec<(String, Vec<u8>)>, String> {
    let written = read(MANIFEST);
    let manifest = match &written {
        Some(bytes) => Manifest::parse(bytes)?,
        None => Manifest::parse(own.get(MANIFEST).ok_or("the client has no pieces")?)?,
    };
    let mut atlases: Vec<(String, u32, u32)> = Vec::new();
    for piece in manifest.pieces.values() {
        for (scale, at) in &piece.at {
            let scale = scale
                .parse()
                .map_err(|_| format!("{MANIFEST}: \"{scale}\" is not a scale"))?;
            let path = atlas_path(scale, at[0]);
            let (right, bottom) = (at[1].saturating_add(at[3]), at[2].saturating_add(at[4]));
            match atlases.iter_mut().find(|a| a.0 == path) {
                Some(a) => (a.1, a.2) = (a.1.max(right), a.2.max(bottom)),
                None => atlases.push((path, right, bottom)),
            }
        }
    }
    let mut out = Vec::new();
    for (path, right, bottom) in atlases {
        let Some(bytes) = read(&path) else {
            // Laid out as the client's, an atlas the skin lacks is the client's own.
            if written.is_none() {
                continue;
            }
            return Err(format!("{path} is missing"));
        };
        let picture = decode_png(&bytes).map_err(|e| format!("{path}: {e}"))?;
        if picture.width < right || picture.height < bottom {
            return Err(format!("{path} is smaller than its pieces need"));
        }
        out.push((path, bytes));
    }
    out.extend(written.map(|b| (MANIFEST.to_owned(), b)));
    Ok(out)
}

/// The fonts in `dir`: a table and every glyph page it counts.
fn fonts(read: Read<'_>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let Some(table) = read(FONTS) else {
        return Ok(Vec::new());
    };
    let parsed = FontTable::parse(&table)?;
    for family in crate::art::Family::ALL {
        let stem = family.file_stem();
        if parsed
            .families
            .get(stem)
            .is_none_or(|f| f.sizes.is_empty() || f.factor <= 0.0 || f.factor.is_nan())
        {
            return Err(format!("{FONTS} has no {stem} font"));
        }
    }
    let mut out = vec![(FONTS.to_owned(), table)];
    for page in 0..parsed.pages {
        let path = u16::try_from(page)
            .map(font_page_path)
            .map_err(|_| format!("{FONTS} counts too many pages"))?;
        let bytes = read(&path).ok_or_else(|| format!("{path} is missing"))?;
        decode_png(&bytes).map_err(|e| format!("{path}: {e}"))?;
        out.push((path, bytes));
    }
    Ok(out)
}

/// `own`, the client's art, with the skin in `dir` over it; and what of the skin was left out, and
/// why.
#[must_use]
pub fn over(own: &Pieces, dir: &Path) -> (Pieces, Vec<String>) {
    let read = |name: &str| {
        files::read(&dir.join(name))
            .ok()
            .filter(|b| b.len() <= LARGEST)
    };
    laid_over(own, &read, &dir.display().to_string())
}

/// The Phosphor skin's files, which the client carries for the interface of that name. The page
/// in a browser fetches its art instead and carries none.
#[cfg(not(target_arch = "wasm32"))]
const PHOSPHOR: &[(&str, &[u8])] = &[
    (
        "atlas-1-0.png",
        include_bytes!("../../../../../skins/Phosphor/atlas-1-0.png"),
    ),
    (
        "atlas-2-0.png",
        include_bytes!("../../../../../skins/Phosphor/atlas-2-0.png"),
    ),
    (
        "atlas-3-0.png",
        include_bytes!("../../../../../skins/Phosphor/atlas-3-0.png"),
    ),
    (
        "atlas-4-0.png",
        include_bytes!("../../../../../skins/Phosphor/atlas-4-0.png"),
    ),
    (
        "atlas-4-1.png",
        include_bytes!("../../../../../skins/Phosphor/atlas-4-1.png"),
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
    (
        "fonts.json",
        include_bytes!("../../../../../skins/Phosphor/fonts.json"),
    ),
    (
        "manifest.json",
        include_bytes!("../../../../../skins/Phosphor/manifest.json"),
    ),
    (
        "skin.json",
        include_bytes!("../../../../../skins/Phosphor/skin.json"),
    ),
];
#[cfg(target_arch = "wasm32")]
const PHOSPHOR: &[(&str, &[u8])] = &[];

/// `own`, the client's art, with the Phosphor skin it carries over it.
#[must_use]
pub fn phosphor(own: &Pieces) -> (Pieces, Vec<String>) {
    let read = |name: &str| {
        PHOSPHOR
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, bytes)| bytes.to_vec())
    };
    laid_over(own, &read, "this client")
}

fn laid_over(own: &Pieces, read: Read<'_>, place: &str) -> (Pieces, Vec<String>) {
    let mut art = own.clone();
    let mut left_out = Vec::new();
    let mut taken = 0;
    for part in [pieces(read, own), fonts(read)] {
        match part {
            Ok(files) => {
                for (name, bytes) in files {
                    art.insert(&name, bytes);
                    taken += 1;
                }
            }
            Err(why) => left_out.push(why),
        }
    }
    if let Some(bytes) = read(SKIN) {
        match Skin::parse(&bytes) {
            Ok(_) => {
                art.insert(SKIN, bytes);
                taken += 1;
            }
            Err(why) => left_out.push(why),
        }
    }
    if taken == 0 && left_out.is_empty() {
        left_out.push(format!("{place} holds no skin"));
    }
    (art, left_out)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use super::*;

    /// A fresh folder with `files` in it.
    fn skin(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dereth-horizon-skin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, bytes) in files {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
        dir
    }

    fn own() -> Pieces {
        Pieces::built_in().unwrap()
    }

    /// Every file of the client's art is still the client's.
    fn untouched(art: &Pieces) -> bool {
        let own = own();
        crate::pieces::FILES
            .iter()
            .all(|f| art.get(f) == own.get(f))
    }

    #[test]
    fn a_skin_of_colors_alone_keeps_the_client_s_pieces_and_fonts() {
        let dir = skin(
            "colors",
            &[(SKIN, br##"{"text": {"#FFFFFF": "#5CFF9D"}}"##)],
        );
        let (art, left_out) = over(&own(), &dir);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert!(untouched(&art));
        let art = crate::art::Art::new(std::sync::Arc::new(art));
        assert_eq!(art.skin().text(0xFFFF_FFFF), 0xFF5C_FF9D);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_cannot_be_used_is_left_out_whole_and_said() {
        let manifest = own().get(MANIFEST).unwrap().to_vec();
        let fonts = own().get(FONTS).unwrap().to_vec();
        for (name, files, says) in [
            ("empty", vec![], "holds no skin"),
            ("no-atlas", vec![(MANIFEST, &manifest[..])], "missing"),
            (
                "bad-atlas",
                vec![("atlas-1-0.png", &b"not a png"[..])],
                "atlas-1-0.png",
            ),
            (
                "no-pages",
                vec![(FONTS, &fonts[..])],
                "font-0.png is missing",
            ),
            ("bad-colors", vec![(SKIN, &b"{"[..])], SKIN),
        ] {
            let dir = skin(name, &files);
            let (art, left_out) = over(&own(), &dir);
            assert!(
                left_out.iter().any(|w| w.contains(says)),
                "{name}: {left_out:?}"
            );
            assert!(untouched(&art), "{name}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_skin_s_name_is_a_folder_in_the_skins_folder_and_no_other_place() {
        let settings = Path::new("settings");
        assert_eq!(
            folder(settings, "Phosphor Amber"),
            Some(settings.join("skins").join("Phosphor Amber"))
        );
        for name in ["", "..", ".hidden", "a/b", "a\\b", "C:"] {
            assert_eq!(folder(settings, name), None, "{name}");
        }
        let text = crate::options::HorizonOptions {
            skin: Some("Phosphor".into()),
            ..Default::default()
        }
        .to_text();
        assert_eq!(
            crate::options::HorizonOptions::parse(&text).skin.as_deref(),
            Some("Phosphor")
        );
        assert_eq!(
            crate::options::HorizonOptions::parse("skin=../x").skin,
            None
        );
    }

    #[test]
    fn the_phosphor_interface_carries_the_whole_of_its_skin() {
        let (art, left_out) = phosphor(&own());
        assert!(left_out.is_empty(), "{left_out:?}");
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../skins/Phosphor");
        for file in std::fs::read_dir(folder).unwrap().flatten() {
            let name = file.file_name().into_string().unwrap();
            if !name.ends_with(".txt") {
                let bytes = std::fs::read(file.path()).unwrap();
                assert_eq!(art.get(&name), Some(&bytes[..]), "{name}");
            }
        }
    }

    /// The skins the repository carries are whole: nothing of them is left out, every piece the
    /// client draws is among theirs, and their gauges are drawn as blocks.
    #[test]
    fn the_skins_carried_with_the_client_are_whole() {
        let skins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../skins");
        let client = Manifest::parse(own().get(MANIFEST).unwrap()).unwrap();
        for name in ["Chitin Hive", "Phosphor", "Phosphor Amber", "Phosphor Ice"] {
            let (art, left_out) = over(&own(), &skins.join(name));
            assert!(left_out.is_empty(), "{name}: {left_out:?}");
            let art = crate::art::Art::new(std::sync::Arc::new(art));
            for piece in client.pieces.keys() {
                for scale in [1.0, 1.5, 2.0, 3.0] {
                    assert!(
                        art.piece(piece, scale).is_some(),
                        "{name}: {piece} at {scale}"
                    );
                }
            }
            for family in crate::art::Family::ALL {
                assert!(art.font(family, 13.0).is_some(), "{name}: {family:?}");
            }
            let mut list = crate::draw::DrawList::default();
            let mut p = crate::ui::paint::Painter {
                list: &mut list,
                art: &art,
                scale: 1.0,
                screen: (200.0, 40.0),
                fade: 1.0,
            };
            let bar = crate::draw::Rect::new(0.0, 0.0, 120.0, 20.0);
            assert!(crate::ui::kit::own_gauge(&mut p, bar, 0.5, 0xFF78_D85A));
            let lit: Vec<_> = list
                .quads
                .iter()
                .filter(|q| q.colour == 0xFFFF_7A6B)
                .collect();
            assert_eq!(lit.len(), 5, "{name}: half of ten blocks");
            assert!(lit.iter().all(|q| q.dst.right() <= 60.0));
        }
    }
}
