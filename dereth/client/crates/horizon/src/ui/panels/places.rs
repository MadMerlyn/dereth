//! Where the player leaves each of the game's windows: kept in the settings file in layout
//! units, so a window comes back to its place whatever the resolution or interface scale, held
//! on the screen. A plugin's window is its plugin host's to remember.

use std::collections::BTreeMap;

use super::{WindowId, Windows};
use crate::ui::kit::WindowState;
use crate::ui::Outcome;

/// Windows' places, by window, in layout units.
type Places = BTreeMap<WindowId, (f32, f32)>;

/// The settings file's key for where window `name` stands.
#[must_use]
pub fn place_key(name: &str) -> String {
    format!("window-{name}-at")
}

/// The window name a settings file key for a place names.
#[must_use]
pub fn place_name(key: &str) -> Option<&str> {
    let name = key.strip_prefix("window-")?.strip_suffix("-at")?;
    WindowId::ALL
        .iter()
        .any(|w| w.place_name() == Some(name))
        .then_some(name)
}

impl WindowId {
    /// The name the window's place is kept by; `None` for a plugin's window.
    #[must_use]
    pub const fn place_name(self) -> Option<&'static str> {
        Some(match self {
            Self::Character => "character",
            Self::Inventory => "inventory",
            Self::Actions => "actions",
            Self::Social => "social",
            Self::Allegiance => "allegiance",
            Self::Map => "map",
            Self::Options => "options",
            Self::Layout => "layout",
            Self::Examine => "examine",
            Self::Loot => "loot",
            Self::Vendor => "vendor",
            Self::Trade => "trade",
            Self::Journal => "journal",
            Self::Book => "book",
            Self::Salvage => "salvage",
            Self::Maintenance => "maintenance",
            Self::House => "house",
            Self::GameCenter => "game-center",
            Self::Barber => "barber",
            Self::SpellInfo => "spell-info",
            Self::Vitae => "vitae",
            Self::Burden => "burden",
            Self::Plugin(_) => return None,
        })
    }
}

/// What the windows remember of their places.
#[derive(Debug, Default)]
pub struct Kept {
    /// As the settings keep them, by window name.
    pub saved: BTreeMap<String, (f32, f32)>,
    /// Where each window was last dragged to.
    moved: Places,
    /// Where each window being dragged was picked up.
    held: BTreeMap<WindowId, Option<(f32, f32)>>,
    /// HUD Layout's Reset is waiting to be saved: the settings' places are not used.
    forgotten: bool,
    unsaved: bool,
    write: bool,
    /// The places as HUD Layout opened or last saved them.
    layout_from: Option<Places>,
    /// Settings to be kept, for the frame to hand on.
    pending: Vec<(String, String)>,
}

impl Kept {
    fn place(&self, id: WindowId) -> Option<(f32, f32)> {
        self.moved.get(&id).copied().or_else(|| {
            let saved = self.saved.get(id.place_name()?);
            saved.copied().filter(|_| !self.forgotten)
        })
    }
}

fn word((x, y): (f32, f32)) -> String {
    format!("{x},{y}")
}

impl Windows {
    /// Stand each window where the player left it, held on a screen of `screen` pixels at
    /// `scale`; one being dragged is left in the hand.
    pub fn place_windows(&mut self, scale: f32, screen: (f32, f32)) {
        for id in WindowId::ALL {
            let Some((x, y)) = self.places.place(id) else {
                continue;
            };
            let ((w, h), _) = self.geometry_of(id);
            let held = |at: f32, size: f32, room: f32| at.min(room - size).max(0.0);
            let at = (
                held(x * scale, w * scale, screen.0),
                held(y * scale, h * scale, screen.1),
            );
            let state = self.states.entry(id).or_default();
            if state.grab.is_none() {
                state.pos = Some(at);
            }
        }
    }

    /// Note window `id` as drawn this frame: once a drag of it is let go somewhere else, that
    /// is its place.
    pub fn note_drag(&mut self, id: WindowId, state: &WindowState, scale: f32) {
        let Some(name) = id.place_name() else {
            return;
        };
        if state.grab.is_some() {
            self.places.held.entry(id).or_insert(state.pos);
            return;
        }
        let Some(from) = self.places.held.remove(&id) else {
            return;
        };
        let Some((x, y)) = state.pos.filter(|p| Some(*p) != from) else {
            return;
        };
        let at = (x / scale, y / scale);
        self.places.moved.insert(id, at);
        if let Some(from) = &mut self.places.layout_from {
            from.insert(id, at);
        }
        self.places.pending.push((place_key(name), word(at)));
    }

    /// The HUD Layout window opened: what it resets can be put back to this.
    pub fn begin_layout(&mut self) {
        self.places.layout_from = Some(self.places.moved.clone());
        self.places.unsaved = false;
    }

    /// Put every window back where it first opens, until HUD Layout is saved or put back.
    pub fn reset_places(&mut self) {
        self.places.moved.clear();
        self.places.forgotten = true;
        self.places.unsaved = true;
        self.unplace();
    }

    /// Keep the places as they stand: the next frame asks for them to be kept.
    pub fn save_places(&mut self) {
        self.places.write = true;
        self.places.unsaved = false;
        self.places.layout_from = Some(self.places.moved.clone());
    }

    /// Put back the places as they stood when HUD Layout opened or last saved.
    pub fn revert_places(&mut self) {
        let Some(from) = self.places.layout_from.take() else {
            return;
        };
        let reset = self.places.forgotten;
        self.places.moved = from;
        self.places.forgotten = false;
        self.places.unsaved = false;
        if reset {
            self.unplace();
        }
    }

    /// Whether HUD Layout reset the windows since it was last saved.
    #[must_use]
    pub const fn places_unsaved(&self) -> bool {
        self.places.unsaved
    }

    /// Forget where the windows stand, so each is placed afresh.
    fn unplace(&mut self) {
        for (id, state) in &mut self.states {
            if id.place_name().is_some() {
                state.pos = None;
            }
        }
    }

    /// Hand on the places to be kept.
    pub(super) fn keep_places(&mut self, out: &mut Outcome) {
        if std::mem::take(&mut self.places.write) {
            for id in WindowId::ALL {
                let Some(name) = id.place_name() else {
                    continue;
                };
                let at = self.places.place(id);
                if at != self.places.saved.get(name).copied() {
                    let at = at.map_or_else(String::new, word);
                    self.places.pending.push((place_key(name), at));
                }
            }
            self.places.forgotten = false;
        }
        out.settings.append(&mut self.places.pending);
    }
}
