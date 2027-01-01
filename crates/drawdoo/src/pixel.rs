//! The colour under the pointer, for the tips bar (2026-12-26). Copying even one pixel of the screen waits until
//! Windows composes its next frame (13 ms, measured), too long for the main thread at every move of the pointer. So a
//! thread of its own looks: when the pointer moved, and ten times a second for what changes under it. It holds up
//! neither the drawing nor the windows' updates (measured too).

use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// To the main thread: `take` has news.
pub const WM_PIXEL: u32 = W::WM_APP + 51;

/// How often it looks again while the pointer stands still.
const REFRESH: Duration = Duration::from_millis(100);

/// Where on the screen, and its red, green, blue there.
pub type Seen = ((i32, i32), [u8; 3]);

/// Where to look (None: nowhere, the bar doesn't show).
static WANT: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static WAKE: Condvar = Condvar::new();
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
static STARTED: OnceLock<()> = OnceLock::new();
/// Who is told.
static MAIN: AtomicU32 = AtomicU32::new(0);

/// The main thread says where the pointer is (often: only a change wakes the thread).
pub fn watch(at: Option<(i32, i32)>) {
    if at.is_some() {
        MAIN.store(crate::sys::thread_id(), SeqCst);
        STARTED.get_or_init(start);
    }
    if let Ok(mut w) = WANT.lock() {
        if *w != at {
            *w = at;
            WAKE.notify_one();
        }
    }
}

/// What it saw last, once.
pub fn take() -> Option<Seen> {
    SEEN.lock().ok()?.take()
}

/// One pixel of the screen now (this waits for Windows' next frame), as recordings see it.
pub fn look(at: (i32, i32)) -> Option<[u8; 3]> {
    crate::sys::screen_pixels(at.0, at.1, 1)?.first().copied()
}

fn start() {
    let run = move || {
        let mut last: Option<Seen> = None;
        loop {
            let Ok(want) = WANT.lock() else { return };
            let Ok(want) = WAKE.wait_while(want, |w| w.is_none()) else { return };
            let Some(at) = *want else { continue };
            drop(want);
            let seen = look(at).map(|c| (at, c));
            if seen.is_some() && seen != last {
                last = seen;
                if let Ok(mut s) = SEEN.lock() {
                    *s = seen;
                }
                unsafe { W::PostThreadMessageW(MAIN.load(SeqCst), WM_PIXEL, 0, 0) };
            }
            // Until the pointer moves, or a moment later.
            let Ok(want) = WANT.lock() else { return };
            let Ok((want, _)) = WAKE.wait_timeout_while(want, REFRESH, |w| *w == Some(at)) else { return };
            if want.is_none() {
                last = None;
            }
        }
    };
    let _ = std::thread::Builder::new().name("drawdoo pixel".into()).spawn(run);
}
