//! What the panels have turned on for the left button, so that nobody has to hold a key for it.

use crate::editor::panel::Way;
use crate::editor::{Btn, Editor, Hit, Input, vk};

/// What a click on a point does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Click {
    #[default]
    Only,
    Add,
    Path,
}

/// What new points in a curve are like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ends {
    #[default]
    Usual,
    Sharp,
    Smooth,
}

/// What the panels have turned on for the pointer, so that nobody has to hold a key for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tools {
    pub click: Click,
    pub ends: Ends,
    /// Lines keep to an axis.
    pub axis: bool,
    /// Something new begins also on top of a point or a curve.
    pub ignore: bool,
    /// Dragging moves the nearest object.
    pub nearest: bool,
    /// Dragging makes a picture of the screen, where there is one under the board.
    pub screen: bool,
    /// The key of what the circle does.
    pub circle: u16,
    pub way: Way,
    /// Which parts of a color stay as they are: of the line, and of the inside.
    pub kept: [[bool; 4]; 2],
}

impl Tools {
    /// The left button goes down or up, and nothing is held or under way: the editor gets what the panels have chosen for it.
    /// `with`: the keys that go up with the button. False: it is a button like any other.
    pub fn press(&self, ed: &mut Editor, with: &mut Vec<u16>, down: bool) -> bool {
        let key = |ed: &mut Editor, vk: u16, down: bool| ed.input(Input::Key { vk, down });
        if !down {
            let held = std::mem::take(with);
            // The circle's own keys, Space and G do what the button does.
            match held.first() {
                Some(k) if *k != vk::LCTRL => key(ed, *k, false),
                _ => ed.input(Input::Button { b: Btn::L, down: false }),
            }
            held.iter().filter(|k| **k == vk::LCTRL).for_each(|k| key(ed, *k, false));
            return true;
        }
        let hit = ed.hit(ed.cursor, true);
        let (on_point, on_nothing) = (matches!(hit, Hit::Point { .. }), matches!(hit, Hit::Outer));
        let instead = match () {
            _ if ed.batch.is_some() => Some(self.circle),
            _ if self.nearest => Some(vk::SPACE),
            _ if self.screen && (on_nothing || self.ignore) => Some(vk::G),
            _ => None,
        };
        if let Some(k) = instead {
            *with = vec![k];
            key(ed, k, true);
            return true;
        }
        let first = match (on_point, on_nothing) {
            _ if self.ignore => Some(vk::SPACE),
            (true, _) if self.click == Click::Add => Some(vk::LCTRL),
            (true, _) if self.click == Click::Path => Some(vk::LSHIFT),
            (false, false) if self.ends == Ends::Sharp => Some(vk::LCTRL),
            (false, false) if self.ends == Ends::Smooth => Some(vk::LSHIFT),
            _ => None,
        };
        if let Some(k) = first {
            key(ed, k, true);
        }
        ed.input(Input::Button { b: Btn::L, down: true });
        if let Some(k) = first {
            key(ed, k, false);
        }
        if self.axis && ed.busy() {
            key(ed, vk::LCTRL, true);
            *with = vec![vk::LCTRL];
        }
        true
    }

    /// The color under the pointer goes to the inside or to the line of what is selected.
    pub fn take_color(ed: &mut Editor, fill: bool) {
        if let (Some([r, g, bl]), Some(t)) = (ed.pixel, ed.tints().into_iter().find(|t| t.fill == fill)) {
            let [h, s, v] = crate::editor::rgb_to_hsv(r, g, bl);
            ed.put_color(&t, [h, s, v, if t.hsva[3] > 0.0 { t.hsva[3] } else { 100.0 }], [false; 4]);
            ed.settle();
        }
    }
}
