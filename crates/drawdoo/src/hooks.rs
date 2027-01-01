//! The low-level keyboard and mouse hooks, on a thread of their own that does
//! nothing else, so a busy drawing thread never slows the computer's input.
//!
//! While Drawdoo is active the hooks swallow the keys it uses (`used`), every
//! button and the wheel, and hand them to the main thread, with these exceptions:
//! - keys Drawdoo has no use for (the Windows keys, other letters and function
//!   keys, media keys...) go on to the program in front, as if Drawdoo were
//!   not there; while a text field is open (renaming) every key is Drawdoo's;
//! - while a Windows key is held, everything goes on (Win+D, Win+Shift+S...),
//!   except LWin alone or with the mouse and the wheel while active: Drawdoo's
//!   (its handles). A keyboard key pressed with it hands it to Windows after
//!   all: LWin and that key are sent again, in order, and the rest passes;
//! - CapsLock, and whatever is pressed while it is held, go on to AutoHotkey
//!   (CapsLock & f/h/g/d reach Drawdoo through AutoHotkey; Mindoo's CapsLock
//!   keys keep working while you draw);
//! - a key going up whose going down was passed on is passed on too (the
//!   CapsLock & f that turned Drawdoo on);
//! - a key Windows holds down already (its going down passed, or came before
//!   the hooks were set: the LWin of LWin+RButton, held through the snip) is
//!   never taken half-way: its repeats pass, and so does its going up, so
//!   Windows never keeps a key down that is up (a stuck LWin made CapsLock+F /
//!   CapsLock+G open Windows' Win+F / Win+G apps). If Drawdoo took a click or a
//!   key while Windows held a Windows key, that key's going up comes after a
//!   masking key (vkE8), so the Start menu doesn't open;
//! - a key going up whose going down was swallowed is swallowed too, even
//!   after Drawdoo went inactive;
//! - as a safety net, when a mode that takes the keys ends (`release_stuck`),
//!   a Ctrl, Shift, Alt or Windows key that Windows still holds down but that
//!   these hooks last saw go up is let go (sent up, a Windows key masked);
//! - keys and clicks sent by other programs pass (AutoHotkey's Send), except
//!   the tests' own, marked ones;
//! - PrintScreen always passes, and with Ctrl, Shift and Alt (swallowed or
//!   not) it is the emergency key: AutoHotkey and Drawdoo end (`guard`);
//! - Ctrl+Shift+Esc always opens Task Manager: the Ctrl and Shift Drawdoo
//!   swallowed are sent to Windows again with the Esc.
//! Pointer moves pass (the pointer must move); they are handed over too. While
//! a gesture steers the pointer itself (`set_relative`: a popup bar, dragging a
//! point) they are swallowed instead and handed over as distances: in the
//! hook, the cursor is still where it was before the move, and the move's
//! point is not yet confined to the screen, so `pt - GetCursorPos()` is how far
//! the mouse moved (pointer speed included; tested in drawdoo-feasibility).
//!
//! Pins (the snip mode, `set_constrained`): Drawdoo is on only where its
//! pinned pictures are. There the hooks take the buttons and the wheel, and the
//! keys once a click went to a pin (until a click goes elsewhere; Ctrl+V is
//! never theirs, so an image just snipped is pasted in the program); everywhere
//! else everything passes, as if Drawdoo were off, and moves are handed over
//! only inside (and the first one out). While Drawdoo grabs everything for a
//! moment (a snip being drawn, a pin dragged, a menu open) it is fully on, and
//! button ups it did not swallow (the RButton of LWin+RButton) are handed over
//! too, passing on as well.
//!
//! Umodo's panels over the screen (`set_panels`): the mouse is theirs where one of them lies, unless it belongs to what is
//! being drawn. Nothing of it is taken or handed over there, but that the pointer has gone onto one.
//!
//! The main thread proves it is alive (`alive`); if it stops for 3 seconds the
//! hooks let everything through, so a stuck Drawdoo can never trap the
//! keyboard. The hooks prove they are called (`uncovered_input`): if input goes by them
//! while Drawdoo is on (Windows removed them, their thread stopped), the guard
//! sets them again, and turns Drawdoo off if that does not help. Hooks installed last are called first, so the hooks are set
//! again on each activation, when AutoHotkey says hello after a reload, and
//! every few seconds while active.

use drawdoo_edit::editor::Btn;
use std::collections::{HashMap, HashSet};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// What the tests' own input carries (as in tools/drawdoo-feasibility).
pub const TEST_MARK: usize = 0x0D0D_D00D;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Raw {
    Key { vk: u16, down: bool },
    Button { b: Btn, down: bool, x: i32, y: i32 },
    Move { x: i32, y: i32 },
    /// How far the pointer would have moved (its moves are swallowed: `set_relative`).
    Delta { dx: i32, dy: i32 },
    Wheel { notches: f64 },
    /// The pointer has gone onto one of Umodo's panels.
    OnPanel,
    /// The main thread stopped answering and the hooks let go.
    FailSafe,
    /// Input kept going by the hooks, set again or not (the guard): Drawdoo turns off.
    HooksGone,
}

pub const WM_INPUT_READY: u32 = W::WM_APP + 40;
const CMD_HOOK: u32 = W::WM_APP + 41;
const CMD_UNHOOK: u32 = W::WM_APP + 42;
const CMD_QUIT: u32 = W::WM_APP + 43;
const CMD_RELEASE: u32 = W::WM_APP + 46;
const CMD_LOSE: u32 = W::WM_APP + 47;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static RELATIVE: AtomicBool = AtomicBool::new(false);
static TEST_ONLY: AtomicBool = AtomicBool::new(false);
/// A text field is open: every key is Drawdoo's (typing a name).
static TEXT: AtomicBool = AtomicBool::new(false);
static WAKE_PENDING: AtomicBool = AtomicBool::new(false);
static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static ALIVE: AtomicU64 = AtomicU64::new(0);
static KB: AtomicIsize = AtomicIsize::new(0);
static MS: AtomicIsize = AtomicIsize::new(0);
static QUEUE: Mutex<Vec<Raw>> = Mutex::new(Vec::new());
/// Pins: on only in `REGION` (left, top, right, bottom), unless `GRAB`.
static CONSTRAINED: AtomicBool = AtomicBool::new(false);
static GRAB: AtomicBool = AtomicBool::new(false);
static REGION: Mutex<Vec<[i32; 4]>> = Mutex::new(Vec::new());
/// The last click went to a pin: the keys are Drawdoo's while the pointer is over one.
static PIN_FOCUS: AtomicBool = AtomicBool::new(false);
/// The last move handed over was inside the region (the first one out is handed over too).
static INSIDE: AtomicBool = AtomicBool::new(false);
/// The emergency key went down (Drawdoo ends in a moment).
static EMERGENCY: AtomicBool = AtomicBool::new(false);
/// When a hook was last called (`sys::tick_ms`): input that goes by them while on means they are gone
/// (`uncovered_input`).
static LAST_CALL: AtomicU64 = AtomicU64::new(0);
/// Umodo's panels are over the screen, in windows of this class.
static PANELS: AtomicBool = AtomicBool::new(false);
static PANEL_CLASS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
/// The mouse belongs to what is being drawn or dragged, wherever it is.
static BUSY: AtomicBool = AtomicBool::new(false);
/// The buttons that went down on a panel, a bit each: until they are up, the mouse is the panel's.
static THEIRS: AtomicU8 = AtomicU8::new(0);
/// The pointer was on a panel last.
static ON_PANEL: AtomicBool = AtomicBool::new(false);

struct State {
    caps: bool,
    /// A Windows key is held (passed on): everything goes on with it.
    win: bool,
    /// LWin is down and Drawdoo's (swallowed); `lwin_sent`: a keyboard key came with it, so it went to
    /// Windows after all (and its going up passes too).
    lwin: bool,
    lwin_sent: bool,
    swallowed: HashSet<u16>,
    /// Pins only: a Ctrl or Shift that went to Windows too (Drawdoo is told of its going up).
    shared: HashSet<u16>,
    buttons: HashSet<u8>,
    want_unhook: bool,
    /// Each key as these hooks last saw it physically (the tests' marked keys too): true down. Forgotten when the
    /// hooks are set after a time without them (what happened meanwhile is unknown).
    phys: HashMap<u16, bool>,
    /// Drawdoo took a click, the wheel or a key while Windows held a Windows key down: that key's going up gets a
    /// masking key first (else Windows opens the Start menu).
    win_mask: bool,
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State { caps: false, win: false, lwin: false, lwin_sent: false, swallowed: HashSet::new(), shared: HashSet::new(), buttons: HashSet::new(), want_unhook: false, phys: HashMap::new(), win_mask: false });
}

/// The Windows keys.
const WIN: [u16; 2] = [0x5B, 0x5C];
/// The keys a stuck state hurts most: the Windows keys, the left and right Shift, Ctrl and Alt.
const MODS: [u16; 8] = [0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5];
/// An unassigned key: sent between a Windows key's going down and up, Windows doesn't open the Start menu.
const MASK: u16 = 0xE8;

/// Windows holds the key down (in a hook: before the event being decided, which is not counted yet).
fn windows_holds(vk: u16) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    if cfg!(test) {
        // The tests decide without the real keyboard (someone may be typing).
        return false;
    }
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Drawdoo is taking an event: if Windows holds a Windows key, its going up will be masked.
fn note_taken(s: &mut State) {
    if WIN.iter().any(|v| windows_holds(*v)) {
        s.win_mask = true;
    }
}

fn push(e: Raw) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push(e);
    }
    if !WAKE_PENDING.swap(true, SeqCst) {
        unsafe { W::PostThreadMessageW(MAIN_THREAD.load(SeqCst), WM_INPUT_READY, 0, 0) };
    }
}

/// Everything the hooks handed over since the last call.
pub fn take() -> Vec<Raw> {
    WAKE_PENDING.store(false, SeqCst);
    QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

/// The main thread is alive (call it often: each turn of its loop and on a timer).
pub fn alive() {
    ALIVE.store(crate::sys::tick_ms(), SeqCst);
}

fn stale() -> bool {
    since_alive() > 3000
}

/// How long ago the main thread last proved it is alive, in ms (the guard hides Drawdoo's windows past 3 s).
pub fn since_alive() -> u64 {
    crate::sys::tick_ms().saturating_sub(ALIVE.load(SeqCst))
}

const CTRL: [u16; 3] = [0x11, 0xA2, 0xA3];
const SHIFT: [u16; 3] = [0x10, 0xA0, 0xA1];
const ALT: [u16; 3] = [0x12, 0xA4, 0xA5];

/// One of the keys is down: swallowed by these hooks (Windows doesn't know), or as Windows knows it.
fn held(s: &State, vks: &[u16]) -> bool {
    vks.iter().any(|v| s.swallowed.contains(v) || windows_holds(*v))
}

/// Ctrl, Shift and Alt are down (the emergency key's, with PrintScreen).
fn emergency_mods() -> bool {
    STATE.with(|s| {
        let s = s.borrow();
        held(&s, &CTRL) && held(&s, &SHIFT) && held(&s, &ALT)
    })
}

/// A mode that took the keys ends (Drawdoo off, the pins off, a snip done): the hook thread lets go of a Ctrl,
/// Shift, Alt or Windows key that Windows still holds down but that it last saw go up (`release_stuck`).
pub fn release_stuck_soon() {
    let t = HOOK_THREAD.load(SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, CMD_RELEASE, 0, 0) };
    }
}

/// The keys of `MODS` that Windows holds down but that went up physically (as the hooks last saw them).
fn stuck_keys(s: &State) -> Vec<u16> {
    MODS.iter().copied().filter(|vk| s.phys.get(vk) == Some(&false) && !s.swallowed.contains(vk) && windows_holds(*vk)).collect()
}

/// What `release_stuck` sends for `stuck`: a masking key first if a Windows key is among them, then each going up.
fn release_keys(stuck: &[u16]) -> Vec<(u16, bool)> {
    let mut keys = Vec::new();
    if stuck.iter().any(|v| WIN.contains(v)) {
        keys.extend([(MASK, true), (MASK, false)]);
    }
    keys.extend(stuck.iter().map(|vk| (*vk, false)));
    keys
}

fn release_stuck() {
    let stuck = STATE.with(|s| stuck_keys(&s.borrow()));
    if stuck.is_empty() {
        return;
    }
    send_keys(&release_keys(&stuck));
    crate::log(&format!("let go of keys Windows still held down after they went up: {}", stuck.iter().map(|v| format!("{v:#04X}")).collect::<Vec<_>>().join(", ")));
}

/// Input went by the hooks while they should take it (Drawdoo on and hooked): the time (`sys::tick_ms`) of the
/// last input Windows saw, when no hook call came after it; None when they were called since. The guard watches how
/// long that lasts (a hook call comes a moment after each input, so one look alone proves nothing).
pub fn uncovered_input() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    if !ACTIVE.load(SeqCst) || !hooked() {
        return None;
    }
    let mut lii = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut lii) } == 0 {
        return None;
    }
    let since_input = unsafe { GetTickCount() }.wrapping_sub(lii.dwTime) as u64;
    let input_at = crate::sys::tick_ms().saturating_sub(since_input);
    // The two clocks tick in steps of about 16 ms.
    (input_at > LAST_CALL.load(SeqCst) + 40).then_some(input_at)
}

/// The hooks are missed and setting them again did not help: Drawdoo turns off (the main thread is told).
pub fn give_up() {
    ACTIVE.store(false, SeqCst);
    RELATIVE.store(false, SeqCst);
    push(Raw::HooksGone);
}

/// While active, the hooks take the input (they are set again each time).
pub fn set_active(on: bool) {
    if on {
        REFUSE.store(false, SeqCst);
        ON_PANEL.store(false, SeqCst);
    }
    THEIRS.store(0, SeqCst);
    ACTIVE.store(on, SeqCst);
    let t = HOOK_THREAD.load(SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, if on { CMD_HOOK } else { CMD_UNHOOK }, 0, 0) };
    }
}

/// Pins: Drawdoo takes the input only inside `region` (unless `grab`: everywhere, for a moment); off:
/// everywhere, as usual.
pub fn set_constrained(on: bool, grab: bool, region: Vec<[i32; 4]>) {
    if let Ok(mut r) = REGION.lock() {
        *r = region;
    }
    GRAB.store(grab, SeqCst);
    if !on {
        PIN_FOCUS.store(false, SeqCst);
    }
    CONSTRAINED.store(on, SeqCst);
}

fn in_region(x: i32, y: i32) -> bool {
    REGION.lock().map(|r| r.iter().any(|b| x >= b[0] && x < b[2] && y >= b[1] && y < b[3])).unwrap_or(false)
}

/// Drawdoo takes a click or the wheel at (x, y).
fn takes_at(x: i32, y: i32) -> bool {
    (!CONSTRAINED.load(SeqCst) || GRAB.load(SeqCst) || in_region(x, y)) && !panel_at(x, y)
}

/// What the windows are called that take the mouse for Umodo's panels.
pub fn panels_in(class: &str) {
    let _ = PANEL_CLASS.set(crate::sys::wide(class));
}

/// Whether the panels are there, and whether the mouse belongs to what is being drawn.
pub fn set_panels(there: bool, busy: bool) {
    PANELS.store(there, SeqCst);
    BUSY.store(busy, SeqCst);
}

/// One of Umodo's panels lies there, and the mouse is for it.
fn panel_at(x: i32, y: i32) -> bool {
    if THEIRS.load(SeqCst) != 0 {
        return true;
    }
    let Some(class) = PANEL_CLASS.get().filter(|_| PANELS.load(SeqCst) && !BUSY.load(SeqCst)) else { return false };
    let mut name = [0u16; 64];
    let n = unsafe { W::GetClassNameW(W::WindowFromPoint(F::POINT { x, y }), name.as_mut_ptr(), name.len() as i32) };
    n as usize + 1 == class.len() && name[..n as usize] == class[..n as usize]
}

/// Drawdoo is off but for its sticky objects (no snip being drawn, no menu open, nothing dragged).
fn pins_only() -> bool {
    CONSTRAINED.load(SeqCst) && !GRAB.load(SeqCst)
}

/// Drawdoo takes the keys now.
fn takes_keys() -> bool {
    if !CONSTRAINED.load(SeqCst) || GRAB.load(SeqCst) {
        return true;
    }
    if !PIN_FOCUS.load(SeqCst) {
        return false;
    }
    let mut c = F::POINT { x: 0, y: 0 };
    unsafe { W::GetCursorPos(&mut c) };
    in_region(c.x, c.y)
}

/// A text field is open (or closed): while open, every key is taken, not only those Drawdoo uses.
pub fn set_text(on: bool) {
    TEXT.store(on, SeqCst);
}

/// The keys Drawdoo has a use for (`editor::vk`): Backspace, Tab, Enter, Shift, Ctrl, Alt, Esc, Space,
/// End, Home, the arrows, Insert, Delete, 1 to 4, A C D E F K N O P Q R S T U V W X Y Z (the menus take
/// some letters of their own), F1 to F6, the left and right Shift / Ctrl / Alt, and vkC0. (H only with Tab or
/// vkC0 held, M only with Space: `with_leading`.)
pub fn used(vk: u16) -> bool {
    matches!(vk, 0x08 | 0x09 | 0x0D | 0x10 | 0x11 | 0x12 | 0x1B | 0x20 | 0x23..=0x28 | 0x2D | 0x2E | 0x31..=0x34 | 0x41 | 0x43..=0x46 | 0x49 | 0x4B | 0x47 | 0x4E..=0x5A | 0x70..=0x75 | 0xA0..=0xA5 | 0xC0)
}

/// H is Drawdoo's only while it holds Tab (Tab+H) or vkC0 (vkC0+H), M while it holds Space (Space+M, the mirror
/// menu); alone they go on to the program in front.
fn with_leading(s: &State, vk: u16) -> bool {
    (vk == 0x48 && (s.swallowed.contains(&0x09) || s.swallowed.contains(&0xC0))) || (vk == 0x4D && s.swallowed.contains(&0x20))
}

/// While on (and active), pointer moves are swallowed and handed over as distances.
pub fn set_relative(on: bool) {
    RELATIVE.store(on, SeqCst);
}

/// Sets the hooks again, so they come before hooks set since (AutoHotkey reloaded).
pub fn rehook() {
    if ACTIVE.load(SeqCst) {
        let t = HOOK_THREAD.load(SeqCst);
        unsafe { W::PostThreadMessageW(t, CMD_HOOK, 0, 0) };
    }
}

/// Tests (command 92, --test only): the hooks cannot be set again either (as if their thread were stuck).
static REFUSE: AtomicBool = AtomicBool::new(false);

/// Tests (commands 91 and 92, --test only): the hooks go as if Windows had removed them (Drawdoo stays on); `refuse`:
/// and they cannot be set again until Drawdoo is turned on again.
pub fn lose_hooks(refuse: bool) {
    REFUSE.store(refuse, SeqCst);
    let t = HOOK_THREAD.load(SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, CMD_LOSE, 0, 0) };
    }
}

/// The hook thread answers (it takes its messages): false when it seems stuck.
pub fn thread_answers() -> bool {
    let t = HOOK_THREAD.load(SeqCst);
    t != 0 && unsafe { W::PostThreadMessageW(t, W::WM_NULL, 0, 0) } != 0
}

/// Lets everything through at once (a panic, the end).
pub fn release_all() {
    ACTIVE.store(false, SeqCst);
    RELATIVE.store(false, SeqCst);
}

fn hooked() -> bool {
    KB.load(SeqCst) != 0
}

fn set_hooks() {
    unsafe {
        let module = GetModuleHandleW(null());
        // Old ones first, new ones straight after: the gap is a few microseconds on this thread.
        for slot in [&KB, &MS] {
            let old = slot.swap(0, SeqCst);
            if old != 0 {
                W::UnhookWindowsHookEx(old as W::HHOOK);
            }
        }
        let kb = W::SetWindowsHookExW(W::WH_KEYBOARD_LL, Some(kbd_proc), module, 0);
        let ms = W::SetWindowsHookExW(W::WH_MOUSE_LL, Some(mouse_proc), module, 0);
        if kb.is_null() || ms.is_null() {
            crate::log(&format!("the hooks could not be set (keyboard {}, mouse {}): error {}", !kb.is_null(), !ms.is_null(), F::GetLastError()));
        }
        KB.store(kb as isize, SeqCst);
        MS.store(ms as isize, SeqCst);
    }
}

fn unhook() {
    for slot in [&KB, &MS] {
        let old = slot.swap(0, SeqCst);
        if old != 0 {
            unsafe { W::UnhookWindowsHookEx(old as W::HHOOK) };
        }
    }
}

/// Once inactive, the hooks go when no key or button they swallowed is still down.
fn maybe_unhook(s: &mut State) {
    if s.want_unhook && s.swallowed.is_empty() && s.buttons.is_empty() && !s.lwin && !ACTIVE.load(SeqCst) {
        s.want_unhook = false;
        unhook();
    }
}

fn key(vk: u16, down: bool) -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if vk == 0x14 {
            s.caps = down;
            return false;
        }
        if vk == 0x2C {
            // PrintScreen always passes (the emergency key's, `guard`; screenshots).
            return false;
        }
        if vk == 0x1B && down && held(&s, &CTRL) && held(&s, &SHIFT) {
            // Ctrl+Shift+Esc opens Task Manager, also while Drawdoo is on: if Drawdoo swallowed the Ctrl or Shift,
            // Windows never saw them, so the three go to it again, in order (marked as sent: these hooks pass them).
            let mine = [CTRL, SHIFT].iter().flatten().any(|v| s.swallowed.contains(v));
            if !mine {
                return false;
            }
            send_keys(&[(0xA2, true), (0xA0, true), (0x1B, true), (0x1B, false), (0xA0, false), (0xA2, false)]);
            return true;
        }
        if down && !s.swallowed.contains(&vk) && !(vk == 0x5B && s.lwin) && windows_holds(vk) {
            // Windows holds it down already (its going down passed, or came before the hooks were set: the LWin
            // of LWin+RButton, auto-repeating through the snip): its repeats pass, and so will its going up.
            // Taking them would leave the key down for Windows until it is pressed again.
            if WIN.contains(&vk) {
                s.win = true;
            }
            return false;
        }
        if vk == 0x5B && (s.lwin || (down && ACTIVE.load(SeqCst) && !s.caps && !s.win && !TEXT.load(SeqCst) && !stale() && takes_keys())) {
            // LWin alone (or with the mouse) is Drawdoo's: its handles.
            if down {
                if !s.lwin {
                    s.lwin = true;
                    s.lwin_sent = false;
                    push(Raw::Key { vk, down: true });
                }
                return true;
            }
            s.lwin = false;
            if std::mem::take(&mut s.lwin_sent) {
                // Windows had it go down: it has it go up.
                s.win = false;
                return false;
            }
            push(Raw::Key { vk, down: false });
            maybe_unhook(&mut s);
            return true;
        }
        if down && s.lwin && !s.lwin_sent {
            // A keyboard key with LWin: both go to Windows (Win+Shift+S, Win+D), in order; Drawdoo lets go
            // of LWin, and what follows passes as with any Windows key.
            s.lwin_sent = true;
            s.win = true;
            push(Raw::Key { vk: 0xE8, down: true });
            push(Raw::Key { vk: 0x5B, down: false });
            send_keys(&[(0x5B, true), (vk, true)]);
            return true;
        }
        if vk == 0x5B || vk == 0x5C {
            // The Windows keys are not Drawdoo's: they, and whatever goes with them, pass.
            s.win = down;
            if !s.swallowed.contains(&vk) {
                if !down && std::mem::take(&mut s.win_mask) {
                    // Drawdoo took a click or a key while Windows held it: a masking key first, so the Start menu
                    // doesn't open (Windows sees the key go down, vkE8, the key go up).
                    send_keys(&[(MASK, true), (MASK, false), (vk, false)]);
                    return true;
                }
                return false;
            }
        }
        let swallow = if down {
            // A key taken as it went down stays taken while it repeats, whatever was let go meanwhile (Tab of Tab+H, a
            // menu closed by its letter): its going up will be taken, so a repeat that passed would leave it down for
            // Windows.
            let mine = s.swallowed.contains(&vk) || used(vk) || with_leading(&s, vk) || TEXT.load(SeqCst);
            if !ACTIVE.load(SeqCst) || s.caps || s.win || !mine || !takes_keys() {
                false
            } else if stale() {
                ACTIVE.store(false, SeqCst);
                push(Raw::FailSafe);
                false
            } else if pins_only() && (CTRL.contains(&vk) || SHIFT.contains(&vk)) {
                // Windows gets them too, or a Ctrl+V that passes (below) would type a "v".
                s.shared.insert(vk);
                push(Raw::Key { vk, down: true });
                false
            } else if pins_only() && vk == 0x56 && held(&s, &CTRL) {
                // Ctrl+V while Drawdoo is off but for its sticky objects: the program's, as with Drawdoo off (a snip
                // just taken has the pointer on it and the click that ended it).
                false
            } else {
                s.swallowed.insert(vk);
                s.shared.remove(&vk);
                note_taken(&mut s);
                push(Raw::Key { vk, down: true });
                true
            }
        } else if s.swallowed.remove(&vk) {
            push(Raw::Key { vk, down: false });
            true
        } else if s.shared.remove(&vk) {
            push(Raw::Key { vk, down: false });
            false
        } else {
            false
        };
        maybe_unhook(&mut s);
        swallow
    })
}

/// Sends keys to Windows as if typed (marked as injected, so these hooks let them pass).
fn send_keys(keys: &[(u16, bool)]) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
    let inputs: Vec<K::INPUT> = keys
        .iter()
        .map(|&(vk, down)| {
            let ext = matches!(vk, 0x5B | 0x5C | 0x21..=0x28 | 0x2D | 0x2E);
            let mut flags = if down { 0 } else { K::KEYEVENTF_KEYUP };
            if ext {
                flags |= K::KEYEVENTF_EXTENDEDKEY;
            }
            K::INPUT { r#type: K::INPUT_KEYBOARD, Anonymous: K::INPUT_0 { ki: K::KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
        })
        .collect();
    unsafe { K::SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<K::INPUT>() as i32) };
}

unsafe extern "system" fn kbd_proc(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    LAST_CALL.store(crate::sys::tick_ms(), SeqCst);
    if code == W::HC_ACTION as i32 {
        let k = unsafe { &*(lparam as *const W::KBDLLHOOKSTRUCT) };
        let marked = k.dwExtraInfo == TEST_MARK;
        let injected = k.flags & W::LLKHF_INJECTED != 0;
        let counts = if TEST_ONLY.load(SeqCst) { marked } else { marked || !injected };
        let down = matches!(wparam as u32, W::WM_KEYDOWN | W::WM_SYSKEYDOWN);
        if marked || !injected {
            STATE.with(|s| s.borrow_mut().phys.insert(k.vkCode as u16, down));
        }
        if k.vkCode == 0x2C && (marked || !injected) {
            // Ctrl+Shift+Alt+PrintScreen, the user's own (in --test too): AutoHotkey and Drawdoo end at once (the
            // guard does it, a moment later). The PrintScreen is swallowed, and its going up.
            if down && emergency_mods() {
                EMERGENCY.store(true, SeqCst);
                crate::guard::emergency_soon("Ctrl+Shift+Alt+PrintScreen (the hooks)");
                return 1;
            }
            if !down && EMERGENCY.load(SeqCst) {
                return 1;
            }
        }
        if counts {
            if key(k.vkCode as u16, down) {
                return 1;
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

fn button(b: Btn, code: u8, down: bool, x: i32, y: i32) -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let constrained = CONSTRAINED.load(SeqCst);
        // On a panel, and nothing of the drawing is held: all of it is the panel's, until the last button is up.
        let bit = 1 << code;
        if down && ACTIVE.load(SeqCst) && s.buttons.is_empty() && panel_at(x, y) {
            THEIRS.fetch_or(bit, SeqCst);
            return false;
        }
        if !down && THEIRS.load(SeqCst) & bit != 0 {
            THEIRS.fetch_and(!bit, SeqCst);
            return false;
        }
        let swallow = if down {
            if !ACTIVE.load(SeqCst) || s.caps || !takes_at(x, y) {
                if constrained {
                    // A click elsewhere: the keys are the other programs' again.
                    PIN_FOCUS.store(false, SeqCst);
                }
                false
            } else if stale() {
                ACTIVE.store(false, SeqCst);
                push(Raw::FailSafe);
                false
            } else {
                if constrained {
                    PIN_FOCUS.store(true, SeqCst);
                }
                note_taken(&mut s);
                s.buttons.insert(code);
                push(Raw::Button { b, down: true, x, y });
                true
            }
        } else if s.buttons.remove(&code) {
            push(Raw::Button { b, down: false, x, y });
            true
        } else {
            if constrained && GRAB.load(SeqCst) && ACTIVE.load(SeqCst) {
                // Its going down passed (LWin+RButton started the snip): Drawdoo sees it go up too.
                push(Raw::Button { b, down: false, x, y });
            }
            false
        };
        maybe_unhook(&mut s);
        swallow
    })
}

/// The pointer is here now, and isn't steered.
/// For tests: the mouse is there now, with its left button pressed or let go.
pub fn act(pressed: Option<bool>, x: i32, y: i32) {
    moved(x, y);
    if let Some(down) = pressed {
        push(Raw::Button { b: Btn::L, down, x, y });
    }
}

fn moved(x: i32, y: i32) {
    if STATE.with(|s| s.borrow().buttons.is_empty()) && panel_at(x, y) {
        if !ON_PANEL.swap(true, SeqCst) {
            push(Raw::OnPanel);
        }
        return;
    }
    ON_PANEL.store(false, SeqCst);
    if !CONSTRAINED.load(SeqCst) || GRAB.load(SeqCst) || in_region(x, y) {
        INSIDE.store(true, SeqCst);
        push(Raw::Move { x, y });
    } else if INSIDE.swap(false, SeqCst) {
        // The first move out of the pins: what was under the pointer is left.
        push(Raw::Move { x, y });
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    LAST_CALL.store(crate::sys::tick_ms(), SeqCst);
    if code == W::HC_ACTION as i32 {
        let m = unsafe { &*(lparam as *const W::MSLLHOOKSTRUCT) };
        let marked = m.dwExtraInfo == TEST_MARK;
        let injected = m.flags & W::LLMHF_INJECTED != 0;
        let counts = if TEST_ONLY.load(SeqCst) { marked } else { marked || !injected };
        let (x, y) = (m.pt.x, m.pt.y);
        let msg = wparam as u32;
        if msg == W::WM_MOUSEMOVE {
            if ACTIVE.load(SeqCst) {
                if RELATIVE.load(SeqCst) && counts {
                    if stale() {
                        // Never leave the mouse frozen: the main thread stopped answering.
                        RELATIVE.store(false, SeqCst);
                        ACTIVE.store(false, SeqCst);
                        push(Raw::FailSafe);
                    } else {
                        let mut c = F::POINT { x: 0, y: 0 };
                        unsafe { W::GetCursorPos(&mut c) };
                        push(Raw::Delta { dx: x - c.x, dy: y - c.y });
                        return 1;
                    }
                } else if counts || !TEST_ONLY.load(SeqCst) {
                    moved(x, y);
                }
            }
        } else if counts {
            let xb = ((m.mouseData >> 16) & 0xFFFF) as u16;
            let ev = match msg {
                W::WM_LBUTTONDOWN => Some((Btn::L, 1, true)),
                W::WM_LBUTTONUP => Some((Btn::L, 1, false)),
                W::WM_RBUTTONDOWN => Some((Btn::R, 2, true)),
                W::WM_RBUTTONUP => Some((Btn::R, 2, false)),
                W::WM_MBUTTONDOWN => Some((Btn::M, 3, true)),
                W::WM_MBUTTONUP => Some((Btn::M, 3, false)),
                W::WM_XBUTTONDOWN => Some((if xb == 1 { Btn::X1 } else { Btn::X2 }, 3 + xb as u8, true)),
                W::WM_XBUTTONUP => Some((if xb == 1 { Btn::X1 } else { Btn::X2 }, 3 + xb as u8, false)),
                _ => None,
            };
            if let Some((b, c, down)) = ev {
                if button(b, c, down, x, y) {
                    return 1;
                }
            } else if (msg == W::WM_MOUSEWHEEL || msg == W::WM_MOUSEHWHEEL) && ACTIVE.load(SeqCst) && !STATE.with(|s| s.borrow().caps) && takes_at(x, y) {
                if msg == W::WM_MOUSEWHEEL {
                    let d = ((m.mouseData >> 16) & 0xFFFF) as u16 as i16;
                    push(Raw::Wheel { notches: d as f64 / 120.0 });
                }
                STATE.with(|s| note_taken(&mut s.borrow_mut()));
                return 1;
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Starts the hook thread. `test_only`: only the tests' marked input counts;
/// the user's own keys and clicks always pass.
pub fn start(main_thread: u32, test_only: bool) {
    MAIN_THREAD.store(main_thread, SeqCst);
    TEST_ONLY.store(test_only, SeqCst);
    alive();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("drawdoo hooks".into())
        .spawn(move || unsafe {
            let mut msg: W::MSG = std::mem::zeroed();
            W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_NOREMOVE);
            HOOK_THREAD.store(crate::sys::thread_id(), SeqCst);
            let _ = tx.send(());
            while W::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                match msg.message {
                    CMD_HOOK if REFUSE.load(SeqCst) && ACTIVE.load(SeqCst) => {}
                    CMD_HOOK => {
                        if ACTIVE.load(SeqCst) {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                s.want_unhook = false;
                                if !hooked() {
                                    // Keys went up and down unseen meanwhile.
                                    s.phys.clear();
                                }
                            });
                            set_hooks();
                            LAST_CALL.store(crate::sys::tick_ms(), SeqCst);
                        }
                    }
                    CMD_RELEASE => release_stuck(),
                    CMD_LOSE => {
                        // Only the hook handles go, as Windows would remove them: `hooked` stays true.
                        for slot in [&KB, &MS] {
                            let old = slot.load(SeqCst);
                            if old != 0 {
                                W::UnhookWindowsHookEx(old as W::HHOOK);
                            }
                        }
                    }
                    CMD_UNHOOK => STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        if hooked() {
                            s.want_unhook = true;
                            maybe_unhook(&mut s);
                        }
                    }),
                    CMD_QUIT => break,
                    _ => {
                        W::TranslateMessage(&msg);
                        W::DispatchMessageW(&msg);
                    }
                }
            }
            unhook();
        })
        .expect("the hook thread starts");
    let _ = rx.recv();
}

pub fn stop() {
    ACTIVE.store(false, SeqCst);
    let t = HOOK_THREAD.load(SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, CMD_QUIT, 0, 0) };
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_stuck_windows_key_is_let_go_behind_a_masking_key() {
        assert_eq!(release_keys(&[0xA2]), vec![(0xA2, false)]);
        assert_eq!(release_keys(&[0x5B, 0xA0]), vec![(MASK, true), (MASK, false), (0x5B, false), (0xA0, false)]);
        assert!(release_keys(&[]).is_empty());
    }

    #[test]
    fn only_keys_seen_going_up_count_as_stuck() {
        // A key never seen (it went down before the hooks were set) is the user's: never let go of.
        let s = State { caps: false, win: false, lwin: false, lwin_sent: false, swallowed: HashSet::new(), shared: HashSet::new(), buttons: HashSet::new(), want_unhook: false, phys: HashMap::new(), win_mask: false };
        assert!(stuck_keys(&s).iter().all(|vk| s.phys.get(vk) == Some(&false)));
    }

    /// Tests that turn Drawdoo on go one after the other: all of them share `ACTIVE`.
    pub(crate) fn alone() -> std::sync::MutexGuard<'static, ()> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn m_is_taken_only_while_space_is_held() {
        const SPACE: u16 = 0x20;
        const M: u16 = 0x4D;
        let _alone = alone();
        ACTIVE.store(true, SeqCst);
        alive();
        assert!(!key(M, true) && !key(M, false), "alone it goes to the program in front");
        assert!(key(SPACE, true) && key(M, true) && key(M, false) && key(SPACE, false));
        assert!(!key(M, true) && !key(M, false));
        ACTIVE.store(false, SeqCst);
        take();
    }

    /// Space+M did nothing for weeks: the editor had it, the hooks let M pass (replays go past the hooks).
    #[test]
    fn every_key_in_the_tips_is_taken() {
        let _alone = alone();
        ACTIVE.store(true, SeqCst);
        alive();
        let mut seen = 0;
        for (_, t) in drawdoo_edit::tips::all() {
            let names: Vec<&str> = t.keys.iter().filter_map(|k| if let drawdoo_edit::tips::TipKey::Key(n) = k { Some(*n) } else { None }).collect();
            // CapsLock's go to AutoHotkey; LWin has a way of its own (`key`).
            if names.is_empty() || names.contains(&"Caps") || names.contains(&"LWin") {
                continue;
            }
            let (last, leading) = names.split_last().unwrap();
            let leading: Vec<u16> = leading.iter().map(|n| crate::key_code(n).unwrap_or_else(|| panic!("{n}"))).collect();
            for n in last.split('/').flat_map(|n| if n == "Arrows" { vec!["up", "down", "left", "right"] } else { vec![n] }) {
                let vk = crate::key_code(n).unwrap_or_else(|| panic!("{n}"));
                for l in &leading {
                    assert!(key(*l, true), "{names:?}: {l:#04X}");
                }
                assert!(key(vk, true) && key(vk, false), "{names:?} ({}): {n} goes to the program in front", t.text);
                for l in &leading {
                    key(*l, false);
                }
                seen += 1;
            }
        }
        assert!(seen > 80, "{seen}");
        ACTIVE.store(false, SeqCst);
        take();
    }

    /// Beside all screens, where nobody sees it.
    fn window(class: &str, at: [i32; 4]) -> F::HWND {
        unsafe extern "system" fn nothing(h: F::HWND, m: u32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
            unsafe { W::DefWindowProcW(h, m, w, l) }
        }
        let name = crate::sys::wide(class);
        unsafe {
            let c = W::WNDCLASSEXW { cbSize: size_of::<W::WNDCLASSEXW>() as u32, lpfnWndProc: Some(nothing), hInstance: crate::sys::module(), lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
            W::RegisterClassExW(&c);
            let style = W::WS_EX_TOPMOST | W::WS_EX_NOACTIVATE | W::WS_EX_TOOLWINDOW;
            let h = W::CreateWindowExW(style, name.as_ptr(), name.as_ptr(), W::WS_POPUP, at[0], at[1], at[2] - at[0], at[3] - at[1], null_mut(), null_mut(), crate::sys::module(), null());
            W::ShowWindow(h, W::SW_SHOWNOACTIVATE);
            h
        }
    }

    #[test]
    fn on_a_panel_the_mouse_is_the_panels() {
        let _alone = alone();
        let (drawing, panel) = (window("TestDrawing", [-9000, 0, -8000, 800]), window("TestPanel", [-9000, 0, -8800, 800]));
        panels_in("TestPanel");
        ACTIVE.store(true, SeqCst);
        alive();
        take();
        let (on, beside) = ((-8900, 400), (-8400, 400));
        let click = |at: (i32, i32), down| button(Btn::L, 1, down, at.0, at.1);
        // As long as there are none, everything is the drawing's.
        assert!(click(on, true) && click(on, false));
        set_panels(true, false);
        take();
        moved(beside.0, beside.1);
        moved(on.0, on.1);
        moved(on.0 + 1, on.1);
        assert_eq!(take(), [Raw::Move { x: beside.0, y: beside.1 }, Raw::OnPanel], "it is told once");
        // A click there passes, and what is dragged from there is the panel's also beside it.
        assert!(!click(on, true) && !takes_at(beside.0, beside.1));
        moved(beside.0, beside.1);
        assert!(!click(beside, false) && take().is_empty() && takes_at(beside.0, beside.1));
        // What is dragged on the drawing goes on over a panel.
        moved(beside.0, beside.1);
        assert!(click(beside, true));
        moved(on.0, on.1);
        assert!(click(on, false));
        assert_eq!(take().len(), 4);
        // So does a line that goes on with a key held.
        set_panels(true, true);
        moved(on.0, on.1);
        assert!(takes_at(on.0, on.1) && click(on, true) && click(on, false));
        assert_eq!(take().len(), 3);
        set_panels(false, false);
        ACTIVE.store(false, SeqCst);
        unsafe {
            W::DestroyWindow(panel);
            W::DestroyWindow(drawing);
        }
    }

    #[test]
    fn h_is_taken_only_while_tab_or_vkc0_is_held() {
        const TAB: u16 = 0x09;
        const H: u16 = 0x48;
        let _alone = alone();
        ACTIVE.store(true, SeqCst);
        alive();
        assert!(!key(H, true) && !key(H, false), "alone it goes to the program in front");
        assert!(key(TAB, true) && key(H, true));
        // Tab let go first: H's repeats and its going up are still taken (its going down was).
        assert!(key(TAB, false) && key(H, true) && key(H, false));
        assert!(!key(H, true) && !key(H, false));
        // vkC0+H too.
        assert!(key(0xC0, true) && key(H, true) && key(H, false) && key(0xC0, false));
        // CapsLock held (CapsLock & h): both go on.
        key(0x14, true);
        assert!(!key(TAB, true) && !key(H, true));
        ACTIVE.store(false, SeqCst);
        take();
    }
}
