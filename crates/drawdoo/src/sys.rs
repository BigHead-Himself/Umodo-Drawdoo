//! Small pieces of Windows: screens and their scale, the pointer, windows
//! and their programs, the clock, typing with the user's keyboard layout.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading as T;
use windows_sys::Win32::UI::HiDpi as D;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whatever other threads have sent to windows of this one is answered. Nothing else is done.
pub fn answer() {
    let mut m: W::MSG = unsafe { std::mem::zeroed() };
    unsafe { W::PeekMessageW(&mut m, null_mut(), 0, 0, W::PM_NOREMOVE | W::PM_QS_SENDMESSAGE) };
}

pub fn dpi_aware() {
    unsafe { D::SetProcessDpiAwarenessContext(D::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Unix time in milliseconds (Mindoo's clock).
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn tick_ms() -> u64 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}

pub fn thread_id() -> u32 {
    unsafe { T::GetCurrentThreadId() }
}

pub fn module() -> F::HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub rect: [i32; 4],
    pub work: [i32; 4],
    pub scale: f64,
    pub primary: bool,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(mon: G::HMONITOR, _: G::HDC, _: *mut F::RECT, data: F::LPARAM) -> windows_sys::core::BOOL {
        let out = unsafe { &mut *(data as *mut Vec<Screen>) };
        let mut info: G::MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<G::MONITORINFO>() as u32;
        unsafe { G::GetMonitorInfoW(mon, &mut info) };
        let (mut x, mut y) = (96u32, 96u32);
        unsafe { D::GetDpiForMonitor(mon, D::MDT_EFFECTIVE_DPI, &mut x, &mut y) };
        let r = info.rcMonitor;
        let w = info.rcWork;
        out.push(Screen { rect: [r.left, r.top, r.right, r.bottom], work: [w.left, w.top, w.right, w.bottom], scale: x as f64 / 96.0, primary: info.dwFlags & 1 != 0 });
        1
    }
    let mut out: Vec<Screen> = Vec::new();
    unsafe { G::EnumDisplayMonitors(null_mut(), null(), Some(each), &mut out as *mut _ as F::LPARAM) };
    out
}

/// The whole desktop: left, top, right, bottom.
pub fn desktop() -> [i32; 4] {
    unsafe {
        let x = W::GetSystemMetrics(W::SM_XVIRTUALSCREEN);
        let y = W::GetSystemMetrics(W::SM_YVIRTUALSCREEN);
        [x, y, x + W::GetSystemMetrics(W::SM_CXVIRTUALSCREEN), y + W::GetSystemMetrics(W::SM_CYVIRTUALSCREEN)]
    }
}

/// The screen a point is on (or the nearest).
pub fn screen_at(screens: &[Screen], x: i32, y: i32) -> Screen {
    screens
        .iter()
        .find(|s| x >= s.rect[0] && x < s.rect[2] && y >= s.rect[1] && y < s.rect[3])
        .or_else(|| screens.iter().find(|s| s.primary))
        .or(screens.first())
        .cloned()
        .unwrap_or(Screen { rect: [0, 0, 1920, 1080], work: [0, 0, 1920, 1040], scale: 1.0, primary: true })
}

pub fn cursor() -> (i32, i32) {
    let mut p = F::POINT { x: 0, y: 0 };
    unsafe { W::GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// A mouse button (its virtual key: 1 left, 2 right, 4 middle) is held down now.
pub fn button_down(vk: i32) -> bool {
    unsafe { (K::GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

pub fn set_cursor(x: i32, y: i32) {
    unsafe { W::SetCursorPos(x, y) };
}

pub fn clip_cursor(r: Option<[i32; 4]>) {
    unsafe {
        match r {
            Some(r) => {
                let rect = F::RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] };
                W::ClipCursor(&rect);
            }
            None => {
                W::ClipCursor(null());
            }
        }
    }
}

pub fn foreground() -> isize {
    unsafe { W::GetForegroundWindow() as isize }
}

#[derive(Clone, Debug, Default)]
pub struct WinInfo {
    pub title: String,
    pub exe: String,
}

pub fn window_info(hwnd: isize) -> WinInfo {
    let h = hwnd as F::HWND;
    let mut buf = [0u16; 512];
    let n = unsafe { W::GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    let mut pid = 0u32;
    unsafe { W::GetWindowThreadProcessId(h, &mut pid) };
    WinInfo { title, exe: process_exe(pid) }
}

pub fn process_exe(pid: u32) -> String {
    process_path(pid).rsplit('\\').next().unwrap_or("").to_string()
}

/// A program's full path ("" when it can't be asked).
pub fn process_path(pid: u32) -> String {
    unsafe {
        let p = T::OpenProcess(T::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = T::QueryFullProcessImageNameW(p, T::PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size);
        F::CloseHandle(p);
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..size as usize])
    }
}

/// Whether the window's program runs as administrator while this one does
/// not: then its keys never reach the hooks.
pub fn elevated_above_us(hwnd: isize) -> bool {
    fn elevated(process: F::HANDLE) -> Option<bool> {
        use windows_sys::Win32::Security as S;
        unsafe {
            let mut token: F::HANDLE = null_mut();
            if T::OpenProcessToken(process, S::TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut e: S::TOKEN_ELEVATION = std::mem::zeroed();
            let mut len = 0u32;
            let ok = S::GetTokenInformation(token, S::TokenElevation, &mut e as *mut _ as *mut core::ffi::c_void, std::mem::size_of::<S::TOKEN_ELEVATION>() as u32, &mut len);
            F::CloseHandle(token);
            (ok != 0).then_some(e.TokenIsElevated != 0)
        }
    }
    if hwnd == 0 {
        return false;
    }
    let mut pid = 0u32;
    unsafe { W::GetWindowThreadProcessId(hwnd as F::HWND, &mut pid) };
    let me = elevated(unsafe { T::GetCurrentProcess() }).unwrap_or(false);
    if me {
        return false;
    }
    unsafe {
        let p = T::OpenProcess(T::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            // Not even allowed to ask: most likely higher.
            return true;
        }
        let r = elevated(p).unwrap_or(false);
        F::CloseHandle(p);
        r
    }
}

/// What a key types with the keyboard layout of the window in front, as the
/// hook would work it out (dead keys kept for the next key).
pub fn key_text(vkc: u16, held: &std::collections::HashSet<u16>) -> Option<String> {
    unsafe {
        let fg = W::GetForegroundWindow();
        let tid = W::GetWindowThreadProcessId(fg, null_mut());
        let hkl = K::GetKeyboardLayout(tid);
        let mut state = [0u8; 256];
        for &k in held {
            state[(k & 0xFF) as usize] = 0x80;
        }
        for (generic, pair) in [(0x10usize, [0xA0u16, 0xA1]), (0x11, [0xA2, 0xA3]), (0x12, [0xA4, 0xA5])] {
            if pair.iter().any(|k| held.contains(k)) {
                state[generic] = 0x80;
            }
        }
        if K::GetKeyState(0x14) & 1 != 0 {
            state[0x14] = 0x01;
        }
        let scan = K::MapVirtualKeyExW(vkc as u32, K::MAPVK_VK_TO_VSC, hkl);
        let mut buf = [0u16; 8];
        let n = K::ToUnicodeEx(vkc as u32, scan, state.as_ptr(), buf.as_mut_ptr(), 8, 0, hkl);
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// `n` x `n` pixels of the screen as it is shown (layered windows such as Drawdoo's drawing
/// included; its editing window, left out of captures, not), centred on (x, y): red, green, blue,
/// rows top first. For the eyedropper.
pub fn screen_pixels(x: i32, y: i32, n: i32) -> Option<Vec<[u8; 3]>> {
    use windows_sys::Win32::Graphics::Gdi as G;
    unsafe {
        let screen = G::GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = G::CreateCompatibleDC(screen);
        let mut info: G::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<G::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = n;
        info.bmiHeader.biHeight = -n;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = G::BI_RGB;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = G::CreateDIBSection(mem, &info, G::DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut out = None;
        if !dib.is_null() && !bits.is_null() {
            let old = G::SelectObject(mem, dib);
            // With the desktop composed (Windows 8 on), layered windows are in the copy without CAPTUREBLT
            // (tested: Drawdoo's own fill came back), which makes the pointer flicker on some systems.
            let rop = if std::env::var_os("DRAWDOO_CAPTUREBLT").is_some() { G::SRCCOPY | G::CAPTUREBLT } else { G::SRCCOPY };
            if G::BitBlt(mem, 0, 0, n, n, screen, x - n / 2, y - n / 2, rop) != 0 {
                let px = std::slice::from_raw_parts(bits as *const u8, (n * n * 4) as usize);
                out = Some(px.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect());
            }
            G::SelectObject(mem, old);
            G::DeleteObject(dib);
        }
        G::DeleteDC(mem);
        G::ReleaseDC(std::ptr::null_mut(), screen);
        out
    }
}

/// A part of the screen as it is shown (layered windows included, windows left out of captures not), as
/// RGBA rows, top first: CapsLock+D's screenshot.
pub fn capture_rgba(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi as G;
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen = G::GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = G::CreateCompatibleDC(screen);
        let mut info: G::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<G::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = G::BI_RGB;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = G::CreateDIBSection(mem, &info, G::DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut out = None;
        if !dib.is_null() && !bits.is_null() {
            let old = G::SelectObject(mem, dib);
            if G::BitBlt(mem, 0, 0, w, h, screen, x, y, G::SRCCOPY) != 0 {
                let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                out = Some(px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect());
            }
            G::SelectObject(mem, old);
            G::DeleteObject(dib);
        }
        G::DeleteDC(mem);
        G::ReleaseDC(std::ptr::null_mut(), screen);
        out
    }
}

/// A window left out of screen captures (true) or not.
pub fn exclude_from_capture(hwnd: F::HWND, on: bool) {
    unsafe { W::SetWindowDisplayAffinity(hwnd, if on { W::WDA_EXCLUDEFROMCAPTURE } else { W::WDA_NONE }) };
}

pub fn message_box(text: &str) {
    let t = wide(text);
    let c = wide("Drawdoo");
    unsafe { W::MessageBoxW(null_mut(), t.as_ptr(), c.as_ptr(), W::MB_OK | W::MB_ICONWARNING) };
}
