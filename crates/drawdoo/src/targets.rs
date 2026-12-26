//! What a shape points at: the window and the UI Automation element under
//! its centre, an arrow's head, a line's ends and middle. Looked up on a
//! thread of its own (UI Automation can be slow, or hang on a busy program);
//! the main thread makes the veil click-through for the moment of the lookup,
//! since "the element at this point" would otherwise be Drawdoo itself.

use drawdoo_edit::model::{Id, PointsAt};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomation2};
use windows::core::Interface;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

pub const WM_TARGETS_DONE: u32 = W::WM_APP + 50;

pub struct Job {
    pub id: Id,
    pub points: Vec<(String, [f64; 2])>,
}

static DONE: Mutex<Vec<(Id, Vec<PointsAt>)>> = Mutex::new(Vec::new());

pub fn take() -> Vec<(Id, Vec<PointsAt>)> {
    DONE.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default()
}

/// Says which element is there.
fn element_at(uia: &IUIAutomation, x: i32, y: i32, to: &mut PointsAt) {
    let some = |s: Option<windows::core::BSTR>| s.map(|b| b.to_string().chars().take(200).collect::<String>()).filter(|s| !s.is_empty());
    unsafe {
        let Ok(el) = uia.ElementFromPoint(POINT { x, y }) else { return };
        to.element = some(el.CurrentName().ok());
        to.r#type = some(el.CurrentLocalizedControlType().ok());
        to.area = el.CurrentBoundingRectangle().ok().map(|r| [r.left, r.top, r.right - r.left, r.bottom - r.top].map(f64::from));
        if to.program.is_none() {
            to.program = Some(crate::sys::process_exe(el.CurrentProcessId().unwrap_or(0) as u32)).filter(|p| !p.is_empty());
        }
        // An element without a name: its parent's, which usually says what it belongs to.
        if to.element.is_none() {
            to.within = uia.ControlViewWalker().and_then(|w| w.GetParentElement(&el)).ok().and_then(|p| some(p.CurrentName().ok()));
        }
    }
}

/// Says which window is there.
fn window_at(x: i32, y: i32, to: &mut PointsAt) {
    let h = unsafe { W::WindowFromPoint(F::POINT { x, y }) };
    if !h.is_null() {
        let i = crate::sys::window_info(unsafe { W::GetAncestor(h, W::GA_ROOT) } as isize);
        to.window = Some(i.title.chars().take(300).collect::<String>()).filter(|t| !t.is_empty());
        to.program = Some(i.exe).filter(|e| !e.is_empty());
    }
}

/// Starts the lookup thread; its results come back with WM_TARGETS_DONE to the main thread.
pub fn start(main_thread: u32) -> Sender<Job> {
    let (tx, rx): (Sender<Job>, Receiver<Job>) = channel();
    std::thread::Builder::new()
        .name("targets".into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: Option<IUIAutomation> = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(u) = &uia {
                if let Ok(u2) = u.cast::<IUIAutomation2>() {
                    let _ = u2.SetTransactionTimeout(800);
                    let _ = u2.SetConnectionTimeout(800);
                }
            }
            while let Ok(job) = rx.recv() {
                let mut out = Vec::new();
                for (by, p) in &job.points {
                    let (x, y) = (p[0].round() as i32, p[1].round() as i32);
                    let mut there = PointsAt { by: by.clone(), at: [x as f64, y as f64], ..PointsAt::default() };
                    window_at(x, y, &mut there);
                    if let Some(u) = &uia {
                        element_at(u, x, y, &mut there);
                    }
                    out.push(there);
                }
                if let Ok(mut d) = DONE.lock() {
                    d.push((job.id, out));
                }
                W::PostThreadMessageW(main_thread, WM_TARGETS_DONE, 0, 0);
            }
        })
        .expect("the lookup thread starts");
    tx
}
