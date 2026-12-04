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
//! - a key going up whose going down was swallowed is swallowed too, even
//!   after Drawdoo went inactive;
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
//! keys once a click went to a pin (until a click goes elsewhere); everywhere
//! else everything passes, as if Drawdoo were off, and moves are handed over
//! only inside (and the first one out). While Drawdoo grabs everything for a
//! moment (a snip being drawn, a pin dragged, a menu open) it is fully on, and
//! button ups it did not swallow (the RButton of LWin+RButton) are handed over
//! too, passing on as well.
//!
//! The main thread proves it is alive (`alive`); if it stops for 3 seconds the
//! hooks let everything through, so a stuck Drawdoo can never trap the
//! keyboard. Hooks installed last are called first, so the hooks are set
//! again on each activation, when AutoHotkey says hello after a reload, and
//! every few seconds while active.

use drawdoo_edit::editor::Btn;
use std::collections::HashSet;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst};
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
    /// The main thread stopped answering and the hooks let go.
    FailSafe,
}

pub const WM_INPUT_READY: u32 = W::WM_APP + 40;
const CMD_HOOK: u32 = W::WM_APP + 41;
const CMD_UNHOOK: u32 = W::WM_APP + 42;
const CMD_QUIT: u32 = W::WM_APP + 43;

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

struct State {
    caps: bool,
    /// A Windows key is held (passed on): everything goes on with it.
    win: bool,
    /// LWin is down and Drawdoo's (swallowed); `lwin_sent`: a keyboard key came with it, so it went to
    /// Windows after all (and its going up passes too).
    lwin: bool,
    lwin_sent: bool,
    swallowed: HashSet<u16>,
    buttons: HashSet<u8>,
    want_unhook: bool,
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State { caps: false, win: false, lwin: false, lwin_sent: false, swallowed: HashSet::new(), buttons: HashSet::new(), want_unhook: false });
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
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    vks.iter().any(|v| s.swallowed.contains(v) || unsafe { GetAsyncKeyState(*v as i32) } < 0)
}

/// Ctrl, Shift and Alt are down (the emergency key's, with PrintScreen).
fn emergency_mods() -> bool {
    STATE.with(|s| {
        let s = s.borrow();
        held(&s, &CTRL) && held(&s, &SHIFT) && held(&s, &ALT)
    })
}

/// While active, the hooks take the input (they are set again each time).
pub fn set_active(on: bool) {
    ACTIVE.store(on, SeqCst);
    let t = HOOK_THREAD.load(SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, if on { CMD_HOOK } else { CMD_UNHOOK }, 0, 0) };
    }
}

pub fn is_active() -> bool {
    ACTIVE.load(SeqCst)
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
    !CONSTRAINED.load(SeqCst) || GRAB.load(SeqCst) || in_region(x, y)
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
/// some letters of their own), F1 to F6, the left and right Shift / Ctrl / Alt, and vkC0.
pub fn used(vk: u16) -> bool {
    matches!(vk, 0x08 | 0x09 | 0x0D | 0x10 | 0x11 | 0x12 | 0x1B | 0x20 | 0x23..=0x28 | 0x2D | 0x2E | 0x31..=0x34 | 0x41 | 0x43..=0x46 | 0x49 | 0x4B | 0x47 | 0x4E..=0x5A | 0x70..=0x75 | 0xA0..=0xA5 | 0xC0)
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
    if s.want_unhook && s.swallowed.is_empty() && s.buttons.is_empty() && !ACTIVE.load(SeqCst) {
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
                return false;
            }
        }
        let swallow = if down {
            if !ACTIVE.load(SeqCst) || s.caps || s.win || !(used(vk) || TEXT.load(SeqCst)) || !takes_keys() {
                false
            } else if stale() {
                ACTIVE.store(false, SeqCst);
                push(Raw::FailSafe);
                false
            } else {
                s.swallowed.insert(vk);
                push(Raw::Key { vk, down: true });
                true
            }
        } else if s.swallowed.remove(&vk) {
            push(Raw::Key { vk, down: false });
            true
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
    if code == W::HC_ACTION as i32 {
        let k = unsafe { &*(lparam as *const W::KBDLLHOOKSTRUCT) };
        let marked = k.dwExtraInfo == TEST_MARK;
        let injected = k.flags & W::LLKHF_INJECTED != 0;
        let counts = if TEST_ONLY.load(SeqCst) { marked } else { marked || !injected };
        let down = matches!(wparam as u32, W::WM_KEYDOWN | W::WM_SYSKEYDOWN);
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

unsafe extern "system" fn mouse_proc(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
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
                } else if !CONSTRAINED.load(SeqCst) || GRAB.load(SeqCst) || in_region(x, y) {
                    INSIDE.store(true, SeqCst);
                    push(Raw::Move { x, y });
                } else if INSIDE.swap(false, SeqCst) {
                    // The first move out of the pins: what was under the pointer is left.
                    push(Raw::Move { x, y });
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
        .name("hooks".into())
        .spawn(move || unsafe {
            let mut msg: W::MSG = std::mem::zeroed();
            W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_NOREMOVE);
            HOOK_THREAD.store(crate::sys::thread_id(), SeqCst);
            let _ = tx.send(());
            while W::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                match msg.message {
                    CMD_HOOK => {
                        if ACTIVE.load(SeqCst) {
                            STATE.with(|s| s.borrow_mut().want_unhook = false);
                            set_hooks();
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

pub fn installed() -> bool {
    hooked()
}
