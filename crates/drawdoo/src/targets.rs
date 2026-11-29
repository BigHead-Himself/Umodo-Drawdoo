//! What a shape points at: the window and the UI Automation element under
//! its centre, an arrow's head, a line's ends and middle. Looked up on a
//! thread of its own (UI Automation can be slow, or hang on a busy program);
//! the main thread makes the veil click-through for the moment of the lookup,
//! since "the element at this point" would otherwise be Drawdoo itself.

use drawdoo_core::model::Id;
use serde_json::{Value, json};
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

static DONE: Mutex<Vec<(Id, Value)>> = Mutex::new(Vec::new());

pub fn take() -> Vec<(Id, Value)> {
    DONE.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default()
}

fn element_at(uia: &IUIAutomation, x: i32, y: i32) -> Value {
    unsafe {
        let Ok(el) = uia.ElementFromPoint(POINT { x, y }) else { return Value::Null };
        let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
        let kind = el.CurrentLocalizedControlType().map(|b| b.to_string()).unwrap_or_default();
        let r = el.CurrentBoundingRectangle().ok();
        let pid = el.CurrentProcessId().unwrap_or(0) as u32;
        let mut out = json!({"name": name.chars().take(200).collect::<String>(), "type": kind, "exe": crate::sys::process_exe(pid)});
        if let Some(r) = r {
            out["rect"] = json!([r.left, r.top, r.right, r.bottom]);
        }
        // An element without a name: its parent's, which usually says what it belongs to.
        if name.is_empty() {
            if let Ok(walker) = uia.ControlViewWalker() {
                if let Ok(p) = walker.GetParentElement(&el) {
                    let pn = p.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                    let pk = p.CurrentLocalizedControlType().map(|b| b.to_string()).unwrap_or_default();
                    out["parent"] = json!({"name": pn.chars().take(200).collect::<String>(), "type": pk});
                }
            }
        }
        out
    }
}

fn window_at(x: i32, y: i32) -> Value {
    unsafe {
        let h = W::WindowFromPoint(F::POINT { x, y });
        if h.is_null() {
            return Value::Null;
        }
        let top = W::GetAncestor(h, W::GA_ROOT);
        let i = crate::sys::window_info(top as isize);
        json!({"title": i.title.chars().take(300).collect::<String>(), "exe": i.exe, "class": i.class})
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
                for (at, p) in &job.points {
                    let (x, y) = (p[0].round() as i32, p[1].round() as i32);
                    let mut t = json!({"at": at, "x": x, "y": y, "window": window_at(x, y)});
                    if let Some(u) = &uia {
                        t["element"] = element_at(u, x, y);
                    }
                    out.push(t);
                }
                if let Ok(mut d) = DONE.lock() {
                    d.push((job.id, Value::Array(out)));
                }
                W::PostThreadMessageW(main_thread, WM_TARGETS_DONE, 0, 0);
            }
        })
        .expect("the lookup thread starts");
    tx
}
