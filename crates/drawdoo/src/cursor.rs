//! The pointer's looks while Drawdoo is on: the cross; four small rounded
//! triangles round a point (the plan: pointing up, down, left and right, a
//! square turned 45 degrees with an empty octagon in the middle, wide enough
//! to see the point under it), drawn with Skia, anti-aliased, as a real
//! cursor; the arrow over menus and panels.
//!
//! The drawing window (the veil, while Drawdoo is on) is under the pointer,
//! so it answers WM_SETCURSOR with the cursor chosen here.

use drawdoo_core::editor::CursorShape;
use skia_safe::{Color4f, Paint, PaintCap, PaintJoin, PaintStyle, PathBuilder, PathEffect, surfaces};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// The cursor the drawing window shows (0: its class cursor, the cross).
static CURRENT: AtomicIsize = AtomicIsize::new(0);

/// What the drawing window answers WM_SETCURSOR with.
pub fn current() -> W::HCURSOR {
    CURRENT.load(SeqCst) as W::HCURSOR
}

/// The four triangles, `n` pixels square (pixels premultiplied BGRA, rows of n).
pub fn point_pixels(scale: f64) -> (i32, Vec<u8>) {
    let n = (((32.0 * scale).round() as i32).max(20) + 1) & !1;
    let s = n as f32 / 32.0;
    let Some(mut surf) = surfaces::raster_n32_premul((n, n)) else { return (n, vec![0; (n * n * 4) as usize]) };
    let c = surf.canvas();
    c.clear(skia_safe::Color::TRANSPARENT);
    let mid = n as f32 / 2.0;
    // Half the square's diagonal, and how far each triangle reaches in from its corner.
    let (r, h) = (14.0 * s, 6.0 * s);
    let mut b = PathBuilder::new();
    for k in 0..4 {
        let (dx, dy) = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)][k];
        let (px, py) = (-dy, dx);
        let tip = (mid + dx * r, mid + dy * r);
        let base = (mid + dx * (r - h), mid + dy * (r - h));
        b.move_to(tip);
        b.line_to((base.0 + px * h, base.1 + py * h));
        b.line_to((base.0 - px * h, base.1 - py * h));
        b.close();
    }
    let path = b.detach();
    let round = PathEffect::corner_path(1.6 * s);
    let mut edge = Paint::new(Color4f::new(0.08, 0.08, 0.09, 0.92), None);
    edge.set_anti_alias(true);
    edge.set_style(PaintStyle::Stroke);
    edge.set_stroke_width(2.2 * s);
    edge.set_stroke_join(PaintJoin::Round);
    edge.set_stroke_cap(PaintCap::Round);
    edge.set_path_effect(round.clone());
    c.draw_path(&path, &edge);
    let mut fill = Paint::new(Color4f::new(0.99, 0.99, 0.99, 1.0), None);
    fill.set_anti_alias(true);
    fill.set_path_effect(round);
    c.draw_path(&path, &fill);
    let px = surf.peek_pixels().and_then(|p| p.bytes().map(|b| b.to_vec())).unwrap_or_else(|| vec![0; (n * n * 4) as usize]);
    (n, px)
}

/// The four triangles as a Windows cursor, its hot spot in the middle.
pub fn make_point_cursor(scale: f64) -> W::HCURSOR {
    let (n, mut px) = point_pixels(scale);
    // Icons and cursors take straight (not premultiplied) alpha.
    for q in px.chunks_exact_mut(4) {
        let a = q[3] as u32;
        if a > 0 && a < 255 {
            for ch in &mut q[..3] {
                *ch = ((*ch as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    unsafe {
        let mut info: G::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<G::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = n;
        info.bmiHeader.biHeight = -n;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = G::BI_RGB;
        let mut bits: *mut std::ffi::c_void = null_mut();
        let color = G::CreateDIBSection(null_mut(), &info, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() || bits.is_null() {
            return W::LoadCursorW(null_mut(), W::IDC_CROSS);
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
        // The mask is unused with an alpha channel, but must be there (all zero).
        let row = ((n + 15) / 16 * 2) as usize;
        let zeros = vec![0u8; row * n as usize];
        let mask = G::CreateBitmap(n, n, 1, 1, zeros.as_ptr() as *const _);
        let ii = W::ICONINFO { fIcon: 0, xHotspot: (n / 2) as u32, yHotspot: (n / 2) as u32, hbmMask: mask, hbmColor: color };
        let cur = W::CreateIconIndirect(&ii);
        G::DeleteObject(color);
        G::DeleteObject(mask);
        if cur.is_null() { W::LoadCursorW(null_mut(), W::IDC_CROSS) } else { cur as W::HCURSOR }
    }
}

/// A cursor that shows nothing (on a handle's tip or a tick, which grows instead).
pub fn make_blank_cursor() -> W::HCURSOR {
    unsafe {
        let n = 32;
        let row = ((n + 15) / 16 * 2) as usize;
        // AND mask all ones (keep the screen), XOR mask all zeros (add nothing).
        let and = vec![0xFFu8; row * n as usize];
        let xor = vec![0u8; row * n as usize];
        let cur = W::CreateCursor(null_mut(), 0, 0, n, n, and.as_ptr() as *const _, xor.as_ptr() as *const _);
        if cur.is_null() { W::LoadCursorW(null_mut(), W::IDC_CROSS) } else { cur }
    }
}

/// The cursors, the point one made for the screen's scale.
pub struct Cursors {
    cross: W::HCURSOR,
    arrow: W::HCURSOR,
    point: W::HCURSOR,
    blank: W::HCURSOR,
    point_scale: f64,
    shown: Option<CursorShape>,
}

impl Cursors {
    pub fn new() -> Cursors {
        unsafe { Cursors { cross: W::LoadCursorW(null_mut(), W::IDC_CROSS), arrow: W::LoadCursorW(null_mut(), W::IDC_ARROW), point: null_mut(), blank: make_blank_cursor(), point_scale: 0.0, shown: None } }
    }

    /// Shows `shape` (while the pointer is over our window), when it changed.
    pub fn show(&mut self, shape: CursorShape, scale: f64) {
        if shape == CursorShape::Point && (self.point.is_null() || (self.point_scale - scale).abs() > 1e-6) {
            if !self.point.is_null() {
                unsafe { W::DestroyCursor(self.point) };
            }
            self.point = make_point_cursor(scale);
            self.point_scale = scale;
            self.shown = None;
        }
        if self.shown == Some(shape) {
            return;
        }
        self.shown = Some(shape);
        let h = match shape {
            CursorShape::Cross => self.cross,
            CursorShape::Arrow => self.arrow,
            CursorShape::Point => self.point,
            CursorShape::Hidden => self.blank,
        };
        CURRENT.store(h as isize, SeqCst);
        unsafe { W::SetCursor(h) };
    }

    /// Off: the windows below show their own cursors again.
    pub fn reset(&mut self) {
        self.shown = None;
        CURRENT.store(0, SeqCst);
    }
}
