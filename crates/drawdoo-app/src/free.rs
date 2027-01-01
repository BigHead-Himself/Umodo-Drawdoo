//! Free mode: drawing over the whole screen. A program of its own does that (`drawdoo`, Windows only so far); this talks to
//! it. It comes in the same package, or runs already.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tests leave a program that runs alone.
pub static OFF: AtomicBool = AtomicBool::new(false);

pub const ACTIVE: usize = 1;
pub const VISIBLE: usize = 2;

pub mod cmd {
    pub const HELLO: usize = 0;
    pub const TOGGLE: usize = 1;
    pub const PEEK: usize = 2;
    pub const PEEK_END: usize = 3;
    pub const CHEAT_SHEET: usize = 11;
    pub const HIDE: usize = 7;
    pub const SHOW: usize = 8;
    pub const QUIT: usize = 9;
    pub const NEW: usize = 4;
    pub const SCREEN: usize = 23;
    pub const SNIP: usize = 24;
    /// A drawdoo or a space has another name. It looks whether that is the one that it shows.
    pub const RENAMED: usize = 26;
    pub const STATE: usize = 10;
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

/// Asks the program of free mode for something, or to do it. None: it doesn't run.
pub fn ask(what: usize, with: isize) -> Option<usize> {
    send("Drawdoo", 0x8541, what, with)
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

/// Does it, and starts the program first if it doesn't run. `drawdoos`: where its files go.
pub fn run(what: usize, drawdoos: &Path, own: &Path) -> Result<(), String> {
    if !there() {
        return Err("Free mode is only there on Windows so far".into());
    }
    if ask(what, 0).is_some() {
        return Ok(());
    }
    if matches!(what, cmd::QUIT | cmd::HIDE) {
        return Ok(());
    }
    start(what, drawdoos, own)
}

/// This app's input and output are its link to Umodo, which has to end when the app ends: no other program gets them.
fn alone() {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        for h in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
            unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

/// Starts the program. It ends when this app does: the hotkeys of free mode come from here.
pub fn start(what: usize, drawdoos: &Path, own: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("drawdoo.exe");
    if !exe.exists() {
        return Err("The program for free mode isn't in this package".into());
    }
    alone();
    let nothing = std::process::Stdio::null;
    std::process::Command::new(exe).stdin(nothing()).stdout(nothing()).stderr(nothing()).args(["--cmd", &what.to_string(), "--with", &std::process::id().to_string(), "--dir"]).arg(drawdoos).arg("--app-dir").arg(own).spawn().map(drop).map_err(|e| e.to_string())
}
