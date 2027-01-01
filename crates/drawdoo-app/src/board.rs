//! The board: Drawdoo's editor on a surface that can be moved and zoomed. What is drawn is measured in its own units; the
//! editor's zones, marks and menus keep their size on the screen, whatever the zoom is.

use draw_core::paint::Place;
use drawdoo_edit::editor::panel::Way;
use drawdoo_edit::editor::{Btn, Config, Dialog, Editor, Effect, Input, Ui as Open, vk};
use drawdoo_edit::geom::{V, v};
use drawdoo_edit::model::{On, Space};
use drawdoo_edit::readout::ColorFormat;
use drawdoo_edit::store::{Store, why_other};
use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Response, TextureHandle, Ui, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use umodo_sdk::{Area, Cx, How};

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
    /// The key of what the circle does.
    pub circle: u16,
    pub way: Way,
    /// Which parts of a color stay as they are: of the line, and of the inside.
    pub kept: [[bool; 4]; 2],
}

pub struct Board {
    pub ed: Editor,
    pub store: Store,
    pub tools: Tools,
    pub middle: V,
    pub zoom: f64,
    goal: Option<(V, f64)>,
    pub room: Rect,
    /// Everything is to be seen as soon as the room is known.
    fit: bool,
    first: i64,
    born: Instant,
    save_at: Option<Instant>,
    mods: Modifiers,
    /// Keys that a panel holds down as long as the button is.
    with_button: Vec<u16>,
    down: Option<PointerButton>,
    pan: Option<(Pos2, bool)>,
    pub pictures: HashMap<String, Option<TextureHandle>>,
    /// What the clipboard had when objects were copied.
    copied: Option<String>,
    pub said: String,
    /// The next click takes a color from the board: for the inside, or for the line.
    pub pick: Option<bool>,
    /// The pointer is on the board.
    pub over: bool,
}

const FAR: [f64; 4] = [-1e7, -1e7, 1e7, 1e7];
pub const ZOOMS: (f64, f64) = (0.05, 32.0);

fn code(k: Key) -> Option<u16> {
    let n = k.name().as_bytes();
    Some(match k {
        Key::Escape => vk::ESC,
        Key::Tab => vk::TAB,
        Key::Backspace => vk::BACK,
        Key::Enter => vk::ENTER,
        Key::Space => vk::SPACE,
        Key::Insert => vk::INSERT,
        Key::Delete => vk::DELETE,
        Key::Home => vk::HOME,
        Key::End => vk::END,
        Key::ArrowLeft => vk::LEFT,
        Key::ArrowRight => vk::RIGHT,
        Key::ArrowUp => vk::UP,
        Key::ArrowDown => vk::DOWN,
        Key::Backtick => vk::OEM3,
        Key::F1 => vk::F1,
        Key::F2 => vk::F2,
        Key::F3 => vk::F3,
        Key::F5 => vk::F5,
        _ if n.len() == 1 && n[0].is_ascii_alphanumeric() => n[0].to_ascii_uppercase() as u16,
        _ => return None,
    })
}

/// Whether the editor knows this key, with what is held.
fn known(k: u16, m: Modifiers) -> bool {
    let c = char::from_u32(k as u32).unwrap_or(' ');
    if m.command || m.ctrl {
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

fn space() -> Space {
    Space { on: On::Canvas, ..Default::default() }
}

impl Board {
    pub fn open(folder: &Path, state: &Value, now: i64) -> Result<Board, String> {
        let mut store = Store::new(folder.to_path_buf())?;
        let path = state["path"].as_str().map(PathBuf::from);
        let got = match (&path, state["space"].as_str()) {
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
        let (doc, ops) = got.unwrap_or_else(|| (store.new_doc(now, space()), vec![]));
        let mut ed = Editor::new(doc, ops, Config::default());
        ed.idek_name = store.idek_name();
        ed.screens = vec![FAR];
        ed.desktop = FAR;
        ed.look = Some(1.0);
        ed.tips = state["tips"].as_bool().unwrap_or(false);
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
            room: Rect::NOTHING,
            fit: at.is_none(),
            first: now,
            born: Instant::now(),
            save_at: None,
            mods: Modifiers::NONE,
            with_button: vec![],
            down: None,
            pan: None,
            pictures: HashMap::new(),
            copied: None,
            said: String::new(),
            pick: None,
            over: false,
        })
    }

    pub fn state(&self) -> Value {
        let mut s = json!({ "at": [self.middle.x.round(), self.middle.y.round(), (self.zoom * 1000.0).round() / 1000.0], "tips": self.ed.tips });
        if self.ed.doc.on_disk { s["path"] = json!(self.store.path_of(&self.ed.doc.name)) } else { s["space"] = json!(self.store.idek); s["new"] = json!(true) }
        s
    }

    pub fn title(&self) -> String {
        self.ed.doc.name.clone()
    }

    pub fn place(&self) -> Place {
        Place { at: self.middle, to: self.room.center(), zoom: self.zoom }
    }

    pub fn seen(&self) -> [f64; 4] {
        let p = self.place();
        let (a, b) = (p.back(self.room.min), p.back(self.room.max));
        [a.x, a.y, b.x, b.y]
    }

    fn time(&mut self) {
        self.ed.now = self.first + self.born.elapsed().as_millis() as i64;
    }

    /// The board has this room now.
    pub fn at(&mut self, room: Rect) {
        self.room = room;
        if self.fit && room.width() > 40.0 {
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
                let p = Place::fit(b, self.room.shrink(48.0), 2.0);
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
    fn hold(&mut self, m: Modifiers) {
        for (now, was, k) in [(m.ctrl, self.mods.ctrl, vk::LCTRL), (m.shift, self.mods.shift, vk::LSHIFT), (m.alt, self.mods.alt, vk::LALT)] {
            if now != was {
                self.key(k, now);
            }
        }
        self.mods = m;
    }

    /// Everything that is held is let go: the board isn't what the keys are for anymore.
    pub fn leave(&mut self) {
        self.hold(Modifiers::NONE);
        for k in [vk::SPACE, vk::TAB, vk::OEM3, vk::F1, vk::F2, vk::F3, vk::V] {
            if self.ed.is_held(k) {
                self.key(k, false);
            }
        }
    }

    /// What was done on the board since the last frame.
    pub fn input(&mut self, ui: &mut Ui, r: &Response, focus: bool, typing: bool) {
        // It moves itself with the right button, which also opens the menu of what is under it and ends what is being drawn.
        metalcore::pan::mine(ui, r.rect);
        let over = r.contains_pointer();
        self.over = over;
        let events = ui.input(|i| i.events.clone());
        let mut took = vec![];
        for (n, e) in events.iter().enumerate() {
            match e {
                Event::PointerMoved(p) => {
                    if let Some((from, moved)) = &mut self.pan {
                        if *moved || from.distance(*p) > 5.0 {
                            if !*moved {
                                *moved = true;
                                self.ed.end(false);
                                self.ed.toast = None;
                            }
                            let d = *p - *from;
                            self.pan = Some((*p, true));
                            self.goal = None;
                            self.middle = self.middle - v(d.x as f64, d.y as f64) * (1.0 / self.zoom);
                            let s = self.seen();
                            self.ed.set_screen(s, s, 1.0 / self.zoom);
                            continue;
                        }
                    }
                    if over || self.down.is_some() || self.ed.busy() {
                        let q = self.place().back(*p);
                        self.send(Input::Move { x: q.x, y: q.y });
                    }
                }
                Event::PointerButton { pos, button, pressed, modifiers } => {
                    if *pressed && !over || !*pressed && self.down != Some(*button) {
                        continue;
                    }
                    self.hold(*modifiers);
                    let q = self.place().back(*pos);
                    if q.dist(self.ed.cursor) > 1e-6 && !self.ed.busy() {
                        self.send(Input::Move { x: q.x, y: q.y });
                    }
                    self.press(*button, *pressed, *pos);
                }
                Event::MouseWheel { unit, delta, modifiers, .. } if over => {
                    let notches = match unit {
                        MouseWheelUnit::Line => delta.y,
                        MouseWheelUnit::Page => delta.y * 10.0,
                        MouseWheelUnit::Point => delta.y / 40.0,
                    } as f64;
                    self.wheel(ui, notches, *modifiers, *delta);
                }
                Event::Key { key, pressed, modifiers, .. } if focus && !typing => {
                    let Some(k) = code(*key) else { continue };
                    if !*pressed && !self.ed.is_held(k) {
                        continue;
                    }
                    let quiet = !self.ed.busy() && matches!(self.ed.ui, Open::None) && self.ed.batch.is_none();
                    // These two have a panel here.
                    let panel = quiet && *pressed && k == vk::K4 && modifiers.is_none() && !self.ed.is_held(vk::SPACE) && !self.ed.is_held(vk::TAB);
                    if panel || *pressed && !known(k, *modifiers) && !self.ed.wants_text() && !self.ed.menu_open() {
                        continue;
                    }
                    self.hold(*modifiers);
                    self.key(k, *pressed);
                    took.push(n);
                }
                Event::Text(t) if focus && !typing && self.ed.wants_text() => {
                    t.chars().for_each(|c| self.send(Input::Char(c)));
                    took.push(n);
                }
                Event::Copy | Event::Cut if focus && !typing && self.ed.wants_text() => {
                    if let Some(s) = self.ed.picked_text(matches!(e, Event::Cut)) {
                        ui.ctx().copy_text(s);
                    }
                    took.push(n);
                }
                Event::Paste(s) if focus && !typing && self.ed.wants_text() => {
                    self.ed.put_text(s);
                    took.push(n);
                }
                Event::Copy | Event::Cut if focus && !typing => {
                    self.ed.act("copy");
                    if matches!(e, Event::Cut) {
                        self.ed.act("delete");
                    }
                    took.push(n);
                }
                Event::Paste(_) if focus && !typing => {
                    self.ed.act("paste");
                    took.push(n);
                }
                _ => {}
            }
        }
        if !took.is_empty() {
            ui.input_mut(|i| {
                let mut n = 0;
                i.events.retain(|_| {
                    n += 1;
                    !took.contains(&(n - 1))
                });
            });
        }
        if focus && !typing {
            let m = ui.input(|i| i.modifiers);
            self.hold(m);
        }
        if over {
            // The wheel belongs to the board.
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        let pinch = ui.input(|i| i.zoom_delta());
        if over && pinch != 1.0 && !ui.input(|i| i.modifiers.command) {
            self.zoom_at(ui, pinch as f64);
        }
    }

    fn zoom_at(&mut self, ui: &Ui, k: f64) {
        let Some(m) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let at = self.place().back(m);
        self.goal = None;
        self.zoom = (self.zoom * k).clamp(ZOOMS.0, ZOOMS.1);
        let d = m - self.room.center();
        self.middle = at - v(d.x as f64, d.y as f64) * (1.0 / self.zoom);
        let s = self.seen();
        self.ed.set_screen(s, s, 1.0 / self.zoom);
    }

    /// It zooms, unless something is being drawn or changed: then it does what the editor has for it.
    fn wheel(&mut self, ui: &Ui, notches: f64, m: Modifiers, by: Vec2) {
        let held = [vk::TAB, vk::V, vk::F2, vk::F3].iter().any(|k| self.ed.is_held(*k));
        if self.ed.busy() || self.ed.batch.is_some() || held || self.ed.cheat || matches!(self.ed.ui, Open::Recent(_)) || self.ed.hot_grip().is_some() {
            self.hold(m);
            return self.send(Input::Wheel { notches });
        }
        if m.shift || m.alt || by.x != 0.0 && by.y == 0.0 {
            let d = if by.x != 0.0 { by.x as f64 } else { notches } * 60.0 / self.zoom;
            self.middle = self.middle - if m.alt { v(0.0, d) } else { v(d, 0.0) };
            return;
        }
        self.zoom_at(ui, 1.18f64.powf(notches));
    }

    fn press(&mut self, b: PointerButton, down: bool, at: Pos2) {
        let to = match b {
            PointerButton::Primary => Btn::L,
            PointerButton::Secondary => Btn::R,
            PointerButton::Middle => Btn::M,
            PointerButton::Extra1 => Btn::X1,
            PointerButton::Extra2 => Btn::X2,
        };
        if !down {
            self.down = None;
            if self.pan.take().is_some_and(|p| p.1) {
                return;
            }
            let held = std::mem::take(&mut self.with_button);
            // The circle's own keys, and Space, do what the button does.
            match held.first() {
                Some(k) if *k != vk::LCTRL => self.key(*k, false),
                _ => self.send(Input::Button { b: to, down: false }),
            }
            for k in held.iter().filter(|k| **k == vk::LCTRL) {
                self.key(*k, false);
            }
            return;
        }
        if let Some(fill) = self.pick.take() {
            if b == PointerButton::Primary && let (Some([r, g, bl]), Some(t)) = (self.ed.pixel, self.ed.tints().into_iter().find(|t| t.fill == fill)) {
                let [h, s, v] = drawdoo_edit::editor::rgb_to_hsv(r, g, bl);
                self.ed.put_color(&t, [h, s, v, if t.hsva[3] > 0.0 { t.hsva[3] } else { 100.0 }], [false; 4]);
                self.ed.settle();
            }
            return;
        }
        self.down = Some(b);
        if b == PointerButton::Secondary && !self.ed.busy() && matches!(self.ed.ui, Open::None) {
            self.pan = Some((at, false));
        }
        let quiet = !self.ed.busy() && matches!(self.ed.ui, Open::None) && self.mods.is_none();
        if b != PointerButton::Primary || !quiet {
            return self.send(Input::Button { b: to, down });
        }
        let t = self.tools;
        if self.ed.batch.is_some() {
            self.with_button = vec![t.circle];
            return self.key(t.circle, true);
        }
        if t.nearest {
            self.with_button = vec![vk::SPACE];
            return self.key(vk::SPACE, true);
        }
        let on_point = matches!(self.ed.hit(self.ed.cursor, true), drawdoo_edit::editor::Hit::Point { .. });
        let on_nothing = matches!(self.ed.hit(self.ed.cursor, true), drawdoo_edit::editor::Hit::Outer);
        let first = match (on_point, on_nothing) {
            _ if t.ignore => Some(vk::SPACE),
            (true, _) if t.click == Click::Add => Some(vk::LCTRL),
            (true, _) if t.click == Click::Path => Some(vk::LSHIFT),
            (false, false) if t.ends == Ends::Sharp => Some(vk::LCTRL),
            (false, false) if t.ends == Ends::Smooth => Some(vk::LSHIFT),
            _ => None,
        };
        if let Some(k) = first {
            self.key(k, true);
        }
        self.send(Input::Button { b: to, down: true });
        if let Some(k) = first {
            self.key(k, false);
        }
        if t.axis && self.ed.busy() {
            self.key(vk::LCTRL, true);
            self.with_button = vec![vk::LCTRL];
        }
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
            self.add_file(&at);
            let _ = std::fs::remove_file(&at);
        } else if !picture {
            self.ed.paste();
        } else {
            self.ed.toast("There is no picture on the clipboard", 1500);
        }
    }

    /// A picture or a drawdoo that was dropped onto the board.
    pub fn add_file(&mut self, p: &Path) {
        if p.extension().is_some_and(|e| e == "draw") {
            match Store::read(p) {
                Ok(d) => drop(self.ed.import_objects(d.objects, &format!("the drawdoo {}", d.name))),
                Err(e) => self.ed.toast(e, 3000),
            }
            return;
        }
        let size = image::ImageReader::open(p).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_dimensions().ok());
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
        self.store.leave(&self.ed.doc, &self.ed.history);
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
