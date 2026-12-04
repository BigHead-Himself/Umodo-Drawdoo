//! The two see-through windows over the whole desktop, as tested in
//! tools/drawdoo-feasibility: always on top, never the active window, no
//! taskbar button, per-pixel alpha (UpdateLayeredWindowIndirect from a DIB
//! that Skia draws into).
//! - the drawing window: the strokes, shown in screen recordings; while
//!   Drawdoo is active it carries an alpha-1 veil so the mouse goes to it and
//!   the apps below see no hover changes; otherwise it is click-through;
//! - the editing window: points, insert dots, popups, menus; always
//!   click-through and left out of screen capture (WDA_EXCLUDEFROMCAPTURE),
//!   so Mindoo's video shows the drawings without the editing marks.
//!
//! A `Painter` keeps the picture of everything that does not change during a
//! gesture (the base) and redraws only the part that changed on top of it.

use crate::sys::{module, wide};
use skia_safe::{Canvas, Color, IRect, ImageInfo, Surface, surfaces};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

unsafe extern "system" fn layer_proc(hwnd: F::HWND, msg: u32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if msg == W::WM_MOUSEACTIVATE {
        return W::MA_NOACTIVATE as F::LRESULT;
    }
    if msg == W::WM_SETCURSOR {
        // The pointer's look while Drawdoo is on (the veil is under the pointer).
        let h = crate::cursor::current();
        if !h.is_null() {
            unsafe { W::SetCursor(h) };
            return 1;
        }
    }
    unsafe { W::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

const CLASS: &str = "DrawdooLayer";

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
            hInstance: module(),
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
    shown: bool,
}

/// Where a layer goes when shown or raised: on top of the topmost windows, or just below Drawdoo's open dialog
/// (`SetWindowPos` puts a window after the one given; that one is topmost, so the layer stays topmost too).
fn top() -> F::HWND {
    match crate::dialogs::front() {
        Some(d) => d as F::HWND,
        None => W::HWND_TOPMOST,
    }
}

impl Layer {
    /// `rect`: left, top, right, bottom of the desktop.
    pub fn new(title: &str, rect: [i32; 4], click_through: bool, hidden_from_capture: bool) -> Result<Layer, String> {
        register_class();
        let (x, y, w, h) = (rect[0], rect[1], (rect[2] - rect[0]).max(1), (rect[3] - rect[1]).max(1));
        unsafe {
            let mut ex = W::WS_EX_LAYERED | W::WS_EX_NOACTIVATE | W::WS_EX_TOPMOST | W::WS_EX_TOOLWINDOW;
            if click_through {
                ex |= W::WS_EX_TRANSPARENT;
            }
            let class = wide(CLASS);
            let t = wide(title);
            let hwnd = W::CreateWindowExW(ex, class.as_ptr(), t.as_ptr(), W::WS_POPUP, x, y, w, h, null_mut(), null_mut(), module(), null());
            if hwnd.is_null() {
                return Err(format!("CreateWindowExW failed ({})", F::GetLastError()));
            }
            if hidden_from_capture {
                W::SetWindowDisplayAffinity(hwnd, W::WDA_EXCLUDEFROMCAPTURE);
            }
            // Cloaked with the others while Task Manager is in front, on another desktop, or stuck (guard.rs).
            crate::guard::register(hwnd as isize);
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
                W::DestroyWindow(hwnd);
                return Err("CreateDIBSection failed".into());
            }
            let old = G::SelectObject(mem, dib);
            Ok(Layer { hwnd, x, y, w, h, mem, dib, old, bits: bits as *mut u8, shown: false })
        }
    }

    pub fn pixels(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
    }

    /// Puts the picture on screen; `dirty`: only this part changed (left, top, right, bottom).
    pub fn update(&self, dirty: Option<IRect>) {
        unsafe {
            let blend = G::BLENDFUNCTION { BlendOp: G::AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: G::AC_SRC_ALPHA as u8 };
            let dst = F::POINT { x: self.x, y: self.y };
            let size = F::SIZE { cx: self.w, cy: self.h };
            let src = F::POINT { x: 0, y: 0 };
            let rect = dirty.map(|d| F::RECT { left: d.left, top: d.top, right: d.right, bottom: d.bottom });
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
            W::UpdateLayeredWindowIndirect(self.hwnd, &info);
        }
    }

    pub fn show(&mut self) {
        if !self.shown {
            unsafe { W::SetWindowPos(self.hwnd, top(), 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_SHOWWINDOW) };
            self.shown = true;
        }
    }

    /// Back on top of other topmost windows (they may have come up since); while a dialog is open, just below it.
    pub fn raise(&self) {
        if self.shown {
            unsafe { W::SetWindowPos(self.hwnd, top(), 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE) };
        }
    }

    pub fn hide(&mut self) {
        if self.shown {
            unsafe { W::ShowWindow(self.hwnd, W::SW_HIDE) };
            self.shown = false;
        }
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Where the next `update` puts the window (its top left corner on the desktop).
    pub fn move_to(&mut self, x: i32, y: i32) {
        self.x = x;
        self.y = y;
    }

    pub fn set_click_through(&self, on: bool) {
        unsafe {
            let ex = W::GetWindowLongPtrW(self.hwnd, W::GWL_EXSTYLE) as u32;
            let new = if on { ex | W::WS_EX_TRANSPARENT } else { ex & !W::WS_EX_TRANSPARENT };
            if new != ex {
                W::SetWindowLongPtrW(self.hwnd, W::GWL_EXSTYLE, new as isize);
            }
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        crate::guard::unregister(self.hwnd as isize);
        unsafe {
            W::DestroyWindow(self.hwnd);
            G::SelectObject(self.mem, self.old);
            G::DeleteObject(self.dib);
            G::DeleteDC(self.mem);
        }
    }
}

/// The base picture of a layer and the part drawn over it last time.
pub struct Painter {
    base: Surface,
    key: u64,
    last: Option<IRect>,
    w: i32,
    h: i32,
}

fn union(a: Option<IRect>, b: Option<IRect>) -> Option<IRect> {
    match (a, b) {
        (Some(a), Some(b)) => Some(IRect::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom))),
        (a, None) => a,
        (None, b) => b,
    }
}

impl Painter {
    pub fn new(w: i32, h: i32) -> Painter {
        Painter { base: surfaces::raster_n32_premul((w, h)).expect("a surface the size of the desktop"), key: u64::MAX, last: None, w, h }
    }

    /// Draws the layer: the base again when `key` changed, else only the
    /// part where the dynamic picture was or is now. `dyn_rect` is in layer
    /// pixels; `draw_dyn` draws in layer pixels too.
    pub fn paint(&mut self, layer: &mut Layer, key: u64, draw_base: impl FnOnce(&Canvas), dyn_rect: Option<IRect>, draw_dyn: impl FnOnce(&Canvas)) {
        let bounds = IRect::new(0, 0, self.w, self.h);
        let dyn_rect = dyn_rect.and_then(|r| IRect::intersect(&r, &bounds));
        let info = ImageInfo::new_n32_premul((self.w, self.h), None);
        let row = (self.w * 4) as usize;
        if key != self.key {
            self.key = key;
            let c = self.base.canvas();
            c.clear(Color::TRANSPARENT);
            draw_base(c);
            let pm = self.base.peek_pixels().expect("raster pixels");
            let src = pm.bytes().expect("pixels");
            layer.pixels().copy_from_slice(&src[..row * self.h as usize]);
            if let Some(r) = dyn_rect {
                if let Some(mut s) = surfaces::wrap_pixels(&info, layer.pixels(), row, None) {
                    let c = s.canvas();
                    c.save();
                    c.clip_irect(r, None);
                    draw_dyn(c);
                    c.restore();
                }
            }
            layer.update(None);
            self.last = dyn_rect;
            return;
        }
        let Some(dirty) = union(self.last, dyn_rect) else { return };
        let Some(dirty) = IRect::intersect(&dirty, &bounds) else { return };
        {
            let pm = self.base.peek_pixels().expect("raster pixels");
            let src = pm.bytes().expect("pixels");
            let dst = layer.pixels();
            let (l, r) = (dirty.left as usize * 4, dirty.right as usize * 4);
            for y in dirty.top as usize..dirty.bottom as usize {
                let o = y * row;
                dst[o + l..o + r].copy_from_slice(&src[o + l..o + r]);
            }
        }
        if dyn_rect.is_some() {
            if let Some(mut s) = surfaces::wrap_pixels(&info, layer.pixels(), row, None) {
                let c = s.canvas();
                c.save();
                c.clip_irect(dirty, None);
                draw_dyn(c);
                c.restore();
            }
        }
        layer.update(Some(dirty));
        self.last = dyn_rect;
    }

    /// The next paint draws everything again.
    pub fn invalidate(&mut self) {
        self.key = u64::MAX;
    }

    /// The layer's picture as PNG bytes (tests).
    pub fn png(layer: &mut Layer) -> Option<Vec<u8>> {
        let info = ImageInfo::new_n32_premul((layer.w, layer.h), None);
        let row = (layer.w * 4) as usize;
        let (w, h) = (layer.w, layer.h);
        let px = layer.pixels();
        let pm = skia_safe::Pixmap::new(&info, px, row)?;
        let mut out = Vec::new();
        let _ = (w, h);
        skia_safe::png_encoder::encode(&pm, &mut out, &skia_safe::png_encoder::Options::default()).then_some(out)
    }
}
