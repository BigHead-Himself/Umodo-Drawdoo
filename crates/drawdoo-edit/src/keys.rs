//! The keys that the board takes itself, for the cheat sheet: they are held or dragged with, or mean something else from one
//! moment to the next. All others are commands, and have hotkeys that can be changed.

pub struct Taken {
    /// The folder of the cheat sheet that they are in.
    pub group: &'static str,
    pub keys: &'static str,
    pub does: &'static str,
    pub about: &'static str,
    /// Only over the screen.
    pub free: bool,
}

const fn t(group: &'static str, keys: &'static str, does: &'static str, about: &'static str) -> Taken {
    Taken { group, keys, does, about, free: false }
}

const fn f(group: &'static str, keys: &'static str, does: &'static str, about: &'static str) -> Taken {
    Taken { group, keys, does, about, free: true }
}

pub const TAKEN: &[Taken] = &[
    t("Draw", "Drag", "Draws a line", "Where nothing is, or what F1 chose instead. A click ends it. A click alone makes a point"),
    t("Draw", "Ctrl+Drag", "A sharp point", "In a blue dot the line goes on, in a green one a point comes in. Elsewhere: a line along an axis"),
    t("Draw", "Shift+Drag", "A smooth point", "In a blue dot the line goes on, in a green one a point comes in"),
    t("Draw", "A", "As the left button", "On a point it moves what is selected, in a dot it adds a point, elsewhere it draws a line"),
    t("Draw", "Space+A", "A new line here", "Also on top of a point or a curve. Space+Drag does the same"),
    t("Draw", "Wheel", "Bends what is drawn", "The last piece of a line, or the end that is dragged. A rectangle gets rounder"),
    t("Draw", "Ctrl", "Keeps to an axis", "Pressed while something is drawn or moved"),
    t("Draw", "Space", "Moves what is drawn", "As long as it is held, the shape follows the pointer and doesn't grow"),
    t("Draw", "Q", "Draws by hand", "Hold it and move. It becomes a curve with few points"),
    t("Draw", "Z", "An arrow", "From its tail to its head"),
    t("Draw", "D", "A rectangle", "It grows from its center. The wheel makes it rounder, S makes it a square, V with the wheel gives it 3 to 12 corners"),
    t("Draw", "S", "A square", "It grows from its center, as round as the last one. The wheel makes it rounder, D makes it a rectangle"),
    t("Draw", "Space+D", "A rectangle from a corner", "F2+D turns around which of the two D does"),
    t("Draw", "Space+S", "A square from a corner", "F2+S turns around which of the two S does"),
    t("Draw", "F1+Q", "What a drag draws", "F1 with Q: by hand, A: a line, Z: an arrow, S: a square, D: a rectangle"),
    f("Draw", "G", "A picture of the screen", "A rectangle that becomes what is under it. While D or S draws something, G ends it that way"),
    f("Draw", "Space+G", "The same from a corner", "F2+D turns this around too"),
    t("Select", "Click", "A point", "Everything else isn't selected anymore"),
    t("Select", "Ctrl+Click", "One more, or one less", ""),
    t("Select", "Shift+Click", "All up to this point", "From the active one, the shorter way along the curve"),
    t("Edit", "Space", "Moves the nearest object", "Hold it and move, whatever is selected"),
    t("Edit", "X", "Deletes", "The selected points, or the one under the pointer. Held while the pointer moves: all that it crosses"),
    t("Edit", "Middle click", "Deletes", "As X"),
    t("Edit", "Alt+Middle click", "Dissolves", "As Alt+X: the points go, and the curve closes over the gap"),
    t("Edit", "Shift+X", "Dissolves one by one", "Hold it and turn the wheel. Down: the point that matters least goes. Up: it comes back"),
    t("Edit", "Space+M", "Mirrors", "A menu: left and right, or up and down, with a copy or without"),
    t("Edit", "`", "Aligns", "A menu for the selected points"),
    t("Edit", "Space+N", "Renames the drawdoo", "Or its space. Insert does the same"),
    t("Shape", "1", "Curvature", "Hold it and move up or down. Tapped: a bar stays until a click. While drawing: what the wheel changes"),
    t("Shape", "2", "Roundness", "As 1, of corners. Pressed again: both sides alike, or each by itself"),
    t("Shape", "3", "Thickness", "As 1"),
    t("Shape", "E", "Size", "Hold it and move: from the center of what is selected. Pressed again: only across, only up and down, both"),
    t("Shape", "Tab+E", "Size from the active point", ""),
    t("Shape", "R", "Turn", "Hold it and move: around the center of what is selected. Of one point alone: its handles"),
    t("Shape", "Tab+R", "Turn around the active point", ""),
    t("Shape", "Left Alt+Wheel", "Only the side before", "Of the point that is drawn or dragged. Left Win+Wheel: the side after it"),
    t("Handles", "Left Win+Drag", "Only this arm", "The other one stays as it is"),
    t("Show", "F2+Wheel", "Size of the magnifier", "While it is on"),
    t("Show", "F3+Wheel", "Zoom of the magnifier", "While it is on"),
    f("Show", "F4+Wheel", "Slows the mouse down", "While the magnifier is on. Never faster than it usually is"),
    t("Show", "F5", "How lines look", "A menu: smooth, as pixels, as scribbles"),
    t("Drawdoo", "F3", "Open, save, import", "A menu for spaces, drawdoos and pictures"),
    t("Drawdoo", "Right-click", "What can be done here", "The menu of an object, of a point, of the end of an arm, or of the board"),
    t("Drawdoo", "Esc", "One step back", "What is being done is given up, a menu is closed, the circle is left"),
    f("Drawdoo", "Ctrl+Shift+Alt+PrintScreen", "Ends Drawdoo at once", "If nothing else helps"),
];

/// Keys as an action names them, as people read them in Umodo.
pub fn read(keys: &str) -> String {
    let one = |k: &str| match k {
        "Lmouse" => "Click".to_string(),
        "Mmouse" => "Middle click".into(),
        "Rmouse" => "Right-click".into(),
        "vkC0" | "vkc0" => "`".into(),
        "LAlt" => "Left Alt".into(),
        "LWin" => "Left Win".into(),
        k => k.into(),
    };
    keys.split('+').map(one).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_read_as_everywhere() {
        assert_eq!(read("Tab+Mmouse"), "Tab+Middle click");
        assert_eq!(read("LWin+Rmouse"), "Left Win+Right-click");
        assert_eq!(read("vkC0+H"), "`+H");
        for t in TAKEN {
            assert!(t.does.chars().count() <= 28 && !t.does.ends_with('.') && !t.about.ends_with('.'), "{}", t.does);
            assert!(!t.keys.contains("mouse") && !t.about.contains("mouse ") && !t.about.contains("colour"), "{}", t.keys);
        }
    }
}
