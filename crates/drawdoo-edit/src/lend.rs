//! Free mode and the panels beside it, over the screen, work on the same drawdoo. Free mode has a thread of its own and owns it.
//! For the time of one picture, it lends the panels the editor with everything that is drawn, and waits until it has it back.

use crate::editor::Editor;
use crate::store::Store;
use crate::tools::Tools;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What is lent.
pub struct Loan {
    pub ed: Editor,
    pub store: Store,
    /// What the panels have chosen for the left button.
    pub tools: Tools,
    /// The next click takes a color from the screen: for the inside, or for the line.
    pub pick: Option<bool>,
}

/// The screen that somebody draws on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screen {
    /// Left, top, right and bottom, in pixels of the desktop, and how many of them a point has.
    pub at: [i32; 4],
    pub scale: f32,
    /// Recordings of the screen leave the panels out.
    pub hidden: bool,
    /// The tips bar is shown.
    pub tips: bool,
    /// Another number: free mode's own windows came to the top, and the panels have to come above them again.
    pub raised: u32,
}

/// What the hooks of free mode caught, and the panels have to know.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// The mouse is near an edge of the screen, where the handle of a closed panel comes up.
    Near(i32, i32),
    /// It isn't any more.
    Far,
    /// A click beside the panels: a field there loses the keyboard.
    Beside(i32, i32),
    /// A key while the keyboard is theirs, and what it types. Shift, Ctrl and Alt: whether they are held.
    Key { vk: u16, down: bool, text: Option<String>, mods: [bool; 3] },
    Copy,
    Cut,
    Paste(String),
}

/// What free mode says to the app, as much of it as the app hasn't seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// How it is, as its state is numbered. None: it hasn't started yet, or has ended.
    pub state: Option<usize>,
    /// Where it is on. None: it is off.
    pub on: Option<Screen>,
    /// What is drawn, selected or measured is another than before.
    pub changed: bool,
    /// The cheat sheet is wanted, or has to go.
    pub sheet: bool,
    pub did: Vec<Did>,
    /// Something more is in the file of what is drawn.
    pub saved: bool,
    /// What is drawn goes on on a canvas. It is in this file, and not over the screen any more.
    pub goes: Option<PathBuf>,
    /// Why it couldn't start.
    pub wrong: Option<String>,
}

/// What the app says to free mode.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    /// The keys are for a field or a menu of the panels.
    pub keys: bool,
    /// The part of the screen that no panel lies over.
    pub clear: Option<[i32; 4]>,
}

type Bell = Box<dyn Fn() + Send + Sync>;

struct Asked {
    give: Sender<Loan>,
    back: Receiver<Loan>,
}

#[derive(Default)]
struct Both {
    news: Mutex<News>,
    told: Mutex<Told>,
    commands: Mutex<Vec<usize>>,
    opens: Mutex<Option<PathBuf>>,
    asked: Mutex<Option<Asked>>,
    /// Free mode has ended.
    gone: AtomicBool,
    /// Wakes the app, and free mode.
    app: OnceLock<Bell>,
    free: OnceLock<Bell>,
}

/// Free mode's end.
#[derive(Clone)]
pub struct Lender(Arc<Both>);

/// The app's end.
#[derive(Clone)]
pub struct Borrower(Arc<Both>);

/// The two ends. Each of them says for itself how it is woken.
pub fn pair() -> (Lender, Borrower) {
    let both = Arc::new(Both::default());
    (Lender(both.clone()), Borrower(both))
}

impl Lender {
    /// How this thread is woken when the app wants something.
    pub fn wake_with(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.0.free.set(Box::new(f));
    }

    /// Changes what the app will hear. It is told if that is something new.
    pub fn say(&self, f: impl FnOnce(&mut News)) {
        let mut n = self.0.news.lock().unwrap();
        let was = n.clone();
        f(&mut n);
        let new = *n != was;
        drop(n);
        if new && let Some(b) = self.0.app.get() {
            b();
        }
    }

    pub fn told(&self) -> Told {
        *self.0.told.lock().unwrap()
    }

    /// What it is to do, as its commands are numbered.
    pub fn commands(&self) -> Vec<usize> {
        std::mem::take(&mut self.0.commands.lock().unwrap())
    }

    /// The drawdoo that one of them is about.
    pub fn opens(&self) -> Option<PathBuf> {
        self.0.opens.lock().unwrap().take()
    }

    /// The app waits for what is drawn.
    pub fn asked(&self) -> bool {
        self.0.asked.lock().unwrap().is_some()
    }

    /// Lends it, if the app still waits for it, and waits until it is back. `idle` is called every few milliseconds meanwhile.
    pub fn serve(&self, loan: Loan, mut idle: impl FnMut()) -> Option<Loan> {
        let Some(a) = self.0.asked.lock().unwrap().take() else { return Some(loan) };
        if let Err(e) = a.give.send(loan) {
            // Nobody waits for it any more.
            return Some(e.0);
        }
        loop {
            match a.back.recv_timeout(Duration::from_millis(2)) {
                Ok(l) => return Some(l),
                Err(RecvTimeoutError::Timeout) => idle(),
                // It always comes back first: see `Lent`.
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    /// Free mode is over, and nothing is lent any more.
    pub fn end(&self) {
        self.0.gone.store(true, SeqCst);
        self.0.asked.lock().unwrap().take();
        self.say(|n| (n.on, n.state) = (None, None));
    }
}

impl Borrower {
    /// How the app is woken when free mode has news.
    pub fn wake_with(&self, f: impl Fn() + Send + Sync + 'static) {
        f();
        let _ = self.0.app.set(Box::new(f));
    }

    /// Free mode has ended.
    pub fn is_over(&self) -> bool {
        self.0.gone.load(SeqCst)
    }

    /// What is new since the last time.
    pub fn news(&self) -> News {
        let mut n = self.0.news.lock().unwrap();
        // How it is stays true.
        let (on, state) = (n.on, n.state);
        std::mem::replace(&mut *n, News { on, state, ..News::default() })
    }

    pub fn tell(&self, t: Told) {
        if std::mem::replace(&mut *self.0.told.lock().unwrap(), t) != t {
            self.wake();
        }
    }

    /// One of its commands, which it carries out as soon as it can, also if it is only starting.
    pub fn ask(&self, what: usize) {
        self.0.commands.lock().unwrap().push(what);
        self.wake();
    }

    /// The same with a command that is about a drawdoo.
    pub fn open(&self, what: usize, file: PathBuf) {
        *self.0.opens.lock().unwrap() = Some(file);
        self.ask(what);
    }

    fn wake(&self) {
        if let Some(b) = self.0.free.get() {
            b();
        }
    }

    /// Gets what is drawn. It waits as long as free mode is busy with something else: what the panels show stays meanwhile.
    /// None: it isn't there any more, or stuck.
    pub fn take(&self) -> Option<Lent> {
        let (give, get) = channel();
        let (to, back) = channel();
        *self.0.asked.lock().unwrap() = Some(Asked { give, back });
        self.wake();
        let from = Instant::now();
        loop {
            match get.recv_timeout(Duration::from_millis(20)) {
                Ok(l) => return Some(Lent { loan: Some(l), to }),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) if from.elapsed() < Duration::from_secs(3) && !self.0.gone.load(SeqCst) => (),
                Err(RecvTimeoutError::Timeout) => {
                    // It is taken back, unless it is being answered right now.
                    if self.0.asked.lock().unwrap().take().is_some() {
                        return None;
                    }
                    return get.recv().ok().map(|l| Lent { loan: Some(l), to });
                }
            }
        }
    }
}

/// What was lent. It goes back once this is dropped, whatever happens.
pub struct Lent {
    loan: Option<Loan>,
    to: Sender<Loan>,
}

impl std::ops::Deref for Lent {
    type Target = Loan;
    fn deref(&self) -> &Loan {
        self.loan.as_ref().unwrap()
    }
}

impl std::ops::DerefMut for Lent {
    fn deref_mut(&mut self) -> &mut Loan {
        self.loan.as_mut().unwrap()
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let Some(l) = self.loan.take() {
            let _ = self.to.send(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Config;
    use crate::model::Space;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    fn loan(dir: &std::path::Path) -> Loan {
        let mut store = Store::new(dir.to_path_buf()).unwrap();
        let ed = Editor::new(store.new_doc(1_800_000_000_000, Space::default()), vec![], Config::default());
        Loan { ed, store, tools: Tools::default(), pick: None }
    }

    #[test]
    fn what_is_lent_comes_back_also_when_the_app_breaks() {
        let dir = std::env::temp_dir().join(format!("drawdoo-lend-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rung = Arc::new(AtomicUsize::new(0));
        let r = rung.clone();
        let (free, app) = pair();
        app.wake_with(move || {
            r.fetch_add(1, SeqCst);
        });
        // It looks at once whether there is something already.
        assert_eq!(rung.swap(0, SeqCst), 1);
        let asked = Arc::new(AtomicUsize::new(0));
        let a = asked.clone();
        free.wake_with(move || {
            a.fetch_add(1, SeqCst);
        });
        // Nobody has asked.
        assert!(!free.asked() && free.serve(loan(&dir), || panic!("nobody has it")).is_some());
        for breaks in [false, true] {
            let app = app.clone();
            let t = std::thread::spawn(move || {
                let mut l = app.take().expect("free mode is there");
                l.pick = Some(true);
                l.ed.toast("from the panels", 1000);
                assert!(!breaks, "on purpose");
            });
            while !free.asked() {
                std::thread::yield_now();
            }
            let back = free.serve(loan(&dir), || ()).unwrap();
            assert_eq!((back.pick, back.ed.toast.is_some()), (Some(true), true));
            assert_eq!(t.join().is_err(), breaks);
        }
        assert_eq!(asked.load(SeqCst), 2);
        // The app hears of what is new, once.
        let on = Some(Screen { scale: 1.5, ..Default::default() });
        free.say(|n| (n.on, n.state) = (on, Some(3)));
        free.say(|n| n.on = on);
        free.say(|n| (n.changed, n.sheet) = (true, true));
        assert_eq!(rung.load(SeqCst), 2);
        assert_eq!(app.news(), News { on, state: Some(3), changed: true, sheet: true, ..Default::default() });
        assert_eq!(app.news(), News { on, state: Some(3), ..Default::default() });
        app.tell(Told { keys: true, clear: None });
        app.tell(Told { keys: true, clear: None });
        assert!(free.told().keys);
        app.ask(5);
        assert_eq!((asked.load(SeqCst), free.commands(), free.commands()), (4, vec![5], vec![]));
        // Once it is over, nobody waits for it.
        assert!(!app.is_over());
        free.end();
        assert!(app.is_over() && app.take().is_none());
        assert_eq!(app.news().on, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
