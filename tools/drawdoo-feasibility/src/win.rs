//! The Windows side: see-through layered windows drawn with Skia (as umodo-daemon's menu), the
//! low-level hooks, raw input, sending input, keyboard layouts.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};

use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi as D;
use windows_sys::Win32::UI::Input as RI;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn dpi_aware() {
    unsafe { D::SetProcessDpiAwarenessContext(D::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn screen_size() -> (i32, i32) {
    unsafe { (W::GetSystemMetrics(W::SM_CXSCREEN), W::GetSystemMetrics(W::SM_CYSCREEN)) }
}

pub fn pump() {
    unsafe {
        let mut msg: W::MSG = std::mem::zeroed();
        while W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) != 0 {
            W::TranslateMessage(&msg);
            W::DispatchMessageW(&msg);
        }
    }
}

pub fn sleep_pumping(ms: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        pump();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

unsafe extern "system" fn layer_proc(hwnd: F::HWND, msg: u32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if msg == W::WM_MOUSEACTIVATE {
        return W::MA_NOACTIVATE as F::LRESULT;
    }
    unsafe { W::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

const CLASS: &str = "DrawdooFeasibilityLayer";

fn register_class() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| unsafe {
        let name = wide(CLASS);
        let class = W::WNDCLASSEXW {
            cbSize: std::mem::size_of::<W::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(layer_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: W::LoadCursorW(null_mut(), W::IDC_CROSS),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: null_mut(),
        };
        W::RegisterClassExW(&class);
    });
}

/// A topmost window that never takes the focus, showing a premultiplied BGRA picture with per-pixel
/// transparency (UpdateLayeredWindow). The picture's memory is a DIB that Skia draws into directly.
pub struct Layer {
    pub hwnd: F::HWND,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    mem: G::HDC,
    dib: G::HBITMAP,
    old: G::HGDIOBJ,
    bits: *mut u8,
}

impl Layer {
    /// `click_through`: the mouse goes to what is under it (WS_EX_TRANSPARENT).
    /// `hidden_from_capture`: left out of screen recordings and screenshots (WDA_EXCLUDEFROMCAPTURE).
    pub fn new(x: i32, y: i32, w: i32, h: i32, click_through: bool, hidden_from_capture: bool) -> Result<Layer, String> {
        register_class();
        unsafe {
            let mut ex = W::WS_EX_LAYERED | W::WS_EX_NOACTIVATE | W::WS_EX_TOPMOST | W::WS_EX_TOOLWINDOW;
            if click_through {
                ex |= W::WS_EX_TRANSPARENT;
            }
            let class = wide(CLASS);
            let title = wide("Drawdoo feasibility");
            let hwnd = W::CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), W::WS_POPUP, x, y, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            if hwnd.is_null() {
                return Err(format!("CreateWindowExW failed ({})", F::GetLastError()));
            }
            if hidden_from_capture && W::SetWindowDisplayAffinity(hwnd, W::WDA_EXCLUDEFROMCAPTURE) == 0 {
                return Err(format!("SetWindowDisplayAffinity failed ({})", F::GetLastError()));
            }
            let screen = G::GetDC(null_mut());
            let mem = G::CreateCompatibleDC(screen);
            G::ReleaseDC(null_mut(), screen);
            let mut info: G::BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<G::BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = G::BI_RGB;
            let mut bits: *mut c_void = null_mut();
            let dib = G::CreateDIBSection(mem, &info, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() || bits.is_null() {
                return Err("CreateDIBSection failed".into());
            }
            let old = G::SelectObject(mem, dib);
            Ok(Layer { hwnd, x, y, w, h, mem, dib, old, bits: bits as *mut u8 })
        }
    }

    pub fn pixels(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
    }

    /// Puts the picture on screen; `dirty`: only this part changed (left, top, right, bottom).
    pub fn update(&self, dirty: Option<[i32; 4]>) -> bool {
        unsafe {
            let blend = G::BLENDFUNCTION { BlendOp: G::AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: G::AC_SRC_ALPHA as u8 };
            let dst = F::POINT { x: self.x, y: self.y };
            let size = F::SIZE { cx: self.w, cy: self.h };
            let src = F::POINT { x: 0, y: 0 };
            let rect = dirty.map(|d| F::RECT { left: d[0], top: d[1], right: d[2], bottom: d[3] });
            let info = W::UPDATELAYEREDWINDOWINFO {
                cbSize: std::mem::size_of::<W::UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: &dst,
                psize: &size,
                hdcSrc: self.mem,
                pptSrc: &src,
                crKey: 0,
                pblend: &blend,
                dwFlags: W::ULW_ALPHA,
                prcDirty: rect.as_ref().map_or(null(), |r| r as *const F::RECT),
            };
            W::UpdateLayeredWindowIndirect(self.hwnd, &info) != 0
        }
    }

    pub fn show(&self) {
        unsafe {
            W::SetWindowPos(self.hwnd, W::HWND_TOPMOST, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_SHOWWINDOW);
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            W::DestroyWindow(self.hwnd);
            G::SelectObject(self.mem, self.old);
            G::DeleteObject(self.dib);
            G::DeleteDC(self.mem);
        }
    }
}

pub fn window_at(x: i32, y: i32) -> F::HWND {
    unsafe { W::GetAncestor(W::WindowFromPoint(F::POINT { x, y }), W::GA_ROOT) }
}

pub fn class_of(hwnd: F::HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { W::GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn foreground() -> F::HWND {
    unsafe { W::GetForegroundWindow() }
}

// ------------------------------------------------------------------ hooks

/// What the test's own events carry, so that the hooks tell them from the user's typing and clicks
/// (the user's input is never touched).
pub const MARK: usize = 0x0D0D_D00D;

pub static A_SWALLOW: AtomicBool = AtomicBool::new(true);
pub static A_KEYS: AtomicU32 = AtomicU32::new(0);
pub static A_MOUSE: AtomicU32 = AtomicU32::new(0);
pub static B_KEYS: AtomicU32 = AtomicU32::new(0);
pub static B_MOUSE: AtomicU32 = AtomicU32::new(0);
pub static RAW_KEYS: AtomicU32 = AtomicU32::new(0);
pub static RAW_MOUSE: AtomicU32 = AtomicU32::new(0);
static A_K: AtomicIsize = AtomicIsize::new(0);
static A_M: AtomicIsize = AtomicIsize::new(0);
static B_K: AtomicIsize = AtomicIsize::new(0);
static B_M: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn a_kbd(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let k = unsafe { &*(lparam as *const W::KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo == MARK {
            A_KEYS.fetch_add(1, SeqCst);
            if A_SWALLOW.load(SeqCst) {
                return 1;
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn a_mouse(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let m = unsafe { &*(lparam as *const W::MSLLHOOKSTRUCT) };
        if m.dwExtraInfo == MARK {
            A_MOUSE.fetch_add(1, SeqCst);
            if A_SWALLOW.load(SeqCst) {
                return 1;
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// The lowest hook: counts the test's events that got this far and stops them, so that none of them
/// ever reaches a program, whatever the test does above it.
/// Lets the test's vk97 (a key no keyboard has, bound to nothing) through the bottom hook too, for
/// the control of the raw input test.
pub static B_PASS_VK97: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn b_kbd(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let k = unsafe { &*(lparam as *const W::KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo == MARK {
            B_KEYS.fetch_add(1, SeqCst);
            if !(B_PASS_VK97.load(SeqCst) && k.vkCode == 0x97) {
                return 1;
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn b_mouse(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let m = unsafe { &*(lparam as *const W::MSLLHOOKSTRUCT) };
        if m.dwExtraInfo == MARK {
            B_MOUSE.fetch_add(1, SeqCst);
            return 1;
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

pub const CMD_INSTALL_A: u32 = W::WM_APP + 1;
pub const CMD_INSTALL_B: u32 = W::WM_APP + 2;
pub const CMD_REMOVE_ALL: u32 = W::WM_APP + 3;
pub const CMD_QUIT: u32 = W::WM_APP + 4;
pub static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
pub static HOOK_ACK: AtomicU32 = AtomicU32::new(0);

fn set_hook(slot: &AtomicIsize, id: W::WINDOWS_HOOK_ID, f: unsafe extern "system" fn(i32, F::WPARAM, F::LPARAM) -> F::LRESULT) {
    unsafe {
        let old = slot.swap(0, SeqCst);
        if old != 0 {
            W::UnhookWindowsHookEx(old as W::HHOOK);
        }
        let h = W::SetWindowsHookExW(id, Some(f), GetModuleHandleW(null()), 0);
        slot.store(h as isize, SeqCst);
    }
}

fn unhook(slot: &AtomicIsize) {
    let old = slot.swap(0, SeqCst);
    if old != 0 {
        unsafe { W::UnhookWindowsHookEx(old as W::HHOOK) };
    }
}

/// The hook thread: hooks are called on the thread that set them, through its message loop, so it
/// does nothing else (as Drawdoo's would: drawing on another thread).
pub fn hook_thread() -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| unsafe {
        let mut msg: W::MSG = std::mem::zeroed();
        W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_NOREMOVE);
        HOOK_THREAD.store(GetCurrentThreadId(), SeqCst);
        while W::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                CMD_INSTALL_A => {
                    set_hook(&A_K, W::WH_KEYBOARD_LL, a_kbd);
                    set_hook(&A_M, W::WH_MOUSE_LL, a_mouse);
                    HOOK_ACK.fetch_add(1, SeqCst);
                }
                CMD_INSTALL_B => {
                    set_hook(&B_K, W::WH_KEYBOARD_LL, b_kbd);
                    set_hook(&B_M, W::WH_MOUSE_LL, b_mouse);
                    HOOK_ACK.fetch_add(1, SeqCst);
                }
                CMD_REMOVE_ALL => {
                    for s in [&A_K, &A_M, &B_K, &B_M] {
                        unhook(s);
                    }
                    HOOK_ACK.fetch_add(1, SeqCst);
                }
                CMD_QUIT => break,
                _ => {
                    W::TranslateMessage(&msg);
                    W::DispatchMessageW(&msg);
                }
            }
        }
    })
}

/// Whether the hooks are set: Drawdoo's keyboard and mouse, the bottom keyboard and mouse.
pub fn hooks_set() -> [bool; 4] {
    [A_K.load(SeqCst) != 0, A_M.load(SeqCst) != 0, B_K.load(SeqCst) != 0, B_M.load(SeqCst) != 0]
}

pub fn hook_cmd(cmd: u32) {
    let before = HOOK_ACK.load(SeqCst);
    while HOOK_THREAD.load(SeqCst) == 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    unsafe { W::PostThreadMessageW(HOOK_THREAD.load(SeqCst), cmd, 0, 0) };
    if cmd != CMD_QUIT {
        while HOOK_ACK.load(SeqCst) == before {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

// ------------------------------------------------------------------ raw input (as Mindoo's capture)

unsafe extern "system" fn raw_proc(hwnd: F::HWND, msg: u32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if msg == W::WM_INPUT {
        unsafe {
            let mut buf = [0u8; 256];
            let mut size = buf.len() as u32;
            let n = RI::GetRawInputData(lparam as RI::HRAWINPUT, RI::RID_INPUT, buf.as_mut_ptr() as *mut c_void, &mut size, std::mem::size_of::<RI::RAWINPUTHEADER>() as u32);
            if n != u32::MAX && n as usize >= std::mem::size_of::<RI::RAWINPUTHEADER>() {
                let raw = &*(buf.as_ptr() as *const RI::RAWINPUT);
                if raw.header.dwType == RI::RIM_TYPEKEYBOARD && raw.data.keyboard.ExtraInformation as usize == MARK {
                    RAW_KEYS.fetch_add(1, SeqCst);
                }
                if raw.header.dwType == RI::RIM_TYPEMOUSE && raw.data.mouse.ulExtraInformation as usize == MARK {
                    RAW_MOUSE.fetch_add(1, SeqCst);
                }
            }
        }
    }
    unsafe { W::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A hidden window that gets raw keyboard and mouse input in the background (RIDEV_INPUTSINK), as
/// Mindoo's capture.py does.
pub static RAW_THREAD: AtomicU32 = AtomicU32::new(0);

pub fn raw_input_thread() -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| unsafe {
        RAW_THREAD.store(GetCurrentThreadId(), SeqCst);
        let name = wide("DrawdooFeasibilityRaw");
        let class = W::WNDCLASSEXW {
            cbSize: std::mem::size_of::<W::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(raw_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: null_mut(),
        };
        W::RegisterClassExW(&class);
        let hwnd = W::CreateWindowExW(W::WS_EX_TOOLWINDOW, name.as_ptr(), name.as_ptr(), W::WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        let devs = [
            RI::RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RI::RIDEV_INPUTSINK, hwndTarget: hwnd },
            RI::RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RI::RIDEV_INPUTSINK, hwndTarget: hwnd },
        ];
        RI::RegisterRawInputDevices(devs.as_ptr(), 2, std::mem::size_of::<RI::RAWINPUTDEVICE>() as u32);
        let mut msg: W::MSG = std::mem::zeroed();
        while W::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == CMD_QUIT {
                break;
            }
            W::TranslateMessage(&msg);
            W::DispatchMessageW(&msg);
        }
    })
}

// ------------------------------------------------------------------ sending the test's input

fn key_input(vk: u16, up: bool) -> K::INPUT {
    K::INPUT {
        r#type: K::INPUT_KEYBOARD,
        Anonymous: K::INPUT_0 { ki: K::KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { K::KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: MARK } },
    }
}

fn mouse_input(flags: u32, data: u32) -> K::INPUT {
    K::INPUT { r#type: K::INPUT_MOUSE, Anonymous: K::INPUT_0 { mi: K::MOUSEINPUT { dx: 0, dy: 0, mouseData: data, dwFlags: flags, time: 0, dwExtraInfo: MARK } } }
}

/// Presses and lets go of a key that no keyboard has (vk97/vk98 are unassigned), marked.
pub fn tap(vk: u16) -> u32 {
    let ins = [key_input(vk, false), key_input(vk, true)];
    unsafe { K::SendInput(2, ins.as_ptr(), std::mem::size_of::<K::INPUT>() as i32) }
}

/// A wheel notch and a right click where the pointer is (the pointer does not move), marked.
pub fn wheel_and_right_click() -> u32 {
    let ins = [mouse_input(K::MOUSEEVENTF_WHEEL, 120), mouse_input(K::MOUSEEVENTF_RIGHTDOWN, 0), mouse_input(K::MOUSEEVENTF_RIGHTUP, 0)];
    unsafe { K::SendInput(3, ins.as_ptr(), std::mem::size_of::<K::INPUT>() as i32) }
}

// ------------------------------------------------------------------ typing through the hook

pub fn keyboard_layouts() -> Vec<isize> {
    unsafe {
        let mut list = [null_mut(); 16];
        let n = K::GetKeyboardLayoutList(16, list.as_mut_ptr());
        list[..n.max(0) as usize].iter().map(|h| *h as isize).collect()
    }
}

/// What a sequence of keys types with a layout, as the hook thread would work it out from virtual
/// keys (shift held where asked), dead keys included.
pub fn type_keys(hkl: isize, keys: &[(u16, bool)]) -> String {
    let mut out = String::new();
    unsafe {
        for &(vk, shift) in keys {
            let mut state = [0u8; 256];
            if shift {
                state[0x10] = 0x80;
                state[0xA0] = 0x80;
            }
            let scan = K::MapVirtualKeyExW(vk as u32, K::MAPVK_VK_TO_VSC, hkl as K::HKL);
            let mut buf = [0u16; 8];
            let n = K::ToUnicodeEx(vk as u32, scan, state.as_ptr(), buf.as_mut_ptr(), 8, 0, hkl as K::HKL);
            if n > 0 {
                out.push_str(&String::from_utf16_lossy(&buf[..n as usize]));
            } else if n < 0 {
                out.push('◌'); // a dead key, waiting for the next
            }
        }
    }
    out
}

pub fn post_quit_to(thread: u32) {
    unsafe { W::PostThreadMessageW(thread, CMD_QUIT, 0, 0) };
}

pub fn current_thread() -> u32 {
    unsafe { GetCurrentThreadId() }
}
