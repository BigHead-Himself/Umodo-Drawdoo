//! F3's Windows dialogs (open an idex, save it as, import), each on a thread of
//! its own so Drawdoo's own loop goes on drawing; the answer is posted back to
//! the main thread (`WM_DIALOG_DONE`, then `take`). Drawdoo lets the keyboard
//! and mouse go while a dialog is open (it is not on then), so the dialog can
//! be used as any other window; its owner is a small window brought to the
//! front first, so the dialog does not open behind the program in front.

use drawdoo_edit::editor::Dialog;
use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, PCWSTR};
use windows_sys::Win32::UI::WindowsAndMessaging as W;

pub const WM_DIALOG_DONE: u32 = W::WM_APP + 44;

static DONE: Mutex<Option<(Dialog, Vec<PathBuf>)>> = Mutex::new(None);

/// The answer of the dialog that closed: what was asked, and the paths chosen (none: cancelled).
pub fn take() -> Option<(Dialog, Vec<PathBuf>)> {
    DONE.lock().ok().and_then(|mut d| d.take())
}

/// Opens the dialog for `what` on a thread of its own, starting in `folder`; `name`: the name offered
/// (Save As).
pub fn start(what: Dialog, main_thread: u32, folder: PathBuf, name: String) {
    let _ = std::thread::Builder::new().name("dialog".into()).spawn(move || {
        let paths = unsafe { run(what, &folder, &name) }.unwrap_or_default();
        if let Ok(mut d) = DONE.lock() {
            *d = Some((what, paths));
        }
        unsafe { W::PostThreadMessageW(main_thread, WM_DIALOG_DONE, 0, 0) };
    });
}

/// A small window brought to the front, to own the dialog (so it opens in front, not behind).
unsafe fn owner() -> HWND {
    unsafe {
        let class = crate::sys::wide("Static");
        let title = crate::sys::wide("Drawdoo");
        let h = W::CreateWindowExW(W::WS_EX_TOOLWINDOW, class.as_ptr(), title.as_ptr(), W::WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), crate::sys::module(), std::ptr::null());
        let fg = W::GetForegroundWindow();
        let me = windows_sys::Win32::System::Threading::GetCurrentThreadId();
        let theirs = W::GetWindowThreadProcessId(fg, std::ptr::null_mut());
        if theirs != 0 && theirs != me {
            windows_sys::Win32::System::Threading::AttachThreadInput(theirs, me, 1);
        }
        W::ShowWindow(h, W::SW_SHOWNA);
        W::SetForegroundWindow(h);
        if theirs != 0 && theirs != me {
            windows_sys::Win32::System::Threading::AttachThreadInput(theirs, me, 0);
        }
        HWND(h)
    }
}

unsafe fn run(what: Dialog, folder: &std::path::Path, name: &str) -> windows::core::Result<Vec<PathBuf>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let own = owner();
        let start_in: Option<IShellItem> = SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None).ok();
        let out = match what {
            Dialog::SaveIdexAs => {
                let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetTitle(&HSTRING::from("Save the idex as (a new folder of that name)"))?;
                d.SetFileNameLabel(&HSTRING::from("Idex name:"))?;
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
                    Dialog::OpenIdex => ("Open an idex (a folder)", Vec::new()),
                    Dialog::ImportIdex => ("Import an idex: its drawdoos and pictures added to this one", Vec::new()),
                    Dialog::ImportDrawdoos => ("Import drawdoos: their objects added to this drawdoo", vec![("Drawdoos", "*.json")]),
                    _ => ("Import pictures", vec![("Pictures", "*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp;*.ico"), ("All files", "*.*")]),
                };
                if matches!(what, Dialog::OpenIdex | Dialog::ImportIdex) {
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
