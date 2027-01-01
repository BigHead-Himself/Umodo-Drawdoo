//! The guard: a thread of its own that does nothing else, so it still works while the main thread is stuck. It
//! keeps Drawdoo from ever locking the user out (2026-12-04: a CapsLock+D picture covered the whole screen, Task
//! Manager over it and every virtual desktop, and only a restart got rid of it):
//! - Ctrl+Shift+Alt+PrintScreen, the emergency key (`emergency`), ends AutoHotkey (which would start Drawdoo again)
//!   and every drawdoo.exe at once. It is registered with Windows (RegisterHotKey), with and without a Windows key
//!   down (a stuck LWin is when it is needed most); the hooks catch it too, whatever else is down, since while they
//!   swallow Ctrl, Shift or Alt Windows doesn't see them down and the registered key can't fire.
//! - Input going by the hooks while Drawdoo is on (`hooks::uncovered_input`): they are set again, and if that does not help,
//!   Drawdoo turns off (2026-12-04: a CapsLock+G left the screen covered while keys and clicks went by Drawdoo).
//! - Drawdoo's windows (`register`) are cloaked (DWM: not drawn, and the mouse goes through them to the windows
//!   below; it works while their thread is stuck) while
//!   - Task Manager (or another program of `hide-for` in the settings) is the window in front;
//!   - another virtual desktop is shown than Drawdoo's own: its windows are tool windows, which Windows shows on
//!     every desktop, so Drawdoo keeps a desktop itself (the one shown when it started, or when a command last showed
//!     it or turned it on: `claim_desktop`). The current desktop is in the registry (Explorer keeps it there), which
//!     the guard is told of the moment it changes;
//!   - the main thread has not answered for 3 seconds (a frozen picture over the screen would take the mouse).
//!
//!   The first two are `away`: the main thread is told (`WM_AWAY`) and turns Drawdoo off.

use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Dwm as Dwm;
use windows_sys::Win32::System::Registry as R;
use windows_sys::Win32::System::Threading as T;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// Posted to the main thread when `away` changes.
pub const WM_AWAY: u32 = W::WM_APP + 60;
/// Posted to the guard: look again now.
const WM_WAKE: u32 = W::WM_APP + 61;
/// Posted to the guard by the hooks: the emergency key.
const WM_EMERGENCY: u32 = W::WM_APP + 62;
const HOTKEY_ID: i32 = 0x0DD0;
/// Input going by the hooks this long while Drawdoo is on: they are set again (and twice as long after: it turns off).
const MISSED_MS: u64 = 1500;
/// The main thread has not answered for this long: its windows are cloaked.
const HUNG_MS: u64 = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Away {
    No = 0,
    /// Task Manager (a program of `hide_for`) is in front.
    TaskManager = 1,
    /// Another virtual desktop is shown.
    Desktop = 2,
}

impl Away {
    fn from(v: u8) -> Away {
        match v {
            1 => Away::TaskManager,
            2 => Away::Desktop,
            _ => Away::No,
        }
    }

    pub fn why(self) -> &'static str {
        match self {
            Away::No => "back",
            Away::TaskManager => "Task Manager (or another hide_for program) is in front",
            Away::Desktop => "another virtual desktop is shown",
        }
    }
}

static AWAY: AtomicU8 = AtomicU8::new(0);
static CLOAKED: AtomicBool = AtomicBool::new(false);
static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
static GUARD_THREAD: AtomicU32 = AtomicU32::new(0);
/// Drawdoo's windows (the layers): cloaked together.
static WINDOWS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// Drawdoo's virtual desktop (a GUID's 16 bytes); None: unknown (one desktop, or the registry has none).
static HOME: Mutex<Option<[u8; 16]>> = Mutex::new(None);

pub fn away() -> Away {
    Away::from(AWAY.load(SeqCst))
}

fn cloak(hwnd: isize, on: bool) {
    let v: windows_sys::core::BOOL = on as i32;
    unsafe { Dwm::DwmSetWindowAttribute(hwnd as F::HWND, Dwm::DWMWA_CLOAK as u32, &v as *const _ as *const core::ffi::c_void, 4) };
}

/// A window of Drawdoo's: cloaked with the others (at once, if they are now).
pub fn register(hwnd: isize) {
    if let Ok(mut w) = WINDOWS.lock() {
        w.push(hwnd);
        if CLOAKED.load(SeqCst) {
            cloak(hwnd, true);
        }
    }
}

/// The window is gone.
pub fn unregister(hwnd: isize) {
    if let Ok(mut w) = WINDOWS.lock() {
        w.retain(|h| *h != hwnd);
    }
}

fn set_cloaked(on: bool) {
    if let Ok(w) = WINDOWS.lock() {
        CLOAKED.store(on, SeqCst);
        for h in w.iter() {
            cloak(*h, on);
        }
    }
}

// ------------------------------------------------------------------ the virtual desktops (in the registry)

const VD_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

/// Where Explorer keeps the current desktop: Windows 11's key, else Windows 10's (per session).
fn vd_keys() -> Vec<String> {
    let mut session = 0u32;
    unsafe { windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(T::GetCurrentProcessId(), &mut session) };
    vec![VD_KEY.to_string(), format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{session}\VirtualDesktops")]
}

fn reg_binary(key: &str, value: &str) -> Option<Vec<u8>> {
    let k = crate::sys::wide(key);
    let v = crate::sys::wide(value);
    let mut buf = vec![0u8; 16 * 64];
    let mut size = buf.len() as u32;
    let r = unsafe { R::RegGetValueW(R::HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), R::RRF_RT_REG_BINARY, null_mut(), buf.as_mut_ptr() as *mut core::ffi::c_void, &mut size) };
    if r != F::ERROR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

/// The virtual desktop shown now.
pub fn current_desktop() -> Option<[u8; 16]> {
    vd_keys().iter().find_map(|k| reg_binary(k, "CurrentVirtualDesktop")).and_then(|b| b.get(..16).and_then(|s| s.try_into().ok()))
}

/// The virtual desktops there are (None: not known).
fn desktops() -> Option<Vec<[u8; 16]>> {
    vd_keys().iter().find_map(|k| reg_binary(k, "VirtualDesktopIDs")).map(|b| b.chunks_exact(16).filter_map(|c| c.try_into().ok()).collect())
}

/// Drawdoo is on the desktop shown now (a command showed it, or turned it on, there).
pub fn claim_desktop() {
    let now = current_desktop();
    if let Ok(mut h) = HOME.lock() {
        if *h != now {
            crate::log("its virtual desktop is the one shown now");
        }
        *h = now;
    }
    if away() == Away::Desktop {
        AWAY.store(Away::No as u8, SeqCst);
    }
    let t = GUARD_THREAD.load(SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, WM_WAKE, 0, 0) };
    }
}

/// Whether the shown desktop is another than Drawdoo's (a deleted home: the one shown now becomes it).
fn on_other_desktop() -> bool {
    let Some(now) = current_desktop() else { return false };
    let Ok(mut home) = HOME.lock() else { return false };
    match *home {
        None => {
            *home = Some(now);
            false
        }
        Some(h) if h == now => false,
        Some(h) => {
            if desktops().is_some_and(|all| !all.contains(&h)) {
                crate::log("its virtual desktop was closed: the one shown now is its own");
                *home = Some(now);
                return false;
            }
            true
        }
    }
}

/// A change of the current desktop sets this event (armed again after each).
struct Watch {
    key: R::HKEY,
    event: F::HANDLE,
}

impl Watch {
    fn new() -> Option<Watch> {
        for k in vd_keys() {
            let name = crate::sys::wide(&k);
            let mut key: R::HKEY = null_mut();
            if unsafe { R::RegOpenKeyExW(R::HKEY_CURRENT_USER, name.as_ptr(), 0, R::KEY_NOTIFY | R::KEY_QUERY_VALUE, &mut key) } != F::ERROR_SUCCESS {
                continue;
            }
            if reg_binary(&k, "CurrentVirtualDesktop").is_none() {
                unsafe { R::RegCloseKey(key) };
                continue;
            }
            let event = unsafe { T::CreateEventW(null(), 0, 0, null()) };
            let w = Watch { key, event };
            w.arm();
            return Some(w);
        }
        None
    }

    fn arm(&self) {
        unsafe { R::RegNotifyChangeKeyValue(self.key, 0, R::REG_NOTIFY_CHANGE_LAST_SET, self.event, 1) };
    }
}

// ------------------------------------------------------------------ Task Manager

/// The window in front is Task Manager's (or a program's of `hide_for`). Only the class and the program are read:
/// neither asks the window anything, so a stuck window can't hold the guard up.
fn hides_for(hwnd: isize, hide_for: &[String]) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut buf = [0u16; 256];
    let n = unsafe { W::GetClassNameW(hwnd as F::HWND, buf.as_mut_ptr(), buf.len() as i32) };
    if String::from_utf16_lossy(&buf[..n.max(0) as usize]) == "TaskManagerWindow" {
        return true;
    }
    let mut pid = 0u32;
    unsafe { W::GetWindowThreadProcessId(hwnd as F::HWND, &mut pid) };
    let exe = crate::sys::process_exe(pid);
    !exe.is_empty() && hide_for.iter().any(|h| h.eq_ignore_ascii_case(&exe))
}

// ------------------------------------------------------------------ the emergency key

/// Every running program: (pid, exe name).
fn processes() -> Vec<(u32, String)> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp as H;
    let mut out = Vec::new();
    unsafe {
        let snap = H::CreateToolhelp32Snapshot(H::TH32CS_SNAPPROCESS, 0);
        if snap == F::INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: H::PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<H::PROCESSENTRY32W>() as u32;
        let mut ok = H::Process32FirstW(snap, &mut e);
        while ok != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
            ok = H::Process32NextW(snap, &mut e);
        }
        F::CloseHandle(snap);
    }
    out
}

fn kill(pid: u32) -> bool {
    unsafe {
        let h = T::OpenProcess(T::PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return false;
        }
        let ok = T::TerminateProcess(h, 1) != 0;
        F::CloseHandle(h);
        ok
    }
}

/// AutoHotkey's programs (AutoHotkey.exe, AutoHotkey64.exe, AutoHotkeyU64.exe...).
pub fn is_autohotkey(exe: &str) -> bool {
    let e = exe.to_ascii_lowercase();
    e.starts_with("autohotkey") && e.ends_with(".exe")
}

/// The emergency key: AutoHotkey first (it starts Drawdoo again), then the other programs with a free mode, then this one; at
/// once, without saving (the drawdoo's operations are on disk already). Tests (--test with
/// DRAWDOO_EMERGENCY_SCOPE=<folder>): only programs in that folder end, so the user's own AutoHotkey keeps running.
pub fn emergency(how: &str) -> ! {
    crate::hooks::release_all();
    crate::mouse::back();
    crate::sys::clip_cursor(None);
    let me = unsafe { T::GetCurrentProcessId() };
    let scope = std::env::var("DRAWDOO_EMERGENCY_SCOPE").ok().filter(|_| crate::TEST_MODE.load(SeqCst)).map(|s| s.to_lowercase());
    let all: Vec<(u32, String)> = processes()
        .into_iter()
        .filter(|(pid, _)| scope.as_ref().is_none_or(|s| crate::sys::process_path(*pid).to_lowercase().starts_with(s.as_str())))
        .collect();
    let mut ended = Vec::new();
    for (pid, exe) in all.iter().filter(|(p, e)| *p != me && is_autohotkey(e)) {
        ended.push(format!("{exe} {pid}{}", if kill(*pid) { "" } else { " (could not)" }));
    }
    for (pid, exe) in all.iter().filter(|(p, e)| *p != me && ["drawdoo.exe", "umodo-drawdoo.exe"].iter().any(|n| e.eq_ignore_ascii_case(n))) {
        ended.push(format!("{exe} {pid}{}", if kill(*pid) { "" } else { " (could not)" }));
    }
    crate::log(&format!("{how}: the emergency key; ended {}, and this Drawdoo", if ended.is_empty() { "nothing else".to_string() } else { ended.join(", ") }));
    unsafe { T::TerminateProcess(T::GetCurrentProcess(), 4) };
    std::process::abort()
}

/// The emergency key, caught by the hooks: the guard thread ends everything a moment later, so the hook can still
/// swallow the PrintScreen (else Windows would take a screenshot, or open its snipping tool, as Drawdoo goes).
pub fn emergency_soon(how: &'static str) {
    let t = GUARD_THREAD.load(SeqCst);
    if t == 0 || unsafe { W::PostThreadMessageW(t, WM_EMERGENCY, 0, 0) } == 0 {
        emergency(how);
    }
}

// ------------------------------------------------------------------ the thread

/// Starts the guard. `hide_for`: the programs in front of which Drawdoo hides (Task Manager is always one);
/// `hotkey`: register the emergency key (one Drawdoo can: a second one has its hooks for it).
pub fn start(main_thread: u32, hide_for: Vec<String>, hotkey: bool) {
    MAIN_THREAD.store(main_thread, SeqCst);
    if let Ok(mut h) = HOME.lock() {
        *h = current_desktop();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("drawdoo guard".into()).spawn(move || unsafe {
        let mut msg: W::MSG = std::mem::zeroed();
        W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_NOREMOVE);
        GUARD_THREAD.store(crate::sys::thread_id(), SeqCst);
        let _ = tx.send(());
        if hotkey {
            // Also with a Windows key down: a stuck LWin is when it is needed most (Windows matches a registered
            // key's modifiers exactly).
            let mods = K::MOD_CONTROL | K::MOD_SHIFT | K::MOD_ALT | K::MOD_NOREPEAT;
            for (id, mods, name) in [(HOTKEY_ID, mods, "Ctrl+Shift+Alt+PrintScreen"), (HOTKEY_ID + 1, mods | K::MOD_WIN, "Ctrl+Shift+Alt+Win+PrintScreen")] {
                if K::RegisterHotKey(null_mut(), id, mods, K::VK_SNAPSHOT as u32) == 0 {
                    crate::log(&format!("the emergency key {name} could not be registered ({}): only the hooks catch it, while Drawdoo is on", F::GetLastError()));
                }
            }
        }
        let watch = Watch::new();
        if watch.is_none() {
            crate::log("no virtual desktops in the registry: Drawdoo shows on every desktop");
        }
        let mut last_fg = 0isize;
        let mut last_tm = false;
        let mut hung = false;
        // Input going by the hooks while Drawdoo is on: when they were set again for it (None: they are fine).
        let mut rehooked: Option<u64> = None;
        // The first input that went by them, since they were last called.
        let mut uncovered: Option<u64> = None;
        loop {
            let handles: Vec<F::HANDLE> = watch.iter().map(|w| w.event).collect();
            let r = W::MsgWaitForMultipleObjects(handles.len() as u32, if handles.is_empty() { null() } else { handles.as_ptr() }, 0, 100, W::QS_ALLINPUT);
            if r == F::WAIT_OBJECT_0 && !handles.is_empty() {
                if let Some(w) = &watch {
                    w.arm();
                }
            }
            while W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) != 0 {
                match msg.message {
                    W::WM_HOTKEY if msg.wParam == HOTKEY_ID as usize => emergency("Ctrl+Shift+Alt+PrintScreen"),
                    W::WM_HOTKEY if msg.wParam == (HOTKEY_ID + 1) as usize => emergency("Ctrl+Shift+Alt+PrintScreen (with a Windows key down)"),
                    WM_EMERGENCY => emergency("Ctrl+Shift+Alt+PrintScreen (the hooks)"),
                    W::WM_QUIT => return,
                    _ => {}
                }
            }
            let fg = W::GetForegroundWindow() as isize;
            if fg != last_fg {
                last_fg = fg;
                last_tm = hides_for(fg, &hide_for);
            }
            let now = if last_tm {
                Away::TaskManager
            } else if on_other_desktop() {
                Away::Desktop
            } else {
                Away::No
            };
            if now != away() {
                AWAY.store(now as u8, SeqCst);
                crate::log(&format!("{}: {}", now.why(), if now == Away::No { "Drawdoo shows again" } else { "Drawdoo hidden and off" }));
                W::PostThreadMessageW(MAIN_THREAD.load(SeqCst), WM_AWAY, 0, 0);
            }
            let stuck = crate::hooks::since_alive() > HUNG_MS;
            if stuck != hung {
                hung = stuck;
                crate::mouse::back();
                crate::log(if stuck { "the main thread has not answered for 3 s: Drawdoo's windows hidden" } else { "the main thread answers again" });
            }
            let want = now != Away::No || stuck;
            if want != CLOAKED.load(SeqCst) {
                set_cloaked(want);
            }
            // The hooks must be called for every input while Drawdoo is on; if input goes by them (Windows removed
            // them after a timeout, or their thread is stuck), the keys and clicks reach the programs while the
            // drawing window covers them: set them again, and if that does not help, Drawdoo turns off.
            let missed = match crate::hooks::uncovered_input() {
                Some(t) => crate::sys::tick_ms().saturating_sub(*uncovered.get_or_insert(t)),
                None => {
                    uncovered = None;
                    0
                }
            };
            match rehooked {
                None if missed > MISSED_MS => {
                    crate::log(&format!("input went by Drawdoo's hooks for {missed} ms (the hook thread answers: {}): they are set again", crate::hooks::thread_answers()));
                    crate::hooks::rehook();
                    rehooked = Some(crate::sys::tick_ms());
                }
                Some(t) if missed == 0 => {
                    crate::log(&format!("the hooks are called again ({} ms after they were set again)", crate::sys::tick_ms().saturating_sub(t)));
                    rehooked = None;
                }
                Some(t) if missed > MISSED_MS && crate::sys::tick_ms().saturating_sub(t) > 2 * MISSED_MS => {
                    crate::log("input still goes by the hooks: Drawdoo turns off");
                    crate::hooks::give_up();
                    rehooked = None;
                    uncovered = None;
                }
                _ => {}
            }
        }
    });
    if spawned.is_ok() {
        let _ = rx.recv();
    } else {
        crate::log("the guard thread did not start");
    }
}

/// Free mode is over.
pub fn stop() {
    let t = GUARD_THREAD.swap(0, SeqCst);
    if t != 0 {
        unsafe { W::PostThreadMessageW(t, W::WM_QUIT, 0, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autohotkey_names() {
        for e in ["AutoHotkey.exe", "AutoHotkey64.exe", "AutoHotkeyU64.exe", "autohotkey32.EXE"] {
            assert!(is_autohotkey(e), "{e}");
        }
        for e in ["drawdoo.exe", "AutoHotkey.ahk", "MyAutoHotkey.exe"] {
            assert!(!is_autohotkey(e), "{e}");
        }
    }

    #[test]
    fn away_round_trip() {
        for a in [Away::No, Away::TaskManager, Away::Desktop] {
            assert_eq!(Away::from(a as u8), a);
        }
    }
}
