//! Drawdoo: drawing by hand, with curves that stay editable.

pub mod acts;
pub mod board;
pub mod free;
pub mod panels;
pub mod recordings;
pub mod show;

use crate::board::{Board, bar};
use crate::free::Free;
use drawdoo_edit::describe;
use drawdoo_edit::editor::{RenameTarget, Ui as Open};
use drawdoo_edit::geom::v;
use drawdoo_edit::store::{Store, why_other};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use umodo_formats::time::utc_text;
use umodo_formats::types::info::ViewKind;
use umodo_sdk::explore::{Action, Did, Explorer, Explores, InfoKind, Item, Kind, Listed, Saved, Shared, Shown};
use umodo_sdk::node::Scroll;
use umodo_sdk::parts::pop::Ended;
use umodo_sdk::parts::{self, Field, Pop};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::Ui;
use umodo_sdk::{Area, AreaKind, Command, Context, Cx, Division, Edge, How, Manifest, Meanwhile, Panel, Run, Say, Section, SetBy, Setting, Taken};

pub struct Drawdoo {
    ex: Explores,
    list: Shared,
    /// What is in it.
    all: Vec<Item>,
    /// Reading the folders, in the background.
    reading: Option<Receiver<Vec<Item>>>,
    read: Option<Instant>,
    pub boards: BTreeMap<Area, Board>,
    /// The board that was used last.
    last: Option<Area>,
    pub folder: PathBuf,
    /// Free mode is to be there all the time.
    stays: bool,
    /// It is to be ready: until then it is started if it isn't there.
    ready: Option<Instant>,
    tried: Option<Instant>,
    /// The space of this drawdoo is being renamed: in which area, and what is typed.
    naming: Option<(Area, String, String, bool)>,
    /// A board has the keyboard, not the list of drawdoos.
    drawing: bool,
    /// How often a text field has come up on a board: each time it is another one.
    fields: u64,
    free: Free,
    /// When that was started.
    began: Option<Instant>,
}

fn list() -> Listed {
    Listed::new(
        vec![Kind::new("drawdoo", "Drawdoos", "pencil", "What was drawn"), Kind::new("snip", "Snips", "crop", "Pieces of the screen that were cut out")],
        vec![
            InfoKind::text("space", "Space", "folder").filter().edit(),
            InfoKind::new("changed", "Changed", "clock", Shown::Time),
            InfoKind::new("made", "Made", "calendar", Shown::Time),
            InfoKind::new("objects", "Objects", "shapes", Shown::Number(String::new())),
            InfoKind::new("pictures", "Pictures", "image", Shown::Number(String::new())),
            InfoKind::text("holds", "Holds", "list").wide(260.0),
        ],
        &[],
    )
}

fn seeks() -> Vec<Saved> {
    vec![
        Saved::new("Grid", "layout-grid", ViewKind::Cards, "@drawdoo", "space;changed").sort("-changed").size(220.0).about("A picture of each"),
        Saved::new("Table", "table", ViewKind::Table, "@drawdoo", "space;changed;made;objects;pictures;holds").sort("-changed").about("With everything there is to know"),
        Saved::new("By Space", "folder", ViewKind::Cards, "@drawdoo", "changed").sort("-changed").group("space").size(180.0).about("What belongs together"),
        Saved::new("Snips", "crop", ViewKind::Cards, "@snip", "changed").sort("-changed").size(220.0).about("Pieces of the screen that were cut out"),
    ]
}

/// What there is in a folder of drawdoos.
pub fn read(folder: &Path) -> Vec<Item> {
    let dirs = |f: &Path| std::fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    let mut l = vec![];
    for (d, kind) in dirs(folder).into_iter().map(|d| (d, "drawdoo")).chain(dirs(&folder.join("snips")).into_iter().map(|d| (d, "snip"))) {
        let space = d.file_name().unwrap_or_default().to_string_lossy().to_string();
        for f in draw_core::file::drawdoos(&d) {
            let Ok(doc) = Store::read(&f.path) else { continue };
            let names: Vec<&str> = doc.objects.iter().filter(|o| o.renamed).map(|o| o.name.as_str()).collect();
            let changed = std::fs::metadata(&f.path).and_then(|m| m.modified()).ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(f.made, |d| d.as_millis() as i64);
            let last = doc.objects.iter().map(|o| o.modified).max().filter(|m| *m > 0).unwrap_or(changed);
            let holds = if names.is_empty() { doc.objects.iter().take(3).map(describe::looks_like).collect::<Vec<_>>().join(", ") } else { names.join(", ") };
            let p = f.path.to_string_lossy().to_string();
            l.push(Item::new(kind, &p, &f.name, "pencil").picture(p.clone()).info("space", json!(space)).info("changed", json!(utc_text(last * 1000))).info("made", json!(utc_text(f.made * 1000))).info("objects", json!(doc.objects.len())).info("pictures", json!(doc.objects.iter().filter(|o| o.picture.is_some()).count())).info("holds", json!(holds)));
        }
    }
    l
}

pub fn app() -> Box<dyn App> {
    Box::new(drawdoo())
}

/// The app beside a free mode that belongs to somebody else, as in tests.
pub fn beside(b: drawdoo_edit::lend::Borrower) -> Box<dyn App> {
    let mut d = drawdoo();
    d.free = Free::beside(b);
    Box::new(d)
}

fn drawdoo() -> Drawdoo {
    let l: Shared = Rc::new(RefCell::new(list()));
    let shared = l.clone();
    Drawdoo {
        ex: Explores::new(&["explore"], seeks(), move |_| {
            let mut e = Explorer::new(&shared).nothing("Nothing drawn yet", "A new drawdoo starts with one click.").with_new("New drawdoo", "In a space of its own");
            e.actions = vec![Action::new("rename-space", "folder-pen", "Rename its space", "").about("The folder that it is in, with everything else there")];
            e
        }),
        list: l,
        all: vec![],
        reading: None,
        read: None,
        boards: BTreeMap::new(),
        last: None,
        folder: PathBuf::new(),
        stays: false,
        ready: None,
        tried: None,
        naming: None,
        drawing: false,
        fields: 0,
        free: Free::default(),
        began: None,
    }
}

impl Drawdoo {
    /// Starts free mode if it is to be there all the time.
    fn get_ready(&mut self, cx: &Cx) {
        let on = |with: Value| cx.call("setting", with).is_ok_and(|v| v == true);
        self.stays = free::there() && on(json!({"name": "free-ready"})) && on(json!({"app": "umodo", "name": "hotkeys-on"}));
        if self.stays {
            self.ready = Some(Instant::now() + Duration::from_secs(10));
        }
    }
}

impl std::ops::Drop for Drawdoo {
    /// Free mode gets back what it has lent, also when something went wrong here, and writes everything down.
    fn drop(&mut self) {
        self.free.give_back(&mut self.boards);
        self.free.stop();
    }
}

impl Drawdoo {
    /// Looks at the folders again, now and then, while somebody looks at the list.
    fn look(&mut self, ui: &Ui, cx: &Cx) {
        if let Some(l) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.reading = None;
            self.all.clone_from(&l);
            self.list.borrow_mut().set(l);
        }
        if self.reading.is_none() && self.read.is_none_or(|t| t.elapsed().as_secs_f32() > 2.0) {
            self.read = Some(Instant::now());
            let (say, done) = channel();
            let (f, w) = (self.folder.clone(), cx.waker.clone());
            std::thread::spawn(move || {
                let _ = say.send(read(&f));
                w.wake();
            });
            self.reading = Some(done);
        }
        ui.ctx().request_repaint_after_secs(2.1);
    }

    fn board(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let a = v.area;
        let Some(b) = self.boards.get_mut(&a) else {
            return parts::show::nothing(ui, "triangle-alert", "It can't be opened", "The file is gone, or it isn't a drawdoo.");
        };
        b.still = v.still;
        if v.still {
            self.last.take_if(|l| *l == a);
        } else if v.focus {
            self.last = Some(a);
        }
        match v.eye {
            Some(eye) => b.at_eye(ui.available_size(), eye),
            None => b.at(ui.available_size()),
        }
        let r = parts::board::board(ui, "board");
        b.input(r.input());
        if let Some(l) = r.takes(&["files", "items"]) {
            l.items.iter().map(Path::new).filter(|p| p.is_file()).for_each(|p| b.add_file(cx, p));
        }
        b.effects(cx, a);
        let now = Instant::now();
        let dt = b.moved.replace(now).map_or(1.0 / 60.0, |t| (now - t).as_secs_f32());
        if b.travel(dt) {
            ui.ctx().request_repaint();
        } else {
            b.moved = None;
        }
        b.look_under(show::BOARD);
        // A canvas has the wheel and the right button, as long as there is nothing for them here.
        r.wants(parts::board::Board::default().keys(b.keys()).grabs(b.ed.busy()).lets(b.layer && !b.wheels()));
        let r = r.on_hover_cursor(b.cursor());
        r.fill(|ui| b.show(ui));
        if b.ed.is_changing() && b.down.is_none() && b.holds.is_none() {
            b.ed.settle();
        }
        if let Some(d) = b.due() {
            ui.ctx().request_repaint_after(d);
        }
        if b.ed.toast.is_some() || b.ed.next_tick().is_some() {
            ui.ctx().request_repaint_after_secs(0.1);
        }
        let title = b.title();
        if b.said != title {
            b.said = title.clone();
            cx.title(a, title, "pencil");
            cx.changed(a);
        }
        self.write(ui, cx, a);
    }

    /// Where a name or a comment is typed.
    fn write(&mut self, ui: &mut Ui, cx: &mut Cx, a: Area) {
        let Some(b) = self.boards.get_mut(&a) else { return };
        let Open::Text(f) = &b.ed.ui else {
            b.writing = None;
            return;
        };
        let many = matches!(f.target, RenameTarget::Comment(_));
        let (title, at) = (f.title.clone(), b.pos(v(f.rect[0], f.rect[1])));
        let mut s = b.writing.take().unwrap_or_else(|| {
            self.fields += 1;
            f.line.text.clone()
        });
        let p = Pop::long(("write", a, self.fields), if many { "message-square" } else { "type" }, title).at(at.x, at.y).wide(300.0).show(ui.ctx(), |ui| {
            let w = ui.available_width();
            let f = Field::new(&mut s).wide(w).first();
            if many { f.lines(3).enter_ends().show(ui).entered } else { f.show(ui).entered }
        });
        match p.ended {
            Some(Ended::Left) => b.ed.written_as(None),
            None if !p.inner => b.writing = Some(s),
            _ => b.ed.written_as(Some(&s)),
        }
        b.effects(cx, a);
        if b.writing.is_none() {
            ui.ctx().request_repaint();
        }
    }

    /// A drawdoo, or the space that it is in, gets another name. Where it is open, it goes on under that one.
    fn rename(&mut self, cx: &mut Cx, area: Area, id: &str, space: bool, to: &str) {
        let (was, from) = (Path::new(id), Path::new(id).parent().unwrap_or(Path::new("")).to_path_buf());
        let b = self.boards.values_mut().find(|b| b.ed.doc.on_disk && if space { b.store.idek == from } else { b.store.path_of(&b.ed.doc.name) == was });
        let done = match b {
            Some(b) => b.rename(space, to).map(|n| (n, b.store.path_of(&b.ed.doc.name))),
            None => Store::new(self.folder.clone()).and_then(|mut s| {
                let (doc, _) = s.load(was)?;
                let n = if space { s.rename_idek(to)? } else { s.rename(&doc, to)? };
                let p = s.path_of(if space { &doc.name } else { &n });
                Ok((n, p))
            }),
        };
        let (now, path) = match done {
            Ok(n) => n,
            Err(e) => return cx.toast("triangle-alert", format!("It could not be renamed. {e}")),
        };
        if let Some(why) = why_other(to, &now) {
            cx.toast("info", why);
        }
        self.boards.iter_mut().for_each(|(a, b)| b.follow(cx, *a));
        self.free.tell(free::cmd::RENAMED);
        // The list has it at once. The folders are read again all the same.
        let folder = path.parent().unwrap_or(Path::new(""));
        for i in &mut self.all {
            let p = PathBuf::from(&i.id);
            let to = if space && p.parent() == Some(&from) { folder.join(p.file_name().unwrap_or_default()) } else if !space && p == was { path.clone() } else { continue };
            if space { *i = i.clone().info("space", json!(now)) } else { i.title.clone_from(&now) }
            i.id = to.to_string_lossy().into();
            *i = i.clone().picture(i.id.clone());
        }
        self.list.borrow_mut().set(self.all.clone());
        (self.read, self.reading) = (None, None);
        self.ex.pick(area, &path.to_string_lossy());
    }

    /// Where the name of a space is typed.
    fn name_space(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some((_, id, mut s, mut fresh)) = self.naming.take_if(|n| n.0 == area) else { return };
        let mut entered = false;
        let p = Pop::long(("space-name", area), "folder-pen", "Rename the Space").wide(300.0).confirm(Some("Rename")).show(ui.ctx(), |ui| {
            let w = ui.available_width();
            let f = Field::new(&mut s).faint("Name").wide(w).focus(fresh).show(ui);
            fresh &= !f.has_focus();
            entered = f.entered;
        });
        match p.ended {
            Some(Ended::Left) => {}
            None if !entered => self.naming = Some((area, id, s, fresh)),
            _ => self.rename(cx, area, &id, true, &s),
        }
    }

    fn new_board(&mut self, cx: &mut Cx, from: Option<Area>, space: Option<String>) {
        let state = space.map_or(json!({}), |s| json!({"space": s, "new": true}));
        cx.open("board", How::Tab, from, state);
    }

    /// A command for free mode, which is started first if it isn't there.
    pub fn free(&mut self, cx: &mut Cx, what: usize) {
        if let Err(e) = self.free.run(what, cx, &self.folder) {
            cx.toast("triangle-alert", e);
        }
    }

    /// From the screen to a canvas, and back. `file`: that one comes over the screen. `from`: the area that wants that.
    fn canvas(&mut self, cx: &mut Cx, file: Option<PathBuf>, from: Option<Area>) {
        let free = self.free.state().unwrap_or(0);
        if file.is_none() && free & free::ACTIVE == 0 && self.boards.iter().any(|(a, b)| b.own && !b.still && cx.shown.contains(a)) {
            return cx.toast("info", "This is drawn on the canvas itself. Only what is drawn on a screen there can go over the screen");
        }
        let here = match &file {
            Some(p) => self.boards.iter().find(|(_, b)| b.layer && b.path() == *p).map(|x| *x.0),
            None if free & free::ACTIVE != 0 => None,
            None => {
                let on = |still: bool| self.boards.iter().find(|(a, b)| b.layer && !b.own && b.still == still && cx.shown.contains(a)).map(|x| *x.0);
                // What is seen over the screen comes before one that nobody draws on.
                let seen = free & (free::VISIBLE | free::OBJECTS) == free::VISIBLE | free::OBJECTS;
                on(false).or_else(|| on(true).filter(|_| !seen))
            }
        };
        let Some(file) = file.or_else(|| here.map(|a| self.boards[&a].path())) else { return self.free(cx, free::cmd::CANVAS) };
        if let Some((a, b)) = here.and_then(|a| Some((a, self.boards.get_mut(&a)?))) {
            // All of it is in the file before that is read again.
            b.ed.cancel_all();
            b.ed.settle();
            b.keep(cx, a, true);
        }
        if let Err(e) = self.free.open(file, cx, &self.folder) {
            return cx.toast("triangle-alert", e);
        }
        if let Some(a) = here {
            cx.say(Say::Close(a));
        }
        // What was behind the window is what is drawn over.
        if let Some(a) = from.or(here) {
            cx.run("", "minimize", json!({ "from": a }));
        }
    }

    /// The boards in windows. What free mode draws isn't one of them.
    fn own_boards(&mut self) -> impl Iterator<Item = (&Area, &mut Board)> {
        let free = self.free.area;
        self.boards.iter_mut().filter(move |(a, _)| Some(**a) != free)
    }

    /// The contexts that hold now, and what the tips bar says of it.
    fn holds(&mut self, cx: &mut Cx) {
        let over = self.free.area.filter(|a| cx.shown.contains(a));
        let drawing = self.drawing;
        let Some(b) = over.or(self.last).and_then(|a| self.boards.get_mut(&a)) else { return cx.tips_bar(Default::default()) };
        if over.is_some() {
            // The tips bar there is told with everything else: see `Free::hear`.
            cx.context("mode/free");
        } else {
            cx.tips_bar(if drawing { bar(&mut b.ed) } else { Default::default() });
            cx.context(if b.layer { "mode/canvas" } else { "mode/board" });
        }
        let e = &b.ed;
        if e.creating() {
            cx.context("drawing");
        } else if e.busy() || e.is_changing() {
            cx.context("changing");
        }
        if e.batch.is_some() {
            cx.context("circle");
        }
        if !e.selected().is_empty() {
            cx.context(&format!("selected/{}", e.selected().len()));
        }
        cx.context(match e.hint {
            Some(drawdoo_edit::editor::Hint::Extremity(_)) => "over/end",
            Some(drawdoo_edit::editor::Hint::Curve(_)) => "over/curve",
            _ if e.hovers() => "over/point",
            _ => "over/nothing",
        });
    }
}

impl App for Drawdoo {
    fn manifest(&self) -> Manifest {
        let s = |n: &str, t: &str, i: &str, a: &str| Section::new(n, t, i, a);
        let sections = vec![
            s("draw", "Draw", "pencil", "What is drawn where nothing is under the pointer"),
            s("points", "Select", "square-dashed", "Points, and the circle that acts on them"),
            s("edit", "Edit", "scissors", "What is done with what is selected"),
            s("shape", "Shape", "spline", "Curvature, roundness, thickness, size and turn"),
            s("color", "Color", "droplet", "Of lines and of insides"),
            s("handles", "Handles and Corners", "spline-pointer", "The arms of points, and rounded corners"),
            s("object", "Object", "shapes", "Settings of the active object"),
            s("objects", "Objects", "layers", "All that is drawn, the topmost first").fills(),
            s("drawdoo", "Drawdoo", "pencil-ruler", "The drawdoo and its space, and free mode"),
            s("show", "Show", "eye", "What is shown besides the lines"),
            s("magnifier", "Magnifier", "search", "What is under the pointer, larger"),
            s("new-objects", "New Objects", "sparkles", "Where they take their settings from"),
            s("recordings", "Recordings", "circle-dot", "What of Drawdoo and Mindoo shows in recordings of the screen, in snips, and in the magnifier"),
            s("pointer", "Pointer", "crosshair", "What is under it"),
        ];
        let c = |name: &str, title: &str, icon: &str, keys: &[&str]| Command::new(name, title, icon, keys).group("Drawdoo");
        let mut commands = acts::commands();
        commands.extend([
            c("new", "New drawdoo", "plus", &["Ctrl+N"]).about("In a space of its own"),
            c("new-here", "New drawdoo in this space", "file-plus", &["Ctrl+Shift+N"]).area("board"),
            c("color", "Color", "droplet", &["4"]).area("board").about("Shows its panel"),
            c("new-objects", "New Objects", "sparkles", &["F4"]).area("board").about("Shows its panel"),
            c("recordings", "Recordings", "circle-dot", &["F6"]).about("What of Drawdoo and Mindoo shows in recordings of the screen"),
            c("free", "Free mode: on or off", "monitor", &["CapsLock+F"]).everywhere().about("Draws over the whole screen"),
            c("free-new", "Free mode: new drawdoo", "file-plus", &["CapsLock+G"]).everywhere().about("An empty one, over the whole screen"),
            c("free-screen", "Free mode: the screen as a picture", "camera", &["CapsLock+D"]).everywhere().about("The screen stands still, to be drawn on"),
            c("free-hide", "Free mode: hide what is drawn", "eye-off", &[]),
            // The two of them have CapsLock+H, when it is pressed and when it is let go: assets/hotkeys/Drawdoo.ukeys.
            c("free-peek", "Free mode: hide or show", "eye", &[]).about("What is drawn. While free mode is on, it is only hidden until the key is let go"),
            c("free-peek-end", "Free mode: show again", "eye", &[]),
            c("canvas", "Free mode: on a canvas, and back", "shapes", &["CapsLock+Tab"]).everywhere().about("What is drawn over the screen goes on on a canvas of Idex, where there is room around the screen"),
            // While somebody draws on a canvas, CapsLock+F is for this: the same file.
            c("leave", "Stop drawing on the canvas", "log-out", &[]).when("mode/canvas").about("Its boxes can be used again. Esc does the same"),
            c("free-help", "Free mode: its cheat sheet", "keyboard", &[]).about("Esc+Alt, while free mode is on"),
            c("snip", "Snip", "crop", &["LWin+RMouse"]).everywhere().about("Cuts a piece out of the screen, and leaves it there"),
        ]);
        // What the board does itself with its keys. A button that has one of them shows it too.
        let own = acts::ACTS.iter().filter(|a| a.keys.is_empty() && !a.hot.is_empty()).map(|a| (a.group, a.key(), a.title, a.about));
        let takes = drawdoo_edit::keys::TAKEN.iter().map(|t| (t.group, t.keys, t.does, t.about, if t.free { "over-screen" } else { "board" })).chain(own.map(|(g, k, d, a)| (g, k, d, a, "board")));
        let takes = takes.map(|(g, k, d, a, area)| Taken { group: g.into(), keys: k.into(), does: d.into(), about: a.into(), area: area.into() }).collect();
        let contexts = vec![
            Context::new("drawdoo:on", "Free mode is on", ""),
            Context::new("drawdoo:over-screen", "What is used belongs to free mode", "A panel over the screen, or the cheat sheet there"),
            Context::new("drawdoo:mode", "How Drawdoo draws", "Its value is free, canvas or board"),
            Context::new("drawdoo:over", "What the pointer is on", "Its value is point, end, curve or nothing"),
            Context::new("drawdoo:drawing", "Something new is being drawn", ""),
            Context::new("drawdoo:changing", "Something is being changed", ""),
            Context::new("drawdoo:circle", "The circle is on", ""),
            Context::new("drawdoo:selected", "Points are selected", "Its value is how many"),
            Context::new("drawdoo:snipping", "A snip is being cut out", ""),
        ];
        let mut explore = umodo_sdk::explore::area("explore", "Explore", "pencil", "Everything that was drawn", &[], &[]).up();
        for p in explore.panels.iter_mut().filter(|p| p.edge == Edge::Left) {
            *p = std::mem::take(p).closed();
        }
        // Umodo's windows have a setting of their own for the tips bar, and over the screen nothing is zoomed.
        for c in &mut commands {
            match &*c.name {
                "show-all" | "zoom-one" => c.when.push("mode/board".into()),
                "tips" => c.when.push("over-screen".into()),
                _ => {}
            }
        }
        Manifest {
            areas: vec![
                explore,
                AreaKind::new("board", "Board", "pencil", "Where a drawdoo is drawn")
                    .panel(Panel::at(Edge::Left).with(Division::new(224.0, &["draw", "points", "edit"])))
                    .panel(Panel::at(Edge::Right).with(Division::new(300.0, &["shape", "color", "handles"]).inactive(&["object", "objects"])))
                    .panel(Panel::at(Edge::Top).with(Division::new(74.0, &["drawdoo", "show"]).inactive(&["magnifier"])))
                    .panel(Panel::at(Edge::Bottom).with(Division::new(168.0, &["new-objects", "pointer"]).inactive(&["recordings"])).closed()),
                AreaKind::new("recordings", "Recordings", "circle-dot", "What of Drawdoo and Mindoo shows in recordings of the screen").hidden().sized(500.0, 240.0),
            ],
            sections,
            commands,
            contexts,
            settings: vec![Setting::new("Free mode", "free-ready", "Ready at once", "It starts with Umodo, so that its hotkeys don't have to wait for it. Pictures that were left on the screen are there again", SetBy::Switch, true)],
            many_keys: true,
            takes,
            tips: vec![
                "Press on the empty board: a line begins. The wheel bends it, and a click ends it.".into(),
                "Q draws by hand, S a square, D a rectangle, Z an arrow.".into(),
                "The green dot adds a point to a curve, the blue one makes the line longer.".into(),
                "Hold 1, 2 or 3 and move up or down: curvature, roundness, thickness of what is selected.".into(),
            ],
            ..Manifest::new("drawdoo", "Drawdoo", "pencil", 265.0, "Drawing by hand, with curves that stay editable")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        let of = |n: &str| cx.call("folder", json!({"of": n})).ok().and_then(|v| v.as_str().map(PathBuf::from));
        self.folder = of("drawdoos").unwrap_or_else(|| cx.own().join("drawdoos"));
        self.get_ready(cx);
        self.free.listen(cx);
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        if kind == "board" && state["free"] == true {
            // Nothing is ever drawn with what it has itself.
            match Board::open(&self.folder, &json!({ "space": self.folder, "new": true }), cx.now().at / 1000) {
                Ok(b) => drop(self.boards.insert(a, b)),
                Err(e) => cx.toast("triangle-alert", e),
            }
            return self.free.opened(cx, a);
        }
        if kind == "board" {
            // A layer that only has another name now goes on as it is.
            if let Some(b) = self.boards.get_mut(&a) {
                b.keep(cx, a, true);
                if b.layer && state["layer"] == true && b.is_at(&state["path"]) {
                    return;
                }
            }
            match Board::open(&self.folder, state, cx.now().at / 1000) {
                Ok(b) => drop(self.boards.insert(a, b)),
                Err(e) => cx.toast("triangle-alert", e),
            }
            return;
        }
        self.ex.open(cx, a, kind);
    }

    fn close(&mut self, cx: &mut Cx, a: Area) {
        if self.free.area == Some(a) {
            self.free.give_back(&mut self.boards);
            self.boards.remove(&a);
            self.free.area = None;
        } else if let Some(mut b) = self.boards.remove(&a) {
            b.close(cx, a);
        }
        self.ex.close(a);
    }

    fn save(&self, a: Area) -> Value {
        if self.free.area == Some(a) {
            return json!({ "free": true });
        }
        self.boards.get(&a).map_or(Value::Null, Board::state)
    }

    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        let state = self.free.state();
        if state.is_some_and(|s| s & free::ACTIVE != 0) {
            cx.context("on");
        }
        if !free::there() || self.free.tells() {
            return None;
        }
        // One that came with another Umodo may still be on its way out.
        if self.ready.is_some_and(|t| Instant::now() > t) {
            self.ready = None;
        }
        if state.is_none() && self.ready.is_some() && self.tried.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            self.tried = Some(Instant::now());
            self.began = self.tried;
            self.free.start(cx, &self.folder);
        }
        Some(0.3)
    }

    /// Free mode needs the app while it is to be ready, and while something of it is on the screen.
    fn meanwhile(&mut self, _: &mut Cx) -> Option<Meanwhile> {
        let state = self.free.state().filter(|_| self.free.tells()).unwrap_or(0);
        let seen = free::VISIBLE | free::OBJECTS;
        Some(Meanwhile { busy: self.stays || state & free::ACTIVE != 0 || state & seen == seen, ..Meanwhile::default() })
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        match name {
            "settings" => self.get_ready(cx),
            "free" => {
                // Broken off, it comes again, unless it never gets far.
                if !self.free.hear(cx) && self.began.is_some_and(|t| t.elapsed() > Duration::from_secs(30)) {
                    self.ready = Some(Instant::now() + Duration::from_secs(10));
                }
                let goes = self.free.goes.take();
                // A board may show what was drawn there.
                if std::mem::take(&mut self.free.saved) || goes.is_some() {
                    let new = self.own_boards().fold(false, |new, (_, b)| b.take_in(true) || new);
                    if new {
                        cx.waker.wake();
                    }
                }
                if let Some(p) = goes {
                    cx.run("idex", "draw-on", json!({ "path": p }));
                }
            }
            "over" => self.free.told(with),
            // The × of the tips bar.
            "over-tips" => {
                if self.free.borrow(&mut self.boards)
                    && let Some(b) = self.free.area.and_then(|a| self.boards.get_mut(&a))
                {
                    b.ed.set_tips(*with == true);
                    b.ed.toast("The tips bar is hidden. \"Tips bar\" in the panel at the top brings it back, or F3", 5000);
                }
                self.free.give_back(&mut self.boards);
            }
            _ => {}
        }
    }

    fn tick(&mut self, cx: &mut Cx) {
        // Over the screen, the panels work on what free mode draws, as long as this picture takes.
        let over = self.free.area.filter(|a| cx.shown.contains(a));
        if over.is_some() {
            self.free.borrow(&mut self.boards);
        }
        for (a, b) in self.own_boards() {
            b.keep(cx, *a, false);
            b.take_in(false);
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let a = v.area;
        if v.kind == "recordings" {
            ui.hold("recordings", Scroll::default().both(true), recordings::show);
            return;
        }
        if v.is_main() && v.focus {
            self.drawing = self.boards.contains_key(&a);
        }
        if self.boards.contains_key(&a) || v.kind == "board" {
            return if v.is_main() { self.board(ui, cx, v) } else { self.panel(ui, cx, a, v.section()) };
        }
        self.look(ui, cx);
        self.ex.view(ui, v);
        for (area, d) in self.ex.did() {
            match d {
                Did::Open(i, how) => cx.open("board", how, Some(area), json!({"path": i.id})),
                Did::Act(n, _) if n == "new" => self.new_board(cx, Some(area), None),
                Did::Act(n, l) if n == "rename-space" => self.naming = l.first().map(|i| (area, i.id.clone(), i.text("space").to_string(), true)),
                Did::Set(ids, info, v) if matches!(&*info, "title" | "space") => {
                    // Several with one space: it is renamed once.
                    let space = info == "space";
                    let mut done = vec![];
                    for id in ids {
                        let folder = Path::new(&id).parent().map(Path::to_path_buf);
                        if !space || !done.contains(&folder) {
                            self.rename(cx, area, &id, space, v.as_str().unwrap_or(""));
                            done.push(folder);
                        }
                    }
                }
                Did::Act(n, l) if n == "delete" => {
                    for i in &l {
                        for p in [i.id.clone(), format!("{}.tcore", i.id)] {
                            if Path::new(&p).exists() && let Err(e) = cx.call("trash", json!({"path": p})) {
                                cx.toast("triangle-alert", e);
                            }
                        }
                    }
                    self.read = None;
                }
                _ => {}
            }
        }
        if v.is_main() {
            self.name_space(ui, cx, a);
        }
    }

    fn drawn(&mut self, cx: &mut Cx) {
        self.holds(cx);
        self.free.give_back(&mut self.boards);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let at = r.area.filter(|a| self.boards.contains_key(a)).or(self.last.filter(|a| self.boards.contains_key(a))).or(self.free.area);
        let over = at.is_some() && at == self.free.area;
        match r.command.as_str() {
            "new" | "new-here" if over => self.free(cx, free::cmd::NEW),
            "new" => self.new_board(cx, r.area, None),
            "new-here" => {
                let s = at.and_then(|a| self.boards.get(&a)).map(|b| b.store.idek.to_string_lossy().to_string());
                self.new_board(cx, r.area, s);
            }
            "free" => self.free(cx, free::cmd::TOGGLE),
            "free-new" => self.free(cx, free::cmd::NEW),
            "free-hide" => self.free(cx, free::cmd::HIDE),
            "free-peek" => self.free(cx, free::cmd::PEEK),
            "free-peek-end" => self.free(cx, free::cmd::PEEK_END),
            "free-help" => self.free(cx, free::cmd::CHEAT_SHEET),
            "free-screen" => self.free(cx, free::cmd::SCREEN),
            "snip" => self.free(cx, free::cmd::SNIP),
            "canvas" => {
                let file = Some(r.args.text("path")).filter(|p| !p.is_empty()).map(PathBuf::from);
                self.canvas(cx, file, r.args.get("from").as_u64());
            }
            "leave" => {
                let on = at.filter(|a| self.boards[a].layer).or_else(|| self.boards.iter().find(|(a, b)| b.layer && !b.still && cx.shown.contains(a)).map(|x| *x.0));
                if let Some(a) = on {
                    cx.say(Say::Close(a));
                }
            }
            // Without a board, as from Mindoo, it comes in a window of its own.
            "recordings" if at.is_none() => cx.open("recordings", How::PopUp, None, Value::Null),
            n @ ("color" | "new-objects" | "recordings") => {
                let Some(area) = at else { return false };
                cx.say(Say::Section { area, name: n.into(), show: None });
            }
            // Over the screen, nothing is zoomed.
            n @ ("show-all" | "zoom-one") => {
                if let Some(b) = at.filter(|_| !over).and_then(|a| self.boards.get_mut(&a)).filter(|b| !b.layer) {
                    if n == "show-all" { b.show_all(false) } else { b.zoom_to(1.0) }
                }
            }
            n if acts::ACTS.iter().any(|a| a.name == n) || n.starts_with("align-") || n.starts_with("mirror-") => {
                if over && !self.free.borrow(&mut self.boards) {
                    return true;
                }
                let Some(b) = at.and_then(|a| self.boards.get_mut(&a)) else { return false };
                b.ed.act(n);
                // Free mode does what that wants itself.
                if !over {
                    b.effects(cx, at.unwrap_or_default());
                }
                self.free.give_back(&mut self.boards);
            }
            _ => return false,
        }
        true
    }
}
