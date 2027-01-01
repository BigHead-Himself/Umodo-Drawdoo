//! F3's Windows dialogs (open an idek, save it as, import), each on a thread of
//! its own so Drawdoo's own loop goes on drawing; the answer is posted back to
//! the main thread (`WM_DIALOG_DONE`, then `take`). Drawdoo lets the keyboard
//! and mouse go while a dialog is open (it is not on then, and its pins are not
//! either), so the dialog can be used as any other window.
//!
//! In front of Drawdoo's own windows (2026-12-04: they are topmost, and the
//! dialogs opened behind the drawings, the pins and the tips bar, so F3's items
//! seemed to do nothing): the dialog's owner is a small topmost window brought
//! to the front first, the dialog itself is made topmost and given the focus
//! as it appears (`watch`), and while it is open Drawdoo's layers are shown and
//! raised just below it (`front`), never over it.

use drawdoo_edit::editor::Dialog;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, PCWSTR};
use windows_sys::Win32::UI::WindowsAndMessaging as W;

pub const WM_DIALOG_DONE: u32 = W::WM_APP + 44;

static DONE: Mutex<Option<(Dialog, Vec<PathBuf>)>> = Mutex::new(None);
/// A dialog is open (from `begin` until its answer is posted).
static OPEN: AtomicBool = AtomicBool::new(false);
/// The open dialog's window, else its owner's (0: none yet).
static FRONT: AtomicIsize = AtomicIsize::new(0);

/// A dialog is about to open: Drawdoo's pins stay off and its layers stay under it from now on.
pub fn begin() {
    OPEN.store(true, SeqCst);
}

/// A dialog is open.
pub fn open() -> bool {
    OPEN.load(SeqCst)
}

/// The window Drawdoo's layers go just below while a dialog is open (the dialog, else its owner).
pub fn front() -> Option<isize> {
    let f = FRONT.load(SeqCst);
    (OPEN.load(SeqCst) && f != 0).then_some(f)
}

/// The answer of the dialog that closed: what was asked, and the paths chosen (none: cancelled).
pub fn take() -> Option<(Dialog, Vec<PathBuf>)> {
    DONE.lock().ok().and_then(|mut d| d.take())
}

/// Opens the dialog for `what` on a thread of its own, starting in `folder`; `name`: the name offered
/// (Save As).
pub fn start(what: Dialog, main_thread: u32, folder: PathBuf, name: String) {
    begin();
    let spawned = std::thread::Builder::new().name("drawdoo dialog".into()).spawn(move || {
        let paths = unsafe { run(what, &folder, &name) }.unwrap_or_default();
        if let Ok(mut d) = DONE.lock() {
            *d = Some((what, paths));
        }
        FRONT.store(0, SeqCst);
        OPEN.store(false, SeqCst);
        unsafe { W::PostThreadMessageW(main_thread, WM_DIALOG_DONE, 0, 0) };
    });
    if spawned.is_err() {
        OPEN.store(false, SeqCst);
    }
}

/// `hwnd` in front, with the keyboard focus (Windows lets a program that is not in front take it only while it
/// shares the input of the one that is).
unsafe fn to_front(hwnd: windows_sys::Win32::Foundation::HWND) {
    unsafe {
        let fg = W::GetForegroundWindow();
        let me = windows_sys::Win32::System::Threading::GetCurrentThreadId();
        let theirs = W::GetWindowThreadProcessId(fg, std::ptr::null_mut());
        if theirs != 0 && theirs != me {
            windows_sys::Win32::System::Threading::AttachThreadInput(theirs, me, 1);
        }
        W::SetWindowPos(hwnd, W::HWND_TOPMOST, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE);
        W::SetForegroundWindow(hwnd);
        W::BringWindowToTop(hwnd);
        if theirs != 0 && theirs != me {
            windows_sys::Win32::System::Threading::AttachThreadInput(theirs, me, 0);
        }
    }
}

/// A small topmost window brought to the front, to own the dialog (so it opens in front, not behind the program in
/// front or Drawdoo's own windows).
unsafe fn owner() -> HWND {
    unsafe {
        let class = crate::sys::wide("Static");
        let title = crate::sys::wide("Drawdoo");
        let h = W::CreateWindowExW(W::WS_EX_TOOLWINDOW | W::WS_EX_TOPMOST, class.as_ptr(), title.as_ptr(), W::WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), crate::sys::module(), std::ptr::null());
        W::ShowWindow(h, W::SW_SHOWNA);
        to_front(h);
        FRONT.store(h as isize, SeqCst);
        HWND(h)
    }
}

/// Watches for the dialog `owner` is about to show (its thread is inside `Show` then), and once it is there makes it
/// topmost and puts it in front with the focus; Drawdoo's layers then go just below it (`front`).
fn watch(owner: isize) {
    let _ = std::thread::Builder::new().name("drawdoo dialog watch".into()).spawn(move || {
        for _ in 0..200 {
            if !OPEN.load(SeqCst) || FRONT.load(SeqCst) != owner {
                return;
            }
            let d = unsafe { W::GetWindow(owner as windows_sys::Win32::Foundation::HWND, W::GW_ENABLEDPOPUP) };
            if !d.is_null() && d as isize != owner && unsafe { W::IsWindowVisible(d) } != 0 {
                unsafe { to_front(d) };
                FRONT.store(d as isize, SeqCst);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    });
}

unsafe fn run(what: Dialog, folder: &std::path::Path, name: &str) -> windows::core::Result<Vec<PathBuf>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let own = owner();
        watch(own.0 as isize);
        let start_in: Option<IShellItem> = SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None).ok();
        let out = match what {
            Dialog::SaveIdekAs => {
                let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetTitle(&HSTRING::from("Save the space as (a new folder of that name)"))?;
                d.SetFileNameLabel(&HSTRING::from("Space name:"))?;
                d.SetFileName(&HSTRING::from(name))?;
                let opts = d.GetOptions()?;
                d.SetOptions(opts | FOS_FORCEFILESYSTEM)?;
                if let Some(f) = &start_in {
                    let _ = d.SetFolder(f);
                }
                match d.Show(Some(own)) {
                    Ok(()) => vec![path_of(&d.GetResult()?)?],
                    Err(_) => Vec::new(),
                }
            }
            _ => {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                let mut opts = d.GetOptions()? | FOS_FORCEFILESYSTEM;
                let (title, filters): (&str, Vec<(&str, &str)>) = match what {
                    Dialog::OpenIdek => ("Open a space (a folder)", Vec::new()),
                    Dialog::ImportIdek => ("Import a space: its drawdoos and pictures added to this one", Vec::new()),
                    Dialog::ImportDrawdoos => ("Import drawdoos: their objects added to this drawdoo", vec![("Drawdoos", "*.draw")]),
                    _ => ("Import pictures", vec![("Pictures", "*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp;*.ico"), ("All files", "*.*")]),
                };
                if matches!(what, Dialog::OpenIdek | Dialog::ImportIdek) {
                    opts |= FOS_PICKFOLDERS;
                } else {
                    opts |= FOS_ALLOWMULTISELECT;
                }
                d.SetOptions(opts)?;
                d.SetTitle(&HSTRING::from(title))?;
                // The filter strings live as long as the dialog.
                let held: Vec<(HSTRING, HSTRING)> = filters.iter().map(|(a, b)| (HSTRING::from(*a), HSTRING::from(*b))).collect();
                let specs: Vec<COMDLG_FILTERSPEC> = held.iter().map(|(a, b)| COMDLG_FILTERSPEC { pszName: PCWSTR(a.as_ptr()), pszSpec: PCWSTR(b.as_ptr()) }).collect();
                if !specs.is_empty() {
                    d.SetFileTypes(&specs)?;
                }
                if let Some(f) = &start_in {
                    let _ = d.SetFolder(f);
                }
                match d.Show(Some(own)) {
                    Ok(()) => {
                        let items = d.GetResults()?;
                        let mut out = Vec::new();
                        for i in 0..items.GetCount()? {
                            out.push(path_of(&items.GetItemAt(i)?)?);
                        }
                        out
                    }
                    Err(_) => Vec::new(),
                }
            }
        };
        W::DestroyWindow(own.0);
        CoUninitialize();
        Ok(out)
    }
}

unsafe fn path_of(item: &IShellItem) -> windows::core::Result<PathBuf> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(PathBuf::from(s))
    }
}
