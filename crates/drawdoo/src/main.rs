//! Drawdoo for Windows. One process (mutex `Local\Drawdoo`), a hidden window
//! of class `Drawdoo` that takes commands (message 0x8541; AutoHotkey's
//! CapsLock & f / h / g / d, Mindoo's capture asks for the state), the hook
//! thread, the two see-through layers, and the files.
//!
//! Commands (wParam of 0x8541; lParam: a window to post the state to, 0x8542,
//! wParam = bits 1 active, 2 visible, 4 peeking, 8 has objects):
//! 0 hello (AutoHotkey started or reloaded: the hooks are set again),
//! 1 CapsLock & f: on / off, 2 CapsLock & h down: hide / show (while active:
//! hidden while held), 3 CapsLock & h up, 4 CapsLock & g: on with a new file,
//! 5 on, 6 off, 7 hide, 8 show, 9 quit, 10 the state (the reply's value),
//! 11 CapsLock alone while on: the cheat sheet on / off, 12 glitch pixels on,
//! 13 the artistic looks off, 14 glitch pixels switched, 15 scribbles on,
//! 16 scribbles switched (Mindoo's xplaindoo, later), 20 a recodoo is recording
//! (the state as the reply; Mindoo sends it five times a second: for 2.5 s
//! after each, everyone sees plain strokes, so the video never shows the
//! artistic looks), 21 the recording ended, 23 CapsLock & d: the screen as a
//! picture under everything, 24 LWin & RButton: the snip (pins: on only where
//! the pinned pictures are, `sync_pins`), 90 (--test only) the main thread stops for
//! lparam ms. The guard thread (guard.rs) hides Drawdoo in front of Task Manager,
//! on other virtual desktops and while the main thread is stuck, and has the
//! emergency key (Ctrl+Shift+Alt+PrintScreen).
//! State bits: 1 active, 2 visible, 4 peeking, 8 has objects, 16 glitch, 32 names,
//! 64 scribbles, 128 plain strokes shown for a recording.
//! 30 (2026-12-04) what recordings, the magnifier and snips show (drawdoo_edit::capture; F6's menu): lParam =
//! mask << 16 | values over the 11 bits of `capture::BITS`; answered at once with all 11 as they are now, and bit 15
//! (mask 0: only asks). Mindoo's recodoo menu uses it; any program may.
//!
//! `drawdoo.exe [--cmd N] [--ahk HWND] [--test] [--dir DATA] [--app-dir DIR]
//! [--replay SCRIPT --shots DIR]`.

#![windows_subsystem = "windows"]

mod clipboard;
mod cursor;
mod dialogs;
mod guard;
mod hooks;
mod layers;
mod pixel;
mod render;
mod store;
mod sys;
mod targets;

use drawdoo_edit::editor::{self as ed, Art, Effect, Editor, Input, Ui};
use drawdoo_edit::model::{Monitor, PointExt, Space};
use layers::{Layer, Painter};
use serde::Deserialize;
use serde_json::{Value, json};
use skia_safe::{Canvas, IRect};
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use sys::wide;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::System::Threading as T;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

const MSG_CMD: u32 = 0x8541;
const MSG_STATE: u32 = 0x8542;
const CLASS: &str = "Drawdoo";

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

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct Settings {
    /// Where the drawdoos are kept.
    dir: String,
    select_radius: f64,
    select_radius_end: f64,
    extend_zone: f64,
    curve_zone: f64,
    show_zone: f64,
    thickness: f64,
    arrow_thickness: f64,
    rect_curvature: f64,
    handle_step: f64,
    bar_height: f64,
    batch_radius: f64,
    fit_tolerance: f64,
    free_smoothing: f64,
    /// Seconds between setting the hooks again while active.
    rehook_seconds: f64,
    /// Look up what shapes point at (window, UI element).
    targets: bool,
    /// While one of these programs is the window in front, Drawdoo hides and turns off (Task Manager always does).
    hide_for: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        let c = ed::Config::default();
        let dir = if Path::new(r"O:\Mindoos").is_dir() {
            r"O:\Mindoos\Drawdoos".to_string()
        } else {
            std::env::var("USERPROFILE").map(|h| format!(r"{h}\Documents\Drawdoos")).unwrap_or_else(|_| r"C:\Drawdoos".into())
        };
        Settings {
            dir,
            select_radius: c.select_radius,
            select_radius_end: c.select_radius_end,
            extend_zone: c.extend_zone,
            curve_zone: c.curve_zone,
            show_zone: c.show_zone,
            thickness: c.thickness,
            arrow_thickness: c.arrow_thickness,
            rect_curvature: c.rect_curvature,
            handle_step: c.handle_step,
            bar_height: c.bar_height,
            batch_radius: c.batch_radius,
            fit_tolerance: c.fit_tolerance,
            free_smoothing: c.free_smoothing,
            rehook_seconds: 5.0,
            targets: true,
            hide_for: vec!["Taskmgr.exe".into()],
        }
    }
}

const DEFAULT_SETTINGS: &str = "# Drawdoo's settings, read when it starts (sizes in full-HD pixels, times the screen's scale).
# dir: where the drawdoos are kept (drawdoo-#####.json + .ops.jsonl, events.jsonl)
# select_radius: 18      # a point's selection zone (smaller between close points)
# select_radius_end: 16  # an open object's end's selection zone
# extend_zone: 36        # an end's insert zone (beyond its selection zone)
# curve_zone: 36         # a curve's insert zone
# show_zone: 70          # unselected points show within this distance of the pointer
# thickness: 2           # new lines and shapes, until F4 sets other defaults
# arrow_thickness: 4     # an arrow's head (tail 5 %, middle 80 %), until F4 sets another
# rect_curvature: 0.15   # D's and S's corners, until F4 sets others
# handle_step: 0.04      # the wheel's handle, per notch, of the segment's length
# bar_height: 300        # the popup bar
# batch_radius: 40       # C's circle
# fit_tolerance: 4       # free-hand lines: how far the fitted curve may stray from the stroke
# free_smoothing: 6      # free-hand lines: the hand's wobble smoothed over this many pixels
# rehook_seconds: 5      # the hooks set again while active (AutoHotkey reloads)
# targets: true          # look up what shapes point at (window, UI element)
# hide_for: [Taskmgr.exe]  # in front of these programs Drawdoo hides and turns off (Task Manager always)
";

impl Settings {
    fn editor(&self) -> ed::Config {
        ed::Config {
            select_radius: self.select_radius,
            select_radius_end: self.select_radius_end,
            extend_zone: self.extend_zone,
            curve_zone: self.curve_zone,
            show_zone: self.show_zone,
            thickness: self.thickness,
            arrow_thickness: self.arrow_thickness,
            rect_curvature: self.rect_curvature,
            handle_step: self.handle_step,
            bar_height: self.bar_height,
            batch_radius: self.batch_radius,
            fit_tolerance: self.fit_tolerance,
            free_smoothing: self.free_smoothing,
            ..ed::Config::default()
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
        let name = wide(CLASS);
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
    let name = wide(CLASS);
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
    app_dir: PathBuf,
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
    /// The selection last written to events.jsonl, and when to look again.
    sel_logged: Value,
    sel_check_at: Instant,
    /// The cheat sheet laid out for (screen, side, scale).
    cheat_cache: Option<(([i64; 4], bool, u64), render::CheatLayout)>,
    /// The settings last saved (names, the artistic look, the padlock, F4's defaults, parent lines, the tips
    /// bar, the magnifier, F6's captures and colours): prefs.json.
    views: (bool, Art, bool, ed::Defaults, bool, bool, (f64, f64), drawdoo_edit::capture::Capture, drawdoo_edit::readout::Readout, bool),
    /// The tips bar's own window (over the taskbar, along the bottom of the screen under the pointer), and
    /// what it shows (drawn again when that changes).
    tips_layer: Option<Layer>,
    tips_key: u64,
    /// The bar's right end alone (the length, the colour under the pointer: `pixel`), which changes far oftener.
    readout_key: u64,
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
    /// A snip under way started a new snip idex: the idex that was open, put back if it ends with nothing.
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
    /// While a snip that opened a new snip idex is drawn: the drawing window's pixels as they were before (the
    /// drawing that was open stays on the screen, and in the snip if F6 says so).
    snip_backdrop: Option<Vec<u8>>,
}

/// How often the magnifier's copy of the screen is taken again while the pointer stands still.
const MAG_REFRESH: Duration = Duration::from_millis(40);

fn screen_space(screens: &[sys::Screen], desktop: [i32; 4]) -> Space {
    Space { kind: "screen".into(), desktop, monitors: screens.iter().map(|s| Monitor { rect: s.rect, work: s.work, scale: s.scale, primary: s.primary }).collect() }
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

fn rect_union(a: Option<[f64; 4]>, b: [f64; 4]) -> Option<[f64; 4]> {
    Some(match a {
        Some(a) => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
        None => b,
    })
}

impl App {
    fn new(a: &Args) -> Result<App, String> {
        let app_dir = a.app_dir.clone().unwrap_or_else(|| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| r"C:\Users\Public".into())).join("Umodo").join("Drawdoo"));
        std::fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;
        let _ = LOG_PATH.set(app_dir.join("drawdoo.log"));
        let cfg_path = app_dir.join("config.yaml");
        if !cfg_path.exists() {
            let _ = std::fs::write(&cfg_path, DEFAULT_SETTINGS);
        }
        let settings: Settings = std::fs::read_to_string(&cfg_path).ok().and_then(|t| serde_norway::from_str::<Option<Settings>>(&t).map_err(|e| log(&format!("config.yaml: {e}"))).ok().flatten()).unwrap_or_default();
        let dir = a.dir.clone().unwrap_or_else(|| PathBuf::from(&settings.dir));
        let mut store = store::Store::new(dir)?;
        let screens = sys::screens();
        let desktop = sys::desktop();
        let now = sys::now_ms();
        // The idex changed last, and its drawdoo (none yet: a new one).
        let last = store.recent(1).into_iter().next();
        let opened = match last {
            Some(r) => store.open_idex(&r.path).unwrap_or_else(|err| {
                log(&format!("could not open {}: {err}", r.path.display()));
                None
            }),
            None => {
                store.new_idex();
                None
            }
        };
        let (doc, ops) = opened.unwrap_or_else(|| (store.new_doc(now, screen_space(&screens, desktop)), Vec::new()));
        let mut editor = Editor::new(doc, ops, settings.editor());
        editor.now = now;
        editor.idex_name = store.idex_name();
        // The settings stay as they were left (Space+N names, F5 / F6 looks, the padlock, F4's defaults).
        let prefs: Value = std::fs::read_to_string(app_dir.join("prefs.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        editor.names = prefs["names"].as_bool().unwrap_or(false);
        editor.art = match prefs["art"].as_str() {
            Some(w) => Art::from_word(w),
            None => if prefs["artistic"].as_bool().unwrap_or(false) { Art::Glitch } else { Art::None },
        };
        editor.color_locked = prefs["color_locked"].as_bool().unwrap_or(true);
        if let Ok(d) = serde_json::from_value::<ed::Defaults>(prefs["defaults"].clone()) {
            editor.set_defaults(d);
        }
        editor.parent_lines = prefs["parent_lines"].as_bool().unwrap_or(true);
        editor.draw_points = prefs["draw_points"].as_bool().unwrap_or(false);
        editor.set_tips(prefs["tips"].as_bool().unwrap_or(true));
        if let Ok(m) = serde_json::from_value::<ed::Magnifier>(prefs["magnifier"].clone()) {
            editor.mag = m.clamped();
        }
        if let Ok(c) = serde_json::from_value::<drawdoo_edit::capture::Capture>(prefs["capture"].clone()) {
            editor.capture = c;
        }
        if let Ok(r) = serde_json::from_value::<drawdoo_edit::readout::Readout>(prefs["readout"].clone()) {
            editor.readout = r;
        }
        CAP_BITS.with(|b| b.set(editor.capture.bits()));
        let views = (editor.names, editor.art, editor.color_locked, editor.defaults.clone(), editor.parent_lines, editor.tips, (editor.mag.size, editor.mag.zoom), editor.capture, editor.readout, editor.draw_points);
        let store_idex = store.idex.clone();
        let cap = editor.capture;
        let draw = Layer::new("Drawdoo", desktop, true, !cap.objects_recorded())?;
        let edit = Layer::new("Drawdoo editing", desktop, true, !cap.widgets_recorded())?;
        let pins = Layer::new("Drawdoo pins", desktop, false, true)?;
        let (w, h) = (draw.w, draw.h);
        let msg_hwnd = message_window();
        Ok(App {
            editor,
            store,
            settings,
            app_dir,
            msg_hwnd,
            draw,
            edit,
            draw_p: Painter::new(w, h),
            edit_p: Painter::new(w, h),
            renderer: render::Renderer::with_base(store_idex),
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
            cheat_cache: None,
            views,
            tips_layer: None,
            tips_key: u64::MAX,
            readout_key: u64::MAX,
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
        if d.number == 0 { "a new drawdoo".into() } else { d.name.clone() }
    }

    fn event(&self, ev: &str, extra: Value) {
        self.store.event(sys::now_ms(), ev, &self.editor.doc, extra);
    }

    /// Names (Space+N), the artistic look (F5, F6), the padlock or F4's defaults changed: kept in
    /// prefs.json, told to Mindoo (not while a slider is still being dragged).
    fn views_changed(&mut self) {
        let e = &self.editor;
        if e.busy() {
            return;
        }
        let now = (e.names, e.art, e.color_locked, e.defaults.clone(), e.parent_lines, e.tips, (e.mag.size, e.mag.zoom), e.capture, e.readout, e.draw_points);
        if now == self.views {
            return;
        }
        if now.0 != self.views.0 {
            self.event("names", json!({"on": now.0}));
        }
        if now.1 != self.views.1 {
            self.event("artistic", json!({"on": now.1 != Art::None, "look": now.1.word()}));
        }
        if now.3 != self.views.3 {
            self.event("defaults", json!({"defaults": now.3}));
        }
        if now.7 != self.views.7 {
            self.event("capture", json!({"capture": now.7}));
        }
        let prefs = json!({"names": now.0, "art": now.1.word(), "artistic": now.1 != Art::None, "color_locked": now.2, "defaults": now.3, "parent_lines": now.4, "tips": now.5, "magnifier": {"size": now.6.0, "zoom": now.6.1}, "capture": now.7, "readout": now.8, "draw_points": now.9});
        self.views = now;
        let _ = std::fs::write(self.app_dir.join("prefs.json"), serde_json::to_string_pretty(&prefs).unwrap_or_default());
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
        self.event("recording", json!({"on": rec}));
        self.force_render();
        self.publish();
    }

    /// Which object has the active point (and what is selected), written to
    /// events.jsonl whenever it changes: Mindoo matches "this shape", said
    /// while recording, to it (the points are not in the screen recording).
    fn log_selection(&mut self) {
        let sel = self.editor.selection_summary();
        if sel != self.sel_logged {
            self.event("selection", sel.clone());
            self.sel_logged = sel;
        }
    }

    /// The state for AutoHotkey (0x8542), Mindoo's capture (state.json) and command 10.
    fn publish(&mut self) {
        let d = &self.editor.doc;
        let art = self.editor.art;
        // Pins only: off, for AutoHotkey (CapsLock alone stays its own) and Mindoo.
        let on = self.active && !self.constrained;
        let bits = on as u32
            | (self.visible as u32) << 1
            | (self.peek as u32) << 2
            | ((!d.objects.is_empty()) as u32) << 3
            | ((art == Art::Glitch) as u32) << 4
            | (self.editor.names as u32) << 5
            | ((art == Art::Scribbles) as u32) << 6
            | (self.rec_shown as u32) << 7
            | ((!self.covers.is_empty()) as u32) << 8;
        BITS.with(|b| b.set(bits));
        if self.listener != 0 {
            unsafe { W::PostMessageW(self.listener as F::HWND, MSG_STATE, bits as usize, self.msg_hwnd as isize) };
        }
        let path = (d.number != 0).then(|| self.store.snapshot_path(&d.name));
        let state = json!({
            "pid": std::process::id(), "active": on, "pins": self.constrained, "visible": self.visible, "peek": self.peek,
            "file": if d.number == 0 { Value::Null } else { json!(d.name) }, "number": d.number,
            "path": path.map(|p| p.display().to_string()), "dir": self.store.dir.display().to_string(),
            "events": self.store.dir.join("events.jsonl").display().to_string(),
            "objects": d.objects.len(), "t": sys::now_ms(), "artistic": art != Art::None, "art": art.word(), "names": self.editor.names,
            "recording": self.rec_shown, "vary": self.editor.defaults.vary, "capture": self.editor.capture, "capture_bits": self.editor.capture.bits(),
            "idex": self.store.idex_name(), "idex_path": self.store.idex.display().to_string(),
            "covers": self.covers,
            "exe": std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default(),
        });
        let _ = std::fs::write(self.app_dir.join("state.json"), serde_json::to_string_pretty(&state).unwrap_or_default());
    }

    fn update_screen_at(&mut self, x: i32, y: i32) {
        let s = sys::screen_at(&self.screens, x, y);
        let f = |r: [i32; 4]| [r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64];
        self.editor.set_screen(f(s.work), f(s.rect), s.scale);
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
        self.event("activated", json!({"foreground": {"title": fi.title, "exe": fi.exe}}));
        self.sel_logged = Value::Null;
        self.log_selection();
        self.publish();
        // Drawn first, then shown: a layer shown before it is drawn flashes its old picture.
        self.force_render();
        self.draw.raise();
        self.edit.raise();
        if let Some(t) = &self.tips_layer {
            t.raise();
        }
        log(&format!("activated ({})", self.file_label()));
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
        if hide {
            self.visible = false;
        }
        self.flush();
        self.event("deactivated", json!({"hidden": hide}));
        self.publish();
        self.force_render();
        log("deactivated");
        // Pinned pictures shown: on where they are.
        self.sync_pins();
    }

    /// The pictures shown over the programs, for Mindoo's recodoo (state.json `covers`, bit 256 while there are any):
    /// it looks at what is behind them. Looked at four times a second at most, told when they changed.
    fn sync_covers(&mut self) {
        if self.covers_at.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.covers_at = Instant::now();
        let now: Vec<Value> = if !self.visible || self.peek || (guard::away() != guard::Away::No && !self.replay) || !self.editor.doc.objects.iter().any(|o| o.picture.is_some()) {
            Vec::new()
        } else {
            let on = self.active && !self.constrained;
            self.editor
                .picture_covers(on)
                .into_iter()
                .filter_map(|(id, what, b)| {
                    let o = self.editor.doc.get(id)?;
                    let file = self.store.idex.join(o.picture.as_ref()?.file.replace('/', "\\"));
                    let r: Vec<i32> = b.iter().map(|v| v.round() as i32).collect();
                    Some(json!({"id": id, "name": o.name, "what": what, "rect": r, "file": file.display().to_string()}))
                })
                .collect()
        };
        if now != self.covers {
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
        self.event("pins", json!({"on": true}));
        self.publish();
        self.force_render();
        self.draw.raise();
        self.edit.raise();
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
        self.event("pins", json!({"on": false}));
        self.publish();
        self.force_render();
        log("pins off");
    }

    /// LWin+RButton (command 24): the snip, click, move, click: its first corner where the pointer is, the
    /// rectangle follows the pointer, a click sets the opposite corner and the screen under it becomes a sticky
    /// picture (in a snip idex); Drawdoo stays off everywhere else. Command 25 (its RButton let go) changes
    /// nothing.
    fn snip(&mut self) {
        if !self.visible {
            self.set_visible(true);
        }
        // Snips go to a snip idex of their own (snips\snip-#####): the open one while it is a snip idex holding
        // nothing but snips, else a new one (snipping no longer mixes into real work). The idex that was open
        // comes back if the snip ends with nothing.
        if !(self.store.in_snip_idex() && self.store.holds_only(&self.editor.doc, ed::Editor::is_snip)) {
            if self.snip_back.is_none() {
                self.snip_back = Some(self.store.idex.clone());
            }
            // The drawing on the screen stays there while the snip is drawn (the drawing window's picture as it was),
            // so a snip can hold it (F6: Snipped, Objects).
            if self.draw.shown() && !self.editor.doc.objects.is_empty() && self.snip_backdrop.is_none() {
                self.snip_backdrop = Some(self.draw.pixels().to_vec());
            }
            self.leave_current();
            self.store.new_snip_idex();
            let d = self.store.new_doc(sys::now_ms(), screen_space(&self.screens, self.desktop));
            self.show_doc(d, Vec::new());
            log(&format!("snip: a new snip idex, {}", self.store.idex_name()));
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
        self.visible = on;
        self.event(if on { "shown" } else { "hidden" }, json!({}));
        self.publish();
        self.force_render();
    }

    fn force_render(&mut self) {
        self.draw_p.invalidate();
        self.edit_p.invalidate();
        self.editor.dirty = true;
        self.render();
    }

    fn flush(&mut self) {
        self.save_due = None;
        let was_new = self.editor.doc.number == 0;
        let e = &mut self.editor;
        if let Err(err) = self.store.save(&mut e.doc, &mut e.history, &e.targets) {
            log(&format!("save failed: {err}"));
            self.editor.toast(format!("Drawdoo could not save: {err}"), 4000);
        }
        if was_new && self.editor.doc.number != 0 {
            self.event("file", json!({"created": true, "path": self.store.snapshot_path(&self.editor.doc.name).display().to_string()}));
            self.publish();
        }
    }

    /// Leaving the drawdoo (and idex) open now: saved; an empty one goes (store.leave).
    fn leave_current(&mut self) {
        self.flush();
        self.store.leave(&self.editor.doc, &self.editor.history);
    }

    /// Shows a drawdoo of the open idex (after `leave_current` and the store's idex set).
    fn show_doc(&mut self, doc: drawdoo_edit::model::Doc, ops: Vec<drawdoo_edit::ops::Op>) {
        self.editor.replace_doc(doc, ops);
        self.editor.idex_name = self.store.idex_name();
        self.renderer.base = self.store.idex.clone();
        let n = self.editor.doc.objects.len();
        let label = self.file_label();
        self.editor.toast(format!("{} · {label} · {n} object{}", self.store.idex_name(), if n == 1 { "" } else { "s" }), 1800);
        self.event("file", json!({"path": (self.editor.doc.number != 0).then(|| self.store.snapshot_path(&self.editor.doc.name).display().to_string())}));
        self.publish();
        self.force_render();
    }

    /// CapsLock & g: a new idex with a new drawdoo in it.
    fn new_file(&mut self) {
        self.leave_current();
        self.store.new_idex();
        let d = self.store.new_doc(sys::now_ms(), screen_space(&self.screens, self.desktop));
        self.show_doc(d, Vec::new());
    }

    /// An idex (a folder): its drawdoo, or a new one.
    fn open_idex(&mut self, folder: &Path) {
        self.leave_current();
        let back = self.store.idex.clone();
        match self.store.open_idex(folder) {
            Ok(Some((doc, ops))) => self.show_doc(doc, ops),
            Ok(None) => {
                let d = self.store.new_doc(sys::now_ms(), screen_space(&self.screens, self.desktop));
                self.show_doc(d, Vec::new());
            }
            Err(e) => {
                self.store.idex = back;
                self.editor.toast(format!("Could not open {}: {e}", folder.display()), 3000);
            }
        }
    }

    /// An idex or a drawdoo chosen in the recent idexes menu (F1).
    fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            return self.open_idex(path);
        }
        // A drawdoo file: its folder is its idex.
        if let Some(folder) = path.parent() {
            self.leave_current();
            match self.store.load(path) {
                Ok((doc, ops)) => {
                    self.store.idex = folder.to_path_buf();
                    self.show_doc(doc, ops);
                }
                Err(e) => self.editor.toast(format!("Could not open {}: {e}", path.display()), 3000),
            }
        }
    }

    /// F1: the idexes changed last, for the editor's menu.
    fn list_recent(&mut self) {
        self.flush();
        let cur = self.store.idex.clone();
        let files = self
            .store
            .recent(100)
            .into_iter()
            .map(|r| ed::RecentFile { current: r.path == cur, name: r.name, path: r.path.display().to_string(), when: ago(r.modified), objects: r.objects })
            .collect();
        self.editor.show_recent(files);
    }

    /// Space+N, I: the idex's folder renamed.
    fn rename_idex(&mut self, wanted: &str) {
        self.flush();
        let old = self.store.idex_name();
        match self.store.rename_idex(wanted, &self.editor.doc) {
            Ok(name) => {
                self.editor.idex_renamed(&old, &name);
                self.renderer.base = self.store.idex.clone();
                self.event("idex", json!({"renamed": {"from": old, "to": name}}));
                self.publish();
            }
            Err(e) => self.editor.toast(format!("Could not rename the idex: {e}"), 2500),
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
        let folder = if matches!(what, ed::Dialog::SaveIdexAs | ed::Dialog::OpenIdex | ed::Dialog::ImportIdex | ed::Dialog::ImportDrawdoos) { self.store.dir.clone() } else { dirs_pictures() };
        let name = format!("{} copy", self.store.idex_name());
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
            ed::Dialog::OpenIdex => self.open_idex(&paths[0]),
            ed::Dialog::SaveIdexAs => {
                self.flush();
                match self.store.save_idex_as(&paths[0], &self.editor.doc) {
                    Ok(name) => {
                        self.editor.idex_name = name.clone();
                        self.renderer.base = self.store.idex.clone();
                        self.editor.toast(format!("Saved as the idex {name}: it is the one open now"), 2200);
                        self.event("idex", json!({"saved_as": paths[0].display().to_string()}));
                        self.publish();
                    }
                    Err(e) => self.editor.toast(format!("Could not save the idex: {e}"), 3000),
                }
            }
            ed::Dialog::ImportIdex => self.import_idex(paths[0].clone()),
            ed::Dialog::ImportDrawdoos => self.import_drawdoos(&paths, "drawdoo files"),
            ed::Dialog::ImportPictures => self.import_pictures(&paths),
        }
        self.effects();
        self.force_render();
    }

    /// Another idex's drawdoos' objects and its loose pictures added to this one (it stays as it is).
    fn import_idex(&mut self, folder: PathBuf) {
        {
            {
                let files: Vec<PathBuf> = std::fs::read_dir(&folder).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json") && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n != "idex.json" && n != "state.json")).collect()).unwrap_or_default();
                let name = folder.file_name().and_then(|n| n.to_str()).unwrap_or("an idex").to_string();
                self.import_drawdoos(&files, &format!("the idex {name}"));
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

    /// Drawdoo files' objects added to the open drawdoo (their pictures copied into this idex).
    fn import_drawdoos(&mut self, files: &[PathBuf], what: &str) {
        let mut objs = Vec::new();
        for f in files {
            match self.store.load(f) {
                Ok((doc, _)) => {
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

    /// Picture files, each a picture (copied into the idex; where it came from kept).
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

    /// Ctrl+V: picture files or an image as pictures, an idex folder merged into this idex, else the objects
    /// copied in Drawdoo.
    fn paste(&mut self) {
        match clipboard::read(self.msg_hwnd) {
            Some(clipboard::Clip::Idex(dir)) => {
                self.import_idex(dir);
                self.effects();
                self.force_render();
            }
            Some(clipboard::Clip::Object { object, file }) => self.paste_object(&object, &file),
            Some(_) => self.paste_picture(),
            None => self.editor.paste(),
        }
    }

    /// Every window of Drawdoo's in or out of screen recordings as F6 says (`capture`).
    fn apply_capture(&mut self) {
        let c = self.editor.capture;
        sys::exclude_from_capture(self.draw.hwnd, !c.objects_recorded());
        sys::exclude_from_capture(self.edit.hwnd, !c.widgets_recorded());
        if let Some(t) = &self.tips_layer {
            sys::exclude_from_capture(t.hwnd, !c.widgets_recorded());
        }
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
        self.capture_with(x, y, w, h, None)
    }

    /// `capture_under`, with Mindoo's widgets in (`mindoo` Some(true)) or out of (Some(false)) the copy for that
    /// moment when that isn't how they are already.
    fn capture_with(&mut self, x: i32, y: i32, w: i32, h: i32, mindoo: Option<bool>) -> Option<Vec<u8>> {
        for hw in [Some(self.draw.hwnd), Some(self.edit.hwnd), self.tips_layer.as_ref().map(|l| l.hwnd), self.mag_layer.as_ref().map(|l| l.hwnd)].into_iter().flatten() {
            sys::exclude_from_capture(hw, true);
        }
        let asked = match (mindoo, mindoo_recorded()) {
            (Some(want), Some(now)) if want != now => mindoo_cmd(33, if want { 1 } else { 2 }).is_some(),
            _ => false,
        };
        std::thread::sleep(Duration::from_millis(80));
        let shot = sys::capture_rgba(x, y, w, h);
        if asked {
            mindoo_cmd(33, 0);
        }
        self.apply_capture();
        shot
    }

    /// Drawdoo's own windows' pixels (premultiplied BGRA, as shown) over `rgba` (straight RGBA, opaque: a copy
    /// of the screen at desktop `x`, `y`, `w` x `h`), the windows chosen: the drawing, the widgets (the editing
    /// window and the tips bar), the magnifier, in their order on the screen.
    #[allow(clippy::too_many_arguments)]
    fn composite_layers(&mut self, rgba: &mut [u8], x: i32, y: i32, w: i32, h: i32, objects: bool, widgets: bool, magnifier: bool) {
        let mut layers: Vec<&mut Layer> = Vec::new();
        if objects && self.draw.shown() {
            layers.push(&mut self.draw);
        }
        if widgets && self.edit.shown() {
            layers.push(&mut self.edit);
        }
        if widgets {
            if let Some(t) = self.tips_layer.as_mut().filter(|t| t.shown()) {
                layers.push(t);
            }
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
                    self.editor.toast("The picture is here, but another program holds the clipboard: RButton, Copy image", 3000);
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
        let mut shot = self.capture_with(x, y, w, h, mindoo);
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
            render::draw_picture(c, &plain, &geo, &self.store.idex);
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
            Some(clipboard::Clip::Idex(_)) => {}
            Some(clipboard::Clip::Object { object, file }) => self.paste_object(&object, &file),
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
    /// From another idex, its image is copied into this one.
    fn paste_object(&mut self, object: &serde_json::Value, file: &Path) {
        let Ok(mut o) = serde_json::from_value::<drawdoo_edit::model::Object>(object.clone()) else { return };
        let Some(pic) = o.picture.as_mut() else { return };
        let rel = match file.strip_prefix(&self.store.idex) {
            Ok(r) => Ok(r.display().to_string().replace('\\', "/")),
            Err(_) => self.store.add_picture(file, &self.editor.doc),
        };
        match rel {
            Ok(r) => {
                pic.file = r;
                self.editor.paste_objects(&[o], false);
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
        let Some(file) = o.picture.as_ref().map(|p| self.store.idex.join(p.file.replace('/', "\\"))) else { return false };
        let Some((w, h, rgba, png)) = self.picture_as_shown(&o, &file) else { return false };
        let Ok(v) = serde_json::to_value(&o) else { return false };
        let ok = clipboard::set_image(self.msg_hwnd, w, h, &rgba, &png, &v, &file);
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
            render::draw_picture(c, &plain, &geo, &self.store.idex);
        }
        let png = surface.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None)?.as_bytes().to_vec();
        let (w, h, rgba) = clipboard::decode(&png)?;
        Some((w, h, rgba, png))
    }

    /// CapsLock+D: the screen (without the drawdoo) as a picture under everything (Drawdoo off: in a new idex).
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

    /// Whether the tips bar shows.
    fn tips_shown(&self) -> bool {
        self.active && !self.constrained && !self.peek && self.editor.tips
    }

    /// The colour under the pointer changed (`pixel`): its place in the tips bar is drawn again.
    fn pixel_seen(&mut self) {
        let Some((at, c)) = pixel::take() else { return };
        self.set_pixel(at, c);
        // (Else the bar comes with everything else in a moment.)
        if self.tips_shown() && !self.editor.dirty {
            self.render_tips();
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
        let centre = if beside { render::magnifier_beside(at, n, d, e.screen, s) } else { (at.0 as f64 + 0.5, at.1 as f64 + 0.5) };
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
                self.flush();
                self.event("file", json!({"renamed": {"from": old, "to": name}}));
                self.publish();
            }
            Err(e) => self.editor.toast(format!("Could not rename: {e}"), 2500),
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
        if matches!(cmd, 1 | 2 | 4 | 5 | 8 | 23 | 24) && !self.replay {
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
                    self.event("peek", json!({}));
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
                    self.event("unpeek", json!({}));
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
                if self.active {
                    self.editor.toggle_cheat();
                    self.editor.dirty = true;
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
            Raw::Key { vk, down } => {
                if down {
                    self.keys.insert(vk);
                } else {
                    self.keys.remove(&vk);
                }
                let text = down && self.editor.wants_text();
                let chars = if text { sys::key_text(vk, &self.keys) } else { None };
                self.editor.input(Input::Key { vk, down });
                if let Some(s) = chars {
                    if self.editor.wants_text() {
                        for c in s.chars() {
                            self.editor.input(Input::Char(c));
                        }
                    }
                }
            }
            Raw::Button { b: ed::Btn::R, down: true, .. } if self.constrained && !self.editor.snipping() && (self.keys.contains(&0x5B) || sys::button_down(0x5B)) => {
                // LWin+RButton on a pin (Drawdoo's there, so AutoHotkey never sees it): a new snip all the same.
                self.snip();
            }
            Raw::Button { b, down, x, y } => {
                if !self.relative {
                    // While the pointer is steered the editor knows where it is.
                    self.update_screen_at(x, y);
                    self.editor.input(Input::Move { x: x as f64, y: y as f64 });
                }
                // The eyedropper takes what is under the pointer as the button goes down.
                self.update_loupe();
                self.editor.input(Input::Button { b, down });
            }
            Raw::Move { x, y } => {
                if self.relative {
                    debug!("move {x} {y} while relative");
                }
                self.update_screen_at(x, y);
                self.editor.input(Input::Move { x: x as f64, y: y as f64 });
            }
            Raw::Delta { dx, dy } => {
                debug!("delta {dx} {dy}");
                self.editor.input(Input::Delta { dx: dx as f64, dy: dy as f64 })
            }
            Raw::Wheel { notches } => self.editor.input(Input::Wheel { notches }),
        }
        // A text field open (renaming, a colour field) or a menu: every key is Drawdoo's; else only those
        // it uses.
        hooks::set_text(self.active && (self.editor.wants_text() || self.editor.menu_open()));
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
                Effect::RenameIdex(name) => self.rename_idex(&name),
                Effect::Dialog(what) => self.start_dialog(what),
                Effect::PastePicture => self.paste_picture(),
                Effect::Paste => self.paste(),
                Effect::Copied => clipboard::clear(self.msg_hwnd),
                Effect::CopyPicture(id) => {
                    let ok = self.copy_picture(id);
                    self.editor.toast(if ok { "Image copied" } else { "Could not copy the image (its file is gone, or another program holds the clipboard)" }, if ok { 1000 } else { 3000 });
                }
                Effect::CopyColor => self.copy_color(),
                Effect::Grab(id) => {
                    self.grab_picture(id);
                    if self.snip_backdrop.take().is_some() {
                        self.force_render();
                    }
                    // The snip has its picture: its idex stays open.
                    self.snip_back = None;
                }
                // A key held through the snip that Windows kept down after it went up is let go; a snip that
                // started a new snip idex and ended with nothing puts the idex that was open back.
                Effect::SnipEnded => {
                    hooks::release_stuck_soon();
                    if self.snip_backdrop.take().is_some() {
                        self.force_render();
                    }
                    if let Some(back) = self.snip_back.take() {
                        if self.editor.doc.objects.is_empty() && back.is_dir() {
                            self.open_idex(&back);
                        }
                    }
                }
                Effect::BakePicture(id) => self.bake_picture(id),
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
        if self.save_due.is_some_and(|t| t <= now) {
            self.flush();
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
        next.saturating_duration_since(now).as_millis().clamp(1, 250) as u32
    }

    fn render(&mut self) {
        if !self.editor.dirty {
            return;
        }
        self.editor.dirty = false;
        self.last_render = Instant::now();
        self.editor.prepare();
        self.render_tips();
        self.render_magnifier();
        let cheat = if self.editor.cheat && self.active {
            let sc = self.editor.screen;
            let key = ([sc[0] as i64, sc[1] as i64, sc[2] as i64, sc[3] as i64], self.editor.cheat_right, self.editor.scale.to_bits());
            if self.cheat_cache.as_ref().is_none_or(|(k, _)| *k != key) {
                self.cheat_cache = Some((key, render::cheat_layout(ed::CHEAT_SHEET, sc, self.editor.cheat_right, self.editor.scale)));
            }
            let l = &self.cheat_cache.as_ref().unwrap().1;
            self.editor.cheat_rect = Some(l.rect);
            self.editor.cheat_max_scroll = l.max_scroll;
            self.editor.cheat_scroll = self.editor.cheat_scroll.min(l.max_scroll);
            true
        } else {
            self.editor.cheat_rect = None;
            false
        };
        if self.active && !self.replay {
            let shape = self.editor.cursor_shape();
            self.cursors.show(shape, self.editor.scale);
        }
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
                if let Some((raw, w)) = e.preview() {
                    for p in raw {
                        let r = w / 2.0 + m;
                        dyn_rect = rect_union(dyn_rect, [p.x - r, p.y - r, p.x + r, p.y + r]);
                    }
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
                let preview = if strokes { e.preview() } else { None };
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
                    if let Some((raw, w)) = preview {
                        match art {
                            Art::Glitch => render::Renderer::default().preview_art(c, raw, w, e.preview_color(), s),
                            Art::Scribbles => render::Renderer::default().preview_scribbles(c, raw, w, e.preview_color(), s),
                            Art::None => render::Renderer::default().preview(c, raw, w, e.preview_color(), s),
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
        let cheat = if cheat { self.cheat_cache.as_ref().map(|(_, l)| l) } else { None };
        let cheat_scroll = e.cheat_scroll;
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
            if let Some(l) = cheat {
                render::cheat_sheet(c, l, cheat_scroll, s);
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

    /// The tips bar (while Drawdoo is on and the bar is switched on): its own window along the bottom of the
    /// screen under the pointer, over the taskbar; drawn again only when what it shows changes, and only its right
    /// end (the length, the colour under the pointer) when only that does.
    fn render_tips(&mut self) {
        let want = if self.tips_shown() { self.editor.tips_rect() } else { None };
        let Some(r) = want else {
            if let Some(l) = &mut self.tips_layer {
                l.hide();
            }
            self.editor.tips_more = None;
            return;
        };
        let ri = [r[0].round() as i32, r[1].round() as i32, r[2].round() as i32, r[3].round() as i32];
        if self.tips_layer.as_ref().is_none_or(|l| [l.x, l.y, l.x + l.w, l.y + l.h] != ri) {
            self.tips_layer = match Layer::new("Drawdoo tips", ri, true, !self.editor.capture.widgets_recorded()) {
                Ok(l) => Some(l),
                Err(e) => {
                    log(&format!("tips bar: {e}"));
                    None
                }
            };
            self.tips_key = u64::MAX;
        }
        let s = self.editor.scale;
        let tips = self.editor.tips_now();
        let length = self.editor.selected_length();
        let pixel = self.editor.pixel;
        let right = render::readout_layout(&self.editor.readout.shown(), length, r, s);
        // The tips keep left of the readout.
        let layout = render::tips_layout(&tips, [r[0], r[1], right.left(), r[3]], drawdoo_edit::tips::LINES, s);
        let more = layout.more();
        self.editor.tips_more = more;
        let c = self.editor.cursor;
        let hover = more.is_some_and(|m| c.x >= m[0] && c.x < m[2] && c.y >= m[1] && c.y < m[3]);
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            tips.hash(&mut h);
            ri.hash(&mut h);
            hover.hash(&mut h);
            s.to_bits().hash(&mut h);
            layout.sections.len().hash(&mut h);
            right.left().to_bits().hash(&mut h);
            self.editor.readout.shown().hash(&mut h);
            h.finish()
        };
        let readout_key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (pixel, length.map(|l| l.round() as i64)).hash(&mut h);
            h.finish()
        };
        let Some(layer) = &mut self.tips_layer else { return };
        let all = key != self.tips_key;
        if all || readout_key != self.readout_key {
            self.tips_key = key;
            self.readout_key = readout_key;
            let (w, h) = (layer.w, layer.h);
            let info = skia_safe::ImageInfo::new_n32_premul((w, h), None);
            if let Some(mut surf) = skia_safe::surfaces::wrap_pixels(&info, layer.pixels(), (w * 4) as usize, None) {
                let cv = surf.canvas();
                if all {
                    cv.clear(skia_safe::Color::TRANSPARENT);
                    render::tips_bar(cv, &tips, &layout, r, hover, s);
                }
                render::readout(cv, &right, pixel, length, r, s);
            }
            let part = right.rect();
            layer.update((!all).then(|| IRect::new((part[0] - r[0]).floor() as i32, 0, (part[2] - r[0]).ceil() as i32, h)));
        }
        if !layer.shown() {
            layer.show();
        }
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
            self.sync_pins();
            self.sync_covers();
            self.tick();
            self.update_magnifier();
            pixel::watch(self.tips_shown().then(|| self.pointer_at()));
            if self.editor.dirty && self.last_render.elapsed() >= RENDER_GAP {
                self.render();
            }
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

/// Each context's tips laid out in a full-HD-wide bar (times `s`) of 2 and of 3 lines: how many tips,
/// how many show, whether "More on cheat sheet" comes; with how often the context is expected, the share of
/// the time "More" shows for each line count.
fn tips_report(s: f64) -> String {
    use drawdoo_edit::tips::{ctx::*, tips_for};
    // (name, context, held keys, how much of the time it is expected to be the context).
    let cases: &[(&str, u64, &[&str], f64)] = &[
        ("idle, nothing", IDLE, &[], 10.0),
        ("idle, points selected", IDLE | SEL, &[], 18.0),
        ("on a point", IDLE | ON_POINT, &[], 4.0),
        ("on a point, points selected", IDLE | ON_POINT | SEL, &[], 8.0),
        ("on an end", IDLE | ON_END, &[], 2.0),
        ("on a curve", IDLE | ON_CURVE | SEL, &[], 4.0),
        ("on a handle", IDLE | ON_HANDLE | HANDLES | SEL, &[], 1.5),
        ("on a tick", IDLE | ON_TICK | SEL, &[], 1.5),
        ("ticks selected", IDLE | TICKS, &[], 1.0),
        ("handles shown", IDLE | HANDLES | SEL, &[], 2.0),
        ("Space held", IDLE | SEL, &["Space"], 1.0),
        ("Tab held", IDLE | SEL, &["Tab"], 1.0),
        ("Ctrl held", IDLE | SEL, &["Ctrl"], 1.5),
        ("Alt held", IDLE | SEL, &["Alt"], 1.0),
        ("Shift held on a point", IDLE | ON_POINT | SEL, &["Shift"], 0.5),
        ("vkC0 held", IDLE | SEL, &["vkC0"], 0.5),
        ("LWin held", IDLE | SEL | HANDLES, &["LWin"], 1.0),
        ("F1 held", IDLE, &["F1"], 0.3),
        ("creating a line", CREATING, &[], 8.0),
        ("creating a rectangle", RECT, &[], 4.0),
        ("free-hand", FREE, &[], 2.0),
        ("moving points", MOVING, &[], 9.0),
        ("inserting", INSERTING, &[], 2.0),
        ("a bar held", BAR_HELD, &[], 3.0),
        ("a scale bar held", BAR_HELD | BAR_SCALE, &[], 1.0),
        ("a sticky bar", BAR_STICKY | STICKY_OTHER, &[], 1.0),
        ("a sticky roundness bar", BAR_STICKY | STICKY_ROUND, &[], 1.0),
        ("a sticky scale bar", BAR_STICKY | STICKY_SCALE | BAR_SCALE, &[], 1.0),
        ("deleting", DELETING, &[], 2.0),
        ("a handle dragged", HANDLE_DRAG, &[], 1.0),
        ("a tick dragged", TICK_DRAG, &[], 1.0),
        ("Shift+X", SIMPLIFY, &[], 0.3),
        ("batch mode", BATCH, &[], 0.5),
        ("a menu", MENU, &[], 2.0),
        ("recent idexes", RECENT, &[], 0.5),
        ("a text field", TEXT, &[], 1.0),
        ("a comment", TEXT | COMMENT, &[], 0.5),
        ("the colour panel", COLOR, &[], 1.0),
        ("the eyedropper", EYEDROPPER, &[], 0.3),
        ("F4's panel", DEFAULTS, &[], 0.2),
    ];
    // Left of the readout at its widest as it comes (HSV and RGB, and a length).
    let bar = [0.0, 0.0, 1920.0 * s, 44.0 * s];
    let right = render::readout_layout(&drawdoo_edit::readout::Readout::default().shown(), Some(1000.0), bar, s);
    let rect = [0.0, 0.0, right.left(), 66.0 * s];
    let mut out = String::from("context | tips | shown with 2 lines | with 3 lines | weight\n");
    let (mut more2, mut more3, mut all) = (0.0, 0.0, 0.0);
    for &(name, c, held, wgt) in cases {
        let tips = tips_for(c, held);
        let l2 = render::tips_layout(&tips, rect, 2, s);
        let l3 = render::tips_layout(&tips, rect, 3, s);
        let m = |l: &render::TipsLayout| if l.more().is_some() { " + More" } else { "" };
        out.push_str(&format!("{name} | {} | {}{} | {}{} | {wgt}\n", tips.len(), l2.shown(), m(&l2), l3.shown(), m(&l3)));
        all += wgt;
        if l2.more().is_some() {
            more2 += wgt;
        }
        if l3.more().is_some() {
            more3 += wgt;
        }
    }
    out.push_str(&format!("More shows {:.0} % of the time with 2 lines, {:.0} % with 3\n", 100.0 * more2 / all, 100.0 * more3 / all));
    out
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
    if let Some(t) = app.tips_layer.as_mut().filter(|t| t.shown()) {
        let (tw, th, tx, ty) = (t.w, t.h, t.x, t.y);
        let tinfo = skia_safe::ImageInfo::new_n32_premul((tw, th), None);
        let px = t.pixels().to_vec();
        if let Some(img) = skia_safe::images::raster_from_data(&tinfo, skia_safe::Data::new_copy(&px), (tw * 4) as usize) {
            c.draw_image(&img, ((tx - dx) as f32, (ty - dy) as f32), None);
        }
    }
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
        app.editor.input(ev);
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
            // CapsLock alone (AutoHotkey's command 11): the cheat sheet.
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
            // clipboard on|off: snips and Copy image go to the real clipboard (off in a replay unless said).
            "clipboard" => app.replay_clipboard = w.get(1).copied() != Some("off"),
            // tipsreport <file>: for each context, how many tips there are and how many show with 2 and 3 lines.
            "tipsreport" => {
                let out = PathBuf::from(line.splitn(2, ' ').nth(1).unwrap_or("tips-report.txt").trim());
                let _ = std::fs::write(&out, tips_report(app.editor.scale.max(1.0)));
            }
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

/// `--describe <drawdoo.json> --until <unix ms> --out <file.json>`: the file as it was at that
/// time (later operations taken back), with what each object looks like and pointed at then. For
/// Mindoo's recodoo processing: the drawings as they were when the session ended.
fn describe(path: &Path, until: Option<i64>, out: &Path) -> Result<usize, String> {
    let dir = path.parent().ok_or("no folder")?.to_path_buf();
    let store = store::Store { idex: dir.clone(), dir };
    let (mut doc, ops) = store.load(path)?;
    let until = until.unwrap_or(i64::MAX);
    let n = drawdoo_edit::ops::rewind(&mut doc, &ops, until);
    let targets = drawdoo_edit::ops::targets_until(&ops, until);
    let mut snap = drawdoo_edit::describe::snapshot(&doc, &targets);
    snap["as_of"] = json!(until);
    snap["operations_taken_back"] = json!(n);
    std::fs::write(out, serde_json::to_string_pretty(&snap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(n)
}

fn main() {
    let a = args();
    if let (Some(path), Some(out)) = (&a.describe, &a.out) {
        if let Err(e) = describe(path, a.until, out) {
            let _ = std::fs::write(out.with_extension("error.txt"), e);
            std::process::exit(2);
        }
        return;
    }
    if let Some(cmd) = a.cmd {
        if a.replay.is_none() && forward(cmd, a.ahk) {
            return;
        }
    }
    let name = wide(if a.replay.is_some() || a.test { "Local\\DrawdooTest" } else { "Local\\Drawdoo" });
    let mutex = unsafe { T::CreateMutexW(null(), 1, name.as_ptr()) };
    if !mutex.is_null() && unsafe { F::GetLastError() } == F::ERROR_ALREADY_EXISTS {
        if let Some(cmd) = a.cmd {
            forward(cmd, a.ahk);
        }
        return;
    }
    sys::dpi_aware();
    TEST_MODE.store(a.test, std::sync::atomic::Ordering::SeqCst);
    std::panic::set_hook(Box::new(|info| {
        // Never leave the keyboard trapped: the hooks let go, and the process ends (which removes them).
        hooks::release_all();
        sys::clip_cursor(None);
        log(&format!("panic: {info}"));
        std::process::exit(3);
    }));
    let mut app = match App::new(&a) {
        Ok(app) => app,
        Err(e) => {
            sys::message_box(&format!("Drawdoo could not start: {e}"));
            return;
        }
    };
    log(&format!("started (pid {}, files in {})", std::process::id(), app.store.dir.display()));
    if let Some(script) = &a.replay {
        hooks::start(sys::thread_id(), true);
        if let Err(e) = replay(&mut app, script, a.shots.as_deref()) {
            log(&format!("replay failed: {e}"));
        }
        hooks::stop();
        return;
    }
    hooks::start(sys::thread_id(), a.test);
    // After the hooks (they say the main thread is alive): Task Manager, the virtual desktops, the emergency key.
    guard::start(sys::thread_id(), app.settings.hide_for.clone(), true);
    app.event("started", json!({"pid": std::process::id()}));
    app.publish();
    // Pinned pictures in the drawdoo opened: on where they are.
    app.sync_pins();
    if let Some(cmd) = a.cmd {
        app.command(cmd, a.ahk);
    }
    app.run();
    app.deactivate(false);
    app.flush();
    app.event("quit", json!({}));
    hooks::stop();
}
