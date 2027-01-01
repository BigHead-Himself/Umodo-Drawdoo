//! A slower mouse, to aim under the magnifier (F4 held and the wheel). Windows has one speed for all programs, so it has to be
//! back to normal however Drawdoo ends: this program a second time (`--mouse-back`) waits for that and sets it back, whatever
//! ended the first. If both are ended at once, the next start does it, from a note in Drawdoo's folder.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// What the speed is without Drawdoo, from 1 to 20. 0: nothing is slowed down.
static NORMAL: AtomicI32 = AtomicI32::new(0);
static KEEPER: Mutex<Option<Child>> = Mutex::new(None);
static NOTE: OnceLock<PathBuf> = OnceLock::new();
/// Replays and tests: nothing of Windows is touched.
static PRETEND: AtomicBool = AtomicBool::new(false);
static PRETENDED: AtomicI32 = AtomicI32::new(10);

fn speed() -> i32 {
    if PRETEND.load(SeqCst) {
        return PRETENDED.load(SeqCst);
    }
    let mut v = 10i32;
    unsafe { W::SystemParametersInfoW(W::SPI_GETMOUSESPEED, 0, &mut v as *mut i32 as *mut core::ffi::c_void, 0) };
    v
}

/// Only for as long as somebody is logged in: it isn't saved.
fn set_speed(v: i32) {
    if PRETEND.load(SeqCst) {
        return PRETENDED.store(v, SeqCst);
    }
    unsafe { W::SystemParametersInfoW(W::SPI_SETMOUSESPEED, 0, v as isize as *mut core::ffi::c_void, 0) };
}

/// "Enhance pointer precision" of Windows, with which the 20 steps are other ones.
fn precise() -> bool {
    let mut m = [0i32; 3];
    unsafe { W::SystemParametersInfoW(W::SPI_GETMOUSE, 0, m.as_mut_ptr() as *mut core::ffi::c_void, 0) };
    m[2] != 0
}

/// How far the pointer goes at a speed, for the same way of the hand.
fn reach(v: i32, precise: bool) -> f64 {
    match v {
        _ if precise => v as f64 / 10.0,
        ..=2 => v.max(1) as f64 / 32.0,
        3..=10 => (v - 2) as f64 / 8.0,
        _ => (v - 6) as f64 / 4.0,
    }
}

/// Before anything else: what an earlier Drawdoo couldn't set back any more.
pub fn start(folder: &Path, pretend: bool) {
    PRETEND.store(pretend, SeqCst);
    let note = folder.join("mouse-speed");
    if !pretend {
        if let Some(v) = std::fs::read_to_string(&note).ok().and_then(|s| s.trim().parse::<i32>().ok()).filter(|v| (1..=20).contains(v)) {
            crate::log(&format!("the mouse was still slowed down: back to {v}"));
            set_speed(v);
        }
        let _ = std::fs::remove_file(&note);
        let _ = NOTE.set(note);
    }
}

/// The wheel turned with F4 held: down is slower, up is faster again, a notch a step. What to say about it.
pub fn turn(notches: f64) -> String {
    let now = speed();
    let normal = match NORMAL.load(SeqCst) {
        0 => now,
        v => v,
    };
    let steps = if notches < 0.0 { notches.floor() } else { notches.ceil() } as i32;
    let to = (now + steps).clamp(1, normal);
    if to == normal {
        back();
        return "Mouse: its normal speed".into();
    }
    if NORMAL.swap(normal, SeqCst) == 0 {
        keep(normal);
    }
    set_speed(to);
    format!("Mouse: {:.0} % of its speed", 100.0 * reach(to, precise()) / reach(normal, precise()))
}

/// The speed is what it was before. From any thread, as often as one likes.
pub fn back() {
    let normal = NORMAL.swap(0, SeqCst);
    if normal == 0 {
        return;
    }
    set_speed(normal);
    if let Some(n) = NOTE.get() {
        let _ = std::fs::remove_file(n);
    }
    if let Some(mut c) = KEEPER.try_lock().ok().and_then(|mut k| k.take()) {
        let _ = c.kill();
    }
}

/// Somebody else sets it back if this process can't.
fn keep(normal: i32) {
    let Some(note) = NOTE.get() else { return };
    let _ = std::fs::write(note, normal.to_string());
    let Ok(exe) = std::env::current_exe() else { return };
    // Without a console of its own.
    match Command::new(exe).creation_flags(0x0800_0000).args(["--mouse-back", &normal.to_string()]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(c) => {
            if let Ok(mut k) = KEEPER.lock() {
                *k = Some(c);
            }
        }
        Err(e) => crate::log(&format!("nobody to set the mouse back if Drawdoo is ended: {e}")),
    }
}

/// This is that second process: it waits until the first one is gone, which closes what it reads from. True: that was all.
pub fn keeper() -> bool {
    let a: Vec<String> = std::env::args().collect();
    let (Some("--mouse-back"), Some(v)) = (a.get(1).map(String::as_str), a.get(2).and_then(|v| v.parse::<i32>().ok())) else { return false };
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    if (1..=20).contains(&v) {
        set_speed(v);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How fast it is, and what it goes back to.
    fn now() -> (i32, i32) {
        (speed(), NORMAL.load(SeqCst))
    }

    #[test]
    fn slower_in_steps_and_back() {
        let _alone = crate::hooks::tests::alone();
        PRETEND.store(true, SeqCst);
        PRETENDED.store(10, SeqCst);
        assert_eq!(turn(1.0), "Mouse: its normal speed");
        assert_eq!(now(), (10, 0), "never faster than it is without Drawdoo");
        let mut last = 101.0;
        for n in 1..=9 {
            let s = turn(-1.0);
            let p: f64 = s.trim_start_matches("Mouse: ").split(' ').next().unwrap().parse().unwrap();
            assert!(p < last && p >= 3.0, "{s}");
            last = p;
            assert_eq!(now(), (10 - n, 10));
        }
        turn(-1.0);
        assert_eq!(now(), (1, 10), "slower than that, there is none");
        turn(3.0);
        assert_eq!(now(), (4, 10));
        back();
        assert_eq!(now(), (10, 0));
        // All the way up is the same as back.
        turn(-0.3);
        assert_eq!(now(), (9, 10));
        turn(0.3);
        assert_eq!(now(), (10, 0));
    }

    #[test]
    fn the_steps_of_windows() {
        for p in [false, true] {
            assert!((1..20).all(|v| reach(v, p) < reach(v + 1, p)) && reach(10, p) == 1.0);
        }
        assert_eq!((reach(1, false), reach(6, false), reach(20, false)), (1.0 / 32.0, 0.5, 3.5));
    }
}
