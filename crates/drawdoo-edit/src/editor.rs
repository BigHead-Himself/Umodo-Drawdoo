//! Every key and gesture of the Drawdoo plan (`N-ALL\UMOD\Drawdoo.md`, with
//! the decisions in `Drawdoo - evaluation.md`). The host feeds it input
//! events (keys, mouse buttons, pointer moves, the wheel, typed characters)
//! and reads back what to show (`View` parts) and what to do (`Effect`s:
//! confine or move the pointer, save, look up what a shape points at, open
//! another file, go away).
//!
//! Combinations are worked out when the main key goes down; after that the
//! leading keys (Space, Tab, vkC0, Alt, Ctrl, Shift) can be let go, and the
//! gesture lasts until the main key goes up. Ctrl pressed after the main key
//! locks the movement to the X or Y axis. Esc cancels the gesture under way;
//! with none, it closes the open menu; with none, it leaves batch mode; with
//! none, Drawdoo goes away.
//!
//! Two gestures steer the pointer themselves: the popup bars (1, 2, R, E)
//! and dragging a point. While one is under way the host swallows the
//! pointer's moves and hands over how far it moved (`Input::Delta`, after
//! `Effect::Relative(true)`); the editor puts the pointer where it belongs
//! (`Effect::Warp`): on the dragged point's centre, or on the bar, held at
//! its end while the values go on moving.

use crate::freehand::Freehand;
use crate::geom::{self, GPt, Handles, V, v};
use crate::model::{self, Born, DEFAULT_COLOR, Doc, Id, Kind, Object, Point, PointExt, PointsAt};
use crate::ops::{self, History, Op};
use crate::readout::ColorFormat;
use crate::stored::{self, Make};
use crate::tips;
use crate::written::{Did, Written};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub mod panel;

/// Windows virtual-key codes (other systems map theirs to these).
pub mod vk {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const ENTER: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CTRL: u16 = 0x11;
    pub const ALT: u16 = 0x12;
    pub const CAPSLOCK: u16 = 0x14;
    pub const ESC: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const RIGHT: u16 = 0x27;
    pub const UP: u16 = 0x26;
    pub const DOWN: u16 = 0x28;
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const K1: u16 = 0x31;
    pub const K2: u16 = 0x32;
    pub const K3: u16 = 0x33;
    pub const K4: u16 = 0x34;
    pub const K5: u16 = 0x35;
    pub const K6: u16 = 0x36;
    pub const A: u16 = 0x41;
    pub const C: u16 = 0x43;
    pub const D: u16 = 0x44;
    pub const E: u16 = 0x45;
    pub const F: u16 = 0x46;
    pub const H: u16 = 0x48;
    pub const L: u16 = 0x4C;
    pub const M: u16 = 0x4D;
    pub const N: u16 = 0x4E;
    pub const O: u16 = 0x4F;
    pub const Q: u16 = 0x51;
    pub const P: u16 = 0x50;
    pub const R: u16 = 0x52;
    pub const S: u16 = 0x53;
    pub const T: u16 = 0x54;
    pub const V: u16 = 0x56;
    pub const W: u16 = 0x57;
    pub const X: u16 = 0x58;
    pub const Y: u16 = 0x59;
    pub const Z: u16 = 0x5A;
    pub const G: u16 = 0x47;
    pub const LWIN: u16 = 0x5B;
    /// Not a key: LWin went to Windows with another key (Win+D...), so its going up is no tap.
    pub const LWIN_SENT: u16 = 0xE8;
    pub const RWIN: u16 = 0x5C;
    pub const F1: u16 = 0x70;
    pub const F2: u16 = 0x71;
    pub const F3: u16 = 0x72;
    pub const F4: u16 = 0x73;
    pub const F5: u16 = 0x74;
    pub const F6: u16 = 0x75;
    pub const LSHIFT: u16 = 0xA0;
    pub const RSHIFT: u16 = 0xA1;
    pub const LCTRL: u16 = 0xA2;
    pub const RCTRL: u16 = 0xA3;
    pub const LALT: u16 = 0xA4;
    pub const RALT: u16 = 0xA5;
    pub const OEM3: u16 = 0xC0;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Btn {
    L,
    R,
    M,
    X1,
    X2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key { vk: u16, down: bool },
    Button { b: Btn, down: bool },
    /// The pointer, in screen pixels.
    Move { x: f64, y: f64 },
    /// How far the pointer was moved, while the host swallows its moves (`Effect::Relative`).
    Delta { dx: f64, dy: f64 },
    /// Wheel notches, up positive.
    Wheel { notches: f64 },
    /// A character typed into an open text field (the host translates keys
    /// with the keyboard layout when `wants_text` says so).
    Char(char),
}

/// What the host must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// A text goes to the clipboard, from a text field.
    CopyText(String),
    /// The text on the clipboard comes into the text field: `put_text`.
    PasteText,
    /// true: swallow the pointer's moves and send `Input::Delta` (the editor
    /// places the pointer with `Warp`); false: back to normal.
    Relative(bool),
    /// Put the pointer here.
    Warp(i32, i32),
    /// New operations are in the history: append them to the file, save the snapshot.
    Saved,
    /// Find out what these objects point at (window, UI element) and give it to `set_targets`.
    Targets(Vec<Id>),
    /// Drawdoo goes inactive (Esc: and hidden).
    Deactivate { hide: bool },
    /// F3 (the latest file).
    OpenFile(FileNav),
    /// F1: list the most recent ideks and hand them to `show_recent`.
    ListRecent,
    /// An idek (a folder) or a drawdoo chosen in the recent ideks menu (F1): open it.
    OpenPath(String),
    /// F3's menu: a Windows dialog to choose what to open, save as or import.
    Dialog(Dialog),
    /// A picture from the clipboard (an image, or picture files copied): the host reads it, copies it into
    /// the idek and calls `add_picture`.
    PastePicture,
    /// Ctrl+V: the host looks at the clipboard: an image or picture files (`add_picture`), an idek folder
    /// (merged into this idek), else the objects copied in Drawdoo (`paste`).
    Paste,
    /// Ctrl+C copied objects: the host empties the clipboard, so Ctrl+V pastes them, not an older image.
    Copied,
    /// A picture's menu, "Copy image": the host puts it on the clipboard, for other programs the image as it shows,
    /// for Drawdoo the object itself (`paste_objects`).
    CopyPicture(Id),
    /// vkC0+C: the host puts the colour under the pointer on the clipboard as text, written as `readout.copy` says.
    CopyColor,
    /// F4 held and the wheel, the magnifier on: the mouse slower (down) or faster again (up), a notch a step, and never faster
    /// than without Drawdoo. The host says by how much, and sets it back once the magnifier is off.
    SlowMouse(f64),
    /// G, or a menu: the screen under this object (without the drawdoo), as its picture: the host captures it
    /// and calls `grabbed`.
    Grab(Id),
    /// The snip (LWin+RButton) ended without a picture (Esc, RButton): the host lets go as before.
    SnipEnded,
    /// A picture switched to Clip: the host draws what shows of it (mirrored tiles or edge pixels too)
    /// into a new image and calls `baked`.
    BakePicture(Id),
    /// Space+N / Insert, then I: the idek gets this name (the host renames its folder, then calls `idek_renamed`).
    RenameIdek(String),
    /// Insert: the file gets this name (the host renames it, then calls `file_renamed`).
    RenameFile(String),
    /// F6's menu changed `capture`: the host puts its windows in or out of recordings and keeps the settings.
    CaptureChanged,
    /// F6's menu: Mindoo's widgets in screen recordings (true) or not; the host tells Mindoo.
    MindooRecorded(bool),
    /// F6's menu opened: the host asks Mindoo whether it runs and is recorded, and calls `set_mindoo`.
    QueryMindoo,
}

/// What F3's menu asks the host to do through a Windows dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Open another idek (a folder).
    OpenIdek,
    /// Save the idek as a new one (a new folder, copied).
    SaveIdekAs,
    /// Import another idek: its drawdoos' objects and its pictures added to this one.
    ImportIdek,
    /// Import drawdoo files: their objects added.
    ImportDrawdoos,
    /// Import picture files: each a picture object.
    ImportPictures,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileNav {
    Previous,
    Next,
    Latest,
}

/// Sizes from the plan, in full-HD pixels (multiplied by the screen's scale).
#[derive(Clone, Debug)]
pub struct Config {
    /// A middle point's (or a closed object's corner's) selection zone.
    pub select_radius: f64,
    /// An open object's end's selection zone.
    pub select_radius_end: f64,
    /// An end's insert zone (beyond its selection zone).
    pub extend_zone: f64,
    pub curve_zone: f64,
    /// Unselected points show within this distance of the pointer.
    pub show_zone: f64,
    pub drag_start: f64,
    pub thickness: f64,
    pub free_thickness: f64,
    pub free_end_thickness: f64,
    pub arrow_thickness: f64,
    pub rect_curvature: f64,
    pub handle_step: f64,
    pub curvature_step: f64,
    pub bar_height: f64,
    pub batch_radius: f64,
    pub fit_tolerance: f64,
    /// Free-hand strokes are smoothed over about this many pixels before fitting.
    pub free_smoothing: f64,
    pub corner_degrees: f64,
    pub min_thickness: f64,
    pub max_thickness: f64,
    /// The wheel's modes (1, 2, 3, E, R during a gesture), per notch: thickness times this, hue
    /// plus this many degrees, size times this, a turn of this many degrees.
    pub thickness_factor: f64,
    pub hue_step: f64,
    pub scale_factor: f64,
    pub rotate_degrees: f64,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            select_radius: 18.0,
            select_radius_end: 16.0,
            extend_zone: 36.0,
            curve_zone: 36.0,
            show_zone: 70.0,
            drag_start: 3.0,
            thickness: 2.0,
            free_thickness: 4.0,
            free_end_thickness: 1.0,
            arrow_thickness: 4.0,
            rect_curvature: 0.15,
            handle_step: 0.04,
            curvature_step: 0.1,
            bar_height: 300.0,
            batch_radius: 40.0,
            fit_tolerance: 4.0,
            free_smoothing: 6.0,
            corner_degrees: 55.0,
            min_thickness: 1.0,
            max_thickness: 30.0,
            thickness_factor: 1.1,
            hue_step: 10.0,
            scale_factor: 1.06,
            rotate_degrees: 5.0,
        }
    }
}

/// The artistic looks (F5, F6): what the drawing layer shows instead of smooth strokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    None,
    /// Glitchy flat-colour pixels (`glitch`).
    Glitch,
    /// Pencil strokes (`scribble`).
    Scribbles,
}

impl Art {
    pub fn word(self) -> &'static str {
        match self {
            Art::None => "none",
            Art::Glitch => "glitch",
            Art::Scribbles => "scribbles",
        }
    }
    pub fn from_word(w: &str) -> Art {
        match w {
            "glitch" | "true" => Art::Glitch,
            "scribbles" => Art::Scribbles,
            _ => Art::None,
        }
    }
}

/// The settings of new objects (F4): kinds, what each stores, the copying rules.
pub use crate::stored::{Defaults, Group, Stored, stored_of, vary_color};

/// What the wheel does while 1, 2, 3, E or R is switched on during a gesture
/// (a new object being drawn: all of it; points pressed or dragged: those
/// selected): curvature, thickness (in proportion), hue, size, turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelMode {
    Curvature,
    Roundness,
    Thickness,
    Hue,
    Scale,
    Rotate,
}

impl WheelMode {
    fn of_key(k: u16) -> Option<WheelMode> {
        Some(match k {
            vk::K1 => WheelMode::Curvature,
            vk::K2 => WheelMode::Roundness,
            vk::K3 => WheelMode::Thickness,
            vk::K4 => WheelMode::Hue,
            vk::E => WheelMode::Scale,
            vk::R => WheelMode::Rotate,
            _ => return None,
        })
    }
    fn word(self) -> &'static str {
        match self {
            WheelMode::Curvature => "curvature",
            WheelMode::Roundness => "roundness",
            WheelMode::Thickness => "thickness",
            WheelMode::Hue => "hue",
            WheelMode::Scale => "size",
            WheelMode::Rotate => "turn",
        }
    }
}

/// The hue moved by `deg`; with the padlock locked, saturation and value at 80
/// and alpha at 100 (as the colour panel does), so even white shows it.
pub fn hue_shifted(c: [f64; 4], deg: f64, locked: bool) -> [f64; 4] {
    let h = (c[0] + deg).rem_euclid(360.0);
    if locked { [h, 80.0, 80.0, 100.0] } else { [h, c[1], c[2], c[3]] }
}

/// Red, green, blue (0-255) as hue 0-360, saturation and value 0-100.
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> [f64; 3] {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 1e-12 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max <= 1e-12 { 0.0 } else { d / max };
    [h.rem_euclid(360.0), s * 100.0, max * 100.0]
}

/// The pointer's look: a cross; four small triangles round a point (in its
/// selection zone, and while dragging it); an arrow over a menu or panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Cross,
    Point,
    Arrow,
    /// On a handle's tip or a tick (it grows instead).
    Hidden,
}

/// The cheat sheet (CapsLock while Drawdoo is on): sections ("#" first) and
/// keys with what they do, in the plan's way of writing keys.
/// The source of a CapsLock+D picture (the screen under everything): `Editor::is_screen_background`.
pub const SCREEN_SOURCE: &str = "a screenshot of the whole screen";
/// F1's magnifier (2026-12-04): a circle round the pointer showing what is under it (programs and drawings)
/// enlarged, following the pointer; only a view (clicks and drawing happen at the real pointer). While it is
/// on, F2 + wheel sets its size, F3 + wheel its zoom, and F4 + wheel slows the mouse down (what these keys do otherwise waits until
/// it is off).
/// The host draws it in the editing layer (left out of screen captures) from a copy of the screen under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magnifier {
    pub on: bool,
    /// Its diameter, full-HD pixels (times the screen's scale).
    pub size: f64,
    /// How many times larger.
    pub zoom: f64,
}

impl Default for Magnifier {
    fn default() -> Magnifier {
        Magnifier { on: false, size: MAG_SIZE, zoom: MAG_ZOOM }
    }
}

/// The magnifier's default diameter and zoom, and their limits.
pub const MAG_SIZE: f64 = 260.0;
pub const MAG_ZOOM: f64 = 2.5;
const MAG_SIZES: (f64, f64) = (80.0, 900.0);
pub const MAG_ZOOMS: (f64, f64) = (1.25, 12.0);

impl Magnifier {
    /// Within its limits (a settings file edited by hand).
    pub fn clamped(self) -> Magnifier {
        Magnifier { on: self.on, size: self.size.clamp(MAG_SIZES.0, MAG_SIZES.1), zoom: self.zoom.clamp(MAG_ZOOMS.0, MAG_ZOOMS.1) }
    }
}

/// A snip's `source` (LWin+RButton): what makes a picture a snip, Sticky on or off.
pub const SNIP_SOURCE: &str = "a snip of the screen (LWin+RButton)";

pub const CHEAT_SHEET: &[(&str, &str)] = &[
    ("#", "Basics"),
    ("", "Press within 18 px of a point (16 px at a line's end) to select it; drag to move the selected points."),
    ("", "Blue dot (within 36 px of a line's end): a press extends the line from that end. Green dot (within 36 px of a curve): a press inserts a point there; all that object's points show."),
    ("", "A press starts an action, letting go ends it (creating an object goes on until an Lmouse click), Esc before that cancels it. Space, Tab, vkC0, Alt, Ctrl and Shift count when held as the main key goes down; after that they can be let go."),
    ("", "Selected points are bright, the active one (the last selected) yellow. Unselected points show only near the pointer."),
    ("", "Points always lie on the curve. Curvature runs from -1 to 1: 1 smooth, 0 a sharp corner, below 0 pinched into a spike (a funnel); on its way across, it stops at 0. Each point has two handles, automatic (a pale purple ring round the point) unless set by hand (pale orange; LWin)."),
    ("", "Roundness (2) rounds a sharp corner with an arc that can be taken back: its would-be points show as ticks. Even: both sides alike (pale purple); free: each side by itself (pale orange; a rectangle rounded all the way is an ellipse). D and S start even and sharp."),
    ("", "A point is curved or rounded, never both: setting its roundness sets its curvature to 0, setting its curvature takes its roundness off. Either makes hand-set handles automatic again."),
    ("", "Drawdoo is the app; a drawdoo is a file of drawings. A space is a folder holding drawdoos and pictures: one is open at a time."),
    ("", "The tips bar (F3: on / off) along the bottom of the screen shows the keys that matter now, the likeliest first: a small mouse for Lmouse, Mmouse, Rmouse and the wheel (an up / down arrow); Q a quick press, H held, D dragged. More on cheat sheet (a click) opens this sheet. At its right end: the length of the curve, in pixels, from the active point to the selected point of the same object farthest from it along the curve (a closed shape: the shorter way round), and the colour under the pointer (F6: how it is written)."),
    ("Ctrl+Shift+Alt+PrintScreen", "The emergency key: Drawdoo and AutoHotkey end at once (start Master AHK V1 again afterwards). Drawdoo never covers Task Manager (Ctrl+Shift+Esc): in front of it, and on other virtual desktops, it is hidden and off."),
    ("#", "Drawing"),
    ("A (drag)", "On a point: move the selected points (a point not selected yet is selected alone first). In a blue dot zone: extend. In a green dot zone: insert a point (the curve kept as it was as far as it can be; the pointer goes onto the point). Inside a closed shape whose points are all selected: move it. Elsewhere: a new point (click twice), or a line (sharp at both ends unless the wheel bent it)"),
    ("Lmouse (drag)", "Same as above; on the empty screen it draws what F1 chose (a line unless changed)."),
    ("Creating (A, Lmouse, S, D, Q, Z, G)", "Goes on when the key or button is let go: moving grows or moves the new object, 1/2/3/4/E/R give the wheel another job; an Lmouse click ends it"),
    ("Ctrl+Lmouse (drag)", "In a blue / green dot zone: extend / insert with a sharp point (curvature 0). Elsewhere: a new line held to the X or Y axis while Ctrl is held"),
    ("Shift+Lmouse (drag)", "In a blue / green dot zone: extend / insert with a smooth point (curvature 1)"),
    ("Space+A", "A new point or line where you are, even on a point or in a dot zone"),
    ("Space+Lmouse", "Same as above."),
    ("Wheel (while drawing)", "A line or an arrow being drawn, a line being extended, or a line's end being dragged: bends that segment (a middle point, to the left of the drawing direction for wheel up). A point just inserted: its curvature"),
    ("Ctrl (after the press)", "Pressed after the main key (or let go and pressed again): keeps the new segment, or the moved points, on the X or Y axis"),
    ("Space (while drawing)", "The new object follows the pointer without growing; let Space go and it grows again"),
    ("Tab+H", "Points and handles show / hide while an object is being drawn, on the screen, in the magnifier and in recordings (hidden at first); pressed before or while drawing. They always show when nothing is being drawn"),
    ("1/2/3/4/E/R (while drawing)", "Tapped: the wheel changes the whole new object's curvature / roundness / thickness / hue / size / turn instead of its usual job; the same key again: the usual job"),
    ("2 (while the wheel rounds)", "Switches between even and free roundness (D and S: the wheel rounds from the start)"),
    ("LAlt / LWin + Wheel", "One side only: LAlt a point's incoming handle (towards the point before it), LWin its outgoing one (they stay set by hand, also for a point just inserted and dragged on); a tick's own side; a rectangle's horizontal sides (LAlt) or vertical ones (LWin); even goes free"),
    ("Z (drag)", "An arrow: its tail where you press, its head where you let go"),
    ("D", "A rectangle growing from its centre; Wheel: roundness (even: up to a stadium; free: up to an ellipse); S while drawing: a square; Shift held: the other one while held; V held + Wheel: 3 to 12 points"),
    ("S", "A square growing from its centre, as round as the last square; Wheel: up to a circle; D while drawing: a rectangle"),
    ("Space+D / Space+S", "The same, growing from the corner where you press (F2+D / F2+S swap the two)"),
    ("Ctrl+D / Ctrl+S", "A rectangle / a square, as D / S; Ctrl let go and pressed again while drawing holds the scaling to an axis"),
    ("F2+D / F2+S", "D / S grow from a corner and Space+D / Space+S from the centre (again: back)"),
    ("G", "A rectangle (a picture's settings) that becomes a picture of the screen under it when the click ends it; G while drawing D or S: ends it that way, keeping its look"),
    ("Space+G", "The same from a corner instead of its centre (F2+D turns that round)"),
    ("Rmouse on a closed shape, G", "Fill with the screen: it becomes a picture of the screen under it (without the drawdoo), squares and rectangles in Clip mode, other shapes in Mirror mode"),
    ("Q (drag)", "A free-hand line (smoothed and fitted to few points as you draw)"),
    ("Ctrl (while drawing D or S)", "Holds the scaling to the X or Y axis from where Ctrl went down (only the width or only the height changes)"),
    ("CapsLock+D", "The screen (without the drawdoo) as a picture under everything, not selectable, no border, sharp corners, new objects its children (Drawdoo off: in a new space, then on). It shows only while Drawdoo is on; off, the drawings stay over the real screen"),
    ("Rmouse (click)", "A menu for the object under the pointer (a picture: Clip (on its points; corners dragged with the aspect ratio free distort it), Mirror or Edge (in place: moving points shows mirrored tiles or edge pixels), its padlocks...), or for the empty screen"),
    ("#", "Changing the selected points"),
    ("1 (hold, move up / down)", "Their curvature (-1 pinched to 1 smooth)"),
    ("2 (hold, move up / down)", "Their roundness (0 sharp to 1 rounded all the way)"),
    ("3 (hold, move up / down)", "Their thickness"),
    ("R (hold) / Tab+R", "Turn them round their centre / round the active point; one point selected: turn its handles"),
    ("E (hold) / Tab+E", "Spread them from their centre / from the active point; one point selected: scale its handles (a rounded corner: its roundness); Ctrl held: X only or Y only, as the pointer moves (right / up: bigger)"),
    ("1/2/3/E/R (tapped)", "The bar stays, following the pointer, until a click (or Enter) confirms it; Esc cancels. 2 again: even / free; E again: X only (move left / right), again Y only, again both; 1, 3, R again: done"),
    ("1/2/3/4/E/R (Lmouse held)", "On points pressed or dragged, or a point being extended or inserted: the wheel changes the selected points' curvature / roundness / thickness / their objects' hue / size / turn (held: while held; tapped: until tapped again)"),
    ("Wheel (Lmouse held on points)", "Several points dragged (or one not at a line's end): their curvature (LAlt or LWin: one side). One line end: bends its segment"),
    ("LAlt+1/2/3/4/E/R (quick tap)", "Back to what it was when the object was made: curvature and handles / roundness / thickness / colour / size / turn"),
    ("LWin (tap / hold)", "The handles of the points near the pointer show (tapped: until tapped again); a sharp point's (length 0) as short stubs to pull out. Drag a tip: on a smooth point the other handle turns with it, on a corner or pinch it stays where it was; LWin+drag or LAlt+drag: alone (broken); Ctrl: held to the X or Y axis. On a tip or a tick the pointer hides and it grows. LWin with a keyboard key goes to Windows (Win+D, Win+Shift+S)"),
    ("LWin+Lmouse (click)", "Wherever it is: the selected points' hand-set handles aligned again"),
    ("LWin+Rmouse (click)", "Wherever it is: the selected points' curvature 0 (sharp), their hand-set handles aligned"),
    ("Ticks", "A rounded corner's would-be points. Click: select; drag or Wheel: that side's roundness (both if even); Shift+drag: that side alone (free); Ctrl+drag: both sides alike (even); Shift / Ctrl before or after the press. X: that side's roundness off; LWin+click: the corner becomes two points"),
    ("Rmouse on a tick, a tip or a point", "Its menu: even / free, roundness off, the corner as two points; align, automatic, a handle's length 0, sharp, smooth; on a point (the selected ones, when it is one of them) its handles and roundness too"),
    ("vkc0+1 / 2 / 3", "Give every selected point the active point's curvature / roundness / thickness"),
    ("4", "The colour panel for the objects with a selected point: the line's colour, and the inside's when one is a closed shape; an eyedropper picks a colour off the screen; S, V, A locked until the padlock is opened"),
    ("Colour panel", "Drag a slider, or click its value and type one (Enter). The eyedropper: a click takes the framed pixel's colour, the arrow keys move the pointer one pixel, Esc or Rmouse go back to the panel"),
    ("vkc0+4", "Give every object with a selected point the colour of the active point's object"),
    ("vkc0", "The align menu"),
    ("Tab+1 / Tab+2", "Move the objects with a selected point one layer up / down"),
    ("Space (drag)", "Move the object whose curve is nearest the pointer, whatever is selected"),
    ("Space+Z", "The active point's line becomes an arrow (its head at the end nearest the active point), or its arrow a line"),
    ("F or Ctrl+F", "An end selected on each of two lines: join them. Otherwise: close the active point's object; its curve stays, only the closing segment is new"),
    ("N or F2", "Rename the active point's object"),
    ("Tab+N", "Names on / off: while on, objects with a selected point show their names (kept on the screen when the object goes off it)"),
    ("Space+C", "A comment for the active point's object (Enter adds it; Shift+Enter: a new line). Shown below its lowest point, stacked, three at most then \"...\"; Rmouse on the object: delete them"),
    ("Tab+C", "Comments on / off"),
    ("Space+M", "The mirror menu: Duplicate on / off (on: a copy of the selected points is mirrored; the menu stays), Mirror X (left-right) or Y (upside down) on their centre, on the active point, or on the pointer (press 5 or 6 with the pointer there)"),
    ("Space+N or Insert", "A menu: rename the drawdoo (D) or the space (I)"),
    ("T", "The objects with a selected point become children of the active point's object (centre to centre): they move, turn and scale with it"),
    ("Alt+T", "The objects with a selected point lose their parent and their children"),
    ("Tab+T", "The dotted lines from children to their parents show / hide (grey-green: the parent has the active point)"),
    ("F4", "Settings of new objects: 1 the active object's as its kind's defaults, 2 as every kind's, 3 its kind copies the previous one of its kind (on/off), 4 every kind copies the previous object of any kind (on/off), the colour's variation, R reset"),
    ("F5", "The looks: D default (smooth strokes), G glitch pixels, S scribbles (a pencil sketch)"),
    ("F6", "What screen recordings, the magnifier and snips show: 1 Mindoo recorded, 2 Drawdoo recorded; Q W E its objects, widgets, magnifier recorded; A S D the magnifier shows objects, widgets, Mindoo; Z X C V snips hold objects, widgets, magnifier, Mindoo. Switches take effect at once, even while recording. The tips bar's colour: R T Y RGB, HEX, HSL beside HSV; F G H J vkc0+C copies HSV, RGB, HEX, HSL"),
    ("#", "Selecting"),
    ("Ctrl+Lmouse", "On a point: add it to the selection, or take it out"),
    ("Shift+Lmouse", "On a point: add the points from the active one to it (the shorter way round); the others stay selected"),
    ("Ctrl+A", "Select every point of every object"),
    ("Alt+A", "On a point: select that point only. Elsewhere: select nothing"),
    ("Alt+Lmouse", "Same as above."),
    ("Alt+Q", "Only the active object's selected points remain selected"),
    ("Tab+A", "Select every point of the object nearest the pointer, and nothing else"),
    ("Tab+Lmouse", "Same as above."),
    ("Tab+Mmouse", "Select every point of each object that has a selected point"),
    ("Tab+Wheel", "Up: also select the neighbours of the selected points; down: drop the selected points at the selection's edges"),
    ("Tab+Y", "In the objects with a selected point: the selected points unselected and the others selected"),
    ("vkc0+H", "Hide the selected points: their curves stay, but nothing selects them, extends from them or puts a point between two of them (an object with every point hidden can be drawn over as if it were not there). With no point selected: all hidden points back"),
    ("#", "Deleting"),
    ("X or Delete (drag)", "Delete the selected points, or, on an unselected point, only that point; dragging deletes every point crossed (an object may split)"),
    ("Mmouse (drag)", "Same as above."),
    ("Alt+X or Alt+Delete (drag)", "Dissolve those points instead: their neighbours stay joined, the curve kept as close to what it was as it can be. On a rounded corner: it becomes its two ticks as points"),
    ("Alt+Mmouse (drag)", "Same as above."),
    ("Space+X or Space+Delete (drag)", "Delete the segment nearest the pointer, and every segment the drag crosses"),
    ("Space+Mmouse (drag)", "Same as above."),
    ("Shift+X (hold) + Wheel", "Down: dissolve the active object's least useful point (one a notch); up: bring the last one back (never more than it had). Pressed and let go alone: nothing"),
    ("#", "Other"),
    ("C", "Batch mode: a circle round the pointer (Wheel: its size); hold A to select, Q to deselect, X to delete points, Alt to dissolve points, S to delete segments under it; C or Esc: leave"),
    ("Ctrl+Z / Ctrl+Shift+Z", "Undo / redo (Ctrl+Y: redo too)"),
    ("Ctrl+C / Ctrl+V", "Copy the selected points / paste: picture files or an image on the clipboard as pictures, a space folder merged into this space, else the copied points centred on the pointer"),
    ("Ctrl+Shift+V", "The copied points pasted where they were copied, on top"),
    ("vkc0+C", "Copy the colour under the pointer as text (\"210, 45, 80\": its HSV, unless F6 chose RGB, HEX or HSL), whatever is under way"),
    ("F1", "The magnifier on / off: a circle round the pointer, what is under it enlarged (only a view: clicks and drawing happen at the pointer)"),
    ("F2 (hold) + Wheel", "The magnifier's size (while it is on; F2 alone renames again once it is off)"),
    ("F3 (hold) + Wheel", "The magnifier's zoom (while it is on; F3 alone opens its menu again once it is off)"),
    ("F1+Q / A / Z / S / D", "What an Lmouse drag on the empty screen draws: a free-hand line / a line / an arrow / a square / a rectangle"),
    ("F3", "A menu: open a space, save it as a new one, import a space, drawdoos or pictures (Windows dialogs); R: the recent spaces (the latest 100: Wheel scrolls; a click, or Up / Down and Enter, opens one); T: the tips bar on / off"),
    ("Menus", "A click or an item's letter (or digit) chooses; a click outside or Esc closes"),
    ("Text fields", "Enter: done; Esc: cancel (a comment: Shift+Enter, a new line)"),
    ("CapsLock", "This sheet (Wheel over it: scrolls; the tips bar keeps the bottom of the screen)"),
    ("Notes at the top", "Show for 6 seconds at least (a key pressed after that hides them; moving the mouse does not), 12 at most"),
    ("CapsLock+F / H / G", "On or off / hide (hold to peek) / a new space with a new drawdoo"),
    ("LWin+Rmouse (Drawdoo off, or on a sticky object)", "The snip: its first corner where the pointer is; the rectangle follows the pointer (Space moves it); a Lmouse click sets the opposite corner and the screen under it becomes a sticky picture in a snip space of its own (snips\\snip-#####). Esc or Rmouse: none. A sticky object pressed (Drawdoo off): dragged; a point of it: that point (a snip's corner scales it, aspect ratio locked); Rmouse: its menu (Sticky: Off makes it an ordinary object). Elsewhere Drawdoo stays off; Esc over one hides them (CapsLock+H shows them)"),
    ("Esc", "Cancel what is under way; else close the open menu; else leave batch mode; else leave Drawdoo"),
];

/// An object's curve, cached until it changes.
pub use draw_core::shape::Geo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointState {
    Unselected,
    Selected,
    Active,
}

/// The small dot that shows where a press would insert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hint {
    /// In an extremity's insert zone: a pale blue dot on that point.
    Extremity(V),
    /// In a curve's insert zone: a pale green dot on the curve.
    Curve(V),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PopupView {
    pub x: f64,
    pub top: f64,
    pub h: f64,
    /// Where each point's value is (0 bottom, 1 top), when they differ.
    pub marks: Vec<f64>,
    pub pointer: f64,
    pub title: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    pub key: char,
    /// Short: its name and its state ("Clip (on)", "Aspect ratio: locked"), a short key hint at most.
    pub label: String,
    pub enabled: bool,
    pub rect: [f64; 4],
    /// What it does, shown while the pointer is over it (empty: nothing to add).
    pub tip: String,
    /// Its depth in the menu's sections (0: the top; F6's menu nests two deep), shown as an indent.
    pub level: u8,
    /// A section's title: no key, never chosen; the items under it are a level deeper.
    pub header: bool,
}

/// A menu's indent per section level (px at 100 %), and its width in characters when sizing the menu.
pub const MENU_INDENT: f64 = 14.0;
const MENU_INDENT_CHARS: usize = 2;
/// A section title's row height (px at 100 %); items are 28.
pub const MENU_HEADER_H: f64 = 22.0;

/// A menu item before it is laid out: its key, label, whether it can be chosen, its tooltip, its level, and
/// whether it is a section's title.
struct Item {
    key: char,
    label: String,
    enabled: bool,
    tip: String,
    level: u8,
    header: bool,
}

/// F6's keys for what vkC0+C copies.
const COPY_KEYS: [(char, ColorFormat); 4] = [('f', ColorFormat::Hsv), ('g', ColorFormat::Rgb), ('h', ColorFormat::Hex), ('j', ColorFormat::Hsl)];

fn item(key: char, label: impl Into<String>, enabled: bool, tip: impl Into<String>) -> Item {
    Item { key, label: label.into(), enabled, tip: tip.into(), level: 0, header: false }
}

/// An item in a section (`level` deep).
fn sub_item(level: u8, key: char, label: impl Into<String>, enabled: bool, tip: impl Into<String>) -> Item {
    Item { level, ..item(key, label, enabled, tip) }
}

/// A section's title: the items after it, a level deeper, belong to it.
fn section(level: u8, label: impl Into<String>, enabled: bool, tip: impl Into<String>) -> Item {
    Item { level, header: true, ..item('\0', label, enabled, tip) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub title: String,
    pub rect: [f64; 4],
    pub items: Vec<MenuItem>,
}

/// One column of the colour panel: the line's colour, or (closed shapes only) the colour inside, or a
/// picture's hue, saturation, value (as Blender's Hue/Saturation/Value node) and opacity.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorColumn {
    pub title: String,
    /// The colour inside (fill) rather than the line's.
    pub fill: bool,
    /// A picture's: hue 0 to 1 (0.5 unchanged), saturation and value 0 to 2 (1 unchanged), opacity 0 to 100.
    pub picture: bool,
    /// Each slider's largest value.
    pub maxs: [f64; 4],
    pub hsva: [f64; 4],
    pub swatch: [f64; 4],
    /// The eyedropper's button: pick a colour off the screen.
    pub sample: [f64; 4],
    pub tracks: [[f64; 4]; 4],
    pub fields: [[f64; 4]; 4],
    pub default: [f64; 4],
}

impl ColorColumn {
    /// Whether slider i (H, S, V, A) can be moved: the hue always; saturation and value while the
    /// padlock is open; alpha too for the line, always for the inside (it starts see-through).
    pub fn enabled(&self, i: usize, locked: bool) -> bool {
        self.picture || i == 0 || !locked || (self.fill && i == 3)
    }
}

/// The colour panel (3): a column for the line (H, S, V, A sliders and fields, an eyedropper,
/// DEFAULT) and, when a selected object is a closed shape, one for its inside; the padlock.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorPanel {
    pub rect: [f64; 4],
    pub lock: [f64; 4],
    pub locked: bool,
    pub cols: Vec<ColorColumn>,
    /// The text field being typed into: column, slider, its text, all of it selected.
    pub editing: Option<(usize, usize, Written)>,
    /// The eyedropper picks for this column (the panel is hidden meanwhile).
    pub sampling: Option<usize>,
    pub scale: f64,
}

/// What the eyedropper sees: `n` x `n` screen pixels (red, green, blue, rows top first) centred on
/// `at` (the host captures them as the pointer moves).
#[derive(Clone, Debug, PartialEq)]
pub struct Loupe {
    pub n: usize,
    pub at: (i32, i32),
    pub rgb: Vec<[u8; 3]>,
}

impl Loupe {
    pub fn centre(&self) -> Option<[u8; 3]> {
        self.rgb.get((self.n / 2) * self.n + self.n / 2).copied()
    }
}

/// F4: the defaults of new objects: two buttons, the "vary" slider, reset, a swatch per kind.
#[derive(Clone, Debug, PartialEq)]
pub struct DefaultsPanel {
    pub rect: [f64; 4],
    /// Q: the active object as its kind's default; W: as every kind's; R: reset (twice).
    pub items: Vec<MenuItem>,
    pub track: [f64; 4],
    pub vary: f64,
    /// Each kind's last colour (what a new one gets before the slider varies it) and its swatch.
    pub swatches: Vec<(Group, [f64; 4], [f64; 4])>,
    /// A note shown while the pointer is over an item (by the items' order).
    pub tips: Vec<Option<String>>,
    /// Reset was clicked once: the next click resets.
    pub armed: bool,
    pub scale: f64,
}

/// A file in the recent files menu (F1).
#[derive(Clone, Debug, PartialEq)]
pub struct RecentFile {
    pub name: String,
    pub path: String,
    /// How long ago it was changed ("5 min ago").
    pub when: String,
    pub objects: usize,
    pub current: bool,
}

/// F1: the most recent ideks, newest first, in a list the wheel scrolls.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentMenu {
    pub title: String,
    pub rect: [f64; 4],
    /// The list's own box (rows scroll inside it).
    pub list: [f64; 4],
    pub row_h: f64,
    pub files: Vec<RecentFile>,
    pub scroll: f64,
    pub max_scroll: f64,
    /// The row the arrow keys are on.
    pub at: usize,
    pub scale: f64,
}

impl RecentMenu {
    /// The row under the point, if any.
    pub fn row_at(&self, p: V) -> Option<usize> {
        if !in_rect(self.list, p) {
            return None;
        }
        let i = ((p.y - self.list[1] + self.scroll) / self.row_h).floor();
        (i >= 0.0 && (i as usize) < self.files.len()).then_some(i as usize)
    }
}

pub const HSVA_MAX: [f64; 4] = [360.0, 100.0, 100.0, 100.0];

#[derive(Clone, Debug, PartialEq)]
pub enum RenameTarget {
    Object(Id),
    /// The drawdoo (its file).
    File,
    /// The idek (its folder).
    Idek,
    /// A new comment for this object (Space+C).
    Comment(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextField {
    pub rect: [f64; 4],
    pub title: String,
    pub line: Written,
    pub target: RenameTarget,
}

/// How wide a text is in a text field, in pixels at scale 1.
pub type Wide = std::sync::Arc<dyn Fn(&str) -> f64 + Send + Sync>;

/// Which of the small menus it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    /// RButton's.
    Context,
    /// F3's: open, save as, import.
    File,
    /// Space+N / Insert: rename the drawdoo or the idek.
    Rename,
    /// RButton on a picture: its padlocks and switches.
    Picture,
    /// RButton on a handle's tip.
    Handle,
    /// RButton on a tick (a rounded corner's would-be point).
    Tick,
    /// Space+M: mirror the selected points.
    Mirror,
    /// F5: the artistic look (smooth strokes, glitch pixels, scribbles).
    Art,
    /// F6: what recordings, the magnifier and snips show (`capture`), how the tips bar writes colours (`readout`).
    Capture,
}

/// RButton's menu (a quick click): what can be done with the object under the pointer, or, on the empty
/// screen, the general things; F3's and Space+N's menus are the same kind of thing.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMenu {
    pub kind: MenuKind,
    pub menu: Menu,
    /// The object it is about (None: the empty screen).
    pub target: Option<Id>,
    /// The point it was asked on (a handle's or a tick's: and its side).
    pub pt: Option<(Id, usize)>,
    /// Where it was asked for.
    pub at: V,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ui {
    None,
    Align(Menu),
    Context(ContextMenu),
    Color(ColorPanel),
    Text(TextField),
    Defaults(DefaultsPanel),
    Recent(RecentMenu),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Main {
    Key(u16),
    Btn(Btn),
}

/// The leading keys held when the main key went down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Combo {
    ctrl: bool,
    alt: bool,
    shift: bool,
    space: bool,
    tab: bool,
    vkc0: bool,
}

/// The plan's keys, with the mouse buttons that do the same (LButton = A,
/// RButton = Q, MButton = X).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum L {
    A,
    Q,
    X,
    Z,
    D,
    S,
    C,
    F,
    G,
    M,
    N,
    R,
    E,
    T,
    P,
    K1,
    K2,
    K3,
    K4,
    V,
    Y,
    Ins,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BarKind {
    Curvature,
    Roundness,
    Thickness,
    Rotate,
    Scale,
}

#[derive(Clone, Debug)]
struct Bar {
    kind: BarKind,
    x: f64,
    top: f64,
    h: f64,
    /// Where the values started (0 bottom, 1 top): their mean.
    f0: f64,
    /// Where the pointer would be if nothing held it (it is held on the bar): may
    /// go past 0 or 1 while several values differ, until the last reaches the end.
    f: f64,
    /// How far `f` may go.
    lo: f64,
    hi: f64,
    pts: Vec<(Id, V, f64)>,
    pivot: V,
    various: bool,
    /// 2 pressed: shown only once held (`HOLD_MS`) or moved; let go before that, a tap (even / free).
    pending: Option<i64>,
    /// R or E with one point selected: its object as it was (its handles turn or scale, or, rounded, its
    /// roundness scales).
    single: Option<(Id, usize, Vec<GPt>)>,
    /// 2 with ticks selected (and no points): their sides (the bar's values are those sides' roundness).
    ticks: Vec<(Id, usize)>,
    /// When it began: its key let go sooner than `HOLD_MS` makes it sticky.
    t0: i64,
    /// Its key tapped: it stays, following the pointer, until a click confirms it (Esc cancels).
    sticky: bool,
    /// E tapped, then E again: the scaling held to X (0; the pointer moves left / right); again: to Y (1);
    /// again: both.
    axis: Option<usize>,
    /// Ctrl held with E: the scaling held to the axis the pointer has moved along most since Ctrl went down
    /// (the value then, and how far the pointer went).
    ctrl: Option<(f64, V)>,
}

impl Bar {
    /// The axis E's scaling is held to now (0 X, 1 Y; None: both).
    fn scale_axis(&self) -> Option<usize> {
        match self.ctrl {
            Some((_, a)) if a.x != 0.0 || a.y != 0.0 => Some(if a.x.abs() >= a.y.abs() { 0 } else { 1 }),
            _ => self.axis,
        }
    }
}

/// `d` scaled by `k` along `axis` (0 X, 1 Y; None: both).
fn axis_scaled(d: V, k: f64, axis: Option<usize>) -> V {
    match axis {
        Some(0) => v(d.x * k, d.y),
        Some(1) => v(d.x, d.y * k),
        _ => d * k,
    }
}

/// How long a key must be held before its bar shows (a quicker tap does the key's tap job).
const HOLD_MS: i64 = 250;

/// Toasts show at least this long (a key pressed then hides them), at most this long.
const TOAST_MIN_MS: i64 = 6000;
/// The Sticky item's tooltip (objects' and pictures' menus).
const STICKY_TIP: &str = "On: shown and usable while Drawdoo is off, Drawdoo being on only where it is (drag it, scale it, its menu; its keys after a click on it), as snips are. Off: usable only while Drawdoo is on.";

/// How near an open sticky object's stroke a press takes it (full-HD pixels).
const STICKY_REACH: f64 = 10.0;

/// A snip's corners: always sharp.
const SNIP_ROUND: f64 = 0.0;
const TOAST_MAX_MS: i64 = 12000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum BatchAct {
    Select,
    Deselect,
    DeletePoints,
    DeleteSegments,
    Dissolve,
}

/// What X, MButton and Delete do: delete points, delete segments (Space),
/// dissolve points (Alt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DelMode {
    Points,
    Segments,
    Dissolve,
}

#[derive(Clone, Debug)]
enum Gesture {
    None,
    /// A press on a point: a click, or the start of a drag.
    Press { main: Main, pt: Id, was_selected: bool, start: V },
    /// `from_pt`: the drag started on this point (the pointer stays on its
    /// centre); `whole`: Space dragging an object. An open object's end being
    /// dragged: the wheel bends its segment (`notches`, the middle point `mid`).
    Move { main: Main, start: V, pts: Vec<(Id, V)>, t0: i64, path: Vec<[f64; 3]>, from_pt: Option<Id>, whole: Option<Id>, notches: f64, mid: Option<Id> },
    Extend { main: Main, obj: Id, at_start: bool, anchor: V, new_pt: Id, mid: Option<Id>, notches: f64 },
    /// `far`: once the new point is automatic (dragged on, or inserted smooth or sharp), the far handles its
    /// neighbours keep (`geom::keep_beside`), so nothing beyond them changes while it moves.
    Insert { main: Main, obj: Id, pt: Id, origin: V, start: V, far: Option<(Option<V>, Option<V>)> },
    New { main: Main, obj: Id, start: V, end: Option<Id>, mid: Option<Id>, notches: f64 },
    /// `even`: the corners it gets (4 while drawing switches them).
    Arrow { main: Main, start: V, obj: Option<Id>, notches: f64, even: bool },
    /// `round`: the corners' roundness (the bar's fraction: the wheel's own job); `curv`: their curvature (1's
    /// wheel job); `k`, `angle`: the wheel's size and turn jobs (E, R), on top of what the pointer gives;
    /// `even`: even roundness (2 switches it).
    /// `sides`: how many points (V and the wheel: 3 a triangle, 4, 5 a pentagon...).
    /// `grab`: made with G: picture settings, and the screen under it becomes its picture when it ends.
    Rect { main: Main, square: bool, from_centre: bool, start: V, round: [f64; 2], curv: f64, obj: Option<Id>, k: f64, angle: f64, even: bool, sides: usize, grab: bool },
    Free { main: Main, line: Box<Freehand>, t0: i64, path: Vec<[f64; 3]> },
    Delete { main: Main, mode: DelMode, pts: HashSet<Id>, edges: HashSet<(Id, usize)>, last: V },
    Popup { main: Main, bar: Bar },
    Batch { main: Main, act: BatchAct, pts: HashSet<Id>, edges: HashSet<(Id, usize)> },
    /// A colour panel slider: column `col` (0 the line, 1 the inside), slider `which` (H, S, V, A).
    Slider { main: Main, col: usize, which: usize },
    /// F4's "vary" slider.
    VarySlider { main: Main },
    /// RButton down: let go soon and near where it went down, the context menu.
    RClick { main: Main, start: V, t0: i64 },
    /// Shift+X held: the wheel down dissolves the least useful point of `obj`, up brings the last one
    /// back (`undo`: the object before each, and whether its point was selected); `acc`: wheel notches
    /// not used yet.
    Simplify { main: Main, obj: Id, undo: Vec<(Object, Option<Id>)>, acc: f64 },
    /// A handle's tip dragged (`alone`: LWin held, the other handle stays: they break).
    Handle { main: Main, obj: Id, pt: Id, side: usize, alone: bool, start: V, moved: bool },
    /// A tick dragged along its side: that side's roundness (both sides if even).
    Tick { main: Main, obj: Id, pt: Id, side: usize, start: V, moved: bool },
}

impl Gesture {
    fn main(&self) -> Option<Main> {
        Some(match self {
            Gesture::None => return None,
            Gesture::Press { main, .. }
            | Gesture::Move { main, .. }
            | Gesture::Extend { main, .. }
            | Gesture::Insert { main, .. }
            | Gesture::New { main, .. }
            | Gesture::Arrow { main, .. }
            | Gesture::Rect { main, .. }
            | Gesture::Free { main, .. }
            | Gesture::Delete { main, .. }
            | Gesture::Popup { main, .. }
            | Gesture::Batch { main, .. }
            | Gesture::Slider { main, .. }
            | Gesture::VarySlider { main }
            | Gesture::RClick { main, .. }
            | Gesture::Simplify { main, .. }
            | Gesture::Handle { main, .. }
            | Gesture::Tick { main, .. } => *main,
        })
    }
}

/// What the pointer is over, by the plan's zones. Between zones: selection >
/// extremity insert > curve insert > outer; between objects the nearest wins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Point { obj: Id, pt: Id },
    Extend { obj: Id, at_start: bool, at: V },
    Curve { obj: Id, edge: usize, at: V },
    Outer,
}

/// The points of a drawing that are hidden (vkC0+H).
fn hidden_in(doc: &Doc) -> HashSet<Id> {
    doc.objects.iter().flat_map(|o| &o.points).filter(|p| p.hidden).map(|p| p.id).collect()
}

/// Has the points of an object say whether they are hidden. Whether that changed something.
fn mark_hidden(o: &mut Object, hidden: &HashSet<Id>) -> bool {
    let mut changed = false;
    for p in &mut o.points {
        let is = !hidden.is_empty() && hidden.contains(&p.id);
        changed |= p.hidden != is;
        p.hidden = is;
    }
    changed
}

fn is_ctrl(k: u16) -> bool {
    matches!(k, vk::CTRL | vk::LCTRL | vk::RCTRL)
}
fn is_alt(k: u16) -> bool {
    matches!(k, vk::ALT | vk::LALT | vk::RALT)
}
fn is_shift(k: u16) -> bool {
    matches!(k, vk::SHIFT | vk::LSHIFT | vk::RSHIFT)
}
fn is_leading(k: u16) -> bool {
    is_ctrl(k) || is_alt(k) || is_shift(k) || matches!(k, vk::SPACE | vk::TAB | vk::OEM3 | vk::LWIN | vk::RWIN | vk::CAPSLOCK)
}

fn logical(m: Main) -> (L, bool) {
    match m {
        Main::Btn(Btn::L) => (L::A, true),
        // RButton: the context menu (Q alone draws free-hand lines).
        Main::Btn(Btn::R) => (L::Other, true),
        Main::Btn(Btn::M) => (L::X, true),
        Main::Btn(_) => (L::Other, true),
        Main::Key(k) => (
            match k {
                vk::A => L::A,
                vk::Q => L::Q,
                vk::X | vk::DELETE => L::X,
                vk::Z => L::Z,
                vk::D => L::D,
                vk::S => L::S,
                vk::C => L::C,
                vk::F => L::F,
                vk::G => L::G,
                vk::M => L::M,
                vk::N => L::N,
                vk::R => L::R,
                vk::E => L::E,
                vk::T => L::T,
                vk::P => L::P,
                vk::K1 => L::K1,
                vk::K2 => L::K2,
                vk::K3 => L::K3,
                vk::K4 => L::K4,
                vk::V => L::V,
                vk::Y => L::Y,
                vk::INSERT => L::Ins,
                vk::F1 => L::F1,
                vk::F2 => L::F2,
                vk::F3 => L::F3,
                vk::F4 => L::F4,
                vk::F5 => L::F5,
                vk::F6 => L::F6,
                _ => L::Other,
            },
            false,
        ),
    }
}

fn in_rect(r: [f64; 4], p: V) -> bool {
    p.x >= r[0] && p.x < r[0] + r[2] && p.y >= r[1] && p.y < r[1] + r[3]
}

/// The middle point of the plan's "Bezier handle emulation": half way, moved
/// to the left of the drawing direction (up for a line drawn to the right)
/// by `step` of the segment's length per wheel notch.
fn handle_mid(a: V, b: V, notches: f64, step: f64) -> V {
    let d = b - a;
    (a + b) * 0.5 + d.norm().left() * (notches * step * d.len())
}

pub struct Editor {
    pub doc: Doc,
    pub history: History,
    pub cfg: Config,
    /// Pixels per full-HD pixel on the screen under the pointer (1.5 at 150 %).
    pub scale: f64,
    /// Unix ms, set by the host before each input.
    pub now: i64,
    pub cursor: V,
    /// The screen under the pointer (left, top, right, bottom), for the popups.
    pub screen: [f64; 4],
    /// The whole desktop.
    pub desktop: [f64; 4],
    sel: Vec<Id>,
    sel_set: HashSet<Id>,
    active: Option<Id>,
    held: HashSet<u16>,
    vkc0_alone: bool,
    /// How wide texts are, as the host writes them in text fields. Without it, clicks don't set the caret.
    pub wide: Option<Wide>,
    /// The button went down in a text field: when, the how manieth time there, where, and whether a drag selects now.
    text_press: Option<(i64, u32, V, bool)>,
    gesture: Gesture,
    combo: Combo,
    snap: Option<Vec<Object>>,
    pub ui: Ui,
    /// Batch mode (C): the circle's radius.
    pub batch: Option<f64>,
    geo: HashMap<Id, Geo>,
    revs: HashMap<Id, u64>,
    rev: u64,
    /// Goes up whenever what is drawn outside the gesture's own objects changes.
    pub base_version: u64,
    dynamic: Vec<Id>,
    pub effects: Vec<Effect>,
    /// The note shown at the top of the screen, and until when (at most).
    pub toast: Option<(String, i64)>,
    /// When it showed.
    toast_from: i64,
    /// The screens (left, top, right, bottom; the host keeps them up to date).
    pub screens: Vec<[f64; 4]>,
    /// Tab+C: comments show below their objects.
    pub comments: bool,
    /// Space+M's menu: Duplicate on (the selected points' copy is mirrored, not they).
    mirror_dup: bool,
    /// The tips bar (F3's menu): hints of the keys that matter now along the bottom of the screen.
    pub tips: bool,
    /// The edit under way puts pictures exactly where it says (Fit to screen): `fix_pictures` leaves them be.
    exact_edit: bool,
    /// The screen under the pointer: its work area and the whole monitor (the host sets them, `set_screen`).
    work: [f64; 4],
    monitor: [f64; 4],
    /// Where the host put the tips bar's "More on cheat sheet" (a click opens the cheat sheet).
    pub tips_more: Option<[f64; 4]>,
    /// The tips' context last seen (when it changes the bar is drawn again).
    tips_seen: u64,
    pub hint: Option<Hint>,
    clipboard: Vec<Object>,
    /// Where the pointer was when Ctrl went down during a gesture (S and D: the scaling held to an axis from there).
    ctrl_at: Option<V>,
    /// A gesture's moves may not take whole objects more than half off the screen: the range its
    /// translation may take (left, right, up, down), from the objects that were on it when it began.
    move_range: Option<[f64; 4]>,
    /// Something changed on screen.
    pub dirty: bool,
    /// The point whose selection zone the pointer is in (no gesture under way).
    hover_pt: Option<Id>,
    /// Space went down here, with nothing else pressed since: a drag moves the nearest object.
    space_at: Option<V>,
    /// The host swallows the pointer's moves (`Effect::Relative`).
    relative_on: bool,
    /// Where the pointer was last put (`Effect::Warp`) while relative.
    warped: Option<(i32, i32)>,
    /// The last absolute position given (a replay's moves count as deltas from it while relative).
    input_pos: V,
    /// The cheat sheet (CapsLock) is shown; how far it is scrolled (pixels) and can be.
    pub cheat: bool,
    pub cheat_scroll: f64,
    pub cheat_max_scroll: f64,
    /// Where the host drew it (the wheel scrolls it there).
    pub cheat_rect: Option<[f64; 4]>,
    /// The snip (LWin+RButton, `begin_snip`): a rectangle from the pointer, following it, that a click makes a
    /// sticky picture of the screen under it; `snip_obj`, that rectangle until the host's capture comes back
    /// (`grabbed`).
    snip: bool,
    snip_obj: Option<Id>,
    /// The gesture began on a pinned picture: its points are let go when it ends (a pin shows no handles).
    pin_grip: bool,
    /// On the right of the screen (the side with less drawing).
    pub cheat_right: bool,
    /// Space+N: the names of the objects with a selected point are shown above them (in the drawing).
    pub names: bool,
    /// F5 / F6: the drawing shown as glitchy pixels (`glitch`) or pencil strokes (`scribble`).
    pub art: Art,
    /// It draws over the screen, which can become a picture (free mode).
    pub over_screen: bool,
    /// F4: what new objects of each kind get, and how far their colour varies.
    pub defaults: Defaults,
    /// What the eyedropper sees (the host fills it while `sampling()`).
    pub loupe: Option<Loupe>,
    /// F1's magnifier.
    pub mag: Magnifier,
    /// F6: what screen recordings, the magnifier and snips show of Drawdoo and of Mindoo.
    pub capture: crate::capture::Capture,
    /// Mindoo, as the host last heard: None not running, else whether its widgets are in recordings.
    pub mindoo: Option<bool>,
    /// F6: how the tips bar writes the colour under the pointer, and what vkC0+C copies.
    pub readout: crate::readout::Readout,
    /// The colour under the pointer (red, green, blue), as the host last looked (while the tips bar shows).
    pub pixel: Option<[u8; 3]>,
    /// The active object's `geom::edge_lengths`, for its `rev`.
    lengths: Option<(Id, u64, Vec<f64>)>,
    /// 4 switched the corners during the gesture (for its note).
    even_used: bool,
    /// The colour panel's padlock (S, V and A locked), kept between panels.
    pub color_locked: bool,
    /// 1, 2, 3, E or R switched on during a gesture: what the wheel does instead.
    wheel_mode: Option<WheelMode>,
    /// The key that switched it, and whether the wheel turned while it was held (then letting it go
    /// switches back: held, not tapped).
    mode_key: Option<(u16, bool)>,
    /// The wheel's modes used during the gesture (for its note).
    wheel_used: Vec<WheelMode>,
    /// Goes up whenever the drawing layer must be drawn again (objects, the gesture's own objects,
    /// names shown, artistic mode); `base_version` covers the editing layer (points, selection).
    pub draw_version: u64,
    /// The object whose curve's insert zone the pointer is in (the green dot): its points all show.
    hover_curve: Option<Id>,
    /// Space pressed while drawing a new object: the object follows the pointer (from here) until Space goes up.
    space_move: Option<V>,
    /// Tab+T: the dotted lines between children and their parents show (the editing layer only).
    pub parent_lines: bool,
    /// Tab+H: points and handles show while an object is being drawn too (off: `points_hidden`).
    pub draw_points: bool,
    /// The open idek's name (the host keeps it up to date), for renaming it.
    pub idek_name: String,
    /// Objects the gesture under way moved because their parent moved (not edited themselves).
    followers: HashSet<Id>,
    /// Per object the gesture under way scales: what its corners' roundness goes by (`scale_rounds`).
    rounds: HashMap<Id, Rounds>,
    /// vkC0+H: the points hidden (no marks, handles or ticks; nothing selects them); their curves show. The
    /// points say it themselves (`Point::hidden`); here, so that they are found by their numbers.
    hidden: HashSet<Id>,
    /// LWin tapped: the handles of the points near the pointer show (LWin held: while it is held).
    pub show_handles: bool,
    /// LWin is down: since when, and whether a click or the wheel used it (then it is no tap).
    lwin: Option<(i64, bool)>,
    /// The selected ticks (point, side) and handle (point, side).
    sel_ticks: Vec<(Id, usize)>,
    sel_handle: Option<(Id, usize)>,
    /// The handle tip or tick the pointer is on (nothing under way): no pointer, no dots, it grows.
    hover_grip: Option<Grip>,
    /// The point (and side) the next context menu is about (`open_context_menu` sets it).
    menu_pt: Option<(Id, usize)>,
    /// LAlt held and 1, 2, 3, 4, E or R pressed: which, when and where (a quick tap puts the setting back).
    alt_tap: Option<(u16, i64, V)>,
    /// F1 or F2 down (their own job comes when let go alone): which, and whether a key went with it.
    fkey: Option<(u16, bool)>,
    /// What a panel is changing (`panel`).
    changing: Option<panel::Changing>,
    /// The scale that what is drawn goes by (the head of an arrow), if it isn't the screen's: on a board that zooms.
    pub look: Option<f64>,
}

/// A handle's tip or a tick under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    Handle { obj: Id, pt: Id, side: usize },
    Tick { obj: Id, pt: Id, side: usize },
}

/// What the editing layer draws of handles and ticks (`Editor::grips`).
#[derive(Clone, Debug, Default)]
pub struct Grips {
    /// From the point to the tip; automatic (pale purple) or set by hand (pale orange); selected; under the
    /// pointer (bigger, brighter).
    pub handles: Vec<(V, V, bool, bool, bool)>,
    /// Where, the curve's direction there, even (pale purple) or free (pale orange), selected, under the pointer.
    pub ticks: Vec<(V, V, bool, bool, bool)>,
    /// The objects whose handles or ticks show (their point marks are drawn over them).
    pub objs: Vec<Id>,
}

/// A handle's tip or a tick that shows: what, from (the point), where, the curve's direction there,
/// automatic / even, selected.
#[derive(Clone, Copy, Debug)]
struct GripItem {
    grip: Grip,
    from: V,
    at: V,
    dir: V,
    mark: bool,
    selected: bool,
}

/// How long a handle of length 0 (a sharp corner) is drawn, to be pulled out (full-HD pixels).
const STUB_PX: f64 = 18.0;

impl Editor {
    pub fn new(doc: Doc, ops: Vec<Op>, cfg: Config) -> Editor {
        let defaults = Defaults::factory(cfg.thickness, cfg.arrow_thickness, cfg.free_thickness, cfg.free_end_thickness, cfg.rect_curvature);
        let hidden = hidden_in(&doc);
        Editor {
            doc,
            history: History::from_ops(ops),
            cfg,
            scale: 1.0,
            now: 0,
            cursor: v(0.0, 0.0),
            screen: [0.0, 0.0, 1920.0, 1080.0],
            desktop: [0.0, 0.0, 1920.0, 1080.0],
            sel: Vec::new(),
            sel_set: HashSet::new(),
            active: None,
            held: HashSet::new(),
            vkc0_alone: false,
            wide: None,
            text_press: None,
            gesture: Gesture::None,
            combo: Combo::default(),
            snap: None,
            ui: Ui::None,
            batch: None,
            geo: HashMap::new(),
            revs: HashMap::new(),
            rev: 0,
            base_version: 1,
            dynamic: Vec::new(),
            effects: Vec::new(),
            toast: None,
            toast_from: 0,
            screens: Vec::new(),
            comments: true,
            mirror_dup: false,
            tips: false,
            exact_edit: false,
            work: [0.0, 0.0, 1920.0, 1080.0],
            monitor: [0.0, 0.0, 1920.0, 1080.0],
            tips_more: None,
            tips_seen: 0,
            hint: None,
            clipboard: Vec::new(),
            ctrl_at: None,
            move_range: None,
            dirty: true,
            hover_pt: None,
            space_at: None,
            relative_on: false,
            warped: None,
            input_pos: v(0.0, 0.0),
            cheat: false,
            cheat_scroll: 0.0,
            cheat_max_scroll: 0.0,
            cheat_rect: None,
            snip: false,
            snip_obj: None,
            pin_grip: false,
            cheat_right: true,
            names: false,
            art: Art::None,
            defaults,
            loupe: None,
            mag: Magnifier::default(),
            capture: crate::capture::Capture::default(),
            readout: crate::readout::Readout::default(),
            pixel: None,
            lengths: None,
            mindoo: None,
            even_used: false,
            color_locked: true,
            wheel_mode: None,
            mode_key: None,
            wheel_used: Vec::new(),
            draw_version: 1,
            hover_curve: None,
            space_move: None,
            parent_lines: true,
            draw_points: false,
            idek_name: String::new(),
            followers: HashSet::new(),
            rounds: HashMap::new(),
            hidden,
            show_handles: false,
            over_screen: false,
            lwin: None,
            sel_ticks: Vec::new(),
            sel_handle: None,
            hover_grip: None,
            menu_pt: None,
            alt_tap: None,
            fkey: None,
            changing: None,
            look: None,
        }
    }

    /// Opens another file in the same editor (F1, F2, F3, CapsLock & g):
    /// the selection, gesture and menus are dropped; the clipboard stays.
    pub fn replace_doc(&mut self, doc: Doc, ops: Vec<Op>) {
        self.cancel_all();
        self.hidden = hidden_in(&doc);
        self.doc = doc;
        self.history = History::from_ops(ops);
        self.sel.clear();
        self.sel_set.clear();
        self.active = None;
        self.all_changed();
    }

    // ------------------------------------------------------------------ state for the host

    pub fn point_state(&self, pt: Id) -> PointState {
        if self.active == Some(pt) {
            PointState::Active
        } else if self.sel_set.contains(&pt) {
            PointState::Selected
        } else {
            PointState::Unselected
        }
    }

    pub fn selected(&self) -> &[Id] {
        &self.sel
    }
    pub fn active(&self) -> Option<Id> {
        self.active
    }

    /// The pointer's look now.
    pub fn cursor_shape(&self) -> CursorShape {
        let ui_rect = match &self.ui {
            Ui::Align(m) => Some(m.rect),
            Ui::Context(c) => Some(c.menu.rect),
            // The eyedropper: the panel is hidden, the pointer a cross.
            Ui::Color(p) => p.sampling.is_none().then_some(p.rect),
            Ui::Text(t) => Some(t.rect),
            Ui::Defaults(p) => Some(p.rect),
            Ui::Recent(m) => Some(m.rect),
            Ui::None => None,
        };
        if ui_rect.is_some_and(|r| in_rect(r, self.cursor)) || (!self.busy() && self.in_tips(self.cursor)) {
            return CursorShape::Arrow;
        }
        if self.hot_grip().is_some() {
            return CursorShape::Hidden;
        }
        match &self.gesture {
            Gesture::Press { .. } | Gesture::Move { from_pt: Some(_), .. } => CursorShape::Point,
            Gesture::None if self.batch.is_none() && matches!(self.ui, Ui::None) && self.hover_pt.is_some() => CursorShape::Point,
            _ => CursorShape::Cross,
        }
    }

    /// A point's selection zone (pixels): 16 (18 at an open object's ends),
    /// less between close points (40 % of the distance to the nearest neighbour).
    pub fn select_radius_at(&self, o: &Object, i: usize) -> f64 {
        self.sel_radius(o, i)
    }

    /// How wide point i of `o` is drawn (pixels; 0: not drawn). Selected and
    /// active: 16. Unselected: hidden beyond 70 px from the pointer, 6 px there,
    /// growing to 12 px at the edge of its selection zone. While an object is being drawn: none (Tab+H).
    pub fn mark_size(&self, o: &Object, i: usize) -> f64 {
        if self.points_hidden() {
            return 0.0;
        }
        let p = &o.points[i];
        if self.hidden.contains(&p.id) {
            return 0.0;
        }
        if self.sel_set.contains(&p.id) {
            return self.sz(16.0);
        }
        if self.muted(o) {
            // A picture that is not selectable: its points show only within their own zone.
            return if p.p().dist(self.cursor) <= self.sel_radius(o, i) { self.sz(10.0) } else { 0.0 };
        }
        // In a curve's insert zone (the green dot): that object's points all show (6 px at least), no other's.
        let curve = self.hover_curve;
        if curve.is_some_and(|c| c != o.id) {
            return 0.0;
        }
        let d = p.p().dist(self.cursor);
        let far = self.sz(self.cfg.show_zone);
        if d > far {
            return if curve == Some(o.id) { self.sz(6.0) } else { 0.0 };
        }
        let r = self.sel_radius(o, i);
        if d <= r || far <= r {
            return self.sz(12.0);
        }
        let t = (far - d) / (far - r);
        self.sz(6.0 + 6.0 * t)
    }

    /// An object is being drawn or extended (from the press that began it to the click that ends it) and Tab+H
    /// keeps the points and handles off meanwhile: no point, handle, tick or insert dot shows, of any object.
    pub fn points_hidden(&self) -> bool {
        self.creating() && !self.draw_points
    }

    /// The unselected points the pointer is near enough to show (they change as it moves).
    pub fn near_points(&self) -> Vec<(Id, V, f64)> {
        let far = self.sz(self.cfg.show_zone);
        let mut out = Vec::new();
        for o in &self.doc.objects {
            if self.hover_curve.is_some_and(|c| c != o.id) {
                continue;
            }
            let all = self.hover_curve == Some(o.id);
            for (i, p) in o.points.iter().enumerate() {
                if !self.sel_set.contains(&p.id) && (all || ((p.x - self.cursor.x).abs() <= far && (p.y - self.cursor.y).abs() <= far)) {
                    let d = self.mark_size(o, i);
                    if d > 0.0 {
                        out.push((p.id, p.p(), d));
                    }
                }
            }
        }
        out
    }

    /// CapsLock: the cheat sheet on or off, on the side of the screen with less drawing.
    pub fn toggle_cheat(&mut self) {
        self.cheat = !self.cheat;
        if self.cheat {
            let mid = (self.screen[0] + self.screen[2]) / 2.0;
            let (mut left, mut right) = (0.0, 0.0);
            for o in &self.doc.objects {
                for p in &o.points {
                    if p.y >= self.screen[1] && p.y <= self.screen[3] && p.x >= self.screen[0] && p.x <= self.screen[2] {
                        if p.x < mid { left += 1.0 } else { right += 1.0 }
                    }
                }
                if let Some(g) = self.geo.get(&o.id) {
                    let b = g.bbox;
                    // Long strokes count by their extent too.
                    let w = (b[2] - b[0]).max(0.0);
                    let lw = (mid.min(b[2]) - b[0]).clamp(0.0, w);
                    left += lw / 100.0;
                    right += (w - lw) / 100.0;
                }
            }
            self.cheat_right = right <= left;
            self.cheat_scroll = 0.0;
        }
        self.edit_changed();
    }

    /// The object whose curve's insert zone the pointer is in (its points all show).
    pub fn hover_curve(&self) -> Option<Id> {
        self.hover_curve
    }

    /// Whether the object's name is shown now (Space+N on, and it has a selected point).
    pub fn name_shown(&self, o: &Object) -> bool {
        self.names && o.points.iter().any(|p| self.sel_set.contains(&p.id))
    }

    /// F5 / F6 (and Mindoo's commands): the glitchy pixels, the pencil strokes, or smooth strokes.
    pub fn set_art(&mut self, art: Art) {
        if self.art != art {
            self.art = art;
            self.draw_version += 1;
            self.dirty = true;
            self.toast(
                match art {
                    Art::Glitch => "Glitch pixels (F5: the looks)",
                    Art::Scribbles => "Scribbles: a pencil sketch (F5: the looks)",
                    Art::None => "Smooth strokes (F5: the looks)",
                },
                1600,
            );
        }
    }

    /// A kind's settings as Drawdoo comes (from the settings file's sizes).
    pub fn factory_of(&self, g: Group) -> Stored {
        stored::factory(g, self.cfg.thickness, self.cfg.arrow_thickness, self.cfg.free_thickness, self.cfg.free_end_thickness, self.cfg.rect_curvature)
    }

    /// A kind's stored defaults (F4's 1 and 2 set them).
    pub fn defaults_of(&self, g: Group) -> Stored {
        self.defaults.get(g, &|k| self.factory_of(k))
    }

    /// The settings a new object (`id`) of kind `g` gets now: its kind's defaults, then what the copying
    /// rules (F4's 3 and 4) take from the last altered or created objects.
    pub fn settings_for(&self, g: Group, id: Id) -> Stored {
        stored::for_new(&self.defaults, g, &self.doc.objects, id, self.scale, &|k| self.factory_of(k))
    }

    /// Defaults kept from an earlier run (the host, at start).
    pub fn set_defaults(&mut self, d: Defaults) {
        self.defaults = d;
    }

    /// A new object's colour from its settings, varied by F4's slider.
    fn new_color_of(&self, st: &Stored, id: Id) -> [f64; 4] {
        vary_color(st.color.unwrap_or(DEFAULT_COLOR), self.defaults.vary, id)
    }

    /// A new closed shape's inside from its settings, varied as its colour is.
    fn new_fill_of(&self, st: &Stored, id: Id) -> Option<[f64; 4]> {
        st.fill.filter(|f| f[3] > 0.0).map(|f| vary_color(f, self.defaults.vary, id))
    }

    /// An object's centre: the middle of its curve's box.
    pub fn centre_of(&self, id: Id) -> Option<V> {
        let o = self.doc.get(id)?;
        let g = make_geo(o, self.look.unwrap_or(self.scale));
        let b = if g.samples.is_empty() { o.point_bounds() } else { geom::bounds(&g.samples) };
        Some(v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))
    }

    /// The eyedropper is picking a colour off the screen (the host captures `loupe`).
    pub fn sampling(&self) -> bool {
        matches!(&self.ui, Ui::Color(p) if p.sampling.is_some())
    }

    /// Which object has the active point, and what is selected: Mindoo logs it
    /// so that "this shape", said while recording, can be matched. `id`: what an object is called in its file.
    pub fn selection_summary(&self, mut id: impl FnMut(Id) -> String) -> Value {
        let active = self.active.and_then(|a| self.doc.locate(a).map(|(oi, pi)| (a, oi, pi)));
        let act = match active {
            Some((_, oi, pi)) => {
                let o = &self.doc.objects[oi];
                json!({"object": id(o.id), "name": o.name, "point": pi, "points": o.points.len()})
            }
            None => Value::Null,
        };
        let sel: Vec<Value> = self
            .doc
            .objects
            .iter()
            .filter_map(|o| {
                let k = o.points.iter().filter(|p| self.sel_set.contains(&p.id)).count();
                (k > 0).then(|| json!({"object": id(o.id), "name": o.name, "selected": k, "points": o.points.len()}))
            })
            .collect();
        json!({"active": act, "selected": sel})
    }

    /// When `tick` has something to do (Unix ms): nothing waits on a timer now (Shift+X goes with the
    /// wheel).
    pub fn next_tick(&self) -> Option<i64> {
        match &self.gesture {
            Gesture::Popup { bar, .. } => bar.pending.map(|t0| t0 + HOLD_MS),
            _ => None,
        }
    }

    /// Timers (the host calls it when `next_tick` comes).
    pub fn tick(&mut self) {
        let now = self.now;
        if let Gesture::Popup { bar, .. } = &mut self.gesture {
            if bar.pending.is_some_and(|t0| now >= t0 + HOLD_MS) {
                bar.pending = None;
                self.dirty = true;
            }
        }
        self.sync_relative();
    }

    /// The objects the gesture under way changes: drawn apart, on top.
    pub fn dynamic(&self) -> &[Id] {
        &self.dynamic
    }

    pub fn busy(&self) -> bool {
        !matches!(self.gesture, Gesture::None)
    }

    /// Whether keys should come as characters too (a text field is open).
    pub fn wants_text(&self) -> bool {
        matches!(&self.ui, Ui::Text(_)) || matches!(&self.ui, Ui::Color(c) if c.editing.is_some())
    }

    /// A menu is open: every letter is its (the host's hooks take all keys, so items with letters Drawdoo
    /// has no other use for, such as L or H, can be chosen too).
    pub fn menu_open(&self) -> bool {
        matches!(&self.ui, Ui::Context(_) | Ui::Align(_))
    }

    /// A number that changes whenever the object's curve changes.
    pub fn rev(&self, id: Id) -> u64 {
        self.revs.get(&id).copied().unwrap_or(0)
    }

    /// Fills the curve cache for every object; then `geo` finds them all.
    pub fn prepare(&mut self) {
        let ids: Vec<Id> = self.doc.objects.iter().map(|o| o.id).filter(|id| !self.geo.contains_key(id)).collect();
        for id in ids {
            self.build_geo(id);
        }
    }

    pub fn geo(&self, id: Id) -> Option<&Geo> {
        self.geo.get(&id)
    }

    fn build_geo(&mut self, id: Id) {
        let Some(o) = self.doc.get(id) else { return };
        let g = make_geo(o, self.look.unwrap_or(self.scale));
        self.geo.insert(id, g);
    }

    /// The colour the free-hand stroke being drawn will get (F4).
    pub fn preview_color(&self) -> [f64; 4] {
        let id = self.doc.ids.next_object;
        let st = self.settings_for(Group::Free, id);
        self.new_color_of(&st, id)
    }

    /// The free-hand line being drawn (Q), as it stands: an object with the id and the colour it will get (the
    /// looks go by the id), and its curve. Its points here only carry its thickness.
    pub fn preview(&self) -> Option<(Object, Geo)> {
        let Gesture::Free { line, .. } = &self.gesture else { return None };
        let samples = line.samples();
        let (a, b) = (samples.first()?.p, samples.last()?.p);
        let mut o = Object::new(self.doc.ids.next_object, Kind::Free, self.now);
        o.color = self.preview_color();
        o.points = [(a, line.ends()), (a.lerp(b, 0.5), line.thick()), (b, line.thick())].map(|(p, t)| Point::at(0, p, t, 1.0, 0)).to_vec();
        let bbox = geom::bounds(&samples);
        Some((o, Geo { shaft: samples.clone(), samples, head: None, bbox }))
    }

    /// A value on the bar (0 bottom, 1 top): curvature -1 to 1, thickness 1 to 30.
    fn bar_norm(&self, kind: BarKind, v0: f64) -> f64 {
        match kind {
            BarKind::Thickness => ((v0 / self.scale - self.cfg.min_thickness) / (self.cfg.max_thickness - self.cfg.min_thickness)).clamp(0.0, 1.0),
            BarKind::Curvature => ((v0 + 1.0) / 2.0).clamp(0.0, 1.0),
            BarKind::Roundness => v0.clamp(0.0, 1.0),
            _ => v0.clamp(0.0, 1.0),
        }
    }

    pub fn popup(&self) -> Option<PopupView> {
        let Gesture::Popup { bar, .. } = &self.gesture else { return None };
        if bar.pending.is_some() {
            return None;
        }
        let df = bar.f - bar.f0;
        let marks = if bar.various { bar.pts.iter().map(|(_, _, v0)| (self.bar_norm(bar.kind, *v0) + df).clamp(0.0, 1.0)).collect() } else { Vec::new() };
        let f = bar.f.clamp(0.0, 1.0);
        let (title, label) = match bar.kind {
            BarKind::Curvature => ("Curvature", if bar.various { "Various".into() } else { format!("{:.2}", 2.0 * f - 1.0) }),
            BarKind::Roundness => ("Roundness", if bar.various { "Various".into() } else { format!("{f:.2}") }),
            BarKind::Thickness => (
                "Thickness",
                if bar.various {
                    "Various".into()
                } else {
                    let t = self.cfg.min_thickness + f * (self.cfg.max_thickness - self.cfg.min_thickness);
                    format!("{t:.1}")
                },
            ),
            BarKind::Rotate => (if bar.single.is_some() { "Turn handles" } else { "Rotate" }, format!("{:+.0}°", (f - 0.5) * 360.0)),
            BarKind::Scale => (if bar.single.is_some() { "Scale handles" } else { "Scale" }, format!("×{:.2}", 3f64.powf((f - 0.5) * 2.0))),
        };
        let title = match (bar.kind, bar.scale_axis()) {
            (BarKind::Scale, Some(0)) => format!("{title} X"),
            (BarKind::Scale, Some(1)) => format!("{title} Y"),
            _ => title.to_string(),
        };
        Some(PopupView { x: bar.x, top: bar.top, h: bar.h, marks, pointer: f, title, label })
    }

    /// Batch mode: the circle and the points under it.
    pub fn batch_view(&self) -> Option<(V, f64, Vec<V>)> {
        let r = self.batch?;
        let under = self.doc.objects.iter().flat_map(|o| o.points.iter()).filter(|p| p.p().dist(self.cursor) <= r).map(|p| p.p()).collect();
        Some((self.cursor, r, under))
    }

    /// A note at the top of the screen: it shows for at least 6 s (a key pressed after that hides it; the
    /// pointer's moves do not) and at most 12 s. `_ms`: how long it showed before (each call still says).
    pub fn toast(&mut self, text: impl Into<String>, _ms: i64) {
        self.toast = Some((text.into(), self.now + TOAST_MAX_MS));
        self.toast_from = self.now;
        self.dirty = true;
    }

    /// The host: the screen under the pointer (its work area and the whole monitor, left, top, right,
    /// bottom) and its scale. `screen` is the work area above the tips bar.
    pub fn set_screen(&mut self, work: [f64; 4], monitor: [f64; 4], scale: f64) {
        if self.work != work || self.monitor != monitor || self.scale != scale {
            self.work = work;
            self.monitor = monitor;
            self.scale = scale;
            self.fit_screen();
            self.dirty = true;
        }
    }

    /// The part of the screen menus, bars and the cheat sheet use: the work area, above the tips bar.
    fn fit_screen(&mut self) {
        let mut sc = self.work;
        if let Some(t) = self.tips_rect() {
            sc[3] = sc[3].min(t[1]);
        }
        self.screen = sc;
    }

    /// The tips bar (left, top, right, bottom): along the bottom of the screen under the pointer, over the
    /// taskbar, `tips::LINES` lines of `tips::LINE_PX`.
    pub fn tips_rect(&self) -> Option<[f64; 4]> {
        if !self.tips {
            return None;
        }
        let m = self.monitor;
        let h = tips::LINES as f64 * tips::LINE_PX * self.scale;
        Some([m[0], m[3] - h, m[2], m[3]])
    }

    /// The tips bar on or off (F3's menu, prefs).
    pub fn set_tips(&mut self, on: bool) {
        self.tips = on;
        self.tips_more = None;
        self.fit_screen();
        self.edit_changed();
    }

    fn in_tips(&self, p: V) -> bool {
        self.tips_rect().is_some_and(|r| p.x >= r[0] && p.x < r[2] && p.y >= r[1] && p.y < r[3])
    }

    /// What the tips bar is about now (`tips::ctx` flags) and the leading keys held with nothing under way.
    pub fn tip_context(&self) -> (u64, Vec<&'static str>) {
        use tips::ctx::*;
        let ui = match &self.ui {
            Ui::Text(t) => Some(TEXT | if matches!(t.target, RenameTarget::Comment(_)) { COMMENT } else { 0 }),
            Ui::Color(p) => Some(if p.sampling.is_some() { EYEDROPPER } else { COLOR }),
            Ui::Defaults(_) => Some(DEFAULTS),
            Ui::Recent(_) => Some(RECENT),
            Ui::Align(_) | Ui::Context(_) => Some(MENU),
            Ui::None => None,
        };
        if let Some(c) = ui {
            return (c, Vec::new());
        }
        let g = match &self.gesture {
            Gesture::New { .. } | Gesture::Arrow { .. } | Gesture::Extend { .. } => CREATING,
            Gesture::Free { .. } => FREE,
            Gesture::Rect { .. } => RECT,
            Gesture::Press { .. } | Gesture::Move { .. } => MOVING,
            Gesture::Insert { .. } => INSERTING,
            Gesture::Popup { bar, .. } => {
                let scale = if bar.kind == BarKind::Scale { BAR_SCALE } else { 0 };
                if bar.sticky {
                    BAR_STICKY
                        | scale
                        | match bar.kind {
                            BarKind::Roundness => STICKY_ROUND,
                            BarKind::Scale => STICKY_SCALE,
                            _ => STICKY_OTHER,
                        }
                } else {
                    BAR_HELD | scale
                }
            }
            Gesture::Delete { .. } => DELETING,
            Gesture::Batch { .. } => BATCH,
            Gesture::Handle { .. } => HANDLE_DRAG,
            Gesture::Tick { .. } => TICK_DRAG,
            Gesture::Simplify { .. } => SIMPLIFY,
            Gesture::Slider { .. } | Gesture::VarySlider { .. } | Gesture::RClick { .. } | Gesture::None => 0,
        };
        if g != 0 {
            return (g, Vec::new());
        }
        if self.batch.is_some() {
            return (BATCH, Vec::new());
        }
        let mut c = IDLE;
        match self.hover_grip {
            Some(Grip::Handle { .. }) => c |= ON_HANDLE,
            Some(Grip::Tick { .. }) => c |= ON_TICK,
            None => {
                c |= match self.hint {
                    Some(Hint::Extremity(_)) => ON_END,
                    Some(Hint::Curve(_)) => ON_CURVE,
                    None => 0,
                };
                if self.hover_pt.is_some() {
                    c |= ON_POINT;
                }
            }
        }
        if !self.sel.is_empty() {
            c |= SEL;
        } else if self.hidden_count() > 0 {
            c |= HIDDEN;
        }
        if !self.sel_ticks.is_empty() {
            c |= TICKS;
        }
        if self.show_handles || self.lwin.is_some() {
            c |= HANDLES;
        }
        if self.cheat {
            c |= CHEAT;
        }
        if self.mag.on {
            c |= MAGNIFIER;
        }
        let mut held = Vec::new();
        let f = |k: u16| self.held.contains(&k);
        for (on, name) in [
            (f(vk::SPACE), "Space"),
            (f(vk::TAB), "Tab"),
            (self.ctrl(), "Ctrl"),
            (self.alt(), "Alt"),
            (self.shift(), "Shift"),
            (f(vk::OEM3), "vkC0"),
            (self.lwin.is_some(), "LWin"),
            (f(vk::F1), "F1"),
            (f(vk::F2), "F2"),
            (f(vk::F3) && self.mag.on, "F3"),
            (f(vk::F4) && self.mag.on, "F4"),
        ] {
            if on {
                held.push(name);
            }
        }
        (c, held)
    }

    /// The tips for the tips bar now, the likeliest first.
    pub fn tips_now(&self) -> Vec<tips::Tip> {
        let (c, held) = self.tip_context();
        tips::tips_for(c, &held)
    }

    /// The length of the curve, in pixels, from the active point to the selected point of the same object that is
    /// farthest from it along the curve (on a closed one each point the shorter way round, as Shift+Lmouse goes).
    /// None: no other point of that object is selected.
    pub fn selected_length(&mut self) -> Option<f64> {
        let (oi, i) = self.active.and_then(|a| self.doc.locate(a))?;
        let o = &self.doc.objects[oi];
        let others: Vec<usize> = o.points.iter().enumerate().filter(|(j, p)| *j != i && self.sel_set.contains(&p.id)).map(|(j, _)| j).collect();
        if others.is_empty() {
            return None;
        }
        let (id, rev) = (o.id, self.rev(o.id));
        if self.lengths.as_ref().is_none_or(|l| (l.0, l.1) != (id, rev)) {
            self.lengths = Some((id, rev, geom::edge_lengths(&o.gpts(), o.closed)));
        }
        let edges = &self.lengths.as_ref()?.2;
        others.iter().map(|&j| geom::length_between(edges, o.points.len(), i, j)).max_by(f64::total_cmp)
    }

    /// The screen an object's name and comments are kept on: the one nearest the middle of its points.
    pub fn screen_of(&self, o: &Object) -> [f64; 4] {
        let b = o.point_bounds();
        self.screen_near(v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))
    }

    /// The screen (left, top, right, bottom) nearest `p`: names and comments are kept on it.
    pub fn screen_near(&self, p: V) -> [f64; 4] {
        let d = |r: &[f64; 4]| {
            let dx = (r[0] - p.x).max(p.x - r[2]).max(0.0);
            let dy = (r[1] - p.y).max(p.y - r[3]).max(0.0);
            dx * dx + dy * dy
        };
        self.screens.iter().copied().min_by(|a, b| d(a).total_cmp(&d(b))).unwrap_or(self.desktop)
    }

    /// What the host found an object points at. While a gesture changes the object, that is noted for how it was before.
    pub fn set_targets(&mut self, id: Id, points_at: Vec<PointsAt>) {
        let was = match &self.snap {
            Some(s) => s.iter().find(|o| o.id == id),
            None => self.doc.get(id),
        };
        let Some(before) = was.filter(|o| o.points_at != points_at).cloned() else { return };
        let after = Object { points_at: points_at.clone(), ..before.clone() };
        for o in [self.snap.as_mut().and_then(|s| s.iter_mut().find(|o| o.id == id)), self.doc.get_mut(id)].into_iter().flatten() {
            o.points_at = points_at.clone();
        }
        let note = format!("what {} points at", before.name);
        let op = Op { t: self.now, by: Some("app:drawdoo".into()), action: "targets".into(), note, changes: vec![ops::Change { id, before: Some(before), after: Some(after) }], ..Op::default() };
        self.history.push(&mut self.doc, op);
        self.effects.push(Effect::Saved);
    }

    /// The places of an object whose targets are worth looking up: a closed
    /// shape's centre, an arrow's head (a little past its tip), a line's ends
    /// and middle, a point itself.
    pub fn probe_points(&self, id: Id) -> Vec<(String, V)> {
        let Some(o) = self.doc.get(id) else { return Vec::new() };
        let Some(g) = self.geo.get(&id).cloned().or_else(|| Some(make_geo(o, self.look.unwrap_or(self.scale)))) else { return Vec::new() };
        let n = o.points.len();
        if n == 1 {
            return vec![("start".into(), o.points[0].p())];
        }
        if o.is_closed_shape() {
            let b = g.bbox;
            return vec![("inside".into(), v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))];
        }
        let s = &g.samples;
        let mid = s[s.len() / 2].p;
        if o.arrow {
            let tip = o.points[n - 1].p();
            let k = s.len().saturating_sub(4);
            let dir = (tip - s[k.min(s.len() - 1)].p).norm();
            return vec![("end".into(), tip + dir * (4.0 * self.scale))];
        }
        vec![("start".into(), o.points[0].p()), ("middle".into(), mid), ("end".into(), o.points[n - 1].p())]
    }

    /// The host calls this after renaming the file on disk.
    pub fn file_renamed(&mut self, from: &str, to: &str) {
        self.doc.name = to.to_string();
        let op = Op { t: self.now, action: "file".into(), note: format!("renamed the file {from} to {to}"), data: Some(json!({"from": from, "to": to})), ..Op::default() };
        self.history.push(&mut self.doc, op);
        self.effects.push(Effect::Saved);
        self.toast(format!("The drawdoo is {to} now"), 1800);
    }

    /// Objects from elsewhere (another idek's drawdoos, drawdoo files) added on top, as one operation:
    /// new numbers (their names follow, unless given by the user), their parent links kept among them.
    pub fn import_objects(&mut self, objs: Vec<Object>, what: &str) -> usize {
        if objs.is_empty() {
            return 0;
        }
        let what = what.to_string();
        let mut count = 0;
        self.edit(|e| {
            let now = e.now;
            let mut new_id: HashMap<Id, Id> = HashMap::new();
            let mut added: Vec<Object> = Vec::new();
            for o in &objs {
                let id = e.doc.ids.object();
                new_id.insert(o.id, id);
                let mut c = o.clone();
                c.id = id;
                if !c.renamed {
                    c.name = model::auto_name(c.kind, id);
                }
                c.created = now;
                c.modified = now;
                for p in &mut c.points {
                    p.id = e.doc.ids.point();
                }
                added.push(c);
            }
            for c in &mut added {
                c.parent = c.parent.and_then(|p| new_id.get(&p).copied());
            }
            count = added.len();
            e.doc.objects.extend(added);
            Some(("imported".into(), format!("imported {count} object{} from {what}", if count == 1 { "" } else { "s" })))
        });
        count
    }

    // ------------------------------------------------------------------ bookkeeping

    fn touched(&mut self, id: Id) {
        self.geo.remove(&id);
        self.rev += 1;
        self.revs.insert(id, self.rev);
        self.draw_version += 1;
        self.dirty = true;
    }

    fn all_changed(&mut self) {
        self.geo.clear();
        let ids: Vec<Id> = self.doc.objects.iter().map(|o| o.id).collect();
        for id in ids {
            self.rev += 1;
            self.revs.insert(id, self.rev);
        }
        self.base_version += 1;
        self.draw_version += 1;
        self.dirty = true;
        self.fix_selection();
    }

    /// Both layers must be drawn again.
    fn base_changed(&mut self) {
        self.base_version += 1;
        self.draw_version += 1;
        self.dirty = true;
    }

    /// Only the editing layer (points, menus, the cheat sheet).
    fn edit_changed(&mut self) {
        self.base_version += 1;
        self.dirty = true;
    }

    /// The selection changed: the editing layer, and the drawing when names are shown (or glitch
    /// pixels, which leave room round the selected points).
    fn sel_changed(&mut self) {
        self.sel_ticks.clear();
        self.sel_handle = None;
        self.edit_changed();
        if self.names || self.art == Art::Glitch {
            self.draw_version += 1;
        }
    }

    fn set_dynamic(&mut self, ids: Vec<Id>) {
        if ids != self.dynamic {
            self.dynamic = ids;
            self.base_changed();
        }
    }

    fn add_dynamic(&mut self, id: Id) {
        if !self.dynamic.contains(&id) {
            self.dynamic.push(id);
            self.base_changed();
        }
    }

    /// Drops selected points that are gone.
    fn fix_selection(&mut self) {
        let live: HashSet<Id> = self.doc.objects.iter().flat_map(|o| o.points.iter().map(|p| p.id)).collect();
        self.sel.retain(|p| live.contains(p));
        self.sel_set = self.sel.iter().copied().collect();
        if self.active.is_some_and(|a| !live.contains(&a) || !self.sel_set.contains(&a)) {
            self.active = self.sel.last().copied();
        }
    }

    /// (Hidden points are never selected: here and in `select_add`.)
    fn select_only(&mut self, pts: &[Id], active: Option<Id>) {
        self.sel = pts.iter().copied().filter(|p| !self.hidden.contains(p)).collect();
        self.sel_set = self.sel.iter().copied().collect();
        self.active = active.filter(|a| !self.hidden.contains(a)).or_else(|| self.sel.last().copied());
        self.sel_changed();
    }

    fn select_add(&mut self, pt: Id, make_active: bool) {
        if self.hidden.contains(&pt) {
            return;
        }
        if self.sel_set.insert(pt) {
            self.sel.push(pt);
        }
        if make_active {
            self.active = Some(pt);
        }
        self.sel_changed();
    }

    fn deselect(&mut self, pt: Id) {
        if self.sel_set.remove(&pt) {
            self.sel.retain(|p| *p != pt);
            if self.active == Some(pt) {
                self.active = self.sel.last().copied();
            }
            self.sel_changed();
        }
    }

    fn deselect_all(&mut self) {
        if !self.sel.is_empty() || self.active.is_some() {
            self.sel.clear();
            self.sel_set.clear();
            self.active = None;
            self.sel_changed();
        }
    }

    /// The objects with at least one selected point, bottom first.
    fn selected_objects(&self) -> Vec<Id> {
        self.doc.objects.iter().filter(|o| o.points.iter().any(|p| self.sel_set.contains(&p.id))).map(|o| o.id).collect()
    }

    fn owner(&self, pt: Id) -> Option<Id> {
        self.doc.locate(pt).map(|(oi, _)| self.doc.objects[oi].id)
    }

    fn point(&self, pt: Id) -> Option<&Point> {
        self.doc.locate(pt).map(|(oi, pi)| &self.doc.objects[oi].points[pi])
    }

    fn point_mut(&mut self, pt: Id) -> Option<&mut Point> {
        let (oi, pi) = self.doc.locate(pt)?;
        Some(&mut self.doc.objects[oi].points[pi])
    }

    fn set_point(&mut self, pt: Id, p: V) {
        let now = self.now;
        if let Some((oi, pi)) = self.doc.locate(pt) {
            let o = &mut self.doc.objects[oi];
            o.points[pi].set(p);
            o.points[pi].modified = now;
            o.modified = now;
            let id = o.id;
            self.touched(id);
        }
    }

    fn new_point(&mut self, p: V, thick: f64, curv: f64, even: bool) -> Point {
        let mut pt = Point::at(self.doc.ids.point(), p, thick, curv, self.now);
        pt.even = even;
        pt
    }

    fn sz(&self, x: f64) -> f64 {
        x * self.scale
    }

    /// A point's roundness as the bar's fraction (0..1; the mean of its two sides).
    fn round_fraction(&self, pt: Id) -> f64 {
        let Some((oi, pi)) = self.doc.locate(pt) else { return 0.0 };
        let o = &self.doc.objects[oi];
        let g = o.gpts();
        let c = o.is_closed_shape();
        (geom::fraction_of(&g, c, pi, 0) + geom::fraction_of(&g, c, pi, 1)) / 2.0
    }

    /// Sets a point's roundness from the bar's fraction (both sides; an end has none).
    fn set_round_fraction(&mut self, pt: Id, f: f64) {
        let now = self.now;
        let Some((oi, pi)) = self.doc.locate(pt) else { return };
        let o = &mut self.doc.objects[oi];
        let g = o.gpts();
        let r = geom::reach_of(&g, o.is_closed_shape(), pi, f);
        if o.points[pi].round != r {
            o.points[pi].set_round(r);
            o.points[pi].modified = now;
            o.modified = now;
        }
    }

    /// Keeps p on the X or Y axis through `origin` while Ctrl is held (Ctrl
    /// pressed after the main key, not as part of its combination).
    fn locked(&self, origin: V, p: V) -> V {
        if self.ctrl() && !self.combo.ctrl {
            let d = p - origin;
            if d.x.abs() >= d.y.abs() { v(p.x, origin.y) } else { v(origin.x, p.y) }
        } else {
            p
        }
    }

    fn ctrl(&self) -> bool {
        self.held.iter().any(|k| is_ctrl(*k))
    }
    fn alt(&self) -> bool {
        self.held.iter().any(|k| is_alt(*k))
    }
    fn shift(&self) -> bool {
        self.held.iter().any(|k| is_shift(*k))
    }

    fn combo_now(&self) -> Combo {
        Combo { ctrl: self.ctrl(), alt: self.alt(), shift: self.shift(), space: self.held.contains(&vk::SPACE), tab: self.held.contains(&vk::TAB), vkc0: self.held.contains(&vk::OEM3) }
    }

    fn begin_edit(&mut self) {
        self.snap = Some(self.doc.objects.clone());
        self.followers.clear();
        self.rounds.clear();
    }

    /// Puts everything back as it was when the gesture began.
    fn restore(&mut self) {
        if let Some(s) = self.snap.take() {
            self.doc.objects = s;
            self.all_changed();
        }
    }

    /// Ends the gesture's edit as one operation (nothing when nothing changed).
    fn commit(&mut self, action: &str, note: String, path: Vec<[f64; 3]>) -> bool {
        // New objects drawn go to an object (a picture, a shape) with "Parent new objects here" on.
        if action == "drew" {
            let fresh: Vec<(Id, V)> = self
                .doc
                .objects
                .iter()
                .filter(|o| o.parent.is_none() && o.picture.is_none() && self.snap.as_ref().is_some_and(|s| !s.iter().any(|x| x.id == o.id)))
                .filter_map(|o| o.points.first().map(|p| (o.id, p.p())))
                .collect();
            for (id, at) in fresh {
                if let Some(pic) = self.parent_at(at).filter(|p| *p != id) {
                    if let Some(o) = self.doc.get_mut(id) {
                        o.parent = Some(pic);
                    }
                }
            }
        }
        // Children of an object that is gone have no parent any more (in the same operation).
        let live: HashSet<Id> = self.doc.objects.iter().map(|o| o.id).collect();
        for o in &mut self.doc.objects {
            if o.parent.is_some_and(|p| !live.contains(&p) || p == o.id) {
                o.parent = None;
            }
        }
        if let Some(before) = &self.snap {
            let old: HashSet<Id> = before.iter().map(|o| o.id).collect();
            for o in self.doc.objects.iter_mut().filter(|o| !old.contains(&o.id)) {
                if o.born.is_none() {
                    o.born = Some(Box::new(Born { color: o.color, fill: o.fill, points: o.points.clone() }));
                }
                // A copy doesn't point at what the first one did.
                o.points_at.clear();
            }
        }
        // Points that were made out of hidden ones show.
        for o in &mut self.doc.objects {
            mark_hidden(o, &self.hidden);
        }
        // A point is curved or rounded, never both: what made a rounded corner smooth (dissolving a neighbour,
        // inserting beside it, its handles) leaves a roundness that rounds nothing; it goes.
        if let Some(before) = &self.snap {
            let now = self.now;
            for o in &mut self.doc.objects {
                if !o.points.iter().any(|p| p.round != [0.0; 2]) || before.iter().any(|b| b.id == o.id && b.points == o.points) {
                    continue;
                }
                let can = geom::roundable(&o.gpts(), o.is_closed_shape());
                for (p, ok) in o.points.iter_mut().zip(can) {
                    if !ok && p.round != [0.0; 2] {
                        p.round = [0.0; 2];
                        p.modified = now;
                    }
                }
            }
        }
        let Some(before) = self.snap.take() else { return false };
        let (changes, order) = ops::diff(&before, &self.doc.objects);
        if changes.is_empty() && order.is_none() {
            return false;
        }
        // Where the geometry changed, what the object points at may have too.
        let geometry = matches!(action, "drew" | "moved" | "extended" | "inserted" | "rotated" | "scaled" | "aligned" | "pasted" | "joined" | "closed" | "arrow" | "deleted-points" | "deleted-segments" | "dissolved" | "simplified");
        let looked: Vec<Id> = if geometry { changes.iter().filter(|c| c.after.is_some()).map(|c| c.id).collect() } else { Vec::new() };
        let op = Op { t: self.now, action: action.into(), note, changes, order, path, ..Op::default() };
        self.history.push(&mut self.doc, op);
        self.effects.push(Effect::Saved);
        if !looked.is_empty() {
            self.effects.push(Effect::Targets(looked));
        }
        true
    }

    fn names(&self, ids: &[Id]) -> String {
        let names: Vec<String> = ids.iter().filter_map(|id| self.doc.get(*id).map(|o| o.name.clone())).collect();
        if names.len() > 4 { format!("{} and {} more", names[..3].join(", "), names.len() - 3) } else { names.join(", ") }
    }

    fn end_gesture(&mut self) {
        self.gesture = Gesture::None;
        self.combo = Combo::default();
        self.wheel_mode = None;
        self.mode_key = None;
        self.wheel_used.clear();
        self.even_used = false;
        self.ctrl_at = None;
        self.move_range = None;
        self.set_dynamic(Vec::new());
        if std::mem::take(&mut self.pin_grip) {
            self.select_only(&[], None);
        }
        self.base_changed();
        // What the pointer is over now (a handle dragged ends under it; a tick may be gone).
        if matches!(self.ui, Ui::None) && self.batch.is_none() {
            let c = self.cursor;
            self.update_hover(c);
        }
    }

    /// Esc, deactivation: the gesture under way is undone, menus close.
    pub fn cancel_all(&mut self) {
        if self.busy() {
            self.restore();
            self.end_gesture();
        }
        self.ui = Ui::None;
        self.batch = None;
        self.hint = None;
        self.hover_pt = None;
        self.hover_curve = None;
        self.space_at = None;
        self.space_move = None;
        self.held.clear();
        self.vkc0_alone = false;
        self.dirty = true;
        self.sync_relative();
    }

    /// Tells the host to swallow the pointer's moves while a gesture steers
    /// the pointer (a popup bar, dragging a point), and puts the pointer where
    /// that gesture wants it.
    fn sync_relative(&mut self) {
        let want = matches!(self.gesture, Gesture::Popup { .. } | Gesture::Move { from_pt: Some(_), .. });
        if want != self.relative_on {
            self.relative_on = want;
            self.effects.push(Effect::Relative(want));
            if !want {
                // The pointer stays where it was put.
                if let Some((x, y)) = self.warped.take() {
                    self.cursor = v(x as f64, y as f64);
                }
                self.input_pos = self.cursor;
            }
        }
        if !want {
            return;
        }
        let at = match &self.gesture {
            Gesture::Popup { bar, .. } => Some(v(bar.x, bar.top + (1.0 - bar.f.clamp(0.0, 1.0)) * bar.h)),
            Gesture::Move { from_pt: Some(pt), .. } => self.point(*pt).map(|p| p.p()),
            _ => None,
        };
        if let Some(p) = at {
            let w = (p.x.round() as i32, p.y.round() as i32);
            if self.warped != Some(w) {
                self.warped = Some(w);
                self.effects.push(Effect::Warp(w.0, w.1));
            }
        }
    }

    // ------------------------------------------------------------------ hit testing

    fn sel_radius(&self, o: &Object, i: usize) -> f64 {
        let r = self.sz(if o.is_extremity(i) { self.cfg.select_radius_end } else { self.cfg.select_radius });
        let p = o.points[i].p();
        let near = o.neighbours(i).into_iter().map(|j| o.points[j].p().dist(p)).fold(f64::MAX, f64::min);
        if near == f64::MAX { r } else { (0.4 * near).clamp(self.sz(3.0), r) }
    }

    /// What is under the pointer. `inserts`: whether insert zones count.
    pub fn hit(&mut self, p: V, inserts: bool) -> Hit {
        self.prepare();
        let mut best: Option<(f64, Hit)> = None;
        let ext = self.sz(self.cfg.extend_zone);
        let cz = self.sz(self.cfg.curve_zone);
        for o in self.doc.objects.iter().rev() {
            if self.out_of_reach(o) {
                continue;
            }
            let Some(g) = self.geo.get(&o.id) else { continue };
            let pad = ext.max(cz) + self.sz(self.cfg.select_radius_end);
            // The curve's box and the points' box: a closed shape's corners lie outside its curve, sometimes far.
            let pb = o.point_bounds();
            let b = [g.bbox[0].min(pb[0]), g.bbox[1].min(pb[1]), g.bbox[2].max(pb[2]), g.bbox[3].max(pb[3])];
            if p.x < b[0] - pad || p.x > b[2] + pad || p.y < b[1] - pad || p.y > b[3] + pad {
                continue;
            }
            for (i, pt) in o.points.iter().enumerate() {
                let d = pt.p().dist(p);
                if d <= self.sel_radius(o, i) && !self.hidden.contains(&pt.id) && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, Hit::Point { obj: o.id, pt: pt.id }));
                }
            }
        }
        if let Some((_, h)) = best {
            return h;
        }
        if !inserts {
            return Hit::Outer;
        }
        for o in self.doc.objects.iter().rev() {
            if o.is_closed_shape() || o.points.is_empty() {
                continue;
            }
            let n = o.points.len();
            for (i, at_start) in [(0, true), (n - 1, false)] {
                let d = o.points[i].p().dist(p);
                if d <= ext && !self.hidden.contains(&o.points[i].id) && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, Hit::Extend { obj: o.id, at_start, at: o.points[i].p() }));
                }
                if n == 1 {
                    break;
                }
            }
        }
        if let Some((_, h)) = best {
            return h;
        }
        for o in self.doc.objects.iter().rev() {
            // Pictures keep their four corners: no point goes on their edges.
            if o.points.len() < 2 || o.picture.is_some() {
                continue;
            }
            let Some(g) = self.geo.get(&o.id) else { continue };
            if p.x < g.bbox[0] - cz || p.x > g.bbox[2] + cz || p.y < g.bbox[1] - cz || p.y > g.bbox[3] + cz {
                continue;
            }
            let (d, j, t) = geom::nearest_on(&g.samples, p, o.is_closed_shape());
            if d <= cz && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                let s = &g.samples;
                let k = (j + 1) % s.len();
                let at = s[j].p.lerp(s[k].p, t);
                // No point goes between two hidden ones, nor right at a hidden one.
                let e = s[k].edge;
                let at_hidden = [e, (e + 1) % o.points.len()].iter().any(|&i| self.hidden.contains(&o.points[i].id) && o.points[i].p().dist(at) <= self.sel_radius(o, i));
                if at_hidden || self.edge_hidden(o, e) {
                    continue;
                }
                best = Some((d, Hit::Curve { obj: o.id, edge: s[k].edge, at }));
            }
        }
        best.map(|(_, h)| h).unwrap_or(Hit::Outer)
    }

    /// A closed object with every point selected that the pointer is inside.
    /// The topmost sticky object (a snip, or any object with Sticky on) under `p`: inside a closed one, on an
    /// open one's stroke.
    fn pin_at(&mut self, p: V) -> Option<Id> {
        self.prepare();
        let reach = self.sz(STICKY_REACH);
        self.doc
            .objects
            .iter()
            .rev()
            .filter(|o| o.sticky && !self.out_of_reach(o))
            .find(|o| {
                self.geo.get(&o.id).is_some_and(|g| {
                    if o.is_closed_shape() {
                        geom::inside(&g.samples, p)
                    } else {
                        let (d, i, _) = geom::nearest_on(&g.samples, p, false);
                        d <= reach.max(g.samples.get(i).map_or(0.0, |s| s.w / 2.0 + self.sz(4.0)))
                    }
                })
            })
            .map(|o| o.id)
    }

    /// Where the sticky objects take the mouse while Drawdoo is otherwise off (left, top, right, bottom; the
    /// host's hooks and veil): each point's zone, a closed object's inside in bands 12 px high, an open one's
    /// stroke in pieces about 24 px long, `margin` px round them all. Not the whole box of a long slanted line.
    pub fn sticky_rects(&mut self, margin: f64) -> Vec<[f64; 4]> {
        self.prepare();
        let m = margin;
        let mut out: Vec<[f64; 4]> = Vec::new();
        for o in self.doc.objects.iter().filter(|o| o.sticky && !self.out_of_reach(o)) {
            for q in o.points.iter().filter(|q| !self.hidden.contains(&q.id)) {
                out.push([q.x - m, q.y - m, q.x + m, q.y + m]);
            }
            let Some(g) = self.geo.get(&o.id) else { continue };
            let pts: Vec<V> = g.samples.iter().map(|s| s.p).collect();
            let half = g.samples.iter().map(|s| s.w / 2.0).fold(0.0, f64::max);
            if pts.len() < 2 {
                continue;
            }
            if o.is_closed_shape() {
                let (top, bottom) = pts.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.y), a.1.max(q.y)));
                let band = self.sz(12.0).max(1.0);
                let mut y = top;
                while y < bottom {
                    let y1 = (y + band).min(bottom);
                    // The x reach of the outline's pieces within the band.
                    let (mut x0, mut x1) = (f64::MAX, f64::MIN);
                    for i in 0..pts.len() {
                        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                        let (lo, hi) = (a.y.min(b.y), a.y.max(b.y));
                        if hi < y || lo > y1 {
                            continue;
                        }
                        for t in [y, y1, a.y, b.y] {
                            if t < y || t > y1 || t < lo || t > hi {
                                continue;
                            }
                            let x = if (b.y - a.y).abs() < 1e-9 { a.x.min(b.x) } else { a.x + (b.x - a.x) * (t - a.y) / (b.y - a.y) };
                            let xx = if (b.y - a.y).abs() < 1e-9 { a.x.max(b.x) } else { x };
                            x0 = x0.min(x);
                            x1 = x1.max(xx);
                        }
                    }
                    if x0 <= x1 {
                        out.push([x0 - m - half, y - m - half, x1 + m + half, y1 + m + half]);
                    }
                    y = y1;
                }
            } else {
                let piece = self.sz(24.0);
                let mut start = 0;
                let mut run = 0.0;
                for i in 1..pts.len() {
                    run += pts[i].dist(pts[i - 1]);
                    if run >= piece || i == pts.len() - 1 {
                        let (x0, y0, x1, y1) = pts[start..=i].iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |a, q| (a.0.min(q.x), a.1.min(q.y), a.2.max(q.x), a.3.max(q.y)));
                        out.push([x0 - m - half, y0 - m - half, x1 + m + half, y1 + m + half]);
                        start = i;
                        run = 0.0;
                    }
                }
            }
        }
        out
    }

    fn inside_selected(&mut self, p: V) -> Option<Id> {
        self.prepare();
        for o in self.doc.objects.iter().rev() {
            if o.is_closed_shape() && !self.muted(o) && o.points.iter().all(|q| self.sel_set.contains(&q.id)) {
                if let Some(g) = self.geo.get(&o.id) {
                    if geom::inside(&g.samples, p) {
                        return Some(o.id);
                    }
                }
            }
        }
        None
    }

    // ------------------------------------------------------------------ input

    pub fn input(&mut self, ev: Input) {
        if let Some((_, until)) = &self.toast {
            let key = matches!(ev, Input::Key { down: true, .. });
            if *until <= self.now || (key && self.now >= self.toast_from + TOAST_MIN_MS) {
                self.toast = None;
                self.dirty = true;
            }
        }
        if self.snip && self.snip_input(ev) {
            self.sync_relative();
            return;
        }
        let hidden = self.points_hidden();
        match ev {
            Input::Move { x, y } => {
                let p = v(x, y);
                if self.relative_on {
                    // A replay's (or a stray) absolute move while the pointer is steered: how far it went.
                    let d = p - self.input_pos;
                    self.input_pos = p;
                    self.on_delta(d);
                } else {
                    self.input_pos = p;
                    self.on_move(p);
                }
            }
            Input::Delta { dx, dy } => self.on_delta(v(dx, dy)),
            Input::Key { vk, down: true } => self.key_down(vk),
            Input::Key { vk, down: false } => self.key_up(vk),
            Input::Button { b, down: true } => self.main_down(Main::Btn(b)),
            Input::Button { b, down: false } => self.main_up(Main::Btn(b)),
            Input::Wheel { notches } => self.on_wheel(notches),
            Input::Char(c) => self.on_char(c),
        }
        if self.busy() && self.snap.is_some() {
            self.fix_aspect();
            self.fix_pictures();
            self.follow_parents();
            self.scale_rounds();
        }
        if self.points_hidden() != hidden {
            // Drawing began or ended: the points and handles go or come back at once.
            self.dirty = true;
        }
        self.sync_relative();
        if self.tips {
            // The tips bar follows what matters now.
            let (c, held) = self.tip_context();
            let seen = held.iter().fold(c.rotate_left(9), |h, k| h.wrapping_mul(31).wrapping_add(k.len() as u64 * 131 + k.as_bytes()[0] as u64));
            if seen != self.tips_seen {
                self.tips_seen = seen;
                self.dirty = true;
            }
        }
    }

    fn key_down(&mut self, k: u16) {
        let repeat = !self.held.insert(k);
        if k != vk::OEM3 && self.held.contains(&vk::OEM3) {
            self.vkc0_alone = false;
        }
        if repeat {
            // Held keys repeat only in text fields.
            if self.wants_text() {
                self.text_key(k);
            }
            return;
        }
        if k == vk::SPACE {
            let idle = !self.busy() && matches!(self.ui, Ui::None) && self.batch.is_none();
            self.space_at = idle.then_some(self.cursor);
            // Space while a new object is being drawn: it follows the pointer instead of growing.
            if matches!(self.gesture, Gesture::New { .. } | Gesture::Arrow { .. } | Gesture::Rect { .. } | Gesture::Free { .. }) {
                self.space_move = Some(self.cursor);
            }
        } else {
            self.space_at = None;
        }
        if k == vk::ESC {
            self.escape();
            return;
        }
        if self.wants_text() {
            self.text_key(k);
            return;
        }
        if k == vk::LWIN_SENT {
            self.held.remove(&k);
            if let Some((_, used)) = self.lwin.as_mut() {
                *used = true;
            }
            return;
        }
        if k == vk::LWIN {
            // Held: the handles near the pointer show; tapped: they show until tapped again.
            self.lwin = Some((self.now, false));
            self.handles_toggled();
            return;
        }
        if let Some((_, used)) = self.lwin.as_mut() {
            *used = true;
        }
        let idle = !self.busy() && matches!(self.ui, Ui::None) && self.batch.is_none();
        if idle && matches!(k, vk::K1 | vk::K2 | vk::K3 | vk::K4 | vk::E | vk::R) && (self.held.contains(&vk::LALT) || self.held.contains(&vk::ALT)) {
            self.alt_tap = Some((k, self.now, self.cursor));
            return;
        }
        if idle && (k == vk::F1 || k == vk::F2) {
            self.fkey = Some((k, false));
            return;
        }
        if let Some((fk, used)) = self.fkey {
            if self.held.contains(&fk) && matches!(k, vk::Q | vk::A | vk::Z | vk::S | vk::D) {
                self.fkey = Some((fk, true));
                self.f_combo(fk, k);
                return;
            }
            let _ = used;
        }
        if let Some(m) = WheelMode::of_key(k) {
            if self.wheel_modes_apply() {
                // 2 while the wheel already does roundness (D and S do by default): even / free instead.
                let rounding = self.wheel_mode == Some(WheelMode::Roundness) || (self.wheel_mode.is_none() && matches!(self.gesture, Gesture::Rect { .. }));
                if m == WheelMode::Roundness && rounding && self.even_applies() {
                    self.toggle_even_gesture();
                } else {
                    self.switch_wheel_mode(k, m);
                }
                return;
            }
        }
        if k == vk::OEM3 {
            self.vkc0_alone = !self.busy() && matches!(self.ui, Ui::None | Ui::Align(_));
            return;
        }
        if is_alt(k) && self.batch.is_some() && !self.busy() && matches!(self.ui, Ui::None) {
            // Batch mode: Alt held dissolves the points under the circle.
            self.begin_edit();
            self.gesture = Gesture::Batch { main: Main::Key(k), act: BatchAct::Dissolve, pts: HashSet::new(), edges: HashSet::new() };
            self.batch_apply(BatchAct::Dissolve);
            return;
        }
        if is_leading(k) {
            if is_shift(k) && matches!(self.gesture, Gesture::Rect { .. } | Gesture::Tick { .. }) {
                let c = self.cursor;
                self.gesture_move(c);
            }
            if is_ctrl(k) && self.busy() {
                if self.ctrl_at.is_none() {
                    self.ctrl_at = Some(self.cursor);
                }
                let c = self.cursor;
                self.gesture_move(c);
            }
            return;
        }
        if k == vk::C && self.held.contains(&vk::OEM3) && !self.ctrl() && !self.alt() {
            // vkC0+C: the colour under the pointer, whatever is under way or open (it changes nothing there).
            self.effects.push(Effect::CopyColor);
            return;
        }
        self.main_down(Main::Key(k));
    }

    fn key_up(&mut self, k: u16) {
        let was = self.held.remove(&k);
        if k == vk::LWIN {
            if let Some((t0, used)) = self.lwin.take() {
                if !used && self.now - t0 < 250 {
                    self.show_handles = !self.show_handles;
                    self.toast(if self.show_handles { "Handles show near the pointer (LWin again: hidden)" } else { "Handles hidden" }, 1200);
                }
            }
            self.handles_toggled();
            return;
        }
        if let Some((tk, t0, at)) = self.alt_tap {
            if tk == k {
                self.alt_tap = None;
                if self.now - t0 <= 400 && self.cursor.dist(at) <= self.sz(8.0) {
                    self.reset_to_born(k);
                }
                return;
            }
        }
        if k == vk::F1 || k == vk::F2 {
            if let Some((fk, used)) = self.fkey {
                if fk == k {
                    self.fkey = None;
                    if !used {
                        self.main_down(Main::Key(k));
                    }
                    return;
                }
            }
        }
        if let Some((mk, used)) = self.mode_key {
            if mk == k {
                // Held while the wheel turned: only for as long as it was held. Tapped: it stays.
                self.mode_key = None;
                if used && self.wheel_mode.take().is_some() {
                    self.toast("Wheel: back to the usual", 900);
                }
            }
        }
        if k == vk::SPACE {
            self.space_at = None;
            self.space_move = None;
        }
        if k == vk::OEM3 {
            let alone = std::mem::take(&mut self.vkc0_alone);
            if was && alone && !self.busy() {
                match self.ui {
                    Ui::None => self.open_align_menu(),
                    Ui::Align(_) => {
                        self.ui = Ui::None;
                        self.dirty = true;
                    }
                    _ => {}
                }
            }
            return;
        }
        if is_shift(k) && matches!(self.gesture, Gesture::Rect { .. } | Gesture::Tick { .. }) {
            let c = self.cursor;
            self.gesture_move(c);
        }
        if is_ctrl(k) && self.busy() {
            // Ctrl that was part of the press (Ctrl+LButton) is let go: from now on Ctrl holds the axis.
            if !self.ctrl() {
                self.combo.ctrl = false;
                self.ctrl_at = None;
            }
            let c = self.cursor;
            self.gesture_move(c);
        }
        // A leading key can be a gesture's own key too: Space dragging an object, Alt in batch mode.
        self.main_up(Main::Key(k));
    }

    fn escape(&mut self) {
        if self.busy() {
            if matches!(self.gesture, Gesture::Batch { act: BatchAct::Select | BatchAct::Deselect, .. }) {
                self.snap = None;
            } else {
                self.restore();
            }
            self.end_gesture();
            self.toast("Cancelled", 900);
            return;
        }
        match &mut self.ui {
            Ui::Color(c) if c.sampling.is_some() => {
                // The eyedropper is put away; the panel shows again.
                c.sampling = None;
                self.loupe = None;
                self.dirty = true;
                return;
            }
            Ui::Color(c) if c.editing.is_some() => {
                c.editing = None;
                self.dirty = true;
                return;
            }
            Ui::None => {}
            _ => {
                self.ui = Ui::None;
                self.dirty = true;
                return;
            }
        }
        if self.batch.is_some() {
            // Esc leaves batch mode only.
            self.batch = None;
            self.toast("Batch mode off", 900);
            return;
        }
        self.effects.push(Effect::Deactivate { hide: true });
    }

    /// The pointer moved by `d` while its moves are swallowed.
    fn on_delta(&mut self, d: V) {
        if d.x == 0.0 && d.y == 0.0 {
            return;
        }
        let dk = self.desktop;
        let p = v((self.cursor.x + d.x).clamp(dk[0], dk[2] - 1.0), (self.cursor.y + d.y).clamp(dk[1], dk[3] - 1.0));
        if self.relative_on {
            self.cursor = p;
            self.gesture_move(p);
        } else {
            // Moves swallowed just before the gesture ended: the pointer goes there now.
            self.on_move(p);
            self.effects.push(Effect::Warp(p.x.round() as i32, p.y.round() as i32));
        }
    }

    fn on_move(&mut self, p: V) {
        if p == self.cursor {
            return;
        }
        let old = self.cursor;
        self.cursor = p;
        if self.text_press.is_some_and(|t| t.3)
            && let Some(at) = self.text_at_pointer()
        {
            if let Some(w) = self.written() {
                w.go(at, true);
            }
            self.dirty = true;
        }
        if self.mag.on {
            // The magnifier follows the pointer.
            self.dirty = true;
        }
        if self.busy() {
            self.gesture_move(p);
            return;
        }
        if let Some(s) = self.space_at {
            // A little further than other drags: Space is mostly a leading key, and a hand on the mouse wobbles.
            if self.held.contains(&vk::SPACE) && p.dist(s) > self.sz(8.0) {
                self.space_at = None;
                self.begin_object_drag(s);
                if self.busy() {
                    self.gesture_move(p);
                }
                return;
            }
        }
        if self.batch.is_some() || !matches!(self.ui, Ui::None) {
            // The batch circle and a menu's highlight follow the pointer.
            self.hint = None;
            self.hover_pt = None;
            self.hover_curve = None;
            self.hover_grip = None;
            self.dirty = true;
            return;
        }
        let changed = self.update_hover(p);
        // Drawn again only when something near the pointer looks different (unselected points grow and
        // shrink with its distance): a pointer moving over empty screen costs nothing.
        if changed || self.hover_curve.is_some() || self.points_near(old) || self.points_near(p) {
            self.dirty = true;
        }
    }

    /// What the pointer at `p` is over (nothing under way): a handle's tip or a tick (no dots then), a
    /// point's selection zone, an insert zone (the blue or green dot). Whether that changed.
    fn update_hover(&mut self, p: V) -> bool {
        let on_bar = self.in_tips(p);
        let grip = if on_bar { None } else { self.grip_under(p) };
        let (hint, hover, curve) = if grip.is_some() || on_bar {
            (None, None, None)
        } else {
            match self.hit(p, true) {
                Hit::Extend { at, .. } => (Some(Hint::Extremity(at)), None, None),
                Hit::Curve { obj, at, .. } => (Some(Hint::Curve(at)), None, Some(obj)),
                Hit::Point { pt, .. } => (None, Some(pt), None),
                Hit::Outer => (None, None, None),
            }
        };
        let changed = hint != self.hint || hover != self.hover_pt || curve != self.hover_curve || grip != self.hover_grip;
        self.hint = hint;
        self.hover_pt = hover;
        self.hover_curve = curve;
        self.hover_grip = grip;
        changed
    }

    /// The handles shown or hidden (LWin): what the pointer is over again.
    fn handles_toggled(&mut self) {
        if !self.show_handles && self.lwin.is_none() {
            // Hidden: no handle stays selected (it would keep showing).
            self.sel_handle = None;
        }
        if !self.busy() && matches!(self.ui, Ui::None) && self.batch.is_none() {
            let c = self.cursor;
            self.update_hover(c);
        }
        self.dirty = true;
        self.edit_changed();
    }

    /// An unselected point near enough to `c` to be shown.
    fn points_near(&self, c: V) -> bool {
        let far = self.sz(self.cfg.show_zone + 2.0);
        self.doc.objects.iter().any(|o| o.points.iter().any(|q| !self.sel_set.contains(&q.id) && (q.x - c.x).abs() <= far && (q.y - c.y).abs() <= far))
    }

    fn on_wheel(&mut self, notches: f64) {
        if self.mag.on && (self.held.contains(&vk::F2) || self.held.contains(&vk::F3)) {
            return self.magnifier_wheel(self.held.contains(&vk::F2), notches);
        }
        if self.mag.on && self.held.contains(&vk::F4) {
            return self.effects.push(Effect::SlowMouse(notches));
        }
        if let Some(r) = self.batch {
            if !self.busy() || matches!(self.gesture, Gesture::Batch { .. }) {
                let s = self.scale;
                self.batch = Some((r * 1.12f64.powf(notches)).clamp(6.0 * s, 600.0 * s));
                self.dirty = true;
                if self.busy() {
                    let c = self.cursor;
                    self.gesture_move(c);
                }
                return;
            }
        }
        if let Some(m) = self.wheel_mode {
            if self.wheel_modes_apply() {
                if let Some((k, used)) = self.mode_key.as_mut() {
                    if self.held.contains(k) {
                        *used = true;
                    }
                }
                self.wheel_apply(m, notches);
                return;
            }
        }
        if let Some((_, used)) = self.lwin.as_mut() {
            *used = true;
        }
        if matches!(self.gesture, Gesture::None) && matches!(self.ui, Ui::None) && !self.sel_ticks.is_empty() && !self.held.contains(&vk::TAB) {
            self.wheel_ticks(notches);
            return;
        }
        let curv_step = self.cfg.curvature_step;
        let thick_step = 1.0 / (self.cfg.max_thickness - self.cfg.min_thickness);
        let mut again = false;
        let mut bar_moved = false;
        let mut vary_by = None;
        if let Gesture::Simplify { acc, .. } = &mut self.gesture {
            *acc += notches;
            self.simplify_wheel();
            return;
        }
        if let Gesture::Press { main, start, pt, .. } = self.gesture.clone() {
            // A press on a point, the wheel turned before it moved: a drag from now on (one operation).
            self.begin_move(main, start, Some(pt));
        }
        if let Gesture::Insert { pt, obj, far, .. } = self.gesture.clone() {
            // The point just inserted: the wheel sets its curvature (it becomes automatic, its neighbours
            // keeping their far handles).
            let step = self.cfg.curvature_step;
            let now = self.now;
            // Not dragged on yet: automatic from now on, its neighbours keeping their far handles.
            let far = if far.is_none() { self.keep_beside_inserted(obj, pt, None) } else { far };
            if let Gesture::Insert { far: f, .. } = &mut self.gesture {
                *f = far;
            }
            if let Some(side) = self.one_side() {
                // One side (LAlt: incoming, LWin: outgoing): its handles are set by hand, and stay so as it moves on.
                self.curv_one_side(pt, side, notches);
            } else if let Some(p) = self.point_mut(pt) {
                p.step_curvature(notches * step);
                p.modified = now;
            }
            self.keep_beside_inserted(obj, pt, far);
            if !self.wheel_used.contains(&WheelMode::Curvature) {
                self.wheel_used.push(WheelMode::Curvature);
            }
            if let Some(o) = self.owner(pt) {
                self.touched(o);
            }
            return;
        }
        if let Gesture::Move { from_pt: Some(pt), pts, main, .. } = &self.gesture {
            let (pt, main) = (*pt, *main);
            let ids: Vec<Id> = pts.iter().map(|p| p.0).collect();
            if matches!(main, Main::Btn(Btn::L) | Main::Key(vk::A)) {
                if ids.len() == 1 && self.end_of_open(pt) {
                    // One open object's end dragged: the wheel bends its segment.
                    if let Gesture::Move { notches: n, .. } = &mut self.gesture {
                        *n += notches;
                    }
                    let c = self.cursor;
                    self.gesture_move(c);
                    return;
                }
                // Several points dragged (or one that is not an end): the wheel sets their curvature (LAlt or
                // LWin: one side).
                let (now, step) = (self.now, self.cfg.curvature_step);
                let one = self.one_side();
                for id in &ids {
                    if let Some(side) = one {
                        self.curv_one_side(*id, side, notches);
                    } else if let Some(p) = self.point_mut(*id) {
                        p.step_curvature(notches * step);
                        p.modified = now;
                    }
                }
                if !self.wheel_used.contains(&WheelMode::Curvature) {
                    self.wheel_used.push(WheelMode::Curvature);
                }
                for o in self.owners_of(&ids) {
                    self.touched(o);
                }
                self.dirty = true;
                return;
            }
        }
        match &mut self.gesture {
            Gesture::Extend { notches: n, .. } | Gesture::New { notches: n, .. } | Gesture::Arrow { notches: n, .. } => {
                *n += notches;
                again = true;
            }

            Gesture::Rect { sides, .. } if self.held.contains(&vk::V) => {
                // V held: how many points (3 a triangle ... 12).
                let n = (*sides as f64 + notches.signum() * notches.abs().round().max(1.0)).clamp(3.0, 12.0) as usize;
                *sides = n;
                again = true;
            }
            Gesture::Rect { round, even, curv, .. } => {
                // A rectangle is rounded or curved, never both. LAlt: the horizontal sides only, LWin: the
                // vertical ones (the corners go free).
                *curv = 0.0;
                let alt = self.held.contains(&vk::LALT) || self.held.contains(&vk::ALT);
                if alt || self.lwin.is_some() {
                    let k = if alt { 0 } else { 1 };
                    round[k] = (round[k] + notches * curv_step).clamp(0.0, 1.0);
                    *even = false;
                } else {
                    for r in round.iter_mut() {
                        *r = (*r + notches * curv_step).clamp(0.0, 1.0);
                    }
                }
                again = true;
            }
            Gesture::Popup { bar, .. } => {
                bar.pending = None;
                let step = if bar.kind == BarKind::Thickness { thick_step } else { 1.0 / 30.0 };
                bar.f = (bar.f + notches * step).clamp(bar.lo, bar.hi);
                // The pointer's own (unheld) height follows, so moving on from here starts here.
                let y = bar.top + (1.0 - bar.f) * bar.h;
                self.cursor = v(self.cursor.x, y);
                bar_moved = true;
            }
            Gesture::None => {
                if let Ui::Recent(m) = &mut self.ui {
                    // The recent files scroll, three rows a notch.
                    let s = (m.scroll - notches * 3.0 * m.row_h).clamp(0.0, m.max_scroll);
                    if s != m.scroll {
                        m.scroll = s;
                        self.dirty = true;
                    }
                } else if let Ui::Defaults(p) = &self.ui {
                    if in_rect(p.rect, self.cursor) {
                        vary_by = Some(notches * 0.05);
                    }
                } else if self.held.contains(&vk::TAB) && matches!(self.ui, Ui::None) {
                    if notches > 0.0 { self.grow_selection() } else { self.shrink_selection() }
                } else if self.cheat && self.cheat_rect.is_some_and(|r| in_rect(r, self.cursor)) {
                    // The cheat sheet scrolls under the pointer.
                    let s = (self.cheat_scroll - notches * 60.0 * self.scale).clamp(0.0, self.cheat_max_scroll.max(0.0));
                    if s != self.cheat_scroll {
                        self.cheat_scroll = s;
                        self.edit_changed();
                    }
                }
            }
            _ => {}
        }
        if again {
            let c = self.cursor;
            self.gesture_move(c);
        }
        if bar_moved {
            self.apply_bar();
            self.dirty = true;
        }
        if let Some(d) = vary_by {
            let v = (self.defaults.vary + d).clamp(0.0, 1.0);
            self.set_vary(v);
        }
    }

    /// The gestures whose wheel 1, 2, 3, E and R can switch: a new line, arrow or rectangle being
    /// drawn (all of it), points pressed or dragged (the selected ones).
    fn wheel_modes_apply(&self) -> bool {
        matches!(self.gesture, Gesture::New { .. } | Gesture::Arrow { .. } | Gesture::Rect { .. } | Gesture::Press { .. } | Gesture::Move { .. } | Gesture::Extend { .. } | Gesture::Insert { .. })
    }

    /// The gestures 4 can switch corners in: as for the wheel's jobs.
    fn even_applies(&self) -> bool {
        self.wheel_modes_apply()
    }

    /// The objects the points belong to, each once, in the points' order.
    fn owners_of(&self, pts: &[Id]) -> Vec<Id> {
        let mut objs: Vec<Id> = Vec::new();
        for id in pts {
            if let Some(o) = self.owner(*id) {
                if !objs.contains(&o) {
                    objs.push(o);
                }
            }
        }
        objs
    }

    /// 4 during a gesture: a new object's corners switch between free and even (all its points, and
    /// those it gets later); points pressed, dragged, extended or inserted: the selected points'.
    fn toggle_even_gesture(&mut self) {
        if let Gesture::Press { main, start, pt, .. } = self.gesture.clone() {
            // Points pressed but not dragged yet: a drag from now on, so the change is one operation.
            self.begin_move(main, start, Some(pt));
        }
        self.even_used = true;
        let all = |o: Option<&Object>| -> Vec<Id> { o.map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default() };
        let (pts, forced): (Vec<Id>, Option<bool>) = match &mut self.gesture {
            Gesture::Rect { even, obj, .. } | Gesture::Arrow { even, obj, .. } => {
                *even = !*even;
                (all(obj.and_then(|id| self.doc.get(id))), Some(*even))
            }
            Gesture::New { obj, .. } => (all(self.doc.get(*obj)), None),
            _ => (self.sel.clone(), None),
        };
        let to = forced.unwrap_or_else(|| !pts.iter().all(|id| self.point(*id).is_some_and(|p| p.even)));
        let now = self.now;
        for id in &pts {
            if let Some(p) = self.point_mut(*id) {
                p.even = to;
                p.modified = now;
            }
        }
        for o in self.owners_of(&pts) {
            self.touched(o);
            self.add_dynamic(o);
        }
        self.toast(if to { "Even roundness: both sides of a corner round alike (2 again: free)" } else { "Free roundness: each side of a corner rounds by itself (2 again: even)" }, 1600);
        let c = self.cursor;
        self.gesture_move(c);
        self.dirty = true;
    }

    /// 1, 2, 3, E or R pressed during such a gesture: the wheel does that key's job now; the same key
    /// again: back to the usual. Held while the wheel turns: only for as long as it is held.
    fn switch_wheel_mode(&mut self, k: u16, m: WheelMode) {
        self.mode_key = Some((k, false));
        if self.wheel_mode == Some(m) {
            self.wheel_mode = None;
            self.toast("Wheel: back to the usual", 900);
            return;
        }
        self.wheel_mode = Some(m);
        let creating = self.creating();
        let key = match k {
            vk::K1 => "1",
            vk::K2 => "2",
            vk::K3 => "3",
            vk::K4 => "4",
            vk::E => "E",
            _ => "R",
        };
        let what = match (m, creating) {
            (WheelMode::Hue, false) => "the hue of the selected points' objects".to_string(),
            (_, true) => format!("the new object's {}", m.word()),
            (_, false) => format!("the selected points' {}", m.word()),
        };
        let again = if m == WheelMode::Roundness { "even / free" } else { "back" };
        self.toast(format!("Wheel: {what} ({key} again: {again})"), 1600);
    }

    /// The wheel in one of 1, 2, 3, E and R's jobs.
    fn wheel_apply(&mut self, m: WheelMode, notches: f64) {
        if !self.wheel_used.contains(&m) {
            self.wheel_used.push(m);
        }
        // Points pressed but not dragged yet: a drag from now on, so the change is one operation.
        if let Gesture::Press { main, start, pt, .. } = self.gesture.clone() {
            self.begin_move(main, start, Some(pt));
        }
        let now = self.now;
        let (tmin, tmax) = (self.sz(self.cfg.min_thickness), self.sz(self.cfg.max_thickness));
        let kt = self.cfg.thickness_factor.powf(notches);
        let dh = self.cfg.hue_step * notches;
        let step = self.cfg.curvature_step;
        let locked = self.color_locked;
        let all = |o: Option<&Object>| -> Vec<Id> { o.map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default() };
        let (pts, objs): (Vec<Id>, Vec<Id>) = match &self.gesture {
            Gesture::New { obj, .. } => (all(self.doc.get(*obj)), vec![*obj]),
            Gesture::Arrow { obj: Some(id), .. } | Gesture::Rect { obj: Some(id), .. } => (all(self.doc.get(*id)), vec![*id]),
            Gesture::Move { pts, .. } => {
                let ids: Vec<Id> = pts.iter().map(|p| p.0).collect();
                let objs = self.owners_of(&ids);
                (ids, objs)
            }
            // A point being extended or inserted: the selected points (the new one among them).
            Gesture::Extend { .. } | Gesture::Insert { .. } => {
                let ids = self.sel.clone();
                let objs = self.owners_of(&ids);
                (ids, objs)
            }
            _ => (Vec::new(), Vec::new()),
        };
        match m {
            WheelMode::Curvature => {
                if let Gesture::Rect { curv, round, .. } = &mut self.gesture {
                    // A rectangle's corners all follow the gesture's curvature (its own wheel's job); curved,
                    // they are not rounded.
                    *curv = model::step_curvature(*curv, notches * step);
                    *round = [0.0; 2];
                } else {
                    let one = self.one_side();
                    for id in &pts {
                        if let Some(side) = one {
                            self.curv_one_side(*id, side, notches);
                        } else if let Some(p) = self.point_mut(*id) {
                            p.step_curvature(notches * step);
                            p.modified = now;
                        }
                    }
                }
            }
            WheelMode::Roundness => {
                let one = self.one_side();
                if let Gesture::Rect { round, even, curv, .. } = &mut self.gesture {
                    *curv = 0.0;
                    if let Some(k) = one {
                        round[k] = (round[k] + notches * step).clamp(0.0, 1.0);
                        *even = false;
                    } else {
                        for r in round.iter_mut() {
                            *r = (*r + notches * step).clamp(0.0, 1.0);
                        }
                    }
                } else {
                    for id in &pts {
                        if let Some(side) = one {
                            self.round_one_side(*id, side, notches);
                        } else {
                            let f = (self.round_fraction(*id) + notches * step).clamp(0.0, 1.0);
                            self.set_round_fraction(*id, f);
                        }
                    }
                }
            }
            WheelMode::Thickness => {
                for id in &pts {
                    if let Some(p) = self.point_mut(*id) {
                        p.thickness = (p.thickness * kt).clamp(tmin, tmax);
                        p.modified = now;
                    }
                }
            }
            WheelMode::Hue => {
                for id in &objs {
                    if let Some(o) = self.doc.get_mut(*id) {
                        o.color = hue_shifted(o.color, dh, locked);
                        o.modified = now;
                    }
                }
            }
            WheelMode::Scale => {
                let k = self.cfg.scale_factor.powf(notches);
                self.transform_gesture(k, 0.0);
            }
            WheelMode::Rotate => {
                // Wheel up turns counterclockwise, as the R bar does (y grows downwards on a screen).
                let a = -(self.cfg.rotate_degrees * notches).to_radians();
                self.transform_gesture(1.0, a);
            }
        }
        if matches!(m, WheelMode::Scale | WheelMode::Rotate) {
            let ids = objs.clone();
            self.nudge_on_screen(&ids);
        }
        for id in objs {
            self.touched(id);
            self.add_dynamic(id);
        }
        let c = self.cursor;
        self.gesture_move(c);
        self.dirty = true;
    }

    /// Size (`k`) and turn (`angle`, radians) for the wheel's E and R jobs: a new line or arrow about
    /// its middle, with the pointer put on its tip (it goes on from there); a new rectangle about its
    /// centre; dragged points about their own centre.
    fn transform_gesture(&mut self, k: f64, angle: f64) {
        let tf = |c: V, p: V| c + (p - c).rotate(angle) * k;
        // The selected points about their centre; the one the pointer drags is put under the pointer.
        let sel_pts: Vec<(Id, V)> = self.sel.iter().filter_map(|id| self.point(*id).map(|p| (*id, p.p()))).collect();
        let sel_c = if sel_pts.is_empty() { v(0.0, 0.0) } else { sel_pts.iter().fold(v(0.0, 0.0), |a, p| a + p.1) * (1.0 / sel_pts.len() as f64) };
        match self.gesture.clone() {
            Gesture::Rect { main, square, from_centre, start, round, curv, obj, k: k0, angle: a0, even, sides, grab } => {
                self.gesture = Gesture::Rect { main, square, from_centre, start, round, curv, obj, k: (k0 * k).clamp(0.02, 50.0), angle: a0 + angle, even, sides, grab };
            }
            Gesture::Extend { main, obj, at_start, new_pt, mid, notches, .. } => {
                if sel_pts.len() < 2 {
                    return;
                }
                let mut tip = None;
                for (id, p) in &sel_pts {
                    let q = tf(sel_c, *p);
                    if *id == new_pt { tip = Some(q) } else { self.set_point(*id, q) }
                }
                // The end the line grows from, wherever it is now (past the bend's middle point, if any).
                let skip = 1 + mid.is_some() as usize;
                let anchor = self.doc.get(obj).and_then(|o| {
                    let i = o.index_of(new_pt)?;
                    let j = if at_start { i + skip } else { i.checked_sub(skip)? };
                    o.points.get(j).map(|p| p.p())
                });
                let Some(anchor) = anchor else { return };
                self.gesture = Gesture::Extend { main, obj, at_start, anchor, new_pt, mid, notches };
                if let Some(t) = tip {
                    self.put_pointer(t);
                }
            }
            Gesture::Insert { main, obj, pt, .. } => {
                if sel_pts.len() < 2 {
                    return;
                }
                let mut tip = None;
                for (id, p) in &sel_pts {
                    let q = tf(sel_c, *p);
                    if *id == pt { tip = Some(q) } else { self.set_point(*id, q) }
                }
                if let Some(t) = tip {
                    self.gesture = Gesture::Insert { main, obj, pt, origin: t, start: t, far: None };
                    self.put_pointer(t);
                }
            }
            Gesture::New { main, obj, start, end: Some(e), mid, notches } => {
                let Some(tip) = self.point(e).map(|p| p.p()) else { return };
                let c = (start + tip) * 0.5;
                let (s2, t2) = (tf(c, start), tf(c, tip));
                if let Some(first) = self.doc.get(obj).and_then(|o| o.points.first()).map(|p| p.id) {
                    self.set_point(first, s2);
                }
                self.gesture = Gesture::New { main, obj, start: s2, end: Some(e), mid, notches };
                self.put_pointer(t2);
            }
            Gesture::Arrow { main, start, obj: Some(id), notches, even } => {
                let ids: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|x| x.id).collect()).unwrap_or_default();
                if ids.len() != 3 {
                    return;
                }
                let Some(tip) = self.point(ids[2]).map(|p| p.p()) else { return };
                let c = (start + tip) * 0.5;
                let (s2, t2) = (tf(c, start), tf(c, tip));
                self.set_point(ids[0], s2);
                self.gesture = Gesture::Arrow { main, start: s2, obj: Some(id), notches, even };
                self.put_pointer(t2);
            }
            Gesture::Move { main, start, pts, t0, path, from_pt, whole, notches, mid } => {
                if pts.is_empty() {
                    return;
                }
                let c = pts.iter().fold(v(0.0, 0.0), |a, p| a + p.1) * (1.0 / pts.len() as f64);
                let pts = pts.into_iter().map(|(id, p)| (id, tf(c, p))).collect();
                self.gesture = Gesture::Move { main, start, pts, t0, path, from_pt, whole, notches, mid };
            }
            _ => {}
        }
    }

    /// Puts the pointer at `p` (a new line's tip moved by the wheel): it goes on from there.
    fn put_pointer(&mut self, p: V) {
        let w = (p.x.round() as i32, p.y.round() as i32);
        self.cursor = v(w.0 as f64, w.1 as f64);
        self.input_pos = self.cursor;
        if self.space_move.is_some() {
            self.space_move = Some(self.cursor);
        }
        self.effects.push(Effect::Warp(w.0, w.1));
    }

    /// What the wheel's jobs (and 4) did during the gesture, for its note: " (wheel: thickness, turn;
    /// corners switched)".
    fn wheel_note(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.wheel_used.is_empty() {
            let w: Vec<&str> = self.wheel_used.iter().map(|m| m.word()).collect();
            parts.push(format!("wheel: {}", w.join(", ")));
        }
        if self.even_used {
            parts.push("even / free switched".into());
        }
        if parts.is_empty() { String::new() } else { format!(" ({})", parts.join("; ")) }
    }

    fn on_char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        match &mut self.ui {
            Ui::Text(t) => {
                t.line.put(c.encode_utf8(&mut [0; 4]));
                self.dirty = true;
            }
            Ui::Color(p) => {
                if let Some((_, _, line)) = &mut p.editing {
                    if c.is_ascii_digit() || c == '.' {
                        line.put(c.encode_utf8(&mut [0; 4]));
                        self.dirty = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// What is written in now: a text field, or the number of a color.
    fn written(&mut self) -> Option<&mut Written> {
        match &mut self.ui {
            Ui::Text(t) => Some(&mut t.line),
            Ui::Color(p) => p.editing.as_mut().map(|e| &mut e.2),
            _ => None,
        }
    }

    fn text_key(&mut self, k: u16) {
        let (ctrl, shift) = (self.ctrl() && !self.alt(), self.shift());
        match (&mut self.ui, k) {
            (Ui::Color(p), vk::ENTER | vk::TAB) => {
                if let Some((col, i, line)) = p.editing.take() {
                    if let Ok(x) = line.text.parse::<f64>() {
                        self.set_color_part(col, i, x, true);
                    }
                    self.dirty = true;
                }
                return;
            }
            // A comment's new line.
            (Ui::Text(t), vk::ENTER) if shift && matches!(t.target, RenameTarget::Comment(_)) => {
                t.line.put("\n");
                self.fit_text_field();
                self.dirty = true;
                return;
            }
            (Ui::Text(_), vk::ENTER) => {
                self.finish_text(true);
                return;
            }
            _ => {}
        }
        match self.written().map_or(Did::Nothing, |w| w.key(k, ctrl, shift)) {
            Did::Nothing => return,
            Did::Copied(s) => self.effects.push(Effect::CopyText(s)),
            Did::Paste => self.effects.push(Effect::PasteText),
            _ => {}
        }
        self.fit_text_field();
        self.dirty = true;
    }

    /// Writes this in the text field that is open, in place of what is selected there.
    pub fn put_text(&mut self, s: &str) {
        let (lines, number) = (matches!(&self.ui, Ui::Text(t) if matches!(t.target, RenameTarget::Comment(_))), matches!(self.ui, Ui::Color(_)));
        let s = s.replace("\r\n", "\n");
        let s: String = s.trim_end_matches('\n').chars().map(|c| if c == '\n' && !lines || c == '\t' { ' ' } else { c }).filter(|c| (!c.is_control() || *c == '\n') && (!number || c.is_ascii_digit() || *c == '.')).collect();
        if let Some(w) = self.written() {
            w.put(&s);
            self.fit_text_field();
            self.dirty = true;
        }
    }

    /// What is selected in the text field that is open.
    pub fn picked_text(&mut self, cut: bool) -> Option<String> {
        let w = self.written()?;
        match w.key(if cut { vk::X } else { vk::C }, true, false) {
            Did::Copied(s) => {
                self.dirty = true;
                Some(s)
            }
            _ => None,
        }
    }

    /// The character of the open text field that is at the pointer.
    fn text_at_pointer(&self) -> Option<usize> {
        let (Ui::Text(t), Some(wide)) = (&self.ui, &self.wide) else { return None };
        let at = (self.cursor - v(t.rect[0], t.rect[1])) * (1.0 / self.scale);
        Some(t.line.at(((at.y - 35.0) / 20.0).max(0.0) as usize, at.x - 18.0, &|s| wide(s)))
    }

    /// The button goes down in the text field: the caret goes there, twice selects a word, three times everything.
    fn text_down(&mut self) {
        let Some(at) = self.text_at_pointer() else { return };
        let near = |p: V| p.dist(self.cursor) < 4.0 * self.scale;
        let n = self.text_press.filter(|(t, _, p, _)| self.now - t < 500 && near(*p)).map_or(1, |p| p.1 + 1);
        self.text_press = Some((self.now, n, self.cursor, n == 1));
        let shift = self.shift();
        if let Some(w) = self.written() {
            match n {
                1 => w.go(at, shift),
                2 => w.word_at(at),
                _ => {
                    w.key(vk::A, true, false);
                }
            }
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------------ main keys

    fn main_down(&mut self, m: Main) {
        self.space_at = None;
        if self.busy() {
            if self.creating() {
                self.creating_down(m);
            } else if matches!(&self.gesture, Gesture::Popup { bar, .. } if bar.sticky) {
                self.popup_key(m);
            }
            return;
        }
        if matches!(m, Main::Btn(_)) {
            self.vkc0_alone = false;
            if let Some((_, used)) = self.lwin.as_mut() {
                *used = true;
            }
            if self.in_tips(self.cursor) {
                // The tips bar: "More on cheat sheet" opens the cheat sheet; nothing else is done there.
                if m == Main::Btn(Btn::L) && self.tips_more.is_some_and(|r| self.cursor.x >= r[0] && self.cursor.x < r[2] && self.cursor.y >= r[1] && self.cursor.y < r[3]) {
                    self.toggle_cheat();
                }
                return;
            }
        }
        let c = self.combo_now();
        let (l, mouse) = logical(m);
        // Undo and redo work everywhere.
        if c.ctrl && !mouse && (l == L::Z || l == L::Y) {
            if l == L::Y || c.shift { self.redo() } else { self.undo() }
            return;
        }
        match &self.ui {
            Ui::Align(_) => return self.align_menu_down(m),
            Ui::Context(_) => return self.context_down(m),
            Ui::Color(_) => return self.color_down(m),
            Ui::Defaults(_) => return self.defaults_down(m),
            Ui::Recent(_) => return self.recent_down(m),
            Ui::Text(_) => {
                if m == Main::Btn(Btn::L) {
                    let inside = matches!(&self.ui, Ui::Text(t) if in_rect(t.rect, self.cursor));
                    if inside { self.text_down() } else { self.finish_text(true) }
                }
                return;
            }
            Ui::None => {}
        }
        self.combo = c;
        if self.batch.is_some() {
            return self.batch_down(m, l, c);
        }
        let p = self.cursor;
        if m == Main::Btn(Btn::R) {
            if self.lwin.is_some() {
                // LWin+Rmouse, wherever it is: the selected points sharp, their handles aligned.
                self.sharpen_selected();
                return;
            }
            // RButton: a quick click brings the context menu (a drag: nothing yet; later, the canvas pans).
            self.gesture = Gesture::RClick { main: m, start: p, t0: self.now };
            return;
        }
        if c.ctrl {
            match (l, mouse) {
                (L::A, false) => self.select_all(),
                (L::A, true) if self.grip_under(p).is_some() => {
                    // On a tick: dragged, both sides alike (even); on a handle's tip: held to the X or Y axis.
                    if let Some(g) = self.grip_under(p) {
                        self.press_grip(m, g);
                    }
                }
                (L::A, true) => match self.hit(p, true) {
                    // Ctrl+LButton: the point in or out of the selection; in an insert zone, a sharp new point.
                    Hit::Point { pt, .. } => {
                        if self.sel_set.contains(&pt) { self.deselect(pt) } else { self.select_add(pt, true) }
                    }
                    Hit::Extend { obj, at_start, at } => self.begin_extend(m, obj, at_start, at, Some(0.0)),
                    Hit::Curve { obj, edge, at } => self.begin_insert(m, obj, edge, at, Some(0.0)),
                    Hit::Outer => {
                        // Elsewhere: a new line held to the X or Y axis while Ctrl is held (let go: free).
                        self.begin_new(m, p);
                        self.combo.ctrl = false;
                    }
                },
                (L::C, false) => {
                    if self.copy() {
                        self.effects.push(Effect::Copied);
                    }
                }
                // Ctrl+Shift+V: the copied objects where they were, on top.
                (L::V, false) if c.shift => self.paste_at(true),
                (L::V, false) => self.effects.push(Effect::Paste),
                // Ctrl+F: close keeping the points where they are (the curve moves in).
                (L::F, false) => self.close_or_join(true),
                // Ctrl+S / Ctrl+D: a square / rectangle (Ctrl let go and pressed again holds its scaling to an axis).
                (L::S, false) => self.begin_rect(m, true, !c.space != self.defaults.s_flip),
                (L::D, false) => self.begin_rect(m, false, !c.space != self.defaults.d_flip),
                _ => {}
            }
            return;
        }
        if c.alt {
            match l {
                L::T => self.cut_links(),
                // Alt+LButton on a handle's tip: it moves alone (the handles break), as with LWin.
                L::A if mouse && matches!(self.grip_under(p), Some(Grip::Handle { .. })) => {
                    if let Some(g) = self.grip_under(p) {
                        self.press_grip(m, g);
                    }
                }
                // Alt+A / Alt+LButton: on a point, only it; elsewhere, nothing.
                L::A => match self.hit(p, false) {
                    Hit::Point { pt, .. } => self.select_only(&[pt], Some(pt)),
                    _ => self.deselect_all(),
                },
                L::Q => self.deselect_other_objects(),
                L::X => {
                    // On a rounded corner: it becomes its two ticks as points (the curve stays).
                    if let Hit::Point { pt, .. } = self.hit(p, false) {
                        if self.point(pt).is_some_and(|q| q.round != [0.0, 0.0]) {
                            self.bake_under(pt, None);
                            return;
                        }
                    }
                    self.begin_delete(m, DelMode::Dissolve)
                }
                _ => {}
            }
            return;
        }
        if c.vkc0 {
            match l {
                L::K1 => self.copy_from_active("curvature"),
                L::K2 => self.copy_from_active("roundness"),
                L::K3 => self.copy_from_active("thickness"),
                L::K4 => self.copy_from_active("colour"),
                _ if m == Main::Key(vk::H) => self.hide_points(),
                _ => {}
            }
            return;
        }
        if c.tab && !c.space {
            match (l, m) {
                (L::K1, _) => self.layer(true),
                (L::K2, _) => self.layer(false),
                (L::R, _) => self.begin_popup(m, BarKind::Rotate, true),
                (L::E, _) => self.begin_popup(m, BarKind::Scale, true),
                (L::X, Main::Btn(Btn::M)) => self.select_whole_objects(),
                (L::A, _) => self.select_nearest_object(p),
                (L::N, _) => self.toggle_names(),
                (L::Y, _) => self.invert_selection(),
                (L::C, _) => self.toggle_comments(),
                (_, Main::Key(vk::H)) => self.toggle_draw_points(),
                (L::T, _) => {
                    self.parent_lines = !self.parent_lines;
                    self.edit_changed();
                    self.toast(if self.parent_lines { "Parent links show (Tab+T: hide)" } else { "Parent links hidden (Tab+T: show)" }, 1400);
                }
                _ => {}
            }
            return;
        }
        if c.space {
            match l {
                L::A => self.begin_new(m, p),
                L::Z => self.toggle_arrow(),
                L::X => self.begin_delete(m, DelMode::Segments),
                L::S => self.begin_rect(m, true, self.defaults.s_flip),
                L::D => self.begin_rect(m, false, self.defaults.d_flip),
                L::G => self.begin_clip(m, self.defaults.d_flip),
                L::N => self.open_menu(MenuKind::Rename, None, self.cursor),
                L::M => self.open_menu(MenuKind::Mirror, None, self.cursor),
                L::C => self.open_comment(),
                _ => {}
            }
            return;
        }
        if c.shift {
            match (l, m) {
                (L::A, Main::Btn(Btn::L)) if matches!(self.grip_under(p), Some(Grip::Tick { .. })) => {
                    // On a tick: dragged, that side alone (the corner goes free).
                    if let Some(g) = self.grip_under(p) {
                        self.press_grip(m, g);
                    }
                }
                (L::A, _) => match self.hit(p, true) {
                    // Shift+LButton: the path from the active point; in an insert zone, a smooth new point.
                    Hit::Point { pt, .. } => self.select_path(pt),
                    Hit::Extend { obj, at_start, at } => self.begin_extend(m, obj, at_start, at, Some(1.0)),
                    Hit::Curve { obj, edge, at } => self.begin_insert(m, obj, edge, at, Some(1.0)),
                    Hit::Outer => {}
                },
                (L::X, Main::Key(vk::X)) => self.begin_simplify(m),
                _ => {}
            }
            return;
        }
        match l {
            L::A => self.press_a(m),
            L::Q => self.begin_free(m),
            L::Z => {
                self.begin_edit();
                // Arrows store no corner setting: free corners (4 while drawing switches them).
                let even = false;
                self.gesture = Gesture::Arrow { main: m, start: p, obj: None, notches: 0.0, even };
            }
            L::D => self.begin_rect(m, false, !self.defaults.d_flip),
            L::S => self.begin_rect(m, true, !self.defaults.s_flip),
            L::X => {
                // On a tick (or with ticks selected): that side's roundness goes.
                if let Some((_, Grip::Tick { pt, side, .. })) = self.grip_at(p) {
                    self.zero_ticks(vec![(pt, side)]);
                } else if !self.sel_ticks.is_empty() && self.sel.is_empty() {
                    let t = self.sel_ticks.clone();
                    self.zero_ticks(t);
                } else {
                    self.begin_delete(m, DelMode::Points);
                }
            }
            L::K1 => self.begin_popup(m, BarKind::Curvature, false),
            L::K2 => self.begin_popup(m, BarKind::Roundness, false),
            L::K3 => self.begin_popup(m, BarKind::Thickness, false),
            L::K4 => self.open_color_panel(),
            L::T => self.parent_to_active(),
            L::G => self.begin_clip(m, !self.defaults.d_flip),
            L::R => self.begin_popup(m, BarKind::Rotate, false),
            L::E => self.begin_popup(m, BarKind::Scale, false),
            L::C => {
                self.batch = Some(self.sz(self.cfg.batch_radius));
                self.hint = None;
                self.hover_pt = None;
                self.toast("Batch: A select · Q deselect · X delete points · Alt dissolve · S delete segments · wheel size · C or Esc leave", 2800);
            }
            L::F => self.close_or_join(false),
            L::N => self.open_rename(false),
            L::Ins => self.open_menu(MenuKind::Rename, None, self.cursor),
            L::F1 => self.toggle_magnifier(),
            // While the magnifier is on, F2 and F3 are its size and zoom, and F4 the speed of the mouse (held with the wheel).
            L::F2 | L::F3 | L::F4 if self.mag.on => {}
            L::F2 => self.open_rename(false),
            L::F3 => self.open_menu(MenuKind::File, None, self.cursor),
            L::F4 => self.open_defaults_panel(None),
            // 2026-12-04: F5 a menu of the looks, F6 a menu of what recordings, the magnifier and snips show.
            L::F5 => self.open_menu(MenuKind::Art, None, self.cursor),
            L::F6 => {
                self.effects.push(Effect::QueryMindoo);
                self.open_menu(MenuKind::Capture, None, self.cursor);
            }
            _ => {}
        }
    }

    fn main_up(&mut self, m: Main) {
        if let (Main::Btn(Btn::L), Some(t)) = (m, &mut self.text_press) {
            t.3 = false;
        }
        if self.gesture.main() == Some(m) {
            if self.creating() {
                // Creating stays on when its key or button goes up: an Lmouse click ends it.
                return;
            }
            let (now, still) = (self.now, 4.0 * self.scale);
            let mut tapped = None;
            if let Gesture::Popup { bar, .. } = &mut self.gesture {
                if bar.sticky {
                    return;
                }
                if matches!(m, Main::Key(_)) && now - bar.t0 < HOLD_MS && (bar.f - bar.f0).abs() * bar.h < still {
                    // Tapped (let go soon, nothing changed yet): the bar stays, following the pointer, until a
                    // click confirms it.
                    bar.sticky = true;
                    bar.pending = None;
                    tapped = Some(bar.kind);
                }
            }
            if let Some(kind) = tapped {
                let again = match kind {
                    BarKind::Roundness => "2 again: even / free",
                    BarKind::Scale => "E again: X only, again Y only; Ctrl: X or Y as you move",
                    _ => "the same key again: done",
                };
                self.toast(format!("Move up / down, click to confirm ({again}; Esc cancels)"), 1600);
                self.dirty = true;
                return;
            }
            self.finish_gesture();
        }
    }

    /// A key or button with a sticky bar up: a click (or Enter) confirms it; its own key again: 2 switches
    /// even / free, E holds the scaling to X, then Y, then both; 1, 3, R confirm.
    fn popup_key(&mut self, m: Main) {
        let Gesture::Popup { main, bar } = &self.gesture else { return };
        let (main, kind) = (*main, bar.kind);
        match m {
            Main::Btn(_) | Main::Key(vk::ENTER) => self.finish_gesture(),
            k if k == main => match kind {
                BarKind::Roundness => self.bar_even_toggle(),
                BarKind::Scale => self.bar_axis_cycle(),
                _ => self.finish_gesture(),
            },
            _ => {}
        }
    }

    /// 2 again with its bar sticky: the corners switch between even and free (all even when one was free).
    fn bar_even_toggle(&mut self) {
        let Gesture::Popup { bar, .. } = &self.gesture else { return };
        let ids: Vec<Id> = bar.pts.iter().map(|p| p.0).collect();
        let to = !ids.iter().all(|id| self.point(*id).is_some_and(|p| p.even));
        let now = self.now;
        for id in &ids {
            if let Some(p) = self.point_mut(*id) {
                p.even = to;
                p.modified = now;
            }
        }
        self.apply_bar();
        self.toast(if to { "Even roundness: both sides of a corner alike (2 again: free; click to confirm)" } else { "Free roundness: each side by itself (2 again: even; click to confirm)" }, 1600);
        self.dirty = true;
    }

    /// E again with its bar sticky: the scaling held to X, then to Y, then both ways again.
    fn bar_axis_cycle(&mut self) {
        let Gesture::Popup { bar, .. } = &mut self.gesture else { return };
        bar.axis = match bar.axis {
            None => Some(0),
            Some(0) => Some(1),
            _ => None,
        };
        let msg = match bar.axis {
            Some(0) => "Scaling X only: move left / right (E again: Y only; click to confirm)",
            Some(1) => "Scaling Y only: move up / down (E again: both ways; click to confirm)",
            _ => "Scaling both ways (E again: X only; click to confirm)",
        };
        self.apply_bar();
        self.toast(msg, 1600);
        self.dirty = true;
    }

    /// An object is being created or extended (LButton or A on the empty screen or by an end, S, D, Q, Z):
    /// it goes on until an Lmouse click, whatever keys are let go.
    pub fn creating(&self) -> bool {
        matches!(self.gesture, Gesture::New { .. } | Gesture::Extend { .. } | Gesture::Arrow { .. } | Gesture::Rect { .. } | Gesture::Free { .. })
    }

    /// While creating: Lmouse ends it; D makes a square a rectangle, S a rectangle a square; Tab+H shows or
    /// hides the points and handles.
    fn creating_down(&mut self, m: Main) {
        match m {
            Main::Btn(Btn::L) => self.finish_gesture(),
            Main::Key(vk::H) if self.held.contains(&vk::TAB) => self.toggle_draw_points(),
            Main::Key(vk::G) => {
                // G while drawing a square or rectangle: it ends, and the screen under it becomes its picture.
                if let Gesture::Rect { grab, obj, .. } = &mut self.gesture {
                    *grab = obj.is_some();
                    self.finish_gesture();
                }
            }
            Main::Key(k) if k == vk::S || k == vk::D => {
                let to_square = k == vk::S;
                if let Gesture::Rect { square, .. } = &mut self.gesture {
                    if *square != to_square {
                        *square = to_square;
                        self.toast(if to_square { "A square (D: a rectangle again)" } else { "A rectangle (S: a square again)" }, 1200);
                        let c = self.cursor;
                        self.gesture_move(c);
                    }
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ A / LButton

    fn press_a(&mut self, m: Main) {
        let p = self.cursor;
        // A handle's tip or a tick nearer than the point under the pointer.
        if let Some(g) = self.grip_under(p) {
            self.press_grip(m, g);
            return;
        }
        if self.lwin.is_some() && m == Main::Btn(Btn::L) {
            // LWin+click, wherever it is: the selected points' handles aligned.
            self.align_selected();
            return;
        }
        let hit = self.hit(p, false);
        if let Hit::Point { pt, obj } = hit {
            let mut was = self.sel_set.contains(&pt);
            if self.doc.get(obj).is_some_and(|o| o.sticky) {
                // A sticky object's point (a snip's corner: it scales the snip, its aspect ratio locked): dragged
                // alone, and let go after.
                self.pin_grip = true;
                was = false;
            }
            if !was {
                self.select_only(&[pt], Some(pt));
            }
            self.gesture = Gesture::Press { main: m, pt, was_selected: was, start: p };
            return;
        }
        if self.inside_selected(p).is_some() {
            self.begin_move(m, p, None);
            return;
        }
        if let Some(id) = self.pin_at(p) {
            // A sticky object (a snip): pressed anywhere on it (inside, or on an open one's stroke), it is
            // dragged whole.
            let pts: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|q| q.id).collect()).unwrap_or_default();
            self.select_only(&pts, pts.last().copied());
            self.pin_grip = true;
            // Whole, the points hidden (vkC0+H) too.
            self.begin_move_of(&pts, m, p, None);
            return;
        }
        match self.hit(p, true) {
            Hit::Extend { obj, at_start, at } => self.begin_extend(m, obj, at_start, at, None),
            Hit::Curve { obj, edge, at } => self.begin_insert(m, obj, edge, at, None),
            _ => self.begin_made(m, p),
        }
    }

    /// Drags the selected points; `from_pt`: the drag began on this point, and
    /// the pointer stays on its centre.
    fn begin_move(&mut self, m: Main, start: V, from_pt: Option<Id>) {
        let sel = self.sel.clone();
        self.begin_move_of(&sel, m, start, from_pt);
    }

    fn begin_move_of(&mut self, ids: &[Id], m: Main, start: V, from_pt: Option<Id>) {
        self.begin_edit();
        let pts: Vec<(Id, V)> = ids.iter().filter_map(|id| self.point(*id).map(|p| (*id, p.p()))).collect();
        let objs: Vec<Id> = {
            let mut o: Vec<Id> = pts.iter().filter_map(|(id, _)| self.owner(*id)).collect();
            o.dedup();
            let mut seen = HashSet::new();
            o.retain(|x| seen.insert(*x));
            o
        };
        self.set_dynamic(objs);
        self.move_range = self.range_for(&pts);
        self.gesture = Gesture::Move { main: m, start, pts, t0: self.now, path: vec![[start.x, start.y, 0.0]], from_pt, whole: None, notches: 0.0, mid: None };
    }

    /// Space held and the pointer moved: the object whose curve (or lone
    /// point) is nearest where Space went down moves whole, whatever is selected.
    fn begin_object_drag(&mut self, at: V) {
        let Some(id) = self.nearest_object(at) else { return };
        self.begin_edit();
        let pts: Vec<(Id, V)> = self.doc.get(id).map(|o| o.points.iter().map(|p| (p.id, p.p())).collect()).unwrap_or_default();
        self.set_dynamic(vec![id]);
        self.move_range = self.range_for(&pts);
        self.gesture = Gesture::Move { main: Main::Key(vk::SPACE), start: at, pts, t0: self.now, path: vec![[at.x, at.y, 0.0]], from_pt: None, whole: Some(id), notches: 0.0, mid: None };
    }

    /// The object whose curve (or lone point) is nearest `at`, however far.
    fn nearest_object(&mut self, at: V) -> Option<Id> {
        self.prepare();
        let mut best: Option<(f64, Id)> = None;
        for o in self.doc.objects.iter().rev() {
            if self.out_of_reach(o) {
                continue;
            }
            // Its box first: an object whose box is further than the best distance so far cannot win.
            if let (Some(g), Some((bd, _))) = (self.geo.get(&o.id), best) {
                let b = g.bbox;
                let dx = (b[0] - at.x).max(at.x - b[2]).max(0.0);
                let dy = (b[1] - at.y).max(at.y - b[3]).max(0.0);
                if dx.hypot(dy) > bd {
                    continue;
                }
            }
            let d = match self.geo.get(&o.id) {
                Some(g) if o.points.len() >= 2 => geom::nearest_on(&g.samples, at, o.is_closed_shape()).0,
                _ => o.points.iter().map(|p| p.p().dist(at)).fold(f64::MAX, f64::min),
            };
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, o.id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// Tab+LButton (Tab+A): every point of the object nearest the pointer, and nothing else; the
    /// point nearest the pointer is the active one.
    fn select_nearest_object(&mut self, at: V) {
        let Some(id) = self.nearest_object(at) else { return };
        let Some(o) = self.doc.get(id) else { return };
        let pts: Vec<Id> = o.points.iter().map(|p| p.id).collect();
        let act = o.points.iter().filter(|p| !self.hidden.contains(&p.id)).min_by(|a, b| a.p().dist(at).total_cmp(&b.p().dist(at))).map(|p| p.id);
        self.select_only(&pts, act);
    }

    /// Extends an open object from an end. `curv`: the curvature of the new point and of the end it
    /// grows from (a middle point now): Ctrl 0, Shift 1; None: the curvature of the point before
    /// that end, so the line goes on as it was (a lone point: its own).
    fn begin_extend(&mut self, m: Main, obj: Id, at_start: bool, anchor: V, curv: Option<f64>) {
        self.begin_edit();
        let Some(o) = self.doc.get(obj) else { return };
        let n = o.points.len();
        let end = if at_start { 0 } else { n - 1 };
        let inner = if at_start { 1 } else { n.saturating_sub(2) };
        let (thick, even, own) = (o.points[end].thickness, o.points[end].even, o.points[end].curvature);
        let c = curv.unwrap_or(if n >= 2 { o.points[inner].curvature } else { own });
        let np = self.new_point(self.cursor, thick, c, even);
        let id = np.id;
        let now = self.now;
        if let Some(o) = self.doc.get_mut(obj) {
            if o.points.len() >= 2 {
                let src = if at_start { &mut o.points[0] } else { o.points.last_mut().unwrap() };
                src.curvature = c;
                src.modified = now;
            }
            if at_start { o.points.insert(0, np) } else { o.points.push(np) }
        }
        self.touched(obj);
        self.set_dynamic(vec![obj]);
        // The selection stays: the new point joins it, active.
        self.select_add(id, true);
        self.gesture = Gesture::Extend { main: m, obj, at_start, anchor, new_pt: id, mid: None, notches: 0.0 };
        let c = self.cursor;
        self.gesture_move(c);
    }

    /// Inserts a point on a curve (the green dot): the curve is split there exactly, so nothing of it
    /// changes, and the new point sits on it. On a rounded corner's arc the corner first becomes its arc's two
    /// points (the corner point goes). `curv`: Ctrl 0 (the new point sharp), Shift 1 (smooth, automatic).
    /// Dragged on, the new point becomes automatic and the points beside it keep their far handles, so
    /// nothing beyond them changes. The pointer is put on it.
    fn begin_insert(&mut self, m: Main, obj: Id, edge: usize, at: V, curv: Option<f64>) {
        self.begin_edit();
        let Some(o) = self.doc.get(obj).cloned() else { return };
        let closed = o.is_closed_shape();
        let now = self.now;
        let mut g = o.gpts();
        let mut pts = o.points.clone();
        let mut edge = edge;
        if let Some(c) = geom::corner_at(&g, closed, at, self.sz(2.0)) {
            if let Some((b, si)) = geom::bake(&g, closed, c) {
                pts.remove(c);
                for k in 0..2 {
                    let mut p = Point::at(self.doc.ids.point(), b[si + k].p, b[si + k].thick, b[si + k].curv, now);
                    p.even = b[si + k].even;
                    pts.insert(si + k, p);
                }
                for (p, gp) in pts.iter_mut().zip(&b) {
                    p.take(gp);
                }
                g = b;
                edge = si;
            }
        }
        let Some((mut after, k)) = geom::split(&g, closed, edge, at) else {
            self.snap = None;
            return;
        };
        let far = curv.map(|c| {
            let far = geom::far_handles(&after, closed, k);
            after[k].curv = if c <= 0.0 { 0.0 } else { 1.0 };
            geom::keep_beside(&mut after, closed, k, far);
            far
        });
        let place = after[k].p;
        let np = self.new_point(place, after[k].thick, after[k].curv, after[k].even);
        let id = np.id;
        pts.insert(k, np);
        for (p, gp) in pts.iter_mut().zip(&after) {
            if p.gpt() != *gp {
                p.take(gp);
                p.modified = now;
            }
        }
        if let Some(o) = self.doc.get_mut(obj) {
            o.points = pts;
            o.modified = now;
        }
        self.touched(obj);
        self.set_dynamic(vec![obj]);
        self.select_only(&[id], Some(id));
        self.put_pointer(place);
        let c = self.cursor;
        self.gesture = Gesture::Insert { main: m, obj, pt: id, origin: place, start: c, far };
    }

    /// The point just inserted (`pt` of `obj`): the points beside it keeping `far` (their far handles; None:
    /// the ones they have now, which are returned, and the point becomes automatic; given, the point keeps
    /// the handles it has: LAlt or LWin with the wheel may have set them by hand).
    fn keep_beside_inserted(&mut self, obj: Id, pt: Id, far: Option<(Option<V>, Option<V>)>) -> Option<(Option<V>, Option<V>)> {
        let now = self.now;
        let o = self.doc.get_mut(obj)?;
        let k = o.index_of(pt)?;
        let closed = o.is_closed_shape();
        let mut g = o.gpts();
        let own = far.and(g[k].handles);
        let far = far.unwrap_or_else(|| geom::far_handles(&g, closed, k));
        geom::keep_beside(&mut g, closed, k, far);
        g[k].handles = own;
        for (p, gp) in o.points.iter_mut().zip(&g) {
            if p.gpt() != *gp {
                p.take(gp);
                p.modified = now;
            }
        }
        self.touched(obj);
        Some(far)
    }

    fn begin_new(&mut self, m: Main, p: V) {
        self.begin_edit();
        let id = self.doc.ids.object();
        let mut o = Object::new(id, Kind::Point, self.now);
        // A point becomes a line when dragged: a line's settings.
        let st = self.settings_for(Group::Line, id);
        o.color = self.new_color_of(&st, id);
        let t = self.sz(st.thick_ends.unwrap_or(self.cfg.thickness));
        let pt = self.new_point(p, t, 1.0, false);
        let pid = pt.id;
        o.points.push(pt);
        self.doc.objects.push(o);
        self.touched(id);
        self.set_dynamic(vec![id]);
        self.select_only(&[pid], Some(pid));
        self.gesture = Gesture::New { main: m, obj: id, start: p, end: None, mid: None, notches: 0.0 };
    }

    fn begin_free(&mut self, m: Main) {
        self.begin_edit();
        let p = self.cursor;
        let st = self.settings_for(Group::Free, self.doc.ids.next_object);
        let thick = self.sz(st.thick_mid.unwrap_or(self.cfg.free_thickness));
        let ends = self.sz(st.thick_ends.unwrap_or(self.cfg.free_end_thickness));
        let mut line = Box::new(Freehand::new(self.sz(self.cfg.fit_tolerance), self.cfg.corner_degrees, thick, ends, self.sz(self.cfg.free_smoothing)));
        line.push(p);
        self.gesture = Gesture::Free { main: m, line, t0: self.now, path: vec![[p.x, p.y, 0.0]] };
        self.dirty = true;
    }

    fn begin_rect(&mut self, m: Main, square: bool, from_centre: bool) {
        self.begin_edit();
        let st = self.settings_for(if square { Group::Square } else { Group::Rect }, self.doc.ids.next_object);
        let round = [st.round.unwrap_or(self.cfg.rect_curvature); 2];
        // Squares and rectangles start sharp (curvature 0), so the wheel rounds them.
        let curv = 0.0;
        self.gesture = Gesture::Rect { main: m, square, from_centre, start: self.cursor, round, curv, obj: None, k: 1.0, angle: 0.0, even: st.even.unwrap_or(true), sides: 4, grab: false };
    }

    /// A rectangle that becomes a picture of the screen under it.
    fn begin_clip(&mut self, m: Main, from_centre: bool) {
        self.begin_rect(m, false, from_centre);
        if let Gesture::Rect { grab, .. } = &mut self.gesture {
            *grab = true;
        }
    }

    fn begin_delete(&mut self, m: Main, mode: DelMode) {
        self.begin_edit();
        let p = self.cursor;
        let mut pts = HashSet::new();
        let mut edges = HashSet::new();
        if mode == DelMode::Segments {
            if let Hit::Curve { obj, edge, .. } = self.nearest_curve(p) {
                edges.insert((obj, edge));
            }
        } else {
            match self.hit(p, false) {
                // An unselected point under the pointer goes alone; the selection stays.
                Hit::Point { pt, .. } if !self.sel_set.contains(&pt) => {
                    pts.insert(pt);
                }
                _ => pts.extend(self.sel.iter().copied()),
            }
        }
        self.gesture = Gesture::Delete { main: m, mode, pts, edges, last: p };
        self.apply_delete();
    }

    /// Shift+X held: nothing happens until the wheel turns: down dissolves the active object's least
    /// useful point (one a notch), up brings the last one back (no further than the object was).
    fn begin_simplify(&mut self, m: Main) {
        let Some(obj) = self.active.and_then(|a| self.owner(a)) else {
            self.toast("No active point: Shift+X (held, wheel down) simplifies the active point's object", 1500);
            return;
        };
        self.begin_edit();
        self.set_dynamic(vec![obj]);
        self.gesture = Gesture::Simplify { main: m, obj, undo: Vec::new(), acc: 0.0 };
        self.toast("Shift+X held: wheel down dissolves the least useful point, up brings it back", 1600);
    }

    /// The wheel's whole notches while Shift+X is held: down a point fewer, up a point back.
    fn simplify_wheel(&mut self) {
        loop {
            let Gesture::Simplify { obj, acc, .. } = &self.gesture else { return };
            let (obj, acc) = (*obj, *acc);
            if acc.abs() < 1.0 - 1e-9 {
                return;
            }
            let down = acc < 0.0;
            if let Gesture::Simplify { acc: a, .. } = &mut self.gesture {
                *a -= acc.signum();
            }
            let Some(o) = self.doc.get(obj).cloned() else { return };
            if down {
                match model::least_useful(&o, self.now) {
                    Some((i, out)) => {
                        let gone = o.points[i].id;
                        let was = self.sel_set.contains(&gone).then_some(gone);
                        if let Some(k) = self.doc.index(obj) {
                            self.doc.objects[k] = out;
                        }
                        self.deselect(gone);
                        if let Gesture::Simplify { undo, .. } = &mut self.gesture {
                            undo.push((o.clone(), was));
                        }
                        let n = if let Gesture::Simplify { undo, .. } = &self.gesture { undo.len() } else { 0 };
                        self.toast(format!("{}: {} point{} dissolved (wheel up: back)", o.name, n, if n == 1 { "" } else { "s" }), 900);
                    }
                    None => {
                        if let Gesture::Simplify { acc: a, .. } = &mut self.gesture {
                            *a = 0.0;
                        }
                        self.toast(format!("{} has no point left to dissolve", o.name), 1200);
                        return;
                    }
                }
            } else {
                let back = if let Gesture::Simplify { undo, .. } = &mut self.gesture { undo.pop() } else { None };
                let Some((before, was)) = back else {
                    if let Gesture::Simplify { acc: a, .. } = &mut self.gesture {
                        *a = 0.0;
                    }
                    self.toast(format!("{} has all its points again", o.name), 900);
                    return;
                };
                if let Some(k) = self.doc.index(obj) {
                    self.doc.objects[k] = before;
                }
                if let Some(p) = was {
                    self.select_add(p, false);
                }
                let n = if let Gesture::Simplify { undo, .. } = &self.gesture { undo.len() } else { 0 };
                self.toast(format!("{}: {} point{} dissolved", o.name, n, if n == 1 { "" } else { "s" }), 900);
            }
            self.touched(obj);
            self.dirty = true;
        }
    }

    /// Whether the point is an end of an open object of two points or more.
    fn end_of_open(&self, pt: Id) -> bool {
        self.doc.locate(pt).is_some_and(|(oi, pi)| {
            let o = &self.doc.objects[oi];
            o.points.len() >= 2 && o.is_extremity(pi)
        })
    }

    /// Dragging an open object's end with the wheel turned: its segment bends (a middle point, as a new
    /// line's does, to the left of the direction from the neighbour to the end for wheel up).
    fn bend_end(&mut self, end: Id, notches: f64, mid: Option<Id>) -> Option<Id> {
        let step = self.cfg.handle_step;
        let (oi, pi) = self.doc.locate(end)?;
        let o = &self.doc.objects[oi];
        let n = o.points.len();
        let at_start = pi == 0;
        // The neighbour the segment runs to (past the middle point, if there is one).
        let skip = 1 + mid.is_some() as usize;
        let ni = if at_start { skip } else { pi.checked_sub(skip)? };
        let (q, anchor) = (o.points[pi].p(), o.points.get(ni)?.p());
        let (thick, even) = ((o.points[pi].thickness + o.points[ni].thickness) / 2.0, o.points[pi].even);
        let oid = o.id;
        let _ = n;
        let mut mid = mid;
        if notches.abs() > 1e-9 && mid.is_none() {
            let np = self.new_point(handle_mid(anchor, q, notches, step), thick, 1.0, even);
            let id = np.id;
            if let Some(o) = self.doc.get_mut(oid) {
                let at = if at_start { 1 } else { o.points.len() - 1 };
                o.points.insert(at, np);
            }
            mid = Some(id);
        } else if notches.abs() <= 1e-9 {
            if let Some(m) = mid.take() {
                if let Some(o) = self.doc.get_mut(oid) {
                    o.points.retain(|x| x.id != m);
                }
            }
        }
        if let Some(m) = mid {
            self.set_point(m, handle_mid(anchor, q, notches, step));
        }
        self.touched(oid);
        mid
    }

    /// Tab+MButton: every point of the objects with a selected point.
    fn select_whole_objects(&mut self) {
        for id in self.selected_objects() {
            let pts: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default();
            for p in pts {
                self.select_add(p, false);
            }
        }
    }

    /// Tab+N: names on or off: while on, the objects with a selected point show their names above
    /// them (in the drawing, so in recordings), and only while they have one.
    /// Tab+C: comments shown below their objects, or not.
    fn toggle_comments(&mut self) {
        self.comments = !self.comments;
        self.draw_version += 1;
        self.dirty = true;
        self.toast(if self.comments { "Comments on: shown below their objects (Space+C adds one; Tab+C: off)" } else { "Comments off (Tab+C: on)" }, 1500);
    }

    /// Whether an object's comments show (Tab+C).
    pub fn comments_shown(&self, o: &Object) -> bool {
        self.comments && !o.comments.is_empty() && !self.muted(o)
    }

    /// Tab+Y: in the objects with a selected point, the selected points unselected and the others selected.
    fn invert_selection(&mut self) {
        let objs = self.selected_objects();
        if objs.is_empty() {
            self.toast("Select points first: Tab+Y swaps the selected and unselected points of their objects", 1600);
            return;
        }
        let pts: Vec<Id> = objs.iter().filter_map(|id| self.doc.get(*id)).flat_map(|o| o.points.iter().map(|p| p.id)).filter(|id| !self.sel_set.contains(id) && !self.hidden.contains(id)).collect();
        // The active point: the newly selected one nearest the old active one.
        let at = self.active.and_then(|a| self.point(a)).map(|p| p.p());
        let active = at.and_then(|a| pts.iter().copied().filter_map(|id| self.point(id).map(|p| (id, p.p().dist(a)))).min_by(|x, y| x.1.total_cmp(&y.1)).map(|x| x.0));
        let n = pts.len();
        self.select_only(&pts, active);
        self.toast(format!("Selection swapped: {n} point{} selected", if n == 1 { "" } else { "s" }), 1200);
    }

    /// vkC0+H: the selected points hidden: no marks, handles or ticks, and nothing selects them or takes hold of a
    /// curve between two of them; the curves show as before. With no point selected: all hidden ones back.
    /// Nothing of the drawing changes, so it is no step of undo; it is logged, so it lasts.
    fn hide_points(&mut self) {
        let pts = std::mem::take(&mut self.sel);
        let (action, note) = if pts.is_empty() {
            let n = self.hidden_count();
            self.hidden.clear();
            if n == 0 {
                self.toast("Select points first: vkC0+H hides them (their curves stay), and with none selected brings them back", 2200);
                return;
            }
            ("showed", format!("showed {n} hidden point{}", if n == 1 { "" } else { "s" }))
        } else {
            let objs = self.owners_of(&pts);
            let n = pts.len();
            self.hidden.extend(pts);
            // Points deleted for good need no keeping.
            let live: HashSet<Id> = self.doc.objects.iter().flat_map(|o| o.points.iter().map(|p| p.id)).collect();
            self.hidden.retain(|p| live.contains(p));
            ("hid", format!("hid {n} point{} of {}", if n == 1 { "" } else { "s" }, self.names(&objs)))
        };
        self.select_only(&[], None);
        // While a gesture changes the objects, that is noted for how they were before.
        let mut changes = Vec::new();
        for o in self.snap.as_mut().unwrap_or(&mut self.doc.objects) {
            let before = o.clone();
            if mark_hidden(o, &self.hidden) {
                changes.push(ops::Change { id: o.id, before: Some(before), after: Some(o.clone()) });
            }
        }
        for o in &mut self.doc.objects {
            mark_hidden(o, &self.hidden);
        }
        let op = Op { t: self.now, action: action.into(), note: note.clone(), changes, ..Op::default() };
        self.history.push(&mut self.doc, op);
        self.effects.push(Effect::Saved);
        self.toast(if self.hidden.is_empty() { note } else { format!("{note} (vkC0+H with nothing selected: back)") }, 1800);
        self.base_changed();
        let c = self.cursor;
        self.update_hover(c);
        self.dirty = true;
    }

    /// How many points of the drawing are hidden (vkC0+H).
    pub fn hidden_count(&self) -> usize {
        if self.hidden.is_empty() {
            return 0;
        }
        self.doc.objects.iter().flat_map(|o| o.points.iter()).filter(|p| self.hidden.contains(&p.id)).count()
    }

    /// Whether Drawdoo acts as if the object were not there: a picture that is not selectable, or every point
    /// hidden (vkC0+H).
    fn out_of_reach(&self, o: &Object) -> bool {
        self.muted(o) || (!self.hidden.is_empty() && !o.points.is_empty() && o.points.iter().all(|p| self.hidden.contains(&p.id)))
    }

    /// Whether both points of edge `e` are hidden (vkC0+H): no point goes on it and it is not deleted.
    fn edge_hidden(&self, o: &Object, e: usize) -> bool {
        let n = o.points.len();
        !self.hidden.is_empty() && n > 0 && [e % n, (e + 1) % n].iter().all(|&i| self.hidden.contains(&o.points[i].id))
    }

    /// Tab+H: points and handles shown while an object is being drawn, or not (they always show otherwise).
    fn toggle_draw_points(&mut self) {
        self.draw_points = !self.draw_points;
        self.toast(if self.draw_points { "Points and handles show while drawing (Tab+H: hide)" } else { "Points and handles hidden while drawing (Tab+H: show)" }, 1500);
    }

    fn toggle_names(&mut self) {
        self.names = !self.names;
        self.draw_version += 1;
        self.dirty = true;
        self.toast(if self.names { "Names on: selected objects show their names (Tab+N: off)" } else { "Names off" }, 1500);
    }

    /// The curve nearest the pointer within the curve zone (Space+X).
    fn nearest_curve(&mut self, p: V) -> Hit {
        self.prepare();
        let cz = self.sz(self.cfg.curve_zone);
        let mut best: Option<(f64, Hit)> = None;
        for o in self.doc.objects.iter().rev() {
            if o.points.len() < 2 {
                continue;
            }
            let Some(g) = self.geo.get(&o.id) else { continue };
            let (d, j, t) = geom::nearest_on(&g.samples, p, o.is_closed_shape());
            if d <= cz && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                let k = (j + 1) % g.samples.len();
                if self.edge_hidden(o, g.samples[k].edge) {
                    continue;
                }
                best = Some((d, Hit::Curve { obj: o.id, edge: g.samples[k].edge, at: g.samples[j].p.lerp(g.samples[k].p, t) }));
            }
        }
        best.map(|(_, h)| h).unwrap_or(Hit::Outer)
    }

    // ------------------------------------------------------------------ gestures under way

    fn gesture_move(&mut self, p: V) {
        if matches!(self.gesture, Gesture::Handle { .. } | Gesture::Tick { .. }) {
            self.grip_move(p);
            return;
        }
        let now = self.now;
        let scale = self.scale;
        let drag = self.sz(self.cfg.drag_start);
        let step = self.cfg.handle_step;
        if let Some(h) = self.space_move {
            // Space held while drawing a new object: it follows the pointer (its size and the wheel's
            // roundness stay); letting Space go resumes growing from where it is now.
            let d = p - h;
            self.space_move = Some(p);
            if d.x != 0.0 || d.y != 0.0 {
                self.translate_new(d);
            }
        }
        // The gestures that keep growing lists are handled in place (no copies at the mouse's rate).
        match &mut self.gesture {
            Gesture::Free { line, path, t0, .. } => {
                if line.last().is_none_or(|l| l.dist(p) >= 0.5) {
                    line.push(p);
                    path.push([p.x, p.y, (now - *t0) as f64]);
                }
                self.dirty = true;
                return;
            }
            Gesture::Move { start, pts, path, t0, from_pt, notches, mid, .. } => {
                path.push([p.x, p.y, (now - *t0) as f64]);
                let start = *start;
                let pts = std::mem::take(pts);
                let (from_pt, notches, mid) = (*from_pt, *notches, *mid);
                let q = self.locked(start, p);
                let mut d = q - start;
                // Whole objects may not go more than half off the screen.
                if let Some(r) = self.move_range {
                    d = v(d.x.clamp(r[0], r[1].max(r[0])), d.y.clamp(r[2], r[3].max(r[2])));
                }
                for (id, p0) in &pts {
                    self.set_point(*id, *p0 + d);
                }
                // An open object's end dragged with the wheel turned: its segment bends.
                let mid = match from_pt {
                    Some(e) if notches.abs() > 1e-9 || mid.is_some() => self.bend_end(e, notches, mid),
                    _ => mid,
                };
                if let Gesture::Move { pts: slot, mid: m, .. } = &mut self.gesture {
                    *slot = pts;
                    *m = mid;
                }
                self.dirty = true;
                return;
            }
            Gesture::Delete { mode, last, .. } => {
                let (mode, last) = (*mode, *last);
                let found = if mode == DelMode::Segments { self.edges_along(last, p) } else { self.points_along(last, p) };
                let mut grew = false;
                if let Gesture::Delete { pts, edges, last, .. } = &mut self.gesture {
                    match found {
                        Found::Points(f) => {
                            for x in f {
                                grew |= pts.insert(x);
                            }
                        }
                        Found::Edges(f) => {
                            for x in f {
                                grew |= edges.insert(x);
                            }
                        }
                    }
                    *last = p;
                }
                if grew {
                    self.apply_delete();
                }
                self.dirty = true;
                return;
            }
            Gesture::Popup { bar, .. } => {
                if let Some(t0) = bar.pending {
                    // Held still and not long yet: a tap may still come. Moved: the bar shows.
                    let start = v(bar.x, bar.top + (1.0 - bar.f0) * bar.h);
                    if p.dist(start) < 4.0 * scale && now < t0 + HOLD_MS {
                        return;
                    }
                    bar.pending = None;
                }
                // The pointer's own height may pass the bar's ends while values are left to move;
                // the pointer shown stays on the bar (`sync_relative`). How far it moved since it was put there:
                let was = v(bar.x, bar.top + (1.0 - bar.f) * bar.h);
                let d = p - was;
                let ctrl = bar.kind == BarKind::Scale && self.held.iter().any(|k| is_ctrl(*k));
                if ctrl {
                    // E with Ctrl: held to the axis the pointer moves along most (right or up: bigger).
                    let (f0, acc) = bar.ctrl.unwrap_or((bar.f, v(0.0, 0.0)));
                    let acc = acc + d;
                    bar.ctrl = Some((f0, acc));
                    let along = if acc.x.abs() >= acc.y.abs() { acc.x } else { -acc.y };
                    bar.f = (f0 + along / bar.h).clamp(bar.lo, bar.hi);
                } else if bar.kind == BarKind::Scale && bar.axis == Some(0) {
                    // Held to X: left / right moves it (right: bigger); the bar stays where it is.
                    bar.ctrl = None;
                    bar.f = (bar.f + d.x / bar.h).clamp(bar.lo, bar.hi);
                } else {
                    bar.ctrl = None;
                    bar.x = p.x;
                    bar.f = (1.0 - (p.y - bar.top) / bar.h).clamp(bar.lo, bar.hi);
                }
                let y = bar.top + (1.0 - bar.f) * bar.h;
                self.cursor = v(bar.x, y);
                self.apply_bar();
                self.dirty = true;
                return;
            }
            Gesture::Simplify { .. } => return,
            Gesture::Batch { act, .. } => {
                let act = *act;
                self.batch_apply(act);
                return;
            }
            Gesture::Slider { col, which, .. } => {
                let (c, w) = (*col, *which);
                self.slider_to(c, w, p);
                self.dirty = true;
                return;
            }
            Gesture::VarySlider { .. } => {
                self.vary_to(p);
                return;
            }
            _ => {}
        }
        match self.gesture.clone() {
            Gesture::Press { main, start, pt, .. } => {
                if p.dist(start) > drag {
                    self.begin_move(main, start, Some(pt));
                    self.gesture_move(p);
                }
            }
            Gesture::Extend { obj, at_start, anchor, new_pt, mid, notches, main } => {
                let q = self.locked(anchor, p);
                self.set_point(new_pt, q);
                let mut mid = mid;
                if notches.abs() > 1e-9 && mid.is_none() {
                    let (thick, even) = self.point(new_pt).map(|x| (x.thickness, x.even)).unwrap_or((2.0, false));
                    let np = self.new_point(handle_mid(anchor, q, notches, step), thick, 1.0, even);
                    let id = np.id;
                    if let Some(o) = self.doc.get_mut(obj) {
                        let n = o.points.len();
                        if at_start { o.points.insert(1, np) } else { o.points.insert(n - 1, np) }
                    }
                    mid = Some(id);
                } else if notches.abs() <= 1e-9 {
                    if let Some(m) = mid.take() {
                        if let Some(o) = self.doc.get_mut(obj) {
                            o.points.retain(|x| x.id != m);
                        }
                    }
                }
                if let Some(m) = mid {
                    self.set_point(m, handle_mid(anchor, q, notches, step));
                }
                self.touched(obj);
                self.gesture = Gesture::Extend { main, obj, at_start, anchor, new_pt, mid, notches };
            }
            Gesture::Insert { main, obj, pt, origin, start, far } => {
                let mut far = far;
                if far.is_none() && (p - start).len() > drag {
                    // Dragged on: the new point automatic, its neighbours keeping their far handles.
                    far = self.keep_beside_inserted(obj, pt, None);
                    self.gesture = Gesture::Insert { main, obj, pt, origin, start, far };
                }
                let q = self.locked(origin, origin + (p - start));
                self.set_point(pt, q);
                if far.is_some() {
                    self.keep_beside_inserted(obj, pt, far);
                }
            }
            Gesture::New { main, obj, start, end, mid, notches } => {
                let mut end = end;
                let mut mid = mid;
                if end.is_none() && p.dist(start) > drag {
                    // The line's end as its start (the defaults, or what the wheel's jobs and 4 made it).
                    let first = self.doc.get(obj).and_then(|o| o.points.first()).map(|q| (q.thickness, q.curvature, q.even));
                    let (t, c, ev) = first.unwrap_or((self.sz(self.cfg.thickness), 1.0, false));
                    let np = self.new_point(p, t, c, ev);
                    let id = np.id;
                    if let Some(o) = self.doc.get_mut(obj) {
                        o.points.push(np);
                        o.kind = Kind::Line;
                        o.name = model::auto_name(Kind::Line, obj);
                    }
                    self.select_only(&[id], Some(id));
                    end = Some(id);
                }
                if let Some(e) = end {
                    let q = self.locked(start, p);
                    self.set_point(e, q);
                    if notches.abs() > 1e-9 && mid.is_none() {
                        // The bend's middle point: a line's middle thickness (in proportion, if the ends were changed).
                        let st = self.settings_for(Group::Line, obj);
                        let (te, tm) = (self.sz(st.thick_ends.unwrap_or(self.cfg.thickness)), self.sz(st.thick_mid.unwrap_or(self.cfg.thickness)));
                        let (t0, ev) = self.point(e).map(|x| (x.thickness, x.even)).unwrap_or((te, false));
                        let t = if te > 0.0 { tm * t0 / te } else { tm };
                        let np = self.new_point(handle_mid(start, q, notches, step), t, 1.0, ev);
                        let id = np.id;
                        if let Some(o) = self.doc.get_mut(obj) {
                            o.points.insert(1, np);
                        }
                        mid = Some(id);
                    } else if notches.abs() <= 1e-9 {
                        if let Some(m) = mid.take() {
                            if let Some(o) = self.doc.get_mut(obj) {
                                o.points.retain(|x| x.id != m);
                            }
                        }
                    }
                    if let Some(m) = mid {
                        self.set_point(m, handle_mid(start, q, notches, step));
                    }
                }
                self.touched(obj);
                self.gesture = Gesture::New { main, obj, start, end, mid, notches };
            }
            Gesture::Arrow { main, start, obj, notches, even } => {
                let mut obj = obj;
                if obj.is_none() && p.dist(start) > drag {
                    let id = self.doc.ids.object();
                    let mut o = Object::new(id, Kind::Arrow, now);
                    let st = self.settings_for(Group::Arrow, id);
                    o.color = self.new_color_of(&st, id);
                    let head = self.sz(st.thick_head.unwrap_or(self.cfg.arrow_thickness));
                    let tail = self.sz(st.thick_start.unwrap_or(1.0)).max(self.sz(self.cfg.min_thickness));
                    let middle = self.sz(st.thick_mid.unwrap_or(0.8 * self.cfg.arrow_thickness));
                    let t = self.new_point(start, tail, st.curv_start.unwrap_or(1.0), even);
                    let m = self.new_point(start, middle, st.curv_mid.unwrap_or(1.0), even);
                    let h = self.new_point(p, head, st.curv_head.unwrap_or(1.0), even);
                    let hid = h.id;
                    o.points = vec![t, m, h];
                    self.doc.objects.push(o);
                    self.set_dynamic(vec![id]);
                    self.select_only(&[hid], Some(hid));
                    obj = Some(id);
                }
                if let Some(id) = obj {
                    let q = self.locked(start, p);
                    let ids: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|x| x.id).collect()).unwrap_or_default();
                    if ids.len() == 3 {
                        self.set_point(ids[2], q);
                        self.set_point(ids[1], handle_mid(start, q, notches, step));
                    }
                }
                self.gesture = Gesture::Arrow { main, start, obj, notches, even };
            }
            Gesture::Rect { main, square: square0, from_centre, start, round, curv, obj, k, angle, even, sides, grab } => {
                // Shift held: a square becomes a rectangle and a rectangle a square, for as long as it is held.
                let square = square0 != self.shift();
                // Ctrl pressed while drawing: the scaling held to the X or Y axis through where it went down.
                let p = match self.ctrl_at {
                    Some(a) if self.ctrl() && !self.combo.ctrl => {
                        let d = p - a;
                        if d.x.abs() >= d.y.abs() { v(p.x, a.y) } else { v(a.x, p.y) }
                    }
                    _ => p,
                };
                let mut obj = obj;
                if obj.is_none() && p.dist(start) > drag {
                    let id = self.doc.ids.object();
                    let mut o = Object::new(id, if square { Kind::Square } else { Kind::Rectangle }, now);
                    let g = if grab { Group::Picture } else if square { Group::Square } else { Group::Rect };
                    let st = self.settings_for(g, id);
                    o.color = self.new_color_of(&st, id);
                    o.fill = self.new_fill_of(&st, id);
                    o.closed = true;
                    let t = self.sz(st.thick_mid.unwrap_or(self.cfg.thickness));
                    for _ in 0..sides {
                        let pt = self.new_point(start, t, curv, even);
                        o.points.push(pt);
                    }
                    let ids: Vec<Id> = o.points.iter().map(|x| x.id).collect();
                    self.doc.objects.push(o);
                    self.set_dynamic(vec![id]);
                    self.select_only(&ids, None);
                    obj = Some(id);
                }
                if let Some(id) = obj {
                    let mut d = p - start;
                    if square {
                        let m = d.x.abs().max(d.y.abs());
                        d = v(if d.x < 0.0 { -m } else { m }, if d.y < 0.0 { -m } else { m });
                    }
                    let (l, t, r, b) = if from_centre {
                        (start.x - d.x.abs(), start.y - d.y.abs(), start.x + d.x.abs(), start.y + d.y.abs())
                    } else {
                        (start.x.min(start.x + d.x), start.y.min(start.y + d.y), start.x.max(start.x + d.x), start.y.max(start.y + d.y))
                    };
                    // The wheel's size and turn (E, R) about its centre.
                    let ctr = v((l + r) / 2.0, (t + b) / 2.0);
                    let corners: Vec<V> = polygon_in(l, t, r, b, sides, square).into_iter().map(|c| ctr + (c - ctr).rotate(angle) * k).collect();
                    // V and the wheel changed how many points it has: as many as it needs now.
                    let have = self.doc.get(id).map(|o| o.points.len()).unwrap_or(sides);
                    if have != sides {
                        let t0 = self.doc.get(id).and_then(|o| o.points.first()).map(|x| x.thickness).unwrap_or(self.cfg.thickness);
                        let extra: Vec<Point> = (have..sides).map(|_| self.new_point(start, t0, curv, even)).collect();
                        if let Some(o) = self.doc.get_mut(id) {
                            o.points.truncate(sides);
                            o.points.extend(extra);
                        }
                        let ids: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|x| x.id).collect()).unwrap_or_default();
                        self.select_only(&ids, None);
                    }
                    if let Some(o) = self.doc.get_mut(id) {
                        for (pt, c) in o.points.iter_mut().zip(corners.iter().copied()) {
                            pt.set(c);
                            pt.curvature = curv;
                            pt.even = even;
                            pt.modified = now;
                        }
                        // The corners' roundness: the fraction as a reach along each side (the horizontal sides
                        // and the others may differ: LAlt or LWin with the wheel).
                        let g = o.gpts();
                        let n = g.len();
                        for (i, pt) in o.points.iter_mut().enumerate() {
                            pt.round = if curv != 0.0 {
                                [0.0; 2]
                            } else if round[0] == round[1] {
                                geom::reach_of(&g, true, i, round[0])
                            } else {
                                let mut free = g.clone();
                                free[i].even = false;
                                let one = geom::reach_of(&free, true, i, 1.0);
                                let (a, q, b) = (g[(i + n - 1) % n].p, g[i].p, g[(i + 1) % n].p);
                                let f = |d: V| if d.x.abs() >= d.y.abs() { round[0] } else { round[1] };
                                [one[0] * f(q - a), one[1] * f(b - q)]
                            };
                        }
                    }
                    // The corner under the pointer is the active one.
                    let near = corners.iter().enumerate().min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p))).map(|(i, _)| i).unwrap_or(2);
                    let pid = self.doc.get(id).map(|o| o.points[near].id);
                    if self.active != pid {
                        self.active = pid;
                        self.sel_changed();
                    }
                    self.touched(id);
                }
                self.gesture = Gesture::Rect { main, square: square0, from_centre, start, round, curv, obj, k, angle, even, sides, grab };
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// Moves the object being drawn (and where its drawing started) by `d`.
    fn translate_new(&mut self, d: V) {
        let obj = match &mut self.gesture {
            Gesture::New { start, obj, .. } => {
                *start = *start + d;
                Some(*obj)
            }
            Gesture::Arrow { start, obj, .. } | Gesture::Rect { start, obj, .. } => {
                *start = *start + d;
                *obj
            }
            Gesture::Free { line, .. } => {
                line.shift(d);
                self.dirty = true;
                None
            }
            _ => None,
        };
        if let Some(id) = obj {
            let now = self.now;
            if let Some(o) = self.doc.get_mut(id) {
                for q in &mut o.points {
                    q.x += d.x;
                    q.y += d.y;
                    q.modified = now;
                }
            }
            self.touched(id);
        }
    }

    fn finish_gesture(&mut self) {
        if matches!(self.gesture, Gesture::Handle { .. } | Gesture::Tick { .. }) {
            self.grip_finish();
            return;
        }
        let g = std::mem::replace(&mut self.gesture, Gesture::None);
        match g {
            Gesture::Press { pt, was_selected, .. } => {
                if was_selected {
                    self.active = Some(pt);
                    self.sel_changed();
                }
            }
            Gesture::Move { pts, path, whole, mid, .. } => {
                let objs = self.dynamic.clone();
                let bent = if mid.is_some() { ", its end segment bent" } else { "" };
                let note = match whole {
                    Some(id) => format!("moved {} (Space){}", self.names(&[id]), self.wheel_note()),
                    None => format!("moved {} point{} of {}{bent}{}", pts.len(), if pts.len() == 1 { "" } else { "s" }, self.names(&objs), self.wheel_note()),
                };
                self.commit("moved", note, path);
            }
            Gesture::Extend { obj, new_pt, .. } => {
                let note = format!("extended {}{}", self.names(&[obj]), self.wheel_note());
                self.commit("extended", note, Vec::new());
                // The selection stays (the new point in it, active).
                if self.sel_set.contains(&new_pt) {
                    self.active = Some(new_pt);
                    self.sel_changed();
                }
            }
            Gesture::Insert { obj, pt, .. } => {
                let note = format!("inserted a point into {}{}", self.names(&[obj]), self.wheel_note());
                self.commit("inserted", note, Vec::new());
                self.select_only(&[pt], Some(pt));
            }
            Gesture::New { obj, end, notches, .. } => {
                // A line the wheel never bent: sharp at both ends (extending it then goes on sharp too).
                if end.is_some() && notches.abs() <= 1e-9 && !self.wheel_used.contains(&WheelMode::Curvature) {
                    let now = self.now;
                    if let Some(o) = self.doc.get_mut(obj) {
                        if o.points.len() == 2 {
                            for p in &mut o.points {
                                p.curvature = 0.0;
                                p.modified = now;
                            }
                        }
                    }
                }
                let note = format!("drew {}{}", self.names(&[obj]), self.wheel_note());
                self.commit("drew", note, Vec::new());
            }
            Gesture::Arrow { obj, .. } => match obj {
                Some(id) => {
                    let note = format!("drew {}{}", self.names(&[id]), self.wheel_note());
                    self.commit("drew", note, Vec::new());
                }
                None => {
                    self.snap = None;
                }
            },
            Gesture::Rect { square, round, curv, obj, even, sides, grab, .. } => match obj {
                Some(id) => {
                    let square = square != self.shift();
                    // Rounded all the way: a square is a circle, a rectangle with free corners an ellipse (with even
                    // ones a stadium, still a rectangle).
                    let kind = match (sides, square, round[0] >= 0.999 && round[1] >= 0.999 && curv.abs() < 1e-9 && (square || !even)) {
                        (3, _, _) => Kind::Triangle,
                        (5, _, _) => Kind::Pentagon,
                        (6, _, _) => Kind::Hexagon,
                        (4, true, true) => Kind::Circle,
                        (4, true, false) => Kind::Square,
                        (4, false, true) => Kind::Ellipse,
                        (4, false, false) => Kind::Rectangle,
                        _ => Kind::Polygon,
                    };
                    if let Some(o) = self.doc.get_mut(id) {
                        o.kind = kind;
                        o.name = model::auto_name(kind, id);
                    }
                    let note = format!("drew {}{}", self.names(&[id]), self.wheel_note());
                    self.commit("drew", note, Vec::new());
                    if grab {
                        // G: the screen under it becomes its picture (the host captures it).
                        self.effects.push(Effect::Grab(id));
                    }
                }
                None => {
                    self.snap = None;
                }
            },
            Gesture::Free { line, path, .. } => {
                if line.len() < self.sz(3.0) {
                    self.snap = None;
                } else {
                    let st = self.settings_for(Group::Free, self.doc.ids.next_object);
                    let (mid_t, end_t) = (line.thick(), line.ends());
                    let mut pts = line.finish();
                    if pts.len() == 2 {
                        // A short stroke still gets a middle point (thick), not a thin straight line.
                        let mid = geom::GPt { p: (pts[0].p + pts[1].p) * 0.5, thick: mid_t, curv: 1.0, ..geom::GPt::default() };
                        pts.insert(1, mid);
                    }
                    if let Some(f) = pts.first_mut() {
                        f.thick = end_t;
                    }
                    if let Some(l) = pts.last_mut() {
                        l.thick = end_t;
                    }
                    let id = self.doc.ids.object();
                    let mut o = Object::new(id, Kind::Free, self.now);
                    o.color = self.new_color_of(&st, id);
                    for g in pts {
                        let pt = self.new_point(g.p, g.thick, g.curv, false);
                        o.points.push(pt);
                    }
                    let last = o.points.last().map(|p| p.id);
                    self.doc.objects.push(o);
                    self.touched(id);
                    if let Some(l) = last {
                        self.select_only(&[l], Some(l));
                    }
                    let note = format!("drew {}", self.names(&[id]));
                    self.commit("drew", note, path);
                }
            }
            Gesture::Delete { mode, pts, edges, .. } => {
                let n = if mode == DelMode::Segments { edges.len() } else { pts.len() };
                let s = if n == 1 { "" } else { "s" };
                let (action, note) = match mode {
                    DelMode::Points => ("deleted-points", format!("deleted {n} point{s}")),
                    DelMode::Segments => ("deleted-segments", format!("deleted {n} segment{s}")),
                    DelMode::Dissolve => ("dissolved", format!("dissolved {n} point{s}")),
                };
                self.commit(action, note, Vec::new());
                self.fix_selection();
            }
            Gesture::Simplify { obj, undo, .. } => {
                // Pressed and let go without the wheel (or back to how it was): nothing.
                let count = undo.len();
                let note = format!("dissolved the {} least useful point{} of {}", count, if count == 1 { "" } else { "s" }, self.names(&[obj]));
                if count == 0 {
                    self.snap = None;
                } else {
                    self.commit("simplified", note, Vec::new());
                }
                self.fix_selection();
            }
            Gesture::Popup { bar, .. } if bar.pending.is_some() => {
                // Let go before its bar showed (a tap makes it sticky first): nothing changed.
                self.restore();
                self.end_gesture();
                return;
            }
            Gesture::Popup { bar, .. } => {
                let (action, what) = match bar.kind {
                    BarKind::Curvature => ("curvature", "set the curvature of"),
                    BarKind::Roundness => ("roundness", "set the roundness of"),
                    BarKind::Thickness => ("thickness", "set the thickness of"),
                    BarKind::Rotate if bar.single.is_some() => ("handles", "turned the handles of"),
                    BarKind::Scale if bar.single.is_some() => ("handles", "scaled the handles of"),
                    BarKind::Rotate => ("rotated", "rotated"),
                    BarKind::Scale => ("scaled", "scaled"),
                };
                let objs = self.dynamic.clone();
                let note = format!("{what} {} point{} of {}", bar.pts.len(), if bar.pts.len() == 1 { "" } else { "s" }, self.names(&objs));
                self.commit(action, note, Vec::new());
            }
            Gesture::Batch { act, pts, edges, .. } => match act {
                BatchAct::DeletePoints => {
                    let note = format!("deleted {} point{} (batch)", pts.len(), if pts.len() == 1 { "" } else { "s" });
                    self.commit("deleted-points", note, Vec::new());
                    self.fix_selection();
                }
                BatchAct::DeleteSegments => {
                    let note = format!("deleted {} segment{} (batch)", edges.len(), if edges.len() == 1 { "" } else { "s" });
                    self.commit("deleted-segments", note, Vec::new());
                    self.fix_selection();
                }
                BatchAct::Dissolve => {
                    let note = format!("dissolved {} point{} (batch)", pts.len(), if pts.len() == 1 { "" } else { "s" });
                    self.commit("dissolved", note, Vec::new());
                    self.fix_selection();
                }
                _ => {
                    self.snap = None;
                }
            },
            Gesture::Slider { col, .. } => {
                let objs = self.selected_objects();
                let fill = matches!(&self.ui, Ui::Color(p) if p.cols.get(col).is_some_and(|c| c.fill));
                let note = format!("{} {}", if fill { "filled" } else { "coloured" }, self.names(&objs));
                self.commit("colour", note, Vec::new());
            }
            Gesture::RClick { start, t0, .. } => {
                if self.cursor.dist(start) <= self.sz(6.0) && self.now - t0 <= 700 {
                    self.open_context_menu(start);
                }
            }
            Gesture::VarySlider { .. } => {
                let pc = (self.defaults.vary * 100.0).round();
                self.toast(format!("New objects' colours vary up to {pc} % from their kind's default"), 1600);
            }
            Gesture::Handle { .. } | Gesture::Tick { .. } => {}
            Gesture::None => {}
        }
        self.end_gesture();
    }

    // ------------------------------------------------------------------ deleting

    fn points_along(&mut self, a: V, b: V) -> Found {
        let snap = self.snap.clone().unwrap_or_default();
        let mut out = Vec::new();
        for o in &snap {
            if self.muted(o) {
                continue;
            }
            for (i, p) in o.points.iter().enumerate() {
                if geom::dist_to_seg(p.p(), a, b).0 <= self.sel_radius(o, i) && !self.hidden.contains(&p.id) {
                    out.push(p.id);
                }
            }
        }
        Found::Points(out)
    }

    fn edges_along(&mut self, a: V, b: V) -> Found {
        let snap = self.snap.clone().unwrap_or_default();
        let cz = self.sz(self.cfg.curve_zone);
        let mut out = Vec::new();
        for o in &snap {
            if o.points.len() < 2 {
                continue;
            }
            let g = make_geo(o, self.look.unwrap_or(self.scale));
            let (lo, hi) = (v(a.x.min(b.x), a.y.min(b.y)), v(a.x.max(b.x), a.y.max(b.y)));
            if hi.x < g.bbox[0] - cz || lo.x > g.bbox[2] + cz || hi.y < g.bbox[1] - cz || lo.y > g.bbox[3] + cz {
                continue;
            }
            let s = &g.samples;
            let n = s.len();
            let count = if o.is_closed_shape() { n } else { n - 1 };
            for j in 0..count {
                let k = (j + 1) % n;
                if geom::seg_seg_dist(s[j].p, s[k].p, a, b) <= cz && !self.edge_hidden(o, s[k].edge) {
                    out.push((o.id, s[k].edge));
                }
            }
        }
        Found::Edges(out)
    }

    /// The doc as the snapshot minus what the gesture deletes.
    fn apply_delete(&mut self) {
        let (mode, pts, edges, keep_mid) = match &self.gesture {
            Gesture::Delete { mode, pts, edges, .. } => (*mode, pts.clone(), edges.clone(), false),
            Gesture::Batch { act: BatchAct::DeletePoints, pts, .. } => (DelMode::Points, pts.clone(), HashSet::new(), false),
            Gesture::Batch { act: BatchAct::Dissolve, pts, .. } => (DelMode::Dissolve, pts.clone(), HashSet::new(), false),
            Gesture::Batch { act: BatchAct::DeleteSegments, edges, .. } => (DelMode::Segments, HashSet::new(), edges.clone(), true),
            _ => return,
        };
        let segments = mode == DelMode::Segments;
        if pts.is_empty() && edges.is_empty() {
            return;
        }
        let Some(snap) = self.snap.clone() else { return };
        let now = self.now;
        let mut out: Vec<Object> = Vec::new();
        let mut dynamic: Vec<Id> = Vec::new();
        for o in &snap {
            let del_p: HashSet<usize> = o.points.iter().enumerate().filter(|(_, p)| pts.contains(&p.id)).map(|(i, _)| i).collect();
            let del_e: HashSet<usize> = edges.iter().filter(|(id, _)| *id == o.id).map(|(_, e)| *e).collect();
            if del_p.is_empty() && del_e.is_empty() {
                out.push(o.clone());
                continue;
            }
            if o.picture.is_some() {
                // A picture goes whole (all its corners deleted) or stays whole.
                if mode != DelMode::Segments && del_p.len() == o.points.len() {
                    dynamic.push(o.id);
                } else {
                    out.push(o.clone());
                }
                continue;
            }
            dynamic.push(o.id);
            if mode == DelMode::Dissolve {
                // The other points stay joined; the curve keeps its shape as well as it can.
                if let Some(d) = model::dissolve(o, &del_p, true, now) {
                    out.push(d);
                }
                continue;
            }
            let open = !o.is_closed_shape();
            let n = o.points.len();
            let keep = |i: usize| -> bool {
                if !segments {
                    true // deleting points: their neighbours stay
                } else if keep_mid {
                    open && i != 0 && i + 1 != n // batch S: points stay, extremities go with their segment
                } else {
                    false // Space+X: a point stays only with a segment left
                }
            };
            for part in model::cut(o, &del_p, &del_e, &keep, &mut self.doc.ids, now) {
                dynamic.push(part.id);
                out.push(part);
            }
        }
        self.doc.objects = out;
        self.geo.clear();
        for id in &dynamic {
            self.rev += 1;
            self.revs.insert(*id, self.rev);
        }
        let mut seen = HashSet::new();
        dynamic.retain(|x| seen.insert(*x));
        for id in dynamic {
            self.add_dynamic(id);
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------------ batch mode (C)

    fn batch_down(&mut self, m: Main, l: L, c: Combo) {
        if c.ctrl || c.alt || c.space || c.tab || c.vkc0 {
            return;
        }
        let act = match l {
            L::C => {
                self.batch = None;
                self.toast("Batch mode off", 900);
                return;
            }
            L::A => BatchAct::Select,
            L::Q => BatchAct::Deselect,
            L::X => BatchAct::DeletePoints,
            L::S => BatchAct::DeleteSegments,
            _ => return,
        };
        self.begin_edit();
        self.gesture = Gesture::Batch { main: m, act, pts: HashSet::new(), edges: HashSet::new() };
        self.batch_apply(act);
    }

    fn batch_apply(&mut self, act: BatchAct) {
        let Some(r) = self.batch else { return };
        let c = self.cursor;
        match act {
            BatchAct::Select | BatchAct::Deselect => {
                let under: Vec<Id> = self.doc.objects.iter().filter(|o| !self.muted(o)).flat_map(|o| o.points.iter()).filter(|p| p.p().dist(c) <= r).map(|p| p.id).collect();
                for id in under {
                    if act == BatchAct::Select {
                        if !self.sel_set.contains(&id) {
                            self.select_add(id, true);
                        }
                    } else {
                        self.deselect(id);
                    }
                }
            }
            BatchAct::DeletePoints | BatchAct::Dissolve => {
                let snap = self.snap.clone().unwrap_or_default();
                let under: Vec<Id> = snap.iter().filter(|o| !self.muted(o)).flat_map(|o| o.points.iter()).filter(|p| p.p().dist(c) <= r && !self.hidden.contains(&p.id)).map(|p| p.id).collect();
                let mut grew = false;
                if let Gesture::Batch { pts, .. } = &mut self.gesture {
                    for id in under {
                        grew |= pts.insert(id);
                    }
                }
                if grew {
                    self.apply_delete();
                }
            }
            BatchAct::DeleteSegments => {
                let snap = self.snap.clone().unwrap_or_default();
                let mut found = Vec::new();
                for o in &snap {
                    if o.points.len() < 2 {
                        continue;
                    }
                    let g = make_geo(o, self.look.unwrap_or(self.scale));
                    if c.x < g.bbox[0] - r || c.x > g.bbox[2] + r || c.y < g.bbox[1] - r || c.y > g.bbox[3] + r {
                        continue;
                    }
                    let s = &g.samples;
                    let n = s.len();
                    let count = if o.is_closed_shape() { n } else { n - 1 };
                    for j in 0..count {
                        let k = (j + 1) % n;
                        if geom::dist_to_seg(c, s[j].p, s[k].p).0 <= r && !self.edge_hidden(o, s[k].edge) {
                            found.push((o.id, s[k].edge));
                        }
                    }
                }
                let mut grew = false;
                if let Gesture::Batch { edges, .. } = &mut self.gesture {
                    for e in found {
                        grew |= edges.insert(e);
                    }
                }
                if grew {
                    self.apply_delete();
                }
            }
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------------ popups (1, 2, r, e)

    fn begin_popup(&mut self, m: Main, kind: BarKind, around_active: bool) {
        let ticks = if kind == BarKind::Roundness && self.sel.is_empty() { self.sel_ticks.clone() } else { Vec::new() };
        if self.sel.is_empty() && ticks.is_empty() {
            self.toast("Select points first", 1200);
            return;
        }
        if around_active && self.active.is_none() {
            self.toast("No active point", 1200);
            return;
        }
        self.begin_edit();
        let tick_pts: Vec<(Id, V, f64)> = ticks
            .iter()
            .filter_map(|(id, side)| {
                let (oi, pi) = self.doc.locate(*id)?;
                let o = &self.doc.objects[oi];
                Some((*id, o.points[pi].p(), geom::fraction_of(&o.gpts(), o.is_closed_shape(), pi, *side)))
            })
            .collect();
        let pts: Vec<(Id, V, f64)> = if !ticks.is_empty() { tick_pts } else { self
            .sel
            .iter()
            .filter_map(|id| {
                let p = self.point(*id)?;
                let v0 = match kind {
                    BarKind::Thickness => p.thickness,
                    BarKind::Roundness => self.round_fraction(*id),
                    _ => p.curvature,
                };
                Some((*id, p.p(), v0))
            })
            .collect() };
        if pts.is_empty() {
            self.snap = None;
            return;
        }
        let tn = |t: f64| ((t / self.scale - self.cfg.min_thickness) / (self.cfg.max_thickness - self.cfg.min_thickness)).clamp(0.0, 1.0);
        let (f0, various) = match kind {
            BarKind::Curvature => {
                let mean = pts.iter().map(|p| self.bar_norm(BarKind::Curvature, p.2)).sum::<f64>() / pts.len() as f64;
                (mean, pts.iter().any(|p| (p.2 - pts[0].2).abs() > 1e-6))
            }
            BarKind::Thickness => {
                let mean = pts.iter().map(|p| tn(p.2)).sum::<f64>() / pts.len() as f64;
                (mean, pts.iter().any(|p| (p.2 - pts[0].2).abs() > 1e-6))
            }
            BarKind::Roundness => {
                let mean = pts.iter().map(|p| p.2.clamp(0.0, 1.0)).sum::<f64>() / pts.len() as f64;
                (mean, pts.iter().any(|p| (p.2 - pts[0].2).abs() > 1e-6))
            }
            _ => (0.5, false),
        };
        // R or E with one point selected (not round the active point): that point's handles.
        let single = if matches!(kind, BarKind::Rotate | BarKind::Scale) && !around_active && pts.len() == 1 {
            self.doc.locate(pts[0].0).map(|(oi, pi)| (self.doc.objects[oi].id, pi, self.doc.objects[oi].gpts()))
        } else {
            None
        };
        let pending = (kind == BarKind::Roundness && matches!(m, Main::Key(_))).then_some(self.now);
        let pivot = if around_active {
            self.active.and_then(|a| self.point(a)).map(|p| p.p()).unwrap_or(self.cursor)
        } else {
            pts.iter().fold(v(0.0, 0.0), |a, p| a + p.1) * (1.0 / pts.len() as f64)
        };
        let h = self.sz(self.cfg.bar_height);
        let c = self.cursor;
        let mut top = c.y - (1.0 - f0) * h;
        // Room above the bar for its title and value.
        let (st, sb) = (self.screen[1] + self.sz(52.0), self.screen[3]);
        if top < st {
            top = st;
        }
        if top + h > sb {
            top = (sb - h).max(st);
        }
        // Too close to the screen's edge: the pointer moves just far enough (`sync_relative` puts it there).
        let y = top + (1.0 - f0) * h;
        self.cursor = v(c.x, y);
        // With several values, the pointer may go on until the last of them reaches the bar's end.
        let (lo, hi) = if various {
            let norms: Vec<f64> = pts.iter().map(|p| self.bar_norm(kind, p.2)).collect();
            let (min, max) = norms.iter().fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
            (f0 - max, f0 + 1.0 - min)
        } else {
            (0.0, 1.0)
        };
        let objs = {
            let mut seen = HashSet::new();
            pts.iter().filter_map(|p| self.owner(p.0)).filter(|o| seen.insert(*o)).collect::<Vec<_>>()
        };
        self.set_dynamic(objs);
        self.gesture = Gesture::Popup { main: m, bar: Bar { kind, x: c.x, top, h, f0, f: f0, lo, hi, pts, pivot, various, pending, single, ticks, t0: self.now, sticky: false, axis: None, ctrl: None } };
        self.dirty = true;
    }

    fn apply_bar(&mut self) {
        let Gesture::Popup { bar, .. } = &self.gesture else { return };
        let bar = bar.clone();
        let now = self.now;
        if let Some((obj, i, g0)) = &bar.single {
            // One point: its handles turn or scale (a rounded corner: its roundness scales).
            let Some(o) = self.doc.get_mut(*obj) else { return };
            let closed = o.is_closed_shape();
            let mut g = g0.clone();
            let rounded = g[*i].round[0] > 0.0 || g[*i].round[1] > 0.0;
            match bar.kind {
                BarKind::Scale if rounded => {
                    let k = 3f64.powf((bar.f - 0.5) * 2.0);
                    g[*i].round = [g0[*i].round[0] * k, g0[*i].round[1] * k];
                }
                BarKind::Rotate | BarKind::Scale if !rounded => {
                    let hs = geom::handle_points(&g, closed);
                    let p = g[*i].p;
                    let (a, k) = if bar.kind == BarKind::Rotate { (-(bar.f - 0.5) * std::f64::consts::TAU, 1.0) } else { (0.0, 3f64.powf((bar.f - 0.5) * 2.0)) };
                    let axis = if bar.kind == BarKind::Scale { bar.scale_axis() } else { None };
                    let win = p + axis_scaled((hs[*i].0 - p).rotate(a), k, axis);
                    let wout = p + axis_scaled((hs[*i].1 - p).rotate(a), k, axis);
                    geom::pin(&mut g, closed, *i, Some(win), Some(wout));
                }
                _ => {}
            }
            if let Some(pt) = o.points.get_mut(*i) {
                pt.take(&g[*i]);
                pt.modified = now;
            }
            o.modified = now;
            let id = *obj;
            self.touched(id);
            return;
        }
        let (tmin, tmax) = (self.sz(self.cfg.min_thickness), self.sz(self.cfg.max_thickness));
        let span = self.sz(self.cfg.max_thickness - self.cfg.min_thickness);
        let df = bar.f - bar.f0;
        for (id, p0, v0) in &bar.pts {
            let Some(pt) = self.point_mut(*id) else { continue };
            match bar.kind {
                // Moved off its value: the curvature set (no roundness, automatic handles); back on it, as it was.
                BarKind::Curvature if df.abs() > 1e-9 => pt.set_curvature(v0 + 2.0 * df),
                BarKind::Curvature => {
                    if let Some(p0) = self.snap.as_ref().and_then(|s| s.iter().flat_map(|o| o.points.iter()).find(|q| q.id == *id)).cloned() {
                        if let Some(pt) = self.point_mut(*id) {
                            *pt = p0;
                        }
                    }
                    continue;
                }
                BarKind::Roundness => {}
                BarKind::Thickness => {
                    pt.thickness = if bar.various { (v0 + df * span).clamp(tmin, tmax) } else { tmin + bar.f.clamp(0.0, 1.0) * (tmax - tmin) };
                }
                BarKind::Rotate => {
                    let a = -(bar.f - 0.5) * std::f64::consts::TAU;
                    pt.set(bar.pivot + (*p0 - bar.pivot).rotate(a));
                }
                BarKind::Scale => {
                    let k = 3f64.powf((bar.f - 0.5) * 2.0);
                    pt.set(bar.pivot + axis_scaled(*p0 - bar.pivot, k, bar.scale_axis()));
                }
            }
            pt.modified = now;
        }
        if bar.kind == BarKind::Roundness {
            for (k, (id, _, v0)) in bar.pts.iter().enumerate() {
                let f = if bar.various { (v0 + df).clamp(0.0, 1.0) } else { bar.f.clamp(0.0, 1.0) };
                match bar.ticks.get(k) {
                    // A tick's side (an even corner: both sides).
                    Some((_, side)) if self.point(*id).is_some_and(|p| !p.even) => {
                        if let Some((oi, pi)) = self.doc.locate(*id) {
                            let o = &mut self.doc.objects[oi];
                            let g = o.gpts();
                            let mut r = o.points[pi].round;
                            r[*side] = geom::reach_of(&g, o.is_closed_shape(), pi, f)[*side];
                            o.points[pi].set_round(r);
                            o.points[pi].modified = now;
                        }
                    }
                    _ => self.set_round_fraction(*id, f),
                }
            }
        }
        for id in self.dynamic.clone() {
            if let Some(o) = self.doc.get_mut(id) {
                o.modified = now;
            }
            self.touched(id);
        }
        // Turned or spread: no object more than half off the screen.
        let ids = self.dynamic.clone();
        self.nudge_on_screen(&ids);
    }

    // ------------------------------------------------------------------ selection

    fn select_all(&mut self) {
        let all: Vec<Id> = self.doc.objects.iter().filter(|o| !self.muted(o)).flat_map(|o| o.points.iter().map(|p| p.id)).filter(|p| !self.hidden.contains(p)).collect();
        let act = self.active.filter(|a| all.contains(a)).or(all.last().copied());
        self.select_only(&all, act);
    }

    fn deselect_other_objects(&mut self) {
        let Some(a) = self.active else { return };
        let Some(o) = self.owner(a) else { return };
        let keep: HashSet<Id> = self.doc.get(o).map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default();
        let sel: Vec<Id> = self.sel.iter().copied().filter(|p| keep.contains(p)).collect();
        self.select_only(&sel, Some(a));
    }

    /// Shift+LButton: the points from the active one to this one, the short way round.
    fn select_path(&mut self, pt: Id) {
        let (Some(a), Some((oi, j))) = (self.active, self.doc.locate(pt)) else {
            self.select_add(pt, true);
            return;
        };
        let o = &self.doc.objects[oi];
        let Some(i) = o.index_of(a) else {
            self.select_add(pt, true);
            return;
        };
        let n = o.points.len();
        let path: Vec<usize> = if o.is_closed_shape() {
            let fwd = (j + n - i) % n;
            let back = (i + n - j) % n;
            if fwd <= back { (0..=fwd).map(|k| (i + k) % n).collect() } else { (0..=back).map(|k| (i + n - k) % n).collect() }
        } else if i <= j {
            (i..=j).collect()
        } else {
            (j..=i).rev().collect()
        };
        let ids: Vec<Id> = path.iter().map(|&k| o.points[k].id).collect();
        for id in ids {
            self.select_add(id, false);
        }
        self.active = Some(pt);
        self.sel_changed();
    }

    fn grow_selection(&mut self) {
        let mut add = Vec::new();
        for o in &self.doc.objects {
            for (i, p) in o.points.iter().enumerate() {
                if self.sel_set.contains(&p.id) {
                    for j in o.neighbours(i) {
                        add.push(o.points[j].id);
                    }
                }
            }
        }
        for id in add {
            self.select_add(id, false);
        }
    }

    fn shrink_selection(&mut self) {
        let mut drop = Vec::new();
        for o in &self.doc.objects {
            for (i, p) in o.points.iter().enumerate() {
                if self.sel_set.contains(&p.id) && (o.neighbours(i).iter().any(|&j| !self.sel_set.contains(&o.points[j].id)) || (o.is_extremity(i) && o.points.len() > 1)) {
                    drop.push(p.id);
                }
            }
        }
        if drop.len() >= self.sel.len() {
            return;
        }
        for id in drop {
            self.deselect(id);
        }
    }

    // ------------------------------------------------------------------ one-shot edits

    fn edit(&mut self, f: impl FnOnce(&mut Editor) -> Option<(String, String)>) {
        self.begin_edit();
        match f(self) {
            Some((action, note)) => {
                if !self.exact_edit {
                    self.fix_pictures();
                }
                self.follow_parents();
                self.scale_rounds();
                let changed: Vec<Id> = self.doc.objects.iter().map(|o| o.id).collect();
                for id in changed {
                    self.touched(id);
                }
                self.base_changed();
                if self.commit(&action, note.clone(), Vec::new()) {
                    self.toast(note, 1200);
                }
                self.fix_selection();
                if !self.busy() && matches!(self.ui, Ui::None) && self.batch.is_none() {
                    let c = self.cursor;
                    self.update_hover(c);
                }
            }
            None => {
                self.snap = None;
            }
        }
    }

    fn undo(&mut self) {
        let now = self.now;
        match self.history.undo(&mut self.doc, now) {
            Some(note) => {
                self.hidden = hidden_in(&self.doc);
                self.all_changed();
                self.effects.push(Effect::Saved);
                self.toast(note, 1400);
            }
            None => self.toast("Nothing to undo", 900),
        }
    }

    fn redo(&mut self) {
        let now = self.now;
        match self.history.redo(&mut self.doc, now) {
            Some(note) => {
                self.hidden = hidden_in(&self.doc);
                self.all_changed();
                self.effects.push(Effect::Saved);
                // What was found out about them after the step was done the first time isn't in it.
                let again = self.history.ops.last().into_iter().flat_map(|o| &o.changes).filter(|c| c.before.as_ref().map(|o| &o.points) != c.after.as_ref().map(|o| &o.points));
                let again: Vec<Id> = again.filter(|c| c.after.is_some()).map(|c| c.id).collect();
                if !again.is_empty() {
                    self.effects.push(Effect::Targets(again));
                }
                self.toast(note, 1400);
            }
            None => self.toast("Nothing to redo", 900),
        }
    }

    fn copy_from_active(&mut self, what: &str) {
        let Some(a) = self.active else {
            self.toast("No active point", 1000);
            return;
        };
        let Some(src) = self.point(a).cloned() else { return };
        let what = what.to_string();
        self.edit(|e| {
            let now = e.now;
            if what == "colour" {
                let color = e.owner(a).and_then(|o| e.doc.get(o)).map(|o| o.color)?;
                for id in e.selected_objects() {
                    if let Some(o) = e.doc.get_mut(id) {
                        o.color = color;
                        o.modified = now;
                    }
                }
                let objs = e.selected_objects();
                return Some(("copied-colour".into(), format!("copied the colour of the active object to {}", e.names(&objs))));
            }
            let f = e.round_fraction(a);
            for id in e.sel.clone() {
                if what == "roundness" {
                    e.set_round_fraction(id, f);
                    continue;
                }
                if let Some(p) = e.point_mut(id) {
                    if what == "curvature" { p.set_curvature(src.curvature) } else { p.thickness = src.thickness }
                    p.modified = now;
                }
            }
            Some((format!("copied-{what}"), format!("copied the active point's {what} to {} points", e.sel.len())))
        });
    }

    fn layer(&mut self, up: bool) {
        let selected: HashSet<Id> = self.selected_objects().into_iter().collect();
        if selected.is_empty() {
            return;
        }
        let ops_before = self.history.ops.len();
        self.layer_move(up, &selected);
        if self.history.ops.len() == ops_before {
            // Nothing moved: say where they are anyway.
            let n = self.doc.objects.len();
            let at: Vec<String> = self.doc.objects.iter().enumerate().filter(|(_, o)| selected.contains(&o.id)).map(|(i, o)| format!("{} layer {}", o.name, i + 1)).collect();
            self.toast(format!("{} of {n} (already at the {})", at.join(", "), if up { "top" } else { "bottom" }), 1500);
        }
    }

    fn layer_move(&mut self, up: bool, selected: &HashSet<Id>) {
        self.edit(|e| {
            let n = e.doc.objects.len();
            if up {
                for i in (0..n.saturating_sub(1)).rev() {
                    if selected.contains(&e.doc.objects[i].id) && !selected.contains(&e.doc.objects[i + 1].id) {
                        e.doc.objects.swap(i, i + 1);
                    }
                }
            } else {
                for i in 1..n {
                    if selected.contains(&e.doc.objects[i].id) && !selected.contains(&e.doc.objects[i - 1].id) {
                        e.doc.objects.swap(i, i - 1);
                    }
                }
            }
            // Where they are now: layer 1 is the bottom one.
            let mut at: Vec<(usize, Id)> = e.doc.objects.iter().enumerate().filter(|(_, o)| selected.contains(&o.id)).map(|(i, o)| (i + 1, o.id)).collect();
            at.sort();
            let ids: Vec<Id> = at.iter().map(|(_, id)| *id).collect();
            let layers: Vec<String> = at.iter().map(|(i, _)| i.to_string()).collect();
            Some((
                "layer".into(),
                format!("moved {} {} in the layer stack: layer{} {} of {}", e.names(&ids), if up { "up" } else { "down" }, if layers.len() == 1 { "" } else { "s" }, layers.join(", "), n),
            ))
        });
    }

    /// Space+Z: an open object becomes an arrow (its head at the extremity
    /// nearest the active point), or an arrow a line.
    fn toggle_arrow(&mut self) {
        let Some(a) = self.active else {
            self.toast("No active point", 1000);
            return;
        };
        let Some(oid) = self.owner(a) else { return };
        self.edit(|e| {
            let now = e.now;
            let scale = e.scale;
            let min_t = e.sz(e.cfg.min_thickness);
            let id_mid = e.doc.ids.point();
            let o = e.doc.get_mut(oid)?;
            if o.is_closed_shape() || o.points.len() < 2 {
                return None;
            }
            if o.arrow {
                o.arrow = false;
                o.modified = now;
                return Some(("arrow".into(), format!("made {} a line", o.name)));
            }
            let ap = o.points[o.index_of(a)?].p();
            let n = o.points.len();
            if ap.dist(o.points[0].p()) < ap.dist(o.points[n - 1].p()) {
                o.points.reverse();
            }
            if o.points.len() == 2 {
                let (p0, p1) = (o.points[0].p(), o.points[1].p());
                let m = (p0 + p1) * 0.5;
                o.points.insert(1, Point::at(id_mid, m, 2.0, 1.0, now));
            }
            let base = o.points.iter().map(|p| p.thickness).fold(0.0, f64::max).max(2.0 * scale);
            let n = o.points.len();
            for (i, p) in o.points.iter_mut().enumerate() {
                p.thickness = if i == 0 { (0.05 * base).max(min_t) } else if i + 1 == n { base } else { 0.8 * base };
                p.modified = now;
            }
            o.arrow = true;
            o.modified = now;
            Some(("arrow".into(), format!("made {} an arrow", o.name)))
        });
    }

    /// F: two open objects with an extremity selected each are joined; else the active point's object
    /// is closed, its points moved out so the closed curve passes where the open one did (corners lie
    /// outside a closed curve). Ctrl+F (`fixed`): the points stay and the curve moves in.
    fn close_or_join(&mut self, fixed: bool) {
        let mut ends: Vec<(Id, bool)> = Vec::new();
        for o in &self.doc.objects {
            if o.is_closed_shape() || o.points.is_empty() {
                continue;
            }
            let n = o.points.len();
            if self.sel_set.contains(&o.points[0].id) {
                ends.push((o.id, true));
            } else if n > 1 && self.sel_set.contains(&o.points[n - 1].id) {
                ends.push((o.id, false));
            }
        }
        let active_obj = self.active.and_then(|a| self.owner(a));
        if ends.len() == 2 {
            let (mut a, mut b) = (ends[0], ends[1]);
            if Some(b.0) == active_obj {
                std::mem::swap(&mut a, &mut b);
            }
            self.edit(|e| {
                let oa = e.doc.get(a.0)?.clone();
                let ob = e.doc.get(b.0)?.clone();
                let joined = model::join(&oa, a.1, &ob, b.1, e.now);
                let ia = e.doc.index(a.0)?;
                e.doc.objects[ia] = joined;
                let ib = e.doc.index(b.0)?;
                e.doc.objects.remove(ib);
                Some(("joined".into(), format!("joined {} and {}", oa.name, ob.name)))
            });
            return;
        }
        let Some(oid) = active_obj else {
            self.toast("F: select an extremity on each of two lines, or make a point active to close its object", 2200);
            return;
        };
        let _ = fixed;
        self.edit(|e| {
            let now = e.now;
            let o = e.doc.get_mut(oid)?;
            if o.closed || o.points.len() < 3 {
                return None;
            }
            // Its points stay where they are and its two ends keep their handles: the curve it had stays.
            let g = geom::close_keeping(&o.gpts());
            for (p, gp) in o.points.iter_mut().zip(&g) {
                if p.handles != gp.handles {
                    p.handles = gp.handles;
                    p.modified = now;
                }
            }
            o.closed = true;
            o.arrow = false;
            o.modified = now;
            Some(("closed".into(), format!("closed {}", o.name)))
        });
    }

    // ------------------------------------------------------------------ copy and paste

    /// Ctrl+C: the selected points only; runs of them become objects of their own on paste.
    /// The selected points copied; false with nothing selected (what was copied before, here or on the clipboard,
    /// stays: a snip's image).
    fn copy(&mut self) -> bool {
        let out = self.selected_parts();
        if out.is_empty() {
            self.toast("Nothing selected to copy", 1000);
            return false;
        }
        let count: usize = out.iter().map(|o| o.points.len()).sum();
        self.clipboard = out;
        self.toast(format!("Copied {count} point{}", if count == 1 { "" } else { "s" }), 1000);
        true
    }

    /// The selected points as objects: whole objects, or each run of selected points as an open object of
    /// its own (its ends keeping their handles), a lone point alone.
    fn selected_parts(&self) -> Vec<Object> {
        let mut out = Vec::new();
        for o in &self.doc.objects {
            let n = o.points.len();
            let sel: Vec<bool> = o.points.iter().map(|p| self.sel_set.contains(&p.id)).collect();
            if !sel.iter().any(|s| *s) {
                continue;
            }
            if sel.iter().all(|s| *s) {
                out.push(o.clone());
                continue;
            }
            if o.is_closed_shape() {
                let g = o.gpts();
                let start = (0..n).find(|&i| !sel[i]).unwrap_or(0);
                let mut k = 1;
                while k <= n {
                    let i = (start + k) % n;
                    if sel[i] {
                        let mut j = i;
                        while sel[(j + 1) % n] && (j + 1) % n != start {
                            j = (j + 1) % n;
                            k += 1;
                        }
                        let mut part = o.clone();
                        part.closed = false;
                        part.arrow = false;
                        part.points = if i == j {
                            let mut p = o.points[i].clone();
                            p.handles = None;
                            p.round = [0.0; 2];
                            vec![p]
                        } else {
                            // The run as an open object of its own, its ends keeping their handles.
                            let mut idx = vec![i];
                            let mut x = i;
                            while x != j {
                                x = (x + 1) % n;
                                idx.push(x);
                            }
                            let gs = geom::run_keeping(&g, true, &idx);
                            idx.iter()
                                .zip(&gs)
                                .map(|(&x, gp)| {
                                    let mut p = o.points[x].clone();
                                    p.take(gp);
                                    p
                                })
                                .collect()
                        };
                        out.push(part);
                    }
                    k += 1;
                }
            } else {
                let mut i = 0;
                while i < n {
                    if sel[i] {
                        let mut j = i;
                        while j + 1 < n && sel[j + 1] {
                            j += 1;
                        }
                        let mut part = o.clone();
                        part.arrow = o.arrow && j + 1 == n && j > i;
                        let idx: Vec<usize> = (i..=j).collect();
                        let gs = geom::run_keeping(&o.gpts(), false, &idx);
                        part.points = idx
                            .iter()
                            .zip(&gs)
                            .map(|(&x, gp)| {
                                let mut p = o.points[x].clone();
                                p.take(gp);
                                p
                            })
                            .collect();
                        out.push(part);
                        i = j + 1;
                    } else {
                        i += 1;
                    }
                }
            }
        }
        out
    }

    /// The objects copied in Drawdoo (Ctrl+V, when the clipboard has no picture or idek): centred on the
    /// pointer, on top, selected.
    pub fn paste(&mut self) {
        self.paste_at(false);
    }

    /// The copied objects pasted on top, selected: centred on the pointer, or (`in_place`, Ctrl+Shift+V)
    /// where they were.
    pub fn paste_at(&mut self, in_place: bool) {
        if self.clipboard.is_empty() {
            self.toast("Nothing copied", 900);
            return;
        }
        let clip = self.clipboard.clone();
        self.paste_objects(&clip, in_place);
    }

    /// Objects pasted on top, selected: centred on the pointer, or (`in_place`) where they are. Those copied in
    /// Drawdoo, or the picture a snip or "Copy image" put on the clipboard (the host has its image in this idek).
    pub fn paste_objects(&mut self, clip: &[Object], in_place: bool) {
        let pts: Vec<V> = clip.iter().flat_map(|o| o.points.iter().map(|p| p.p())).collect();
        if pts.is_empty() {
            return;
        }
        let (lo, hi) = pts.iter().fold((v(f64::MAX, f64::MAX), v(f64::MIN, f64::MIN)), |(lo, hi), p| (v(lo.x.min(p.x), lo.y.min(p.y)), v(hi.x.max(p.x), hi.y.max(p.y))));
        let d = if in_place { v(0.0, 0.0) } else { self.cursor - (lo + hi) * 0.5 };
        let mut new_pts = Vec::new();
        self.edit(|e| {
            let (names, ids) = e.add_copies(clip, d);
            new_pts = ids.into_iter().map(|(_, n)| n).collect();
            Some(("pasted".into(), format!("pasted {}{}", names.join(", "), if in_place { " where it was copied" } else { "" })))
        });
        self.select_only(&new_pts, None);
    }

    /// Copies of `parts` added on top, moved by `d` (new ids, names and times, no parent). Their names, and
    /// their points' (old id, new id).
    fn add_copies(&mut self, parts: &[Object], d: V) -> (Vec<String>, Vec<(Id, Id)>) {
        let now = self.now;
        let mut names = Vec::new();
        let mut ids = Vec::new();
        for c in parts {
            let id = self.doc.ids.object();
            let mut o = c.clone();
            o.id = id;
            o.parent = None;
            o.name = if c.renamed { format!("{} copy", c.name) } else { model::auto_name(c.kind, id) };
            o.created = now;
            o.modified = now;
            for p in &mut o.points {
                let old = p.id;
                p.id = self.doc.ids.point();
                p.x += d.x;
                p.y += d.y;
                p.created = now;
                p.modified = now;
                ids.push((old, p.id));
            }
            // A picture shown in place (Mirror, Edge): its image goes with it.
            if let Some(f) = o.picture.as_mut().and_then(|p| p.frame.as_mut()) {
                f[0][0] += d.x;
                f[0][1] += d.y;
            }
            names.push(o.name.clone());
            self.doc.objects.push(o);
        }
        (names, ids)
    }

    /// Space+M's menu: the selected points mirrored left-right (`x`) or upside down, about `c`; with
    /// Duplicate on, a copy of them (on top, selected), the originals staying. Pictures stay as they are.
    fn mirror(&mut self, x: bool, c: V) {
        if self.sel.is_empty() {
            self.toast("Select points first: Space+M mirrors them", 1400);
            return;
        }
        let dup = self.mirror_dup;
        let flip = move |p: V| if x { v(2.0 * c.x - p.x, p.y) } else { v(p.x, 2.0 * c.y - p.y) };
        let parts: Vec<Object> = if dup { self.selected_parts().into_iter().filter(|o| o.picture.is_none()).collect() } else { Vec::new() };
        let sel: Vec<Id> = self.sel.iter().copied().filter(|id| self.owner(*id).and_then(|o| self.doc.get(o)).is_some_and(|o| o.picture.is_none())).collect();
        if sel.is_empty() {
            self.toast("Pictures are not mirrored", 1400);
            return;
        }
        let old_active = self.active;
        let mut new_sel: Option<(Vec<Id>, Option<Id>)> = None;
        self.edit(|e| {
            let now = e.now;
            let (targets, active) = if dup {
                let (_, ids) = e.add_copies(&parts, v(0.0, 0.0));
                let active = old_active.and_then(|a| ids.iter().find(|(o, _)| *o == a).map(|(_, n)| *n));
                (ids.into_iter().map(|(_, n)| n).collect::<Vec<Id>>(), active)
            } else {
                (sel.clone(), old_active)
            };
            for id in &targets {
                if let Some(p) = e.point_mut(*id) {
                    p.set(flip(p.p()));
                    // A mirror turns the other way round: the handles' turns too.
                    if let Some(h) = &mut p.handles {
                        h.turn = [-h.turn[0], -h.turn[1]];
                    }
                    p.modified = now;
                }
            }
            let objs = e.owners_of(&targets);
            for o in &objs {
                if let Some(o) = e.doc.get_mut(*o) {
                    o.modified = now;
                }
            }
            let n = targets.len();
            let names = e.names(&objs);
            new_sel = Some((targets, active));
            let how = if x { "left-right" } else { "upside down" };
            Some(("mirrored".into(), format!("mirrored {}{n} point{} of {names} {how}", if dup { "a copy of " } else { "" }, if n == 1 { "" } else { "s" })))
        });
        if let Some((pts, active)) = new_sel {
            if dup {
                self.select_only(&pts, active);
            }
        }
    }

    // ------------------------------------------------------------------ pictures (Ctrl+V, CapsLock+D)

    /// A picture that is not selectable: Drawdoo acts as if it were not there (its points show only within
    /// their zone, where RButton brings its menu back).
    pub fn muted(&self, o: &Object) -> bool {
        o.picture.as_ref().is_some_and(|p| !p.selectable)
    }

    /// A CapsLock+D screen picture (its source says so): shown only while Drawdoo is on, so a stale screen never
    /// covers the real one once Drawdoo is off (2026-12-04).
    pub fn is_screen_background(o: &Object) -> bool {
        !o.sticky && o.picture.as_ref().is_some_and(|p| p.source.as_deref() == Some(SCREEN_SOURCE))
    }

    /// A snip: a picture made by the snip (LWin+RButton), whether still sticky or not. Snips go to snip ideks
    /// of their own as long as those hold only snips (the host's store).
    pub fn is_snip(o: &Object) -> bool {
        o.picture.as_ref().is_some_and(|p| p.source.as_deref() == Some(SNIP_SOURCE))
    }

    /// The pictures that show, bottom first: what hides the programs behind them (Mindoo's recodoo looks there):
    /// their object, what they are ("screen": CapsLock+D's, "snip", "picture") and their place (left, top, right,
    /// bottom). `on`: Drawdoo is fully on (CapsLock+D's shows only then). Faint ones (under 10 %) hide nothing.
    pub fn picture_covers(&mut self, on: bool) -> Vec<(Id, &'static str, [f64; 4])> {
        self.prepare();
        let mut out = Vec::new();
        for o in &self.doc.objects {
            let Some(pic) = &o.picture else { continue };
            let screen = Editor::is_screen_background(o);
            if pic.opacity < 10.0 || (screen && !on) {
                continue;
            }
            let Some(g) = self.geo.get(&o.id) else { continue };
            if g.samples.len() < 3 {
                continue;
            }
            let pts: Vec<V> = g.samples.iter().map(|s| s.p).collect();
            let b = pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, p| [a[0].min(p.x), a[1].min(p.y), a[2].max(p.x), a[3].max(p.y)]);
            out.push((o.id, if screen { "screen" } else if Editor::is_snip(o) { "snip" } else { "picture" }, b));
        }
        out
    }

    /// "Parent new objects here" (RButton menu): a picture's own setting, else the object's.
    pub fn parent_here(o: &Object) -> bool {
        o.picture.as_ref().map_or(o.parent_here, |p| p.parent_here)
    }

    /// The aspect-ratio padlock (RButton menu): a picture's own, else the object's.
    pub fn aspect_locked(o: &Object) -> bool {
        o.picture.as_ref().map_or(o.lock_aspect, |p| p.lock_aspect)
    }

    /// A new picture object: `file` (relative to the idek) `w` x `h` pixels, `source` where it came from (a
    /// file's path, or the place a copied image came from). `cover`: the whole desktop, the bottom layer,
    /// not selectable, new objects parented to it (CapsLock+D); else at its own size on the screen (smaller
    /// if it does not fit), centred on the pointer (P).
    pub fn add_picture(&mut self, file: String, w: u32, h: u32, source: Option<String>, cover: bool) -> Option<Id> {
        if w == 0 || h == 0 {
            return None;
        }
        let mut pic = model::Picture::new(file.clone(), w, h);
        pic.source = source.clone();
        let (lt, rb) = if cover {
            pic.selectable = false;
            pic.parent_here = true;
            pic.lock_aspect = true;
            pic.lock_scale = true;
            pic.lock_position = true;
            pic.lock_rotation = true;
            let d = self.desktop;
            (v(d[0], d[1]), v(d[2], d[3]))
        } else {
            let sc = self.screen;
            let (mw, mh) = (0.9 * (sc[2] - sc[0]), 0.9 * (sc[3] - sc[1]));
            let k = (mw / w as f64).min(mh / h as f64).min(1.0);
            let (pw, ph) = (w as f64 * k, h as f64 * k);
            let c = self.cursor;
            let x = (c.x - pw / 2.0).clamp(sc[0], (sc[2] - pw).max(sc[0]));
            let y = (c.y - ph / 2.0).clamp(sc[1], (sc[3] - ph).max(sc[1]));
            (v(x, y), v(x + pw, y + ph))
        };
        let mut new_id = None;
        let name_of = std::path::Path::new(&file).file_name().and_then(|n| n.to_str()).unwrap_or("picture").to_string();
        self.edit(|e| {
            let id = e.doc.ids.object();
            let st = e.settings_for(Group::Picture, id);
            let mut o = Object::new(id, Kind::Picture, e.now);
            o.closed = true;
            // CapsLock+D copies nothing: no border (0 px, see-through), sharp corners.
            let (t, c, f, even) = if cover {
                (0.0, 0.0, 0.0, true)
            } else {
                o.color = e.new_color_of(&st, id);
                (e.sz(st.thick_mid.unwrap_or(1.0)), st.curv_mid.unwrap_or(0.0), st.round.unwrap_or(0.08), st.even.unwrap_or(true))
            };
            if cover {
                o.color[3] = 0.0;
            }
            for q in [lt, v(rb.x, lt.y), rb, v(lt.x, rb.y)] {
                let pt = e.new_point(q, t, c, even);
                o.points.push(pt);
            }
            let g = o.gpts();
            for (i, pt) in o.points.iter_mut().enumerate() {
                pt.round = geom::reach_of(&g, true, i, f);
            }
            let (fw, fh) = (w as f64, h as f64);
            pic.tex = vec![[0.0, 0.0], [fw, 0.0], [fw, fh], [0.0, fh]];
            o.picture = Some(pic);
            if cover {
                e.doc.objects.insert(0, o);
            } else {
                e.doc.objects.push(o);
            }
            new_id = Some(id);
            Some(("picture".into(), format!("added the picture {name_of}{}", if cover { " (the screen, under everything)" } else { "" })))
        });
        if let Some(id) = new_id {
            if !cover {
                let pts: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default();
                let last = pts.last().copied();
                self.select_only(&pts, last);
            }
            let from = source.map(|s| format!(" (from {s})")).unwrap_or_default();
            self.toast(format!("Picture {name_of}{from}"), 2200);
        }
        new_id
    }

    /// The object new objects go to (its "Parent new objects here" on): the topmost one the place is on
    /// (inside a closed shape's outline, within an open one's bounds), else the topmost picture with it on
    /// (a screen picture covers everything anyway).
    fn parent_at(&self, p: V) -> Option<Id> {
        let here: Vec<&Object> = self.doc.objects.iter().rev().filter(|o| Editor::parent_here(o)).collect();
        let on = |o: &Object| {
            let q: Vec<V> = o.points.iter().map(|q| q.p()).collect();
            if o.is_closed_shape() {
                geom::in_polygon(&q, p)
            } else {
                let b = o.point_bounds();
                let m = self.sz(16.0);
                p.x >= b[0] - m && p.x <= b[2] + m && p.y >= b[1] - m && p.y <= b[3] + m
            }
        };
        here.iter().find(|o| on(o)).or(here.iter().find(|o| o.picture.is_some())).map(|o| o.id)
    }

    /// A picture's frame from its corners (top left, top right, bottom right, bottom left): centre, the
    /// width and height vectors.
    fn frame_of(o: &Object) -> Option<(V, V, V)> {
        if o.points.len() != 4 {
            return None;
        }
        let q: Vec<V> = o.points.iter().map(|p| p.p()).collect();
        let c = (q[0] + q[1] + q[2] + q[3]) * 0.25;
        let u = ((q[1] - q[0]) + (q[2] - q[3])) * 0.5;
        let w = ((q[3] - q[0]) + (q[2] - q[1])) * 0.5;
        Some((c, u, w))
    }

    /// The corners of a frame.
    fn corners_of(c: V, u: V, w: V) -> [V; 4] {
        [c - u * 0.5 - w * 0.5, c + u * 0.5 - w * 0.5, c + u * 0.5 + w * 0.5, c - u * 0.5 + w * 0.5]
    }

    /// Objects with the aspect ratio locked (pictures: `fix_pictures`): when a gesture drags some of their
    /// points but not all, the whole object is scaled instead, from the opposite side of its bounds (the
    /// dragged point leads; the larger of its two stretches wins), so it keeps its proportions.
    fn fix_aspect(&mut self) {
        let Gesture::Move { pts, from_pt, .. } = &self.gesture else { return };
        let Some(snap) = self.snap.as_ref() else { return };
        let moving: HashSet<Id> = pts.iter().map(|p| p.0).collect();
        let lead = *from_pt;
        let mut fixes: Vec<(Id, Vec<V>)> = Vec::new();
        for o in &self.doc.objects {
            if o.picture.is_some() || !o.lock_aspect {
                continue;
            }
            let Some(b) = snap.iter().find(|x| x.id == o.id) else { continue };
            if b.points.len() != o.points.len() || o.points.len() < 2 {
                continue;
            }
            let moved: Vec<usize> = (0..o.points.len()).filter(|&i| moving.contains(&o.points[i].id)).collect();
            if moved.is_empty() || moved.len() == o.points.len() {
                continue;
            }
            let i = lead.and_then(|l| moved.iter().copied().find(|&i| o.points[i].id == l)).unwrap_or(moved[0]);
            let old: Vec<V> = b.points.iter().map(|p| p.p()).collect();
            let (x0, x1) = old.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.x), a.1.max(q.x)));
            let (y0, y1) = old.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.y), a.1.max(q.y)));
            let (p0, p1) = (old[i], o.points[i].p());
            let a = v(if p0.x - x0 <= x1 - p0.x { x1 } else { x0 }, if p0.y - y0 <= y1 - p0.y { y1 } else { y0 });
            let stretch = |from: f64, to: f64, at: f64| ((from - at).abs() > 1e-6).then(|| (to - at) / (from - at));
            let k = match (stretch(p0.x, p1.x, a.x), stretch(p0.y, p1.y, a.y)) {
                (Some(kx), Some(ky)) => kx.max(ky),
                (Some(k), None) | (None, Some(k)) => k,
                (None, None) => continue,
            };
            let k = k.max(0.05);
            fixes.push((o.id, old.iter().map(|q| a + (*q - a) * k).collect()));
        }
        let now = self.now;
        for (id, pts) in fixes {
            if let Some(o) = self.doc.get_mut(id) {
                for (p, q) in o.points.iter_mut().zip(pts) {
                    p.set(q);
                    p.modified = now;
                }
            }
            self.touched(id);
        }
    }

    /// Pictures stay rectangles, as their padlocks allow: what a gesture did to a picture's corners is
    /// turned into a move, a turn, a resize (from the opposite corner when one corner was dragged; keeping
    /// the aspect ratio when that is locked), and what a padlock forbids is taken back.
    fn fix_pictures(&mut self) {
        let Some(snap) = self.snap.as_ref() else { return };
        // The points the gesture itself moves (the others may stand where an earlier fix put them).
        let moving: Option<HashSet<Id>> = match &self.gesture {
            Gesture::Move { pts, .. } => Some(pts.iter().map(|p| p.0).collect()),
            Gesture::Popup { bar, .. } => Some(bar.pts.iter().map(|p| p.0).collect()),
            _ => None,
        };
        let mut fixes: Vec<(Id, [V; 4])> = Vec::new();
        let mut frames: Vec<(Id, Option<[[f64; 2]; 3]>)> = Vec::new();
        for o in &self.doc.objects {
            let Some(pic) = &o.picture else { continue };
            let Some(b) = snap.iter().find(|x| x.id == o.id) else { continue };
            if b.points.len() != o.points.len() || b.points.iter().zip(&o.points).all(|(x, y)| x.p() == y.p()) {
                continue;
            }
            if pic.mode != model::PicMode::Clip {
                // The image stays where it is; moved whole (all points by the same step), it goes along.
                let d = o.points[0].p() - b.points[0].p();
                let along = b.points.iter().zip(&o.points).all(|(x, y)| (y.p() - x.p()).dist(d) < 1e-6);
                let f0 = b.picture.as_ref().and_then(|x| x.frame);
                let f = if along { f0.map(|f| [[f[0][0] + d.x, f[0][1] + d.y], f[1], f[2]]) } else { f0 };
                if f != pic.frame {
                    frames.push((o.id, f));
                }
                continue;
            }
            if o.points.len() != 4 {
                continue;
            }
            let Some((c0, u0, w0)) = Editor::frame_of(b) else { continue };
            let old: Vec<V> = b.points.iter().map(|p| p.p()).collect();
            let new: Vec<V> = o.points.iter().map(|p| p.p()).collect();
            let moved: Vec<usize> = match &moving {
                Some(set) => (0..4).filter(|&i| set.contains(&o.points[i].id)).collect(),
                None => (0..4).filter(|&i| old[i].dist(new[i]) > 1e-6).collect(),
            };
            let t = Similarity::between(b, o, 1.0);
            let similar = moved.len() == 4 && old.iter().zip(&new).all(|(a, n)| t.apply(*a).dist(*n) <= 0.5);
            if !similar && !pic.lock_aspect && !pic.lock_scale {
                // Clip with the aspect ratio free: some corners moved distort the image (they stay as moved;
                // the others where they were).
                let back: Vec<V> = (0..4).map(|i| if moved.contains(&i) { new[i] } else { old[i] }).collect();
                if back.iter().zip(&new).any(|(a, b)| a.dist(*b) > 1e-9) {
                    fixes.push((o.id, [back[0], back[1], back[2], back[3]]));
                }
                continue;
            }
            let (mut c, mut u, mut w);
            if similar {
                // Moved, turned or scaled whole.
                let angle = if pic.lock_rotation { 0.0 } else { t.angle };
                let k = if pic.lock_scale { 1.0 } else { t.k };
                if (pic.lock_rotation && t.angle.abs() > 1e-6) || (pic.lock_scale && (t.k - 1.0).abs() > 1e-6) {
                    // A turn or a resize it may not take: the gesture leaves it be.
                    c = c0;
                    u = u0;
                    w = w0;
                } else {
                    c = if pic.lock_position { c0 } else { t.apply(c0) };
                    u = u0.rotate(angle) * k;
                    w = w0.rotate(angle) * k;
                }
            } else {
                // Corners dragged: a resize, from the opposite corner (from its centre if its place is
                // locked), in the picture's own directions.
                let (ux, wx) = (u0.norm(), w0.norm());
                let (lu, lw) = (u0.len(), w0.len());
                c = c0;
                u = u0;
                w = w0;
                if !pic.lock_scale && moved.len() == 1 {
                    let i = moved[0];
                    let anchor = if pic.lock_position { c0 } else { old[(i + 2) % 4] };
                    let d = new[i] - anchor;
                    let half = if pic.lock_position { 2.0 } else { 1.0 };
                    let (mut nu, mut nw) = ((d.dot(ux)).abs() * half, (d.dot(wx)).abs() * half);
                    if pic.lock_aspect {
                        let k = (nu / lu.max(1e-9)).max(nw / lw.max(1e-9)).max(8.0 / lu.max(lw).max(1e-9));
                        nu = lu * k;
                        nw = lw * k;
                    }
                    let (nu, nw) = (nu.max(4.0), nw.max(4.0));
                    u = ux * nu;
                    w = wx * nw;
                    c = if pic.lock_position {
                        c0
                    } else {
                        // The opposite corner stays where it was.
                        let sign = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
                        let (su, sw) = (sign((old[i] - anchor).dot(ux)), sign((old[i] - anchor).dot(wx)));
                        anchor + ux * (su * nu / 2.0) + wx * (sw * nw / 2.0)
                    };
                }
            }
            let fixed = Editor::corners_of(c, u, w);
            if fixed.iter().zip(&new).any(|(a, b)| a.dist(*b) > 1e-9) {
                fixes.push((o.id, fixed));
            }
        }
        for (id, pts) in fixes {
            let now = self.now;
            if let Some(o) = self.doc.get_mut(id) {
                for (p, q) in o.points.iter_mut().zip(pts) {
                    p.set(q);
                    p.modified = now;
                }
            }
            self.touched(id);
        }
        for (id, f) in frames {
            if let Some(pic) = self.doc.get_mut(id).and_then(|o| o.picture.as_mut()) {
                pic.frame = f;
            }
            self.touched(id);
        }
    }

    /// A picture's menu (RButton on it).
    fn picture_action(&mut self, key: char, target: Option<Id>, at: V) {
        let Some(t) = target else { return };
        let toggle = |e: &mut Editor, f: &dyn Fn(&mut model::Picture) -> String| {
            let mut note = String::new();
            e.edit(|e| {
                let o = e.doc.get_mut(t)?;
                let pic = o.picture.as_mut()?;
                note = f(pic);
                o.modified = e.now;
                Some(("picture".into(), note.clone()))
            });
        };
        match key {
            'a' => toggle(self, &|p| {
                p.lock_aspect = !p.lock_aspect;
                format!("the aspect ratio {}", if p.lock_aspect { "locked" } else { "free" })
            }),
            's' => toggle(self, &|p| {
                p.lock_scale = !p.lock_scale;
                format!("the scale {}", if p.lock_scale { "locked" } else { "free" })
            }),
            'p' => toggle(self, &|p| {
                p.lock_position = !p.lock_position;
                format!("the position {}", if p.lock_position { "locked" } else { "free" })
            }),
            'r' => toggle(self, &|p| {
                p.lock_rotation = !p.lock_rotation;
                format!("the rotation {}", if p.lock_rotation { "locked" } else { "free" })
            }),
            'l' => self.set_pic_mode(t, model::PicMode::Clip),
            'm' => self.set_pic_mode(t, model::PicMode::Mirror),
            'd' => self.set_pic_mode(t, model::PicMode::Edge),
            'h' => toggle(self, &|p| {
                p.parent_here = !p.parent_here;
                if p.parent_here { "new objects parented to it".into() } else { "new objects not parented to it".into() }
            }),
            'e' => {
                toggle(self, &|p| {
                    p.selectable = !p.selectable;
                    if p.selectable {
                        // Selectable again: every padlock locked.
                        p.lock_aspect = true;
                        p.lock_scale = true;
                        p.lock_position = true;
                        p.lock_rotation = true;
                        "selectable (its padlocks all locked)".into()
                    } else {
                        "not selectable".into()
                    }
                });
                let muted = self.doc.get(t).is_some_and(|o| self.muted(o));
                if muted {
                    let ids: Vec<Id> = self.doc.get(t).map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default();
                    for id in ids {
                        self.deselect(id);
                    }
                }
            }
            'f' => self.fit_picture(t),
            'i' => self.effects.push(Effect::CopyPicture(t)),
            _ => self.context_action(key, Some(t), None, at),
        }
    }

    /// Fit to screen, as the aspect-ratio padlock says (2026-12-04): locked, as large as fits the screen it is on
    /// keeping the ratio it is shown at (its frame's, which may differ from the image file's after its corners
    /// were dragged with the ratio free), centred; free, stretched over the whole screen. Not turned. Its other
    /// padlocks don't hold it back (it was asked for), and `fix_pictures` leaves the result be: a distorted
    /// picture fitted with the ratio locked is no turn or scale of what it was, and was taken back before.
    /// Mirror and Edge: the image is fitted with it.
    fn fit_picture(&mut self, t: Id) {
        let Some(o) = self.doc.get(t) else { return };
        let Some((_, u, w)) = Editor::frame_of(o) else { return };
        let locked = Editor::aspect_locked(o);
        let sc = self.screen_of(o);
        let (sw, sh) = (sc[2] - sc[0], sc[3] - sc[1]);
        let (lu, lw) = (u.len().max(1e-9), w.len().max(1e-9));
        let (fw, fh) = if locked {
            let k = (sw / lu).min(sh / lw);
            (lu * k, lw * k)
        } else {
            (sw, sh)
        };
        let centre = v((sc[0] + sc[2]) / 2.0, (sc[1] + sc[3]) / 2.0);
        let pts = Editor::corners_of(centre, v(fw, 0.0), v(0.0, fh));
        self.exact_edit = true;
        self.edit(|e| {
            let now = e.now;
            let o = e.doc.get_mut(t)?;
            for (p, q) in o.points.iter_mut().zip(pts) {
                p.set(q);
                p.modified = now;
            }
            if let Some(pic) = o.picture.as_mut() {
                if pic.mode != model::PicMode::Clip {
                    pic.frame = Some([[pts[0].x, pts[0].y], [fw, 0.0], [0.0, fh]]);
                }
            }
            o.modified = now;
            Some(("picture".into(), format!("fitted {} to the screen{}", o.name, if locked { ", its aspect ratio kept" } else { ", stretched over it" })))
        });
        self.exact_edit = false;
    }

    // ------------------------------------------------------------------ parenting (T)

    /// The objects above `id` (its parent, the parent's parent...).
    fn ancestors(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut cur = self.doc.get(id).and_then(|o| o.parent);
        while let Some(p) = cur {
            if out.contains(&p) || p == id {
                break;
            }
            out.push(p);
            cur = self.doc.get(p).and_then(|o| o.parent);
        }
        out
    }

    /// T: the objects with a selected point (but the active point's own) become children of the active
    /// point's object, centre to centre: they move, turn and scale with it. Not an object's own ancestor.
    fn parent_to_active(&mut self) {
        let Some(pa) = self.active.and_then(|a| self.owner(a)) else {
            self.toast("No active point: T parents the objects with a selected point to the active point's object", 2000);
            return;
        };
        let kids: Vec<Id> = self.selected_objects().into_iter().filter(|id| *id != pa).collect();
        if kids.is_empty() {
            self.toast("Select points of the objects to parent, and make a point of the parent active", 1800);
            return;
        }
        let up = self.ancestors(pa);
        self.edit(|e| {
            let now = e.now;
            let mut done = Vec::new();
            for k in &kids {
                if up.contains(k) {
                    continue;
                }
                if let Some(o) = e.doc.get_mut(*k) {
                    if o.parent != Some(pa) {
                        o.parent = Some(pa);
                        o.modified = now;
                        done.push(*k);
                    }
                }
            }
            if done.is_empty() {
                return None;
            }
            let skipped = kids.len() - done.len();
            let pname = e.doc.get(pa).map(|o| o.name.clone()).unwrap_or_default();
            let more = if skipped > 0 { format!(" ({skipped} already its child or its parent)") } else { String::new() };
            Some(("parented".into(), format!("parented {} to {pname}{more}", e.names(&done))))
        });
        self.edit_changed();
    }

    /// Alt+T: the objects with a selected point lose their parent and their children.
    fn cut_links(&mut self) {
        let objs: HashSet<Id> = self.selected_objects().into_iter().collect();
        if objs.is_empty() {
            self.toast("Select points of the objects whose parent links go", 1400);
            return;
        }
        self.edit(|e| {
            let now = e.now;
            let mut cut = Vec::new();
            for o in &mut e.doc.objects {
                if o.parent.is_some_and(|p| objs.contains(&o.id) || objs.contains(&p)) {
                    o.parent = None;
                    o.modified = now;
                    cut.push(o.id);
                }
            }
            if cut.is_empty() {
                return None;
            }
            Some(("unparented".into(), format!("cut the parent links of {}", e.names(&cut))))
        });
        self.edit_changed();
    }

    /// The links to draw (Tab+T): each child's centre, its parent's centre, and whether the parent has the
    /// active point.
    pub fn parent_links(&self) -> Vec<(Id, V, Id, V, bool)> {
        if !self.parent_lines {
            return Vec::new();
        }
        let act = self.active.and_then(|a| self.owner(a));
        let centre = |o: &Object| -> V {
            let b = match self.geo.get(&o.id) {
                Some(g) if o.points.len() >= 2 => g.bbox,
                _ => o.point_bounds(),
            };
            v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
        };
        self.doc
            .objects
            .iter()
            .filter_map(|o| {
                let p = self.doc.get(o.parent?)?;
                Some((o.id, centre(o), p.id, centre(p), act == Some(p.id)))
            })
            .collect()
    }

    /// Children follow their parents through the gesture (or the edit) under way: a parent moved, turned or
    /// scaled as a whole takes its children along exactly (the same move, turn and scale); a parent whose
    /// shape changed takes them along by its centre. A child edited itself in the same gesture goes its own
    /// way (and takes its own children).
    fn follow_parents(&mut self) {
        if !self.doc.objects.iter().any(|o| o.parent.is_some()) {
            return;
        }
        let Some(snap) = self.snap.as_ref() else { return };
        let before: HashMap<Id, &Object> = snap.iter().map(|o| (o.id, o)).collect();
        let changed: HashSet<Id> = self
            .doc
            .objects
            .iter()
            .filter(|o| !self.followers.contains(&o.id) && before.get(&o.id).is_none_or(|b| b.points != o.points))
            .map(|o| o.id)
            .collect();
        if changed.is_empty() {
            return;
        }
        let parent_of: HashMap<Id, Id> = self.doc.objects.iter().filter_map(|o| o.parent.map(|p| (o.id, p))).collect();
        // Each follower and the changed ancestor it follows.
        let mut follow: Vec<(Id, Id)> = Vec::new();
        for o in &self.doc.objects {
            if changed.contains(&o.id) || !before.contains_key(&o.id) {
                continue;
            }
            let mut cur = parent_of.get(&o.id).copied();
            let mut guard = 0;
            while let Some(p) = cur {
                if changed.contains(&p) {
                    follow.push((o.id, p));
                    break;
                }
                cur = parent_of.get(&p).copied();
                guard += 1;
                if guard > 64 {
                    break;
                }
            }
        }
        if follow.is_empty() {
            return;
        }
        // Each moved parent's change, as a function of a place.
        let mut moves: HashMap<Id, Similarity> = HashMap::new();
        for &(_, p) in &follow {
            if moves.contains_key(&p) {
                continue;
            }
            let (Some(b), Some(a)) = (before.get(&p), self.doc.get(p)) else { continue };
            moves.insert(p, Similarity::between(b, a, self.scale));
        }
        let now = self.now;
        let mut moved = Vec::new();
        for (kid, p) in follow {
            let (Some(t), Some(b)) = (moves.get(&p), before.get(&kid)) else { continue };
            let pts: Vec<V> = b.points.iter().map(|q| t.apply(q.p())).collect();
            if let Some(o) = self.doc.get_mut(kid) {
                let mut any = false;
                for (q, np) in o.points.iter_mut().zip(&pts) {
                    if q.p().dist(*np) > 1e-9 {
                        q.set(*np);
                        q.modified = now;
                        any = true;
                    }
                }
                if any || o.points.iter().zip(&b.points).any(|(x, y)| x.p() != y.p()) {
                    o.modified = now;
                    moved.push(kid);
                }
            }
        }
        for id in moved {
            self.followers.insert(id);
            self.touched(id);
            self.add_dynamic(id);
        }
    }

    /// An object scaled whole (E, the wheel's E, a corner of one with its aspect ratio locked, with its parent, back
    /// to its size as made, fitted to the screen) stays the same object: its corners' roundness, kept in pixels,
    /// scales with it. Worked out from how it was when the gesture began, or when its roundness was last changed
    /// within it. Points moved in any other way leave the roundness as it is.
    fn scale_rounds(&mut self) {
        let busy = self.busy();
        let rounded = |o: &Object| o.points.iter().any(|p| p.round != [0.0; 2]);
        let ids: Vec<Id> = self.doc.objects.iter().filter(|o| (!busy || self.dynamic.contains(&o.id)) && (rounded(o) || self.rounds.contains_key(&o.id))).map(|o| o.id).collect();
        if ids.is_empty() {
            return;
        }
        let Some(snap) = self.snap.as_ref() else { return };
        // E held to X or Y: the objects with every point in it.
        let axis: Option<HashSet<Id>> = match &self.gesture {
            Gesture::Popup { bar, .. } if bar.kind == BarKind::Scale && bar.scale_axis().is_some() => Some(bar.pts.iter().map(|p| p.0).collect()),
            _ => None,
        };
        let same = |a: &[GPt], b: &[GPt]| a.iter().zip(b).all(|(x, y)| x.round == y.round && x.even == y.even);
        let mut set: Vec<(Id, Vec<[f64; 2]>)> = Vec::new();
        for id in ids {
            let (Some(b), Some(o)) = (snap.iter().find(|x| x.id == id), self.doc.get(id)) else { continue };
            if b.points.len() != o.points.len() {
                self.rounds.remove(&id);
                continue;
            }
            let mut g = o.gpts();
            let r = self.rounds.entry(id).or_insert_with(|| Rounds { from: b.gpts(), last: b.gpts() });
            if !same(&r.last, &g) {
                // Its roundness changed meanwhile, at the size it had then.
                r.from = r.last.iter().zip(&g).map(|(l, n)| GPt { p: l.p, ..*n }).collect();
            }
            let whole = self.exact_edit || axis.as_ref().is_some_and(|a| o.points.iter().all(|p| a.contains(&p.id))) || Similarity::scale_of(&r.from, &g).is_some();
            let want: Vec<[f64; 2]> = if whole { geom::scaled_rounds(&r.from, &g, o.is_closed_shape()) } else { r.from.iter().map(|q| q.round).collect() };
            if g.iter().zip(&want).any(|(q, w)| q.round != *w) {
                set.push((id, want.clone()));
            }
            for (q, w) in g.iter_mut().zip(want) {
                q.round = w;
            }
            r.last = g;
        }
        let now = self.now;
        for (id, rounds) in set {
            if let Some(o) = self.doc.get_mut(id) {
                for (p, r) in o.points.iter_mut().zip(rounds) {
                    if p.round != r {
                        p.round = r;
                        p.modified = now;
                    }
                }
                o.modified = now;
            }
            self.touched(id);
        }
    }

    // ------------------------------------------------------------------ the context menu (RButton)

    /// The object at a place: a point's, an end's or a curve's within their zones, else the topmost
    /// closed shape it is inside.
    fn object_at(&mut self, p: V) -> Option<Id> {
        // A picture that is not selectable answers only on its points (to bring its menu back).
        for o in self.doc.objects.iter().rev() {
            if self.muted(o) && o.points.iter().enumerate().any(|(i, q)| q.p().dist(p) <= self.sel_radius(o, i)) {
                return Some(o.id);
            }
        }
        match self.hit(p, true) {
            Hit::Point { obj, .. } | Hit::Extend { obj, .. } | Hit::Curve { obj, .. } => Some(obj),
            Hit::Outer => {
                self.prepare();
                self.doc.objects.iter().rev().find(|o| o.is_closed_shape() && !self.muted(o) && self.geo.get(&o.id).is_some_and(|g| geom::inside(&g.samples, p))).map(|o| o.id)
            }
        }
    }

    /// RButton clicked: a menu of what can be done with the handle or tick there, or with the object there
    /// (a picture's own menu for a picture; on a point, its handles and roundness too), or on the empty screen.
    fn open_context_menu(&mut self, p: V) {
        self.menu_pt = None;
        match self.grip_under(p) {
            Some(Grip::Handle { obj, pt, side }) => {
                self.menu_pt = Some((pt, side));
                return self.open_menu(MenuKind::Handle, Some(obj), p);
            }
            Some(Grip::Tick { obj, pt, side }) => {
                self.menu_pt = Some((pt, side));
                return self.open_menu(MenuKind::Tick, Some(obj), p);
            }
            None => {}
        }
        if let Hit::Point { pt, .. } = self.hit(p, false) {
            self.menu_pt = Some((pt, 0));
        }
        let target = self.object_at(p);
        if target.and_then(|id| self.doc.get(id)).is_some_and(|o| o.picture.is_some()) {
            return self.open_menu(MenuKind::Picture, target, p);
        }
        self.open_menu(MenuKind::Context, target, p);
    }

    /// One of the small menus, near `p`: RButton's (about `target`, or the empty screen), F3's, Space+N's,
    /// a picture's. Each item has a short label (its name and its state) and says what it does in a tooltip
    /// while the pointer is over it (2026-12-04: the explanations made the menus wide and slow to read).
    fn open_menu(&mut self, kind: MenuKind, target: Option<Id>, p: V) {
        let mut labels: Vec<Item> = Vec::new();
        let title;
        let on_off = |b: bool| if b { "On" } else { "Off" };
        if kind == MenuKind::Art {
            title = "Look (F5)".into();
            let now = |a: Art| if self.art == a { " (on)" } else { "" };
            let rec = " While a recodoo records, recordings get smooth strokes; the look comes back when it ends.";
            labels.push(item('d', format!("Default{}", now(Art::None)), true, format!("Smooth strokes, as drawn.{rec}")));
            labels.push(item('g', format!("Glitch{}", now(Art::Glitch)), true, format!("The drawing as glitchy flat-colour pixels.{rec}")));
            labels.push(item('s', format!("Scribbles{}", now(Art::Scribbles)), true, format!("The drawing as a pencil sketch.{rec}")));
            return self.show_menu(kind, title, labels, target, p);
        }
        if kind == MenuKind::Capture {
            return self.open_capture_menu(p);
        }
        if kind == MenuKind::File {
            title = format!("Space {}", self.idek_name);
            labels.push(item('o', "Open a space...", true, "Another space (a folder of drawdoos and their pictures) in its place, chosen in a Windows dialog."));
            labels.push(item('s', "Save as...", true, "This space saved as a new one: a new folder of the name given, which is then the one open."));
            labels.push(item('i', "Import a space...", true, "Another space's drawdoos and pictures added to this one."));
            labels.push(item('d', "Import drawdoos...", true, "The objects of drawdoo files added to this drawdoo."));
            labels.push(item('p', "Import pictures...", true, "Picture files added to this drawdoo."));
            labels.push(item('r', "Recent spaces", true, "The spaces changed last, newest first (F1 until 2026-12-04): a click, or Up / Down and Enter, opens one."));
            labels.push(item('n', "Rename... (Space+N)", true, "This drawdoo, or its space, gets another name."));
            labels.push(item('t', format!("Tips bar: {}", on_off(self.tips)), true, "The keys that matter now, in a bar along the bottom of the screen."));
            return self.show_menu(kind, title, labels, target, p);
        }
        if kind == MenuKind::Rename {
            title = "Rename".into();
            labels.push(item('d', format!("Drawdoo: {}", self.doc.name), true, "This drawing's file gets a new name."));
            labels.push(item('i', format!("Space: {}", self.idek_name), true, "The space's folder gets a new name."));
            return self.show_menu(kind, title, labels, target, p);
        }
        if kind == MenuKind::Mirror {
            title = "Mirror the selected points".into();
            let some = !self.sel.is_empty();
            labels.push(item('d', format!("Duplicate: {}", on_off(self.mirror_dup)), true, "On: a mirrored copy is added and the selected points stay. Off: they are mirrored themselves."));
            labels.push(item('1', "X on their centre", some, "Left to right, round the centre of the selected points."));
            labels.push(item('2', "Y on their centre", some, "Upside down, round the centre of the selected points."));
            labels.push(item('3', "X on the active point", some && self.active.is_some(), "Left to right, round the active point."));
            labels.push(item('4', "Y on the active point", some && self.active.is_some(), "Upside down, round the active point."));
            labels.push(item('5', "X on the pointer", some, "Left to right, round the pointer: press 5 with the pointer there."));
            labels.push(item('6', "Y on the pointer", some, "Upside down, round the pointer: press 6 with the pointer there."));
            return self.show_menu(kind, title, labels, target, p);
        }
        if kind == MenuKind::Handle || kind == MenuKind::Tick {
            let Some(o) = target.and_then(|id| self.doc.get(id)) else { return };
            let Some((pt, _)) = self.menu_pt else { return };
            let Some(q) = self.point(pt) else { return };
            if kind == MenuKind::Handle {
                title = format!("A handle of {}", o.name);
                let custom = q.handles.is_some();
                labels.push(item('a', "Align the handles (LWin+Lmouse)", q.handles.is_some_and(|h| !h.aligned()), "This point's two handles on one line, so the curve goes smoothly through it (LWin+Lmouse: the selected points')."));
                labels.push(item('u', "Automatic handles", custom, "The handles set by hand go: Drawdoo sets them from the curvature again."));
                labels.push(item('z', "Length 0", true, "This handle's length 0: the curve leaves the point straight on this side."));
                labels.push(item('k', "Sharp (LWin+Rmouse)", custom || q.curvature != 0.0, "Curvature 0, handles automatic: a corner."));
                labels.push(item('m', "Smooth", custom || q.curvature != 1.0, "Curvature 1, handles automatic: the curve rounds through the point."));
            } else {
                title = format!("A rounded corner of {}", o.name);
                labels.push(item('e', "Even (Ctrl+drag)", true, "The other side rounded as much as this one."));
                labels.push(item('f', "Free (Shift+drag)", q.even, "Each side rounded by itself."));
                labels.push(item('x', "This side off (X)", true, "This side's roundness 0."));
                labels.push(item('o', "Roundness off", true, "The corner sharp again, both sides."));
                labels.push(item('b', "As two points (LWin+click)", true, "The rounded corner becomes two points, where its curve begins and ends."));
            }
            return self.show_menu(kind, title, labels, target, p);
        }
        if kind == MenuKind::Picture {
            let Some(o) = target.and_then(|id| self.doc.get(id)) else { return };
            let Some(pic) = o.picture.clone() else { return };
            title = o.name.clone();
            let lock = |b: bool| if b { "locked" } else { "free" };
            labels.push(item('i', "Copy image", true, "On the clipboard: other programs paste the image as it shows here; pasted in Drawdoo (Ctrl+V), another picture like this one."));
            labels.push(item('a', format!("Aspect ratio: {}", lock(pic.lock_aspect)), true, "Locked: a dragged corner resizes it whole, its proportions kept. Free: a dragged corner stretches it (distorts it, in Clip)."));
            labels.push(item('s', format!("Scale: {}", lock(pic.lock_scale)), true, "Locked: it keeps its size; drags move it, never resize it."));
            labels.push(item('p', format!("Position: {}", lock(pic.lock_position)), true, "Locked: it stays where it is; a dragged corner resizes it round its centre."));
            labels.push(item('r', format!("Rotation: {}", lock(pic.lock_rotation)), true, "Locked: it is never turned."));
            labels.push(item('h', format!("Parent new objects here: {}", on_off(pic.parent_here)), true, "On: objects drawn on it become its children, and move, turn and scale with it."));
            labels.push(item('t', format!("Sticky: {}", on_off(o.sticky)), true, STICKY_TIP));
            if self.over_screen {
                labels.push(item('g', "Fill with the screen", true, "What is on the screen under it becomes its picture (without the drawdoo): a square or rectangle shows it as it is, another shape mirrors it round its edges."));
            }
            labels.push(item('f', "Fit to screen", true, "As large as the screen it is on, centred, not turned: the ratio it is shown at kept if its aspect ratio is locked, else stretched over the whole screen."));
            let on = |m: model::PicMode| if pic.mode == m { " (on)" } else { "" };
            labels.push(item('l', format!("Clip{}", on(model::PicMode::Clip)), true, "The image on its points, distorted with them."));
            labels.push(item('m', format!("Mirror{}", on(model::PicMode::Mirror)), true, "The image in place, mirrored round it: moving the points shows more or less of the mirrored copies."));
            labels.push(item('d', format!("Edge{}", on(model::PicMode::Edge)), true, "The image in place, its edge pixels repeated round it."));
            labels.push(item('e', format!("Selectable: {}", on_off(pic.selectable)), true, "Off: Drawdoo acts as if it were not there (clicks pass it, Ctrl+A skips it); turned on again, all its padlocks lock."));
            labels.push(item('n', "Rename (N)", true, "Its name: shown with Space+N, and in the drawdoo's description."));
            labels.push(item('w', "Comment (Space+C)", true, "A text that shows below it (Tab+C: on or off), and in the drawdoo's description."));
            labels.push(item('c', "Colours (4)", pic.selectable, "Hue, saturation, value and opacity, as Blender's Hue/Saturation/Value node."));
            labels.push(item('1', "Layer up (Tab+1)", pic.selectable, "One layer up: over the object above it."));
            labels.push(item('2', "Layer down (Tab+2)", pic.selectable, "One layer down: under the object below it."));
            labels.push(item('x', "Delete", pic.selectable, "It goes (Ctrl+Z brings it back)."));
            return self.show_menu(kind, title, labels, target, p);
        }
        match target.and_then(|id| self.doc.get(id)) {
            Some(o) => {
                title = o.name.clone();
                let open = !o.is_closed_shape();
                labels.push(item('n', "Rename (N)", true, "Its name: shown with Space+N, and in the drawdoo's description."));
                labels.push(item('w', "Comment (Space+C)", true, "A text that shows below it (Tab+C: on or off), and in the drawdoo's description."));
                labels.push(item('c', "Colour (4)", true, "Its line's colour, and the inside's for a closed shape."));
                labels.push(item('a', "Select all (Tab+A)", true, "All its points selected."));
                labels.push(item('l', format!("Aspect ratio: {}", if o.lock_aspect { "locked" } else { "free" }), true, "Locked: dragging some of its points scales it whole, its proportions kept."));
                labels.push(item('p', format!("Parent new objects here: {}", on_off(o.parent_here)), true, "On: new objects drawn inside it (a closed shape) or near it (an open line) become its children."));
                labels.push(item('t', format!("Sticky: {}", on_off(o.sticky)), true, STICKY_TIP));
                if !open && self.over_screen {
                    labels.push(item('g', "Fill with the screen", true, "What is on the screen under it becomes its picture (without the drawdoo): a square or rectangle shows it as it is, another shape mirrors it round its edges."));
                }
                if open && o.points.len() >= 3 {
                    labels.push(item('f', "Close (F)", true, "Its ends joined: the open line becomes a closed shape."));
                }
                if open && o.points.len() >= 2 {
                    labels.push(if o.arrow { item('z', "Line (Space+Z)", true, "A plain line again: no arrow head.") } else { item('z', "Arrow (Space+Z)", true, "An arrow: its last point becomes the head.") });
                }
                labels.push(item('1', "Layer up (Tab+1)", true, "One layer up: over the object above it."));
                labels.push(item('2', "Layer down (Tab+2)", true, "One layer down: under the object below it."));
                labels.push(item('x', "Delete", true, "It goes (Ctrl+Z brings it back)."));
                if !o.comments.is_empty() {
                    let n = o.comments.len();
                    labels.push(item('y', format!("Delete comment{}", if n == 1 { "" } else { "s" }), true, format!("Its {n} comment{} go{} (Space+C adds one).", if n == 1 { "" } else { "s" }, if n == 1 { "es" } else { "" })));
                }
                // On a point: its handles and roundness (the selected points' when it is one of them).
                if let Some(q) = self.menu_pt.and_then(|(pt, _)| self.point(pt)) {
                    let many = self.sel_set.contains(&q.id) && self.sel.len() > 1;
                    let pts = if many { self.sel.clone() } else { vec![q.id] };
                    let whose = if many { format!(" ({} points)", pts.len()) } else { String::new() };
                    let to = if many { format!("The {} selected points'", pts.len()) } else { "This point's".to_string() };
                    let any = |f: &dyn Fn(&Point) -> bool| pts.iter().filter_map(|id| self.point(*id)).any(f);
                    labels.push(item('h', format!("Align handles{whose} (LWin+Lmouse)"), any(&|p| p.handles.is_some_and(|h| !h.aligned())), format!("{to} two handles on one line, so the curve goes smoothly through.")));
                    labels.push(item('u', format!("Automatic handles{whose}"), any(&|p| p.handles.is_some()), format!("{to} handles set by hand go: Drawdoo sets them from the curvature again.")));
                    labels.push(item('k', format!("Sharp{whose} (LWin+Rmouse)"), true, format!("{to} curvature 0, handles automatic: corners.")));
                    labels.push(item('m', format!("Smooth{whose}"), true, format!("{to} curvature 1, handles automatic: the curve rounds through.")));
                    labels.push(item('o', format!("Roundness off{whose}"), any(&|p| p.round != [0.0; 2]), format!("{to} rounded corners sharp again.")));
                    labels.push(item('e', format!("Even roundness{whose}"), any(&|p| !p.even), format!("{to} two sides rounded as much as each other.")));
                    labels.push(item('r', format!("Free roundness{whose}"), any(&|p| p.even), format!("{to} two sides rounded each by itself.")));
                    if q.round != [0.0; 2] {
                        labels.push(item('b', "As two points (Alt+X)", true, "This rounded corner becomes two points, where its curve begins and ends."));
                    }
                }
            }
            None => {
                title = "Drawdoo".into();
                labels.push(item('v', "Paste points (Ctrl+V)", !self.clipboard.is_empty(), "The points copied with Ctrl+C, pasted centred on the pointer."));
                labels.push(item('p', "Paste a picture (Ctrl+V)", true, "The picture (or picture files) on the clipboard, pasted centred on the pointer."));
                labels.push(item('a', "Select all (Ctrl+A)", !self.doc.objects.is_empty(), "Every point of every object selected."));
                labels.push(item('e', "Select nothing (Alt+A)", !self.sel.is_empty(), "Nothing selected."));
                labels.push(item('d', "Defaults (F4)", true, "The defaults of new objects: each kind's colour, thickness, curvature."));
                labels.push(item('r', "Recent spaces", true, "The spaces changed last, newest first: a click, or Up / Down and Enter, opens one (also in F3's menu)."));
                labels.push(item('n', "Rename... (Space+N)", true, "The drawdoo, or its space, gets another name."));
                labels.push(item('o', "Space (F3)", true, "F3's menu: open a space, save it as a new one, import, the recent spaces, the tips bar."));
                labels.push(item('k', "Keys (CapsLock)", true, "The cheat sheet: every key and what it does."));
            }
        }
        self.show_menu(kind, title, labels, target, p);
    }

    fn show_menu(&mut self, kind: MenuKind, title: String, labels: Vec<Item>, target: Option<Id>, p: V) {
        let s = self.scale;
        // As wide as its longest label (about 7.4 px a character at 13.5 px, plus its indent), the title's, or
        // 220 px.
        let chars = labels.iter().map(|l| l.label.chars().count() + MENU_INDENT_CHARS * l.level as usize).max().unwrap_or(0).max(title.chars().count() * 8 / 7);
        let w = ((chars as f64 * 7.4 + 64.0).clamp(220.0, 460.0)) * s;
        let (ih, hh, head) = (28.0 * s, MENU_HEADER_H * s, 34.0 * s);
        let h = head + labels.iter().map(|l| if l.header { hh } else { ih }).sum::<f64>() + 8.0 * s;
        let x = (p.x + 4.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (p.y + 4.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let mut top = y + head;
        let items = labels
            .into_iter()
            .map(|l| {
                let rh = if l.header { hh } else { ih };
                let it = MenuItem { key: l.key, label: l.label, enabled: l.enabled, rect: [x + 4.0 * s, top, w - 8.0 * s, rh], tip: l.tip, level: l.level, header: l.header };
                top += rh;
                it
            })
            .collect();
        self.ui = Ui::Context(ContextMenu { kind, menu: Menu { title, rect: [x, y, w, h], items }, target, pt: self.menu_pt.take(), at: p });
        self.hint = None;
        self.hover_pt = None;
        self.hover_curve = None;
        self.dirty = true;
    }

    fn context_down(&mut self, m: Main) {
        let Ui::Context(cm) = &self.ui else { return };
        let cm = cm.clone();
        let c = self.cursor;
        let choice = match m {
            Main::Btn(_) => {
                if !in_rect(cm.menu.rect, c) {
                    self.ui = Ui::None;
                    self.dirty = true;
                    return;
                }
                cm.menu.items.iter().position(|it| in_rect(it.rect, c))
            }
            // F5 / F6 again: their menu closes.
            Main::Key(k) if (k == vk::F5 && cm.kind == MenuKind::Art) || (k == vk::F6 && cm.kind == MenuKind::Capture) => {
                self.ui = Ui::None;
                self.dirty = true;
                return;
            }
            Main::Key(k) => cm.menu.items.iter().position(|it| !it.header && it.key.to_ascii_uppercase() as u16 == k),
        };
        let Some(i) = choice else { return };
        if !cm.menu.items[i].enabled || cm.menu.items[i].header {
            return;
        }
        self.ui = Ui::None;
        self.dirty = true;
        let key = cm.menu.items[i].key;
        match cm.kind {
            MenuKind::Context => self.context_action(key, cm.target, cm.pt.map(|p| p.0), cm.at),
            MenuKind::Handle | MenuKind::Tick => {
                if let Some((pt, side)) = cm.pt {
                    self.grip_action(cm.kind == MenuKind::Tick, key, pt, side);
                }
            }
            MenuKind::Mirror => {
                if key == 'd' {
                    // The menu stays, its switch turned.
                    self.mirror_dup = !self.mirror_dup;
                    self.open_menu(MenuKind::Mirror, None, cm.at);
                    return;
                }
                let x = matches!(key, '1' | '3' | '5');
                let c = match key {
                    '1' | '2' => {
                        let pts: Vec<V> = self.sel.iter().filter_map(|id| self.point(*id)).map(|p| p.p()).collect();
                        let (lo, hi) = pts.iter().fold((v(f64::MAX, f64::MAX), v(f64::MIN, f64::MIN)), |(lo, hi), p| (v(lo.x.min(p.x), lo.y.min(p.y)), v(hi.x.max(p.x), hi.y.max(p.y))));
                        (lo + hi) * 0.5
                    }
                    '3' | '4' => match self.active.and_then(|a| self.point(a)) {
                        Some(p) => p.p(),
                        None => return,
                    },
                    _ => c,
                };
                self.mirror(x, c);
            }
            MenuKind::File if key == 't' => {
                let on = !self.tips;
                self.set_tips(on);
                self.toast(if on { "Tips bar on: the keys that matter now, at the bottom (F3: off)" } else { "Tips bar off (F3: on)" }, 1400);
            }
            MenuKind::File if key == 'r' => self.effects.push(Effect::ListRecent),
            MenuKind::File if key == 'n' => self.open_menu(MenuKind::Rename, None, cm.at),
            MenuKind::File => self.effects.push(Effect::Dialog(match key {
                'o' => Dialog::OpenIdek,
                's' => Dialog::SaveIdekAs,
                'i' => Dialog::ImportIdek,
                'd' => Dialog::ImportDrawdoos,
                _ => Dialog::ImportPictures,
            })),
            MenuKind::Rename => {
                if key == 'i' {
                    self.open_rename_idek();
                } else {
                    self.open_rename(true);
                }
            }
            MenuKind::Picture => self.picture_action(key, cm.target, cm.at),
            MenuKind::Art => self.set_art(match key {
                'g' => Art::Glitch,
                's' => Art::Scribbles,
                _ => Art::None,
            }),
            MenuKind::Capture => {
                self.capture_action(key);
                // The menu stays, its switch turned.
                self.open_capture_menu(cm.at);
            }
        }
    }

    /// F6's menu: what screen recordings (every recorder: Mindoo's, OBS...), F1's magnifier and the snips show,
    /// in sections as the settings nest (2026-12-04, the user's list), and how the tips bar writes the colour under
    /// the pointer (2026-12-26). Keys go by rows of the keyboard: 1 2 the two programs, Q W E what is recorded,
    /// A S D what the magnifier shows, Z X C V what is snipped; R T Y what shows beside HSV, F G H J what is copied.
    fn open_capture_menu(&mut self, p: V) {
        let c = self.capture;
        let mut labels: Vec<Item> = Vec::new();
        let on_off = |b: bool| if b { "On" } else { "Off" };
        let mindoo = self.mindoo;
        let dd = c.record;
        let now = " Switches take effect at once, even in the middle of a recording; what was recorded stays as it was.";
        match mindoo {
            Some(r) => labels.push(item('1', format!("Record Mindoo: {}", on_off(r)), true, format!("Mindoo's widgets (its menu, the recodoo widget, its tooltips) in screen recordings: Mindoo's own and every other program's.{now}"))),
            None => labels.push(item('1', "Record Mindoo (not running)", false, "Mindoo's widgets in screen recordings: Mindoo isn't running.")),
        }
        labels.push(item('2', format!("Record Drawdoo: {}", on_off(dd)), true, format!("Drawdoo in screen recordings, the magnifier and snips. Off: in none of them (all that is Drawdoo's below is greyed).{now}")));
        labels.push(section(1, "Recorded", dd, "What screen recordings show of Drawdoo (every recorder: Mindoo's, OBS...)."));
        labels.push(sub_item(2, 'q', format!("Objects: {}", on_off(c.rec_objects)), dd, format!("The drawing.{now}")));
        labels.push(sub_item(2, 'w', format!("Widgets: {}", on_off(c.rec_widgets)), dd, format!("Points, handles, menus, toasts, names, comments, parenting lines, the tips bar and the cheat sheet, as they show on the screen (hidden ones stay hidden).{now}")));
        labels.push(sub_item(2, 'e', format!("Magnifier: {}", on_off(c.rec_magnifier)), dd, format!("F1's magnifier. Recorded, it sits beside the pointer rather than on it (on it, it would magnify itself).{now}")));
        labels.push(section(1, "Magnifier shows", dd, "What F1's magnifier shows over the screen it copies. It copies the screen as recordings see it, so what is recorded is always in it."));
        let mag = |bit: usize, own: bool, what: &str| -> (String, bool) {
            match c.mag_forced(bit, mindoo) {
                Some(v) if bit == 6 && mindoo.is_none() => (format!("{what}: {} (not running)", on_off(v)), false),
                Some(v) => (format!("{what}: {} ({})", on_off(v), if v { "recorded" } else { "not recorded" }), false),
                None => (format!("{what}: {}", on_off(own)), true),
            }
        };
        let (l, free) = mag(4, c.mag_objects, "Objects");
        labels.push(sub_item(2, 'a', l, dd && free, "Drawdoo's drawing in the magnifier. While objects are recorded they are in the screen it copies, so they always show."));
        let (l, free) = mag(5, c.mag_widgets, "Widgets");
        labels.push(sub_item(2, 's', l, dd && free, "Drawdoo's widgets in the magnifier. While widgets are recorded they are in the screen it copies, so they always show."));
        let (l, _) = mag(6, c.mag_mindoo, "Mindoo widgets");
        labels.push(sub_item(2, 'd', l, false, "Mindoo's widgets in the magnifier: as Record Mindoo says. Windows can't take a recorded window out of the screen the magnifier copies, nor copy a window left out of recordings."));
        labels.push(section(1, "Snipped", dd || mindoo.is_some(), "What a snip (LWin+Rmouse) takes besides the screen. For the moment of the snip Drawdoo's windows (and, if needed, Mindoo's) step out of or into the screen copy: a recording may miss or catch them for that instant."));
        labels.push(sub_item(2, 'z', format!("Objects: {}", on_off(c.snip_objects)), dd, "Drawdoo's drawing under the snip (the snip's own frame never)."));
        labels.push(sub_item(2, 'x', format!("Widgets: {}", on_off(c.snip_widgets)), dd, "Drawdoo's widgets under the snip, as they show."));
        labels.push(sub_item(2, 'c', format!("Magnifier: {}", on_off(c.snip_magnifier)), dd, "F1's magnifier, if it is on and over the snip."));
        match mindoo {
            Some(_) => labels.push(sub_item(2, 'v', format!("Mindoo widgets: {}", on_off(c.snip_mindoo)), true, "Mindoo's widgets under the snip, whether Drawdoo is recorded or not.")),
            None => labels.push(sub_item(2, 'v', format!("Mindoo widgets: {} (not running)", on_off(c.snip_mindoo)), false, "Mindoo's widgets under the snip: Mindoo isn't running.")),
        }
        let r = self.readout;
        labels.push(section(0, "Colour in the tips bar", true, "The colour under the pointer, at the right end of the tips bar (F3: the bar on / off). HSV always shows; these show beside it."));
        for (key, f, what) in [
            ('r', ColorFormat::Rgb, "Red, green and blue, 0 to 255."),
            ('t', ColorFormat::Hex, "The same as #rrggbb."),
            ('y', ColorFormat::Hsl, "Hue 0 to 360, saturation and lightness 0 to 100."),
        ] {
            labels.push(sub_item(1, key, format!("{}: {}", f.label(), on_off(r.shows(f))), true, what));
        }
        labels.push(section(0, "vkC0+C copies it as", true, "What vkC0+C (vkC0: the key left of 1) puts on the clipboard for the colour under the pointer, as text. It needn't show in the bar."));
        for (key, f) in COPY_KEYS {
            let on = if r.copy == f { " (on)" } else { "" };
            labels.push(sub_item(1, key, format!("{}{on}", f.label()), true, format!("For example {}.", f.text([112, 160, 204]))));
        }
        self.show_menu(MenuKind::Capture, "Recordings, magnifier, snips, colour (F6)".into(), labels, None, p);
    }

    /// One of F6's switches (by its key).
    fn capture_action(&mut self, key: char) {
        if let Some((_, f)) = COPY_KEYS.into_iter().find(|(k, _)| *k == key) {
            self.readout.copy = f;
            return;
        }
        let bit = match key {
            'r' => return self.readout.toggle(ColorFormat::Rgb),
            't' => return self.readout.toggle(ColorFormat::Hex),
            'y' => return self.readout.toggle(ColorFormat::Hsl),
            '1' => {
                if let Some(r) = self.mindoo {
                    self.mindoo = Some(!r);
                    self.effects.push(Effect::MindooRecorded(!r));
                }
                return;
            }
            '2' => 0,
            'q' => 1,
            'w' => 2,
            'e' => 3,
            'a' => 4,
            's' => 5,
            'd' => 6,
            'z' => 7,
            'x' => 8,
            'c' => 9,
            'v' => 10,
            _ => return,
        };
        self.capture.toggle(bit);
        self.effects.push(Effect::CaptureChanged);
        self.dirty = true;
    }

    /// The host's answer to `QueryMindoo` (or news from Mindoo): F6's menu shows it.
    pub fn set_mindoo(&mut self, m: Option<bool>) {
        if self.mindoo != m {
            self.mindoo = m;
            self.refresh_capture_menu();
        }
    }

    /// F6's menu, if open, shows the settings as they are now (Mindoo changed them).
    pub fn refresh_capture_menu(&mut self) {
        if let Ui::Context(cm) = &self.ui {
            if cm.kind == MenuKind::Capture {
                let at = cm.at;
                self.open_capture_menu(at);
            }
        }
    }

    /// The snip's rectangle while the host takes its picture (between the click and `grabbed`).
    pub fn snip_taking(&self) -> Option<Id> {
        self.snip_obj
    }

    /// Makes `t` the object things are done to: its point nearest `at` active (its points all selected
    /// when none was).
    fn focus_object(&mut self, t: Id, at: V) {
        let Some(o) = self.doc.get(t) else { return };
        let near = o.points.iter().min_by(|a, b| a.p().dist(at).total_cmp(&b.p().dist(at))).map(|p| p.id);
        if o.points.iter().any(|p| self.sel_set.contains(&p.id)) {
            let sel_near = o.points.iter().filter(|p| self.sel_set.contains(&p.id)).min_by(|a, b| a.p().dist(at).total_cmp(&b.p().dist(at))).map(|p| p.id);
            if let Some(a) = sel_near {
                self.active = Some(a);
                self.sel_changed();
            }
        } else {
            let pts: Vec<Id> = o.points.iter().map(|p| p.id).collect();
            self.select_only(&pts, near);
        }
    }

    fn context_action(&mut self, key: char, target: Option<Id>, pt: Option<Id>, at: V) {
        if let (Some(_), Some(pt), 'h' | 'u' | 'k' | 'm' | 'o' | 'e' | 'r' | 'b') = (target, pt, key) {
            let pts = if self.sel_set.contains(&pt) && self.sel.len() > 1 { self.sel.clone() } else { vec![pt] };
            return self.points_action(key, pts, pt);
        }
        match (target, key) {
            (Some(t), 'l' | 'p') => {
                self.edit(|e| {
                    let o = e.doc.get_mut(t)?;
                    let note = if key == 'l' {
                        o.lock_aspect = !o.lock_aspect;
                        format!("the aspect ratio of {} {}", o.name, if o.lock_aspect { "locked" } else { "free" })
                    } else {
                        o.parent_here = !o.parent_here;
                        format!("new objects {}parented to {}", if o.parent_here { "" } else { "not " }, o.name)
                    };
                    o.modified = e.now;
                    Some(("object".into(), note))
                });
            }
            (Some(t), 't') => {
                self.edit(|e| {
                    let o = e.doc.get_mut(t)?;
                    let on = !o.sticky;
                    o.sticky = on;
                    o.modified = e.now;
                    Some(("object".into(), format!("{} {}", o.name, if on { "sticky: usable while Drawdoo is off" } else { "no longer sticky" })))
                });
            }
            (Some(t), 'y') => {
                self.edit(|e| {
                    let o = e.doc.get_mut(t)?;
                    let n = o.comments.len();
                    o.comments.clear();
                    o.modified = e.now;
                    let name = o.name.clone();
                    e.draw_version += 1;
                    Some(("comments".into(), format!("deleted the {n} comment{} of {name}", if n == 1 { "" } else { "s" })))
                });
            }
            (Some(t), 'n') => {
                self.focus_object(t, at);
                self.open_rename(false);
            }
            (Some(t), 'g') => self.effects.push(Effect::Grab(t)),
            (Some(t), 'w') => {
                self.focus_object(t, at);
                self.open_comment();
            }
            (Some(t), 'c') => {
                self.focus_object(t, at);
                self.open_color_panel();
            }
            (Some(t), 'a') => {
                let Some(o) = self.doc.get(t) else { return };
                let pts: Vec<Id> = o.points.iter().map(|p| p.id).collect();
                let near = o.points.iter().min_by(|a, b| a.p().dist(at).total_cmp(&b.p().dist(at))).map(|p| p.id);
                self.select_only(&pts, near);
            }
            (Some(t), 'f') => {
                self.focus_object(t, at);
                self.close_or_join(false);
            }
            (Some(t), 'z') => {
                self.focus_object(t, at);
                self.toggle_arrow();
            }
            (Some(t), '1') | (Some(t), '2') => self.layer_move(key == '1', &HashSet::from([t])),
            (Some(t), 'x') => {
                self.edit(|e| {
                    let name = e.doc.get(t)?.name.clone();
                    e.doc.objects.retain(|o| o.id != t);
                    Some(("deleted-object".into(), format!("deleted {name}")))
                });
            }
            (None, 'v') => self.paste(),
            (None, 'p') => self.effects.push(Effect::PastePicture),
            (None, 'a') => self.select_all(),
            (None, 'e') => self.deselect_all(),
            (None, 'd') => self.open_defaults_panel(None),
            (None, 'r') => self.effects.push(Effect::ListRecent),
            (None, 'n') => self.open_menu(MenuKind::Rename, None, at),
            (None, 'o') => self.open_menu(MenuKind::File, None, at),
            (None, 'k') => self.toggle_cheat(),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ keeping objects on the screen

    /// The box an object's curve takes (its stroke and an arrow's head included).
    fn object_box(&self, o: &Object) -> [f64; 4] {
        if o.points.len() < 2 {
            return o.point_bounds();
        }
        make_geo(o, self.look.unwrap_or(self.scale)).bbox
    }

    /// Whether at least half of a box is on the desktop each way: its centre is on it.
    fn half_on(&self, b: [f64; 4]) -> bool {
        let dk = self.desktop;
        let c = v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        c.x >= dk[0] - 1e-6 && c.x <= dk[2] + 1e-6 && c.y >= dk[1] - 1e-6 && c.y <= dk[3] + 1e-6
    }

    /// How far the points `pts` may move (left, right, up, down) without taking any object all of whose
    /// points are among them more than half off the screen (those already further out are let be).
    fn range_for(&self, pts: &[(Id, V)]) -> Option<[f64; 4]> {
        let ids: HashSet<Id> = pts.iter().map(|p| p.0).collect();
        let dk = self.desktop;
        let mut r = [f64::MIN, f64::MAX, f64::MIN, f64::MAX];
        let mut any = false;
        for o in &self.doc.objects {
            if o.points.is_empty() || !o.points.iter().all(|p| ids.contains(&p.id)) {
                continue;
            }
            let b = self.object_box(o);
            if !self.half_on(b) {
                continue;
            }
            let c = v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            r[0] = r[0].max(dk[0] - c.x);
            r[1] = r[1].min(dk[2] - c.x);
            r[2] = r[2].max(dk[1] - c.y);
            r[3] = r[3].min(dk[3] - c.y);
            any = true;
        }
        any.then_some(r)
    }

    /// Objects among `ids` that a turn, a spread or an alignment took more than half off the screen
    /// (and that were not, before) are moved back just enough.
    fn nudge_on_screen(&mut self, ids: &[Id]) {
        let Some(snap) = self.snap.clone() else { return };
        let dk = self.desktop;
        let now = self.now;
        for id in ids {
            let Some(before) = snap.iter().find(|o| o.id == *id) else { continue };
            if !self.half_on(self.object_box(before)) {
                continue;
            }
            let Some(o) = self.doc.get(*id) else { continue };
            let b = self.object_box(o);
            let c = v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            let d = v(c.x.clamp(dk[0], dk[2]) - c.x, c.y.clamp(dk[1], dk[3]) - c.y);
            if d.x == 0.0 && d.y == 0.0 {
                continue;
            }
            if let Some(o) = self.doc.get_mut(*id) {
                for p in &mut o.points {
                    p.x += d.x;
                    p.y += d.y;
                    p.modified = now;
                }
            }
            self.touched(*id);
        }
    }

    // ------------------------------------------------------------------ the align menu (vkC0)

    fn open_align_menu(&mut self) {
        let s = self.scale;
        let labels = [
            ('q', "Points: X of the active", "The selected points get the active point's X (one above the other)."),
            ('w', "Points: Y of the active", "The selected points get the active point's Y (side by side)."),
            ('e', "Points: average X", "The selected points get their average X."),
            ('r', "Points: average Y", "The selected points get their average Y."),
            ('a', "Objects: left", "The selected objects' left sides on the active object's."),
            ('s', "Objects: right", "The selected objects' right sides on the active object's."),
            ('d', "Objects: top", "The selected objects' tops on the active object's."),
            ('f', "Objects: bottom", "The selected objects' bottoms on the active object's."),
            ('z', "Objects: centre on the active point", "The selected objects' centres on the active point."),
            ('x', "Objects: centre on the active's", "The selected objects' centres on the active object's centre."),
        ];
        let (w, ih, head) = (300.0 * s, 28.0 * s, 34.0 * s);
        let h = head + ih * labels.len() as f64 + 8.0 * s;
        let x = (self.cursor.x + 4.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 4.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let has_active = self.active.is_some();
        let n_sel = self.sel.len();
        let others = self.selected_objects().len() > 1;
        let items = labels
            .iter()
            .enumerate()
            .map(|(i, (k, l, tip))| MenuItem {
                key: *k,
                label: l.to_string(),
                tip: tip.to_string(),
                enabled: match i {
                    0 | 1 => has_active && n_sel > 1,
                    2 | 3 => n_sel > 1,
                    _ => has_active && others,
                },
                rect: [x + 4.0 * s, y + head + ih * i as f64, w - 8.0 * s, ih],
                ..Default::default()
            })
            .collect();
        self.ui = Ui::Align(Menu { title: "Align".into(), rect: [x, y, w, h], items });
        self.dirty = true;
    }

    fn align_menu_down(&mut self, m: Main) {
        let Ui::Align(menu) = &self.ui else { return };
        let menu = menu.clone();
        let choice = match m {
            Main::Btn(Btn::L) => {
                if !in_rect(menu.rect, self.cursor) {
                    self.ui = Ui::None;
                    self.dirty = true;
                    return;
                }
                menu.items.iter().position(|it| in_rect(it.rect, self.cursor))
            }
            Main::Key(k) => menu.items.iter().position(|it| it.key.to_ascii_uppercase() as u16 == k),
            _ => None,
        };
        let Some(i) = choice else { return };
        if !menu.items[i].enabled {
            return;
        }
        self.ui = Ui::None;
        self.dirty = true;
        self.align(i);
    }

    fn align(&mut self, i: usize) {
        let label = ["aligned points on X", "aligned points on Y", "averaged points on X", "averaged points on Y", "aligned objects left", "aligned objects right", "aligned objects top", "aligned objects bottom", "centred objects on the active point", "centred objects on the active object's centre"][i];
        let active = self.active;
        self.edit(|e| {
            let now = e.now;
            let sel = e.sel.clone();
            let ap = active.and_then(|a| e.point(a)).map(|p| p.p());
            match i {
                0..=3 => {
                    let pts: Vec<V> = sel.iter().filter_map(|id| e.point(*id).map(|p| p.p())).collect();
                    if pts.is_empty() {
                        return None;
                    }
                    let avg = pts.iter().fold(v(0.0, 0.0), |a, p| a + *p) * (1.0 / pts.len() as f64);
                    let target = if i < 2 { ap? } else { avg };
                    for id in &sel {
                        if let Some(p) = e.point_mut(*id) {
                            if i % 2 == 0 { p.x = target.x } else { p.y = target.y }
                            p.modified = now;
                        }
                    }
                }
                8 | 9 => {
                    // Centres: on the active point, or on the active object's centre.
                    let aobj = active.and_then(|a| e.owner(a))?;
                    let target = if i == 8 { ap? } else { e.centre_of(aobj)? };
                    for id in e.selected_objects() {
                        if id == aobj {
                            continue;
                        }
                        let Some(c) = e.centre_of(id) else { continue };
                        let d = target - c;
                        if let Some(o) = e.doc.get_mut(id) {
                            for p in &mut o.points {
                                p.x += d.x;
                                p.y += d.y;
                                p.modified = now;
                            }
                            o.modified = now;
                        }
                    }
                }
                _ => {
                    let aobj = active.and_then(|a| e.owner(a))?;
                    let ab = e.doc.get(aobj)?.point_bounds();
                    for id in e.selected_objects() {
                        if id == aobj {
                            continue;
                        }
                        let o = e.doc.get_mut(id)?;
                        let b = o.point_bounds();
                        let d = match i {
                            4 => v(ab[0] - b[0], 0.0),
                            5 => v(ab[2] - b[2], 0.0),
                            6 => v(0.0, ab[1] - b[1]),
                            _ => v(0.0, ab[3] - b[3]),
                        };
                        for p in &mut o.points {
                            p.x += d.x;
                            p.y += d.y;
                            p.modified = now;
                        }
                        o.modified = now;
                    }
                }
            }
            Some(("aligned".into(), label.to_string()))
        });
    }

    // ------------------------------------------------------------------ the colour panel (3)

    fn open_color_panel(&mut self) {
        let objs = self.selected_objects();
        if objs.is_empty() {
            self.toast("Select points first: the colour goes to their objects", 1500);
            return;
        }
        let src = self.active.and_then(|a| self.owner(a)).unwrap_or(objs[0]);
        let line = self.doc.get(src).map(|o| o.color).unwrap_or(DEFAULT_COLOR);
        // The inside: closed shapes only, not pictures (the active point's object, else the first selected one).
        let closed: Vec<Id> = objs.iter().copied().filter(|id| self.doc.get(*id).is_some_and(|o| o.is_closed_shape() && o.picture.is_none())).collect();
        let fill_src = if closed.contains(&src) { Some(src) } else { closed.first().copied() };
        let fill = fill_src.and_then(|id| self.doc.get(id)).map(|o| {
            o.fill.unwrap_or_else(|| match self.defaults_of(Group::of(o)).fill.filter(|f| f[3] > 0.0) {
                Some(f) => [f[0], f[1], f[2], 0.0],
                None => [0.0, 0.0, 100.0, 0.0],
            })
        });
        // A picture: its hue, saturation, value (as Blender's node) and opacity.
        let pics: Vec<Id> = objs.iter().copied().filter(|id| self.doc.get(*id).is_some_and(|o| o.picture.is_some())).collect();
        let pic_src = if pics.contains(&src) { Some(src) } else { pics.first().copied() };
        let pic = pic_src.and_then(|id| self.doc.get(id)).and_then(|o| o.picture.as_ref()).map(|p| [p.hsv[0], p.hsv[1], p.hsv[2], p.opacity]);
        let mut wanted: Vec<(&str, [f64; 4], bool, bool, [f64; 4])> = vec![("Line", line, false, false, HSVA_MAX)];
        if let Some(f) = fill {
            wanted.push(("Inside", f, true, false, HSVA_MAX));
        }
        if let Some(p) = pic {
            wanted.push(("Picture", p, false, true, [1.0, 2.0, 2.0, 100.0]));
        }
        let s = self.scale;
        let (pad, gap, cw, row) = (12.0 * s, 14.0 * s, 228.0 * s, 32.0 * s);
        let ncol = wanted.len();
        let w = 2.0 * pad + cw * ncol as f64 + gap * (ncol - 1) as f64;
        let (head, col_head) = (34.0 * s, 32.0 * s);
        let h = pad + head + col_head + 4.0 * row + 8.0 * s + 30.0 * s + pad;
        let x = (self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let lock = [x + w - pad - 24.0 * s, y + pad, 24.0 * s, 24.0 * s];
        let mut cols = Vec::new();
        for (ci, (title, hsva, is_fill, is_pic, maxs)) in wanted.into_iter().enumerate() {
            let cx = x + pad + ci as f64 * (cw + gap);
            let top = y + pad + head;
            let (label_w, field_w) = (18.0 * s, 46.0 * s);
            let track_x = cx + label_w;
            let track_w = cw - label_w - field_w - 8.0 * s;
            let mut tracks = [[0.0; 4]; 4];
            let mut fields = [[0.0; 4]; 4];
            for i in 0..4 {
                let ry = top + col_head + row * i as f64;
                tracks[i] = [track_x, ry + row / 2.0 - 5.0 * s, track_w, 10.0 * s];
                fields[i] = [cx + cw - field_w, ry + 4.0 * s, field_w, row - 8.0 * s];
            }
            cols.push(ColorColumn {
                title: title.into(),
                fill: is_fill,
                picture: is_pic,
                maxs,
                hsva,
                swatch: [cx + 62.0 * s, top + 4.0 * s, 44.0 * s, 20.0 * s],
                // A picture has no eyedropper.
                sample: if is_pic { [0.0; 4] } else { [cx + cw - 28.0 * s, top + 2.0 * s, 26.0 * s, 24.0 * s] },
                tracks,
                fields,
                default: [cx, top + col_head + 4.0 * row + 8.0 * s, cw, 30.0 * s],
            });
        }
        self.ui = Ui::Color(ColorPanel { rect: [x, y, w, h], lock, locked: self.color_locked, cols, editing: None, sampling: None, scale: s });
        self.dirty = true;
    }

    fn color_down(&mut self, m: Main) {
        let Ui::Color(p) = &self.ui else { return };
        let p = p.clone();
        if let Some(col) = p.sampling {
            // The eyedropper: a click picks the pixel under the pointer; the arrow keys move it one pixel.
            match m {
                Main::Btn(Btn::L) | Main::Key(vk::A) | Main::Key(vk::ENTER) => self.pick_color(col),
                Main::Btn(Btn::R) => {
                    if let Ui::Color(p) = &mut self.ui {
                        p.sampling = None;
                    }
                    self.loupe = None;
                    self.dirty = true;
                }
                Main::Key(k @ (vk::LEFT | vk::RIGHT | vk::UP | vk::DOWN)) => {
                    let d = match k {
                        vk::LEFT => v(-1.0, 0.0),
                        vk::RIGHT => v(1.0, 0.0),
                        vk::UP => v(0.0, -1.0),
                        _ => v(0.0, 1.0),
                    };
                    let c = self.cursor + d;
                    self.put_pointer(c);
                    self.dirty = true;
                }
                _ => {}
            }
            return;
        }
        match m {
            Main::Key(vk::K4) => {
                self.ui = Ui::None;
                self.dirty = true;
            }
            Main::Btn(Btn::L) => {
                let c = self.cursor;
                if !in_rect(p.rect, c) {
                    self.ui = Ui::None;
                    self.dirty = true;
                    return;
                }
                if in_rect(p.lock, c) {
                    let mut locked = self.color_locked;
                    if let Ui::Color(p) = &mut self.ui {
                        p.locked = !p.locked;
                        locked = p.locked;
                    }
                    // Kept for the next panel.
                    self.color_locked = locked;
                    self.dirty = true;
                    return;
                }
                for (ci, col) in p.cols.iter().enumerate() {
                    if col.sample[2] > 0.0 && in_rect(col.sample, c) {
                        if let Ui::Color(p) = &mut self.ui {
                            p.sampling = Some(ci);
                            p.editing = None;
                        }
                        self.loupe = None;
                        self.toast("Eyedropper: click the pixel to take (the arrow keys move one pixel; Esc: back)", 2600);
                        return;
                    }
                    if in_rect(col.default, c) {
                        self.begin_edit();
                        self.apply_default_color(ci);
                        let objs = self.selected_objects();
                        let note = format!("set {} {} to its kind's default", self.names(&objs), if col.fill { "inside" } else { "colour" });
                        self.commit("colour", note, Vec::new());
                        return;
                    }
                    for i in 0..4 {
                        let enabled = col.enabled(i, p.locked);
                        let t = col.tracks[i];
                        let grab = [t[0] - 6.0 * p.scale, t[1] - 8.0 * p.scale, t[2] + 12.0 * p.scale, t[3] + 16.0 * p.scale];
                        if enabled && in_rect(grab, c) {
                            self.begin_edit();
                            self.gesture = Gesture::Slider { main: m, col: ci, which: i };
                            self.slider_to(ci, i, c);
                            return;
                        }
                        if enabled && in_rect(col.fields[i], c) {
                            if let Ui::Color(p) = &mut self.ui {
                                p.editing = Some((ci, i, Written::new(&format!("{:.0}", p.cols[ci].hsva[i]))));
                            }
                            self.dirty = true;
                            return;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn slider_to(&mut self, col: usize, i: usize, c: V) {
        let Ui::Color(p) = &self.ui else { return };
        let Some((t, max)) = p.cols.get(col).map(|x| (x.tracks[i], x.maxs[i])) else { return };
        let f = ((c.x - t[0]) / t[2]).clamp(0.0, 1.0);
        self.set_color_part(col, i, f * max, false);
    }

    /// Sets one of H, S, V, A of a column. The padlock locked: a new hue brings saturation and value
    /// to 80, and the line's alpha to 100 (the inside's to 100 only from see-through, 0).
    fn set_color_part(&mut self, col: usize, i: usize, x: f64, commit: bool) {
        let Ui::Color(p) = &self.ui else { return };
        let Some(column) = p.cols.get(col) else { return };
        let mut c = column.hsva;
        c[i] = x.clamp(0.0, column.maxs[i]);
        if p.locked && i == 0 && !column.picture {
            c[1] = 80.0;
            c[2] = 80.0;
            if !column.fill || c[3] <= 0.0 {
                c[3] = 100.0;
            }
        }
        if commit {
            self.begin_edit();
        }
        self.apply_color(col, c);
        if commit {
            let objs = self.selected_objects();
            let note = format!("{} {}", if column_is_fill(&self.ui, col) { "filled" } else { "coloured" }, self.names(&objs));
            self.commit("colour", note, Vec::new());
        }
    }

    /// The column's colour to the objects with a selected point: the line's colour, or (closed
    /// shapes only) the inside, which alpha 0 makes nothing again.
    fn apply_color(&mut self, col: usize, c: [f64; 4]) {
        let fill = column_is_fill(&self.ui, col);
        let picture = matches!(&self.ui, Ui::Color(p) if p.cols.get(col).is_some_and(|x| x.picture));
        if let Ui::Color(p) = &mut self.ui {
            if let Some(x) = p.cols.get_mut(col) {
                x.hsva = c;
            }
        }
        let now = self.now;
        for id in self.selected_objects() {
            if let Some(o) = self.doc.get_mut(id) {
                if picture {
                    let Some(pic) = o.picture.as_mut() else { continue };
                    pic.hsv = [c[0], c[1], c[2]];
                    pic.opacity = c[3];
                } else if fill {
                    if !o.is_closed_shape() || o.picture.is_some() {
                        continue;
                    }
                    o.fill = (c[3] > 0.0).then_some(c);
                } else {
                    o.color = c;
                }
                o.modified = now;
            }
            self.touched(id);
        }
        self.base_changed();
    }

    /// DEFAULT: each object with a selected point gets its kind's default colour (or inside).
    fn apply_default_color(&mut self, col: usize) {
        let fill = column_is_fill(&self.ui, col);
        if matches!(&self.ui, Ui::Color(p) if p.cols.get(col).is_some_and(|x| x.picture)) {
            // A picture's DEFAULT: unchanged colours, opaque.
            return self.apply_color(col, [0.5, 1.0, 1.0, 100.0]);
        }
        let now = self.now;
        let src = self.active.and_then(|a| self.owner(a));
        let mut shown = None;
        for id in self.selected_objects() {
            let Some(g) = self.doc.get(id).map(Group::of) else { continue };
            let st = self.defaults_of(g);
            if let Some(o) = self.doc.get_mut(id) {
                if fill {
                    if !o.is_closed_shape() {
                        continue;
                    }
                    o.fill = st.fill.filter(|f| f[3] > 0.0);
                    if shown.is_none() || src == Some(id) {
                        shown = Some(st.fill.unwrap_or([0.0, 0.0, 100.0, 0.0]));
                    }
                } else {
                    o.color = st.color.unwrap_or(DEFAULT_COLOR);
                    if shown.is_none() || src == Some(id) {
                        shown = Some(o.color);
                    }
                }
                o.modified = now;
            }
            self.touched(id);
        }
        if let (Ui::Color(p), Some(c)) = (&mut self.ui, shown) {
            if let Some(x) = p.cols.get_mut(col) {
                x.hsva = c;
            }
        }
        self.base_changed();
    }

    /// The eyedropper's click: the pixel under the pointer (the loupe's middle) becomes the column's
    /// hue, saturation and value (an inside that was see-through becomes opaque).
    fn pick_color(&mut self, col: usize) {
        let Some(rgb) = self.loupe.as_ref().and_then(|l| l.centre()) else {
            self.toast("The eyedropper has seen nothing yet: move the pointer a little", 1500);
            return;
        };
        let [h, s, v] = rgb_to_hsv(rgb[0], rgb[1], rgb[2]);
        let Ui::Color(p) = &mut self.ui else { return };
        p.sampling = None;
        let Some(column) = p.cols.get(col) else { return };
        let a = if column.hsva[3] <= 0.0 { 100.0 } else { column.hsva[3] };
        let fill = column.fill;
        self.begin_edit();
        self.apply_color(col, [h, s, v, a]);
        self.loupe = None;
        let objs = self.selected_objects();
        let note = format!("{} {} with #{:02x}{:02x}{:02x}, taken from the screen", if fill { "filled" } else { "coloured" }, self.names(&objs), rgb[0], rgb[1], rgb[2]);
        if self.commit("colour", note.clone(), Vec::new()) {
            self.toast(note, 1600);
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------------ the defaults (F4)

    /// F4: the defaults panel, near the pointer (`at`: where it was, when it is laid out again).
    fn open_defaults_panel(&mut self, at: Option<(f64, f64)>) {
        let s = self.scale;
        let (w, pad, ih, head) = (540.0 * s, 12.0 * s, 30.0 * s, 34.0 * s);
        let slider_h = 46.0 * s;
        let sw_h = 48.0 * s;
        let h = head + 5.0 * ih + slider_h + sw_h + pad;
        let (x, y) = at.unwrap_or_else(|| ((self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]), (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1])));
        let act = self.active.and_then(|a| self.owner(a)).and_then(|id| self.doc.get(id));
        let kind = act.map(Group::of);
        let stores = kind.is_some_and(|g| g != Group::Point);
        let armed = matches!(&self.ui, Ui::Defaults(p) if p.armed);
        let y0 = y + head;
        let onoff = |b: bool| if b { "On" } else { "Off" };
        let item = |key: char, label: String, enabled: bool, top: f64| MenuItem { key, label, enabled, rect: [x + 4.0 * s, top, w - 8.0 * s, ih], tip: String::new(), ..Default::default() };
        let one = match kind {
            Some(Group::Point) => "Active object as the default for its kind (points keep no settings)".to_string(),
            Some(g) => format!("Active object as the default for {}", g.words()),
            None => "Active object as the default for its kind (no active point)".to_string(),
        };
        let two = if stores { "Active object as the default for every kind".to_string() } else { "Active object as the default for every kind (no active object with settings)".to_string() };
        let three = match kind {
            Some(g) if g != Group::Point => format!("New {} copies settings of previous {}: {}", g.one(), g.one(), onoff(self.defaults.copies_kind(g))),
            _ => {
                let on = Group::ALL.iter().filter(|g| self.defaults.copies_kind(**g)).count();
                let state = if on == Group::ALL.len() { "On" } else if on == 0 { "Off" } else { "some kinds" };
                format!("New objects copy settings of the previous of their kind (every kind): {state}")
            }
        };
        let four = format!("New objects of any kind copy settings of previous of any kind: {}", onoff(self.defaults.copy_any));
        let items = vec![
            item('1', one, stores, y0),
            item('2', two, stores, y0 + ih),
            item('3', three, true, y0 + 2.0 * ih),
            item('4', four, true, y0 + 3.0 * ih),
            item('r', if armed { "Click again (or R) to reset every default to how Drawdoo came".into() } else { "Reset all defaults".into() }, true, y0 + 4.0 * ih + slider_h),
        ];
        // Defaults that copying would overwrite at once say so.
        let tip = kind.filter(|g| *g != Group::Point && self.defaults.copies_kind(*g)).map(|_| "Since copying of previous setting is on, this default will get overwritten.".to_string());
        let tips = vec![tip.clone(), tip, None, None, None];
        let track = [x + pad, y0 + 4.0 * ih + 28.0 * s, w - 2.0 * pad - 64.0 * s, 10.0 * s];
        let n = Group::ALL.len() as f64;
        let sgap = 10.0 * s;
        let sw = (w - 2.0 * pad - (n - 1.0) * sgap) / n;
        let sy = y0 + 5.0 * ih + slider_h + 6.0 * s;
        let next = self.doc.ids.next_object;
        let swatches = Group::ALL.iter().enumerate().map(|(k, g)| (*g, self.settings_for(*g, next).color.unwrap_or(DEFAULT_COLOR), [x + pad + k as f64 * (sw + sgap), sy, sw, 20.0 * s])).collect();
        self.ui = Ui::Defaults(DefaultsPanel { rect: [x, y, w, h], items, track, vary: self.defaults.vary, swatches, tips, armed, scale: s });
        self.dirty = true;
    }

    fn defaults_down(&mut self, m: Main) {
        let Ui::Defaults(p) = &self.ui else { return };
        let p = p.clone();
        let c = self.cursor;
        let choice = match m {
            Main::Btn(Btn::L) => {
                if !in_rect(p.rect, c) {
                    self.ui = Ui::None;
                    self.dirty = true;
                    return;
                }
                let t = p.track;
                let grab = [t[0] - 6.0 * p.scale, t[1] - 10.0 * p.scale, t[2] + 12.0 * p.scale, t[3] + 20.0 * p.scale];
                if in_rect(grab, c) {
                    self.gesture = Gesture::VarySlider { main: m };
                    self.vary_to(c);
                    return;
                }
                p.items.iter().position(|it| in_rect(it.rect, c))
            }
            Main::Key(vk::F4) => {
                self.ui = Ui::None;
                self.dirty = true;
                return;
            }
            Main::Key(k) => p.items.iter().position(|it| it.key.to_ascii_uppercase() as u16 == k),
            _ => None,
        };
        let Some(i) = choice else { return };
        if !p.items[i].enabled {
            return;
        }
        let at = Some((p.rect[0], p.rect[1]));
        match p.items[i].key {
            '1' => self.set_default_from_active(false),
            '2' => self.set_default_from_active(true),
            '3' => {
                let kind = self.active.and_then(|a| self.owner(a)).and_then(|id| self.doc.get(id)).map(Group::of).filter(|g| *g != Group::Point);
                match kind {
                    Some(g) => {
                        let on = !self.defaults.copies_kind(g);
                        self.defaults.set_copies_kind(g, on);
                        self.toast(format!("New {} {}", g.words(), if on { format!("copy the settings of the previous {}", g.one()) } else { "start from their defaults".to_string() }), 2000);
                    }
                    None => {
                        let on = !Group::ALL.iter().all(|g| self.defaults.copies_kind(*g));
                        for g in Group::ALL {
                            self.defaults.set_copies_kind(g, on);
                        }
                        self.toast(if on { "New objects copy the settings of the previous of their kind" } else { "New objects start from their kind's defaults" }, 2000);
                    }
                }
            }
            '4' => {
                self.defaults.copy_any = !self.defaults.copy_any;
                let on = self.defaults.copy_any;
                self.toast(if on { "New objects copy what they share with the last altered or created object of any kind" } else { "New objects copy nothing from objects of other kinds" }, 2200);
            }
            _ => {
                if p.armed {
                    self.defaults = Defaults::factory(self.cfg.thickness, self.cfg.arrow_thickness, self.cfg.free_thickness, self.cfg.free_end_thickness, self.cfg.rect_curvature);
                    self.toast("Every default is as Drawdoo came, copying on, colours not varied", 2400);
                    if let Ui::Defaults(p) = &mut self.ui {
                        p.armed = false;
                    }
                } else if let Ui::Defaults(p) = &mut self.ui {
                    p.armed = true;
                }
            }
        }
        self.open_defaults_panel(at);
    }

    /// The vary slider under the pointer.
    fn vary_to(&mut self, c: V) {
        let Ui::Defaults(p) = &self.ui else { return };
        let t = p.track;
        let f = ((c.x - t[0]) / t[2]).clamp(0.0, 1.0);
        self.set_vary((f * 100.0).round() / 100.0);
    }

    fn set_vary(&mut self, f: f64) {
        self.defaults.vary = ((f * 100.0).round() / 100.0).clamp(0.0, 1.0);
        if let Ui::Defaults(p) = &mut self.ui {
            p.vary = self.defaults.vary;
        }
        self.dirty = true;
    }

    /// F4's 1 (its kind only) and 2 (every kind): the settings the active point's object stores become
    /// the defaults, as far as each kind stores them too (what it does not store stays).
    fn set_default_from_active(&mut self, everywhere: bool) {
        let Some(o) = self.active.and_then(|a| self.owner(a)).and_then(|id| self.doc.get(id)).cloned() else {
            self.toast("No active point: its object gives the defaults", 1500);
            return;
        };
        let st = stored_of(&o, self.scale);
        if st.is_empty() {
            self.toast(format!("{} keeps no settings (points have none)", o.name), 1600);
            return;
        }
        let kinds: Vec<Group> = if everywhere { Group::ALL.to_vec() } else { vec![Group::of(&o)] };
        let mut changed = Vec::new();
        for g in kinds {
            let part = st.only(g);
            if part.is_empty() {
                continue;
            }
            let mut d = self.defaults_of(g);
            d.overlay(&part);
            self.defaults.set(g, d);
            changed.push(g.words());
        }
        let what = describe_stored(&st);
        self.toast(format!("Defaults of {} from {}: {what}", if everywhere { "every kind".to_string() } else { changed.join(", ") }, o.name), 2800);
    }

    // ------------------------------------------------------------------ recent files (F1)

    /// F1: the host's list of the most recent files, newest first, as a menu.
    pub fn show_recent(&mut self, files: Vec<RecentFile>) {
        if files.is_empty() {
            self.toast("No spaces yet", 1200);
            return;
        }
        let s = self.scale;
        let (w, row_h, head, foot) = (540.0 * s, 26.0 * s, 34.0 * s, 26.0 * s);
        let rows = files.len().min(16) as f64;
        let list_h = rows * row_h;
        let h = head + list_h + foot;
        let x = (self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let list = [x + 4.0 * s, y + head, w - 8.0 * s, list_h];
        let at = files.iter().position(|f| f.current).unwrap_or(0);
        let max_scroll = (files.len() as f64 * row_h - list_h).max(0.0);
        let mut m = RecentMenu { title: format!("Recent spaces ({})", files.len()), rect: [x, y, w, h], list, row_h, files, scroll: 0.0, max_scroll, at, scale: s };
        recent_into_view(&mut m);
        self.ui = Ui::Recent(m);
        self.dirty = true;
    }

    fn recent_down(&mut self, m: Main) {
        let Ui::Recent(menu) = &mut self.ui else { return };
        let c = self.cursor;
        let open = match m {
            Main::Btn(Btn::L) => {
                if !in_rect(menu.rect, c) {
                    self.ui = Ui::None;
                    self.dirty = true;
                    return;
                }
                menu.row_at(c)
            }
            Main::Key(vk::UP) => {
                menu.at = menu.at.saturating_sub(1);
                recent_into_view(menu);
                None
            }
            Main::Key(vk::DOWN) => {
                menu.at = (menu.at + 1).min(menu.files.len().saturating_sub(1));
                recent_into_view(menu);
                None
            }
            Main::Key(vk::ENTER) => Some(menu.at),
            _ => None,
        };
        self.dirty = true;
        let Some(i) = open else { return };
        let Some(f) = menu.files.get(i).cloned() else { return };
        self.ui = Ui::None;
        if f.current {
            self.toast(format!("{} is open already", f.name), 1200);
        } else {
            self.effects.push(Effect::OpenPath(f.path));
        }
    }

    // ------------------------------------------------------------------ renaming (n, Insert)

    fn open_rename(&mut self, file: bool) {
        let (title, text, target) = if file {
            ("Rename the drawdoo".to_string(), self.doc.name.clone(), RenameTarget::File)
        } else {
            let Some(o) = self.active.and_then(|a| self.owner(a)).and_then(|id| self.doc.get(id)) else {
                self.toast("No active point: its object is the one renamed", 1500);
                return;
            };
            (format!("Rename {}", o.name), o.name.clone(), RenameTarget::Object(o.id))
        };
        let s = self.scale;
        let (w, h) = (380.0 * s, 70.0 * s);
        let x = (self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        self.ui = Ui::Text(TextField { rect: [x, y, w, h], title, line: Written::new(&text), target });
        self.dirty = true;
    }

    /// Space+C: a comment for the active point's object, in a text field (Enter adds it; Shift+Enter: a new
    /// line).
    fn open_comment(&mut self) {
        let Some(o) = self.active.and_then(|a| self.owner(a)).and_then(|id| self.doc.get(id)) else {
            self.toast("No active point: its object gets the comment", 1500);
            return;
        };
        let s = self.scale;
        let (w, h) = (440.0 * s, 70.0 * s);
        let x = (self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let title = format!("A comment for {} (Enter: add it; Shift+Enter: a new line)", o.name);
        self.ui = Ui::Text(TextField { rect: [x, y, w, h], title, line: Written::default(), target: RenameTarget::Comment(o.id) });
        self.dirty = true;
    }

    /// A comment's text field grows with its lines (and stays on the screen).
    fn fit_text_field(&mut self) {
        let s = self.scale;
        let sb = self.screen[3];
        if let Ui::Text(t) = &mut self.ui {
            let lines = t.line.text.matches('\n').count() as f64 + 1.0;
            t.rect[3] = (70.0 + 20.0 * (lines - 1.0)) * s;
            if t.rect[1] + t.rect[3] > sb {
                t.rect[1] = (sb - t.rect[3]).max(0.0);
            }
        }
    }

    /// The idek's name in a text field.
    fn open_rename_idek(&mut self) {
        let s = self.scale;
        let (w, h) = (380.0 * s, 70.0 * s);
        let x = (self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let text = self.idek_name.clone();
        self.ui = Ui::Text(TextField { rect: [x, y, w, h], title: "Rename the space".into(), line: Written::new(&text), target: RenameTarget::Idek });
        self.dirty = true;
    }

    /// The host renamed the idek.
    pub fn idek_renamed(&mut self, from: &str, to: &str) {
        self.idek_name = to.to_string();
        self.toast(format!("The space {from} is {to} now"), 1800);
    }

    /// Another program renamed the drawdoo or its idek.
    pub fn renamed_elsewhere(&mut self, idek: String) {
        self.idek_name = idek;
        self.toast(format!("It is {} in {} now", self.doc.name, self.idek_name), 1800);
    }

    fn finish_text(&mut self, keep: bool) {
        let Ui::Text(t) = std::mem::replace(&mut self.ui, Ui::None) else { return };
        self.dirty = true;
        if !keep {
            return;
        }
        let text = t.line.text.trim().to_string();
        match t.target {
            RenameTarget::File => {
                if !text.is_empty() && text != self.doc.name {
                    self.effects.push(Effect::RenameFile(text));
                }
            }
            RenameTarget::Idek => {
                if !text.is_empty() && text != self.idek_name {
                    self.effects.push(Effect::RenameIdek(text));
                }
            }
            RenameTarget::Comment(id) => {
                if text.is_empty() {
                    return;
                }
                self.edit(|e| {
                    let o = e.doc.get_mut(id)?;
                    o.comments.push(text.clone());
                    o.modified = e.now;
                    let (name, n) = (o.name.clone(), o.comments.len());
                    Some(("comment".into(), format!("added comment {n} to {name}")))
                });
                if !self.comments {
                    self.comments = true;
                }
                self.draw_version += 1;
            }
            RenameTarget::Object(id) => {
                self.edit(|e| {
                    let o = e.doc.get_mut(id)?;
                    let old = o.name.clone();
                    if text.is_empty() {
                        o.renamed = false;
                        o.name = model::auto_name(o.kind, o.id);
                    } else {
                        o.renamed = true;
                        o.name = text.clone();
                    }
                    if o.name == old {
                        return None;
                    }
                    o.modified = e.now;
                    Some(("renamed".into(), format!("renamed {old} to {}", o.name)))
                });
            }
        }
    }
}

/// What the roundness of an object being scaled goes by (`Editor::scale_rounds`): its points as they were when
/// the gesture began or its roundness last changed, and as they were left after the last step.
#[derive(Clone, Debug)]
struct Rounds {
    from: Vec<GPt>,
    last: Vec<GPt>,
}

/// How a parent changed during a gesture, to move its children the same way: a move, turn and scale
/// (when its points all moved so), else the move of its centre.
#[derive(Clone, Copy, Debug)]
struct Similarity {
    /// Where the old centre went, the turn (radians), the scale.
    from: V,
    to: V,
    angle: f64,
    k: f64,
}

impl Similarity {
    fn apply(&self, p: V) -> V {
        self.to + (p - self.from).rotate(self.angle) * self.k
    }

    /// From the object as it was to as it is: its points fitted by a move, turn and scale (least squares);
    /// if they do not fit within half a pixel (its shape changed), the move of its curve's centre.
    fn between(before: &Object, after: &Object, scale: f64) -> Similarity {
        let centre = |o: &Object| -> V {
            let b = if o.points.len() >= 2 { make_geo(o, scale).bbox } else { o.point_bounds() };
            v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
        };
        let places = |o: &Object| -> Vec<V> { o.points.iter().map(|p| p.p()).collect() };
        if let Some((t, worst)) = Similarity::fitted(&places(before), &places(after)) {
            if worst <= 0.5 {
                return t;
            }
        }
        let (a, b) = (centre(before), centre(after));
        Similarity { from: a, to: b, angle: 0.0, k: 1.0 }
    }

    /// The move, turn and scale that best takes the places `s` to `c` (least squares), and how far off the worst
    /// one is then.
    fn fitted(s: &[V], c: &[V]) -> Option<(Similarity, f64)> {
        let n = s.len();
        if n == 0 || n != c.len() {
            return None;
        }
        let cs = s.iter().fold(v(0.0, 0.0), |a, p| a + *p) * (1.0 / n as f64);
        let cc = c.iter().fold(v(0.0, 0.0), |a, p| a + *p) * (1.0 / n as f64);
        let (mut dot, mut cross, mut norm) = (0.0, 0.0, 0.0);
        for (a, b) in s.iter().zip(c) {
            let (a, b) = (*a - cs, *b - cc);
            dot += a.dot(b);
            cross += a.cross(b);
            norm += a.dot(a);
        }
        let (angle, k) = if norm > 1e-9 { (cross.atan2(dot), (dot * dot + cross * cross).sqrt() / norm) } else { (0.0, 1.0) };
        let t = Similarity { from: cs, to: cc, angle, k };
        let worst = s.iter().zip(c).map(|(a, b)| t.apply(*a).dist(*b)).fold(0.0, f64::max);
        Some((t, worst))
    }

    /// The scale when the points were scaled as one (moved and turned too, perhaps) and nothing else; None when
    /// they were only moved or turned, or the shape changed.
    fn scale_of(before: &[GPt], after: &[GPt]) -> Option<f64> {
        let places = |g: &[GPt]| -> Vec<V> { g.iter().map(|q| q.p).collect() };
        let (t, worst) = Similarity::fitted(&places(before), &places(after))?;
        (worst <= 1e-6 && (t.k - 1.0).abs() > 1e-9).then_some(t.k)
    }
}

/// Stored settings in words, for notes ("colour, thickness 2.0 (ends 1.0), curvature 0.15, even corners").
fn describe_stored(s: &Stored) -> String {
    let mut parts: Vec<String> = Vec::new();
    if s.color.is_some() {
        parts.push("colour".into());
    }
    if let Some(t) = s.thick_mid {
        parts.push(format!("thickness {t:.1}"));
    }
    if let Some(t) = s.thick_ends {
        parts.push(format!("ends {t:.1}"));
    }
    if let (Some(a), Some(b)) = (s.thick_start, s.thick_head) {
        parts.push(format!("tail {a:.1}, head {b:.1}"));
    }
    if let Some(c) = s.curv_mid {
        parts.push(format!("curvature {c:.2}"));
    }
    if let Some(r) = s.round {
        parts.push(format!("roundness {r:.2}"));
    }
    if let Some(e) = s.even {
        parts.push(if e { "even".into() } else { "free".into() });
    }
    parts.join(", ")
}

/// The points of a shape with `n` points drawn in the box l, t, r, b: 4 its corners (from the top left,
/// clockwise); otherwise a regular polygon with a flat bottom (a triangle points up), filling the box (a
/// square's box: kept regular, centred).
fn polygon_in(l: f64, t: f64, r: f64, b: f64, n: usize, square: bool) -> Vec<V> {
    if n == 4 {
        return vec![v(l, t), v(r, t), v(r, b), v(l, b)];
    }
    let n = n.max(3);
    let a0 = std::f64::consts::FRAC_PI_2 - std::f64::consts::PI / n as f64;
    let unit: Vec<V> = (0..n).map(|i| v(0.0, 0.0) + v(1.0, 0.0).rotate(a0 + std::f64::consts::TAU * i as f64 / n as f64)).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for q in &unit {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    let (uw, uh) = ((x1 - x0).max(1e-9), (y1 - y0).max(1e-9));
    let (bw, bh) = (r - l, b - t);
    let (sx, sy) = if square {
        let k = (bw / uw).min(bh / uh);
        (k, k)
    } else {
        (bw / uw, bh / uh)
    };
    let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
    let (ux, uy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let mut pts: Vec<V> = unit.iter().map(|q| v(cx + (q.x - ux) * sx, cy + (q.y - uy) * sy)).collect();
    // Clockwise on the screen (y down), starting from the top.
    let top = (0..n).min_by(|&i, &j| pts[i].y.total_cmp(&pts[j].y).then(pts[i].x.total_cmp(&pts[j].x))).unwrap_or(0);
    pts.rotate_left(top);
    pts
}

/// Whether the colour panel's column `col` is the inside (fill) one.
fn column_is_fill(ui: &Ui, col: usize) -> bool {
    matches!(ui, Ui::Color(p) if p.cols.get(col).is_some_and(|c| c.fill))
}

/// Scrolls the recent files so the arrow keys' row shows.
fn recent_into_view(m: &mut RecentMenu) {
    let top = m.at as f64 * m.row_h;
    if top < m.scroll {
        m.scroll = top;
    } else if top + m.row_h > m.scroll + m.list[3] {
        m.scroll = top + m.row_h - m.list[3];
    }
    m.scroll = m.scroll.clamp(0.0, m.max_scroll);
}

enum Found {
    Points(Vec<Id>),
    Edges(Vec<(Id, usize)>),
}

/// A picture that shows its whole image undistorted (it may be moved, turned or scaled): Clip, its points on the
/// image's corners in order, its sides in the image's ratio and at right angles.
pub fn shows_whole_image(o: &Object) -> bool {
    let Some(pic) = &o.picture else { return false };
    if pic.mode != model::PicMode::Clip || o.points.len() != 4 || pic.tex.len() != 4 {
        return false;
    }
    let (w, h) = (pic.w as f64, pic.h as f64);
    // The corners of its image, each within 1.5 px (a snip's frame falls between pixels).
    let whole = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].iter().zip(&pic.tex).all(|(c, t)| (c[0] - t[0]).abs() <= 1.5 && (c[1] - t[1]).abs() <= 1.5);
    let p: Vec<V> = o.points.iter().map(|p| p.p()).collect();
    let (a, b, c) = (p[1] - p[0], p[3] - p[0], p[2] - p[0]);
    let off = (a + b - c).len().max((a.x * b.x + a.y * b.y).abs() / a.len().max(1.0));
    let ratio = (a.len() / w.max(1.0)) / (b.len() / h.max(1.0)).max(1e-9);
    whole && off <= 1.5 && (ratio - 1.0).abs() < 0.02
}

/// How many pixels of its image one screen pixel of a picture shows (the larger of its two directions).
pub fn image_scale(o: &Object) -> f64 {
    let Some(pic) = &o.picture else { return 1.0 };
    let p: Vec<V> = o.points.iter().map(|p| p.p()).collect();
    let (u, w) = match (pic.mode, pic.frame) {
        (model::PicMode::Mirror | model::PicMode::Edge, Some(f)) => (v(f[1][0], f[1][1]).len(), v(f[2][0], f[2][1]).len()),
        _ if p.len() >= 4 => ((p[1] - p[0]).len(), (p[3] - p[0]).len()),
        _ => return 1.0,
    };
    (pic.w as f64 / u.max(1.0)).max(pic.h as f64 / w.max(1.0))
}

pub fn make_geo(o: &Object, scale: f64) -> Geo {
    o.geo(scale)
}


// ------------------------------------------------------------------ handles, ticks, LWin, LAlt, F1 / F2

impl Editor {
    /// LAlt or LWin held with the wheel: one side of a point only: LAlt the incoming side (towards the point
    /// before it), LWin the outgoing one (towards the point after it).
    fn one_side(&self) -> Option<usize> {
        if self.held.contains(&vk::LALT) || self.held.contains(&vk::ALT) {
            Some(0)
        } else if self.lwin.is_some() {
            Some(1)
        } else {
            None
        }
    }

    /// One side of a point's curvature (LAlt or LWin with the wheel): its handle on that side grows or
    /// shrinks; the handles are then set by hand (the sides differ). A rounded corner loses its roundness.
    fn curv_one_side(&mut self, pt: Id, side: usize, notches: f64) {
        let (step, now) = (self.cfg.curvature_step, self.now);
        let Some((oi, i)) = self.doc.locate(pt) else { return };
        // An open object's end has one handle: either key changes it.
        let (n, closed) = (self.doc.objects[oi].points.len(), self.doc.objects[oi].is_closed_shape());
        let side = if closed || n < 2 { side } else if i == 0 { 1 } else if i + 1 == n { 0 } else { side };
        let q = &mut self.doc.objects[oi].points[i];
        if q.round != [0.0; 2] {
            q.round = [0.0; 2];
            q.curvature = 0.0;
            q.handles = None;
        }
        let mut h = q.handles.unwrap_or(Handles { turn: [0.0; 2], len: [q.curvature.max(0.0); 2] });
        h.len[side] = (h.len[side] + notches * step).clamp(0.0, 2.0);
        q.handles = Some(h);
        q.modified = now;
        self.doc.objects[oi].modified = now;
    }

    /// One side of a point's roundness: it goes free.
    fn round_one_side(&mut self, pt: Id, side: usize, notches: f64) {
        let (step, now) = (self.cfg.curvature_step, self.now);
        let Some((oi, i)) = self.doc.locate(pt) else { return };
        let o = &mut self.doc.objects[oi];
        let closed = o.is_closed_shape();
        o.points[i].even = false;
        let g = o.gpts();
        let f = (geom::fraction_of(&g, closed, i, side) + notches * step).clamp(0.0, 1.0);
        let mut r = o.points[i].round;
        r[side] = geom::reach_of(&g, closed, i, f)[side];
        o.points[i].set_round(r);
        o.points[i].modified = now;
        o.modified = now;
    }

    /// The handles and ticks that show (see `grip_items`), for the editing layer.
    pub fn grips(&self) -> Grips {
        let mut out = Grips::default();
        if self.points_hidden() {
            return out;
        }
        let hot = self.hot_grip();
        for it in self.grip_items() {
            let hovered = hot == Some(it.grip);
            let (Grip::Handle { obj, .. } | Grip::Tick { obj, .. }) = it.grip;
            if !out.objs.contains(&obj) {
                out.objs.push(obj);
            }
            match it.grip {
                Grip::Handle { .. } => out.handles.push((it.from, it.at, it.mark, it.selected, hovered)),
                Grip::Tick { .. } => out.ticks.push((it.at, it.dir, it.mark, it.selected, hovered)),
            }
        }
        out
    }

    /// The handle tip or tick the pointer is on (hovered with nothing under way, or dragged): drawn bigger
    /// and brighter, the pointer hidden.
    pub fn hot_grip(&self) -> Option<Grip> {
        match &self.gesture {
            Gesture::Handle { obj, pt, side, .. } => Some(Grip::Handle { obj: *obj, pt: *pt, side: *side }),
            Gesture::Tick { obj, pt, side, .. } => Some(Grip::Tick { obj: *obj, pt: *pt, side: *side }),
            Gesture::None if matches!(self.ui, Ui::None) && self.batch.is_none() => self.hover_grip,
            _ => None,
        }
    }

    /// Whether a point's handles are set by hand (its mark gets a pale orange ring; automatic: pale purple).
    pub fn pinned(&self, pt: Id) -> bool {
        self.point(pt).is_some_and(|p| p.handles.is_some())
    }

    /// Handles show for the points within 70 px of the pointer (they or their handles' tips) while LWin is
    /// held or after it was tapped, and for the point whose handle is being dragged; a handle of length 0 (a
    /// sharp corner) shows as a short stub along its side, to pull it out. Ticks (the would-be points of a
    /// rounded corner, 8 px or more from it) show for the points selected or near the pointer, and selected
    /// ones.
    fn grip_items(&self) -> Vec<GripItem> {
        let mut out = Vec::new();
        let showing = self.show_handles || self.lwin.is_some();
        // A handle being dragged stays shown, whatever LWin does meanwhile.
        let dragged = match &self.gesture {
            Gesture::Handle { pt, .. } => Some(*pt),
            _ => None,
        };
        let (near, zone, short, stub) = (self.sz(70.0), self.sz(self.cfg.show_zone), self.sz(8.0), self.sz(STUB_PX));
        let c = self.cursor;
        for o in &self.doc.objects {
            if self.muted(o) || o.points.len() < 2 || o.picture.is_some() {
                continue;
            }
            let closed = o.is_closed_shape();
            let g = o.gpts();
            let n = g.len();
            let mine = dragged.filter(|pt| o.points.iter().any(|q| q.id == *pt));
            if mine.is_some() || showing {
                let hs = geom::handle_points(&g, closed);
                // A rounded corner shows ticks instead; a roundness that rounds nothing (a smooth point) hides nothing.
                let arcs = geom::arcs(&g, closed);
                for (i, q) in o.points.iter().enumerate() {
                    // Within 70 px of the point or of one of its handles' tips.
                    let close = q.p().dist(c).min(hs[i].0.dist(c)).min(hs[i].1.dist(c)) <= near;
                    if arcs[i].is_some() || self.hidden.contains(&q.id) || !(mine == Some(q.id) || (showing && close)) {
                        continue;
                    }
                    let prev = if i > 0 { Some(i - 1) } else if closed { Some(n - 1) } else { None };
                    let next = if i + 1 < n { Some(i + 1) } else if closed { Some(0) } else { None };
                    for (side, tip, nb) in [(0, hs[i].0, prev), (1, hs[i].1, next)] {
                        // An open object's end has one handle.
                        let Some(nb) = nb else { continue };
                        let grip = Grip::Handle { obj: o.id, pt: q.id, side };
                        let selected = self.sel_handle == Some((q.id, side));
                        if tip.dist(q.p()) >= 0.5 {
                            out.push(GripItem { grip, from: q.p(), at: tip, dir: (tip - q.p()).norm(), mark: q.handles.is_none(), selected });
                        } else {
                            let d = (g[nb].p - q.p()).norm();
                            if d.len() > 0.0 {
                                out.push(GripItem { grip, from: q.p(), at: q.p() + d * stub, dir: d, mark: q.handles.is_none(), selected });
                            }
                        }
                    }
                }
            }
            if g.iter().any(|q| q.round != [0.0; 2]) {
                for t in geom::ticks(&g, closed) {
                    let q = &o.points[t.i];
                    if t.at.dist(q.p()) < short || self.hidden.contains(&q.id) {
                        continue;
                    }
                    let selected = self.sel_ticks.contains(&(q.id, t.side));
                    if selected || self.sel_set.contains(&q.id) || q.p().dist(c) <= zone || t.at.dist(c) <= zone {
                        out.push(GripItem { grip: Grip::Tick { obj: o.id, pt: q.id, side: t.side }, from: q.p(), at: t.at, dir: t.dir, mark: q.even, selected });
                    }
                }
            }
        }
        out
    }

    /// The handle tip or tick under the pointer (within 7 px), and how far.
    pub fn grip_at(&self, p: V) -> Option<(f64, Grip)> {
        let r = self.sz(7.0);
        self.grip_items().into_iter().map(|it| (it.at.dist(p), it.grip)).filter(|(d, _)| *d <= r).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The handle tip or tick under the pointer when it is nearer than the point there (a press takes it).
    fn grip_under(&mut self, p: V) -> Option<Grip> {
        let (d, g) = self.grip_at(p)?;
        let pd = if let Hit::Point { pt, .. } = self.hit(p, false) { self.point(pt).map(|q| q.p().dist(p)) } else { None };
        pd.is_none_or(|pd| d < pd).then_some(g)
    }

    /// A handle or tick pressed: selected, and dragged from here. With LWin: a tick bakes its corner (two
    /// points on the curve); with LWin or LAlt a handle moves alone (the handles break).
    fn press_grip(&mut self, m: Main, g: Grip) {
        let lwin = self.lwin.is_some();
        let alone = lwin || self.alt();
        let c = self.cursor;
        match g {
            Grip::Tick { pt, side, .. } if lwin => self.bake_under(pt, Some(side)),
            Grip::Tick { obj, pt, side } => {
                if !self.sel.is_empty() {
                    self.select_only(&[], None);
                }
                self.sel_ticks = vec![(pt, side)];
                self.sel_handle = None;
                self.begin_edit();
                self.set_dynamic(vec![obj]);
                self.gesture = Gesture::Tick { main: m, obj, pt, side, start: c, moved: false };
            }
            Grip::Handle { obj, pt, side } => {
                self.sel_ticks.clear();
                self.sel_handle = Some((pt, side));
                self.begin_edit();
                self.set_dynamic(vec![obj]);
                self.gesture = Gesture::Handle { main: m, obj, pt, side, alone, start: c, moved: false };
            }
        }
        self.edit_changed();
        self.dirty = true;
    }

    fn grip_move(&mut self, p: V) {
        let now = self.now;
        let drag = self.sz(self.cfg.drag_start);
        match self.gesture.clone() {
            Gesture::Handle { obj, pt, side, alone, start, moved, .. } => {
                if !moved && p.dist(start) < drag {
                    return;
                }
                if let Gesture::Handle { moved, .. } = &mut self.gesture {
                    *moved = true;
                }
                // From the object as it was when the drag began.
                let Some(o0) = self.snap.as_ref().and_then(|s| s.iter().find(|o| o.id == obj)).cloned() else { return };
                let Some(i) = o0.index_of(pt) else { return };
                let closed = o0.is_closed_shape();
                let mut g = o0.gpts();
                let hs = geom::handle_points(&g, closed);
                let q = g[i].p;
                let (mut win, mut wout) = hs[i];
                // Ctrl: held to the X or Y axis through the point.
                let tip = if self.ctrl() {
                    let d = p - q;
                    if d.x.abs() >= d.y.abs() { v(p.x, q.y) } else { v(q.x, p.y) }
                } else {
                    p
                };
                if side == 0 { win = tip } else { wout = tip }
                // Aligned (set by hand so, or automatic and smooth): the other handle turns with it (keeping
                // its length). Broken, or automatic at a corner or pinch: the other stays where it was, so the
                // handles set by hand carry on from the automatic ones without a jump.
                let aligned = match g[i].handles {
                    Some(h) => h.aligned(),
                    None => geom::in_line(q, hs[i].0, hs[i].1),
                };
                if !alone && aligned {
                    let d = (tip - q).norm();
                    if side == 0 {
                        wout = q - d * (hs[i].1 - q).len();
                    } else {
                        win = q - d * (hs[i].0 - q).len();
                    }
                }
                geom::pin(&mut g, closed, i, Some(win), Some(wout));
                if let Some(o) = self.doc.get_mut(obj) {
                    if let Some(x) = o.points.get_mut(i) {
                        x.take(&g[i]);
                        x.modified = now;
                    }
                    o.modified = now;
                }
                self.touched(obj);
            }
            Gesture::Tick { obj, pt, side, start, moved, .. } => {
                if !moved && p.dist(start) < drag {
                    return;
                }
                if let Gesture::Tick { moved, .. } = &mut self.gesture {
                    *moved = true;
                }
                // Shift held (before or after the press): that side alone, the corner free; Ctrl: both sides
                // alike, the corner even.
                let (shift, ctrl) = (self.shift(), self.ctrl());
                let Some(o) = self.doc.get_mut(obj) else { return };
                let Some(i) = o.index_of(pt) else { return };
                let closed = o.is_closed_shape();
                let mut g = o.gpts();
                let n = g.len();
                let q = g[i].p;
                let nb = if side == 0 { g[(i + n - 1) % n].p } else { g[(i + 1) % n].p };
                let even = if ctrl { true } else if shift { false } else { g[i].even };
                g[i].even = even;
                let max = geom::reach_of(&g, closed, i, 1.0)[side];
                let r = (p - q).dot((nb - q).norm()).clamp(0.0, max);
                let x = &mut o.points[i];
                x.even = even;
                let mut nr = x.round;
                if even {
                    nr = [r, r];
                } else {
                    nr[side] = r;
                }
                x.set_round(nr);
                x.modified = now;
                o.modified = now;
                self.touched(obj);
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn grip_finish(&mut self) {
        if let Gesture::Handle { moved: false, .. } = self.gesture {
            // Clicked, not dragged: nothing changed (with LWin: the selected points' handles aligned).
            self.gesture = Gesture::None;
            self.snap = None;
            self.end_gesture();
            if self.lwin.is_some() {
                self.align_selected();
            }
            return;
        }
        let g = std::mem::replace(&mut self.gesture, Gesture::None);
        let (action, note) = match &g {
            Gesture::Handle { obj, .. } => ("handles", format!("moved a handle of {}", self.names(&[*obj]))),
            Gesture::Tick { obj, .. } => ("roundness", format!("set the roundness of {}", self.names(&[*obj]))),
            _ => return,
        };
        self.base_changed();
        self.commit(action, note, Vec::new());
        self.end_gesture();
    }

    /// RButton's menu on a point: its handles or roundness (the selected points', when it is one of them):
    /// h aligned, u automatic, k sharp (curvature 0), m smooth (curvature 1), o roundness off, e even, r free,
    /// b the rounded corner (`clicked`) as two points.
    fn points_action(&mut self, key: char, pts: Vec<Id>, clicked: Id) {
        if key == 'b' {
            return self.bake_under(clicked, None);
        }
        let now = self.now;
        self.edit(|e| {
            let mut done = 0;
            for id in &pts {
                if key == 'e' {
                    let f = e.round_fraction(*id);
                    let Some(p) = e.point_mut(*id) else { continue };
                    if p.even {
                        continue;
                    }
                    p.even = true;
                    p.modified = now;
                    if p.round != [0.0; 2] {
                        e.set_round_fraction(*id, f);
                    }
                    done += 1;
                    continue;
                }
                let Some(p) = e.point_mut(*id) else { continue };
                let before = p.clone();
                match key {
                    'h' => {
                        if let Some(h) = p.handles.filter(|h| !h.aligned()) {
                            let t = (h.turn[0] + h.turn[1]) / 2.0;
                            p.handles = Some(Handles { turn: [t, t], len: h.len });
                        }
                    }
                    'u' => p.handles = None,
                    'k' => {
                        p.curvature = 0.0;
                        p.handles = None;
                    }
                    'm' => p.set_curvature(1.0),
                    'o' => p.set_round([0.0; 2]),
                    'r' => p.even = false,
                    _ => {}
                }
                if *p != before {
                    p.modified = now;
                    done += 1;
                }
            }
            if done == 0 {
                return None;
            }
            let objs = e.owners_of(&pts);
            let (action, what) = match key {
                'h' => ("handles", "aligned the handles of"),
                'u' => ("handles", "made automatic the handles of"),
                'k' => ("curvature", "made sharp"),
                'm' => ("curvature", "made smooth"),
                'o' => ("roundness", "took the roundness off"),
                'e' => ("corners", "made even the corners of"),
                _ => ("corners", "made free the corners of"),
            };
            Some((action.into(), format!("{what} {done} point{} of {}", if done == 1 { "" } else { "s" }, e.names(&objs))))
        });
    }

    /// RButton's menu on a handle's tip (a aligned, u automatic, z its length 0, k sharp, m smooth) or on a
    /// tick (e even: the other side as this one, f free, x this side's roundness off, o roundness off, b the
    /// corner as two points).
    fn grip_action(&mut self, tick: bool, key: char, pt: Id, side: usize) {
        match (tick, key) {
            (true, 'x') => return self.zero_ticks(vec![(pt, side)]),
            (true, 'b') => return self.bake_under(pt, Some(side)),
            _ => {}
        }
        let now = self.now;
        self.edit(|e| {
            let (oi, i) = e.doc.locate(pt)?;
            let o = &mut e.doc.objects[oi];
            let closed = o.is_closed_shape();
            let mut g = o.gpts();
            let p = &mut o.points[i];
            let before = p.clone();
            match (tick, key) {
                (true, 'e') => {
                    g[i].even = true;
                    let max = geom::reach_of(&g, closed, i, 1.0)[side];
                    let r = p.round[side].min(max);
                    p.even = true;
                    p.set_round([r, r]);
                }
                (true, 'f') => p.even = false,
                (true, 'o') => p.set_round([0.0; 2]),
                (false, 'a') => {
                    if let Some(h) = p.handles.filter(|h| !h.aligned()) {
                        let t = (h.turn[0] + h.turn[1]) / 2.0;
                        p.handles = Some(Handles { turn: [t, t], len: h.len });
                    }
                }
                (false, 'u') => p.handles = None,
                (false, 'z') => {
                    // This handle on the point (length 0); the other as it is.
                    let hs = geom::handle_points(&g, closed);
                    let q = g[i].p;
                    let (win, wout) = if side == 0 { (q, hs[i].1) } else { (hs[i].0, q) };
                    geom::pin(&mut g, closed, i, Some(win), Some(wout));
                    p.take(&g[i]);
                }
                (false, 'k') => {
                    p.curvature = 0.0;
                    p.handles = None;
                }
                (false, 'm') => p.set_curvature(1.0),
                _ => {}
            }
            if *p == before {
                return None;
            }
            p.modified = now;
            o.modified = now;
            let name = o.name.clone();
            let (action, what) = match (tick, key) {
                (true, 'e') => ("corners", "made even the rounded corner"),
                (true, 'f') => ("corners", "made free the rounded corner"),
                (true, _) => ("roundness", "took the roundness off the corner"),
                (false, 'a') => ("handles", "aligned the handles"),
                (false, 'u') => ("handles", "made automatic the handles"),
                (false, 'z') => ("handles", "set a handle's length to 0"),
                (false, 'k') => ("curvature", "made sharp a point"),
                _ => ("curvature", "made smooth a point"),
            };
            Some((action.into(), format!("{what} of {name}")))
        });
    }

    /// LWin+click (wherever it is): the selected points' handles set by hand aligned again (each keeps its
    /// length).
    fn align_selected(&mut self) {
        self.handles_of_selected(false);
    }

    /// LWin+Rmouse click (wherever it is): the selected points' curvature 0 (sharp, if automatic), and their
    /// handles set by hand aligned again.
    fn sharpen_selected(&mut self) {
        self.handles_of_selected(true);
    }

    fn handles_of_selected(&mut self, sharpen: bool) {
        if self.sel.is_empty() {
            self.toast("Select points first", 1200);
            return;
        }
        let sel = self.sel.clone();
        let needs = sel.iter().filter_map(|id| self.point(*id)).any(|p| p.handles.is_some_and(|h| !h.aligned()) || (sharpen && p.curvature != 0.0));
        if !needs {
            self.toast(if sharpen { "Sharp already, the handles aligned" } else { "The handles are aligned already (LWin+Rmouse: curvature 0)" }, 1400);
            return;
        }
        let now = self.now;
        self.edit(|e| {
            for id in &sel {
                let Some(p) = e.point_mut(*id) else { continue };
                let before = (p.curvature, p.handles);
                if sharpen {
                    p.curvature = 0.0;
                }
                if let Some(h) = p.handles.filter(|h| !h.aligned()) {
                    let t = (h.turn[0] + h.turn[1]) / 2.0;
                    p.handles = Some(Handles { turn: [t, t], len: h.len });
                }
                if (p.curvature, p.handles) != before {
                    p.modified = now;
                }
            }
            let objs = e.owners_of(&sel);
            let n = sel.len();
            let what = if sharpen { "made sharp (curvature 0)" } else { "aligned the handles of" };
            Some((if sharpen { "curvature" } else { "handles" }.into(), format!("{what} {n} point{} of {}", if n == 1 { "" } else { "s" }, e.names(&objs))))
        });
    }

    /// A rounded corner becomes its two ticks as points (the curve stays), selected (the one of `side`
    /// active).
    fn bake_under(&mut self, pt: Id, side: Option<usize>) {
        let now = self.now;
        self.edit(|e| {
            let (oi, i) = e.doc.locate(pt)?;
            let closed = e.doc.objects[oi].is_closed_shape();
            let g = e.doc.objects[oi].gpts();
            let (b, si) = geom::bake(&g, closed, i)?;
            let ids = [e.doc.ids.point(), e.doc.ids.point()];
            let o = &mut e.doc.objects[oi];
            let mut pts = o.points.clone();
            pts.remove(i);
            for (k, id) in ids.iter().enumerate() {
                let mut p = Point::at(*id, b[si + k].p, b[si + k].thick, b[si + k].curv, now);
                p.even = b[si + k].even;
                pts.insert(si + k, p);
            }
            for (p, gp) in pts.iter_mut().zip(&b) {
                if p.gpt() != *gp {
                    p.take(gp);
                    p.modified = now;
                }
            }
            o.points = pts;
            o.modified = now;
            let obj = o.id;
            e.select_only(&ids, Some(ids[side.unwrap_or(1)]));
            Some(("baked".into(), format!("made the rounded corner of {} two points", e.names(&[obj]))))
        });
    }

    /// X on ticks: their sides' roundness goes (an even corner: both sides).
    fn zero_ticks(&mut self, ticks: Vec<(Id, usize)>) {
        let now = self.now;
        self.edit(|e| {
            let mut objs = Vec::new();
            for (pt, side) in &ticks {
                let Some(obj) = e.owner(*pt) else { continue };
                let Some(p) = e.point_mut(*pt) else { continue };
                let mut r = p.round;
                if p.even {
                    r = [0.0; 2];
                } else {
                    r[*side] = 0.0;
                }
                p.set_round(r);
                p.modified = now;
                if !objs.contains(&obj) {
                    objs.push(obj);
                }
            }
            e.sel_ticks.clear();
            if objs.is_empty() {
                return None;
            }
            Some(("roundness".into(), format!("took the roundness off {} side{} of {}", ticks.len(), if ticks.len() == 1 { "" } else { "s" }, e.names(&objs))))
        });
    }

    /// The wheel with ticks selected: their sides' roundness (an even corner: both sides; LAlt or LWin:
    /// only the tick's side, and the corner goes free).
    fn wheel_ticks(&mut self, notches: f64) {
        let ticks = self.sel_ticks.clone();
        let one = self.one_side();
        let (step, now) = (self.cfg.curvature_step, self.now);
        self.edit(|e| {
            let mut objs = Vec::new();
            for (pt, side) in &ticks {
                if one.is_some() {
                    // LAlt or LWin: only the tick's own side (the corner goes free).
                    e.round_one_side(*pt, *side, notches);
                } else {
                    let Some((oi, i)) = e.doc.locate(*pt) else { continue };
                    let o = &mut e.doc.objects[oi];
                    let closed = o.is_closed_shape();
                    let g = o.gpts();
                    let f = (geom::fraction_of(&g, closed, i, *side) + notches * step).clamp(0.0, 1.0);
                    let r = geom::reach_of(&g, closed, i, f);
                    let q = &mut o.points[i];
                    let mut nr = q.round;
                    if q.even { nr = r } else { nr[*side] = r[*side] }
                    q.set_round(nr);
                    q.modified = now;
                    o.modified = now;
                }
                if let Some(o) = e.owner(*pt) {
                    if !objs.contains(&o) {
                        objs.push(o);
                    }
                }
            }
            e.sel_ticks = ticks.clone();
            if objs.is_empty() {
                return None;
            }
            Some(("roundness".into(), format!("set the roundness of {}", e.names(&objs))))
        });
        self.sel_ticks = ticks;
    }

    /// LAlt and a quick 1, 2, 3, 4, E or R: that setting of the objects with a selected point back to what
    /// it was when they were made (curvature and handles, roundness, thickness, colour, size, turn); objects
    /// whose points were added or taken away keep theirs (but for colour and size).
    fn reset_to_born(&mut self, k: u16) {
        let objs = self.selected_objects();
        if objs.is_empty() {
            self.toast("Select points first: LAlt and a quick 1, 2, 3, 4, E or R put that setting back as it was made", 1800);
            return;
        }
        let what = match k {
            vk::K1 => "curvature",
            vk::K2 => "roundness",
            vk::K3 => "thickness",
            vk::K4 => "colour",
            vk::E => "size",
            _ => "turn",
        };
        let now = self.now;
        let mut kept = 0;
        self.edit(|e| {
            let mut done = Vec::new();
            for id in &objs {
                let Some(o) = e.doc.get_mut(*id) else { continue };
                let Some(b) = o.born.clone() else {
                    kept += 1;
                    continue;
                };
                let same = b.points.len() == o.points.len();
                let n = o.points.len().max(1) as f64;
                let centre = |ps: &[Point]| ps.iter().fold(v(0.0, 0.0), |a, p| a + p.p()) * (1.0 / ps.len().max(1) as f64);
                match k {
                    vk::K4 => {
                        o.color = b.color;
                        o.fill = b.fill;
                    }
                    vk::E => {
                        let (c, cb) = (centre(&o.points), centre(&b.points));
                        let rms = |ps: &[Point], c: V| (ps.iter().map(|p| (p.p() - c).len().powi(2)).sum::<f64>() / ps.len().max(1) as f64).sqrt();
                        let (r, rb) = (rms(&o.points, c), rms(&b.points, cb));
                        if r < 1e-9 {
                            continue;
                        }
                        for p in &mut o.points {
                            let q = c + (p.p() - c) * (rb / r);
                            p.set(q);
                            p.modified = now;
                        }
                    }
                    _ if !same => {
                        kept += 1;
                        continue;
                    }
                    vk::K1 => {
                        for (p, q) in o.points.iter_mut().zip(&b.points) {
                            p.curvature = q.curvature;
                            p.handles = q.handles;
                            p.modified = now;
                        }
                    }
                    vk::K2 => {
                        // As made, for the size it has now.
                        let made: Vec<GPt> = b.points.iter().map(|p| p.gpt()).collect();
                        let now_even: Vec<GPt> = o.points.iter().zip(&b.points).map(|(p, q)| GPt { even: q.even, ..p.gpt() }).collect();
                        let rounds = geom::scaled_rounds(&made, &now_even, o.is_closed_shape());
                        for ((p, q), r) in o.points.iter_mut().zip(&b.points).zip(rounds) {
                            p.round = r;
                            p.even = q.even;
                            p.modified = now;
                        }
                    }
                    vk::K3 => {
                        for (p, q) in o.points.iter_mut().zip(&b.points) {
                            p.thickness = q.thickness;
                            p.modified = now;
                        }
                    }
                    _ => {
                        // The turn that best lays the points on how they were made, about their centre.
                        let (c, cb) = (centre(&o.points), centre(&b.points));
                        let (mut sx, mut sy) = (0.0, 0.0);
                        for (p, q) in o.points.iter().zip(&b.points) {
                            let (a, w) = (p.p() - c, q.p() - cb);
                            sx += a.dot(w);
                            sy += a.cross(w);
                        }
                        let ang = sy.atan2(sx);
                        for p in &mut o.points {
                            let q = c + (p.p() - c).rotate(ang);
                            p.set(q);
                            p.modified = now;
                        }
                    }
                }
                let _ = n;
                o.modified = now;
                done.push(*id);
            }
            if done.is_empty() {
                return None;
            }
            Some(("reset".into(), format!("put back the {what} {} had when made", e.names(&done))))
        });
        if kept > 0 {
            self.toast(format!("{kept} object{} kept {} (changed too much since made)", if kept == 1 { "" } else { "s" }, if kept == 1 { "its" } else { "theirs" }), 1600);
        }
    }

    /// F1 and Q, A, Z, S or D: what an Lmouse drag on the empty screen draws; F2 and S or D: S or D alone
    /// grow from a corner, with Space from the centre (and back).
    fn f_combo(&mut self, fk: u16, k: u16) {
        if fk == vk::F1 {
            self.defaults.lmouse = match k {
                vk::Q => Make::Free,
                vk::Z => Make::Arrow,
                vk::S => Make::Square,
                vk::D => Make::Rect,
                _ => Make::Line,
            };
            self.toast(format!("Lmouse on the empty screen draws {}", self.defaults.lmouse.word()), 1600);
        } else if k == vk::S || k == vk::D {
            let f = if k == vk::S { &mut self.defaults.s_flip } else { &mut self.defaults.d_flip };
            *f = !*f;
            let (key, flip) = (if k == vk::S { "S" } else { "D" }, *f);
            self.toast(if flip { format!("{key} grows from a corner, Space+{key} from the centre") } else { format!("{key} grows from the centre, Space+{key} from a corner") }, 1600);
        }
    }

    /// F1 tapped alone: the magnifier on or off.
    pub fn toggle_magnifier(&mut self) {
        self.mag.on = !self.mag.on;
        self.toast(if self.mag.on { "Magnifier on · F2+Wheel: its size · F3+Wheel: its zoom · F4+Wheel: a slower mouse · F1: off" } else { "Magnifier off (F2 renames, F3 opens its menu, F4 the settings of new objects again)" }, 2200);
        self.dirty = true;
    }

    /// F2 (`size`) or F3 held, the wheel turned, the magnifier on: its size or its zoom.
    fn magnifier_wheel(&mut self, size: bool, notches: f64) {
        if let Some((fk, _)) = self.fkey {
            // F2 let go after this is no rename.
            self.fkey = Some((fk, true));
        }
        if size {
            self.mag.size = (self.mag.size * 1.12f64.powf(notches)).clamp(MAG_SIZES.0, MAG_SIZES.1);
            self.toast(format!("Magnifier: {:.0} px across", self.mag.size), 900);
        } else {
            self.mag.zoom = (self.mag.zoom * 1.15f64.powf(notches)).clamp(MAG_ZOOMS.0, MAG_ZOOMS.1);
            self.toast(format!("Magnifier: {:.1} times", self.mag.zoom), 900);
        }
        self.dirty = true;
    }

    /// Lmouse on the empty screen: what F1 chose (a line unless changed); A: a line.
    fn begin_made(&mut self, m: Main, p: V) {
        if m != Main::Btn(Btn::L) {
            return self.begin_new(m, p);
        }
        match self.defaults.lmouse {
            Make::Line => self.begin_new(m, p),
            Make::Free => self.begin_free(m),
            Make::Arrow => {
                self.begin_edit();
                self.gesture = Gesture::Arrow { main: m, start: p, obj: None, notches: 0.0, even: false };
            }
            Make::Square => self.begin_rect(m, true, !self.defaults.s_flip),
            Make::Rect => self.begin_rect(m, false, !self.defaults.d_flip),
        }
    }
}


// ------------------------------------------------------------------ picture modes, grabbing the screen

/// The affine frame (top left, width vector, height vector of a `w` x `h` image) that best lays image
/// points `tex` on screen points `pts` (least squares).
pub fn fit_frame(pts: &[V], tex: &[[f64; 2]], w: f64, h: f64) -> Option<[[f64; 2]; 3]> {
    let n = pts.len().min(tex.len());
    if n < 3 {
        return None;
    }
    // Solve [x y 1] * M = [X Y] for M (3 x 2): the normal equations.
    let mut a = [[0.0f64; 3]; 3];
    let mut bx = [0.0f64; 3];
    let mut by = [0.0f64; 3];
    for i in 0..n {
        let r = [tex[i][0], tex[i][1], 1.0];
        for j in 0..3 {
            for k in 0..3 {
                a[j][k] += r[j] * r[k];
            }
            bx[j] += r[j] * pts[i].x;
            by[j] += r[j] * pts[i].y;
        }
    }
    let det = |m: &[[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let d = det(&a);
    if d.abs() < 1e-12 {
        return None;
    }
    let solve = |b: &[f64; 3]| {
        let mut out = [0.0; 3];
        for c in 0..3 {
            let mut m = a;
            for r in 0..3 {
                m[r][c] = b[r];
            }
            out[c] = det(&m) / d;
        }
        out
    };
    let (mx, my) = (solve(&bx), solve(&by));
    // x' = mx[0] x + mx[1] y + mx[2]; the image's top left, (w, 0) and (0, h).
    let o = [mx[2], my[2]];
    Some([o, [mx[0] * w, my[0] * w], [mx[1] * h, my[1] * h]])
}

impl Editor {
    /// LWin+RButton: the snip, drawn as every other object is (2026-12-04: click, move, click; no drag any
    /// more): its first corner where the pointer is now, the rectangle following the pointer with no button held
    /// (Space moves it, as always), always sharp; a Lmouse click sets the opposite corner and the screen under it
    /// becomes a sticky picture (`Effect::Grab`, then `grabbed`). Esc or a Rmouse click ends it with nothing.
    pub fn begin_snip(&mut self) {
        self.cancel_all();
        if let Some((_, used)) = self.lwin.as_mut() {
            // LWin+RButton on a sticky object: LWin let go is no tap.
            *used = true;
        }
        self.snip = true;
        self.snip_obj = None;
        self.begin_snip_rect();
        self.toast("Snip: click the opposite corner (Space moves it) · Esc or Rmouse: none", 2500);
        self.dirty = true;
    }

    /// The snip is under way (its rectangle following the pointer).
    pub fn snipping(&self) -> bool {
        self.snip
    }

    /// The RButton of LWin+RButton went up (AutoHotkey's command 25): the rectangle goes on following the
    /// pointer, as after any key or button that starts an object. Nothing to do.
    pub fn snip_released(&mut self, _b: Btn) {}

    fn begin_snip_rect(&mut self) {
        // Its "main" is the RButton that started it: going up (seen by the hooks or not) it changes nothing.
        self.begin_rect(Main::Btn(Btn::R), false, false);
        if let Gesture::Rect { grab, round, curv, even, .. } = &mut self.gesture {
            *grab = true;
            *round = [SNIP_ROUND; 2];
            *curv = 0.0;
            *even = true;
        }
    }

    /// The input while snipping: true when the snip took it.
    fn snip_input(&mut self, ev: Input) -> bool {
        match ev {
            Input::Button { b: Btn::L, down: true } => {
                let obj = if let Gesture::Rect { obj, .. } = &self.gesture { *obj } else { None };
                match obj {
                    Some(id) => {
                        // The opposite corner: the picture is taken.
                        self.snip_obj = Some(id);
                        self.snip = false;
                        self.finish_gesture();
                    }
                    None if !matches!(self.gesture, Gesture::Rect { .. }) => self.begin_snip_rect(),
                    // A click on the first corner itself: nothing to take yet; it goes on following.
                    None => {}
                }
                self.dirty = true;
                true
            }
            Input::Button { b: Btn::R, down: true } | Input::Key { vk: vk::ESC, down: true } => {
                self.snip_end();
                true
            }
            // Buttons going up (the RButton of LWin+RButton, the click's Lmouse): nothing.
            Input::Button { down: false, .. } => true,
            // Space moves the rectangle while it is drawn; the pointer grows it; Tab+H shows or hides its points.
            Input::Key { vk: vk::SPACE | vk::TAB, .. } | Input::Key { down: false, .. } | Input::Move { .. } | Input::Delta { .. } => false,
            Input::Key { vk: vk::H, .. } => !self.held.contains(&vk::TAB),
            _ => true,
        }
    }

    fn snip_end(&mut self) {
        self.cancel_all();
        self.snip = false;
        self.snip_obj = None;
        self.effects.push(Effect::SnipEnded);
        self.dirty = true;
    }

    /// The host's capture of the screen under object `id` (`file`, `w` x `h`, its top left at `at`): the
    /// object becomes a picture of it (keeping its own look). Squares and rectangles start in Clip mode,
    /// other shapes in Mirror mode.
    pub fn grabbed(&mut self, id: Id, file: String, w: u32, h: u32, at: V) {
        let now = self.now;
        let pin = self.snip_obj.take() == Some(id);
        self.edit(|e| {
            if pin {
                // A snip: pinned on top of everything, its own (no parent), its aspect ratio locked.
                let i = e.doc.index(id)?;
                let o = e.doc.objects.remove(i);
                e.doc.objects.push(o);
            }
            let o = e.doc.get_mut(id)?;
            let rect = matches!(o.kind, Kind::Rectangle | Kind::Square | Kind::Picture) && o.points.len() == 4;
            let mut pic = model::Picture::new(file, w, h);
            pic.source = Some("the screen under it".into());
            pic.mode = if rect { model::PicMode::Clip } else { model::PicMode::Mirror };
            pic.frame = (!rect).then_some([[at.x, at.y], [w as f64, 0.0], [0.0, h as f64]]);
            pic.tex = o.points.iter().map(|p| [p.x - at.x, p.y - at.y]).collect();
            if !rect {
                pic.lock_aspect = false;
            }
            if pin {
                // A snip is only options every object has: Sticky on, the aspect ratio locked, nobody's child.
                pic.lock_aspect = true;
                pic.source = Some(SNIP_SOURCE.into());
                o.parent = None;
            }
            o.picture = Some(pic);
            if pin {
                o.sticky = true;
            }
            o.fill = None;
            o.closed = true;
            o.kind = Kind::Picture;
            if !o.renamed {
                o.name = model::auto_name(Kind::Picture, id);
            }
            o.modified = now;
            let name = o.name.clone();
            Some(("grabbed".into(), if pin { format!("snipped {name}, a sticky picture of the screen") } else { format!("made {name} a picture of the screen under it") }))
        });
        if pin {
            self.select_only(&[], None);
            self.toast("Copied, and pinned: drag it; its corners scale it; RButton: its menu (Delete it); Esc hides the pins", 2500);
        }
    }

    /// A picture's mode (RButton menu). To Clip: the host bakes what shows into a new image (`baked`);
    /// Clip to Mirror or Edge: the image's place from where its points are; Mirror to Edge: the mirrored
    /// tile nearest the object's centre stays, edge pixels round it.
    fn set_pic_mode(&mut self, id: Id, mode: model::PicMode) {
        let Some(o) = self.doc.get(id) else { return };
        let Some(pic) = o.picture.clone() else { return };
        if pic.mode == mode {
            return;
        }
        if mode == model::PicMode::Clip {
            self.effects.push(Effect::BakePicture(id));
            return;
        }
        let pts: Vec<V> = o.points.iter().map(|p| p.p()).collect();
        let (w, h) = (pic.w as f64, pic.h as f64);
        let mut frame = match pic.mode {
            model::PicMode::Clip => {
                let tex = if pic.tex.len() == pts.len() { pic.tex.clone() } else { vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]] };
                fit_frame(&pts, &tex, w, h)
            }
            _ => pic.frame,
        };
        if let (model::PicMode::Mirror, model::PicMode::Edge, Some(f)) = (pic.mode, mode, frame) {
            let (o0, u, wv) = (v(f[0][0], f[0][1]), v(f[1][0], f[1][1]), v(f[2][0], f[2][1]));
            let c = pts.iter().fold(v(0.0, 0.0), |a, p| a + *p) * (1.0 / pts.len().max(1) as f64);
            let det = u.cross(wv);
            if det.abs() > 1e-9 {
                let (a, b) = ((c - o0).cross(wv) / det, u.cross(c - o0) / det);
                let (i, j) = (a.floor(), b.floor());
                let (fi, fj) = ((i as i64).rem_euclid(2) == 1, (j as i64).rem_euclid(2) == 1);
                let o2 = o0 + u * (i + if fi { 1.0 } else { 0.0 }) + wv * (j + if fj { 1.0 } else { 0.0 });
                let (u2, w2) = (if fi { u * -1.0 } else { u }, if fj { wv * -1.0 } else { wv });
                frame = Some([[o2.x, o2.y], [u2.x, u2.y], [w2.x, w2.y]]);
            }
        }
        let now = self.now;
        self.edit(|e| {
            let o = e.doc.get_mut(id)?;
            let pic = o.picture.as_mut()?;
            pic.mode = mode;
            pic.frame = frame;
            o.modified = now;
            let name = o.name.clone();
            let word = if mode == model::PicMode::Mirror { "mirror" } else { "edge" };
            Some(("picture-mode".into(), format!("{name}: {word} mode")))
        });
    }

    /// The host baked picture `id` (what showed of it, mirrored tiles or edge pixels too) into `file`
    /// (`w` x `h`, its top left at `at`): Clip mode, the image on its points.
    pub fn baked(&mut self, id: Id, file: String, w: u32, h: u32, at: V) {
        let now = self.now;
        self.edit(|e| {
            let o = e.doc.get_mut(id)?;
            let tex: Vec<[f64; 2]> = o.points.iter().map(|p| [p.x - at.x, p.y - at.y]).collect();
            let pic = o.picture.as_mut()?;
            pic.file = file;
            pic.w = w;
            pic.h = h;
            pic.mode = model::PicMode::Clip;
            pic.frame = None;
            pic.tex = tex;
            o.modified = now;
            let name = o.name.clone();
            Some(("picture-mode".into(), format!("{name}: clip mode (what showed of it kept)")))
        });
    }
}
