//! Drawdoo's free mode on Windows: drawing over the whole screen. It is a thread of the program of Drawdoo's app (`start`),
//! and there is only one of it (mutex `Local\Drawdoo`), with a hidden window
//! of class `Drawdoo` that takes commands (message 0x8541; AutoHotkey's
//! CapsLock & f / h / g / d, Mindoo's capture asks for the state), the hook
//! thread, the two see-through layers, and the files. The panels beside it, the tips bar and the cheat sheet are Umodo's,
//! which shows them over the screen; they work on what is lent to them (`drawdoo_edit::lend`).
//!
//! Commands (wParam of 0x8541; lParam: a window to post the state to, 0x8542,
//! wParam = bits 1 active, 2 visible, 4 peeking, 8 has objects):
//! 0 hello (AutoHotkey started or reloaded: the hooks are set again),
//! 1 CapsLock & f: on / off, 2 CapsLock & h down: hide / show (while active:
//! hidden while held), 3 CapsLock & h up, 4 CapsLock & g: on with a new file,
//! 5 on, 6 off, 7 hide, 8 show, 9 quit, 10 the state (the reply's value),
//! 11 the cheat sheet on / off, 12 glitch pixels on,
//! 13 the artistic looks off, 14 glitch pixels switched, 15 scribbles on,
//! 16 scribbles switched (Mindoo's xplaindoo, later), 20 a recodoo is recording
//! (the state as the reply; Mindoo sends it five times a second: for 2.5 s
//! after each, everyone sees plain strokes, so the video never shows the
//! artistic looks), 21 the recording ended, 23 CapsLock & d: the screen as a
//! picture under everything, 26 another program renamed a drawdoo or a space: looked up if it is the one that is open,
//! 24 LWin & RButton: the snip (pins: on only where
//! the pinned pictures are, `sync_pins`), 90 to 99 (--test only) the main thread stops for
//! lparam ms (90), the hooks are lost (91, 92), a made-up mouse (93 to 95), it breaks (99). The guard thread (guard.rs) hides Drawdoo in front of Task Manager,
//! on other virtual desktops and while the main thread is stuck, and has the
//! emergency key (Ctrl+Shift+Alt+PrintScreen).
//! State bits: 1 active, 2 visible, 4 peeking, 8 has objects, 16 glitch, 32 names,
//! 64 scribbles, 128 plain strokes shown for a recording.
//! 30 (2026-12-04) what recordings, the magnifier and snips show (drawdoo_edit::capture; F6's menu): lParam =
//! mask << 16 | values over the 11 bits of `capture::BITS`; answered at once with all 11 as they are now, and bit 15
//! (mask 0: only asks). Mindoo's recodoo menu uses it; any program may.
//!
//! For tests it is a program of its own too: `drawdoo.exe [--cmd N] [--ahk HWND] [--test] [--dir DATA] [--app-dir DIR]
//! [--replay SCRIPT --shots DIR]`.

mod clipboard;
mod cursor;
mod dialogs;
mod guard;
mod hooks;
mod layers;
mod mouse;
mod pixel;
mod render;
mod settings;
use drawdoo_edit::store;
mod sys;
mod targets;

use drawdoo_edit::editor::{self as ed, Art, Config, Effect, Editor, Input, Ui};
use drawdoo_edit::lend::{Did, Lender, Loan, Screen, Told};
use drawdoo_edit::model::{Monitor, On, PointExt, Space};
use drawdoo_edit::tools::Tools;
use layers::{Layer, Painter};
use serde_json::{Value, json};
use settings::{Keeper, Settings};
use skia_safe::{Canvas, IRect};
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use sys::wide;
use umodo_formats::tracks::{self, Tracks};
use umodo_formats::types::track::Shape;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::System::Threading as T;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

const MSG_CMD: u32 = 0x8541;
const MSG_STATE: u32 = 0x8542;
const CLASS: &str = "Drawdoo";

/// For tries of the whole of Umodo beside the one that somebody uses, with the variable DRAWDOO_TEST: nothing of it is seen on
/// the screen, it only takes input that is marked as made up, and its window has another name.
pub fn is_try() -> bool {
    std::env::var_os("DRAWDOO_TEST").is_some()
}

/// The class of the window that takes its commands.
pub fn class() -> &'static str {
    if is_try() { "Drawdoo_Test" } else { CLASS }
}
/// The app wants something: what is drawn, or that something is done.
const WM_PANELS: u32 = W::WM_APP + 70;
/// How near to an edge of the screen the panels are told of the mouse, in points: there the handle of a closed one comes up.
const NEAR: f64 = 40.0;
/// What is drawn beside the panels doesn't have to be in them at once.
const CALM: Duration = Duration::from_millis(50);

thread_local! {
    static CMDS: RefCell<VecDeque<(usize, isize)>> = const { RefCell::new(VecDeque::new()) };
    static BITS: Cell<u32> = const { Cell::new(0) };
    /// A recodoo records until this Unix ms (command 20 pushes it on, 21 ends it).
    static REC_UNTIL: Cell<i64> = const { Cell::new(0) };
    /// What recordings, the magnifier and snips show (`capture::Capture::bits`), for command 30's answer.
    static CAP_BITS: Cell<u32> = const { Cell::new(0) };
}

/// Mindoo's daemon window (its commands: message 0x8531), the test one for a test Drawdoo.
fn mindoo_window() -> F::HWND {
    let name = wide(if TEST_MODE.load(std::sync::atomic::Ordering::Relaxed) { "S2T_Daemon_Test" } else { "S2T_Daemon" });
    unsafe { W::FindWindowW(name.as_ptr(), null()) }
}

/// A command to Mindoo, waited for (200 ms at most): its answer, None when Mindoo isn't running or didn't answer.
/// 30 its widgets in recordings (lParam 1) or not (0); 31 whether they are (answer: 1 running, 2 recorded);
/// 33 for a snip: its widgets in the screen copy (1), out of it (2), as set (0).
fn mindoo_cmd(cmd: usize, lparam: isize) -> Option<usize> {
    let h = mindoo_window();
    if h.is_null() {
        return None;
    }
    let mut res: usize = 0;
    let ok = unsafe { W::SendMessageTimeoutW(h, 0x8531, cmd, lparam, W::SMTO_ABORTIFHUNG, 200, &mut res) };
    (ok != 0).then_some(res)
}

/// Mindoo: None not running (or an older Mindoo, which doesn't know command 31), else whether its widgets are
/// in screen recordings.
fn mindoo_recorded() -> Option<bool> {
    mindoo_cmd(31, 0).filter(|r| r & 1 != 0).map(|r| r & 2 != 0)
}

/// The eyedropper's loupe: this many pixels across.
const LOUPE_N: i32 = 15;

/// "5 min ago", "3 h ago", "2 days ago": when a file last changed (the recent files menu).
fn ago(t: std::time::SystemTime) -> String {
    let secs = std::time::SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    match secs {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 48 * 3600 => format!("{} h ago", s / 3600),
        s => format!("{} days ago", s / 86400),
    }
}

/// Where picture dialogs start: the user's Pictures folder.
fn dirs_pictures() -> PathBuf {
    std::env::var("USERPROFILE").map(|h| PathBuf::from(h).join("Pictures")).unwrap_or_else(|_| PathBuf::from(r"C:\"))
}

/// How long one "recording" (command 20) lasts without the next.
const REC_HOLD_MS: i64 = 2500;

/// Whether a recodoo records now.
fn recording_now() -> bool {
    REC_UNTIL.with(|r| r.get()) > sys::now_ms()
}

static LOG_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Started with --test (command 90, the stall, only then).
static TEST_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

fn debug_on() -> bool {
    *DEBUG.get_or_init(|| std::env::var_os("DRAWDOO_DEBUG").is_some())
}

/// Logs only when DRAWDOO_DEBUG is set (nothing is even formatted otherwise).
macro_rules! debug {
    ($($t:tt)*) => {
        if debug_on() {
            log(&format!($($t)*));
        }
    };
}

/// Draws at most this often (the screen shows 60 to 144 frames a second; a 1000 Hz mouse needn't be drawn 1000 times).
const RENDER_GAP: Duration = Duration::from_millis(7);

fn log(what: &str) {
    if let Some(p) = LOG_PATH.get() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{} {what}", sys::now_ms());
        }
    }
}

struct Args {
    cmd: Option<usize>,
    ahk: isize,
    test: bool,
    dir: Option<PathBuf>,
    app_dir: Option<PathBuf>,
    replay: Option<PathBuf>,
    shots: Option<PathBuf>,
    describe: Option<PathBuf>,
    until: Option<i64>,
    out: Option<PathBuf>,
}

fn args() -> Args {
    let mut a = Args { cmd: None, ahk: 0, test: false, dir: None, app_dir: None, replay: None, shots: None, describe: None, until: None, out: None };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        let next = v.get(i + 1).cloned().unwrap_or_default();
        match v[i].as_str() {
            "--cmd" => {
                a.cmd = next.parse().ok();
                i += 1;
            }
            "--ahk" => {
                // AutoHotkey writes window handles in hex (0x...).
                a.ahk = match next.strip_prefix("0x").or_else(|| next.strip_prefix("0X")) {
                    Some(h) => isize::from_str_radix(h, 16).unwrap_or(0),
                    None => next.parse().unwrap_or(0),
                };
                i += 1;
            }
            "--test" => a.test = true,
            "--dir" => {
                a.dir = Some(next.into());
                i += 1;
            }
            "--app-dir" => {
                a.app_dir = Some(next.into());
                i += 1;
            }
            "--replay" => {
                a.replay = Some(next.into());
                i += 1;
            }
            "--shots" => {
                a.shots = Some(next.into());
                i += 1;
            }
            "--describe" => {
                a.describe = Some(next.into());
                i += 1;
            }
            "--until" => {
                a.until = next.parse().ok();
                i += 1;
            }
            "--out" => {
                a.out = Some(next.into());
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    a
}

unsafe extern "system" fn msg_proc(hwnd: F::HWND, msg: u32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    match msg {
        MSG_CMD => {
            if wparam == 10 {
                return BITS.with(|b| b.get()) as F::LRESULT;
            }
            if wparam == 30 {
                // What recordings, the magnifier and snips show: set (the masked bits), applied next; the answer
                // is all of them as they are now.
                let (mask, values) = (((lparam as u64) >> 16) as u32 & 0x7FF, lparam as u32 & 0x7FF);
                let now = CAP_BITS.with(|b| b.get());
                let new = (now & !mask) | (values & mask);
                if new != now {
                    CAP_BITS.with(|b| b.set(new));
                    CMDS.with(|c| c.borrow_mut().push_back((30, new as isize)));
                    unsafe { W::PostMessageW(hwnd, W::WM_NULL, 0, 0) };
                }
                // (Bit 15: the answer of a Drawdoo that knows command 30; older ones answer 0.)
                return (new | 0x8000) as F::LRESULT;
            }
            if wparam == 20 || wparam == 21 {
                // A recodoo's capture: plain strokes while it records (answered at once, drawn next).
                let was = recording_now();
                REC_UNTIL.with(|r| r.set(if wparam == 20 { sys::now_ms() + REC_HOLD_MS } else { 0 }));
                if was != recording_now() {
                    CMDS.with(|c| c.borrow_mut().push_back((22, 0)));
                    unsafe { W::PostMessageW(hwnd, W::WM_NULL, 0, 0) };
                }
                return BITS.with(|b| b.get()) as F::LRESULT;
            }
            CMDS.with(|c| c.borrow_mut().push_back((wparam, lparam)));
            unsafe { W::PostMessageW(hwnd, W::WM_NULL, 0, 0) };
            return 0;
        }
        W::WM_DISPLAYCHANGE => {
            CMDS.with(|c| c.borrow_mut().push_back((100, 0)));
        }
        W::WM_ENDSESSION if wparam != 0 => {
            CMDS.with(|c| c.borrow_mut().push_back((9, 0)));
        }
        _ => {}
    }
    unsafe { W::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn message_window() -> F::HWND {
    unsafe {
        let name = wide(class());
        let class = W::WNDCLASSEXW {
            cbSize: std::mem::size_of::<W::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(msg_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: sys::module(),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: null_mut(),
        };
        W::RegisterClassExW(&class);
        W::CreateWindowExW(W::WS_EX_TOOLWINDOW, name.as_ptr(), name.as_ptr(), W::WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), sys::module(), null())
    }
}

/// A command for the Drawdoo already running; false when none runs.
fn forward(cmd: usize, ahk: isize) -> bool {
    let name = wide(class());
    let h = unsafe { W::FindWindowW(name.as_ptr(), null()) };
    if h.is_null() {
        return false;
    }
    unsafe { W::PostMessageW(h, MSG_CMD, cmd, ahk) };
    true
}

struct App {
    editor: Editor,
    store: store::Store,
    settings: Settings,
    keeper: Keeper,
    /// What Drawdoo notes down for other programs as it happens (Mindoo's recodoos): how it is (`draw.view`), and what is
    /// selected in it (`draw.selection`).
    tracks: Tracks,
    /// What was noted down last.
    noted: Value,
    msg_hwnd: F::HWND,
    draw: Layer,
    edit: Layer,
    draw_p: Painter,
    edit_p: Painter,
    renderer: render::Renderer,
    screens: Vec<sys::Screen>,
    desktop: [i32; 4],
    active: bool,
    visible: bool,
    peek: bool,
    listener: isize,
    keys: HashSet<u16>,
    save_due: Option<Instant>,
    rehook_at: Vec<Instant>,
    next_rehook: Instant,
    lookups: Option<std::sync::mpsc::Sender<targets::Job>>,
    pending_lookups: usize,
    veil_back_at: Option<Instant>,
    replay: bool,
    /// A replay whose snips and "Copy image" go to the real clipboard (`clipboard on`).
    replay_clipboard: bool,
    /// The pictures shown over the programs (`sync_covers`), and when it last looked.
    covers: Vec<Value>,
    covers_at: Instant,
    last_render: Instant,
    cursors: cursor::Cursors,
    /// The pointer's moves are swallowed and come as distances (a popup bar, dragging a point).
    relative: bool,
    /// Where the pointer was last put while relative: a move let through just before the
    /// hooks began swallowing can land after the warp, so the pointer is put back there.
    last_warp: Option<(i32, i32)>,
    /// The selection noted down last, and when to look again.
    sel_logged: Value,
    sel_check_at: Instant,
    /// Umodo's panels, tips bar and cheat sheet over the screen.
    panels: Option<Lender>,
    /// What is here while they have the editor and the files: nothing is ever drawn with these.
    spare: Option<(Editor, store::Store)>,
    /// What the panels have chosen for the left button, and the color that the next click takes: for the inside, or for the line.
    tools: Tools,
    pick: Option<bool>,
    /// What they said last.
    told: Told,
    /// What they show has changed, and when that was said last.
    changed: bool,
    changed_at: Instant,
    /// How often the windows here came to the top, where the panels have to be above them.
    raised: u32,
    /// They are in pictures of the screen for the moment, or not, whatever is set.
    panels_in: Option<bool>,
    /// The pointer is on a panel, or so near to an edge of the screen that one may come.
    on_panel: bool,
    near: bool,
    /// The keys that the panels have added to the left button as long as it is down.
    with_button: Vec<u16>,
    /// The buttons of the mouse that are down for the drawing, a bit each.
    buttons: u8,
    /// Esc is held, and has done nothing yet: with Alt it is the cheat sheet, alone it acts when it goes up.
    esc: bool,
    /// Plain strokes are shown because a recodoo records (`recording_now` when last drawn).
    rec_shown: bool,
    /// Drawdoo was on when a dialog opened: it comes back on when the dialog closes.
    dialog_resume: bool,
    /// Pins (the snip mode): Drawdoo is on (`active`) only where its pinned pictures are, and while a snip
    /// is drawn; off for AutoHotkey and everywhere else (the hooks pass everything there).
    constrained: bool,
    /// The pins' veil: a window as large as the desktop that is see-through except for an alpha-1 veil
    /// over each pin (the whole desktop while Drawdoo grabs everything), so the mouse goes to it there,
    /// with Drawdoo's pointer, and to the programs everywhere else.
    pins: Layer,
    pins_veil: Vec<[i32; 4]>,
    /// A snip under way started a new snip idek: the idek that was open, put back if it ends with nothing.
    snip_back: Option<PathBuf>,
    /// F1's magnifier: the copy of the screen under it (an `n` x `n` square centred on `at`), and when it was
    /// taken (taken again as the pointer moves, and every `MAG_REFRESH` for what changes under it).
    mag_shot: Option<(i32, (i32, i32), Vec<u8>)>,
    mag_at: Instant,
    /// The magnifier's own window (in or out of recordings by itself: F6), its size, and where it is drawn
    /// (its centre: on the pointer, or beside it while recorded).
    mag_layer: Option<Layer>,
    /// An object left out of both layers for a moment (the snip's own frame while its picture is taken).
    hide_obj: Option<u64>,
    /// While a snip that opened a new snip idek is drawn: the drawing window's pixels as they were before (the
    /// drawing that was open stays on the screen, and in the snip if F6 says so).
    snip_backdrop: Option<Vec<u8>>,
}

/// How often the magnifier's copy of the screen is taken again while the pointer stands still.
const MAG_REFRESH: Duration = Duration::from_millis(40);

fn screen_space(screens: &[sys::Screen], desktop: [i32; 4]) -> Space {
    Space { on: On::Screen, desktop, monitors: screens.iter().map(|s| Monitor { rect: s.rect, work: s.work, scale: s.scale, primary: s.primary }).collect() }
}

/// The names (Tab+N) and comments (Tab+C) of these objects, on the editing window (widgets, 2026-12-04).
fn render_labels(c: &Canvas, e: &Editor, objs: &[&drawdoo_edit::model::Object], s: f64) {
    for o in objs {
        if let Some(g) = e.geo(o.id) {
            let b = e.screen_of(o);
            if e.name_shown(o) {
                render::name_label(c, o, g, s, b);
            }
            if e.comments_shown(o) {
                render::comment_labels(c, o, g, s, b);
            }
        }
    }
}

/// A path as Umodo's files say it.
fn slashes(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

fn rect_union(a: Option<[f64; 4]>, b: [f64; 4]) -> Option<[f64; 4]> {
    Some(match a {
        Some(a) => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
        None => b,
    })
}

impl App {
    fn new(a: &Args, panels: Option<Lender>) -> Result<App, String> {
        let app_dir = a.app_dir.clone().unwrap_or_else(|| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| r"C:\Users\Public".into())).join("Umodo").join("Drawdoo"));
        std::fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;
        let _ = LOG_PATH.set(app_dir.join("drawdoo.log"));
        mouse::start(&app_dir, a.replay.is_some() || a.test);
        let (keeper, settings, wrong) = Keeper::open(&app_dir);
        wrong.iter().for_each(|w| log(w));
        let mut tracks = Tracks::new(&app_dir.join("tracks"), &tracks::device(), "drawdoo");
        tracks.source.insert("version".into(), env!("CARGO_PKG_VERSION").into());
        tracks.source.insert("exe".into(), std::env::current_exe().map(|p| slashes(&p)).unwrap_or_default().into());
        let dir = a.dir.clone().unwrap_or_else(|| settings.dir());
        let mut store = store::Store::new(dir)?;
        let screens = sys::screens();
        let desktop = sys::desktop();
        let now = sys::now_ms();
        // The idek changed last, and its drawdoo (none yet: a new one).
        let last = store.recent(1).into_iter().next();
        let opened = match last {
            Some(r) => store.open_idek(&r.path).unwrap_or_else(|err| {
                log(&format!("could not open {}: {err}", r.path.display()));
                None
            }),
            None => {
                store.new_idek();
                None
            }
        };
        let (doc, ops) = opened.unwrap_or_else(|| (store.new_doc(now, screen_space(&screens, desktop)), Vec::new()));
        let mut editor = Editor::new(doc, ops, settings.editor());
        editor.over_screen = true;
        editor.wide = Some(std::sync::Arc::new(|s| render::text_w(s, 14.0, false) as f64));
        editor.now = now;
        editor.idek_name = store.idek_name();
        // The settings stay as they were left (Space+N names, F5 / F6 looks, the padlock, F4's defaults).
        settings.give(&mut editor);
        let settings = settings.now(&editor);
        CAP_BITS.with(|b| b.set(editor.capture.bits()));
        let store_idek = store.idek.clone();
        let cap = editor.capture;
        let draw = Layer::new("Drawdoo", desktop, true, !cap.objects_recorded())?;
        let edit = Layer::new("Drawdoo editing", desktop, true, !cap.widgets_recorded())?;
        let pins = Layer::new("Drawdoo pins", desktop, false, true)?;
        let (w, h) = (draw.w, draw.h);
        let msg_hwnd = message_window();
        let spare = match &panels {
            Some(_) => {
                let mut s = store::Store::new(store.dir.clone())?;
                Some((Editor::new(s.new_doc(now, Space::default()), Vec::new(), Config::default()), s))
            }
            None => None,
        };
        Ok(App {
            editor,
            store,
            settings,
            keeper,
            tracks,
            noted: Value::Null,
            msg_hwnd,
            draw,
            edit,
            draw_p: Painter::new(w, h),
            edit_p: Painter::new(w, h),
            renderer: render::Renderer::with_base(store_idek),
            screens,
            desktop,
            active: false,
            visible: true,
            peek: false,
            listener: a.ahk,
            keys: HashSet::new(),
            save_due: None,
            rehook_at: Vec::new(),
            next_rehook: Instant::now(),
            lookups: None,
            pending_lookups: 0,
            veil_back_at: None,
            replay: a.replay.is_some(),
            replay_clipboard: false,
            covers: Vec::new(),
            covers_at: Instant::now(),
            last_render: Instant::now(),
            cursors: cursor::Cursors::new(),
            relative: false,
            last_warp: None,
            sel_logged: Value::Null,
            sel_check_at: Instant::now(),
            panels,
            spare,
            tools: Tools { circle: ed::vk::A, ..Tools::default() },
            pick: None,
            told: Told::default(),
            changed: false,
            changed_at: Instant::now(),
            raised: 0,
            panels_in: None,
            on_panel: false,
            near: false,
            with_button: Vec::new(),
            buttons: 0,
            esc: false,
            rec_shown: false,
            dialog_resume: false,
            constrained: false,
            pins,
            pins_veil: Vec::new(),
            snip_back: None,
            mag_shot: None,
            mag_at: Instant::now(),
            mag_layer: None,
            hide_obj: None,
            snip_backdrop: None,
        })
    }

    fn file_label(&self) -> String {
        let d = &self.editor.doc;
        if d.on_disk { d.name.clone() } else { "a new drawdoo".into() }
    }

    /// Names (Space+N), the artistic look (F5, F6), the padlock, F4's defaults or another setting changed: kept in
    /// settings.json (not while a slider is still being dragged).
    fn views_changed(&mut self) {
        if self.editor.busy() {
            return;
        }
        let now = self.settings.now(&self.editor);
        if now == self.settings {
            return;
        }
        self.settings = now;
        if let Err(e) = self.keeper.keep(&self.settings) {
            log(&format!("the settings could not be kept: {e}"));
        }
        self.publish();
    }

    /// A recodoo began or stopped recording: plain strokes for it (everyone sees them: what the video
    /// shows), the artistic look back after.
    fn recording_changed(&mut self) {
        let rec = recording_now();
        if rec == self.rec_shown {
            return;
        }
        self.rec_shown = rec;
        if self.editor.art != Art::None {
            self.editor.toast(if rec { "Recording: plain strokes (the artistic look comes back after)" } else { "Recording ended: the artistic look is back" }, 2200);
        }
        self.force_render();
        self.publish();
    }

    /// Which object has the active point and what is selected, noted down whenever it changes: Mindoo matches
    /// "this shape", said while recording, to it (the points are not in the screen recording).
    fn log_selection(&mut self) {
        let (store, mut known) = (&mut self.store, true);
        let mut sel = self.editor.selection_summary(|id| store.id_of(id).unwrap_or_else(|| {
            known = false;
            String::new()
        }));
        // (Something new gets its name when the save that is under way is done.)
        if !known || sel == self.sel_logged {
            return;
        }
        self.sel_logged = sel.clone();
        if let Some(d) = self.drawdoo() {
            sel["drawdoo"] = d.into();
        }
        self.note("draw.selection/1", sel);
    }

    /// Notes down how something is from now on.
    fn note(&self, kind: &str, now: Value) {
        if let Err(e) = self.tracks.add(kind, Shape::State, &tracks::now(now)) {
            log(&format!("{kind} could not be noted down: {e}"));
        }
    }

    /// The file of the drawdoo that is open. None: it isn't saved yet.
    fn drawdoo(&self) -> Option<String> {
        let d = &self.editor.doc;
        d.on_disk.then(|| slashes(&self.store.path_of(&d.name)))
    }

    /// The state for AutoHotkey (0x8542), command 10 and, noted down in the track `draw.view`, for Mindoo.
    fn publish(&mut self) {
        let art = self.editor.art;
        let objects = self.editor.doc.objects.len();
        // Pins only: off, for AutoHotkey (CapsLock alone stays its own) and Mindoo.
        let on = self.active && !self.constrained;
        let bits = on as u32
            | (self.visible as u32) << 1
            | (self.peek as u32) << 2
            | ((objects > 0) as u32) << 3
            | ((art == Art::Glitch) as u32) << 4
            | (self.editor.names as u32) << 5
            | ((art == Art::Scribbles) as u32) << 6
            | (self.rec_shown as u32) << 7
            | ((!self.covers.is_empty()) as u32) << 8;
        BITS.with(|b| b.set(bits));
        if let Some(p) = &self.panels {
            p.say(|n| n.state = Some(bits as usize));
        }
        if self.listener != 0 {
            unsafe { W::PostMessageW(self.listener as F::HWND, MSG_STATE, bits as usize, self.msg_hwnd as isize) };
        }
        let mut now = json!({"on": on, "shown": self.visible && !self.peek, "folder": slashes(&self.store.dir), "space": self.store.idek_name(), "objects": objects});
        for (key, is) in [("only-pins", self.constrained), ("names", self.editor.names), ("recorded", self.rec_shown)] {
            if is {
                now[key] = true.into();
            }
        }
        if let Some(d) = self.drawdoo() {
            now["drawdoo"] = d.into();
        }
        if art != Art::None {
            now["look"] = art.word().into();
        }
        if !self.covers.is_empty() {
            now["covers"] = json!(self.covers);
        }
        if now != self.noted {
            self.note("draw.view/1", now.clone());
            self.noted = now;
        }
    }

    fn update_screen_at(&mut self, x: i32, y: i32) {
        let s = sys::screen_at(&self.screens, x, y);
        let f = |r: [i32; 4]| [r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64];
        // Its own menus and short notes keep clear of Umodo's panels.
        let (mut work, rect) = (f(s.work), f(s.rect));
        if let Some(c) = self.told.clear.filter(|_| self.panels_shown() && rect == self.editor.monitor).map(f) {
            work = [work[0].max(c[0]), work[1].max(c[1]), work[2].min(c[2]), work[3].min(c[3])];
        }
        self.editor.set_screen(work, rect, s.scale);
        let d = self.desktop;
        self.editor.desktop = [d[0] as f64, d[1] as f64, d[2] as f64, d[3] as f64];
        if self.editor.screens.len() != self.screens.len() {
            self.editor.screens = self.screens.iter().map(|s| [s.rect[0] as f64, s.rect[1] as f64, s.rect[2] as f64, s.rect[3] as f64]).collect();
        }
    }

    /// The screens changed: new layers the size of the new desktop.
    fn refresh_screens(&mut self) {
        let desktop = sys::desktop();
        self.screens = sys::screens();
        if desktop != self.desktop {
            self.desktop = desktop;
            let cap = self.editor.capture;
            match (Layer::new("Drawdoo", desktop, !self.active || self.constrained || self.replay, !cap.objects_recorded()), Layer::new("Drawdoo editing", desktop, true, !cap.widgets_recorded())) {
                (Ok(d), Ok(e)) => {
                    self.draw = d;
                    self.edit = e;
                    if let Ok(p) = Layer::new("Drawdoo pins", desktop, false, true) {
                        self.pins = p;
                        self.pins_veil.clear();
                    }
                    self.draw_p = Painter::new(self.draw.w, self.draw.h);
                    self.edit_p = Painter::new(self.edit.w, self.edit.h);
                }
                (Err(e), _) | (_, Err(e)) => log(&format!("new layers failed: {e}")),
            }
        }
        self.editor.doc.space = screen_space(&self.screens, self.desktop);
        self.editor.screens = self.screens.iter().map(|s| [s.rect[0] as f64, s.rect[1] as f64, s.rect[2] as f64, s.rect[3] as f64]).collect();
        self.editor.dirty = true;
        self.draw_p.invalidate();
        self.edit_p.invalidate();
    }

    fn activate(&mut self) {
        let away = guard::away();
        if away != guard::Away::No && !self.replay {
            // Hidden (guard.rs): it stays off. A command first brings it to the desktop shown (`command`).
            log(&format!("not on: {}", away.why()));
            return;
        }
        if self.constrained {
            // Pins only: now fully on.
            self.leave_constrained();
        }
        if self.active {
            hooks::rehook();
            return;
        }
        self.take_in();
        self.refresh_screens();
        self.active = true;
        self.visible = true;
        self.peek = false;
        if !self.replay {
            hooks::set_active(true);
            self.draw.set_click_through(false);
        }
        let (x, y) = sys::cursor();
        self.update_screen_at(x, y);
        self.editor.now = sys::now_ms();
        self.editor.input(Input::Move { x: x as f64, y: y as f64 });
        let fg = sys::foreground();
        let fi = sys::window_info(fg);
        if !self.replay && sys::elevated_above_us(fg) {
            self.editor.toast(format!("{} runs as administrator: its keys don't reach Drawdoo (the mouse does)", fi.exe), 4000);
        } else {
            let n = self.editor.doc.objects.len();
            let label = self.file_label();
            self.editor.toast(format!("Drawdoo · {label}{} · Esc leaves", if n > 0 { format!(" · {n} object{}", if n == 1 { "" } else { "s" }) } else { String::new() }), 1800);
        }
        self.next_rehook = Instant::now() + Duration::from_secs_f64(self.settings.rehook_seconds.max(1.0));
        self.sel_logged = Value::Null;
        self.log_selection();
        self.publish();
        // Drawn first, then shown: a layer shown before it is drawn flashes its old picture.
        self.force_render();
        self.raise();
        self.changed = true;
        self.tell_panels();
        log(&format!("activated ({})", self.file_label()));
    }

    /// Above the other windows that stay on top.
    fn raise(&mut self) {
        self.draw.raise();
        self.edit.raise();
        self.raised += 1;
    }

    fn deactivate(&mut self, hide: bool) {
        if self.constrained {
            // Pins only (Esc over a pin): off; hidden, the pins too.
            self.leave_constrained();
            if hide && self.visible {
                self.set_visible(false);
            }
            return;
        }
        if !self.active {
            if hide && self.visible {
                self.set_visible(false);
            }
            return;
        }
        self.editor.cancel_all();
        self.editor.effects.clear();
        // The magnifier is a tool of the moment: off with Drawdoo.
        self.editor.mag.on = false;
        mouse::back();
        self.mag_shot = None;
        sys::clip_cursor(None);
        hooks::set_relative(false);
        self.relative = false;
        self.last_warp = None;
        self.cursors.reset();
        self.log_selection();
        self.active = false;
        self.peek = false;
        hooks::set_text(false);
        hooks::release_stuck_soon();
        hooks::set_active(false);
        self.draw.set_click_through(true);
        self.edit.hide();
        (self.on_panel, self.near, self.told) = (false, false, Told::default());
        self.tell_panels();
        self.with_button.clear();
        (self.esc, self.buttons) = (false, 0);
        if hide {
            self.visible = false;
        }
        self.flush();
        self.publish();
        self.force_render();
        log("deactivated");
        // Pinned pictures shown: on where they are.
        self.sync_pins();
    }

    /// The pictures shown over the programs, for Mindoo's recodoo (`covers` in the track `draw.view`, bit 256 while there are any):
    /// it looks at what is behind them. Looked at four times a second at most, told when they changed.
    fn sync_covers(&mut self) {
        if self.covers_at.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.covers_at = Instant::now();
        let mut known = true;
        let now: Vec<Value> = if !self.visible || self.peek || (guard::away() != guard::Away::No && !self.replay) || !self.editor.doc.objects.iter().any(|o| o.picture.is_some()) {
            Vec::new()
        } else {
            let on = self.active && !self.constrained;
            self.editor
                .picture_covers(on)
                .into_iter()
                .filter_map(|(id, what, b)| {
                    let o = self.editor.doc.get(id)?;
                    let file = self.store.idek.join(o.picture.as_ref()?.file.replace('/', "\\"));
                    let area = [b[0], b[1], b[2] - b[0], b[3] - b[1]].map(|v| v.round() as i32);
                    let called = self.store.id_of(id);
                    known &= called.is_some();
                    Some(json!({"object": called, "name": o.name, "what": what, "area": area, "file": slashes(&file)}))
                })
                .collect()
        };
        if known && now != self.covers {
            self.covers = now;
            self.publish();
        }
    }

    /// Where the sticky objects are (snips, and any object with Sticky on: their insides, open ones' strokes,
    /// every point's zone), while the drawings show: Drawdoo takes the mouse there while it is otherwise off.
    fn pin_rects(&mut self) -> Vec<[i32; 4]> {
        if !self.visible || self.peek || (guard::away() != guard::Away::No && !self.replay) {
            return Vec::new();
        }
        let m = 16.0 * self.editor.scale;
        self.editor.sticky_rects(m).into_iter().map(|b| [b[0].floor() as i32, b[1].floor() as i32, b[2].ceil() as i32, b[3].ceil() as i32]).collect()
    }

    /// Pins: on where pinned pictures are (and everywhere while a snip is drawn, a pin dragged or a menu is
    /// open), off elsewhere; fully off when there are none. Called after every change.
    fn sync_pins(&mut self) {
        if self.replay {
            return;
        }
        let rects = self.pin_rects();
        if !(self.active && !self.constrained) {
            let want = (self.editor.snipping() || !rects.is_empty()) && !dialogs::open();
            if want && !self.constrained {
                self.enter_constrained();
            } else if !want && self.constrained {
                self.leave_constrained();
            }
        }
        if !self.constrained {
            if self.pins.shown() {
                self.pins.hide();
                self.pins_veil.clear();
            }
            hooks::set_constrained(false, false, Vec::new());
            return;
        }
        let e = &self.editor;
        let grab = e.snipping() || e.busy() || e.creating() || !matches!(e.ui, Ui::None) || e.wants_text();
        let veil = if grab { vec![self.desktop] } else { rects.clone() };
        hooks::set_constrained(true, grab, rects);
        if veil != self.pins_veil || !self.pins.shown() {
            let (lx, ly, w, h) = (self.pins.x, self.pins.y, self.pins.w, self.pins.h);
            let px = self.pins.pixels();
            px.fill(0);
            for r in &veil {
                let (x0, x1) = ((r[0] - lx).clamp(0, w), (r[2] - lx).clamp(0, w));
                let (y0, y1) = ((r[1] - ly).clamp(0, h), (r[3] - ly).clamp(0, h));
                for y in y0..y1 {
                    let row = (y * w) as usize * 4;
                    for x in x0..x1 {
                        // Premultiplied BGRA: black at alpha 1.
                        px[row + x as usize * 4 + 3] = 1;
                    }
                }
            }
            self.pins.update(None);
            self.pins.show();
            self.pins.raise();
            self.pins_veil = veil;
        }
    }

    /// Pins only: Drawdoo on where its pinned pictures are; the drawing window stays click-through.
    fn enter_constrained(&mut self) {
        self.constrained = true;
        self.active = true;
        self.peek = false;
        hooks::set_constrained(true, true, Vec::new());
        hooks::set_active(true);
        let (x, y) = sys::cursor();
        self.update_screen_at(x, y);
        self.editor.now = sys::now_ms();
        self.editor.input(Input::Move { x: x as f64, y: y as f64 });
        self.publish();
        self.force_render();
        self.raise();
        log("pins on");
    }

    fn leave_constrained(&mut self) {
        self.editor.cancel_all();
        self.editor.effects.clear();
        sys::clip_cursor(None);
        hooks::set_relative(false);
        self.relative = false;
        self.last_warp = None;
        self.cursors.reset();
        self.constrained = false;
        self.active = false;
        hooks::set_text(false);
        hooks::set_constrained(false, false, Vec::new());
        hooks::release_stuck_soon();
        hooks::set_active(false);
        self.edit.hide();
        self.pins.hide();
        self.pins_veil.clear();
        self.flush();
        self.publish();
        self.force_render();
        log("pins off");
    }

    /// LWin+RButton (command 24): the snip, click, move, click: its first corner where the pointer is, the
    /// rectangle follows the pointer, a click sets the opposite corner and the screen under it becomes a sticky
    /// picture (in a snip idek); Drawdoo stays off everywhere else. Command 25 (its RButton let go) changes
    /// nothing.
    fn snip(&mut self) {
        if !self.visible {
            self.set_visible(true);
        }
        // Snips go to a snip idek of their own (snips\snip-#####): the open one while it is a snip idek holding
        // nothing but snips, else a new one (snipping no longer mixes into real work). The idek that was open
        // comes back if the snip ends with nothing.
        if !(self.store.in_snip_idek() && self.store.holds_only(&self.editor.doc, ed::Editor::is_snip)) {
            if self.snip_back.is_none() {
                self.snip_back = Some(self.store.idek.clone());
            }
            // The drawing on the screen stays there while the snip is drawn (the drawing window's picture as it was),
            // so a snip can hold it (F6: Snipped, Objects).
            if self.draw.shown() && !self.editor.doc.objects.is_empty() && self.snip_backdrop.is_none() {
                self.snip_backdrop = Some(self.draw.pixels().to_vec());
            }
            self.leave_current();
            self.store.new_snip_idek();
            let d = self.store.new_doc(sys::now_ms(), screen_space(&self.screens, self.desktop));
            self.show_doc(d, Vec::new());
            log(&format!("snip: a new snip space, {}", self.store.idek_name()));
        }
        if !self.active {
            self.enter_constrained();
        }
        // (A replay's snip starts where its script's pointer is.)
        let (x, y) = if self.replay { (self.editor.cursor.x as i32, self.editor.cursor.y as i32) } else { sys::cursor() };
        self.update_screen_at(x, y);
        self.editor.now = sys::now_ms();
        self.editor.input(Input::Move { x: x as f64, y: y as f64 });
        self.editor.begin_snip();
        self.effects();
        self.sync_pins();
        self.force_render();
        log("snip");
    }

    fn set_visible(&mut self, on: bool) {
        if on && !self.visible {
            self.take_in();
        }
        self.visible = on;
        self.publish();
        self.force_render();
    }

    fn force_render(&mut self) {
        self.draw_p.invalidate();
        self.edit_p.invalidate();
        self.editor.dirty = true;
        self.render();
    }

    /// Begins to save what is new. Nothing waits for the disk.
    fn save(&mut self) {
        self.save_due = None;
        let main = sys::thread_id();
        let ready = move || {
            unsafe { W::PostThreadMessageW(main, W::WM_NULL, 0, 0) };
        };
        self.store.start(&self.editor.doc, &self.editor.history, ready);
    }

    /// A save is done: what came of it. (Not while something is being drawn or dragged.)
    fn saved(&mut self, wait: bool) {
        if !wait && self.editor.busy() {
            return;
        }
        let idek = self.store.idek.clone();
        let Some(done) = self.store.finish(wait) else { return };
        let e = &mut self.editor;
        let was_new = !e.doc.on_disk;
        let moved = !was_new && (self.store.idek != idek || done.name != e.doc.name);
        match done.saved {
            Ok(joined) => {
                (e.doc.name, e.doc.on_disk, e.history.flushed) = (done.name, true, done.steps);
                if let Some((mut doc, mut ops)) = joined {
                    // Another program changed it too. What was done here meanwhile comes on top.
                    let flushed = ops.len();
                    ops.extend(draw_core::ops::again(&mut doc, &ops, &e.history.ops, done.steps, done.ids));
                    e.replace_doc(doc, ops);
                    e.history.flushed = flushed;
                    e.toast("Another program changed this drawdoo: what it did is in it now", 2500);
                }
                if !e.history.unflushed().is_empty() && self.save_due.is_none() {
                    self.save_due = Some(Instant::now() + Duration::from_millis(250));
                }
            }
            Err(err) => {
                log(&format!("save failed: {err}"));
                e.toast(format!("Drawdoo could not save: {err}"), 4000);
            }
        }
        if moved {
            self.moved();
        } else if was_new && self.editor.doc.on_disk {
            self.publish();
        }
        if let Some(l) = &self.panels {
            l.say(|n| n.saved = true);
        }
    }

    /// The drawdoo or its space has another name, which another program gave it.
    fn moved(&mut self) {
        self.editor.renamed_elsewhere(self.store.idek_name());
        self.renderer.base = self.store.idek.clone();
        self.publish();
    }

    /// Everything is on the disk when it returns (or could not be written).
    fn flush(&mut self) {
        self.saved(true);
        self.save();
        self.saved(true);
    }

    /// Leaving the drawdoo (and idek) open now: saved; an empty one goes (store.leave).
    fn leave_current(&mut self) {
        self.flush();
        self.store.leave(&self.editor.doc, &self.editor.history);
    }

    /// Shows a drawdoo of the open idek (after `leave_current` and the store's idek set).
    fn show_doc(&mut self, doc: drawdoo_edit::model::Doc, ops: Vec<drawdoo_edit::ops::Op>) {
        self.editor.replace_doc(doc, ops);
        self.editor.idek_name = self.store.idek_name();
        self.renderer.base = self.store.idek.clone();
        let n = self.editor.doc.objects.len();
        let label = self.file_label();
        let look = self.store.only_look().map(|why| format!(" · only to look at: {why}")).unwrap_or_default();
        self.editor.toast(format!("{} · {label} · {n} object{}{look}", self.store.idek_name(), if n == 1 { "" } else { "s" }), if look.is_empty() { 1800 } else { 6000 });
        self.publish();
        self.force_render();
    }

    /// CapsLock & g: a new idek with a new drawdoo in it.
    fn new_file(&mut self) {
        self.leave_current();
        self.store.new_idek();
        let d = self.store.new_doc(sys::now_ms(), screen_space(&self.screens, self.desktop));
        self.show_doc(d, Vec::new());
    }

    /// An idek (a folder): its drawdoo, or a new one.
    fn open_idek(&mut self, folder: &Path) {
        self.leave_current();
        let back = self.store.idek.clone();
        match self.store.open_idek(folder) {
            Ok(Some((doc, ops))) => self.show_doc(doc, ops),
            Ok(None) => {
                let d = self.store.new_doc(sys::now_ms(), screen_space(&self.screens, self.desktop));
                self.show_doc(d, Vec::new());
            }
            Err(e) => {
                self.store.idek = back;
                self.editor.toast(format!("Could not open {}: {e}", folder.display()), 3000);
            }
        }
    }

    /// An idek or a drawdoo chosen in the recent ideks menu (F1).
    fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            return self.open_idek(path);
        }
        // A drawdoo file: its folder is its idek.
        if self.editor.doc.on_disk && self.store.path_of(&self.editor.doc.name) == path { self.flush() } else { self.leave_current() }
        match self.store.load(path) {
            Ok((doc, ops)) => self.show_doc(doc, ops),
            Err(e) => self.editor.toast(format!("Could not open {e}"), 3000),
        }
    }

    /// Somebody may have drawn on it elsewhere while this was off, as on a canvas.
    fn take_in(&mut self) {
        if self.editor.busy() {
            return;
        }
        self.flush();
        if !self.store.has_news(&self.editor.doc) {
            return;
        }
        match self.store.load(&self.store.path_of(&self.editor.doc.name)) {
            Ok((doc, ops)) => {
                self.editor.replace_doc(doc, ops);
                self.publish();
            }
            Err(e) => log(&format!("what is new in it could not be read: {e}")),
        }
    }

    /// It goes on on a canvas: everything is in its file, and nothing of it is over the screen any more.
    fn to_canvas(&mut self) {
        let was = self.active && !self.constrained;
        self.deactivate(true);
        self.flush();
        match self.store.make(&mut self.editor.doc) {
            Ok(p) => {
                self.publish();
                if let Some(l) = &self.panels {
                    l.say(|n| n.goes = Some(p));
                }
            }
            Err(e) => {
                if was {
                    self.activate();
                }
                self.editor.toast(format!("It can't go onto a canvas: {e}"), 4000);
            }
        }
    }

    /// F1: the ideks changed last, for the editor's menu.
    fn list_recent(&mut self) {
        self.flush();
        let cur = self.store.idek.clone();
        let files = self
            .store
            .recent(100)
            .into_iter()
            .map(|r| ed::RecentFile { current: r.path == cur, name: r.name, path: r.path.display().to_string(), when: ago(r.modified), objects: r.objects })
            .collect();
        self.editor.show_recent(files);
    }

    /// Space+N, I: the idek's folder renamed.
    fn rename_idek(&mut self, wanted: &str) {
        self.flush();
        let old = self.store.idek_name();
        match self.store.rename_idek(wanted) {
            Ok(name) => {
                self.editor.idek_renamed(&old, &name);
                if let Some(why) = store::why_other(wanted, &name) {
                    self.editor.toast(why, 4000);
                }
                self.renderer.base = self.store.idek.clone();
                self.publish();
            }
            Err(e) => self.editor.toast(format!("The space could not be renamed. {e}"), 4000),
        }
    }

    /// F3's menu: a Windows dialog (Drawdoo lets the keyboard and mouse go meanwhile).
    fn start_dialog(&mut self, what: ed::Dialog) {
        self.flush();
        // Off while it is open, the pins too (a click on the dialog over a pin would be theirs).
        dialogs::begin();
        self.dialog_resume = self.active && !self.constrained;
        if self.active {
            self.deactivate(false);
        }
        let folder = if matches!(what, ed::Dialog::SaveIdekAs | ed::Dialog::OpenIdek | ed::Dialog::ImportIdek | ed::Dialog::ImportDrawdoos) { self.store.dir.clone() } else { dirs_pictures() };
        let name = format!("{} copy", self.store.idek_name());
        dialogs::start(what, sys::thread_id(), folder, name);
    }

    /// A dialog closed: what was chosen is done, and Drawdoo comes back on.
    fn dialog_done(&mut self) {
        let Some((what, paths)) = dialogs::take() else { return };
        if self.dialog_resume {
            self.activate();
        }
        self.editor.now = sys::now_ms();
        if paths.is_empty() {
            self.editor.toast("Nothing chosen", 900);
            return;
        }
        match what {
            ed::Dialog::OpenIdek => self.open_idek(&paths[0]),
            ed::Dialog::SaveIdekAs => {
                self.flush();
                match self.store.save_idek_as(&paths[0], &self.editor.doc) {
                    Ok(name) => {
                        self.editor.idek_name = name.clone();
                        self.renderer.base = self.store.idek.clone();
                        self.editor.toast(format!("Saved as the space {name}: it is the one open now"), 2200);
                        self.publish();
                    }
                    Err(e) => self.editor.toast(format!("Could not save the space: {e}"), 3000),
                }
            }
            ed::Dialog::ImportIdek => self.import_idek(paths[0].clone()),
            ed::Dialog::ImportDrawdoos => self.import_drawdoos(&paths, "drawdoo files"),
            ed::Dialog::ImportPictures => self.import_pictures(&paths),
        }
        self.effects();
        self.force_render();
    }

    /// Another idek's drawdoos' objects and its loose pictures added to this one (it stays as it is).
    fn import_idek(&mut self, folder: PathBuf) {
        {
            {
                let files: Vec<PathBuf> = draw_core::file::drawdoos(&folder).into_iter().map(|d| d.path).collect();
                let name = folder.file_name().and_then(|n| n.to_str()).unwrap_or("a space").to_string();
                self.import_drawdoos(&files, &format!("the space {name}"));
                // Its pictures not used by its drawdoos come too.
                if let Ok(rd) = std::fs::read_dir(folder.join("pictures")) {
                    let used: Vec<String> = self.editor.doc.objects.iter().filter_map(|o| o.picture.as_ref().and_then(|p| p.source.clone())).collect();
                    let loose: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| clipboard::is_picture(p) && !used.iter().any(|u| Path::new(u) == p.as_path())).collect();
                    if !loose.is_empty() {
                        self.import_pictures(&loose);
                    }
                }
            }
        }
    }

    /// Drawdoo files' objects added to the open drawdoo (their pictures copied into this idek).
    fn import_drawdoos(&mut self, files: &[PathBuf], what: &str) {
        let mut objs = Vec::new();
        for f in files {
            match store::Store::read(f) {
                Ok(doc) => {
                    for mut o in doc.objects {
                        if let Some(pic) = o.picture.as_mut() {
                            let src = f.parent().map(|d| d.join(pic.file.replace('/', "\\"))).unwrap_or_default();
                            match self.store.add_picture(&src, &self.editor.doc) {
                                Ok(rel) => {
                                    if pic.source.is_none() {
                                        pic.source = Some(src.display().to_string());
                                    }
                                    pic.file = rel;
                                }
                                Err(e) => {
                                    log(&format!("import: {e}"));
                                    continue;
                                }
                            }
                        }
                        objs.push(o);
                    }
                }
                Err(e) => log(&format!("import: {e}")),
            }
        }
        let n = self.editor.import_objects(objs, what);
        if n == 0 {
            self.editor.toast(format!("Nothing to import from {what}"), 1500);
        }
    }

    /// Picture files, each a picture (copied into the idek; where it came from kept).
    fn import_pictures(&mut self, files: &[PathBuf]) {
        let mut k = 0.0;
        for f in files {
            let Some((w, h)) = clipboard::picture_size(f) else {
                self.editor.toast(format!("{} is not a picture Drawdoo can read", f.display()), 2500);
                continue;
            };
            match self.store.add_picture(f, &self.editor.doc) {
                Ok(rel) => {
                    let c = self.editor.cursor;
                    self.editor.cursor = drawdoo_edit::geom::v(c.x + k, c.y + k);
                    self.editor.add_picture(rel, w, h, Some(f.display().to_string()), false);
                    self.editor.cursor = c;
                    k += 24.0 * self.editor.scale;
                }
                Err(e) => self.editor.toast(format!("Could not copy the picture: {e}"), 2500),
            }
        }
    }

    /// Ctrl+V: picture files or an image as pictures, an idek folder merged into this idek, else the objects
    /// copied in Drawdoo.
    fn paste(&mut self) {
        match clipboard::read(self.msg_hwnd) {
            Some(clipboard::Clip::Idek(dir)) => {
                self.import_idek(dir);
                self.effects();
                self.force_render();
            }
            Some(clipboard::Clip::Object { object, file }) => self.paste_object(*object, &file),
            Some(_) => self.paste_picture(),
            None => self.editor.paste(),
        }
    }

    /// Every window of Drawdoo's in or out of screen recordings as F6 says (`capture`).
    fn apply_capture(&mut self) {
        let c = self.editor.capture;
        sys::exclude_from_capture(self.draw.hwnd, !c.objects_recorded());
        sys::exclude_from_capture(self.edit.hwnd, !c.widgets_recorded());
        if let Some(m) = &self.mag_layer {
            sys::exclude_from_capture(m.hwnd, !c.magnifier_recorded());
        }
        CAP_BITS.with(|b| b.set(c.bits()));
    }

    /// The screen without any of Drawdoo's windows in a rectangle of the desktop: RGBA, w x h. They step out of the
    /// screen copy for that moment (a recording misses the recorded ones for it), then back as F6 says.
    /// (Until 2026-12-04 the drawing and editing windows came back *into* every copy after it: the editing marks
    /// were in recordings after the first G or snip.)
    fn capture_under(&mut self, x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
        self.capture_with(x, y, w, h, None, false)
    }

    /// `capture_under`, with Mindoo's widgets in (`mindoo` Some(true)) or out of (Some(false)) the copy for that
    /// moment when that isn't how they are already, and Umodo's panels in it or not (`panels`).
    fn capture_with(&mut self, x: i32, y: i32, w: i32, h: i32, mindoo: Option<bool>, panels: bool) -> Option<Vec<u8>> {
        for hw in [Some(self.draw.hwnd), Some(self.edit.hwnd), self.mag_layer.as_ref().map(|l| l.hwnd)].into_iter().flatten() {
            sys::exclude_from_capture(hw, true);
        }
        // Umodo has to hear of it, and its windows show that with their next picture.
        let other = self.panels_shown() && panels != self.editor.capture.widgets_recorded();
        if other {
            self.panels_in = Some(panels);
            self.tell_panels();
        }
        let asked = match (mindoo, mindoo_recorded()) {
            (Some(want), Some(now)) if want != now => mindoo_cmd(33, if want { 1 } else { 2 }).is_some(),
            _ => false,
        };
        std::thread::sleep(Duration::from_millis(if other { 200 } else { 80 }));
        let shot = sys::capture_rgba(x, y, w, h);
        if asked {
            mindoo_cmd(33, 0);
        }
        if self.panels_in.take().is_some() {
            self.tell_panels();
        }
        self.apply_capture();
        shot
    }

    /// Drawdoo's own windows' pixels (premultiplied BGRA, as shown) over `rgba` (straight RGBA, opaque: a copy
    /// of the screen at desktop `x`, `y`, `w` x `h`), the windows chosen: the drawing, the widgets (the editing
    /// window), the magnifier, in their order on the screen.
    #[allow(clippy::too_many_arguments)]
    fn composite_layers(&mut self, rgba: &mut [u8], x: i32, y: i32, w: i32, h: i32, objects: bool, widgets: bool, magnifier: bool) {
        let mut layers: Vec<&mut Layer> = Vec::new();
        if objects && self.draw.shown() {
            layers.push(&mut self.draw);
        }
        if widgets && self.edit.shown() {
            layers.push(&mut self.edit);
        }
        if magnifier {
            if let Some(m) = self.mag_layer.as_mut().filter(|m| m.shown()) {
                layers.push(m);
            }
        }
        for l in layers {
            let (lx, ly, lw, lh) = (l.x, l.y, l.w, l.h);
            let px = l.pixels();
            let (x0, y0) = (x.max(lx), y.max(ly));
            let (x1, y1) = ((x + w).min(lx + lw), (y + h).min(ly + lh));
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let s = (((yy - ly) * lw + (xx - lx)) * 4) as usize;
                    let a = px[s + 3] as u32;
                    if a == 0 {
                        continue;
                    }
                    let d = (((yy - y) * w + (xx - x)) * 4) as usize;
                    let inv = 255 - a;
                    // BGRA premultiplied over RGBA: out = src + dst * (1 - a).
                    rgba[d] = (px[s + 2] as u32 + (rgba[d] as u32 * inv + 127) / 255).min(255) as u8;
                    rgba[d + 1] = (px[s + 1] as u32 + (rgba[d + 1] as u32 * inv + 127) / 255).min(255) as u8;
                    rgba[d + 2] = (px[s] as u32 + (rgba[d + 2] as u32 * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// G, Space+G: the screen under an object (without the drawdoo) becomes its picture; outside a shape
    /// that is not a rectangle the image is see-through.
    fn grab_picture(&mut self, id: u64) {
        let Some(o) = self.editor.doc.get(id).cloned() else { return };
        let geo = ed::make_geo(&o, self.editor.scale);
        if geo.samples.len() < 3 {
            return;
        }
        let b = drawdoo_edit::geom::bounds(&geo.samples);
        let d = self.desktop;
        let (x0, y0) = ((b[0].floor() as i32).max(d[0]), (b[1].floor() as i32).max(d[1]));
        let (x1, y1) = ((b[2].ceil() as i32).min(d[2]), (b[3].ceil() as i32).min(d[3]));
        let (w, h) = (x1 - x0, y1 - y0);
        if w < 2 || h < 2 {
            self.editor.toast("Too small to make a picture of", 1200);
            return;
        }
        let snip = self.editor.snip_taking() == Some(id);
        let shot = if snip { self.snip_capture(id, x0, y0, w, h) } else { self.capture_under(x0, y0, w, h) };
        let Some(mut rgba) = shot else {
            self.editor.toast("Could not take the screenshot", 2000);
            return;
        };
        let rect = matches!(o.kind, drawdoo_edit::model::Kind::Rectangle | drawdoo_edit::model::Kind::Square | drawdoo_edit::model::Kind::Picture) && o.points.len() == 4;
        if !rect {
            // Outside the shape: see-through (each row's spans inside the outline, even-odd).
            let poly: Vec<(f64, f64)> = geo.samples.iter().map(|s| (s.p.x - x0 as f64, s.p.y - y0 as f64)).collect();
            for row in 0..h {
                let yc = row as f64 + 0.5;
                let mut xs: Vec<f64> = Vec::new();
                for k in 0..poly.len() {
                    let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                    if (a.1 <= yc) != (b.1 <= yc) {
                        xs.push(a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
                xs.sort_by(|a, b| a.total_cmp(b));
                for col in 0..w {
                    let xc = col as f64 + 0.5;
                    let inside = xs.iter().filter(|x| **x < xc).count() % 2 == 1;
                    if !inside {
                        rgba[((row * w + col) * 4 + 3) as usize] = 0;
                    }
                }
            }
        }
        let Some(png) = clipboard::encode_png(w as u32, h as u32, &rgba) else { return };
        let stem = format!("grabbed {}", sys::now_ms());
        self.editor.now = sys::now_ms();
        match self.store.add_picture_bytes(&png, &stem, &self.editor.doc) {
            Ok(rel) => {
                self.editor.grabbed(id, rel, w as u32, h as u32, drawdoo_edit::geom::v(x0 as f64, y0 as f64));
                // On the clipboard too, as snipping tools do (2026-12-25; not CapsLock+D's, `screenshot_picture`).
                if !self.copy_picture(id) {
                    self.editor.toast("The picture is here, but another program holds the clipboard: Right-click, Copy image", 3000);
                }
                self.effects();
                self.force_render();
            }
            Err(e) => self.editor.toast(format!("Could not save the picture: {e}"), 2500),
        }
    }

    /// The snip's picture: the screen under it with what F6 says a snip holds (Drawdoo's objects, widgets,
    /// magnifier, Mindoo's widgets), its own frame never.
    fn snip_capture(&mut self, id: u64, x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
        let c = self.editor.capture;
        // The frame and its marks out of both windows first (they would be in the picture).
        self.hide_obj = Some(id);
        self.editor.dirty = true;
        self.render();
        let mindoo = mindoo_recorded().map(|_| c.snip_mindoo());
        let mut shot = self.capture_with(x, y, w, h, mindoo, c.snip_widgets());
        if let Some(px) = shot.as_mut() {
            self.composite_layers(px, x, y, w, h, c.snip_objects(), c.snip_widgets(), c.snip_magnifier());
        }
        self.hide_obj = None;
        self.editor.dirty = true;
        shot
    }

    /// A picture switched to Clip: what shows of it (mirrored tiles or edge pixels too), drawn into a new
    /// image that then sits on its points.
    fn bake_picture(&mut self, id: u64) {
        let Some(o) = self.editor.doc.get(id).cloned() else { return };
        let geo = ed::make_geo(&o, self.editor.scale);
        if geo.samples.len() < 3 {
            return;
        }
        let b = drawdoo_edit::geom::bounds(&geo.samples);
        let (x0, y0) = (b[0].floor(), b[1].floor());
        let (w, h) = (((b[2].ceil() - x0) as i32).max(1), ((b[3].ceil() - y0) as i32).max(1));
        let Some(mut surface) = skia_safe::surfaces::raster_n32_premul((w, h)) else { return };
        {
            let c = surface.canvas();
            c.clear(skia_safe::Color::TRANSPARENT);
            c.translate((-x0 as f32, -y0 as f32));
            let mut plain = o.clone();
            if let Some(p) = plain.picture.as_mut() {
                p.opacity = 100.0;
                p.hsv = [0.5, 1.0, 1.0];
            }
            render::draw_picture(c, &plain, &geo, &self.store.idek);
        }
        let img = surface.image_snapshot();
        let Some(data) = img.encode(None, skia_safe::EncodedImageFormat::PNG, 100) else { return };
        let stem = format!("baked {}", sys::now_ms());
        self.editor.now = sys::now_ms();
        match self.store.add_picture_bytes(data.as_bytes(), &stem, &self.editor.doc) {
            Ok(rel) => {
                self.editor.baked(id, rel, w as u32, h as u32, drawdoo_edit::geom::v(x0, y0));
                self.effects();
                self.force_render();
            }
            Err(e) => self.editor.toast(format!("Could not save the picture: {e}"), 2500),
        }
    }

    /// The clipboard's picture(s).
    fn paste_picture(&mut self) {
        match clipboard::read(self.msg_hwnd) {
            Some(clipboard::Clip::Files(files)) => self.import_pictures(&files),
            Some(clipboard::Clip::Idek(_)) => {}
            Some(clipboard::Clip::Object { object, file }) => self.paste_object(*object, &file),
            Some(clipboard::Clip::Image { png, w, h, source }) => {
                let stem = format!("pasted {}", sys::now_ms());
                match self.store.add_picture_bytes(&png, &stem, &self.editor.doc) {
                    Ok(rel) => {
                        self.editor.add_picture(rel, w, h, source, false);
                    }
                    Err(e) => self.editor.toast(format!("Could not save the picture: {e}"), 2500),
                }
            }
            None => self.editor.toast("No picture on the clipboard (an image, or picture files copied)", 1800),
        }
    }

    /// A picture Drawdoo put on the clipboard (a snip, "Copy image"): another one like it, centred on the pointer.
    /// From another idek, its image is copied into this one.
    fn paste_object(&mut self, mut o: drawdoo_edit::model::Object, file: &Path) {
        let Some(pic) = o.picture.as_mut() else { return };
        let rel = match file.strip_prefix(&self.store.idek) {
            Ok(r) => Ok(r.display().to_string().replace('\\', "/")),
            Err(_) => self.store.add_picture(file, &self.editor.doc),
        };
        match rel {
            Ok(r) => {
                pic.file = r;
                self.editor.paste_objects(std::slice::from_ref(&o), false);
            }
            Err(e) => self.editor.toast(format!("Could not copy the picture: {e}"), 2500),
        }
    }

    /// A picture on the clipboard: for other programs its image as it shows, for Drawdoo the object itself.
    /// (A replay leaves the user's clipboard alone unless its script says `clipboard on`.)
    fn copy_picture(&mut self, id: u64) -> bool {
        if self.replay && !self.replay_clipboard {
            return true;
        }
        let Some(o) = self.editor.doc.get(id).cloned() else { return false };
        let Some(file) = o.picture.as_ref().map(|p| self.store.idek.join(p.file.replace('/', "\\"))) else { return false };
        let Some((w, h, rgba, png)) = self.picture_as_shown(&o, &file) else { return false };
        let ok = clipboard::set_image(self.msg_hwnd, w, h, &rgba, &png, &clipboard::text_of(&o, &file));
        log(&format!("{} ({w} x {h}) {} the clipboard", o.name, if ok { "copied to" } else { "could not be copied to" }));
        ok
    }

    /// A picture's image as it shows, without its line and opacity: w, h, RGBA, PNG. Whole and undistorted, its
    /// colours unchanged: the image file's own pixels. Else (cropped or tiled in Mirror and Edge, distorted, its
    /// colours changed) drawn, at the image's own resolution where it can be.
    fn picture_as_shown(&mut self, o: &drawdoo_edit::model::Object, file: &Path) -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
        let pic = o.picture.as_ref()?;
        if pic.hsv == [0.5, 1.0, 1.0] && ed::shows_whole_image(o) {
            let bytes = std::fs::read(file).ok()?;
            let (w, h, rgba) = clipboard::decode(&bytes)?;
            let png = if bytes.starts_with(b"\x89PNG") { bytes } else { clipboard::encode_png(w, h, &rgba)? };
            return Some((w, h, rgba, png));
        }
        let geo = ed::make_geo(o, self.editor.scale);
        if geo.samples.len() < 3 {
            return None;
        }
        // Its outline without the line's own width.
        let b = geo.samples.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, s| [b[0].min(s.p.x), b[1].min(s.p.y), b[2].max(s.p.x), b[3].max(s.p.y)]);
        // How many of the image's pixels one of the screen's shows (a picture shown small is not copied small).
        let k = ed::image_scale(o).clamp(0.05, 8.0).min(8000.0 / (b[2] - b[0]).max(b[3] - b[1]).max(1.0));
        let (w, h) = ((((b[2] - b[0]) * k).round() as i32).max(1), (((b[3] - b[1]) * k).round() as i32).max(1));
        let mut surface = skia_safe::surfaces::raster_n32_premul((w, h))?;
        {
            let c = surface.canvas();
            c.clear(skia_safe::Color::TRANSPARENT);
            c.scale((k as f32, k as f32));
            c.translate((-b[0] as f32, -b[1] as f32));
            let mut plain = o.clone();
            plain.picture.as_mut()?.opacity = 100.0;
            render::draw_picture(c, &plain, &geo, &self.store.idek);
        }
        let png = surface.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None)?.as_bytes().to_vec();
        let (w, h, rgba) = clipboard::decode(&png)?;
        Some((w, h, rgba, png))
    }

    /// CapsLock+D: the screen (without the drawdoo) as a picture under everything (Drawdoo off: in a new idek).
    fn screenshot_picture(&mut self) {
        if !self.active || self.constrained {
            self.new_file();
            self.activate();
        }
        let d = self.desktop;
        // Drawdoo's windows are left out of the shot (on the screen they stay as they are).
        let shot = self.capture_under(d[0], d[1], d[2] - d[0], d[3] - d[1]);
        let Some(rgba) = shot else {
            self.editor.toast("Could not take the screenshot", 2000);
            return;
        };
        let (w, h) = ((d[2] - d[0]) as u32, (d[3] - d[1]) as u32);
        let Some(png) = clipboard::encode_png(w, h, &rgba) else { return };
        let stem = format!("screen {}", sys::now_ms());
        self.editor.now = sys::now_ms();
        match self.store.add_picture_bytes(&png, &stem, &self.editor.doc) {
            Ok(rel) => {
                self.editor.add_picture(rel, w, h, Some(ed::SCREEN_SOURCE.into()), true);
                self.effects();
                self.force_render();
            }
            Err(e) => self.editor.toast(format!("Could not save the screenshot: {e}"), 2500),
        }
    }

    /// The eyedropper: the pixels round the pointer, captured whenever it moved.
    fn update_loupe(&mut self) {
        if !self.editor.sampling() {
            return;
        }
        let (x, y) = (self.editor.cursor.x.round() as i32, self.editor.cursor.y.round() as i32);
        if self.editor.loupe.as_ref().is_some_and(|l| l.at == (x, y)) {
            return;
        }
        if let Some(mut rgb) = sys::screen_pixels(x, y, LOUPE_N) {
            self.as_shown(&mut rgb, x - LOUPE_N / 2, y - LOUPE_N / 2, LOUPE_N);
            self.editor.loupe = Some(ed::Loupe { n: LOUPE_N as usize, at: (x, y), rgb });
            self.editor.dirty = true;
        }
    }

    /// A copy of the screen (`n` pixels a row, its top left at `x`, `y`) turned into the colours themselves: the
    /// drawing window's veil taken off (it darkens white to 254), and, while the drawing is left out of recordings
    /// (F6), so of the copy too, the drawing put on.
    fn as_shown(&mut self, rgb: &mut [[u8; 3]], x: i32, y: i32, n: i32) {
        if !self.draw.shown() {
            return;
        }
        let recorded = self.editor.capture.objects_recorded();
        let (lx, ly, lw, lh) = (self.draw.x, self.draw.y, self.draw.w, self.draw.h);
        let px = self.draw.pixels();
        for (i, c) in rgb.iter_mut().enumerate() {
            let (xx, yy) = (x + i as i32 % n - lx, y + i as i32 / n - ly);
            if xx < 0 || yy < 0 || xx >= lw || yy >= lh {
                continue;
            }
            let o = ((yy * lw + xx) * 4) as usize;
            // Premultiplied BGRA; black at alpha 1: only the veil.
            let p = [px[o], px[o + 1], px[o + 2], px[o + 3]];
            if p == [0, 0, 0, 1] {
                if recorded {
                    *c = drawdoo_edit::readout::unveiled(*c);
                }
            } else if !recorded {
                let over = |s: u8, d: u8| (s as u32 + (d as u32 * (255 - p[3] as u32) + 127) / 255).min(255) as u8;
                *c = [over(p[2], c[0]), over(p[1], c[1]), over(p[0], c[2])];
            }
        }
    }

    /// The pointer's pixel.
    fn pointer_at(&self) -> (i32, i32) {
        (self.editor.cursor.x.round() as i32, self.editor.cursor.y.round() as i32)
    }

    /// Whether the panels, the tips bar and the cheat sheet are there.
    fn panels_shown(&self) -> bool {
        self.panels.is_some() && self.active && !self.constrained && !self.peek
    }

    /// The colour under the pointer changed (`pixel`): the tips bar shows it, and a panel.
    fn pixel_seen(&mut self) {
        let Some((at, c)) = pixel::take() else { return };
        self.set_pixel(at, c);
        self.changed = true;
    }

    /// The panels get what is drawn, if they wait for it. What was done there is carried out once it is back.
    fn lend(&mut self) {
        let Some(panels) = self.panels.clone() else { return };
        for c in panels.commands() {
            self.command(c, 0);
        }
        let told = panels.told();
        if told != self.told && self.panels_shown() {
            self.told = told;
            let (x, y) = self.pointer_at();
            self.update_screen_at(x, y);
            self.text_keys();
        }
        if !panels.asked() {
            return;
        }
        let Some((ed, store)) = self.spare.take() else { return };
        self.editor.now = sys::now_ms();
        let open = self.editor.doc.on_disk.then(|| self.store.path_of(&self.editor.doc.name));
        let loan = Loan { ed: std::mem::replace(&mut self.editor, ed), store: std::mem::replace(&mut self.store, store), tools: self.tools, pick: self.pick };
        let Some(back) = panels.serve(loan, sys::answer) else {
            log("what was lent didn't come back: the drawdoo is opened again");
            if let Some(p) = open {
                self.open_path(&p);
            }
            return;
        };
        self.spare = Some((std::mem::replace(&mut self.editor, back.ed), std::mem::replace(&mut self.store, back.store)));
        (self.tools, self.pick) = (back.tools, back.pick);
        self.effects();
        self.views_changed();
        self.text_keys();
    }

    /// The panels hear how it is here: on which screen they are to be, and that something is another than before.
    fn tell_panels(&mut self) {
        let Some(panels) = &self.panels else { return };
        let e = &self.editor;
        let on = self.panels_shown().then(|| Screen { at: e.monitor.map(|v| v.round() as i32), scale: e.scale as f32, hidden: !self.panels_in.unwrap_or(e.capture.widgets_recorded()), tips: e.tips, raised: self.raised });
        // While the mouse is on one or a field is written in, they follow at once.
        let now = self.changed && on.is_some() && (self.on_panel || self.told.keys || self.changed_at.elapsed() >= CALM);
        if now {
            self.changed = false;
            self.changed_at = Instant::now();
        }
        panels.say(|n| {
            n.on = on;
            n.changed |= now;
        });
        hooks::set_panels(on.is_some(), self.mouse_taken());
    }

    fn say_did(&self, d: Did) {
        if let Some(p) = &self.panels {
            p.say(|n| {
                // Only where the mouse is now counts.
                if matches!((&d, n.did.last()), (Did::Near(..), Some(Did::Near(..)))) {
                    n.did.pop();
                }
                n.did.push(d);
            });
        }
    }

    /// Near an edge of the screen, the panel there is told where the pointer is.
    fn look_near(&mut self, x: i32, y: i32) {
        let ([l, t, r, b], by) = (self.editor.monitor, NEAR * self.editor.scale);
        let (fx, fy) = (x as f64, y as f64);
        let near = self.panels_shown() && !self.mouse_taken() && (fx - l < by || fy - t < by || r - fx <= by || b - fy <= by);
        if near {
            self.say_did(Did::Near(x, y));
        } else if self.near {
            self.say_did(Did::Far);
        }
        self.near = near;
    }

    /// A text field open (renaming, a colour field) or a menu, a field in a panel, the cheat sheet: every key is Drawdoo's;
    /// else only those it uses.
    fn text_keys(&self) {
        hooks::set_text(self.active && (self.editor.wants_text() || self.editor.menu_open() || (self.panels_shown() && self.told.keys)));
    }

    /// The mouse belongs to what is drawn or dragged. A line that goes on without a button or a key being held leaves it to the
    /// panels, where there are some.
    fn mouse_taken(&self) -> bool {
        self.relative || self.buttons > 0 || (self.editor.busy() && self.editor.held_any())
    }

    /// The pointer looks as what it is on wants it.
    fn point(&mut self) {
        if !self.active || self.replay {
            return;
        }
        if self.on_panel {
            self.cursors.reset();
        } else {
            self.cursors.show(self.editor.cursor_shape(), self.editor.scale);
        }
    }

    /// An input on the drawing.
    fn give(&mut self, ev: Input) {
        if let Input::Button { b, down } = ev {
            if down && self.panels_shown() && self.told.keys {
                // A click beside takes the keyboard from a field.
                let (x, y) = self.pointer_at();
                self.say_did(Did::Beside(x, y));
            }
            let bit = 1 << b as u8;
            self.buttons = if down { self.buttons | bit } else { self.buttons & !bit };
        }
        match ev {
            Input::Button { b: ed::Btn::L, down } if self.press(down) => {}
            ev => self.editor.input(ev),
        }
    }

    /// The left button does what the panels have chosen for it. False: what it usually does.
    fn press(&mut self, down: bool) -> bool {
        if !down {
            return !self.with_button.is_empty() && self.tools.press(&mut self.editor, &mut self.with_button, false);
        }
        if self.panels.is_none() || self.editor.busy() || !matches!(self.editor.ui, Ui::None) || self.editor.held_any() {
            return false;
        }
        if let Some(fill) = self.pick.take() {
            let at = self.pointer_at();
            if let Some(c) = pixel::look(at) {
                self.set_pixel(at, c);
            }
            Tools::take_color(&mut self.editor, fill);
            return true;
        }
        self.tools.press(&mut self.editor, &mut self.with_button, true)
    }

    /// A key goes down or up.
    fn give_key(&mut self, k: u16, down: bool) {
        // Esc+Alt is the cheat sheet, as everywhere in Umodo. Esc alone acts when it goes up, if there is nothing to give up.
        let theirs = self.panels_shown() && self.told.keys;
        let waits = self.panels_shown() && !self.editor.busy() && matches!(self.editor.ui, Ui::None) && !theirs;
        if k == ed::vk::ESC && down && (waits || self.esc) {
            self.esc = true;
            return;
        }
        if self.esc {
            if k == ed::vk::ESC {
                self.esc = false;
                self.editor.input(Input::Key { vk: k, down: true });
                self.editor.input(Input::Key { vk: k, down: false });
                return;
            }
            self.esc = false;
            if down && matches!(k, ed::vk::LALT | 0xA5) {
                self.command(11, 0);
                return;
            }
        }
        if theirs {
            self.say_did(self.key_for_them(k, down));
            // What was held before the field had the keyboard is let go for the drawing too.
            if !down {
                self.editor.input(Input::Key { vk: k, down });
            }
            return;
        }
        let text = down && self.editor.wants_text();
        let chars = if text { sys::key_text(k, &self.keys) } else { None };
        self.editor.input(Input::Key { vk: k, down });
        if let Some(s) = chars.filter(|_| self.editor.wants_text()) {
            s.chars().for_each(|c| self.editor.input(Input::Char(c)));
        }
    }

    /// What a key is to a field or the cheat sheet.
    fn key_for_them(&self, k: u16, down: bool) -> Did {
        let held = |all: [u16; 3]| all.iter().any(|v| self.keys.contains(v));
        let mods = [held([0x10, 0xA0, 0xA1]), held([0x11, 0xA2, 0xA3]), held([0x12, 0xA4, 0xA5])];
        let [_, ctrl, alt] = mods;
        match k {
            0x43 if down && ctrl && !alt => Did::Copy,
            0x58 if down && ctrl && !alt => Did::Cut,
            0x56 if down && ctrl && !alt => Did::Paste(clipboard::text(self.msg_hwnd).unwrap_or_default().replace("\r\n", "\n")),
            _ => {
                // AltGr is both of them.
                let text = if down && ctrl == alt { sys::key_text(k, &self.keys) } else { None };
                Did::Key { vk: k, down, text: text.filter(|t| !t.chars().any(char::is_control)), mods }
            }
        }
    }

    fn set_pixel(&mut self, at: (i32, i32), c: [u8; 3]) {
        let mut c = [c];
        self.as_shown(&mut c, at.0, at.1, 1);
        self.editor.pixel = Some(c[0]);
    }

    /// vkC0+C: the colour under the pointer, looked at now, on the clipboard as text.
    fn copy_color(&mut self) {
        let at = self.pointer_at();
        let Some(c) = pixel::look(at) else {
            self.editor.toast("Could not read the colour under the pointer", 2000);
            return;
        };
        self.set_pixel(at, c);
        let f = self.editor.readout.copy;
        let text = f.text(self.editor.pixel.unwrap_or(c));
        // (A replay leaves the clipboard alone unless told otherwise.)
        let ok = (self.replay && !self.replay_clipboard) || clipboard::set_text(self.msg_hwnd, &text);
        self.editor.toast(if ok { format!("Copied {}: {text}", f.label()) } else { "Could not copy the colour (another program holds the clipboard)".into() }, 1500);
    }

    /// F1's magnifier: the screen under it copied (as it is shown: programs and Drawdoo's drawing, not its
    /// editing layer, which holds the magnifier itself) when the pointer moved or `MAG_REFRESH` went by.
    fn update_magnifier(&mut self) {
        let e = &self.editor;
        if !(e.mag.on && self.active && !self.constrained) {
            mouse::back();
            if self.mag_shot.take().is_some() {
                self.editor.dirty = true;
            }
            return;
        }
        let n = ((e.mag.size * e.scale / e.mag.zoom).ceil() as i32 + 2).max(4);
        let at = (e.cursor.x.floor() as i32, e.cursor.y.floor() as i32);
        if self.mag_at.elapsed() < MAG_REFRESH && self.mag_shot.as_ref().is_some_and(|m| m.0 == n && m.1 == at) {
            return;
        }
        if let Some(mut px) = sys::capture_rgba(at.0 - n / 2, at.1 - n / 2, n, n) {
            // The copy holds what recordings show; Drawdoo's objects and widgets they leave out are added when the
            // magnifier is to show them (F6).
            let c = self.editor.capture;
            let objects = c.mag_shows_objects() && !c.objects_recorded();
            let widgets = c.mag_shows_widgets() && !c.widgets_recorded();
            if objects || widgets {
                self.composite_layers(&mut px, at.0 - n / 2, at.1 - n / 2, n, n, objects, widgets, false);
            }
            self.mag_shot = Some((n, at, px));
            self.mag_at = Instant::now();
            self.editor.dirty = true;
        }
    }

    /// F1's magnifier in its own window (in or out of recordings by itself, F6): centred on the pointer, or, while
    /// it is recorded, beside it (on it, its window would be in the screen it copies: it would magnify itself).
    fn render_magnifier(&mut self) {
        let e = &self.editor;
        let s = e.scale;
        let want = self.mag_shot.as_ref().filter(|_| e.mag.on && self.active && !self.constrained && !self.peek);
        let Some((n, at, px)) = want else {
            if let Some(l) = &mut self.mag_layer {
                l.hide();
            }
            return;
        };
        let (n, at) = (*n, *at);
        let d = e.mag.size * s;
        let beside = e.capture.magnifier_recorded();
        let centre = if beside { render::magnifier_beside(at, d, e.screen, s) } else { (at.0 as f64 + 0.5, at.1 as f64 + 0.5) };
        let r = render::magnifier_rect(centre, d, s);
        let ri = [r[0].floor() as i32, r[1].floor() as i32, r[2].ceil() as i32, r[3].ceil() as i32];
        let (w, h) = (ri[2] - ri[0], ri[3] - ri[1]);
        if self.mag_layer.as_ref().is_none_or(|l| l.w != w || l.h != h) {
            self.mag_layer = match Layer::new("Drawdoo magnifier", ri, true, !e.capture.magnifier_recorded()) {
                Ok(l) => Some(l),
                Err(err) => {
                    log(&format!("magnifier window: {err}"));
                    None
                }
            };
        }
        let (zoom, px) = (e.mag.zoom, px.clone());
        let Some(layer) = &mut self.mag_layer else { return };
        layer.move_to(ri[0], ri[1]);
        let info = skia_safe::ImageInfo::new_n32_premul((w, h), None);
        if let Some(mut surf) = skia_safe::surfaces::wrap_pixels(&info, layer.pixels(), (w * 4) as usize, None) {
            let c = surf.canvas();
            c.clear(skia_safe::Color::TRANSPARENT);
            c.translate((-ri[0] as f32, -ri[1] as f32));
            render::magnifier(c, &px, n, centre, zoom, d, s);
        }
        layer.update(None);
        layer.show();
    }

    fn rename_file(&mut self, wanted: &str) {
        let old = self.editor.doc.name.clone();
        match self.store.rename(&self.editor.doc, wanted) {
            Ok(name) => {
                self.editor.file_renamed(&old, &name);
                if let Some(why) = store::why_other(wanted, &name) {
                    self.editor.toast(why, 4000);
                }
                self.flush();
                self.publish();
            }
            Err(e) => self.editor.toast(format!("It could not be renamed. {e}"), 4000),
        }
    }

    /// The guard (guard.rs) hid Drawdoo's windows (Task Manager in front, another virtual desktop shown): off.
    fn guard_changed(&mut self) {
        let away = guard::away();
        if away != guard::Away::No && self.active {
            log(&format!("{}: off", away.why()));
            self.deactivate(false);
        }
        self.sync_pins();
    }

    fn command(&mut self, cmd: usize, lparam: isize) {
        log(&format!("command {cmd}"));
        if cmd == 26 {
            self.saved(true);
            if self.store.follow(&mut self.editor.doc) {
                self.moved();
            }
            return;
        }
        if cmd >= 93 && TEST_MODE.load(std::sync::atomic::Ordering::SeqCst) {
            // Tests only. 93: the mouse goes to this place of the desktop (x, and y above it); its left button goes down there (94), or
            // up (95). Else: it breaks.
            if cmd > 95 {
                panic!("a test wants it to break");
            }
            return hooks::act((cmd != 93).then_some(cmd == 94), lparam as i16 as i32, (lparam >> 16) as i16 as i32);
        }
        if cmd == 90 {
            // Tests (--test only): the main thread stops for lparam ms, as if stuck (the guard hides the windows).
            if TEST_MODE.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(lparam.clamp(0, 20_000) as u64));
                log("stall over");
            }
            return;
        }
        if cmd == 91 || cmd == 92 {
            // Tests (--test only): the hooks go as if Windows had removed them (91: the guard sets them again; 92:
            // they can't be, and the guard turns Drawdoo off).
            if TEST_MODE.load(std::sync::atomic::Ordering::SeqCst) {
                hooks::lose_hooks(cmd == 92);
            }
            return;
        }
        if lparam != 0 && lparam != self.msg_hwnd as isize {
            self.listener = lparam;
        }
        // The commands that show Drawdoo or turn it on: on another virtual desktop they bring it to the one shown
        // (CapsLock & h shows it there, as it was); in front of Task Manager they do nothing.
        if matches!(cmd, 1 | 2 | 4 | 5 | 8 | 23 | 24 | 27) && !self.replay {
            match guard::away() {
                guard::Away::TaskManager => {
                    log("Task Manager is in front: Drawdoo stays hidden and off");
                    return;
                }
                guard::Away::Desktop => {
                    guard::claim_desktop();
                    if cmd == 2 {
                        self.set_visible(true);
                        return;
                    }
                }
                guard::Away::No => guard::claim_desktop(),
            }
        }
        match cmd {
            0 => {
                // AutoHotkey started or reloaded: its hooks come first now; ours go on top again.
                if self.active {
                    hooks::rehook();
                    let now = Instant::now();
                    self.rehook_at = vec![now + Duration::from_millis(500), now + Duration::from_millis(2000)];
                }
                self.publish();
            }
            1 => {
                if self.active && !self.constrained { self.deactivate(false) } else { self.activate() }
            }
            2 => {
                if self.active && !self.constrained {
                    self.peek = true;
                    self.publish();
                    self.force_render();
                } else {
                    let v = !self.visible;
                    self.set_visible(v);
                }
            }
            3 => {
                if self.peek {
                    self.peek = false;
                    self.publish();
                    self.force_render();
                }
            }
            4 => {
                self.new_file();
                self.activate();
            }
            5 => self.activate(),
            6 => self.deactivate(false),
            7 => {
                if self.active && !self.constrained {
                    self.deactivate(true)
                } else {
                    self.set_visible(false)
                }
            }
            8 => self.set_visible(true),
            9 => {
                self.deactivate(false);
                self.flush();
                unsafe { W::PostQuitMessage(0) };
            }
            11 => {
                if let Some(p) = self.panels.as_ref().filter(|_| self.panels_shown()) {
                    p.say(|n| n.sheet = true);
                }
            }
            12..=16 => {
                let cur = self.editor.art;
                let art = match cmd {
                    12 => Art::Glitch,
                    13 => Art::None,
                    14 => if cur == Art::Glitch { Art::None } else { Art::Glitch },
                    15 => Art::Scribbles,
                    _ => if cur == Art::Scribbles { Art::None } else { Art::Scribbles },
                };
                self.editor.set_art(art);
                self.views_changed();
                self.force_render();
            }
            22 => self.recording_changed(),
            // Another program (Mindoo's recodoo menu) set what recordings, the magnifier and snips show.
            30 => {
                self.editor.capture.set_bits(0x7FF, lparam as u32);
                self.capture_changed("command 30");
            }
            // CapsLock+D: the screen as a picture under everything.
            23 => self.screenshot_picture(),
            // LWin+RButton: the snip, the RButton down; 25: it went up (AutoHotkey's KeyWait: in case the hooks
            // were not set yet when it did).
            24 => self.snip(),
            25 => {
                if self.editor.snipping() {
                    self.editor.snip_released(ed::Btn::R);
                    self.effects();
                    self.sync_pins();
                    self.force_render();
                }
            }
            // One that was on a canvas comes over the screen again.
            27 => {
                if let Some(p) = self.panels.as_ref().and_then(Lender::opens) {
                    self.open_path(&p);
                    self.activate();
                }
            }
            28 => self.to_canvas(),
            100 => self.refresh_screens(),
            _ => {}
        }
    }

    fn input(&mut self, raw: hooks::Raw) {
        use hooks::Raw;
        if !matches!(raw, Raw::Move { .. } | Raw::Delta { .. }) {
            debug!("input {raw:?}");
        }
        self.editor.now = sys::now_ms();
        match raw {
            Raw::FailSafe => {
                log("the main thread did not answer for 3 s: the hooks let go");
                self.deactivate(false);
            }
            Raw::HooksGone => self.deactivate(false),
            _ if !self.active => {
                if let Raw::Key { vk, down: false } = raw {
                    self.keys.remove(&vk);
                }
            }
            Raw::OnPanel => {
                // It hears of the mouse by itself from now on.
                (self.on_panel, self.near) = (true, false);
                self.point();
            }
            Raw::Key { vk, down } => {
                if down {
                    self.keys.insert(vk);
                } else {
                    self.keys.remove(&vk);
                }
                self.give_key(vk, down);
            }
            Raw::Button { b: ed::Btn::R, down: true, .. } if self.constrained && !self.editor.snipping() && (self.keys.contains(&0x5B) || sys::button_down(0x5B)) => {
                // LWin+RButton on a pin (Drawdoo's there, so AutoHotkey never sees it): a new snip all the same.
                self.snip();
            }
            Raw::Button { b, down, x, y } => {
                self.on_panel = false;
                if !self.relative {
                    // While the pointer is steered the editor knows where it is.
                    self.update_screen_at(x, y);
                    self.give(Input::Move { x: x as f64, y: y as f64 });
                }
                // The eyedropper takes what is under the pointer as the button goes down.
                self.update_loupe();
                self.give(Input::Button { b, down });
            }
            Raw::Move { x, y } => {
                if self.relative {
                    debug!("move {x} {y} while relative");
                }
                let back = std::mem::take(&mut self.on_panel);
                self.update_screen_at(x, y);
                self.give(Input::Move { x: x as f64, y: y as f64 });
                self.look_near(x, y);
                if back {
                    self.point();
                }
            }
            Raw::Delta { dx, dy } => {
                debug!("delta {dx} {dy}");
                self.editor.input(Input::Delta { dx: dx as f64, dy: dy as f64 })
            }
            Raw::Wheel { notches } => self.give(Input::Wheel { notches }),
        }
        self.text_keys();
    }

    fn effects(&mut self) {
        let effects = std::mem::take(&mut self.editor.effects);
        for e in effects {
            match e {
                Effect::Relative(on) => {
                    debug!("relative {on}");
                    self.relative = on;
                    self.last_warp = None;
                    if !self.replay {
                        hooks::set_relative(on && self.active);
                    }
                }
                Effect::Warp(x, y) => {
                    debug!("warp {x} {y} (cursor {:?})", sys::cursor());
                    if self.relative {
                        self.last_warp = Some((x, y));
                    }
                    if !self.replay {
                        sys::set_cursor(x, y)
                    }
                }
                Effect::Saved => {
                    if self.save_due.is_none() {
                        self.save_due = Some(Instant::now() + Duration::from_millis(250));
                    }
                }
                Effect::Targets(ids) => self.look_up(ids),
                Effect::Deactivate { hide } => self.deactivate(hide),
                Effect::OpenFile(_) => {}
                Effect::ListRecent => self.list_recent(),
                Effect::OpenPath(p) => self.open_path(Path::new(&p)),
                Effect::RenameFile(name) => self.rename_file(&name),
                Effect::RenameIdek(name) => self.rename_idek(&name),
                Effect::Dialog(what) => self.start_dialog(what),
                Effect::PastePicture => self.paste_picture(),
                Effect::Paste => self.paste(),
                Effect::Copied => clipboard::clear(self.msg_hwnd),
                Effect::CopyPicture(id) => {
                    let ok = self.copy_picture(id);
                    self.editor.toast(if ok { "Image copied" } else { "Could not copy the image (its file is gone, or another program holds the clipboard)" }, if ok { 1000 } else { 3000 });
                }
                Effect::CopyColor => self.copy_color(),
                // (A replay leaves the clipboard alone unless told otherwise.)
                Effect::CopyText(_) | Effect::PasteText if self.replay && !self.replay_clipboard => {}
                Effect::CopyText(s) => {
                    if !clipboard::set_text(self.msg_hwnd, &s) {
                        self.editor.toast("Another program holds the clipboard", 1500);
                    }
                }
                Effect::PasteText => {
                    if let Some(s) = clipboard::text(self.msg_hwnd) {
                        self.editor.put_text(&s);
                    }
                }
                Effect::SlowMouse(notches) => {
                    let what = mouse::turn(notches);
                    self.editor.toast(what, 900);
                }
                Effect::Grab(id) => {
                    self.grab_picture(id);
                    if self.snip_backdrop.take().is_some() {
                        self.force_render();
                    }
                    // The snip has its picture: its idek stays open.
                    self.snip_back = None;
                }
                // A key held through the snip that Windows kept down after it went up is let go; a snip that
                // started a new snip idek and ended with nothing puts the idek that was open back.
                Effect::SnipEnded => {
                    hooks::release_stuck_soon();
                    if self.snip_backdrop.take().is_some() {
                        self.force_render();
                    }
                    if let Some(back) = self.snip_back.take() {
                        if self.editor.doc.objects.is_empty() && back.is_dir() {
                            self.open_idek(&back);
                        }
                    }
                }
                Effect::BakePicture(id) => self.bake_picture(id),
                Effect::CheatSheet => self.command(11, 0),
                Effect::CaptureChanged => self.capture_changed("F6"),
                Effect::MindooRecorded(on) => {
                    if mindoo_cmd(30, on as isize).is_none() {
                        self.editor.toast("Mindoo didn't answer", 1500);
                    }
                    log(&format!("Mindoo's widgets {} recordings (F6)", if on { "in" } else { "out of" }));
                    self.editor.set_mindoo(mindoo_recorded());
                }
                Effect::QueryMindoo => self.editor.set_mindoo(mindoo_recorded()),
            }
        }
    }

    /// F6's menu or another program (command 30) changed what recordings, the magnifier and snips show: the
    /// windows go in or out of recordings from the next frame on, the settings are kept.
    fn capture_changed(&mut self, by: &str) {
        self.apply_capture();
        let c = self.editor.capture;
        log(&format!("capture ({by}): {}", drawdoo_edit::capture::BITS.iter().enumerate().filter(|(i, _)| c.get(*i)).map(|(_, n)| *n).collect::<Vec<_>>().join(" ")));
        self.mag_shot = None; // taken again with what it is to show now
        self.update_magnifier();
        self.editor.dirty = true;
        self.draw_p.invalidate();
        self.edit_p.invalidate();
        self.views_changed();
        self.editor.refresh_capture_menu();
        if by != "F6" {
            // Another program (Mindoo's recodoo menu) switched it: said, as F6's own switches show in the menu.
            self.editor.toast("Recordings, magnifier, snips: changed by another program (F6 shows them)", 1800);
        }
    }

    fn look_up(&mut self, ids: Vec<u64>) {
        if !self.settings.targets {
            return;
        }
        if self.lookups.is_none() {
            self.lookups = Some(targets::start(sys::thread_id()));
        }
        self.editor.prepare();
        let jobs: Vec<targets::Job> = ids
            .into_iter()
            .map(|id| targets::Job { id, points: self.editor.probe_points(id).into_iter().map(|(at, p)| (at, [p.x, p.y])).collect() })
            .filter(|j| !j.points.is_empty())
            .collect();
        if jobs.is_empty() {
            return;
        }
        // The veil lets the lookup see what is under it, for a moment (the pins' too: else a pin's target is
        // Drawdoo itself).
        self.draw.set_click_through(true);
        self.pins.set_click_through(true);
        self.veil_back_at = Some(Instant::now() + Duration::from_millis(1500));
        for j in jobs {
            self.pending_lookups += 1;
            if let Some(tx) = &self.lookups {
                let _ = tx.send(j);
            }
        }
    }

    fn lookups_done(&mut self) {
        for (id, t) in targets::take() {
            self.pending_lookups = self.pending_lookups.saturating_sub(1);
            self.editor.now = sys::now_ms();
            self.editor.set_targets(id, t);
        }
        if self.pending_lookups == 0 {
            self.veil_back();
        }
    }

    fn veil_back(&mut self) {
        self.veil_back_at = None;
        if self.active && !self.constrained && !self.replay {
            self.draw.set_click_through(false);
        }
        self.pins.set_click_through(false);
    }

    /// Timers: saving, the toast's end, setting the hooks again, a recording's end.
    fn tick(&mut self) {
        let now = Instant::now();
        if self.rec_shown != recording_now() {
            self.recording_changed();
        }
        if self.relative && !self.replay {
            if let Some(w) = self.last_warp {
                let c = sys::cursor();
                if c != w {
                    debug!("pointer at {c:?}, put back at {w:?}");
                    sys::set_cursor(w.0, w.1);
                }
            }
        }
        if self.editor.next_tick().is_some_and(|t| t <= sys::now_ms()) {
            self.editor.now = sys::now_ms();
            self.editor.tick();
            self.effects();
        }
        if self.active && now >= self.sel_check_at {
            self.sel_check_at = now + Duration::from_millis(150);
            self.log_selection();
        }
        if self.store.saving() {
            self.saved(false);
        }
        if self.save_due.is_some_and(|t| t <= now) {
            self.save();
            self.publish();
        }
        if self.veil_back_at.is_some_and(|t| t <= now) {
            self.pending_lookups = 0;
            self.veil_back();
        }
        if let Some((_, until)) = &self.editor.toast {
            if *until <= sys::now_ms() {
                self.editor.toast = None;
                self.editor.dirty = true;
            }
        }
        if self.active && !self.replay {
            let due: Vec<Instant> = self.rehook_at.iter().copied().filter(|t| *t <= now).collect();
            if !due.is_empty() || (now >= self.next_rehook && !self.editor.busy()) {
                self.rehook_at.retain(|t| *t > now);
                self.next_rehook = now + Duration::from_secs_f64(self.settings.rehook_seconds.max(1.0));
                hooks::rehook();
            }
        }
    }

    fn timeout_ms(&self) -> u32 {
        let now = Instant::now();
        let mut next = now + Duration::from_millis(250);
        for t in [self.save_due, self.veil_back_at].into_iter().flatten() {
            next = next.min(t);
        }
        for t in &self.rehook_at {
            next = next.min(*t);
        }
        if let Some(t) = self.editor.next_tick() {
            let ms = (t - sys::now_ms()).clamp(0, 250) as u64;
            next = next.min(now + Duration::from_millis(ms));
        }
        if self.active {
            next = next.min(self.sel_check_at.max(now));
        }
        if self.relative {
            next = next.min(now + Duration::from_millis(15));
        }
        if self.rec_shown {
            let ms = (REC_UNTIL.with(|r| r.get()) - sys::now_ms()).clamp(0, 250) as u64;
            next = next.min(now + Duration::from_millis(ms + 1));
        }
        if self.editor.dirty {
            next = next.min(self.last_render + RENDER_GAP);
        }
        if self.mag_shot.is_some() {
            next = next.min(self.mag_at + MAG_REFRESH);
        }
        if self.changed && self.panels_shown() {
            next = next.min(self.changed_at + CALM);
        }
        next.saturating_duration_since(now).as_millis().clamp(1, 250) as u32
    }

    fn render(&mut self) {
        if !self.editor.dirty {
            return;
        }
        self.editor.dirty = false;
        self.last_render = Instant::now();
        self.editor.prepare();
        self.changed = true;
        self.render_magnifier();
        self.point();
        let e = &self.editor;
        let s = e.scale;
        let (lx, ly) = (self.draw.x as f32, self.draw.y as f32);
        let to_layer = |r: [f64; 4]| -> IRect { IRect::new((r[0] as f32 - lx).floor() as i32 - 2, (r[1] as f32 - ly).floor() as i32 - 2, (r[2] as f32 - lx).ceil() as i32 + 2, (r[3] as f32 - ly).ceil() as i32 + 2) };
        let dynamic: Vec<u64> = e.dynamic().to_vec();
        let live: Vec<u64> = e.doc.objects.iter().map(|o| o.id).collect();
        self.renderer.retain(&live);

        // Unselected points near the pointer (not over a menu or in batch mode), for both layers.
        let near: Vec<(u64, drawdoo_edit::geom::V, f64)> =
            if self.active && e.batch.is_none() { e.near_points().into_iter().filter(|(id, _, _)| e.doc.locate(*id).is_some_and(|(oi, _)| !dynamic.contains(&e.doc.objects[oi].id))).collect() } else { Vec::new() };

        // The drawing layer: shown in recordings. A recodoo recording gets plain strokes.
        let strokes = self.visible && !self.peek;
        // (Only when the drawing is in recordings: left out of them, it keeps its look.)
        let art = if self.rec_shown && e.capture.objects_recorded() { Art::None } else { e.art };
        let hide = self.hide_obj;
        // Over glitch pixels the points get room round them (the user's view; never while recording).
        // Hidden while an object is drawn (Tab+H): no points, so no room for them either.
        let hidden = e.points_hidden();
        let room = self.active && art == Art::Glitch && strokes && !hidden;
        let veil = self.active && !self.constrained && !self.replay;
        // CapsLock+D's screen pictures only while Drawdoo is fully on: off (or pins only), a stale screen would cover
        // the real one (2026-12-04, the lockout).
        let backdrop = (self.active && !self.constrained) || self.replay;
        let shown = |o: &drawdoo_edit::model::Object| (backdrop || !Editor::is_screen_background(o)) && Some(o.id) != hide;
        if !strokes && !self.active {
            self.draw.hide();
        } else {
            let backdrop_img = self.snip_backdrop.as_ref().and_then(|px| {
                let info = skia_safe::ImageInfo::new_n32_premul((self.draw.w, self.draw.h), None);
                skia_safe::images::raster_from_data(&info, skia_safe::Data::new_copy(px), (self.draw.w * 4) as usize)
            });
            let show_draw = self.active || self.replay || e.doc.objects.iter().any(shown) || backdrop_img.is_some();
            let art_code = match art {
                Art::None => 0u64,
                Art::Glitch => 1,
                Art::Scribbles => 2,
            };
            let key = (e.draw_version.wrapping_mul(32) + (backdrop as u64) * 16 + art_code * 4 + (strokes as u64) * 2 + self.active as u64) ^ hide.map_or(0, |h| h.wrapping_mul(0x9E37_79B9).rotate_left(29) | 1);
            let mut dyn_rect: Option<[f64; 4]> = None;
            // The room round the points: the selected ones' in the base, the near ones' on top.
            let mut base_room: Vec<(drawdoo_edit::geom::V, f64)> = Vec::new();
            let mut dyn_room: Vec<(drawdoo_edit::geom::V, f64)> = Vec::new();
            if room {
                for o in &e.doc.objects {
                    let is_dyn = dynamic.contains(&o.id);
                    for (i, p) in o.points.iter().enumerate() {
                        let st = e.point_state(p.id);
                        if is_dyn {
                            let d = e.mark_size(o, i);
                            if d > 0.0 {
                                dyn_room.push((p.p(), d));
                            }
                        } else if st != ed::PointState::Unselected {
                            base_room.push((p.p(), e.mark_size(o, i)));
                        }
                    }
                }
                for &(_, p, d) in &near {
                    dyn_room.push((p, d));
                }
                for &(p, d) in &dyn_room {
                    let r = d / 2.0 + 5.0 * s;
                    dyn_rect = rect_union(dyn_rect, [p.x - r, p.y - r, p.x + r, p.y + r]);
                }
            }
            // The free-hand line being drawn.
            let preview = if strokes { e.preview() } else { None };
            if strokes {
                let m = match art {
                    Art::Glitch => render::art_margin(s),
                    Art::Scribbles => drawdoo_edit::scribble::margin(s),
                    Art::None => 3.0 * s,
                };
                for id in &dynamic {
                    if let Some(g) = e.geo(*id) {
                        dyn_rect = rect_union(dyn_rect, [g.bbox[0] - m, g.bbox[1] - m, g.bbox[2] + m, g.bbox[3] + m]);
                    }
                }
                if let Some((_, g)) = &preview {
                    dyn_rect = rect_union(dyn_rect, [g.bbox[0] - m, g.bbox[1] - m, g.bbox[2] + m, g.bbox[3] + m]);
                }
            }
            let base_dir = self.renderer.base.clone();
            let renderer = &mut self.renderer;
            let key = key ^ (backdrop_img.is_some() as u64).rotate_left(53) ^ ((hidden && art == Art::Glitch) as u64).rotate_left(47);
            let draw_base = |c: &Canvas| {
                if veil {
                    c.clear(skia_safe::Color::from_argb(1, 0, 0, 0));
                }
                if let Some(img) = &backdrop_img {
                    c.draw_image(img, (0, 0), None);
                }
                if strokes {
                    c.save();
                    c.translate((-lx, -ly));
                    for o in &e.doc.objects {
                        if dynamic.contains(&o.id) || !shown(o) {
                            continue;
                        }
                        if let Some(g) = e.geo(o.id) {
                            match art {
                                Art::Glitch => renderer.object_art(c, o, g, e.rev(o.id), s),
                                Art::Scribbles => renderer.object_scribbles(c, o, g, e.rev(o.id), s),
                                Art::None => renderer.object(c, o, g, e.rev(o.id), s),
                            }
                        }
                    }
                    if room {
                        render::holes(c, &base_room, s, veil);
                    }
                    // (Names and comments: on the editing window since 2026-12-04, they are widgets.)
                    c.restore();
                }
            };
            // The base keeps its paths cached; the gesture's own objects change every frame anyway.
            let dyn_irect = dyn_rect.map(to_layer);
            {
                let mut objs: Vec<&drawdoo_edit::model::Object> = Vec::new();
                if strokes {
                    for id in &dynamic {
                        if let Some(o) = e.doc.get(*id) {
                            objs.push(o);
                        }
                    }
                }
                let mut cache2 = render::Renderer::with_base(base_dir.clone());
                let draw_dyn = |c: &Canvas| {
                    c.save();
                    c.translate((-lx, -ly));
                    for o in &objs {
                        if let Some(g) = e.geo(o.id) {
                            match art {
                                Art::Glitch => cache2.object_art(c, o, g, e.rev(o.id), s),
                                Art::Scribbles => cache2.object_scribbles(c, o, g, e.rev(o.id), s),
                                Art::None => cache2.object(c, o, g, e.rev(o.id), s),
                            }
                        }
                    }
                    if let Some((o, g)) = &preview {
                        match art {
                            Art::Glitch => cache2.preview_art(c, o, g, s),
                            Art::Scribbles => cache2.preview_scribbles(c, o, g, s),
                            Art::None => cache2.preview(c, o, g, s),
                        }
                    }
                    if room {
                        render::holes(c, &dyn_room, s, veil);
                    }
                    c.restore();
                };
                self.draw_p.paint(&mut self.draw, key, draw_base, dyn_irect, draw_dyn);
            }
            if show_draw { self.draw.show() } else { self.draw.hide() }
        }

        // The editing layer: points, dots, popups, menus, names, comments, parenting lines (the widgets: in
        // recordings as F6 says).
        if self.peek || (!self.active && !strokes) {
            self.edit.hide();
            return;
        }
        if !self.active {
            // Off: only the names and comments switched on (Tab+N, Tab+C) stay, over the drawing.
            let labelled: Vec<&drawdoo_edit::model::Object> = e.doc.objects.iter().filter(|o| shown(o) && (e.name_shown(o) || e.comments_shown(o))).collect();
            if labelled.is_empty() {
                self.edit.hide();
                return;
            }
            let key = e.draw_version.wrapping_mul(0x9E37_79B9) ^ 0x4C41_4245_4C53;
            let draw_base = |c: &Canvas| {
                c.save();
                c.translate((-lx, -ly));
                render_labels(c, e, &labelled, s);
                c.restore();
            };
            self.edit_p.paint(&mut self.edit, key, draw_base, None, |_| {});
            self.edit.show();
            return;
        }
        // Handles and ticks lie under the point marks: the marks of the objects that show some are drawn
        // over them, on top (the base, which has them under, is drawn again when that set changes).
        let grips = e.grips();
        let over: Vec<u64> = grips.objs.iter().copied().filter(|id| !dynamic.contains(id)).collect();
        let key = over.iter().fold(e.base_version ^ e.draw_version.rotate_left(17) ^ hide.map_or(0, |h| h.rotate_left(41) | 1) ^ (hidden as u64).rotate_left(59), |k, id| k.wrapping_mul(0x100000001b3).wrapping_add(*id).rotate_left(7));
        // Names and comments: those of the objects the gesture moves on top, the others in the base.
        let labelled: Vec<&drawdoo_edit::model::Object> = e.doc.objects.iter().filter(|o| shown(o) && (e.name_shown(o) || e.comments_shown(o))).collect();
        let (moving_labels, still_labels): (Vec<&drawdoo_edit::model::Object>, Vec<&drawdoo_edit::model::Object>) = labelled.into_iter().partition(|o| dynamic.contains(&o.id));
        let mut dyn_rect: Option<[f64; 4]> = None;
        for id in &over {
            if let Some(o) = e.doc.get(*id) {
                let b = o.point_bounds();
                dyn_rect = rect_union(dyn_rect, [b[0] - 12.0 * s, b[1] - 12.0 * s, b[2] + 12.0 * s, b[3] + 12.0 * s]);
            }
        }
        // In a curve's insert zone all its points show, however far from the pointer.
        if let Some(o) = e.hover_curve().and_then(|id| e.doc.get(id)) {
            let b = o.point_bounds();
            dyn_rect = rect_union(dyn_rect, [b[0] - 12.0 * s, b[1] - 12.0 * s, b[2] + 12.0 * s, b[3] + 12.0 * s]);
        }
        for id in &dynamic {
            if let Some(o) = e.doc.get(*id) {
                let b = o.point_bounds();
                dyn_rect = rect_union(dyn_rect, [b[0] - 12.0 * s, b[1] - 12.0 * s, b[2] + 12.0 * s, b[3] + 12.0 * s]);
            }
        }
        for o in &moving_labels {
            if let Some(g) = e.geo(o.id) {
                let b = e.screen_of(o);
                let name = if e.name_shown(o) { render::name_rect(o, g, s, b) } else { None };
                let notes = if e.comments_shown(o) { render::comments_rect(o, g, s, b) } else { None };
                for r in [name, notes].into_iter().flatten() {
                    dyn_rect = rect_union(dyn_rect, [r[0] - 2.0 * s, r[1] - 2.0 * s, r[2] + 2.0 * s, r[3] + 2.0 * s]);
                }
            }
        }
        {
            let r = e.cfg.show_zone * s + 10.0 * s;
            let c = e.cursor;
            dyn_rect = rect_union(dyn_rect, [c.x - r, c.y - r, c.x + r, c.y + r]);
        }
        if let Some(h) = e.hint {
            let p = match h {
                ed::Hint::Extremity(p) | ed::Hint::Curve(p) => p,
            };
            dyn_rect = rect_union(dyn_rect, [p.x - 9.0 * s, p.y - 9.0 * s, p.x + 9.0 * s, p.y + 9.0 * s]);
        }
        let batch = e.batch_view();
        if let Some((c, r, _)) = &batch {
            dyn_rect = rect_union(dyn_rect, render::batch_rect(*c, *r, s));
        }
        if let Some(r) = render::grips_rect(&grips, s) {
            dyn_rect = rect_union(dyn_rect, r);
        }
        let popup = e.popup();
        if let Some(p) = &popup {
            dyn_rect = rect_union(dyn_rect, render::popup_rect(p, s));
        }
        let ui_rect = match &e.ui {
            Ui::Align(m) => Some(m.rect),
            Ui::Context(cm) => Some(cm.menu.rect),
            // The eyedropper: the panel is hidden, the loupe follows the pointer.
            Ui::Color(p) if p.sampling.is_some() => None,
            Ui::Color(p) => Some(p.rect),
            Ui::Text(t) => Some(t.rect),
            Ui::Defaults(p) => Some(p.rect),
            Ui::Recent(m) => Some(m.rect),
            Ui::None => None,
        };
        if let Some(r) = ui_rect {
            dyn_rect = rect_union(dyn_rect, [r[0] - 16.0 * s, r[1] - 16.0 * s, r[0] + r[2] + 16.0 * s, r[1] + r[3] + 18.0 * s]);
        }
        if let Ui::Defaults(p) = &e.ui {
            dyn_rect = rect_union(dyn_rect, render::defaults_tip_rect(p));
        }
        match &e.ui {
            Ui::Align(m) => dyn_rect = rect_union(dyn_rect, render::menu_tip_rect(m, s)),
            Ui::Context(cm) => dyn_rect = rect_union(dyn_rect, render::menu_tip_rect(&cm.menu, s)),
            _ => {}
        }
        // Parent links: those of the objects the gesture moves are drawn on top, the others in the base.
        let links = e.parent_links();
        for &(kid, a, parent, b, _) in &links {
            if dynamic.contains(&kid) || dynamic.contains(&parent) {
                dyn_rect = rect_union(dyn_rect, render::link_rect(a, b, s));
            }
        }
        let loupe = if e.sampling() { e.loupe.clone() } else { None };
        if loupe.is_some() {
            dyn_rect = rect_union(dyn_rect, render::loupe_rect(e.cursor, e.screen, s));
        }
        let toast = e.toast.as_ref().map(|(t, _)| t.clone());
        if let Some(t) = &toast {
            dyn_rect = rect_union(dyn_rect, render::toast_rect(t, e.screen, s));
        }
        let draw_base = |c: &Canvas| {
            c.save();
            c.translate((-lx, -ly));
            let still: Vec<(u64, drawdoo_edit::geom::V, u64, drawdoo_edit::geom::V, bool)> = links.iter().copied().filter(|l| !dynamic.contains(&l.0) && !dynamic.contains(&l.2)).collect();
            render::parent_links(c, &still, None, s);
            render_labels(c, e, &still_labels, s);
            for o in &e.doc.objects {
                if !dynamic.contains(&o.id) && !over.contains(&o.id) && Some(o.id) != hide {
                    render::marks(c, o, e, false, s);
                }
            }
            c.restore();
        };
        let cursor = e.cursor;
        let draw_dyn = |c: &Canvas| {
            c.save();
            c.translate((-lx, -ly));
            render::parent_links(c, &links, Some(&dynamic), s);
            render_labels(c, e, &moving_labels, s);
            // While the snip's picture is taken: none of the pointer's marks (they would be in it).
            if hide.is_none() {
                render::grips(c, &grips, s);
                render::near_marks(c, &near, e, s);
            }
            for id in &over {
                if let Some(o) = e.doc.get(*id) {
                    render::marks(c, o, e, false, s);
                }
            }
            for id in &dynamic {
                if let Some(o) = e.doc.get(*id).filter(|o| Some(o.id) != hide) {
                    render::marks(c, o, e, true, s);
                }
            }
            if let (Some(h), None, false) = (e.hint, hide, hidden) {
                render::hint(c, h, s);
            }
            if let Some((ctr, r, under)) = &batch {
                render::batch(c, *ctr, *r, under, s);
            }
            if let Some(p) = &popup {
                render::popup(c, p, s);
            }
            match &e.ui {
                Ui::Align(m) => render::menu(c, m, cursor, e.screen, s),
                Ui::Context(cm) => render::menu(c, &cm.menu, cursor, e.screen, s),
                Ui::Color(p) if p.sampling.is_some() => {
                    if let Some(l) = &loupe {
                        render::loupe(c, l, cursor, e.screen, s);
                    }
                }
                Ui::Color(p) => render::color_panel(c, p, cursor),
                Ui::Text(t) => render::text_field(c, t, s),
                Ui::Defaults(p) => render::defaults_panel(c, p, cursor),
                Ui::Recent(m) => render::recent_menu(c, m, cursor),
                Ui::None => {}
            }
            if let Some(t) = &toast {
                render::toast(c, t, e.screen, s);
            }
            c.restore();
        };
        self.edit_p.paint(&mut self.edit, key, draw_base, dyn_rect.map(to_layer), draw_dyn);
        self.edit.show();
    }

    fn run(&mut self) {
        let mut msg: W::MSG = unsafe { std::mem::zeroed() };
        loop {
            hooks::alive();
            let t = self.timeout_ms();
            unsafe { W::MsgWaitForMultipleObjects(0, null(), 0, t, W::QS_ALLINPUT) };
            let mut input_ready = false;
            let mut targets_ready = false;
            while unsafe { W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) } != 0 {
                if msg.message == W::WM_QUIT {
                    return;
                }
                if msg.hwnd.is_null() {
                    match msg.message {
                        hooks::WM_INPUT_READY => input_ready = true,
                        targets::WM_TARGETS_DONE => targets_ready = true,
                        pixel::WM_PIXEL => self.pixel_seen(),
                        guard::WM_AWAY => self.guard_changed(),
                        dialogs::WM_DIALOG_DONE => {
                            self.dialog_done();
                        }
                        _ => {}
                    }
                    continue;
                }
                unsafe {
                    W::TranslateMessage(&msg);
                    W::DispatchMessageW(&msg);
                }
            }
            hooks::alive();
            while let Some((c, l)) = CMDS.with(|q| q.borrow_mut().pop_front()) {
                self.command(c, l);
                if c == 9 {
                    return;
                }
            }
            if input_ready {
                for raw in hooks::take() {
                    self.input(raw);
                    self.effects();
                }
                self.update_loupe();
                self.views_changed();
            }
            if targets_ready {
                self.lookups_done();
                self.effects();
            }
            self.lend();
            self.sync_pins();
            self.sync_covers();
            self.tick();
            self.update_magnifier();
            pixel::watch(self.panels_shown().then(|| self.pointer_at()));
            if self.editor.dirty && self.last_render.elapsed() >= RENDER_GAP {
                self.render();
            }
            self.tell_panels();
        }
    }
}

// ------------------------------------------------------------------ replay (tests without the hooks)

fn key_code(name: &str) -> Option<u16> {
    let n = name.to_ascii_lowercase();
    if n.len() == 1 {
        let c = n.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() {
            return Some(c as u16);
        }
    }
    Some(match n.as_str() {
        "space" => ed::vk::SPACE,
        "tab" => ed::vk::TAB,
        "esc" => ed::vk::ESC,
        "enter" => ed::vk::ENTER,
        "ctrl" => ed::vk::LCTRL,
        "shift" => ed::vk::LSHIFT,
        "alt" => ed::vk::LALT,
        "vkc0" => ed::vk::OEM3,
        "lwin" => ed::vk::LWIN,
        "delete" => ed::vk::DELETE,
        "insert" => ed::vk::INSERT,
        "backspace" => ed::vk::BACK,
        "f1" => ed::vk::F1,
        "f2" => ed::vk::F2,
        "f3" => ed::vk::F3,
        "f4" => ed::vk::F4,
        "f5" => ed::vk::F5,
        "f6" => ed::vk::F6,
        "up" => ed::vk::UP,
        "down" => ed::vk::DOWN,
        "left" => ed::vk::LEFT,
        "right" => ed::vk::RIGHT,
        _ => return None,
    })
}

/// Saves both layers over four backgrounds (white, light grey, Blender grey, dark), as one PNG.
fn shot(app: &mut App, path: &Path) {
    let (w, h) = (app.draw.w, app.draw.h);
    let Some(mut surf) = skia_safe::surfaces::raster_n32_premul((w, h)) else { return };
    let c = surf.canvas();
    let bands = [skia_safe::Color::WHITE, skia_safe::Color::from_rgb(0xbd, 0xbd, 0xbd), skia_safe::Color::from_rgb(0x3d, 0x3d, 0x3d), skia_safe::Color::from_rgb(0x1e, 0x1e, 0x1e)];
    for (i, col) in bands.iter().enumerate() {
        let mut p = skia_safe::Paint::default();
        p.set_color(*col);
        c.draw_rect(skia_safe::Rect::from_xywh(i as f32 * w as f32 / 4.0, 0.0, w as f32 / 4.0 + 1.0, h as f32), &p);
    }
    let info = skia_safe::ImageInfo::new_n32_premul((w, h), None);
    for layer in [&mut app.draw, &mut app.edit] {
        if !layer.shown() {
            continue;
        }
        let row = (w * 4) as usize;
        let px = layer.pixels().to_vec();
        if let Some(img) = skia_safe::images::raster_from_data(&info, skia_safe::Data::new_copy(&px), row) {
            c.draw_image(&img, (0, 0), None);
        }
    }
    let (dx, dy) = (app.draw.x, app.draw.y);
    if let Some(m) = app.mag_layer.as_mut().filter(|m| m.shown()) {
        let (mw, mh, mx, my) = (m.w, m.h, m.x, m.y);
        let minfo = skia_safe::ImageInfo::new_n32_premul((mw, mh), None);
        let px = m.pixels().to_vec();
        if let Some(img) = skia_safe::images::raster_from_data(&minfo, skia_safe::Data::new_copy(&px), (mw * 4) as usize) {
            c.draw_image(&img, ((mx - dx) as f32, (my - dy) as f32), None);
        }
    }
    if let Some(data) = surf.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None) {
        let _ = std::fs::write(path, data.as_bytes());
    }
}

fn replay(app: &mut App, script: &Path, shots: Option<&Path>) -> Result<(), String> {
    let text = std::fs::read_to_string(script).map_err(|e| e.to_string())?;
    app.activate();
    let feed = |app: &mut App, ev: Input| {
        app.editor.now = sys::now_ms();
        if let Input::Move { x, y } = ev {
            app.update_screen_at(x as i32, y as i32);
        }
        match ev {
            Input::Key { vk, down } => {
                if down { app.keys.insert(vk) } else { app.keys.remove(&vk) };
                app.give_key(vk, down);
            }
            Input::Char(_) | Input::Delta { .. } => app.editor.input(ev),
            ev => app.give(ev),
        }
        app.effects();
        app.update_loupe();
        app.views_changed();
    };
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        let Some(&op) = w.first() else { continue };
        let num = |i: usize| w.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
        match op {
            "#" => {}
            "move" => feed(app, Input::Move { x: num(1), y: num(2) }),
            "down" | "up" => {
                if let Some(k) = w.get(1).and_then(|k| key_code(k)) {
                    feed(app, Input::Key { vk: k, down: op == "down" });
                }
            }
            "key" => {
                if let Some(k) = w.get(1).and_then(|k| key_code(k)) {
                    feed(app, Input::Key { vk: k, down: true });
                    feed(app, Input::Key { vk: k, down: false });
                }
            }
            "press" | "release" => {
                let b = match w.get(1).copied().unwrap_or("L") {
                    "R" => ed::Btn::R,
                    "M" => ed::Btn::M,
                    _ => ed::Btn::L,
                };
                feed(app, Input::Button { b, down: op == "press" });
            }
            "drag" => {
                // drag KEY|L|R|M x0 y0 x1 y1
                let (x0, y0, x1, y1) = (num(2), num(3), num(4), num(5));
                let who = w.get(1).copied().unwrap_or("L");
                feed(app, Input::Move { x: x0, y: y0 });
                let (down, up): (Input, Input) = match who {
                    "L" | "R" | "M" => {
                        let b = match who {
                            "R" => ed::Btn::R,
                            "M" => ed::Btn::M,
                            _ => ed::Btn::L,
                        };
                        (Input::Button { b, down: true }, Input::Button { b, down: false })
                    }
                    k => {
                        let k = key_code(k).unwrap_or(ed::vk::A);
                        (Input::Key { vk: k, down: true }, Input::Key { vk: k, down: false })
                    }
                };
                feed(app, down);
                for s in 1..=24 {
                    let t = s as f64 / 24.0;
                    feed(app, Input::Move { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t });
                    app.render();
                }
                feed(app, up);
            }
            "circle" => {
                // circle KEY cx cy r: a free-hand loop
                let k = key_code(w.get(1).copied().unwrap_or("q")).unwrap_or(ed::vk::Q);
                let (cx, cy, r) = (num(2), num(3), num(4));
                feed(app, Input::Move { x: cx + r, y: cy });
                feed(app, Input::Key { vk: k, down: true });
                for s in 0..=120 {
                    let a = s as f64 / 120.0 * std::f64::consts::TAU * 0.95;
                    let wob = 1.0 + 0.03 * (a * 5.0).sin();
                    feed(app, Input::Move { x: cx + r * wob * a.cos(), y: cy + r * wob * a.sin() });
                }
                feed(app, Input::Key { vk: k, down: false });
            }
            "wheel" => feed(app, Input::Wheel { notches: num(1) }),
            // How far the pointer moved while its moves are swallowed (a popup bar, a point dragged).
            "delta" => feed(app, Input::Delta { dx: num(1), dy: num(2) }),
            // Command 11: the cheat sheet.
            "cheat" => app.command(11, 0),
            // cmd N [lparam]: a command as AutoHotkey or Mindoo would send it (30: lparam = mask << 16 | values).
            "cmd" => {
                let l = w.get(2).and_then(|x| if let Some(h) = x.strip_prefix("0x") { isize::from_str_radix(h, 16).ok() } else { x.parse().ok() }).unwrap_or(0);
                let c = num(1) as usize;
                if c == 30 {
                    // As the window procedure does: the masked bits set, the rest kept.
                    let (mask, values) = (((l as u64) >> 16) as u32 & 0x7FF, l as u32 & 0x7FF);
                    let now = app.editor.capture.bits();
                    app.command(30, ((now & !mask) | (values & mask)) as isize);
                } else {
                    app.command(c, l);
                }
            }
            "artistic" => app.command(14, 0),
            "scribbles" => app.command(16, 0),
            // picture <file>: a picture file added at the pointer (as P with a file copied); screenshot: CapsLock+D.
            "picture" => {
                let f = PathBuf::from(line.splitn(2, ' ').nth(1).unwrap_or("").trim());
                app.import_pictures(&[f]);
                app.effects();
            }
            "screenshot" => app.command(23, 0),
            // open <an idek's folder>
            "open" => {
                app.open_idek(Path::new(line.splitn(2, ' ').nth(1).unwrap_or("").trim()));
                app.effects();
            }
            // clipboard on|off: snips and Copy image go to the real clipboard (off in a replay unless said).
            "clipboard" => app.replay_clipboard = w.get(1).copied() != Some("off"),
            "pastepicture" => {
                app.paste_picture();
                app.effects();
            }
            // A recodoo recording (Mindoo's command 20) or its end (21).
            "recording" => {
                let on = w.get(1).copied() != Some("off");
                REC_UNTIL.with(|r| r.set(if on { sys::now_ms() + 600_000 } else { 0 }));
                app.recording_changed();
            }
            "cursorshot" => {
                // The four-triangle pointer, 4 times as large, over a light and a dark band.
                if let Some(dir) = shots {
                    let sc = num(2).max(1.0);
                    let (n, px) = cursor::point_pixels(sc);
                    let info = skia_safe::ImageInfo::new_n32_premul((n, n), None);
                    if let (Some(img), Some(mut surf)) = (skia_safe::images::raster_from_data(&info, skia_safe::Data::new_copy(&px), (n * 4) as usize), skia_safe::surfaces::raster_n32_premul((n * 8, n * 4))) {
                        let c = surf.canvas();
                        let mut p = skia_safe::Paint::default();
                        p.set_color(skia_safe::Color::from_rgb(0xee, 0xee, 0xee));
                        c.draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, (n * 4) as f32, (n * 4) as f32), &p);
                        p.set_color(skia_safe::Color::from_rgb(0x2a, 0x2a, 0x2a));
                        c.draw_rect(skia_safe::Rect::from_xywh((n * 4) as f32, 0.0, (n * 4) as f32, (n * 4) as f32), &p);
                        for k in 0..2 {
                            c.save();
                            c.translate(((k * n * 4) as f32, 0.0));
                            c.scale((4.0, 4.0));
                            // A selected point (16 px) under it, as it would be.
                            let mut dotp = skia_safe::Paint::new(skia_safe::Color4f::new(0.85, 0.85, 0.85, 0.8), None);
                            dotp.set_anti_alias(true);
                            c.draw_circle((n as f32 / 2.0, n as f32 / 2.0), 8.0 * sc as f32, &dotp);
                            c.draw_image(&img, (0, 0), None);
                            c.restore();
                        }
                        let _ = std::fs::create_dir_all(dir);
                        if let Some(data) = surf.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None) {
                            let _ = std::fs::write(dir.join(format!("{}.png", w.get(1).unwrap_or(&"cursor"))), data.as_bytes());
                        }
                    }
                }
            }
            "type" => {
                for c in line.splitn(2, ' ').nth(1).unwrap_or("").chars() {
                    feed(app, Input::Char(c));
                }
            }
            "wait" => {
                let end = Instant::now() + Duration::from_millis(num(1) as u64);
                while Instant::now() < end {
                    app.sync_covers();
                    app.tick();
                    app.render();
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            "shot" => {
                app.update_magnifier();
                let at = app.pointer_at();
                if let Some(c) = pixel::look(at) {
                    app.set_pixel(at, c);
                }
                app.editor.dirty = true;
                app.render();
                if let Some(dir) = shots {
                    let _ = std::fs::create_dir_all(dir);
                    shot(app, &dir.join(format!("{}.png", w.get(1).unwrap_or(&"shot"))));
                }
            }
            "lookups" => {
                // Waits for the target lookups to come back.
                let end = Instant::now() + Duration::from_millis(3000);
                while app.pending_lookups > 0 && Instant::now() < end {
                    let mut msg: W::MSG = unsafe { std::mem::zeroed() };
                    while unsafe { W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) } != 0 {
                        if !msg.hwnd.is_null() {
                            unsafe {
                                W::TranslateMessage(&msg);
                                W::DispatchMessageW(&msg);
                            }
                        }
                    }
                    app.lookups_done();
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            _ => log(&format!("replay: what is \"{line}\"?")),
        }
        app.render();
    }
    app.deactivate(true);
    app.flush();
    Ok(())
}

/// `--describe <x.draw> --until <unix ms> --out <y.draw>`: the drawdoo as it was at that time (later steps taken back),
/// with what each object looks like and pointed at then. For Mindoo's recodoos: the drawings as they were when the
/// session ended. Its last number (`seq`) says which step that was.
fn describe(path: &Path, until: Option<i64>, out: &Path) -> Result<(), String> {
    use draw_core::file::Open;
    let (open, _) = Open::load(path)?;
    let name = draw_core::file::name_of(path).unwrap_or_default();
    let text = open.text_at(name, until.unwrap_or(i64::MAX), path.parent().unwrap_or(Path::new(".")), |o, doc| Some(drawdoo_edit::describe::looks(o, doc)));
    umodo_formats::disk::write(out, &text)
}

/// What a program with free mode in it does before anything else. True: it was only started for something small, and that is
/// done: to set back the speed of the mouse, or to describe a drawdoo.
pub fn early() -> bool {
    if mouse::keeper() {
        return true;
    }
    let a = args();
    if let (Some(path), Some(out)) = (&a.describe, &a.out) {
        if let Err(e) = describe(path, a.until, out) {
            let _ = std::fs::write(out.with_extension("error.txt"), e);
            std::process::exit(2);
        }
        return true;
    }
    // Everything here is in pixels of the screens as they are. It has to be said before there is a window.
    sys::dpi_aware();
    false
}

/// What keeps a second one from running.
struct Only(F::HANDLE);

impl Only {
    fn new(name: &str) -> Option<Only> {
        let m = unsafe { T::CreateMutexW(null(), 1, wide(name).as_ptr()) };
        let there = unsafe { F::GetLastError() } == F::ERROR_ALREADY_EXISTS;
        let it = Only(m);
        (!m.is_null() && !there).then_some(it)
    }
}

impl Drop for Only {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { F::CloseHandle(self.0) };
        }
    }
}

/// The keyboard and the mouse are never left trapped: once one of these threads breaks, the hooks let go at once.
fn let_go_on_panic() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if std::thread::current().name().is_some_and(|n| n.starts_with("drawdoo")) {
                hooks::release_all();
                mouse::back();
                sys::clip_cursor(None);
                log(&format!("panic: {info}"));
                // All of it ends, whichever it was.
                let name = wide(class());
                unsafe {
                    let w = W::FindWindowW(name.as_ptr(), null());
                    let mut of = 0;
                    W::GetWindowThreadProcessId(w, &mut of);
                    if !w.is_null() && of == T::GetCurrentProcessId() {
                        W::PostMessageW(w, MSG_CMD, 9, 0);
                    }
                }
            }
            usual(info);
        }));
    });
}

/// Runs it until it is told to end.
fn live(a: &Args, panels: Option<Lender>, ready: impl FnOnce(F::HWND)) -> Result<(), String> {
    let _only = Only::new(if a.test { "Local\\DrawdooTest" } else { "Local\\Drawdoo" }).ok_or("Another Drawdoo has the screen already")?;
    TEST_MODE.store(a.test, std::sync::atomic::Ordering::SeqCst);
    let me = sys::thread_id();
    if let Some(p) = &panels {
        // So that the thread has a queue before anybody writes to it.
        sys::answer();
        p.wake_with(move || {
            unsafe { W::PostThreadMessageW(me, WM_PANELS, 0, 0) };
        });
    }
    let mut app = App::new(a, panels)?;
    log(&format!("started (pid {}, files in {})", std::process::id(), app.store.dir.display()));
    hooks::start(me, a.test);
    // After the hooks (they say the main thread is alive): Task Manager, the virtual desktops, the emergency key.
    guard::start(me, app.settings.hide_for.clone(), true);
    app.publish();
    // Pinned pictures in the drawdoo opened: on where they are.
    app.sync_pins();
    ready(app.msg_hwnd);
    if let Some(cmd) = a.cmd {
        app.command(cmd, a.ahk);
    }
    app.run();
    app.deactivate(false);
    app.flush();
    // Nothing is on the screen any more, and nothing selected.
    app.note("draw.selection/1", Value::Null);
    app.note("draw.view/1", Value::Null);
    unsafe { W::DestroyWindow(app.msg_hwnd) };
    Ok(())
}

/// Where it runs as a part of Drawdoo's app.
pub struct Start {
    /// Where the drawdoos are.
    pub dir: PathBuf,
    /// The folder of the app: its settings, what it writes down for other programs, and its log.
    pub own: PathBuf,
    /// The class of the windows that take the mouse for Umodo's panels.
    pub panels_in: &'static str,
}

/// Free mode, as long as this is there.
pub struct Running {
    thread: Option<std::thread::JoinHandle<()>>,
    window: std::sync::Arc<std::sync::atomic::AtomicIsize>,
}

impl Running {
    /// It hasn't ended by itself.
    pub fn runs(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Running {
    /// It writes down everything first.
    fn drop(&mut self) {
        let until = Instant::now() + Duration::from_millis(900);
        while self.runs() && Instant::now() < until {
            let w = self.window.load(std::sync::atomic::Ordering::SeqCst);
            if w != 0 {
                unsafe { W::PostMessageW(w as F::HWND, MSG_CMD, 9, 0) };
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(t) = self.thread.take().filter(|t| t.is_finished()) {
            let _ = t.join();
        }
    }
}

/// Starts it on a thread of its own. What goes wrong is told by way of `panels`.
pub fn start(s: Start, panels: Lender) -> Running {
    if is_try() {
        layers::UNSEEN.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    begin(s, panels, is_try())
}

fn begin(s: Start, panels: Lender, test: bool) -> Running {
    let window = std::sync::Arc::new(std::sync::atomic::AtomicIsize::new(0));
    let w = window.clone();
    hooks::panels_in(s.panels_in);
    let run = move || {
        let_go_on_panic();
        let a = Args { cmd: None, ahk: 0, test, dir: Some(s.dir), app_dir: Some(s.own), replay: None, shots: None, describe: None, until: None, out: None };
        let it = std::panic::AssertUnwindSafe(|| live(&a, Some(panels.clone()), |h| w.store(h as isize, std::sync::atomic::Ordering::SeqCst)));
        let wrong = std::panic::catch_unwind(it).unwrap_or_else(|_| Err("Free mode stopped. What was drawn is there again when it is started the next time".into())).err();
        w.store(0, std::sync::atomic::Ordering::SeqCst);
        hooks::stop();
        guard::stop();
        if wrong.is_some() {
            panels.say(|n| n.wrong = wrong);
        }
        panels.end();
    };
    Running { thread: std::thread::Builder::new().name("drawdoo".into()).stack_size(8 << 20).spawn(run).ok(), window }
}

/// As a program of its own, for tests and replays: without panels.
pub fn main() {
    if early() {
        return;
    }
    let a = args();
    let_go_on_panic();
    if let Some(script) = &a.replay {
        let Some(_only) = Only::new("Local\\DrawdooTest") else { return };
        layers::UNSEEN.store(true, std::sync::atomic::Ordering::Relaxed);
        match App::new(&a, None) {
            Ok(mut app) => {
                hooks::start(sys::thread_id(), true);
                if let Err(e) = replay(&mut app, script, a.shots.as_deref()) {
                    log(&format!("replay failed: {e}"));
                }
                hooks::stop();
            }
            Err(e) => eprintln!("{e}"),
        }
        return;
    }
    if a.cmd.is_some_and(|c| forward(c, a.ahk)) {
        return;
    }
    if let Err(e) = live(&a, None, |_| ()) {
        sys::message_box(&format!("Drawdoo could not start: {e}"));
    }
    hooks::stop();
    guard::stop();
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawdoo_edit::lend::{Borrower, News, pair};

    /// What it says, until that is so.
    fn until(b: &Borrower, what: &str, is: impl Fn(&News) -> bool) -> News {
        let end = Instant::now() + Duration::from_secs(10);
        let mut changed = false;
        loop {
            let mut n = b.news();
            changed |= n.changed;
            n.changed = changed;
            if is(&n) {
                return n;
            }
            assert!(Instant::now() < end, "{what}: {n:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Nothing of it is seen on the screen, and the hooks leave everything alone that somebody does meanwhile.
    #[test]
    fn it_runs_beside_the_app_and_lends_it_what_is_drawn() {
        let _alone = hooks::tests::alone();
        layers::UNSEEN.store(true, std::sync::atomic::Ordering::Relaxed);
        let at = std::env::temp_dir().join(format!("drawdoo-beside-{}", std::process::id()));
        let begin = || {
            let (to, from) = pair();
            let s = Start { dir: at.join("drawdoos"), own: at.join("own"), panels_in: "TestPanel" };
            (begin(s, to, true), from)
        };
        std::fs::create_dir_all(at.join("own")).unwrap();
        let (run, app) = begin();
        assert!(until(&app, "it is there", |n| n.state.is_some()).on.is_none());
        app.ask(5);
        let on = until(&app, "it is on", |n| n.on.is_some()).on.unwrap();
        assert!(on.at[2] > on.at[0] && on.scale >= 1.0 && on.tips, "{on:?}");
        // The app draws something, as a panel might.
        let from = Instant::now();
        for _ in 0..50 {
            drop(app.take().expect("it is lent"));
        }
        assert!(from.elapsed() < Duration::from_secs(1), "{:?} for 50 times", from.elapsed());
        let mut l = app.take().unwrap();
        let (x, y) = (on.at[0] as f64 + 300.0, on.at[1] as f64 + 300.0);
        for by in [0.0, 200.0] {
            l.ed.input(Input::Move { x: x + by, y: y + by });
            for down in [true, false] {
                l.ed.input(Input::Button { b: ed::Btn::L, down });
            }
        }
        assert_eq!(l.ed.doc.objects.len(), 1);
        l.tools.axis = true;
        drop(l);
        until(&app, "it has it, and says so", |n| n.changed && n.state.is_some_and(|s| s & 8 != 0));
        assert!(app.take().unwrap().tools.axis);
        // Once it has said everything, it is quiet.
        std::thread::sleep(Duration::from_millis(300));
        app.news();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!app.news().changed);
        app.ask(11);
        until(&app, "the cheat sheet", |n| n.sheet);
        app.ask(6);
        until(&app, "it is off", |n| n.on.is_none());
        drop(run);
        assert!(app.is_over() && app.take().is_none());
        let spaces = std::fs::read_dir(at.join("drawdoos")).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir());
        let files: usize = spaces.map(|d| draw_core::file::drawdoos(&d).len()).sum();
        assert_eq!(files, 1, "it has written down what was drawn");
        // It can begin again in the same program, and when it breaks, it says so.
        let (run, app) = begin();
        until(&app, "it is there again", |n| n.state.is_some());
        app.ask(99);
        let n = until(&app, "it broke", |n| n.wrong.is_some());
        assert!(n.state.is_none() && !run.runs());
        drop(run);
        let (run, app) = begin();
        until(&app, "and a third time", |n| n.state.is_some());
        // There is only ever one of them.
        let (second, other) = begin();
        until(&other, "no second one", |n| n.wrong.is_some());
        assert!(run.runs());
        drop((second, run));
        let _ = std::fs::remove_dir_all(&at);
    }
}
