//! What is drawn over the screen goes on on a canvas of Idex, where there is room around the screen, and comes back. Nothing moves
//! by it, and nothing gets lost. Here, a thread of the test is free mode.

use draw_core::file::Open;
use draw_core::model::{Doc, Kind, Monitor, Object, On, Point, Space};
use drawdoo_edit::editor::{Config, Editor};
use drawdoo_edit::lend::{Borrower, Lender, pair};
use drawdoo_edit::ops::{Change, Op};
use drawdoo_edit::store::Store;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use umodo_drawdoo::free::{ACTIVE, OBJECTS, VISIBLE, cmd};
use umodo_try::umodo_host::ToApp;
use umodo_try::umodo_shell::shell::Ask;
use umodo_try::{Quiet, World, rest, run, shot, until};

type Job = Box<dyn FnOnce(&mut Free) + Send>;

/// Free mode, as far as its files go.
struct Free {
    ed: Editor,
    store: Store,
    lender: Lender,
    on: bool,
}

impl Free {
    fn say(&mut self) {
        let (on, some) = (self.on, !self.ed.doc.objects.is_empty());
        self.lender.say(|n| n.state = Some(if on { ACTIVE | VISIBLE } else { 0 } | if some { OBJECTS } else { 0 }));
    }

    fn flush(&mut self) {
        if self.store.start(&self.ed.doc, &self.ed.history, || ()) {
            let d = self.store.finish(true).unwrap();
            assert!(d.saved.unwrap().is_none(), "nobody else has it");
            (self.ed.doc.name, self.ed.doc.on_disk, self.ed.history.flushed) = (d.name, true, d.steps);
        }
    }

    fn does(&mut self, c: usize) {
        match c {
            cmd::CANVAS => {
                self.on = false;
                self.flush();
                let p = self.store.make(&mut self.ed.doc).unwrap();
                self.say();
                self.lender.say(|n| n.goes = Some(p));
            }
            cmd::OPEN => {
                let p = self.lender.opens().unwrap();
                self.flush();
                let (doc, ops) = self.store.load(&p).unwrap();
                self.ed.replace_doc(doc, ops);
                self.on = true;
                self.say();
            }
            c => panic!("nobody asks for {c}"),
        }
    }

    /// Draws a line.
    fn draw(&mut self, name: &str, all: &[(f64, f64)]) {
        let d = &mut self.ed.doc;
        let mut o = Object::new(d.ids.object(), Kind::Line, 1_800_000_000);
        o.name = name.into();
        o.points = all.iter().map(|(x, y)| Point::new(d.ids.point(), *x, *y, 5.0, 0.0, 1_800_000_000)).collect();
        let change = Change { id: o.id, before: None, after: Some(o.clone()) };
        d.objects.push(o);
        self.ed.history.push(d, Op { t: 1_800_000_000, action: "drew".into(), changes: vec![change], ..Op::default() });
        self.say();
    }
}

static BORROWER: Mutex<Option<Borrower>> = Mutex::new(None);

fn free(folder: PathBuf, lender: Lender) -> Sender<Job> {
    let (to, get): (_, Receiver<Job>) = channel();
    std::thread::spawn(move || {
        let mut store = Store::new(folder).unwrap();
        store.new_idek();
        let m = |rect, primary| Monitor { rect, work: rect, scale: 1.0, primary };
        let space = Space { on: On::Screen, desktop: [-1280, 0, 1920, 1080], monitors: vec![m([-1280, 0, 0, 1024], false), m([0, 0, 1920, 1080], true)] };
        let doc = store.new_doc(1_800_000_000, space);
        let mut free = Free { ed: Editor::new(doc, vec![], Config::default()), store, lender, on: true };
        free.say();
        loop {
            match get.recv_timeout(Duration::from_millis(1)) {
                Ok(f) => f(&mut free),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break free.lender.end(),
                Err(_) => {}
            }
            for c in free.lender.commands() {
                free.does(c);
            }
        }
    });
    to
}

fn of<T: Send + 'static>(to: &Sender<Job>, f: impl FnOnce(&mut Free) -> T + Send + 'static) -> T {
    let (tell, get) = channel();
    to.send(Box::new(move |o| drop(tell.send(f(o))))).unwrap();
    get.recv_timeout(Duration::from_secs(20)).expect("free mode answers")
}

/// What is drawn, as it can be compared.
fn all(d: &Doc) -> Vec<(String, Vec<[f64; 2]>)> {
    d.objects.iter().map(|o| (o.name.clone(), o.points.iter().map(|p| [p.x, p.y].map(|n| (n * 100.0).round() / 100.0)).collect())).collect()
}

fn read(p: &Path) -> Vec<(String, Vec<[f64; 2]>)> {
    Open::load(p).map(|d| all(&d.1)).unwrap_or_default()
}

/// Whether somebody draws on a canvas here: then the sections that they draw with are there too, with the name of their app.
fn draws(q: &Quiet) -> bool {
    q.says("Free hand") && q.says("Drawdoo")
}

#[test]
fn from_the_screen_to_a_canvas_and_back() {
    umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    let (lender, borrower) = pair();
    *BORROWER.lock().unwrap() = Some(borrower);
    let w = World::with("drawdoo-canvas", vec![|| umodo_drawdoo::beside(BORROWER.lock().unwrap().clone().unwrap())]);
    let folder = w.home.join("your-stuff/Base/Drawdoos");
    let to = free(folder.clone(), lender);
    let mut q = w.window("drawdoo", "explore", json!({}));
    q.size(2400.0, 1400.0);
    q.shell.apps.say("drawdoo", ToApp::Event { name: "begin".into(), with: json!(null) });
    of(&to, |f| f.draw("Here", &[(500.0, 300.0), (800.0, 400.0)]));
    of(&to, |f| f.draw("Beside", &[(-700.0, 300.0), (-400.0, 400.0)]));
    until(&mut q, "free mode is on", |_| w.held("drawdoo:").contains(&"drawdoo:on".to_string()));
    let drawn = of(&to, |f| all(&f.ed.doc));

    // ----- there
    run(&mut q, "drawdoo", "canvas", json!({}));
    until(&mut q, "it is on a canvas", draws);
    rest(&mut q);
    shot(&q, "there");
    let file = of(&to, |f| f.store.path_of(&f.ed.doc.name));
    assert!(!of(&to, |f| f.on) && file.starts_with(&folder) && read(&file) == drawn, "{file:?}");
    until(&mut q, "the keys are for the drawing", |_| w.held("drawdoo:mode").contains(&"drawdoo:mode/canvas".to_string()));
    run(&mut q, "drawdoo", "names", json!({}));
    until(&mut q, "what was drawn is there, also on the other monitor", |q| q.says("Here"));

    // ----- something is drawn outside of the screen, and inside
    let name = file.file_stem().unwrap().to_string_lossy().into_owned();
    let row = |q: &Quiet| {
        let y = q.need("Free mode").center().y;
        let l = q.stage.texts.iter().filter(|t| t.0 == name).map(|t| t.1).find(|r| (r.center().y - y).abs() < 6.0).expect("its name is above it");
        l.union(q.need("Free mode"))
    };
    let above = row(&q);
    let (a, b) = ((above.center().x - 300.0, above.min.y - 60.0), (above.center().x + 200.0, above.max.y + 340.0));
    q.drag(a, b);
    q.click_at(b.0, b.1);
    rest(&mut q);
    until(&mut q, "it is in the file", |_| read(&file).len() == 3);
    let now = read(&file);
    assert_eq!(now[..2], drawn[..], "the others are as they were");
    let ([x0, y0], [x1, y1]) = (now[2].1[0], now[2].1[1]);
    let z = (b.0 - a.0) as f64 / (x1 - x0);
    assert!(((b.1 - a.1) as f64 / (y1 - y0) - z).abs() < 0.01 && y0 < -20.0 && y1 > 100.0, "{now:?}");
    // The screen on the canvas is where the screen was for free mode.
    let corner = (a.0 as f64 - x0 * z, a.1 as f64 - y0 * z);
    assert!((corner.0 + 960.0 * z - above.center().x as f64).abs() < 24.0, "{corner:?} {z} {above:?}");
    assert!((corner.1 - above.max.y as f64) > 0.0 && (corner.1 - above.max.y as f64) < 24.0, "{corner:?} {z} {above:?}");
    let here = q.need("Here").center();
    let at = ((here.x as f64 - corner.0) / z, (here.y as f64 - corner.1) / z);
    assert!(at.0 > 440.0 && at.0 < 860.0 && at.1 > 240.0 && at.1 < 460.0, "{at:?}");

    // The wheel is the canvas's, unless it has to do with what is drawn.
    q.at(above.center().x, above.max.y + 700.0);
    q.wheel(-200.0);
    rest(&mut q);
    let after = row(&q);
    assert!((after.center().x - above.center().x).abs() > 1.0 || (after.min.y - above.min.y).abs() > 1.0, "it is seen from farther away");

    // ----- and back
    q.asked.clear();
    let all_of_it = read(&file);
    run(&mut q, "drawdoo", "canvas", json!({}));
    until(&mut q, "nobody draws on the canvas any more", |q| !draws(q));
    assert!(of(&to, |f| f.on) && of(&to, |f| all(&f.ed.doc)) == all_of_it);
    assert!(q.asked.iter().any(|a| matches!(a, Ask::Minimize(w) if *w == q.win)), "what was behind Umodo is what is drawn over");
    assert_eq!(read(&file), all_of_it);

    // ----- there again, with more
    of(&to, |f| f.draw("Later", &[(100.0, 900.0), (300.0, 1000.0)]));
    q.asked.clear();
    run(&mut q, "drawdoo", "canvas", json!({}));
    until(&mut q, "it is on the canvas again", |q| draws(q) && q.says("Later"));
    assert!(q.asked.iter().any(|a| matches!(a, Ask::Front(_))), "its window comes back");
    let last = read(&file);
    assert!(last.len() == 4 && last[..3] == all_of_it[..] && last == of(&to, |f| all(&f.ed.doc)));
    // It is the same screen on the same canvas.
    assert_eq!(std::fs::read_to_string(file.with_file_name("_space").join("idex/_.ican")).unwrap().matches("\"screen\"").count(), 1);

    // ----- the button above it does the same, and Esc only ends the drawing
    q.click("Free mode");
    until(&mut q, "back once more", |q| !draws(q));
    assert!(of(&to, |f| f.on) && of(&to, |f| all(&f.ed.doc)) == last);
    of(&to, |f| {
        f.on = false;
        f.say();
    });
    q.click("Draw");
    until(&mut q, "drawn on again", draws);
    q.at(above.center().x, above.max.y + 700.0);
    q.hot("Escape");
    until(&mut q, "no more", |q| !draws(q));
    assert!(!of(&to, |f| f.on) && q.says(&name) && read(&file) == last);

    // ----- what is drawn on a canvas itself lies among its boxes, in a file of the canvas
    let root = w.core.home.spaces().join("Notes");
    std::fs::create_dir_all(root.join("_space/idex")).unwrap();
    std::fs::write(root.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"n0tes0000001\"}\n").unwrap();
    std::fs::write(root.join("_space/idex/_.ican"), json!({"umodo": "ican/1", "things": [{"box": "Words.boxy", "at": [300, 200], "size": [400, 0], "placed": true}]}).to_string()).unwrap();
    std::fs::write(root.join("Words.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Words\"}\n{\"text\":\"Something to read\"}\n").unwrap();
    let own = root.join("_space/idex/_.draw");
    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    q.size(2400.0, 1400.0);
    until(&mut q, "a canvas", |q| q.says("Something to read"));
    rest(&mut q);
    let words = q.need("Something to read").min;
    run(&mut q, "idex", "draw", json!({}));
    until(&mut q, "somebody draws on it", draws);
    assert!(!own.exists());
    let (a, b) = ((words.x - 40.0, words.y + 200.0), (words.x + 260.0, words.y + 320.0));
    q.drag(a, b);
    q.click_at(b.0, b.1);
    rest(&mut q);
    until(&mut q, "it is in the canvas's file", |_| read(&own).len() == 1);
    shot(&q, "canvas-itself-drawn");
    let line = read(&own)[0].1.clone();
    assert!((line[1][0] - line[0][0] - 300.0).abs() < 1.0 && (line[1][1] - line[0][1] - 120.0).abs() < 1.0, "in the units of the canvas: {line:?}");
    // The place of the words on the canvas: their box is at 300, 200.
    assert!((line[0][0] - 300.0).abs() < 60.0 && (line[0][1] - 440.0).abs() < 60.0, "{line:?}");
    assert!(!root.join("_space/idex/_space").exists(), "it makes no space of its own");
    run(&mut q, "drawdoo", "canvas", json!({}));
    assert!(draws(&q) && !of(&to, |f| f.on), "only a screen can go over the screen");
    run(&mut q, "drawdoo", "leave", json!({}));
    until(&mut q, "its boxes can be used again", |q| !draws(q));
    assert_eq!(read(&own)[0].1, line);

    // ----- the app stays while free mode is on, also without a window, and as long as something of it is on the screen
    of(&to, |f| {
        f.on = true;
        f.say();
    });
    until(&mut q, "free mode is on once more", |_| w.held("drawdoo:").contains(&"drawdoo:on".to_string()));
    w.away(&mut q);
    let stays = |q: &mut Quiet| {
        for _ in 0..4 {
            w.second(q);
        }
        q.shell.apps.running.contains_key("drawdoo")
    };
    assert!(stays(&mut q));
    of(&to, |f| f.lender.say(|n| (n.on, n.state) = (None, Some(VISIBLE | OBJECTS))));
    until(&mut q, "it is off", |_| !w.held("drawdoo:").contains(&"drawdoo:on".to_string()));
    assert!(stays(&mut q));
    of(&to, |f| f.lender.say(|n| n.state = Some(VISIBLE)));
    w.ends(&mut q, "drawdoo");
}

#[test]
fn a_layer_without_a_file_gets_one() {
    // Only the board: the canvas around it is the one of the other test.
    let d = std::env::temp_dir().join(format!("drawdoo-layer-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("Plan.draw");
    let mut b = umodo_drawdoo::board::Board::open(&d, &json!({"path": p, "layer": true}), 1_800_000_000_000).unwrap();
    assert!(b.state() == json!({"path": p, "layer": true}) && b.ed.doc.space.on == On::Screen && !p.exists());
    assert!(b.is_at(&json!(p)) && !b.is_at(&json!(d.join("Other.draw"))));
    b.ed.cancel_all();
    std::fs::remove_dir_all(&d).unwrap();
}
