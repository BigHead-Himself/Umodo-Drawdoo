//! The board: Drawdoo's editor on a surface that can be moved and zoomed. What is drawn is measured in its own units; the
//! editor's zones, marks and menus keep their size on the screen, whatever the zoom is.

use draw_core::place::Place;
use drawdoo_edit::editor::{Btn, Config, Dialog, Editor, Effect, Input, Ui as Open, vk};
use drawdoo_edit::geom::{V, v};
use drawdoo_edit::lend::Loan;
use drawdoo_edit::model::{Id, Object, On, Space};
use drawdoo_edit::readout::ColorFormat;
use drawdoo_edit::store::{Store, why_other};
pub use drawdoo_edit::tools::{Click, Ends, Tools};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use umodo_sdk::emath::{Pos2, Vec2, pos2, vec2};
use umodo_sdk::parts::board::Words;
use umodo_sdk::{Area, Cx, Held, How, Input as Done, Reading, Say, TipsBar};

pub struct Board {
    pub ed: Editor,
    pub store: Store,
    pub tools: Tools,
    pub middle: V,
    pub zoom: f64,
    goal: Option<(V, f64)>,
    /// How much room there is. Everything is measured from its upper left corner.
    pub room: Vec2,
    /// Everything is to be seen as soon as the room is known.
    fit: bool,
    first: i64,
    born: Instant,
    save_at: Option<Instant>,
    held: Held,
    /// Keys that a panel holds down as long as the button is.
    with_button: Vec<u16>,
    pub down: Option<Btn>,
    pan: Option<(Pos2, bool)>,
    /// The objects as the core is told of them, and how they were then.
    pub said_as: HashMap<Id, (Object, Words)>,
    /// What the clipboard had when objects were copied.
    copied: Option<String>,
    pub said: String,
    /// The next click takes a color from the board: for the inside, or for the line.
    pub pick: Option<bool>,
    /// The pointer is on the board, and where it is there.
    pub over: bool,
    mouse: Pos2,
    /// What is typed into the text field that is open, which comes with a number of its own.
    pub writing: Option<String>,
    /// A control of this panel is held.
    pub holds: Option<String>,
    /// When the view was on its way last.
    pub moved: Option<Instant>,
    /// It lies on a canvas, which has all of it around and moves by itself. On a canvas, a drawdoo is a layer.
    pub layer: bool,
    /// It is what is drawn on the canvas itself, in its units, and not on a screen that lies there.
    pub own: bool,
    /// That is only looked at now.
    pub still: bool,
    /// When somebody looked last whether others have changed its file.
    pub looked: Option<Instant>,
}

const FAR: [f64; 4] = [-1e7, -1e7, 1e7, 1e7];
pub const ZOOMS: (f64, f64) = (0.05, 32.0);

/// The keys that the editor knows, by their names. Letters and numbers are called what they are.
const KEYS: [(&str, u16); 18] = [
    ("Escape", vk::ESC),
    ("Tab", vk::TAB),
    ("Backspace", vk::BACK),
    ("Enter", vk::ENTER),
    ("Space", vk::SPACE),
    ("Insert", vk::INSERT),
    ("Delete", vk::DELETE),
    ("Home", vk::HOME),
    ("End", vk::END),
    ("Left", vk::LEFT),
    ("Right", vk::RIGHT),
    ("Up", vk::UP),
    ("Down", vk::DOWN),
    ("Backtick", vk::OEM3),
    ("F1", vk::F1),
    ("F2", vk::F2),
    ("F3", vk::F3),
    ("F5", vk::F5),
];

fn code(key: &str) -> Option<u16> {
    let n = key.as_bytes();
    KEYS.iter().find(|k| k.0 == key).map(|k| k.1).or((n.len() == 1 && n[0].is_ascii_alphanumeric()).then(|| n[0].to_ascii_uppercase() as u16))
}

/// Whether the editor knows this key, with what is held.
fn known(k: u16, m: Held) -> bool {
    let c = char::from_u32(k as u32).unwrap_or(' ');
    if m.ctrl {
        return "ACVFSDZY".contains(c);
    }
    if m.alt {
        return "AQXT1234ER".contains(c);
    }
    if m.shift {
        return "AX".contains(c) || k < 0x30;
    }
    k < 0x30 || k >= 0x70 || "AQXZDSCFGMNRETVYH1234".contains(c)
}

/// All keys that it knows, as a board says them. 4 alone comes first: it has a panel here, as long as nothing else is going on.
static ALL: LazyLock<String> = LazyLock::new(|| {
    let names = KEYS.iter().map(|k| k.0.to_string()).chain(('A'..='Z').chain('0'..='9').map(String::from));
    let mut all = vec!["4".to_string()];
    for name in names {
        for n in 0..8 {
            let m = Held { ctrl: n & 1 != 0, shift: n & 2 != 0, alt: n & 4 != 0 };
            if code(&name).is_some_and(|k| known(k, m)) && (n > 0 || name != "4") {
                all.push(format!("{}{}{}{name}", if m.ctrl { "Ctrl+" } else { "" }, if m.alt { "Alt+" } else { "" }, if m.shift { "Shift+" } else { "" }));
            }
        }
    }
    all.join(" ")
});

fn space() -> Space {
    Space { on: On::Canvas, ..Default::default() }
}

/// What the tips bar says: what the keys do at this moment, and what is measured.
pub fn bar(ed: &mut Editor) -> TipsBar {
    let mut read = vec![];
    if let Some(l) = ed.length_now() {
        let about = "Of the curve, from the active point to the farthest one of its object that is selected";
        read.push(Reading { name: "Length".into(), value: format!("{l:.0}"), room: "00000".into(), color: None, about: about.into() });
    }
    if let Some(c) = ed.pixel {
        let about = format!("The color under the pointer. `+C copies it as {}", ed.readout.copy.label());
        let all = ed.readout.shown().into_iter().enumerate();
        read.extend(all.map(|(n, f)| Reading { name: f.label().into(), value: f.text(c), room: f.widest().into(), color: (n == 0).then_some(c), about: about.clone() }));
    }
    TipsBar { does: ed.tips_now().iter().map(|t| (t.read(), t.text.into())).collect(), read }
}

impl Board {
    pub fn open(folder: &Path, state: &Value, now: i64) -> Result<Board, String> {
        let mut store = Store::new(folder.to_path_buf())?;
        let path = state["path"].as_str().map(PathBuf::from);
        let (layer, own) = (state["layer"] == true, state["on"] == "canvas");
        let mut name = None;
        let got = match (&path, state["space"].as_str()) {
            // A canvas goes on without the file, which comes with the first thing that is drawn.
            (Some(p), _) if layer && !p.exists() => {
                store.idek = p.parent().unwrap_or(folder).into();
                name = p.file_stem().map(|n| n.to_string_lossy().into_owned());
                None
            }
            (Some(p), _) => Some(store.load(p)?),
            (None, Some(s)) if state["new"] != json!(true) => store.open_idek(Path::new(s))?,
            (None, Some(s)) => {
                store.idek = s.into();
                None
            }
            _ => {
                store.new_idek();
                None
            }
        };
        let (mut doc, ops) = got.unwrap_or_else(|| (store.new_doc(now, space()), vec![]));
        if let Some(n) = name {
            (doc.name, doc.space.on) = (n, if own { On::Canvas } else { On::Screen });
        }
        let mut ed = Editor::new(doc, ops, Config::default());
        ed.idek_name = store.idek_name();
        ed.screens = vec![FAR];
        ed.desktop = FAR;
        ed.look = Some(1.0);
        // Umodo's tips bar has them.
        ed.tips = false;
        let n = |k: usize| state["at"][k].as_f64();
        let at = n(0).zip(n(1)).zip(n(2));
        let ((x, y), zoom) = at.unwrap_or(((0.0, 0.0), 1.0));
        Ok(Board {
            ed,
            store,
            tools: Tools { circle: vk::A, ..Default::default() },
            middle: v(x, y),
            zoom,
            goal: None,
            room: Vec2::ZERO,
            fit: at.is_none() && !layer,
            first: now,
            born: Instant::now(),
            save_at: None,
            held: Held::default(),
            with_button: vec![],
            down: None,
            pan: None,
            said_as: HashMap::new(),
            copied: None,
            said: String::new(),
            pick: None,
            over: false,
            mouse: Pos2::ZERO,
            writing: None,
            holds: None,
            moved: None,
            layer,
            own,
            still: false,
            looked: None,
        })
    }

    /// Its file, once it has one.
    pub fn path(&self) -> PathBuf {
        self.store.path_of(&self.ed.doc.name)
    }

    /// That is its file now, if need be by another name than before.
    pub fn is_at(&mut self, path: &Value) -> bool {
        self.store.follow(&mut self.ed.doc);
        path.as_str().is_some_and(|p| self.path() == Path::new(p))
    }

    pub fn state(&self) -> Value {
        if self.layer {
            let mut s = json!({ "path": self.path(), "layer": true });
            if self.own {
                s["on"] = json!("canvas");
            }
            return s;
        }
        let mut s = json!({ "at": [self.middle.x.round(), self.middle.y.round(), (self.zoom * 1000.0).round() / 1000.0] });
        if self.ed.doc.on_disk { s["path"] = json!(self.path()) } else { s["space"] = json!(self.store.idek); s["new"] = json!(true) }
        s
    }

    /// What free mode lends comes in, or goes back.
    pub fn swap(&mut self, l: &mut Loan) {
        use std::mem::swap;
        swap(&mut self.ed, &mut l.ed);
        swap(&mut self.store, &mut l.store);
        swap(&mut self.tools, &mut l.tools);
        swap(&mut self.pick, &mut l.pick);
    }

    pub fn title(&self) -> String {
        if self.own { "Canvas".into() } else { self.ed.doc.name.clone() }
    }

    pub fn place(&self) -> Place {
        Place { at: self.middle, to: v(self.room.x as f64 / 2.0, self.room.y as f64 / 2.0), zoom: self.zoom }
    }

    /// Where a place on the board is in the drawdoo.
    pub fn back(&self, p: Pos2) -> V {
        self.place().back(v(p.x as f64, p.y as f64))
    }
    /// And the other way around.
    pub fn pos(&self, p: V) -> Pos2 {
        let q = self.place().pos(p);
        pos2(q.x as f32, q.y as f32)
    }

    pub fn seen(&self) -> [f64; 4] {
        let (a, b) = (self.back(Pos2::ZERO), self.back(self.room.to_pos2()));
        [a.x, a.y, b.x, b.y]
    }

    fn time(&mut self) {
        self.ed.now = self.first + self.born.elapsed().as_millis() as i64;
    }

    /// The same on a canvas: what of it is at the upper left corner, measured from the corner of the main monitor, and how large it is
    /// seen.
    pub fn at_eye(&mut self, room: Vec2, [x, y, zoom]: [f64; 3]) {
        let all = &self.ed.doc.space.monitors;
        let c = all.iter().find(|m| m.primary).or(all.first()).map_or([0; 2], |m| [m.rect[0], m.rect[1]]).map(f64::from);
        self.zoom = zoom;
        self.middle = v(c[0] + x, c[1] + y) + v(room.x as f64, room.y as f64) * (0.5 / zoom);
        self.at(room);
    }

    /// The board has this room now.
    pub fn at(&mut self, room: Vec2) {
        self.room = room;
        if self.fit && room.x > 40.0 {
            self.fit = false;
            self.show_all(true);
        }
        let s = self.seen();
        self.ed.set_screen(s, s, 1.0 / self.zoom);
        self.time();
        if self.ed.next_tick().is_some_and(|t| t <= self.ed.now) {
            self.ed.tick();
        }
        if self.ed.toast.as_ref().is_some_and(|t| t.1 <= self.ed.now) {
            self.ed.toast = None;
        }
    }

    /// Everything that is drawn is to be seen (`now`: at once).
    pub fn show_all(&mut self, now: bool) {
        let to = match draw_core::shape::bounds(self.ed.doc.objects.iter()) {
            Some(b) => {
                let (w, h) = (self.room.x as f64, self.room.y as f64);
                let p = Place::fit(b, [48.0, 48.0, (w - 48.0).max(64.0), (h - 48.0).max(64.0)], 2.0);
                (p.at, p.zoom)
            }
            None => (v(0.0, 0.0), 1.0),
        };
        if now { (self.middle, self.zoom) = to } else { self.goal = Some(to) }
    }

    pub fn zoom_to(&mut self, z: f64) {
        self.goal = Some((self.middle, z.clamp(ZOOMS.0, ZOOMS.1)));
    }

    /// The view on its way to where it is to be. True: it isn't there yet.
    pub fn travel(&mut self, dt: f32) -> bool {
        let Some((m, z)) = self.goal else { return false };
        let k = 1.0 - (-dt.min(0.05) as f64 * 14.0).exp();
        self.middle = self.middle.lerp(m, k);
        self.zoom *= (z / self.zoom).powf(k);
        if self.middle.dist(m) * self.zoom < 0.5 && (z / self.zoom).ln().abs() < 0.002 {
            (self.middle, self.zoom, self.goal) = (m, z, None);
        }
        true
    }

    fn send(&mut self, i: Input) {
        self.ed.input(i);
    }

    fn key(&mut self, k: u16, down: bool) {
        self.send(Input::Key { vk: k, down });
    }

    /// The keys that are held, as the editor wants to know them.
    fn hold(&mut self, m: Held) {
        for (now, was, k) in [(m.ctrl, self.held.ctrl, vk::LCTRL), (m.shift, self.held.shift, vk::LSHIFT), (m.alt, self.held.alt, vk::LALT)] {
            if now != was {
                self.key(k, now);
            }
        }
        self.held = m;
    }

    /// Nothing is going on, and nothing is open.
    fn is_quiet(&self) -> bool {
        !self.ed.busy() && matches!(self.ed.ui, Open::None) && self.ed.batch.is_none()
    }

    /// The keys that the board wants now.
    pub fn keys(&self) -> &'static str {
        if self.ed.menu_open() || self.ed.wants_text() {
            return "*";
        }
        let panel = self.is_quiet() && !self.ed.is_held(vk::SPACE) && !self.ed.is_held(vk::TAB);
        if panel { &ALL[2..] } else { &ALL }
    }

    /// What was done on the board since the last time. It moves itself with the right button, which also opens the menu of what is
    /// under it and ends what is being drawn.
    pub fn input(&mut self, all: Vec<Done>) {
        let at = |p: [f32; 2]| pos2(p[0], p[1]);
        for i in all {
            match i {
                Done::Move(p) => {
                    self.over = true;
                    self.go(at(p));
                }
                Done::Gone => self.over = false,
                Done::Button { at: p, button, down, held } => {
                    self.over = true;
                    self.mouse = at(p);
                    self.hold(held);
                    let q = self.back(self.mouse);
                    if q.dist(self.ed.cursor) > 1e-6 && !self.ed.busy() {
                        self.send(Input::Move { x: q.x, y: q.y });
                    }
                    let b = match button.as_str() {
                        "left" => Btn::L,
                        "right" => Btn::R,
                        "middle" => Btn::M,
                        "back" => Btn::X1,
                        "forward" => Btn::X2,
                        _ => continue,
                    };
                    self.press(b, down, self.mouse);
                }
                Done::Wheel(by, held) => self.wheel(by[1] as f64 / 40.0, held, vec2(by[0] / 40.0, by[1] / 40.0)),
                Done::Pinch(k) if !self.layer => self.zoom_at(k as f64),
                Done::Key { key, down, held } => {
                    let Some(k) = code(&key) else { continue };
                    if down || self.ed.is_held(k) {
                        self.hold(held);
                        self.key(k, down);
                    }
                }
                Done::Held(h) => self.hold(h),
                Done::Text(t) if self.ed.wants_text() => t.chars().for_each(|c| self.send(Input::Char(c))),
                Done::Copy | Done::Cut => {
                    self.ed.act("copy");
                    if i == Done::Cut {
                        self.ed.act("delete");
                    }
                }
                Done::Paste(_) => drop(self.ed.act("paste")),
                _ => (),
            }
        }
    }

    fn go(&mut self, p: Pos2) {
        self.mouse = p;
        if let Some((from, moved)) = &mut self.pan
            && (*moved || from.distance(p) > 5.0)
        {
            if !*moved {
                *moved = true;
                self.ed.end(false);
                self.ed.toast = None;
            }
            if self.layer {
                // The canvas follows, and brings this along.
                return;
            }
            let d = p - *from;
            self.pan = Some((p, true));
            self.goal = None;
            self.middle = self.middle - v(d.x as f64, d.y as f64) * (1.0 / self.zoom);
            let s = self.seen();
            self.ed.set_screen(s, s, 1.0 / self.zoom);
            return;
        }
        let q = self.back(p);
        self.send(Input::Move { x: q.x, y: q.y });
    }

    fn zoom_at(&mut self, k: f64) {
        let at = self.back(self.mouse);
        self.goal = None;
        self.zoom = (self.zoom * k).clamp(ZOOMS.0, ZOOMS.1);
        let d = self.mouse.to_vec2() - self.room / 2.0;
        self.middle = at - v(d.x as f64, d.y as f64) * (1.0 / self.zoom);
        let s = self.seen();
        self.ed.set_screen(s, s, 1.0 / self.zoom);
    }

    /// The editor has something for the wheel now: something is being drawn or changed, or it is over what it changes.
    pub fn wheels(&self) -> bool {
        let held = [vk::TAB, vk::V, vk::F2, vk::F3].iter().any(|k| self.ed.is_held(*k));
        self.ed.busy() || self.ed.batch.is_some() || held || matches!(self.ed.ui, Open::Recent(_)) || self.ed.hot_grip().is_some()
    }

    /// It zooms, unless the editor has something for it.
    fn wheel(&mut self, notches: f64, m: Held, by: Vec2) {
        if self.wheels() {
            self.hold(m);
            return self.send(Input::Wheel { notches });
        }
        if self.layer {
            // The canvas does that.
            return;
        }
        if m.shift || m.alt || by.x != 0.0 && by.y == 0.0 {
            let d = if by.x != 0.0 { by.x as f64 } else { notches } * 60.0 / self.zoom;
            self.middle = self.middle - if m.alt { v(0.0, d) } else { v(d, 0.0) };
            return;
        }
        self.zoom_at(1.18f64.powf(notches));
    }

    fn press(&mut self, b: Btn, down: bool, at: Pos2) {
        if !down {
            self.down = None;
            if self.pan.take().is_some_and(|p| p.1) {
                return;
            }
            if self.with_button.is_empty() {
                return self.send(Input::Button { b, down: false });
            }
            self.tools.press(&mut self.ed, &mut self.with_button, false);
            return;
        }
        if let Some(fill) = self.pick.take() {
            if b == Btn::L {
                Tools::take_color(&mut self.ed, fill);
            }
            return;
        }
        self.down = Some(b);
        let free = !self.ed.busy() && matches!(self.ed.ui, Open::None);
        if b == Btn::R && free {
            self.pan = Some((at, false));
        }
        if b != Btn::L || !free || self.held != Held::default() {
            return self.send(Input::Button { b, down });
        }
        self.tools.press(&mut self.ed, &mut self.with_button, true);
    }

    /// The drawdoo, or the space that it is in, gets another name. What it is called then.
    pub fn rename(&mut self, space: bool, to: &str) -> Result<String, String> {
        let old = if space { self.store.idek_name() } else { self.ed.doc.name.clone() };
        let now = if space { self.store.rename_idek(to)? } else { self.store.rename(&self.ed.doc, to)? };
        if space {
            self.ed.idek_renamed(&old, &now);
        } else {
            self.ed.file_renamed(&old, &now);
            self.save_at = Some(Instant::now());
        }
        Ok(now)
    }

    /// Another board or program may have renamed it.
    pub fn follow(&mut self, cx: &mut Cx, area: Area) {
        if self.store.follow(&mut self.ed.doc) {
            self.ed.idek_name = self.store.idek_name();
            cx.changed(area);
        }
    }

    /// Takes in what another program, or free mode, has drawn on it since. That is looked for now and then, or `now`. True: there was
    /// something.
    pub fn take_in(&mut self, now: bool) -> bool {
        let mine = self.ed.busy() || self.ed.is_changing() || self.save_at.is_some() || !self.ed.history.unflushed().is_empty();
        if mine || !now && self.looked.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
            return false;
        }
        self.looked = Some(Instant::now());
        if !self.store.has_news(&self.ed.doc) {
            return false;
        }
        let Ok((doc, ops)) = self.store.load(&self.path()) else { return false };
        self.ed.replace_doc(doc, ops);
        true
    }

    /// What the editor wants done outside of it.
    pub fn effects(&mut self, cx: &mut Cx, area: Area) {
        for e in std::mem::take(&mut self.ed.effects) {
            match e.clone() {
                Effect::Saved => self.save_at = Some(self.save_at.unwrap_or(Instant::now() + Duration::from_millis(250))),
                Effect::RenameFile(n) | Effect::RenameIdek(n) => match self.rename(matches!(e, Effect::RenameIdek(_)), &n) {
                    Ok(now) => {
                        if let Some(why) = why_other(&n, &now) {
                            self.ed.toast(why, 4000);
                        }
                        // What the board is opened with again has the new name, and so has free mode.
                        cx.changed(area);
                        crate::free::ask(crate::free::cmd::RENAMED, 0);
                    }
                    Err(e) => self.ed.toast(format!("It could not be renamed. {e}"), 4000),
                },
                // Nothing is going on any more that Esc could end.
                Effect::Deactivate { .. } if self.layer => cx.say(Say::Close(area)),
                Effect::CheatSheet => cx.run("", "cheat-sheet", Value::Null),
                Effect::ListRecent => cx.open("explore", How::Tab, Some(area), json!({})),
                Effect::Dialog(Dialog::OpenIdek) => cx.open("explore", How::Tab, Some(area), json!({"seek": "By Space"})),
                Effect::Dialog(Dialog::SaveIdekAs) => cx.toast("info", "Copy the space in Explorer: it is a folder"),
                Effect::Dialog(_) => cx.toast("arrow-down-to-line", "Drop pictures or drawdoos onto the board"),
                Effect::Copied => self.copied = cx.call("clip", Value::Null).ok().and_then(|c| c.as_str().map(String::from)),
                Effect::Paste | Effect::PastePicture => self.paste(cx, e == Effect::PastePicture),
                Effect::CopyPicture(id) => {
                    let file = self.ed.doc.get(id).and_then(|o| o.picture.as_ref()).map(|p| self.store.idek.join(&p.file));
                    match file.map(|f| cx.call("copy-picture", json!({"path": f}))) {
                        Some(Ok(_)) => cx.toast("copy", "Its image is on the clipboard"),
                        Some(Err(e)) => cx.toast("triangle-alert", e),
                        None => {}
                    }
                }
                Effect::CopyColor => {
                    if let Some(c) = self.ed.pixel {
                        let t = self.ed.readout.copy.text(c);
                        cx.toast("copy", format!("{} {t}", self.ed.readout.copy.label()));
                        cx.copy(t);
                    }
                }
                Effect::OpenPath(p) => cx.open("board", How::Tab, Some(area), json!({"path": p})),
                Effect::Grab(_) | Effect::SnipEnded | Effect::BakePicture(_) => self.ed.toast("Pictures of the screen are for free mode", 1800),
                _ => {}
            }
        }
    }

    fn paste(&mut self, cx: &mut Cx, picture: bool) {
        let text = cx.call("clip", Value::Null).ok().and_then(|c| c.as_str().map(String::from));
        if !picture && self.copied.is_some() && text == self.copied {
            return self.ed.paste();
        }
        let at = std::env::temp_dir().join(format!("drawdoo-{}.png", std::process::id()));
        if cx.call("clip-picture", json!({"to": at})).is_ok_and(|v| v == json!(true)) {
            self.add_file(cx, &at);
            let _ = std::fs::remove_file(&at);
        } else if !picture {
            self.ed.paste();
        } else {
            self.ed.toast("There is no picture on the clipboard", 1500);
        }
    }

    /// A picture or a drawdoo that was dropped onto the board.
    pub fn add_file(&mut self, cx: &Cx, p: &Path) {
        if p.extension().is_some_and(|e| e == "draw") {
            match Store::read(p) {
                Ok(d) => drop(self.ed.import_objects(d.objects, &format!("the drawdoo {}", d.name))),
                Err(e) => self.ed.toast(e, 3000),
            }
            return;
        }
        let size = cx.call("picture-size", json!({"path": p})).ok().and_then(|s| serde_json::from_value::<(u32, u32)>(s).ok());
        let Some((w, h)) = size else { return self.ed.toast("It isn't a picture", 2000) };
        match self.store.add_picture(p, &self.ed.doc) {
            Ok(f) => drop(self.ed.add_picture(f, w, h, None, false)),
            Err(e) => self.ed.toast(e, 3000),
        }
    }

    /// Writes down what is new, and takes in what others wrote. None of it is waited for.
    pub fn keep(&mut self, cx: &mut Cx, area: Area, wait: bool) {
        if wait || !self.ed.busy() && !self.ed.is_changing() {
            self.saved(cx, area, wait);
        }
        if self.ed.is_changing() || !wait && self.save_at.is_none_or(|t| t > Instant::now()) {
            return;
        }
        self.save_at = None;
        let w = cx.waker.clone();
        self.store.start(&self.ed.doc, &self.ed.history, move || w.wake());
        if wait {
            self.saved(cx, area, true);
        }
    }

    /// When there is something to write next.
    pub fn due(&self) -> Option<Duration> {
        self.save_at.map(|t| t.saturating_duration_since(Instant::now()))
    }

    fn saved(&mut self, cx: &mut Cx, area: Area, wait: bool) {
        let idek = self.store.idek.clone();
        let Some(done) = self.store.finish(wait) else { return };
        let moved = self.store.idek != idek;
        let e = &mut self.ed;
        e.idek_name = self.store.idek_name();
        match done.saved {
            Ok(joined) => {
                let new = !e.doc.on_disk || e.doc.name != done.name || moved;
                (e.doc.name, e.doc.on_disk, e.history.flushed) = (done.name, true, done.steps);
                if let Some((mut doc, mut ops)) = joined {
                    let flushed = ops.len();
                    ops.extend(draw_core::ops::again(&mut doc, &ops, &e.history.ops, done.steps, done.ids));
                    e.replace_doc(doc, ops);
                    e.history.flushed = flushed;
                    e.toast("Another program changed this drawdoo: what it did is in it now", 2500);
                }
                if !e.history.unflushed().is_empty() {
                    self.save_at = Some(Instant::now() + Duration::from_millis(250));
                }
                if new {
                    cx.changed(area);
                }
            }
            Err(err) => e.toast(format!("It could not be saved: {err}"), 4000),
        }
    }

    /// The board is closed.
    pub fn close(&mut self, cx: &mut Cx, area: Area) {
        self.ed.cancel_all();
        self.ed.settle();
        self.keep(cx, area, true);
        // The canvas goes on with it, also if nothing is drawn yet.
        if !self.layer {
            self.store.leave(&self.ed.doc, &self.ed.history);
        }
    }

    /// The color of what is drawn at the pointer, else of the board.
    pub fn look_under(&mut self, board: [u8; 3]) {
        let p = self.ed.cursor;
        self.ed.prepare();
        let mut c = board;
        for o in &self.ed.doc.objects {
            let Some(g) = self.ed.geo(o.id) else { continue };
            if o.picture.is_some() || p.x < g.bbox[0] || p.y < g.bbox[1] || p.x > g.bbox[2] || p.y > g.bbox[3] {
                continue;
            }
            let of = |h: [f64; 4]| draw_core::form::rgba(h);
            let near = g.samples.windows(2).any(|s| drawdoo_edit::geom::dist_to_seg(p, s[0].p, s[1].p).0 <= s[0].w.max(s[1].w) / 2.0);
            let hit = if near { Some(of(o.color)) } else if o.is_closed_shape() && drawdoo_edit::geom::inside(&g.samples, p) { o.fill.map(of) } else { None };
            if let Some([r, g, b, a]) = hit {
                let k = a as f32 / 255.0;
                c = std::array::from_fn(|i| ([r, g, b][i] as f32 * k + c[i] as f32 * (1.0 - k)) as u8);
            }
        }
        self.ed.pixel = Some(c);
    }

    pub fn say_pixel(&self, f: ColorFormat) -> String {
        self.ed.pixel.map_or(String::new(), |c| f.text(c))
    }
}
