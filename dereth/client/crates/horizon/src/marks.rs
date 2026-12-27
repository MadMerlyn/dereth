//! The item marks (sell, salvage, keep), kept between sessions in a file beside the interface's
//! settings.
//!
//! The marks themselves are the client's ([`dereth_client_contract::view::GameView::item_marks`]):
//! the player and plugins both set them. This only puts a character's saved marks back when it
//! comes into the world, and writes them down as they change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_client_contract::view::ItemMark;
use dereth_client_contract::UiRequest;
use dereth_primitives::ObjectId;

/// The file's name: a line for each mark, the character's id, the item's and the mark.
pub const FILE_NAME: &str = "item-marks.txt";

type Set = BTreeMap<ObjectId, ItemMark>;

#[derive(Debug, Default)]
pub struct Marks {
    path: Option<PathBuf>,
    /// The character whose marks are being kept.
    player: Option<ObjectId>,
    /// The saved marks asked for and not yet seen among the client's own.
    restoring: Set,
    /// What the file holds for the character.
    saved: Set,
}

fn parse(text: &str) -> impl Iterator<Item = (u32, u32, ItemMark)> + '_ {
    text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        Some((
            words.next()?.parse().ok()?,
            words.next()?.parse().ok()?,
            ItemMark::from_word(words.next()?)?,
        ))
    })
}

fn read(path: &Path, player: ObjectId) -> Set {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    parse(&text)
        .filter(|(p, ..)| *p == player.0)
        .map(|(_, item, mark)| (ObjectId(item), mark))
        .collect()
}

/// Write `player`'s marks, leaving every other character's lines as they are.
fn write(path: &Path, player: ObjectId, marks: &Set) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let others = parse(&text).filter(|(p, ..)| *p != player.0);
    let ours = marks.iter().map(|(item, mark)| (player.0, item.0, *mark));
    let out: String = others
        .chain(ours)
        .map(|(p, item, mark)| format!("{p} {item} {}\n", mark.word()))
        .collect();
    std::fs::write(path, out)
}

impl Marks {
    /// Keep the marks beside the settings file at `settings`.
    #[must_use]
    pub fn beside(settings: Option<&Path>) -> Self {
        Self {
            path: settings.map(|p| p.with_file_name(FILE_NAME)),
            ..Self::default()
        }
    }

    /// Follow the client's marks for `player`: the requests that put the saved ones back when
    /// the character comes into the world, and otherwise the file kept up to date.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn follow(
        &mut self,
        player: Option<ObjectId>,
        marks: &Set,
    ) -> std::io::Result<Vec<UiRequest>> {
        let Some(path) = &self.path else {
            return Ok(Vec::new());
        };
        let Some(player) = player else {
            self.player = None;
            return Ok(Vec::new());
        };
        if self.player != Some(player) {
            self.player = Some(player);
            self.saved = read(path, player);
            // What the client already has marked is newer than the file.
            self.restoring = self
                .saved
                .iter()
                .filter(|(item, _)| !marks.contains_key(item))
                .map(|(item, mark)| (*item, *mark))
                .collect();
            return Ok([ItemMark::Sell, ItemMark::Salvage, ItemMark::Keep]
                .into_iter()
                .filter_map(|mark| {
                    let items: Vec<ObjectId> = self
                        .restoring
                        .iter()
                        .filter(|(_, m)| **m == mark)
                        .map(|(item, _)| *item)
                        .collect();
                    (!items.is_empty()).then_some(UiRequest::MarkItems {
                        items,
                        mark: Some(mark),
                    })
                })
                .collect());
        }
        // Until what was asked back is there, the client's marks are not the whole list.
        if !self.restoring.keys().all(|item| marks.contains_key(item)) {
            return Ok(Vec::new());
        }
        self.restoring.clear();
        if self.saved != *marks {
            self.saved.clone_from(marks);
            write(path, player, marks)?;
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use super::*;

    #[test]
    fn a_character_s_marks_come_back_and_the_others_are_kept() {
        let dir = std::env::temp_dir().join(format!("dereth-marks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("horizon.txt");
        let (me, other) = (ObjectId(1), ObjectId(2));
        let set = |marks: &[(u32, ItemMark)]| {
            marks
                .iter()
                .map(|(i, m)| (ObjectId(*i), *m))
                .collect::<Set>()
        };
        std::fs::write(dir.join(FILE_NAME), "2 50 sell\n1 10 keep\n").unwrap();

        let mut marks = Marks::beside(Some(&settings));
        let back = marks.follow(Some(me), &set(&[])).unwrap();
        assert_eq!(
            back,
            [UiRequest::MarkItems {
                items: vec![ObjectId(10)],
                mark: Some(ItemMark::Keep)
            }]
        );
        // Not yet applied: nothing is written over the saved list.
        marks.follow(Some(me), &set(&[])).unwrap();
        assert_eq!(read(&dir.join(FILE_NAME), me), set(&[(10, ItemMark::Keep)]));
        let now = set(&[(10, ItemMark::Keep), (11, ItemMark::Salvage)]);
        marks.follow(Some(me), &now).unwrap();
        assert_eq!(read(&dir.join(FILE_NAME), me), now);
        assert_eq!(
            read(&dir.join(FILE_NAME), other),
            set(&[(50, ItemMark::Sell)])
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
