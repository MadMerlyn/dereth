//! The one item model shown at a time. Every `model` node in view asks for it each frame; the
//! newest wins (the one whose node last came into view, or whose look last changed), and the
//! others show a placeholder. The host that draws models ([`PluginUi::models`]) calls
//! [`end_frame`] once a frame and builds what it answers; nothing here touches the game's files.
//!
//! The board is one a thread, as one client's interface is drawn on one.
//!
//! [`PluginUi::models`]: crate::PluginUi::models

use std::cell::RefCell;
use std::collections::BTreeMap;

use dereth_plugin_api::model::ModelLook;

/// How fast a model turns by itself, in degrees a second.
const SPIN: f64 = 30.0;

/// The model to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub look: ModelLook,
    /// How far it is turned, degrees.
    pub heading: f32,
}

/// What a node asking is to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// The model.
    Show,
    /// Nothing yet: it is the newest and takes over next frame.
    Wait,
    /// Another node has it.
    Other,
    /// Its look could not be drawn.
    Failed,
}

#[derive(Debug, Clone)]
struct Claim {
    look: ModelLook,
    seq: u64,
    angle: f64,
    time: f64,
}

#[derive(Debug, Default)]
struct Board {
    /// The nodes that asked last frame and this one.
    before: BTreeMap<u32, Claim>,
    now: BTreeMap<u32, Claim>,
    winner: Option<u32>,
    failed: Option<ModelLook>,
    seq: u64,
}

thread_local! {
    static BOARD: RefCell<Board> = RefCell::default();
}

/// Node `node`, in view, asks to show `look` at `time`, turning by itself when `spin`, turned a
/// further `drag` degrees by the player this frame.
pub(crate) fn claim(node: u32, look: ModelLook, spin: bool, drag: f64, time: f64) -> Turn {
    BOARD.with_borrow_mut(|b| {
        let held = b.now.get(&node).or_else(|| b.before.get(&node));
        let same = held.filter(|c| c.look == look);
        let seq = same.map_or_else(
            || {
                b.seq += 1;
                b.seq
            },
            |c| c.seq,
        );
        // It turns on from where it was, whatever it shows.
        let (mut angle, last) = held.map_or((0.0, time), |c| (c.angle, c.time));
        if spin && drag == 0.0 {
            angle += SPIN * (time - last).clamp(0.0, 0.25);
        }
        angle = (angle + drag).rem_euclid(360.0);
        let failed = b.failed.as_ref() == Some(&look);
        b.now.insert(
            node,
            Claim {
                look,
                seq,
                angle,
                time,
            },
        );
        if failed {
            return Turn::Failed;
        }
        let newest = b
            .winner
            .and_then(|w| b.now.get(&w).or_else(|| b.before.get(&w)))
            .is_none_or(|w| seq > w.seq);
        match b.winner {
            Some(w) if w == node => Turn::Show,
            _ if newest => Turn::Wait,
            _ => Turn::Other,
        }
    })
}

/// The frame's nodes have all asked: the model to draw now, if any node in view asked for one.
/// A node not in view this frame holds nothing.
pub fn end_frame() -> Option<Request> {
    BOARD.with_borrow_mut(|b| {
        b.before = std::mem::take(&mut b.now);
        let failed = b.failed.as_ref();
        let newest = b
            .before
            .iter()
            .filter(|(_, c)| failed != Some(&c.look))
            .max_by_key(|(_, c)| c.seq);
        b.winner = newest.map(|(node, _)| *node);
        newest.map(|(_, c)| {
            #[allow(clippy::cast_possible_truncation)] // within a full turn
            let heading = c.angle as f32;
            Request {
                look: c.look.clone(),
                heading,
            }
        })
    })
}

/// `look` could not be drawn: its nodes show a placeholder, until another look fails.
pub fn fail(look: &ModelLook) {
    BOARD.with_borrow_mut(|b| {
        b.failed = Some(look.clone());
        b.winner = None;
    });
}

/// Forget every claim: the interface drawing models is put away.
pub fn reset() {
    BOARD.with_borrow_mut(|b| *b = Board::default());
}

#[cfg(test)]
mod tests {
    use super::{claim, end_frame, fail, reset, Turn};
    use dereth_plugin_api::model::ModelLook;

    fn look(setup: u32) -> ModelLook {
        ModelLook {
            setup,
            scale: 1.0,
            ..ModelLook::default()
        }
    }

    fn ask(node: u32, setup: u32, time: f64) -> Turn {
        claim(node, look(setup), true, 0.0, time)
    }

    #[test]
    fn the_newest_node_wins_and_the_others_are_told() {
        reset();
        assert_eq!(ask(1, 0x0200_0001, 0.0), Turn::Wait);
        assert_eq!(end_frame().map(|r| r.look), Some(look(0x0200_0001)));
        assert_eq!(ask(1, 0x0200_0001, 0.1), Turn::Show);
        // A second node: it takes over at the next frame.
        assert_eq!(ask(2, 0x0200_0002, 0.1), Turn::Wait);
        assert_eq!(end_frame().map(|r| r.look), Some(look(0x0200_0002)));
        assert_eq!(ask(1, 0x0200_0001, 0.2), Turn::Other);
        assert_eq!(ask(2, 0x0200_0002, 0.2), Turn::Show);
        end_frame();
        // The first node's look changes: it is the newest again.
        assert_eq!(ask(1, 0x0200_0003, 0.3), Turn::Wait);
        assert_eq!(ask(2, 0x0200_0002, 0.3), Turn::Show);
        assert_eq!(end_frame().map(|r| r.look), Some(look(0x0200_0003)));
    }

    #[test]
    fn a_node_out_of_view_holds_nothing_and_one_left_takes_over() {
        reset();
        ask(1, 0x0200_0001, 0.0);
        ask(2, 0x0200_0002, 0.0);
        end_frame();
        // Node 2 is hidden: node 1 has it.
        ask(1, 0x0200_0001, 0.1);
        assert_eq!(end_frame().map(|r| r.look), Some(look(0x0200_0001)));
        assert_eq!(end_frame(), None);
    }

    #[test]
    fn a_model_turns_by_itself_and_by_a_drag() {
        reset();
        ask(1, 0x0200_0001, 0.0);
        ask(1, 0x0200_0001, 0.1);
        let turned = end_frame().expect("a model").heading;
        assert!((turned - 3.0).abs() < 1e-3, "{turned}");
        claim(1, look(0x0200_0001), true, -13.0, 0.2);
        let turned = end_frame().expect("a model").heading;
        assert!((turned - 350.0).abs() < 1e-3, "{turned}");
        claim(1, look(0x0200_0001), false, 0.0, 9.0);
        assert!((end_frame().expect("a model").heading - 350.0).abs() < 1e-3);
    }

    #[test]
    fn a_look_that_cannot_be_drawn_is_left_out() {
        reset();
        ask(1, 0x0200_0001, 0.0);
        ask(2, 0x0200_0002, 0.0);
        end_frame();
        fail(&look(0x0200_0002));
        assert_eq!(ask(2, 0x0200_0002, 0.1), Turn::Failed);
        ask(1, 0x0200_0001, 0.1);
        assert_eq!(end_frame().map(|r| r.look), Some(look(0x0200_0001)));
    }
}
