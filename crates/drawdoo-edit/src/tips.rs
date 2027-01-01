//! The tips bar: the keys that matter now (what the pointer is over, what is selected, what is under way,
//! which leading key is held), the likeliest first. The host lays them out along the bottom of the screen
//! (`Editor::tips_rect`) and draws keys as keycaps, mouse buttons and the wheel as a small mouse, and how
//! a key is used as a dark circle with a letter (Q a quick press, H held, D dragged).

/// Each line of the bar is this tall (full-HD pixels, times the screen's scale).
pub const LINE_PX: f64 = 22.0;
/// The bar's lines.
pub const LINES: usize = 1;

/// A key of a tip: a keyboard key's name (a keycap; "S/D": either), or a mouse button or the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipKey {
    Key(&'static str),
    Mouse(MouseKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKey {
    Left,
    Middle,
    Right,
    Wheel,
}

/// How the keys are used: pressed quickly (Q), held (H), dragged (D). None: a plain press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum How {
    Quick,
    Hold,
    Drag,
}

impl How {
    pub fn letter(self) -> &'static str {
        match self {
            How::Quick => "Q",
            How::Hold => "H",
            How::Drag => "D",
        }
    }
}

impl Tip {
    /// The keys as the tips bar shows them: "Ctrl+Drag", "Hold 1", "Wheel".
    pub fn read(&self) -> String {
        let last = self.keys.len().saturating_sub(1);
        let mouse = |m: &MouseKey| match m {
            MouseKey::Left if self.how == Some(How::Drag) => "Drag",
            MouseKey::Left => "Click",
            MouseKey::Middle => "Middle click",
            MouseKey::Right => "Right-click",
            MouseKey::Wheel => "Wheel",
        };
        let all: Vec<String> = self.keys.iter().map(|k| match k {
            TipKey::Key(k) => crate::keys::read(k),
            TipKey::Mouse(m) => mouse(m).into(),
        }).collect();
        // A key of the keyboard is held while the pointer moves.
        let held = matches!(self.how, Some(How::Hold | How::Drag)) && matches!(self.keys.get(last), Some(TipKey::Key(_)));
        if held { format!("Hold {}", all.join("+")) } else { all.join("+") }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tip {
    pub keys: Vec<TipKey>,
    pub how: Option<How>,
    /// At most 60 characters.
    pub text: &'static str,
    /// How often it is expected to be used (higher first).
    pub rank: u32,
}

/// Where a tip applies (a tip shows when one of its flags is set now).
pub mod ctx {
    /// Nothing under way, no menu open.
    pub const IDLE: u64 = 1 << 0;
    /// The pointer in a point's selection zone, an end's insert zone (the blue dot), a curve's (the green
    /// dot), on a handle's tip, on a tick.
    pub const ON_POINT: u64 = 1 << 1;
    pub const ON_END: u64 = 1 << 2;
    pub const ON_CURVE: u64 = 1 << 3;
    pub const ON_HANDLE: u64 = 1 << 4;
    pub const ON_TICK: u64 = 1 << 5;
    /// Points selected, ticks selected, handles shown.
    pub const SEL: u64 = 1 << 6;
    pub const TICKS: u64 = 1 << 7;
    pub const HANDLES: u64 = 1 << 8;
    /// Creating a line, an arrow or extending one; a free-hand line; a rectangle, square or polygon.
    pub const CREATING: u64 = 1 << 10;
    pub const FREE: u64 = 1 << 11;
    pub const RECT: u64 = 1 << 12;
    /// Points pressed or dragged; a point being inserted.
    pub const MOVING: u64 = 1 << 13;
    pub const INSERTING: u64 = 1 << 14;
    /// A popup bar: held, sticky (its key tapped), and which (roundness, scale, the others) when sticky.
    pub const BAR_HELD: u64 = 1 << 15;
    pub const BAR_STICKY: u64 = 1 << 16;
    pub const STICKY_ROUND: u64 = 1 << 17;
    pub const STICKY_SCALE: u64 = 1 << 18;
    pub const STICKY_OTHER: u64 = 1 << 19;
    /// The scale bar (held or sticky).
    pub const BAR_SCALE: u64 = 1 << 20;
    /// Deleting by dragging; a handle or a tick dragged; Shift+X with the wheel; batch mode.
    pub const DELETING: u64 = 1 << 21;
    pub const HANDLE_DRAG: u64 = 1 << 22;
    pub const TICK_DRAG: u64 = 1 << 23;
    pub const SIMPLIFY: u64 = 1 << 24;
    pub const BATCH: u64 = 1 << 25;
    /// A menu, the recent ideks, a text field (a comment's), the color panel, its eyedropper, F4's panel.
    pub const MENU: u64 = 1 << 26;
    pub const RECENT: u64 = 1 << 27;
    pub const TEXT: u64 = 1 << 28;
    pub const COMMENT: u64 = 1 << 29;
    pub const COLOR: u64 = 1 << 30;
    pub const EYEDROPPER: u64 = 1 << 31;
    pub const DEFAULTS: u64 = 1 << 32;
    /// F1's magnifier is on.
    pub const MAGNIFIER: u64 = 1 << 33;
    /// Points are hidden (vkC0+H) and none is selected.
    pub const HIDDEN: u64 = 1 << 34;
    /// Where the pointer is: their tips come first.
    pub const UNDER: u64 = ON_POINT | ON_END | ON_CURVE | ON_HANDLE | ON_TICK;
    /// The general ones; between both, what is selected or shown (`SEL`, `TICKS`, `HANDLES`) a little ahead.
    pub const GENERAL: u64 = IDLE;
}

use ctx::*;

/// (where, keys joined by "+", how: Q / H / D / -, what it does, rank).
const TIPS: &[(u64, &str, char, &str, u32)] = &[
    // Nothing under way.
    (IDLE, "Lmouse", 'D', "Draw a line (or what F1 chose); a click: a point", 92),
    (IDLE, "Ctrl+Z", '-', "Undo (Ctrl+Shift+Z or Ctrl+Y: redo)", 90),
    (IDLE, "D", 'Q', "A rectangle from its center; Wheel: rounder", 86),
    (IDLE, "S", 'Q', "A square from its center; Wheel: rounder", 82),
    (IDLE, "Z", 'D', "An arrow: its tail where you press", 78),
    (IDLE, "Q", 'D', "A free-hand line", 76),
    (IDLE, "Rmouse", 'Q', "A menu for the object under the pointer", 72),
    (IDLE, "Space", 'D', "Move the object nearest the pointer", 70),
    (IDLE, "Tab+Lmouse", 'Q', "Select all of the object nearest the pointer", 68),
    (IDLE, "LWin", 'Q', "Show the handles near the pointer (again: hide)", 62),
    (IDLE, "Ctrl+A", '-', "Select every point", 55),
    (IDLE, "Mmouse", 'D', "Delete every point the drag crosses", 50),
    (IDLE, "Ctrl+V", '-', "Paste: copied points, a snip, pictures, a space", 48),
    (IDLE, "Space+S/D", 'Q', "A square / rectangle from a corner", 45),
    (IDLE, "Space+G", 'Q', "A picture of the screen, from a corner", 39),
    (IDLE, "G", 'Q', "A rectangle that becomes a picture of the screen", 40),
    (IDLE, "C", '-', "Batch mode: a circle that selects or deletes", 38),
    (IDLE, "vkC0+C", '-', "Copy the color under the pointer (F6: as what)", 37),
    (IDLE, "Space+Mmouse", 'D', "Delete the segments the drag crosses", 35),
    (IDLE, "Esc", '-', "Leave Drawdoo", 34),
    (IDLE, "F3", '-', "Open, save as, import, recent spaces, tips bar", 32),
    (IDLE, "F1", '-', "Magnifier on / off", 30),
    (MAGNIFIER, "F2+Wheel", 'H', "Magnifier: its size", 70),
    (MAGNIFIER, "F3+Wheel", 'H', "Magnifier: its zoom", 69),
    (MAGNIFIER, "F4+Wheel", 'H', "Mouse: slower, or faster again", 68),
    (MAGNIFIER, "F1", '-', "Magnifier off", 67),
    (IDLE, "Space+A", 'D', "A new point or line, even on a point", 30),
    (IDLE, "Alt+Lmouse", 'Q', "Select nothing (on a point: only it)", 30),
    (IDLE, "Ctrl+Shift+V", '-', "Paste where it was copied, on top", 30),
    (IDLE, "Ctrl+Shift+Z", '-', "Redo", 29),
    (IDLE, "Caps+F", '-', "Drawdoo off", 28),
    (IDLE, "F4", '-', "Settings of new objects", 26),
    (IDLE, "Ctrl+Lmouse", 'D', "A new line held to the X or Y axis", 25),
    (IDLE, "Tab+N", '-', "Names of the selected objects on / off", 24),
    (IDLE, "F5", '-', "The looks: default, glitch, scribbles", 22),
    (IDLE, "F6", '-', "What recordings, magnifier, snips, colors show", 21),
    (IDLE, "F1+Q/A/Z/S/D", '-', "What a drag draws: by hand, line, arrow, square, rectangle", 20),
    (IDLE, "Caps+H", 'H', "Hide the drawing (held: a peek)", 20),
    (IDLE, "Tab+C", '-', "Comments on / off", 18),
    (IDLE, "Space+N", '-', "Rename the drawdoo or the space", 16),
    (IDLE, "Ctrl+S/D", '-', "A square / rectangle (Ctrl again: one axis)", 14),
    (IDLE, "Tab+T", '-', "Parent links show / hide", 12),
    (IDLE, "Tab+H", '-', "Points and handles while drawing: show / hide", 11),
    (IDLE, "F2+S/D", '-', "S / D grow from a corner (again: the center)", 10),
    (IDLE, "Caps+G", '-', "A new space with a new drawdoo", 8),
    (IDLE, "Caps+D", '-', "The screen as a picture under everything", 8),
    // On a point.
    (ON_POINT, "Lmouse", 'D', "Move the selected points (this one too)", 96),
    (ON_POINT, "Lmouse", 'Q', "Select this point", 94),
    (ON_POINT, "Ctrl+Lmouse", 'Q', "Add this point to the selection, or take it out", 84),
    (ON_POINT, "X", 'Q', "Delete this point (or the selected ones)", 78),
    (ON_POINT, "Shift+Lmouse", 'Q', "Select the points from the active one to here", 74),
    (ON_POINT, "Alt+Lmouse", 'Q', "Select only this point", 70),
    (ON_POINT, "Rmouse", 'Q', "Its menu: handles, roundness, the object", 66),
    (ON_POINT, "Alt+X", 'Q', "Dissolve it: its neighbours stay joined", 56),
    (ON_POINT, "Tab+Lmouse", 'Q', "Select all of its object", 50),
    // On an end's insert zone (the blue dot), a curve's (the green dot).
    (ON_END, "Lmouse", 'D', "Extend the line from this end", 96),
    (ON_END, "Ctrl+Lmouse", 'D', "Extend it with a sharp point", 72),
    (ON_END, "Shift+Lmouse", 'D', "Extend it with a smooth point", 68),
    (ON_CURVE, "Lmouse", 'Q', "Insert a point here (the curve stays)", 94),
    (ON_CURVE, "Lmouse", 'D', "Insert a point and move it", 92),
    (ON_CURVE, "Ctrl+Lmouse", 'D', "Insert a sharp point", 72),
    (ON_CURVE, "Shift+Lmouse", 'D', "Insert a smooth point", 68),
    (ON_CURVE, "Rmouse", 'Q', "A menu for this object", 60),
    (ON_CURVE, "Space+X", 'Q', "Delete the segment nearest the pointer", 44),
    // On a handle's tip, on a tick.
    (ON_HANDLE, "Lmouse", 'D', "Move the handle (a smooth point's other turns with it)", 96),
    (ON_HANDLE, "Alt+Lmouse", 'D', "Move it alone (the handles break)", 88),
    (ON_HANDLE, "Rmouse", 'Q', "Its menu: align, automatic, length 0, sharp", 78),
    (ON_HANDLE, "Ctrl+Lmouse", 'D', "Move it held to the X or Y axis", 74),
    (ON_HANDLE, "LWin+Lmouse", 'D', "Move it alone (the handles break)", 70),
    (ON_TICK, "Lmouse", 'D', "That side's roundness (both if even)", 96),
    (ON_TICK, "Shift+Lmouse", 'D', "That side alone (the corner goes free)", 86),
    (ON_TICK, "Ctrl+Lmouse", 'D', "Both sides alike (the corner goes even)", 84),
    (ON_TICK, "Lmouse", 'Q', "Select the tick (then Wheel: its roundness)", 76),
    (ON_TICK, "X", 'Q', "That side's roundness off", 74),
    (ON_TICK, "Rmouse", 'Q', "Its menu: even, free, off, two points", 66),
    (ON_TICK, "LWin+Lmouse", 'Q', "The corner becomes two points", 62),
    // Points selected.
    (SEL, "1", 'H', "Curvature bar (tapped: it stays until a click)", 88),
    (SEL, "2", 'H', "Roundness bar (tapped: stays; 2 again: even/free)", 87),
    (SEL, "X", 'Q', "Delete the selected points", 82),
    (SEL, "E", 'H', "Scale them (tapped, E again: X only, Y only)", 74),
    (SEL, "3", 'H', "Thickness bar (tapped: it stays)", 72),
    (SEL, "4", '-', "The color panel", 70),
    (SEL, "R", 'H', "Turn them round their center", 68),
    (SEL, "Ctrl+C", '-', "Copy the selected points", 64),
    (SEL, "F", '-', "Close the object, or join two selected ends", 58),
    (SEL, "Alt+A", '-', "Select nothing", 52),
    (SEL, "N/F2", '-', "Rename the active point's object", 50),
    (SEL, "Alt+X", 'Q', "Dissolve the selected points", 46),
    (SEL, "Space+M", '-', "Mirror them (a menu)", 40),
    (SEL, "Tab+Wheel", '-', "Grow / shrink the selection along its objects", 40),
    (SEL, "Tab+1/2", '-', "Their objects one layer up / down", 38),
    (SEL, "vkC0", '-', "The align menu", 36),
    (SEL, "Tab+Y", '-', "Swap the selected and unselected points", 36),
    (SEL, "Space+C", '-', "A comment for the active point's object", 36),
    (SEL, "vkC0+H", '-', "Hide the selected points (their curves stay)", 35),
    (HIDDEN, "vkC0+H", '-', "Bring the hidden points back", 60),
    (SEL, "Tab+Mmouse", 'Q', "Select all of their objects", 34),
    (SEL, "LWin+Lmouse", 'Q', "Align the selected points' handles", 34),
    (SEL, "LWin+Rmouse", 'Q', "Make the selected points sharp", 34),
    (SEL, "vkC0+1/2/3/4", '-', "Copy the active one's curvature/roundness/thickness/color", 32),
    (SEL, "Space+Z", '-', "The active line becomes an arrow, or back", 30),
    (SEL, "Tab+E/R", 'H', "Scale / turn round the active point", 30),
    (SEL, "Alt+Q", '-', "Only the active object's points stay selected", 26),
    (SEL, "T", '-', "Their objects become the active one's children", 24),
    (SEL, "Shift+X", 'H', "Held, Wheel down: simplify the active object", 22),
    (SEL, "Alt+1/2/3/4/E/R", 'Q', "That setting back as the object was made", 20),
    (SEL, "Ctrl+F", '-', "Close it keeping the points where they are", 16),
    (SEL, "Alt+T", '-', "Their objects lose parents and children", 12),
    // Ticks selected, handles shown.
    (TICKS, "Wheel", '-', "The selected ticks' roundness", 92),
    (TICKS, "X", 'Q', "Their sides' roundness off", 84),
    (TICKS, "2", 'H', "The roundness bar for their sides", 70),
    (TICKS, "Alt+Wheel", '-', "Only each tick's own side (the corner goes free)", 64),
    (HANDLES, "LWin+Lmouse", 'Q', "Align the selected points' handles", 64),
    (HANDLES, "LWin+Rmouse", 'Q', "Make the selected points sharp", 62),
    (HANDLES, "LWin", 'Q', "Hide the handles", 60),
    // Creating.
    (CREATING | FREE | RECT, "Lmouse", 'Q', "Done: the new object ends here", 100),
    (CREATING | FREE | RECT, "Esc", '-', "Cancel it", 95),
    (CREATING, "Wheel", '-', "Bend the new segment", 88),
    (CREATING, "Ctrl", 'H', "Hold the new segment to the X or Y axis", 70),
    (CREATING | FREE | RECT, "Space", 'H', "Move it instead of growing it", 64),
    (CREATING | RECT, "1/2/3/4/E/R", 'Q', "Wheel: curvature/roundness/thickness/hue/size/turn", 56),
    (CREATING | FREE | RECT, "Tab+H", '-', "Points and handles show / hide", 42),
    (RECT, "Wheel", '-', "Rounder (even: to a stadium; free: an ellipse)", 90),
    (RECT, "2", 'Q', "Even / free corners", 66),
    (RECT, "S/D", 'Q', "A square / a rectangle", 58),
    (RECT, "Ctrl", 'H', "Only the width or only the height grows", 52),
    (RECT, "Alt+Wheel", '-', "Round the horizontal sides only", 50),
    (RECT, "LWin+Wheel", '-', "Round the vertical sides only", 48),
    (RECT, "Shift", 'H', "Square and rectangle swapped while held", 46),
    (RECT, "V+Wheel", 'H', "3 to 12 points", 44),
    (RECT, "G", 'Q', "End it: it becomes a picture of the screen", 30),
    // Points dragged, a point inserted.
    (MOVING | INSERTING, "Esc", '-', "Put them back", 92),
    (MOVING | INSERTING, "Ctrl", 'H', "Hold to the X or Y axis", 86),
    (MOVING, "Wheel", '-', "Their curvature (an open end: bends its segment)", 80),
    (INSERTING, "Wheel", '-', "The new point's curvature", 90),
    (MOVING | INSERTING, "1/2/3/4/E/R", 'H', "Wheel: curvature/roundness/thickness/hue/size/turn", 60),
    (MOVING | INSERTING, "Alt+Wheel", '-', "Only the incoming side (towards the point before)", 56),
    (MOVING | INSERTING, "LWin+Wheel", '-', "Only the outgoing side (towards the point after)", 54),
    // A popup bar.
    (BAR_HELD | BAR_STICKY, "", '-', "Move up / down: the value", 96),
    (BAR_HELD, "", '-', "Let go of the key: keep it", 94),
    (BAR_STICKY, "Lmouse", 'Q', "Confirm", 100),
    (BAR_HELD | BAR_STICKY, "Esc", '-', "Put it back", 92),
    (STICKY_ROUND, "2", 'Q', "Even / free", 84),
    (STICKY_SCALE, "E", 'Q', "X only, then Y only, then both", 84),
    (BAR_SCALE, "Ctrl", 'H', "X or Y only, as you move (right / up: bigger)", 80),
    (BAR_HELD | BAR_STICKY, "Wheel", '-', "Small steps", 70),
    (BAR_STICKY, "Enter", '-', "Confirm", 60),
    (STICKY_OTHER, "1/3/R", 'Q', "Confirm", 50),
    // Deleting, a handle or a tick dragged, Shift+X, batch mode.
    (DELETING, "", '-', "Drag over points (or segments) to delete them", 90),
    (DELETING | HANDLE_DRAG | TICK_DRAG, "Esc", '-', "Put it back", 92),
    (HANDLE_DRAG, "Ctrl", 'H', "Hold the handle to the X or Y axis", 86),
    (TICK_DRAG, "Shift", 'H', "That side alone (the corner goes free)", 88),
    (TICK_DRAG, "Ctrl", 'H', "Both sides alike (the corner goes even)", 86),
    (SIMPLIFY, "Wheel", '-', "Down: dissolve the least useful point; up: back", 96),
    (BATCH, "C/Esc", '-', "Leave batch mode", 92),
    (BATCH, "A", 'H', "Select the points under the circle", 90),
    (BATCH, "Wheel", '-', "The circle's size", 88),
    (BATCH, "X", 'H', "Delete the points under the circle", 85),
    (BATCH, "Q", 'H', "Deselect the points under the circle", 80),
    (BATCH, "S", 'H', "Delete the segments under the circle", 72),
    (BATCH, "Alt", 'H', "Dissolve the points under the circle", 70),
    // Menus and panels.
    (MENU, "Lmouse", 'Q', "Choose (outside: close)", 96),
    (MENU, "Esc", '-', "Close the menu", 92),
    (MENU, "", '-', "An item's letter or digit chooses it", 90),
    (RECENT, "Lmouse", 'Q', "Open the space", 96),
    (RECENT, "Up/Down", '-', "Move along the list (Enter: open)", 90),
    (RECENT, "Wheel", '-', "Scroll", 88),
    (RECENT, "Esc", '-', "Close", 86),
    (TEXT, "Enter", '-', "Done", 96),
    (COMMENT, "Shift+Enter", '-', "A new line", 94),
    (TEXT, "Esc", '-', "Cancel", 92),
    (COLOR, "Lmouse", 'D', "A slider (on a value: type it, then Enter)", 94),
    (COLOR, "Esc", '-', "Close the panel", 90),
    (COLOR, "Lmouse", 'Q', "The pipette: a color off the screen", 80),
    (COLOR, "", '-', "The padlock frees saturation, value, alpha", 60),
    (EYEDROPPER, "Lmouse", 'Q', "Take the color of the framed pixel", 96),
    (EYEDROPPER, "Esc", '-', "Back to the panel", 90),
    (EYEDROPPER, "Arrows", '-', "Move one pixel", 88),
    (DEFAULTS, "Lmouse", 'Q', "Choose; drag the slider: how far colors vary", 94),
    (DEFAULTS, "Esc", '-', "Close", 90),
    (DEFAULTS, "Wheel", '-', "How far new colors vary", 80),
];

fn parse_keys(s: &'static str) -> Vec<TipKey> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split('+')
        .map(|k| match k {
            "Lmouse" => TipKey::Mouse(MouseKey::Left),
            "Mmouse" => TipKey::Mouse(MouseKey::Middle),
            "Rmouse" => TipKey::Mouse(MouseKey::Right),
            "Wheel" => TipKey::Mouse(MouseKey::Wheel),
            k => TipKey::Key(k),
        })
        .collect()
}

fn parse_how(c: char) -> Option<How> {
    match c {
        'Q' => Some(How::Quick),
        'H' => Some(How::Hold),
        'D' => Some(How::Drag),
        _ => None,
    }
}

/// Every tip, as written (for the tests and the cheat sheet's check).
pub fn all() -> Vec<(u64, Tip)> {
    TIPS.iter().map(|&(w, k, h, t, r)| (w, Tip { keys: parse_keys(k), how: parse_how(h), text: t, rank: r })).collect()
}

/// Whether the keys name `key` (a keycap "S/D" names S and D).
fn names(keys: &[TipKey], key: &str) -> bool {
    keys.iter().any(|k| matches!(k, TipKey::Key(n) if n.split('/').any(|x| x == key)))
}

/// The tips for context `c` (`ctx` flags), the likeliest first: those for where the pointer is before the
/// others, those for what is selected a little ahead of the general ones, then by rank; each key and use
/// once. `held`: the leading keys held with nothing under way (their combinations only, when there are any).
pub fn tips_for(c: u64, held: &[&str]) -> Vec<Tip> {
    let mut found: Vec<(u32, usize, Tip)> = all()
        .into_iter()
        .enumerate()
        .filter(|(_, (w, _))| w & c != 0)
        .map(|(i, (w, t))| {
            let boost = if w & c & UNDER != 0 {
                1000
            } else if w & c & !GENERAL != 0 {
                15
            } else {
                0
            };
            (t.rank + boost, i, t)
        })
        .collect();
    if !held.is_empty() {
        let with: Vec<(u32, usize, Tip)> = found.iter().filter(|(_, _, t)| held.iter().all(|k| names(&t.keys, k))).cloned().collect();
        if !with.is_empty() {
            found = with;
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<Tip> = Vec::new();
    for (_, _, t) in found {
        if !out.iter().any(|o| o.keys == t.keys && o.how == t.how) {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tip_is_short_and_its_keys_read() {
        for (w, t) in all() {
            assert!(t.text.chars().count() <= 60, "{} ({} characters)", t.text, t.text.chars().count());
            assert!(w != 0, "{}", t.text);
            for k in &t.keys {
                if let TipKey::Key(n) = k {
                    assert!(!n.is_empty() && !n.contains(' '), "{:?} in {}", n, t.text);
                }
            }
        }
    }

    #[test]
    fn particular_tips_come_first_and_held_keys_show_their_combinations() {
        let t = tips_for(IDLE | ON_POINT, &[]);
        assert_eq!(t[0].text, "Move the selected points (this one too)");
        let t = tips_for(IDLE | SEL, &["Tab"]);
        assert!(!t.is_empty() && t.iter().all(|x| names(&x.keys, "Tab")), "{t:?}");
        // Shift held with nothing of its own: the usual tips.
        assert!(!tips_for(IDLE, &["Shift"]).is_empty());
        // Each key and use once.
        let t = tips_for(IDLE | SEL | ON_POINT, &[]);
        let xs = t.iter().filter(|x| x.keys == vec![TipKey::Key("X")] && x.how == Some(How::Quick)).count();
        assert_eq!(xs, 1);
    }
}
