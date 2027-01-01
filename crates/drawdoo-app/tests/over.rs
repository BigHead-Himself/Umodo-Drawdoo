//! The panels over the screen: Umodo shows them, and they work on what free mode lends the app for the time of a picture. Here,
//! a thread of the test is free mode.

use drawdoo_edit::editor::{Btn, Config, Editor, Input, vk};
use drawdoo_edit::geom::v;
use drawdoo_edit::lend::{Did, Lender, Loan, Screen, pair};
use drawdoo_edit::model::Space;
use drawdoo_edit::store::Store;
use drawdoo_edit::tools::Tools;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_drawdoo::free::cmd;
use umodo_sdk::{Area, Hello};
use umodo_try::umodo_host::{NoServices, ToApp};
use umodo_try::umodo_shell::Desk;
use umodo_try::{Quiet, umodo_thin};

/// It remembers what it is told to.
#[derive(Default)]
struct Keeps(Mutex<BTreeMap<String, Value>>);

impl Desk for Keeps {
    fn run(&self, what: &str, _: &Value, _: Option<Area>) -> Result<Value, String> {
        Err(what.into())
    }
    fn remember(&self, what: &str, value: &Value) {
        self.0.lock().unwrap().insert(what.into(), value.clone());
    }
    fn remembered(&self, what: &str) -> Value {
        self.0.lock().unwrap().get(what).cloned().unwrap_or_default()
    }
}

type Job = Box<dyn FnOnce(&mut Own) + Send>;

/// What free mode has.
struct Own {
    loan: Option<Loan>,
    lender: Lender,
    with: Vec<u16>,
    /// How often it was lent, and what the app wanted done.
    lent: usize,
    wants: Vec<usize>,
}

impl Own {
    fn ed(&mut self) -> &mut Editor {
        &mut self.loan.as_mut().unwrap().ed
    }

    /// As free mode says it, once it has drawn.
    fn changed(&mut self) {
        self.ed().prepare();
        self.lender.say(|n| n.changed = true);
    }

    /// Two clicks on the drawing, as the panels want the left button to be.
    fn draw(&mut self, from: (f64, f64), to: (f64, f64)) {
        for (x, y) in [from, to] {
            let Loan { ed, tools, .. } = self.loan.as_mut().unwrap();
            ed.input(Input::Move { x, y });
            for down in [true, false] {
                if ed.busy() || !tools.press(ed, &mut self.with, down) {
                    ed.input(Input::Button { b: Btn::L, down });
                }
            }
        }
        self.changed();
    }
}

struct Free {
    q: Quiet,
    to: Sender<Job>,
    folder: PathBuf,
}

const AT: [i32; 4] = [0, 0, 1920, 1000];

impl Free {
    fn new(name: &str) -> Free {
        umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("drawdoo-over-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (lender, borrower) = pair();
        let (to, get): (_, Receiver<Job>) = channel();
        let f = folder.clone();
        std::thread::spawn(move || {
            let mut store = Store::new(f).unwrap();
            let doc = store.new_doc(1_800_000_000, Space::default());
            let mut ed = Editor::new(doc, vec![], Config::default());
            let s = AT.map(f64::from);
            (ed.screens, ed.desktop) = (vec![s], s);
            ed.set_screen(s, s, 1.0);
            let mut own = Own { loan: Some(Loan { ed, store, tools: Tools { circle: vk::A, ..Default::default() }, pick: None }), lender, with: vec![], lent: 0, wants: vec![] };
            loop {
                match get.recv_timeout(Duration::from_millis(1)) {
                    Ok(f) => f(&mut own),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break own.lender.end(),
                    Err(_) => {}
                }
                own.wants.extend(own.lender.commands());
                if own.lender.asked() {
                    let l = own.loan.take().unwrap();
                    own.loan = Some(own.lender.serve(l, || ()).expect("it comes back"));
                    own.lent += 1;
                }
            }
        });
        let hello = Hello { folder: folder.display().to_string(), own: folder.display().to_string(), ..Default::default() };
        let mut q = Quiet::new(1920.0, 1000.0, hello, Arc::new(Keeps::default()));
        let start = move |bell| {
            let b = borrower.clone();
            Ok(umodo_thin::run("drawdoo", move || umodo_drawdoo::beside(b), Arc::new(NoServices), bell))
        };
        q.shell.install(umodo_thin::whole(umodo_drawdoo::app().manifest()), Arc::new(start));
        // It runs from the start, as in Umodo, without a window of its own.
        q.shell.apps.say("drawdoo", ToApp::Event { name: "begin".into(), with: Value::Null });
        let mut f = Free { q, to, folder };
        f.turn(true);
        f.until(|f| f.q.says("HOTKEYS"));
        f.q.at(960.0, 500.0);
        f
    }

    fn turn(&mut self, on: bool) {
        self.own(move |o| o.lender.say(|n| (n.on, n.state) = (on.then_some(Screen { at: AT, scale: 1.0, tips: true, ..Default::default() }), Some(3))));
    }

    /// Something happens in free mode, and the windows have shown it.
    fn own<T: Send + 'static>(&mut self, f: impl FnOnce(&mut Own) -> T + Send + 'static) -> T {
        let (tell, get) = channel();
        self.to.send(Box::new(move |o| drop(tell.send(f(o))))).unwrap();
        let r = get.recv_timeout(Duration::from_secs(20)).expect("free mode answers");
        self.settle();
        r
    }

    fn settle(&mut self) {
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(5));
            self.q.shell.before(&self.q.stage.ctx);
            self.q.shell.tell_over();
            let all = std::mem::take(&mut self.q.shell.over_input);
            for e in all.into_iter().flat_map(|(_, e)| e) {
                self.q.stage.event(e);
            }
            if let Some(w) = self.q.shell.windows.iter().map(|w| w.id).find(|w| self.q.shell.is_over(*w).is_some()) {
                self.q.win = self.q.shell.over_popup(w).unwrap_or(w);
                self.q.settle();
            }
        }
    }

    fn until(&mut self, is: impl Fn(&mut Free) -> bool) {
        let end = Instant::now() + Duration::from_secs(8);
        while !is(self) {
            assert!(Instant::now() < end, "it never came to that: {:?}", self.q.stage.texts);
            self.settle();
        }
    }

    fn click(&mut self, text: &str) {
        self.q.click(text);
        self.settle();
    }

    fn click_at(&mut self, x: f32, y: f32) {
        self.q.click_at(x, y);
        self.settle();
    }

    fn input(&mut self, all: impl IntoIterator<Item = Input> + Send + 'static) {
        self.own(|o| {
            all.into_iter().for_each(|i| o.ed().input(i));
            o.changed();
        });
    }
}

impl Drop for Free {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn the_panels_work_on_what_is_drawn() {
    let mut f = Free::new("work");
    assert!(!f.q.says("Free hand"), "every panel is closed at first");
    // The handle of the panel at the left.
    f.click_at(2.0, 489.0);
    assert!(f.q.says("Free hand") && f.q.says("Rectangle") && f.q.says("Picture of the screen"));
    f.click("Arrow");
    f.own(|o| o.draw((500.0, 300.0), (800.0, 400.0)));
    let arrow = f.own(|o| (o.ed().doc.objects.len(), o.ed().doc.objects.first().unwrap().clone())).1;
    assert!(arrow.arrow, "{}", arrow.name);
    // The panel at the right shows what is selected, and changes it.
    f.click_at(1918.0, 489.0);
    assert!(f.q.says("Thickness") && f.q.says("Curvature"));
    f.click("Whole objects");
    assert!(f.own(|o| o.ed().selected().len() == o.ed().doc.objects.first().unwrap().points.len()));
    // The circle has one too, above it.
    let at = f.q.stage.texts.iter().rfind(|t| t.0 == "Delete").expect("it is there").1.center();
    f.click_at(at.x, at.y);
    assert!(f.own(|o| o.ed().doc.objects.is_empty()), "what is selected is deleted");
    f.input([Input::Key { vk: vk::LCTRL, down: true }, Input::Key { vk: 0x5A, down: true }, Input::Key { vk: 0x5A, down: false }, Input::Key { vk: vk::LCTRL, down: false }]);
    assert_eq!(f.own(|o| o.ed().doc.objects.first().map(|o| o.name.clone())), Some(arrow.name), "and comes back");
    // Nothing is lent for nothing: once everything is shown, it stays where it is.
    f.settle();
    let n = f.own(|o| o.lent);
    f.settle();
    assert!(f.own(|o| o.lent) <= n + 2, "{n}");
}

#[test]
fn the_tips_bar_says_what_free_mode_can_do_now() {
    let mut f = Free::new("tips");
    f.input([]);
    assert!(f.q.says("HOTKEYS") && f.q.says("Draw a line (or what F1 chose); a click: a point"), "{:?}", f.q.stage.texts);
    assert!(!f.q.says("Length"), "nothing is drawn yet");
    f.own(|o| {
        o.draw((500.0, 300.0), (800.0, 700.0));
        o.ed().act("select-whole");
        o.changed();
    });
    assert!(f.q.says("Length") && f.q.says("500"), "as long as it is: {:?}", f.q.stage.texts);
    f.own(|o| o.ed().pixel = Some([255, 0, 0]));
    f.input([Input::Move { x: 600.0, y: 300.0 }]);
    assert!(f.q.says("255, 0, 0"), "the color under the pointer");
    // While something is under way, other keys count.
    f.input([Input::Button { b: Btn::L, down: true }, Input::Button { b: Btn::L, down: false }, Input::Move { x: 640.0, y: 340.0 }]);
    assert!(f.q.says("Done: the new object ends here"));
    assert_eq!(f.own(|o| o.ed().cursor), v(640.0, 340.0));
}

#[test]
fn the_cheat_sheet_is_umodos_own() {
    let mut f = Free::new("sheet");
    f.own(|o| o.lender.say(|n| n.sheet = true));
    f.until(|f| f.q.shell.windows.iter().any(|w| w.popup));
    let sheet = f.q.shell.windows.iter().find(|w| w.popup).expect("it is open").id;
    f.q.win = sheet;
    let size = f.q.shell.sizes.get(&sheet).copied().unwrap_or(umodo_sdk::emath::vec2(560.0, 440.0));
    f.q.size(size.x, size.y);
    for what in ["Cheat Sheet", "Search", "A rectangle", "Draws by hand", "An arrow", "A picture of the screen"] {
        assert!(f.q.says(what), "{what}");
    }
    // What is typed comes from the hooks of free mode.
    f.until(|f| f.own(|o| o.lender.told().keys));
    for (vk, c) in "roundness".chars().map(|c| (c.to_ascii_uppercase() as u16, c)) {
        f.own(move |o| o.lender.say(|n| n.did.extend([true, false].map(|down| Did::Key { vk, down, text: down.then(|| c.into()), mods: [false; 3] }))));
    }
    assert!(!f.q.says("An arrow") && f.q.says("Roundness"), "{:?}", f.q.stage.texts);
    f.own(|o| o.lender.say(|n| n.sheet = true));
    assert!(!f.q.shell.windows.iter().any(|w| w.popup), "the same keys put it away");
}

#[test]
fn what_only_free_mode_can_do_is_left_to_it() {
    let mut f = Free::new("wants");
    f.click_at(960.0, 2.0);
    assert!(f.q.says("New drawdoo") && f.q.says("Free mode"), "the panel at the top");
    f.click("Hide");
    f.click("Snip");
    f.click("Quit");
    f.click("New drawdoo");
    assert_eq!(f.own(|o| o.wants.clone()), [cmd::HIDE, cmd::SNIP, cmd::QUIT, cmd::NEW]);
    // Which part of the screen is left for its own menus and notes.
    let clear = f.own(|o| o.lender.told().clear).unwrap();
    assert!(clear[1] > 60 && clear[2] == 1920 && clear[3] < 1000, "{clear:?}");
    // Off and on again: the panels are as they were.
    f.turn(false);
    assert!(f.q.shell.windows.is_empty(), "nothing of it is over the screen");
    f.turn(true);
    f.until(|f| f.q.says("New drawdoo"));
    // The × of the tips bar is for free mode too.
    f.q.shell.apps.say("drawdoo", ToApp::Event { name: "over-tips".into(), with: json!(false) });
    f.settle();
    assert!(!f.own(|o| o.ed().tips));
}
