//! Free mode: drawing over the whole screen. It is a part of this app with a thread of its own (the crate `drawdoo`, Windows
//! only so far). The panels beside it are the app's, and Umodo shows them over the screen as long as free mode is on. They work
//! on what it lends them: see `drawdoo_edit::lend`.
//!
//! Only one free mode draws on a screen. If another Umodo has it already, the commands go there.

use crate::board::{Board, bar};
use drawdoo_edit::lend::{Borrower, Did, Lent, Told};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use umodo_sdk::{Area, Cx, Held, Input, Over, Say, TipsBar};

/// Tests leave a program that runs alone.
pub static OFF: AtomicBool = AtomicBool::new(false);

pub const ACTIVE: usize = 1;
pub const VISIBLE: usize = 2;
/// Something is drawn.
pub const OBJECTS: usize = 8;

pub mod cmd {
    pub const TOGGLE: usize = 1;
    pub const PEEK: usize = 2;
    pub const PEEK_END: usize = 3;
    pub const NEW: usize = 4;
    pub const OFF: usize = 6;
    pub const HIDE: usize = 7;
    pub const SHOW: usize = 8;
    pub const QUIT: usize = 9;
    pub const STATE: usize = 10;
    pub const CHEAT_SHEET: usize = 11;
    pub const SCREEN: usize = 23;
    pub const SNIP: usize = 24;
    /// A drawdoo or a space has another name. It looks whether that is the one that it shows.
    pub const RENAMED: usize = 26;
    /// It comes on with the drawdoo that is told beside this.
    pub const OPEN: usize = 27;
    /// What is drawn goes on on a canvas.
    pub const CANVAS: usize = 28;
    pub const CAPTURE: usize = 30;

    /// For `mindoo`: its windows are in recordings from now on (1), or not (0).
    pub const RECORD_MINDOO: usize = 30;
    /// For `mindoo`: whether they are. It answers with 1, and 2 more if they are.
    pub const MINDOO_RECORDED: usize = 31;
}

fn off() -> bool {
    OFF.load(Ordering::Relaxed) || std::env::var_os("UMODO_NO_FREE_MODE").is_some()
}

/// Whether this system has it.
pub fn there() -> bool {
    cfg!(windows) && !off()
}

/// Asks the free mode that has the screen for something, or to do it. None: there is none.
pub fn ask(what: usize, with: isize) -> Option<usize> {
    #[cfg(windows)]
    let class = drawdoo_free::class();
    #[cfg(not(windows))]
    let class = "";
    send(class, 0x8541, what, with)
}

/// The same for the program of Mindoo that records.
pub fn mindoo(what: usize, with: isize) -> Option<usize> {
    send(if std::env::var_os("MINDOO_TEST").is_some() { "S2T_Daemon_Test" } else { "S2T_Daemon" }, 0x8531, what, with)
}

#[cfg(windows)]
fn send(class: &str, message: u32, what: usize, with: isize) -> Option<usize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SMTO_ABORTIFHUNG, SendMessageTimeoutW};
    if off() {
        return None;
    }
    let class: Vec<u16> = class.encode_utf16().chain([0]).collect();
    let mut answer = 0;
    unsafe {
        let w = FindWindowW(class.as_ptr(), std::ptr::null());
        (!w.is_null() && SendMessageTimeoutW(w, message, what, with, SMTO_ABORTIFHUNG, 200, &mut answer) != 0).then_some(answer)
    }
}

#[cfg(not(windows))]
fn send(_: &str, _: u32, _: usize, _: isize) -> Option<usize> {
    None
}

/// The app's own one, and the area of its panels over the screen.
#[derive(Default)]
pub struct Free {
    /// What is lent, for the time of one picture or command.
    loan: Option<Lent>,
    from: Option<Borrower>,
    #[cfg(windows)]
    run: Option<drawdoo_free::Running>,
    pub area: Option<Area>,
    state: Option<usize>,
    /// What Umodo was told last, and what the tips bar says.
    over: Option<Over>,
    bar: TipsBar,
    /// The cheat sheet is wanted.
    sheet: bool,
    /// Somebody waits for it, and hears why it can't start.
    asked: bool,
    /// Something more is in the file of what is drawn, and boards that show it have to look.
    pub saved: bool,
    /// What was drawn goes on on a canvas: its file.
    pub goes: Option<PathBuf>,
}

impl Free {
    /// It belongs to somebody else already, as in tests.
    pub fn beside(from: Borrower) -> Free {
        Free { from: Some(from), ..Default::default() }
    }

    /// From now on its news come as an event "free".
    pub fn listen(&self, cx: &Cx) {
        if let Some(f) = &self.from {
            let t = cx.teller.clone();
            f.wake_with(move || t.tell("free", Value::Null));
        }
    }

    /// Starts it. `drawdoos`: where its files go. What goes wrong comes as news.
    pub fn start(&mut self, cx: &Cx, drawdoos: &Path) {
        #[cfg(windows)]
        {
            // What is left of one before.
            self.run = None;
            let (to, from) = drawdoo_edit::lend::pair();
            self.from = Some(from);
            self.listen(cx);
            self.run = Some(drawdoo_free::start(drawdoo_free::Start { dir: drawdoos.into(), own: cx.own(), panels_in: Over::CLASS }, to));
        }
        #[cfg(not(windows))]
        let _ = (cx, drawdoos);
    }

    /// It is this app's own one that has the screen.
    fn is_own(&self) -> Option<&Borrower> {
        self.from.as_ref().filter(|f| !f.is_over())
    }

    /// How it is. None: none is there.
    pub fn state(&self) -> Option<usize> {
        if self.is_own().is_some() { self.state } else { ask(cmd::STATE, 0) }
    }

    /// It tells by itself when it is another way than before.
    pub fn tells(&self) -> bool {
        self.is_own().is_some()
    }

    /// One of its commands. It is started first if none is there.
    pub fn run(&mut self, what: usize, cx: &Cx, drawdoos: &Path) -> Result<(), String> {
        if let Some(f) = self.is_own() {
            f.ask(what);
            return Ok(());
        }
        if !there() {
            return Err("Free mode is only there on Windows so far".into());
        }
        if ask(what, 0).is_some() || matches!(what, cmd::QUIT | cmd::HIDE | cmd::PEEK_END) {
            return Ok(());
        }
        self.asked = true;
        self.start(cx, drawdoos);
        if let Some(f) = &self.from {
            f.ask(what);
        }
        Ok(())
    }

    /// It comes on with this drawdoo.
    pub fn open(&mut self, file: PathBuf, cx: &Cx, drawdoos: &Path) -> Result<(), String> {
        if self.is_own().is_none() {
            if !there() {
                return Err("Free mode is only there on Windows so far".into());
            }
            if ask(cmd::STATE, 0).is_some() {
                return Err("Another Umodo draws over the screen".into());
            }
            self.asked = true;
            self.start(cx, drawdoos);
        }
        if let Some(f) = &self.from {
            f.open(cmd::OPEN, file);
        }
        Ok(())
    }

    /// The same, unless none is there.
    pub fn tell(&self, what: usize) {
        match self.is_own() {
            Some(f) => f.ask(what),
            None => drop(ask(what, 0)),
        }
    }

    /// What is drawn comes onto the board that the panels are beside, until it is given back. False: it can't be had.
    pub fn borrow(&mut self, boards: &mut BTreeMap<Area, Board>) -> bool {
        if self.loan.is_none() {
            let Some(b) = self.area.and_then(|a| boards.get_mut(&a)) else { return false };
            self.loan = self.from.as_ref().and_then(Borrower::take);
            if let Some(l) = &mut self.loan {
                b.swap(l);
            }
        }
        self.has()
    }

    pub fn give_back(&mut self, boards: &mut BTreeMap<Area, Board>) {
        if let Some(mut l) = self.loan.take()
            && let Some(b) = self.area.and_then(|a| boards.get_mut(&a))
        {
            b.swap(&mut l);
        }
    }

    /// What is drawn is on that board now.
    pub fn has(&self) -> bool {
        self.loan.is_some()
    }

    /// What it has to say. False: it has broken off.
    pub fn hear(&mut self, cx: &mut Cx) -> bool {
        let Some(from) = &self.from else { return true };
        let n = from.news();
        self.state = n.state;
        self.goes = n.goes.or(self.goes.take());
        self.saved |= n.saved;
        let fine = n.wrong.is_none();
        if let Some(e) = n.wrong {
            if std::mem::take(&mut self.asked) { cx.toast("triangle-alert", e) } else { eprintln!("free mode: {e}") }
        }
        let Some(s) = n.on else {
            if self.over.take().is_some() {
                cx.say(Say::Over(None));
            }
            self.sheet = false;
            return fine;
        };
        self.asked = false;
        if n.changed || self.over.is_none() {
            if s.tips && let Some(mut l) = from.take() {
                self.bar = bar(&mut l.ed);
            }
            cx.waker.wake();
        }
        let now = Over { kind: "board".into(), state: json!({ "free": true }), at: s.at, scale: s.scale, hidden: s.hidden, tips: s.tips.then(|| self.bar.clone()), raised: s.raised, ..Over::default() };
        if self.over.as_ref() != Some(&now) {
            cx.say(Say::Over(Some(now.clone())));
            self.over = Some(now);
        }
        self.sheet |= n.sheet;
        self.open_sheet(cx);
        let did = events(n.did);
        if !did.is_empty() {
            cx.say(Say::OverInput(did));
        }
        fine
    }

    /// The cheat sheet comes, or goes, as soon as there is an area that it is about.
    fn open_sheet(&mut self, cx: &mut Cx) {
        if let Some(a) = self.area.filter(|_| std::mem::take(&mut self.sheet)) {
            cx.run("", "cheat-sheet", json!({ "from": a }));
        }
    }

    /// Umodo has this area for the panels from now on.
    pub fn opened(&mut self, cx: &mut Cx, a: Area) {
        self.area = Some(a);
        self.open_sheet(cx);
    }

    /// What Umodo says about them: whether the keys are for one of them, and which part of the screen is left.
    pub fn told(&self, with: &Value) {
        if let Some(f) = &self.from {
            f.tell(Told { keys: with["keys"] == true, clear: serde_json::from_value(with["clear"].clone()).unwrap_or_default() });
        }
    }

    /// Ends the app's own one. It gets a moment to write down everything.
    pub fn stop(&mut self) {
        #[cfg(windows)]
        {
            self.run = None;
        }
    }
}

/// What the hooks of free mode caught, as the windows take it: in pixels of the desktop.
fn events(did: Vec<Did>) -> Vec<Input> {
    let mut all = vec![];
    for d in did {
        match d {
            Did::Near(x, y) => all.push(Input::Move([x as f32, y as f32])),
            Did::Far => all.push(Input::Gone),
            Did::Beside(x, y) => {
                let click = |down| Input::Button { at: [x as f32, y as f32], button: "left".into(), down, held: Held::default() };
                all.extend([click(true), click(false), Input::Gone]);
            }
            Did::Key { vk, down, text, mods: [shift, ctrl, alt] } => {
                all.extend(name_of(vk).map(|key| Input::Key { key, down, held: Held { ctrl, shift, alt } }));
                all.extend(text.map(Input::Text));
            }
            Did::Copy => all.push(Input::Copy),
            Did::Cut => all.push(Input::Cut),
            Did::Paste(s) => all.push(Input::Paste(s)),
        }
    }
    all
}

fn name_of(k: u16) -> Option<String> {
    let s = match k {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Escape",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2D => "Insert",
        0x2E => "Delete",
        0x30..=0x39 | 0x41..=0x5A => return Some((k as u8 as char).to_string()),
        0x60..=0x69 => return Some((k - 0x60).to_string()),
        0x70..=0x7B => return Some(format!("F{}", k - 0x6F)),
        0xA0 => "ShiftLeft",
        0xA1 => "ShiftRight",
        0xA2 => "ControlLeft",
        0xA3 => "ControlRight",
        0xA4 => "AltLeft",
        0xA5 => "AltRight",
        0xBB => "Plus",
        0xBC => "Comma",
        0xBD => "Minus",
        0xBE => "Period",
        0xC0 => "Backtick",
        _ => return None,
    };
    Some(s.into())
}
