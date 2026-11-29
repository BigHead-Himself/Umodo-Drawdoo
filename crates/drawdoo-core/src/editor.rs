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
//! with none, it closes the open menu; with none, Drawdoo goes away.

use crate::geom::{self, GPt, Sample, V, v};
use crate::model::{self, DEFAULT_COLOR, Doc, Id, Kind, Object, Point};
use crate::ops::{self, History, Op};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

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
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const K1: u16 = 0x31;
    pub const K2: u16 = 0x32;
    pub const K3: u16 = 0x33;
    pub const A: u16 = 0x41;
    pub const C: u16 = 0x43;
    pub const D: u16 = 0x44;
    pub const E: u16 = 0x45;
    pub const F: u16 = 0x46;
    pub const N: u16 = 0x4E;
    pub const Q: u16 = 0x51;
    pub const R: u16 = 0x52;
    pub const S: u16 = 0x53;
    pub const V: u16 = 0x56;
    pub const W: u16 = 0x57;
    pub const X: u16 = 0x58;
    pub const Y: u16 = 0x59;
    pub const Z: u16 = 0x5A;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
    pub const F1: u16 = 0x70;
    pub const F2: u16 = 0x71;
    pub const F3: u16 = 0x72;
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
    /// Wheel notches, up positive.
    Wheel { notches: f64 },
    /// A character typed into an open text field (the host translates keys
    /// with the keyboard layout when `wants_text` says so).
    Char(char),
}

/// What the host must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Confine the pointer to this rectangle (left, top, right, bottom), or free it.
    Clip(Option<[i32; 4]>),
    /// Put the pointer here.
    Warp(i32, i32),
    /// New operations are in the history: append them to the file, save the snapshot.
    Saved,
    /// Find out what these objects point at (window, UI element) and give it to `set_targets`.
    Targets(Vec<Id>),
    /// Drawdoo goes inactive (Esc: and hidden).
    Deactivate { hide: bool },
    /// F1 / F2 / F3.
    OpenFile(FileNav),
    /// Insert: the file gets this name (the host renames it, then calls `file_renamed`).
    RenameFile(String),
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
    pub select_radius: f64,
    pub extend_zone: f64,
    pub curve_zone: f64,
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
    pub corner_degrees: f64,
    pub min_thickness: f64,
    pub max_thickness: f64,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            select_radius: 16.0,
            extend_zone: 70.0,
            curve_zone: 28.0,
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
            fit_tolerance: 1.25,
            corner_degrees: 55.0,
            min_thickness: 1.0,
            max_thickness: 30.0,
        }
    }
}

/// An object's curve, cached until it changes.
#[derive(Clone, Debug)]
pub struct Geo {
    /// The whole curve (hit testing).
    pub samples: Vec<Sample>,
    /// The curve to draw: cut short under an arrow's head.
    pub shaft: Vec<Sample>,
    pub head: Option<geom::Head>,
    /// Left, top, right, bottom, with the stroke's width.
    pub bbox: [f64; 4],
}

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

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub key: char,
    pub label: String,
    pub enabled: bool,
    pub rect: [f64; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub title: String,
    pub rect: [f64; 4],
    pub items: Vec<MenuItem>,
}

/// The colour panel (3): hue, saturation, value, alpha sliders, their text
/// fields, the padlock, DEFAULT.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorPanel {
    pub rect: [f64; 4],
    pub tracks: [[f64; 4]; 4],
    pub fields: [[f64; 4]; 4],
    pub lock: [f64; 4],
    pub default: [f64; 4],
    pub hsva: [f64; 4],
    pub locked: bool,
    /// The text field being typed into, and its text.
    pub editing: Option<(usize, String, bool)>,
    pub scale: f64,
}

pub const HSVA_MAX: [f64; 4] = [360.0, 100.0, 100.0, 100.0];

#[derive(Clone, Debug, PartialEq)]
pub enum RenameTarget {
    Object(Id),
    File,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextField {
    pub rect: [f64; 4],
    pub title: String,
    pub text: String,
    pub caret: usize,
    /// Everything selected: the first character typed replaces it.
    pub all: bool,
    pub target: RenameTarget,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ui {
    None,
    Align(Menu),
    Color(ColorPanel),
    Text(TextField),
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
    N,
    R,
    E,
    K1,
    K2,
    K3,
    V,
    Y,
    Ins,
    F1,
    F2,
    F3,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BarKind {
    Curvature,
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
    f0: f64,
    f: f64,
    pts: Vec<(Id, V, f64)>,
    pivot: V,
    various: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BatchAct {
    Select,
    Deselect,
    DeletePoints,
    DeleteSegments,
}

#[derive(Clone, Debug)]
enum Gesture {
    None,
    /// A press on a point: a click, or the start of a drag.
    Press { main: Main, pt: Id, was_selected: bool, start: V },
    Move { main: Main, start: V, pts: Vec<(Id, V)>, t0: i64, path: Vec<[f64; 3]> },
    Extend { main: Main, obj: Id, at_start: bool, anchor: V, new_pt: Id, mid: Option<Id>, notches: f64 },
    Insert { main: Main, obj: Id, pt: Id, origin: V, start: V },
    New { main: Main, obj: Id, start: V, end: Option<Id>, mid: Option<Id>, notches: f64 },
    Arrow { main: Main, start: V, obj: Option<Id>, notches: f64 },
    Rect { main: Main, square: bool, from_centre: bool, start: V, curv: f64, obj: Option<Id> },
    Free { main: Main, raw: Vec<V>, t0: i64, path: Vec<[f64; 3]> },
    Delete { main: Main, segments: bool, pts: HashSet<Id>, edges: HashSet<(Id, usize)>, last: V },
    Popup { main: Main, bar: Bar },
    Batch { main: Main, act: BatchAct, pts: HashSet<Id>, edges: HashSet<(Id, usize)> },
    Slider { main: Main, which: usize },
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
            | Gesture::Slider { main, .. } => *main,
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
        Main::Btn(Btn::R) => (L::Q, true),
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
                vk::N => L::N,
                vk::R => L::R,
                vk::E => L::E,
                vk::K1 => L::K1,
                vk::K2 => L::K2,
                vk::K3 => L::K3,
                vk::V => L::V,
                vk::Y => L::Y,
                vk::INSERT => L::Ins,
                vk::F1 => L::F1,
                vk::F2 => L::F2,
                vk::F3 => L::F3,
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
    pub toast: Option<(String, i64)>,
    pub hint: Option<Hint>,
    clipboard: Vec<Object>,
    last_square_curv: f64,
    /// What each object points at, found by the host after it was drawn.
    pub targets: HashMap<Id, Value>,
    /// Something changed on screen.
    pub dirty: bool,
}

impl Editor {
    pub fn new(doc: Doc, ops: Vec<Op>, cfg: Config) -> Editor {
        let rect = cfg.rect_curvature;
        let mut e = Editor {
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
            hint: None,
            clipboard: Vec::new(),
            last_square_curv: rect,
            targets: HashMap::new(),
            dirty: true,
        };
        e.load_targets();
        e
    }

    /// Opens another file in the same editor (F1, F2, F3, CapsLock & g):
    /// the selection, gesture and menus are dropped; the clipboard stays.
    pub fn replace_doc(&mut self, doc: Doc, ops: Vec<Op>) {
        self.cancel_all();
        self.doc = doc;
        self.history = History::from_ops(ops);
        self.sel.clear();
        self.sel_set.clear();
        self.active = None;
        self.targets.clear();
        self.load_targets();
        self.all_changed();
    }

    /// The targets recorded in the log ("targets" operations), latest per object.
    fn load_targets(&mut self) {
        for op in &self.history.ops {
            if op.action == "targets" {
                if let Some(d) = &op.data {
                    if let (Some(id), Some(t)) = (d.get("object").and_then(|x| x.as_u64()), d.get("targets")) {
                        self.targets.insert(id, t.clone());
                    }
                }
            }
        }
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
        let g = make_geo(o, self.scale);
        self.geo.insert(id, g);
    }

    /// The free-hand stroke being drawn (Q), as the pointer went.
    pub fn preview(&self) -> Option<(&[V], f64)> {
        match &self.gesture {
            Gesture::Free { raw, .. } => Some((raw.as_slice(), self.cfg.free_thickness * self.scale)),
            _ => None,
        }
    }

    pub fn popup(&self) -> Option<PopupView> {
        let Gesture::Popup { bar, .. } = &self.gesture else { return None };
        let marks = if bar.various {
            bar.pts
                .iter()
                .map(|(_, _, v0)| match bar.kind {
                    BarKind::Curvature => (v0 + bar.f - bar.f0).clamp(0.0, 1.0),
                    _ => ((v0 / self.scale - self.cfg.min_thickness) / (self.cfg.max_thickness - self.cfg.min_thickness) + bar.f - bar.f0).clamp(0.0, 1.0),
                })
                .collect()
        } else {
            Vec::new()
        };
        let (title, label) = match bar.kind {
            BarKind::Curvature => ("Curvature", if bar.various { "Various".into() } else { format!("{:.2}", bar.pts.first().map(|p| (p.2 + bar.f - bar.f0).clamp(0.0, 1.0)).unwrap_or(0.0)) }),
            BarKind::Thickness => (
                "Thickness",
                if bar.various {
                    "Various".into()
                } else {
                    let t = self.cfg.min_thickness + bar.f * (self.cfg.max_thickness - self.cfg.min_thickness);
                    format!("{t:.1}")
                },
            ),
            BarKind::Rotate => ("Rotate", format!("{:+.0}°", (bar.f - 0.5) * 360.0)),
            BarKind::Scale => ("Scale", format!("×{:.2}", 3f64.powf((bar.f - 0.5) * 2.0))),
        };
        Some(PopupView { x: bar.x, top: bar.top, h: bar.h, marks, pointer: bar.f, title: title.into(), label })
    }

    /// Batch mode: the circle and the points under it.
    pub fn batch_view(&self) -> Option<(V, f64, Vec<V>)> {
        let r = self.batch?;
        let under = self.doc.objects.iter().flat_map(|o| o.points.iter()).filter(|p| p.p().dist(self.cursor) <= r).map(|p| p.p()).collect();
        Some((self.cursor, r, under))
    }

    pub fn toast(&mut self, text: impl Into<String>, ms: i64) {
        self.toast = Some((text.into(), self.now + ms));
        self.dirty = true;
    }

    /// What the host found an object points at.
    pub fn set_targets(&mut self, id: Id, targets: Value) {
        if self.doc.get(id).is_none() {
            return;
        }
        self.targets.insert(id, targets.clone());
        let name = self.doc.get(id).map(|o| o.name.clone()).unwrap_or_default();
        let op = Op { seq: 0, t: self.now, action: "targets".into(), note: format!("what {name} points at"), changes: Vec::new(), order: None, path: Vec::new(), of: None, data: Some(json!({"object": id, "targets": targets})) };
        self.history.push(&mut self.doc, op);
        self.effects.push(Effect::Saved);
    }

    /// The places of an object whose targets are worth looking up: a closed
    /// shape's centre, an arrow's head (a little past its tip), a line's ends
    /// and middle, a point itself.
    pub fn probe_points(&self, id: Id) -> Vec<(String, V)> {
        let Some(o) = self.doc.get(id) else { return Vec::new() };
        let Some(g) = self.geo.get(&id).cloned().or_else(|| Some(make_geo(o, self.scale))) else { return Vec::new() };
        let n = o.points.len();
        if n == 1 {
            return vec![("point".into(), o.points[0].p())];
        }
        if o.is_closed_shape() {
            let b = g.bbox;
            return vec![("centre".into(), v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))];
        }
        let s = &g.samples;
        let mid = s[s.len() / 2].p;
        if o.arrow {
            let tip = o.points[n - 1].p();
            let k = s.len().saturating_sub(4);
            let dir = (tip - s[k.min(s.len() - 1)].p).norm();
            return vec![("head".into(), tip + dir * (4.0 * self.scale))];
        }
        vec![("start".into(), o.points[0].p()), ("middle".into(), mid), ("end".into(), o.points[n - 1].p())]
    }

    /// The host calls this after renaming the file on disk.
    pub fn file_renamed(&mut self, from: &str, to: &str) {
        self.doc.name = to.to_string();
        let op = Op { seq: 0, t: self.now, action: "file".into(), note: format!("renamed the file {from} to {to}"), changes: Vec::new(), order: None, path: Vec::new(), of: None, data: Some(json!({"renamed": {"from": from, "to": to}})) };
        self.history.push(&mut self.doc, op);
        self.effects.push(Effect::Saved);
        self.toast(format!("File: {to}"), 1800);
    }

    // ------------------------------------------------------------------ bookkeeping

    fn touched(&mut self, id: Id) {
        self.geo.remove(&id);
        self.rev += 1;
        self.revs.insert(id, self.rev);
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
        self.dirty = true;
        self.fix_selection();
    }

    fn base_changed(&mut self) {
        self.base_version += 1;
        self.dirty = true;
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

    fn select_only(&mut self, pts: &[Id], active: Option<Id>) {
        self.sel = pts.to_vec();
        self.sel_set = pts.iter().copied().collect();
        self.active = active.or_else(|| pts.last().copied());
        self.base_changed();
    }

    fn select_add(&mut self, pt: Id, make_active: bool) {
        if self.sel_set.insert(pt) {
            self.sel.push(pt);
        }
        if make_active {
            self.active = Some(pt);
        }
        self.base_changed();
    }

    fn deselect(&mut self, pt: Id) {
        if self.sel_set.remove(&pt) {
            self.sel.retain(|p| *p != pt);
            if self.active == Some(pt) {
                self.active = self.sel.last().copied();
            }
            self.base_changed();
        }
    }

    fn deselect_all(&mut self) {
        if !self.sel.is_empty() || self.active.is_some() {
            self.sel.clear();
            self.sel_set.clear();
            self.active = None;
            self.base_changed();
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

    fn new_point(&mut self, p: V, thick: f64, curv: f64) -> Point {
        Point { id: self.doc.ids.point(), x: p.x, y: p.y, thickness: thick, curvature: curv, created: self.now, modified: self.now }
    }

    fn sz(&self, x: f64) -> f64 {
        x * self.scale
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
        let Some(before) = self.snap.take() else { return false };
        let (changes, order) = ops::diff(&before, &self.doc.objects);
        if changes.is_empty() && order.is_none() {
            return false;
        }
        // Where the geometry changed, what the object points at may have too.
        let geometry = matches!(action, "drew" | "moved" | "extended" | "inserted" | "rotated" | "scaled" | "aligned" | "pasted" | "joined" | "closed" | "arrow" | "deleted-points" | "deleted-segments");
        let looked: Vec<Id> = if geometry { changes.iter().filter(|c| c.after.is_some()).map(|c| c.id).collect() } else { Vec::new() };
        let op = Op { seq: 0, t: self.now, action: action.into(), note, changes, order, path, of: None, data: None };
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
        self.set_dynamic(Vec::new());
        self.base_changed();
    }

    /// Esc, deactivation: the gesture under way is undone, menus close.
    pub fn cancel_all(&mut self) {
        if self.busy() {
            if matches!(self.gesture, Gesture::Popup { .. }) {
                self.effects.push(Effect::Clip(None));
            }
            self.restore();
            self.end_gesture();
        }
        self.ui = Ui::None;
        self.batch = None;
        self.hint = None;
        self.held.clear();
        self.vkc0_alone = false;
        self.dirty = true;
    }

    // ------------------------------------------------------------------ hit testing

    fn sel_radius(&self, o: &Object, i: usize) -> f64 {
        let r = self.sz(self.cfg.select_radius);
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
            let Some(g) = self.geo.get(&o.id) else { continue };
            let pad = ext.max(cz) + self.sz(self.cfg.select_radius);
            if p.x < g.bbox[0] - pad || p.x > g.bbox[2] + pad || p.y < g.bbox[1] - pad || p.y > g.bbox[3] + pad {
                continue;
            }
            for (i, pt) in o.points.iter().enumerate() {
                let d = pt.p().dist(p);
                if d <= self.sel_radius(o, i) && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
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
                if d <= ext && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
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
            if o.points.len() < 2 {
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
                best = Some((d, Hit::Curve { obj: o.id, edge: s[k].edge, at }));
            }
        }
        best.map(|(_, h)| h).unwrap_or(Hit::Outer)
    }

    /// A closed object with every point selected that the pointer is inside.
    fn inside_selected(&mut self, p: V) -> Option<Id> {
        self.prepare();
        for o in self.doc.objects.iter().rev() {
            if o.is_closed_shape() && o.points.iter().all(|q| self.sel_set.contains(&q.id)) {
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
            if *until <= self.now {
                self.toast = None;
                self.dirty = true;
            }
        }
        match ev {
            Input::Move { x, y } => self.on_move(v(x, y)),
            Input::Key { vk, down: true } => self.key_down(vk),
            Input::Key { vk, down: false } => self.key_up(vk),
            Input::Button { b, down: true } => self.main_down(Main::Btn(b)),
            Input::Button { b, down: false } => self.main_up(Main::Btn(b)),
            Input::Wheel { notches } => self.on_wheel(notches),
            Input::Char(c) => self.on_char(c),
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
        if k == vk::ESC {
            self.escape();
            return;
        }
        if self.wants_text() {
            self.text_key(k);
            return;
        }
        if k == vk::OEM3 {
            self.vkc0_alone = !self.busy() && matches!(self.ui, Ui::None | Ui::Align(_));
            return;
        }
        if k == vk::TAB && self.held.contains(&vk::SPACE) && !self.busy() && matches!(self.ui, Ui::None) && self.batch.is_none() {
            // Space+Tab: every point of the objects with a selected point.
            let objs = self.selected_objects();
            for id in objs {
                let pts: Vec<Id> = self.doc.get(id).map(|o| o.points.iter().map(|p| p.id).collect()).unwrap_or_default();
                for p in pts {
                    self.select_add(p, false);
                }
            }
            return;
        }
        if is_leading(k) {
            if is_ctrl(k) && self.busy() {
                let c = self.cursor;
                self.gesture_move(c);
            }
            return;
        }
        self.main_down(Main::Key(k));
    }

    fn key_up(&mut self, k: u16) {
        let was = self.held.remove(&k);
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
        if is_ctrl(k) && self.busy() {
            let c = self.cursor;
            self.gesture_move(c);
        }
        if !is_leading(k) {
            self.main_up(Main::Key(k));
        }
    }

    fn escape(&mut self) {
        if self.busy() {
            if matches!(self.gesture, Gesture::Popup { .. }) {
                self.effects.push(Effect::Clip(None));
            }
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
        self.batch = None;
        self.effects.push(Effect::Deactivate { hide: true });
    }

    fn on_move(&mut self, p: V) {
        if p == self.cursor {
            return;
        }
        self.cursor = p;
        if self.busy() {
            self.gesture_move(p);
            return;
        }
        if self.batch.is_some() || !matches!(self.ui, Ui::None) {
            self.dirty = true;
            self.hint = None;
            return;
        }
        let hint = match self.hit(p, true) {
            Hit::Extend { at, .. } => Some(Hint::Extremity(at)),
            Hit::Curve { at, .. } => Some(Hint::Curve(at)),
            _ => None,
        };
        if hint != self.hint {
            self.hint = hint;
            self.dirty = true;
        }
    }

    fn on_wheel(&mut self, notches: f64) {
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
        let curv_step = self.cfg.curvature_step;
        let thick_step = 1.0 / (self.cfg.max_thickness - self.cfg.min_thickness);
        let mut again = false;
        let mut bar_moved = false;
        match &mut self.gesture {
            Gesture::Extend { notches: n, .. } | Gesture::New { notches: n, .. } | Gesture::Arrow { notches: n, .. } => {
                *n += notches;
                again = true;
            }
            Gesture::Rect { curv, .. } => {
                *curv = (*curv + notches * curv_step).clamp(0.0, 1.0);
                again = true;
            }
            Gesture::Popup { bar, .. } => {
                let step = if bar.kind == BarKind::Thickness { thick_step } else { 1.0 / 30.0 };
                let f = (bar.f + notches * step).clamp(0.0, 1.0);
                let y = bar.top + (1.0 - f) * bar.h;
                bar.f = f;
                let x = self.cursor.x;
                self.effects.push(Effect::Warp(x.round() as i32, y.round() as i32));
                self.cursor = v(x, y);
                bar_moved = true;
            }
            Gesture::None => {
                if self.held.contains(&vk::TAB) && matches!(self.ui, Ui::None) {
                    if notches > 0.0 { self.grow_selection() } else { self.shrink_selection() }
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
    }

    fn on_char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        match &mut self.ui {
            Ui::Text(t) => {
                if t.all {
                    t.text.clear();
                    t.caret = 0;
                    t.all = false;
                }
                let at = t.text.char_indices().nth(t.caret).map(|(i, _)| i).unwrap_or(t.text.len());
                t.text.insert(at, c);
                t.caret += 1;
                self.dirty = true;
            }
            Ui::Color(p) => {
                if let Some((_, text, all)) = &mut p.editing {
                    if c.is_ascii_digit() || c == '.' {
                        if *all {
                            text.clear();
                            *all = false;
                        }
                        text.push(c);
                        self.dirty = true;
                    }
                }
            }
            _ => {}
        }
    }

    fn text_key(&mut self, k: u16) {
        if let Ui::Color(p) = &mut self.ui {
            if let Some((i, text, all)) = &mut p.editing {
                match k {
                    vk::BACK => {
                        if *all {
                            text.clear();
                            *all = false;
                        } else {
                            text.pop();
                        }
                        self.dirty = true;
                    }
                    vk::ENTER | vk::TAB => {
                        let (i, val) = (*i, text.parse::<f64>().ok());
                        p.editing = None;
                        if let Some(x) = val {
                            self.set_color_part(i, x, true);
                        }
                        self.dirty = true;
                    }
                    _ => {}
                }
            }
            return;
        }
        let Ui::Text(t) = &mut self.ui else { return };
        let len = t.text.chars().count();
        match k {
            vk::ENTER => {
                self.finish_text(true);
                return;
            }
            vk::BACK => {
                if t.all {
                    t.text.clear();
                    t.caret = 0;
                } else if t.caret > 0 {
                    let at = t.text.char_indices().nth(t.caret - 1).map(|(i, _)| i).unwrap();
                    t.text.remove(at);
                    t.caret -= 1;
                }
            }
            vk::DELETE => {
                if t.all {
                    t.text.clear();
                    t.caret = 0;
                } else if t.caret < len {
                    let at = t.text.char_indices().nth(t.caret).map(|(i, _)| i).unwrap();
                    t.text.remove(at);
                }
            }
            vk::LEFT => t.caret = if t.all { 0 } else { t.caret.saturating_sub(1) },
            vk::RIGHT => t.caret = if t.all { len } else { (t.caret + 1).min(len) },
            vk::HOME => t.caret = 0,
            vk::END => t.caret = len,
            _ => return,
        }
        t.all = false;
        self.dirty = true;
    }

    // ------------------------------------------------------------------ main keys

    fn main_down(&mut self, m: Main) {
        if self.busy() {
            return;
        }
        if matches!(m, Main::Btn(_)) {
            self.vkc0_alone = false;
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
            Ui::Color(_) => return self.color_down(m),
            Ui::Text(_) => {
                if m == Main::Btn(Btn::L) {
                    let inside = matches!(&self.ui, Ui::Text(t) if in_rect(t.rect, self.cursor));
                    if !inside {
                        self.finish_text(true);
                    }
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
        if c.ctrl {
            match (l, mouse) {
                (L::A, false) => self.select_all(),
                (L::A, true) => {
                    // Ctrl+LButton: the point in or out of the selection.
                    if let Hit::Point { pt, .. } = self.hit(p, false) {
                        if self.sel_set.contains(&pt) { self.deselect(pt) } else { self.select_add(pt, true) }
                    }
                }
                (L::C, false) => self.copy(),
                (L::V, false) => self.paste(),
                _ => {}
            }
            return;
        }
        if c.alt {
            match l {
                L::A => self.deselect_all(),
                L::Q => self.deselect_other_objects(),
                _ => {}
            }
            return;
        }
        if c.vkc0 {
            match l {
                L::K1 => self.copy_from_active("curvature"),
                L::K2 => self.copy_from_active("thickness"),
                L::K3 => self.copy_from_active("colour"),
                _ => {}
            }
            return;
        }
        if c.tab && !c.space {
            match l {
                L::K1 => self.layer(true),
                L::K2 => self.layer(false),
                L::R => self.begin_popup(m, BarKind::Rotate, true),
                L::E => self.begin_popup(m, BarKind::Scale, true),
                _ => {}
            }
            return;
        }
        if c.space {
            match l {
                L::A => self.begin_new(m, p),
                L::Z => self.toggle_arrow(),
                L::X => self.begin_delete(m, true),
                L::S => self.begin_rect(m, true, false),
                L::D => self.begin_rect(m, false, false),
                _ => {}
            }
            return;
        }
        if c.shift {
            if l == L::A {
                if let Hit::Point { pt, .. } = self.hit(p, false) {
                    self.select_path(pt);
                }
            }
            return;
        }
        match l {
            L::A => self.press_a(m),
            L::Q => self.begin_free(m),
            L::Z => {
                self.begin_edit();
                self.gesture = Gesture::Arrow { main: m, start: p, obj: None, notches: 0.0 };
            }
            L::D => self.begin_rect(m, false, true),
            L::S => self.begin_rect(m, true, true),
            L::X => self.begin_delete(m, false),
            L::K1 => self.begin_popup(m, BarKind::Curvature, false),
            L::K2 => self.begin_popup(m, BarKind::Thickness, false),
            L::K3 => self.open_color_panel(),
            L::R => self.begin_popup(m, BarKind::Rotate, false),
            L::E => self.begin_popup(m, BarKind::Scale, false),
            L::C => {
                self.batch = Some(self.sz(self.cfg.batch_radius));
                self.hint = None;
                self.toast("Batch: A select · Q deselect · X delete points · S delete segments · wheel size · C leave", 2500);
            }
            L::F => self.close_or_join(),
            L::N => self.open_rename(false),
            L::Ins => self.open_rename(true),
            L::F1 => self.effects.push(Effect::OpenFile(FileNav::Previous)),
            L::F2 => self.effects.push(Effect::OpenFile(FileNav::Next)),
            L::F3 => self.effects.push(Effect::OpenFile(FileNav::Latest)),
            _ => {}
        }
    }

    fn main_up(&mut self, m: Main) {
        if self.gesture.main() == Some(m) {
            self.finish_gesture();
        }
    }

    // ------------------------------------------------------------------ A / LButton

    fn press_a(&mut self, m: Main) {
        let p = self.cursor;
        let hit = self.hit(p, false);
        if let Hit::Point { pt, .. } = hit {
            let was = self.sel_set.contains(&pt);
            if !was {
                self.select_only(&[pt], Some(pt));
            }
            self.gesture = Gesture::Press { main: m, pt, was_selected: was, start: p };
            return;
        }
        if self.inside_selected(p).is_some() {
            self.begin_move(m, p);
            return;
        }
        match self.hit(p, true) {
            Hit::Extend { obj, at_start, at } => self.begin_extend(m, obj, at_start, at),
            Hit::Curve { obj, edge, at } => self.begin_insert(m, obj, edge, at),
            _ => self.begin_new(m, p),
        }
    }

    fn begin_move(&mut self, m: Main, start: V) {
        self.begin_edit();
        let pts: Vec<(Id, V)> = self.sel.iter().filter_map(|id| self.point(*id).map(|p| (*id, p.p()))).collect();
        let objs: Vec<Id> = {
            let mut o: Vec<Id> = pts.iter().filter_map(|(id, _)| self.owner(*id)).collect();
            o.dedup();
            let mut seen = HashSet::new();
            o.retain(|x| seen.insert(*x));
            o
        };
        self.set_dynamic(objs);
        self.gesture = Gesture::Move { main: m, start, pts, t0: self.now, path: vec![[start.x, start.y, 0.0]] };
    }

    fn begin_extend(&mut self, m: Main, obj: Id, at_start: bool, anchor: V) {
        self.begin_edit();
        let Some(o) = self.doc.get(obj) else { return };
        let thick = if at_start { o.points[0].thickness } else { o.points[o.points.len() - 1].thickness };
        let np = self.new_point(self.cursor, thick, 0.0);
        let id = np.id;
        if let Some(o) = self.doc.get_mut(obj) {
            if at_start { o.points.insert(0, np) } else { o.points.push(np) }
        }
        self.touched(obj);
        self.set_dynamic(vec![obj]);
        self.select_only(&[id], Some(id));
        self.gesture = Gesture::Extend { main: m, obj, at_start, anchor, new_pt: id, mid: None, notches: 0.0 };
        let c = self.cursor;
        self.gesture_move(c);
    }

    fn begin_insert(&mut self, m: Main, obj: Id, edge: usize, at: V) {
        self.begin_edit();
        let Some(o) = self.doc.get(obj) else { return };
        let n = o.points.len();
        let (a, b) = (&o.points[edge % n], &o.points[(edge + 1) % n]);
        let (thick, curv) = ((a.thickness + b.thickness) / 2.0, (a.curvature + b.curvature) / 2.0);
        let np = self.new_point(at, thick, curv);
        let id = np.id;
        if let Some(o) = self.doc.get_mut(obj) {
            o.points.insert(edge + 1, np);
        }
        self.touched(obj);
        self.set_dynamic(vec![obj]);
        self.select_only(&[id], Some(id));
        self.gesture = Gesture::Insert { main: m, obj, pt: id, origin: at, start: self.cursor };
    }

    fn begin_new(&mut self, m: Main, p: V) {
        self.begin_edit();
        let id = self.doc.ids.object();
        let mut o = Object::new(id, Kind::Point, self.now);
        let t = self.sz(self.cfg.thickness);
        let pt = self.new_point(p, t, 0.0);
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
        self.gesture = Gesture::Free { main: m, raw: vec![p], t0: self.now, path: vec![[p.x, p.y, 0.0]] };
        self.dirty = true;
    }

    fn begin_rect(&mut self, m: Main, square: bool, from_centre: bool) {
        self.begin_edit();
        let curv = if square { self.last_square_curv } else { self.cfg.rect_curvature };
        self.gesture = Gesture::Rect { main: m, square, from_centre, start: self.cursor, curv, obj: None };
    }

    fn begin_delete(&mut self, m: Main, segments: bool) {
        self.begin_edit();
        let p = self.cursor;
        let mut pts = HashSet::new();
        let mut edges = HashSet::new();
        if segments {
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
        self.gesture = Gesture::Delete { main: m, segments, pts, edges, last: p };
        self.apply_delete();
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
                best = Some((d, Hit::Curve { obj: o.id, edge: g.samples[k].edge, at: g.samples[j].p.lerp(g.samples[k].p, t) }));
            }
        }
        best.map(|(_, h)| h).unwrap_or(Hit::Outer)
    }

    // ------------------------------------------------------------------ gestures under way

    fn gesture_move(&mut self, p: V) {
        let now = self.now;
        let drag = self.sz(self.cfg.drag_start);
        let step = self.cfg.handle_step;
        // The gestures that keep growing lists are handled in place (no copies at the mouse's rate).
        match &mut self.gesture {
            Gesture::Free { raw, path, t0, .. } => {
                if raw.last().is_none_or(|l| l.dist(p) >= 0.5) {
                    raw.push(p);
                    path.push([p.x, p.y, (now - *t0) as f64]);
                }
                self.dirty = true;
                return;
            }
            Gesture::Move { start, pts, path, t0, .. } => {
                path.push([p.x, p.y, (now - *t0) as f64]);
                let start = *start;
                let pts = std::mem::take(pts);
                let q = self.locked(start, p);
                let d = q - start;
                for (id, p0) in &pts {
                    self.set_point(*id, *p0 + d);
                }
                if let Gesture::Move { pts: slot, .. } = &mut self.gesture {
                    *slot = pts;
                }
                self.dirty = true;
                return;
            }
            Gesture::Delete { segments, last, .. } => {
                let (segments, last) = (*segments, *last);
                let found = if segments { self.edges_along(last, p) } else { self.points_along(last, p) };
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
                bar.x = p.x;
                bar.f = (1.0 - (p.y - bar.top) / bar.h).clamp(0.0, 1.0);
                self.apply_bar();
                self.dirty = true;
                return;
            }
            Gesture::Batch { act, .. } => {
                let act = *act;
                self.batch_apply(act);
                return;
            }
            Gesture::Slider { which, .. } => {
                let w = *which;
                self.slider_to(w, p);
                self.dirty = true;
                return;
            }
            _ => {}
        }
        match self.gesture.clone() {
            Gesture::Press { main, start, .. } => {
                if p.dist(start) > drag {
                    self.begin_move(main, start);
                    self.gesture_move(p);
                }
            }
            Gesture::Extend { obj, at_start, anchor, new_pt, mid, notches, main } => {
                let q = self.locked(anchor, p);
                self.set_point(new_pt, q);
                let mut mid = mid;
                if notches.abs() > 1e-9 && mid.is_none() {
                    let thick = self.point(new_pt).map(|x| x.thickness).unwrap_or(2.0);
                    let np = self.new_point(handle_mid(anchor, q, notches, step), thick, 1.0);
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
            Gesture::Insert { pt, origin, start, .. } => {
                let q = self.locked(origin, origin + (p - start));
                self.set_point(pt, q);
            }
            Gesture::New { main, obj, start, end, mid, notches } => {
                let mut end = end;
                let mut mid = mid;
                if end.is_none() && p.dist(start) > drag {
                    let t = self.sz(self.cfg.thickness);
                    let np = self.new_point(p, t, 0.0);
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
                        let t = self.sz(self.cfg.thickness);
                        let np = self.new_point(handle_mid(start, q, notches, step), t, 1.0);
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
            Gesture::Arrow { main, start, obj, notches } => {
                let mut obj = obj;
                if obj.is_none() && p.dist(start) > drag {
                    let id = self.doc.ids.object();
                    let mut o = Object::new(id, Kind::Arrow, now);
                    let base = self.sz(self.cfg.arrow_thickness);
                    let tail = (0.05 * base).max(self.sz(self.cfg.min_thickness));
                    let t = self.new_point(start, tail, 0.0);
                    let m = self.new_point(start, 0.8 * base, 1.0);
                    let h = self.new_point(p, base, 0.0);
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
                self.gesture = Gesture::Arrow { main, start, obj, notches };
            }
            Gesture::Rect { main, square, from_centre, start, curv, obj } => {
                let mut obj = obj;
                if obj.is_none() && p.dist(start) > drag {
                    let id = self.doc.ids.object();
                    let mut o = Object::new(id, if square { Kind::Square } else { Kind::Rectangle }, now);
                    o.closed = true;
                    let t = self.sz(self.cfg.thickness);
                    for _ in 0..4 {
                        let pt = self.new_point(start, t, curv);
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
                    let corners = [v(l, t), v(r, t), v(r, b), v(l, b)];
                    if let Some(o) = self.doc.get_mut(id) {
                        for (pt, c) in o.points.iter_mut().zip(corners) {
                            pt.set(c);
                            pt.curvature = curv;
                            pt.modified = now;
                        }
                    }
                    // The corner under the pointer is the active one.
                    let near = corners.iter().enumerate().min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p))).map(|(i, _)| i).unwrap_or(2);
                    let pid = self.doc.get(id).map(|o| o.points[near].id);
                    if self.active != pid {
                        self.active = pid;
                        self.base_changed();
                    }
                    self.touched(id);
                }
                self.gesture = Gesture::Rect { main, square, from_centre, start, curv, obj };
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn finish_gesture(&mut self) {
        let g = std::mem::replace(&mut self.gesture, Gesture::None);
        match g {
            Gesture::Press { pt, was_selected, .. } => {
                if was_selected {
                    self.active = Some(pt);
                    self.base_changed();
                }
            }
            Gesture::Move { pts, path, .. } => {
                let objs = self.dynamic.clone();
                let note = format!("moved {} point{} of {}", pts.len(), if pts.len() == 1 { "" } else { "s" }, self.names(&objs));
                self.commit("moved", note, path);
            }
            Gesture::Extend { obj, new_pt, .. } => {
                let note = format!("extended {}", self.names(&[obj]));
                self.commit("extended", note, Vec::new());
                self.select_only(&[new_pt], Some(new_pt));
            }
            Gesture::Insert { obj, pt, .. } => {
                let note = format!("inserted a point into {}", self.names(&[obj]));
                self.commit("inserted", note, Vec::new());
                self.select_only(&[pt], Some(pt));
            }
            Gesture::New { obj, .. } => {
                let note = format!("drew {}", self.names(&[obj]));
                self.commit("drew", note, Vec::new());
            }
            Gesture::Arrow { obj, .. } => match obj {
                Some(id) => {
                    let note = format!("drew {}", self.names(&[id]));
                    self.commit("drew", note, Vec::new());
                }
                None => {
                    self.snap = None;
                }
            },
            Gesture::Rect { square, curv, obj, .. } => match obj {
                Some(id) => {
                    let kind = match (square, curv >= 0.999) {
                        (true, true) => Kind::Circle,
                        (true, false) => Kind::Square,
                        (false, true) => Kind::Ellipse,
                        (false, false) => Kind::Rectangle,
                    };
                    if let Some(o) = self.doc.get_mut(id) {
                        o.kind = kind;
                        o.name = model::auto_name(kind, id);
                    }
                    if square {
                        self.last_square_curv = curv;
                    }
                    let note = format!("drew {}", self.names(&[id]));
                    self.commit("drew", note, Vec::new());
                }
                None => {
                    self.snap = None;
                }
            },
            Gesture::Free { raw, path, .. } => {
                let len: f64 = raw.windows(2).map(|w| w[0].dist(w[1])).sum();
                if len < self.sz(3.0) {
                    self.snap = None;
                } else {
                    let mut pts = geom::fit_freehand(&raw, self.sz(self.cfg.fit_tolerance), self.cfg.corner_degrees, self.sz(self.cfg.free_thickness));
                    if let Some(f) = pts.first_mut() {
                        f.thick = self.sz(self.cfg.free_end_thickness);
                    }
                    if let Some(l) = pts.last_mut() {
                        l.thick = self.sz(self.cfg.free_end_thickness);
                    }
                    let id = self.doc.ids.object();
                    let mut o = Object::new(id, Kind::Free, self.now);
                    for g in pts {
                        let pt = self.new_point(g.p, g.thick, g.curv);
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
            Gesture::Delete { segments, pts, edges, .. } => {
                let n = if segments { edges.len() } else { pts.len() };
                let note = if segments { format!("deleted {n} segment{}", if n == 1 { "" } else { "s" }) } else { format!("deleted {n} point{}", if n == 1 { "" } else { "s" }) };
                self.commit(if segments { "deleted-segments" } else { "deleted-points" }, note, Vec::new());
                self.fix_selection();
            }
            Gesture::Popup { bar, .. } => {
                self.effects.push(Effect::Clip(None));
                let (action, what) = match bar.kind {
                    BarKind::Curvature => ("curvature", "set the curvature of"),
                    BarKind::Thickness => ("thickness", "set the thickness of"),
                    BarKind::Rotate => ("rotated", "rotated"),
                    BarKind::Scale => ("scaled", "scaled"),
                };
                let objs = self.dynamic.clone();
                let note = format!("{what} {} point{} of {}", bar.pts.len(), if bar.pts.len() == 1 { "" } else { "s" }, self.names(&objs));
                self.commit(action, note, Vec::new());
            }
            Gesture::Batch { act, pts, edges, .. } => match act {
                BatchAct::DeletePoints => {
                    let note = format!("deleted {} points (batch)", pts.len());
                    self.commit("deleted-points", note, Vec::new());
                    self.fix_selection();
                }
                BatchAct::DeleteSegments => {
                    let note = format!("deleted {} segments (batch)", edges.len());
                    self.commit("deleted-segments", note, Vec::new());
                    self.fix_selection();
                }
                _ => {
                    self.snap = None;
                }
            },
            Gesture::Slider { .. } => {
                let objs = self.selected_objects();
                let note = format!("coloured {}", self.names(&objs));
                self.commit("colour", note, Vec::new());
            }
            Gesture::None => {}
        }
        self.end_gesture();
    }

    // ------------------------------------------------------------------ deleting

    fn points_along(&mut self, a: V, b: V) -> Found {
        let snap = self.snap.clone().unwrap_or_default();
        let mut out = Vec::new();
        for o in &snap {
            for (i, p) in o.points.iter().enumerate() {
                if geom::dist_to_seg(p.p(), a, b).0 <= self.sel_radius(o, i) {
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
            let g = make_geo(o, self.scale);
            let (lo, hi) = (v(a.x.min(b.x), a.y.min(b.y)), v(a.x.max(b.x), a.y.max(b.y)));
            if hi.x < g.bbox[0] - cz || lo.x > g.bbox[2] + cz || hi.y < g.bbox[1] - cz || lo.y > g.bbox[3] + cz {
                continue;
            }
            let s = &g.samples;
            let n = s.len();
            let count = if o.is_closed_shape() { n } else { n - 1 };
            for j in 0..count {
                let k = (j + 1) % n;
                if geom::seg_seg_dist(s[j].p, s[k].p, a, b) <= cz {
                    out.push((o.id, s[k].edge));
                }
            }
        }
        Found::Edges(out)
    }

    /// The doc as the snapshot minus what the gesture deletes.
    fn apply_delete(&mut self) {
        let (segments, pts, edges, keep_mid) = match &self.gesture {
            Gesture::Delete { segments, pts, edges, .. } => (*segments, pts.clone(), edges.clone(), false),
            Gesture::Batch { act: BatchAct::DeletePoints, pts, .. } => (false, pts.clone(), HashSet::new(), false),
            Gesture::Batch { act: BatchAct::DeleteSegments, edges, .. } => (true, HashSet::new(), edges.clone(), true),
            _ => return,
        };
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
            dynamic.push(o.id);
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
                let under: Vec<Id> = self.doc.objects.iter().flat_map(|o| o.points.iter()).filter(|p| p.p().dist(c) <= r).map(|p| p.id).collect();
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
            BatchAct::DeletePoints => {
                let snap = self.snap.clone().unwrap_or_default();
                let under: Vec<Id> = snap.iter().flat_map(|o| o.points.iter()).filter(|p| p.p().dist(c) <= r).map(|p| p.id).collect();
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
                    let g = make_geo(o, self.scale);
                    if c.x < g.bbox[0] - r || c.x > g.bbox[2] + r || c.y < g.bbox[1] - r || c.y > g.bbox[3] + r {
                        continue;
                    }
                    let s = &g.samples;
                    let n = s.len();
                    let count = if o.is_closed_shape() { n } else { n - 1 };
                    for j in 0..count {
                        let k = (j + 1) % n;
                        if geom::dist_to_seg(c, s[j].p, s[k].p).0 <= r {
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
        if self.sel.is_empty() {
            self.toast("Select points first", 1200);
            return;
        }
        if around_active && self.active.is_none() {
            self.toast("No active point", 1200);
            return;
        }
        self.begin_edit();
        let pts: Vec<(Id, V, f64)> = self
            .sel
            .iter()
            .filter_map(|id| self.point(*id).map(|p| (*id, p.p(), if kind == BarKind::Thickness { p.thickness } else { p.curvature })))
            .collect();
        if pts.is_empty() {
            self.snap = None;
            return;
        }
        let tn = |t: f64| ((t / self.scale - self.cfg.min_thickness) / (self.cfg.max_thickness - self.cfg.min_thickness)).clamp(0.0, 1.0);
        let (f0, various) = match kind {
            BarKind::Curvature => {
                let mean = pts.iter().map(|p| p.2).sum::<f64>() / pts.len() as f64;
                (mean, pts.iter().any(|p| (p.2 - pts[0].2).abs() > 1e-6))
            }
            BarKind::Thickness => {
                let mean = pts.iter().map(|p| tn(p.2)).sum::<f64>() / pts.len() as f64;
                (mean, pts.iter().any(|p| (p.2 - pts[0].2).abs() > 1e-6))
            }
            _ => (0.5, false),
        };
        let pivot = if around_active {
            self.active.and_then(|a| self.point(a)).map(|p| p.p()).unwrap_or(self.cursor)
        } else {
            pts.iter().fold(v(0.0, 0.0), |a, p| a + p.1) * (1.0 / pts.len() as f64)
        };
        let h = self.sz(self.cfg.bar_height);
        let c = self.cursor;
        let mut top = c.y - (1.0 - f0) * h;
        let (st, sb) = (self.screen[1], self.screen[3]);
        if top < st {
            top = st;
        }
        if top + h > sb {
            top = (sb - h).max(st);
        }
        let y = top + (1.0 - f0) * h;
        if (y - c.y).abs() > 0.5 {
            // Too close to the screen's edge: the pointer moves just far enough.
            self.effects.push(Effect::Warp(c.x.round() as i32, y.round() as i32));
            self.cursor = v(c.x, y);
        }
        self.effects.push(Effect::Clip(Some([self.desktop[0] as i32, top.round() as i32, self.desktop[2] as i32, (top + h).round() as i32 + 1])));
        let objs = {
            let mut seen = HashSet::new();
            pts.iter().filter_map(|p| self.owner(p.0)).filter(|o| seen.insert(*o)).collect::<Vec<_>>()
        };
        self.set_dynamic(objs);
        self.gesture = Gesture::Popup { main: m, bar: Bar { kind, x: c.x, top, h, f0, f: f0, pts, pivot, various } };
        self.dirty = true;
    }

    fn apply_bar(&mut self) {
        let Gesture::Popup { bar, .. } = &self.gesture else { return };
        let bar = bar.clone();
        let (tmin, tmax) = (self.sz(self.cfg.min_thickness), self.sz(self.cfg.max_thickness));
        let span = self.sz(self.cfg.max_thickness - self.cfg.min_thickness);
        let df = bar.f - bar.f0;
        let now = self.now;
        for (id, p0, v0) in &bar.pts {
            let Some(pt) = self.point_mut(*id) else { continue };
            match bar.kind {
                BarKind::Curvature => pt.curvature = (v0 + df).clamp(0.0, 1.0),
                BarKind::Thickness => {
                    pt.thickness = if bar.various { (v0 + df * span).clamp(tmin, tmax) } else { tmin + bar.f * (tmax - tmin) };
                }
                BarKind::Rotate => {
                    let a = -(bar.f - 0.5) * std::f64::consts::TAU;
                    pt.set(bar.pivot + (*p0 - bar.pivot).rotate(a));
                }
                BarKind::Scale => {
                    let k = 3f64.powf((bar.f - 0.5) * 2.0);
                    pt.set(bar.pivot + (*p0 - bar.pivot) * k);
                }
            }
            pt.modified = now;
        }
        for id in self.dynamic.clone() {
            if let Some(o) = self.doc.get_mut(id) {
                o.modified = now;
            }
            self.touched(id);
        }
    }

    // ------------------------------------------------------------------ selection

    fn select_all(&mut self) {
        let all: Vec<Id> = self.doc.objects.iter().flat_map(|o| o.points.iter().map(|p| p.id)).collect();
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
        self.base_changed();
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
                let changed: Vec<Id> = self.doc.objects.iter().map(|o| o.id).collect();
                for id in changed {
                    self.touched(id);
                }
                self.base_changed();
                if self.commit(&action, note.clone(), Vec::new()) {
                    self.toast(note, 1200);
                }
                self.fix_selection();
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
                self.all_changed();
                self.effects.push(Effect::Saved);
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
            for id in e.sel.clone() {
                if let Some(p) = e.point_mut(id) {
                    if what == "curvature" { p.curvature = src.curvature } else { p.thickness = src.thickness }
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
            let ids: Vec<Id> = selected.iter().copied().collect();
            Some(("layer".into(), format!("moved {} {} in the layer stack", e.names(&ids), if up { "up" } else { "down" })))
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
                o.points.insert(1, Point { id: id_mid, x: m.x, y: m.y, thickness: 2.0, curvature: 1.0, created: now, modified: now });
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

    /// F: two open objects with an extremity selected each are joined; else
    /// the active point's object is closed.
    fn close_or_join(&mut self) {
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
        self.edit(|e| {
            let now = e.now;
            let o = e.doc.get_mut(oid)?;
            if o.closed || o.points.len() < 3 {
                return None;
            }
            o.closed = true;
            o.arrow = false;
            o.modified = now;
            Some(("closed".into(), format!("closed {}", o.name)))
        });
    }

    // ------------------------------------------------------------------ copy and paste

    /// Ctrl+C: the selected points only; runs of them become objects of their own on paste.
    fn copy(&mut self) {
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
                            vec![o.points[i].clone()]
                        } else {
                            geom::closed_run_to_open(&g, i, j).into_iter().map(|(gp, _)| Point { id: 0, x: gp.p.x, y: gp.p.y, thickness: gp.thick, curvature: gp.curv, created: 0, modified: 0 }).collect()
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
                        part.points = o.points[i..=j].to_vec();
                        out.push(part);
                        i = j + 1;
                    } else {
                        i += 1;
                    }
                }
            }
        }
        let count: usize = out.iter().map(|o| o.points.len()).sum();
        self.clipboard = out;
        self.toast(format!("Copied {count} point{}", if count == 1 { "" } else { "s" }), 1000);
    }

    /// Ctrl+V: the copied points, centred on the pointer, selected.
    fn paste(&mut self) {
        if self.clipboard.is_empty() {
            self.toast("Nothing copied", 900);
            return;
        }
        let pts: Vec<V> = self.clipboard.iter().flat_map(|o| o.points.iter().map(|p| p.p())).collect();
        let (lo, hi) = pts.iter().fold((v(f64::MAX, f64::MAX), v(f64::MIN, f64::MIN)), |(lo, hi), p| (v(lo.x.min(p.x), lo.y.min(p.y)), v(hi.x.max(p.x), hi.y.max(p.y))));
        let d = self.cursor - (lo + hi) * 0.5;
        let clip = self.clipboard.clone();
        let mut new_pts = Vec::new();
        self.edit(|e| {
            let now = e.now;
            let mut names = Vec::new();
            for c in &clip {
                let id = e.doc.ids.object();
                let mut o = c.clone();
                o.id = id;
                o.name = if c.renamed { format!("{} copy", c.name) } else { model::auto_name(c.kind, id) };
                o.created = now;
                o.modified = now;
                for p in &mut o.points {
                    p.id = e.doc.ids.point();
                    p.x += d.x;
                    p.y += d.y;
                    p.created = now;
                    p.modified = now;
                    new_pts.push(p.id);
                }
                names.push(o.name.clone());
                e.doc.objects.push(o);
            }
            Some(("pasted".into(), format!("pasted {}", names.join(", "))))
        });
        self.select_only(&new_pts, None);
    }

    // ------------------------------------------------------------------ the align menu (vkC0)

    fn open_align_menu(&mut self) {
        let s = self.scale;
        let labels = [
            ('q', "Align selected points with active on X axis"),
            ('w', "Align selected points with active on Y axis"),
            ('e', "Average selected points on X axis"),
            ('r', "Average selected points on Y axis"),
            ('a', "Align selected objects with left of active"),
            ('s', "Align selected objects with right of active"),
            ('d', "Align selected objects with top of active"),
            ('f', "Align selected objects with bottom of active"),
        ];
        let (w, ih, head) = (400.0 * s, 28.0 * s, 34.0 * s);
        let h = head + ih * labels.len() as f64 + 8.0 * s;
        let x = (self.cursor.x + 4.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 4.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let has_active = self.active.is_some();
        let n_sel = self.sel.len();
        let others = self.selected_objects().len() > 1;
        let items = labels
            .iter()
            .enumerate()
            .map(|(i, (k, l))| MenuItem {
                key: *k,
                label: l.to_string(),
                enabled: match i {
                    0 | 1 => has_active && n_sel > 1,
                    2 | 3 => n_sel > 1,
                    _ => has_active && others,
                },
                rect: [x + 4.0 * s, y + head + ih * i as f64, w - 8.0 * s, ih],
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
        let label = ["aligned points on X", "aligned points on Y", "averaged points on X", "averaged points on Y", "aligned objects left", "aligned objects right", "aligned objects top", "aligned objects bottom"][i];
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
        let hsva = self.doc.get(src).map(|o| o.color).unwrap_or(DEFAULT_COLOR);
        let s = self.scale;
        let (w, pad, row) = (380.0 * s, 12.0 * s, 32.0 * s);
        let h = pad + row + 4.0 * row + 8.0 * s + 30.0 * s + pad;
        let x = (self.cursor.x + 8.0 * s).min(self.screen[2] - w).max(self.screen[0]);
        let y = (self.cursor.y + 8.0 * s).min(self.screen[3] - h).max(self.screen[1]);
        let label_w = 22.0 * s;
        let field_w = 64.0 * s;
        let track_x = x + pad + label_w;
        let track_w = w - 2.0 * pad - label_w - field_w - 10.0 * s;
        let mut tracks = [[0.0; 4]; 4];
        let mut fields = [[0.0; 4]; 4];
        for i in 0..4 {
            let ry = y + pad + row * (i as f64 + 1.0);
            tracks[i] = [track_x, ry + row / 2.0 - 5.0 * s, track_w, 10.0 * s];
            fields[i] = [x + w - pad - field_w, ry + 4.0 * s, field_w, row - 8.0 * s];
        }
        let lock = [x + w - pad - 24.0 * s, y + pad + 2.0 * s, 24.0 * s, 24.0 * s];
        let default = [track_x, y + pad + 5.0 * row + 8.0 * s, track_w, 30.0 * s];
        self.ui = Ui::Color(ColorPanel { rect: [x, y, w, h], tracks, fields, lock, default, hsva, locked: true, editing: None, scale: s });
        self.dirty = true;
    }

    fn color_down(&mut self, m: Main) {
        let Ui::Color(p) = &self.ui else { return };
        let p = p.clone();
        match m {
            Main::Key(vk::K3) => {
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
                    if let Ui::Color(p) = &mut self.ui {
                        p.locked = !p.locked;
                    }
                    self.dirty = true;
                    return;
                }
                if in_rect(p.default, c) {
                    self.begin_edit();
                    self.apply_color(DEFAULT_COLOR);
                    let objs = self.selected_objects();
                    let note = format!("set {} to the default colour", self.names(&objs));
                    self.commit("colour", note, Vec::new());
                    return;
                }
                for i in 0..4 {
                    let enabled = i == 0 || !p.locked;
                    let t = p.tracks[i];
                    let grab = [t[0] - 6.0 * p.scale, t[1] - 8.0 * p.scale, t[2] + 12.0 * p.scale, t[3] + 16.0 * p.scale];
                    if enabled && in_rect(grab, c) {
                        self.begin_edit();
                        self.gesture = Gesture::Slider { main: m, which: i };
                        self.slider_to(i, c);
                        return;
                    }
                    if enabled && in_rect(p.fields[i], c) {
                        if let Ui::Color(p) = &mut self.ui {
                            p.editing = Some((i, format!("{:.0}", p.hsva[i]), true));
                        }
                        self.dirty = true;
                        return;
                    }
                }
            }
            _ => {}
        }
    }

    fn slider_to(&mut self, i: usize, c: V) {
        let Ui::Color(p) = &self.ui else { return };
        let t = p.tracks[i];
        let f = ((c.x - t[0]) / t[2]).clamp(0.0, 1.0);
        self.set_color_part(i, f * HSVA_MAX[i], false);
    }

    /// Sets one of H, S, V, A (locked: S and V at 80, A at 100 whenever the hue changes).
    fn set_color_part(&mut self, i: usize, x: f64, commit: bool) {
        let Ui::Color(p) = &self.ui else { return };
        let mut c = p.hsva;
        c[i] = x.clamp(0.0, HSVA_MAX[i]);
        if p.locked && i == 0 {
            c[1] = 80.0;
            c[2] = 80.0;
            c[3] = 100.0;
        }
        if commit {
            self.begin_edit();
        }
        self.apply_color(c);
        if commit {
            let objs = self.selected_objects();
            let note = format!("coloured {}", self.names(&objs));
            self.commit("colour", note, Vec::new());
        }
    }

    fn apply_color(&mut self, c: [f64; 4]) {
        if let Ui::Color(p) = &mut self.ui {
            p.hsva = c;
        }
        let now = self.now;
        for id in self.selected_objects() {
            if let Some(o) = self.doc.get_mut(id) {
                o.color = c;
                o.modified = now;
            }
            self.touched(id);
        }
        self.base_changed();
    }

    // ------------------------------------------------------------------ renaming (n, Insert)

    fn open_rename(&mut self, file: bool) {
        let (title, text, target) = if file {
            ("Rename the file".to_string(), self.doc.name.clone(), RenameTarget::File)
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
        let caret = text.chars().count();
        self.ui = Ui::Text(TextField { rect: [x, y, w, h], title, text, caret, all: true, target });
        self.dirty = true;
    }

    fn finish_text(&mut self, keep: bool) {
        let Ui::Text(t) = std::mem::replace(&mut self.ui, Ui::None) else { return };
        self.dirty = true;
        if !keep {
            return;
        }
        let text = t.text.trim().to_string();
        match t.target {
            RenameTarget::File => {
                if !text.is_empty() && text != self.doc.name {
                    self.effects.push(Effect::RenameFile(text));
                }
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

enum Found {
    Points(Vec<Id>),
    Edges(Vec<(Id, usize)>),
}

pub fn make_geo(o: &Object, scale: f64) -> Geo {
    let g: Vec<GPt> = o.gpts();
    let samples = geom::samples(&g, o.closed, 0.2);
    let mut shaft = samples.clone();
    let head = if o.arrow && !o.is_closed_shape() && samples.len() > 2 { geom::arrow_head(&mut shaft, o.points.last().map(|p| p.thickness).unwrap_or(2.0), scale) } else { None };
    let mut bbox = if samples.is_empty() { [0.0; 4] } else { geom::bounds(&samples) };
    if let Some(h) = head {
        for p in [h.tip, h.left, h.right] {
            bbox[0] = bbox[0].min(p.x);
            bbox[1] = bbox[1].min(p.y);
            bbox[2] = bbox[2].max(p.x);
            bbox[3] = bbox[3].max(p.y);
        }
    }
    Geo { samples, shaft, head, bbox }
}
