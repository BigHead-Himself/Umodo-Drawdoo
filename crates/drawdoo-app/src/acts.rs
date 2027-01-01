//! Everything that a button and a command have in common: its icon, its name, its keys, and what it does.

use umodo_sdk::Command;

pub struct Act {
    pub name: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    /// The keys that the board doesn't take itself.
    pub keys: &'static [&'static str],
    /// The keys as people read them. Its button shows the first ones, its tip the others too.
    pub hot: &'static str,
    pub about: &'static str,
    pub group: &'static str,
}

impl Act {
    /// The keys that its button shows.
    pub fn key(&self) -> &'static str {
        self.hot.split(", ").next().unwrap_or("")
    }

    /// What its tip says. `named`: the button has its name on it already.
    pub fn tip(&self, named: bool) -> String {
        let mut out = if self.about.is_empty() || !named { self.title.to_string() } else { String::new() };
        let more = self.hot.split_once(", ").map_or(String::new(), |m| format!("Also {}", m.1));
        for s in [self.about, &more] {
            if !s.is_empty() {
                out += if out.is_empty() { "" } else { ". " };
                out += s;
            }
        }
        out
    }
}

const fn a(name: &'static str, icon: &'static str, title: &'static str, keys: &'static [&'static str], hot: &'static str, about: &'static str, group: &'static str) -> Act {
    Act { name, icon, title, keys, hot, about, group }
}

pub const ACTS: &[Act] = &[
    a("select-all", "circle-dot", "All", &["Ctrl+A"], "Ctrl+A", "Selects every point", "Select"),
    a("select-none", "circle-dashed", "None", &["Alt+A"], "Alt+A", "Nothing is selected", "Select"),
    a("select-one", "dot", "Only this one", &[], "Alt+Click", "Only the active point stays selected", "Select"),
    a("select-nearest", "mouse-pointer-click", "Nearest object", &[], "Tab+A, Tab+Click", "All points of the object nearest to the pointer", "Select"),
    a("select-active", "shapes", "Only the active object", &["Alt+Q"], "Alt+Q", "The points of other objects are left out", "Select"),
    a("select-whole", "waypoints", "Whole objects", &[], "Tab+Middle click", "All points of every object that has one selected", "Select"),
    a("select-swap", "contrast", "Swap", &[], "Tab+Y", "What was selected isn't, and the other way around", "Select"),
    a("select-fewer", "circle-minus", "Fewer", &[], "Tab+Wheel down", "The outermost points along each curve are left out", "Select"),
    a("select-more", "circle-plus", "More", &[], "Tab+Wheel up", "The next points along each curve too", "Select"),
    a("hide-points", "eye-off", "Hide points", &["vkc0+H"], "`+H", "The selected points don't show anymore, and nothing selects them. Without a selection: all show again", "Select"),
    a("circle", "circle-dashed", "Circle", &["C"], "C", "It acts on every point that it goes over, and the wheel makes it larger. Hold A to select, Q to leave out, X to delete, Alt to dissolve, S for segments", "Select"),
    a("undo", "undo-2", "Undo", &["Ctrl+Z"], "Ctrl+Z", "", "Edit"),
    a("redo", "redo-2", "Redo", &["Ctrl+Y", "Ctrl+Shift+Z"], "Ctrl+Y", "", "Edit"),
    a("copy", "copy", "Copy", &["Ctrl+C"], "Ctrl+C", "The objects with a selected point", "Edit"),
    a("paste", "clipboard-paste", "Paste", &["Ctrl+V"], "Ctrl+V", "Objects, or a picture from the clipboard", "Edit"),
    a("paste-here", "clipboard-check", "Paste in the same place", &["Ctrl+Shift+V"], "Ctrl+Shift+V", "", "Edit"),
    a("delete", "x", "Delete", &["Delete"], "X, Middle click, Delete", "The selected points. Dragging with the key deletes what the pointer crosses", "Edit"),
    a("delete-segment", "scissors", "Segment", &[], "Space+X", "The pieces of curve between selected points. Space with any key that deletes", "Edit"),
    a("dissolve", "circle-dashed", "Dissolve", &["Alt+X"], "Alt+X", "The points go, and the curve closes over the gap. Alt with any key that deletes", "Edit"),
    a("close", "refresh-ccw-dot", "Close or join", &["F"], "F", "Joins two ends that are selected, or else closes the active object", "Edit"),
    a("arrow", "move-up-right", "Line or arrow", &[], "Space+Z", "", "Edit"),
    a("layer-up", "bring-to-front", "Layer up", &[], "Tab+1", "", "Edit"),
    a("layer-down", "send-to-back", "Layer down", &[], "Tab+2", "", "Edit"),
    a("parent", "link", "Parent", &["T"], "T", "The active object becomes the parent of the others that are selected: they follow it", "Edit"),
    a("unparent", "unlink", "Unparent", &["Alt+T"], "Alt+T", "", "Edit"),
    a("rename", "type", "Rename", &["N", "F2"], "N, F2", "The active object. The drawdoo or its space: Space+N, Insert", "Edit"),
    a("comment", "message-square", "Comment", &[], "Space+C", "", "Edit"),
    a("copy-curvature", "copy", "Copy the curvature", &["vkc0+1"], "`+1", "The selected points get the active one's", "Shape"),
    a("copy-roundness", "copy", "Copy the roundness", &["vkc0+2"], "`+2", "The selected points get the active one's", "Shape"),
    a("copy-thickness", "copy", "Copy the thickness", &["vkc0+3"], "`+3", "The selected points get the active one's", "Shape"),
    a("copy-color", "copy", "Copy the color", &["vkc0+4"], "`+4", "The selected objects get the active one's", "Shape"),
    a("born-curvature", "undo-2", "Curvature as it was made", &["Alt+1"], "Left Alt+1", "", "Shape"),
    a("born-roundness", "undo-2", "Roundness as it was made", &["Alt+2"], "Left Alt+2", "", "Shape"),
    a("born-thickness", "undo-2", "Thickness as it was made", &["Alt+3"], "Left Alt+3", "", "Shape"),
    a("born-size", "undo-2", "Size as it was made", &["Alt+E"], "Left Alt+E", "", "Shape"),
    a("born-turn", "undo-2", "Turn as it was made", &["Alt+R"], "Left Alt+R", "", "Shape"),
    a("handles", "spline-pointer", "Show handles", &[], "Left Win", "The two arms of the points near the pointer. In free mode, while the key is held", "Handles"),
    a("handles-align", "git-commit-horizontal", "Align", &[], "Left Win+Click", "Both arms of a point in one line", "Handles"),
    a("handles-auto", "wand-sparkles", "Automatic", &[], "", "The arms follow the curvature again", "Handles"),
    a("sharp", "chevron-up", "Sharp", &[], "Left Win+Right-click", "", "Handles"),
    a("smooth", "spline", "Smooth", &[], "", "", "Handles"),
    a("as-two", "ellipsis", "As two points", &[], "Alt+X", "A rounded corner becomes the two points where its arc begins and ends", "Handles"),
    a("no-roundness", "square", "No roundness", &[], "", "X on a tick does it for one side", "Handles"),
    a("even", "square-round-corner", "Even / Free", &[], "2 again", "Whether both sides of a corner are alike", "Handles"),
    a("names", "case-sensitive", "Names", &[], "Tab+N", "", "Show"),
    a("comments", "message-square", "Comments", &[], "Tab+C", "", "Show"),
    a("links", "link", "Links", &[], "Tab+T", "Between children and their parents", "Show"),
    a("points-shown", "ellipsis", "Points while drawing", &[], "Tab+H", "", "Show"),
    a("tips", "panel-bottom", "Tips bar", &[], "", "The keys that matter now, along the bottom", "Show"),
    a("magnifier", "search", "Magnifier", &["F1"], "F1", "", "Show"),
    a("show-all", "maximize", "Show everything", &["Home"], "Home", "", "Show"),
    a("zoom-one", "scan", "Actual size", &["Ctrl+1"], "Ctrl+1", "", "Show"),
    a("copy-pixel", "pipette", "Copy the color under the pointer", &["vkc0+C"], "`+C", "", "Show"),
    a("delete-comments", "message-square-off", "Delete its comments", &[], "", "", "Object"),
    a("copy-image", "copy", "Copy image", &[], "", "", "Object"),
    a("fit", "maximize", "Fit to the screen", &[], "", "", "Object"),
];

pub fn get(name: &str) -> &'static Act {
    ACTS.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("{name} is no action"))
}

pub fn commands() -> Vec<Command> {
    ACTS.iter().map(|a| Command::new(a.name, a.title, a.icon, a.keys).area("board").group(a.group).about(a.about)).collect()
}
