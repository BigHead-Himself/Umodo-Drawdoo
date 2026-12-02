//! P: a picture from the clipboard. Picture files copied (Explorer) come as
//! their paths; a copied image comes as its pixels (PNG when the program put
//! one there, else a DIB), with where it came from when the clipboard says so:
//! the file it was copied from ("FileNameW"), or the image's address in a web
//! page ("HTML Format": the <img src>, else the page's SourceURL; or
//! "UniformResourceLocatorW").

use skia_safe::{AlphaType, ColorType, Data, EncodedImageFormat, ImageInfo, images};
use std::path::PathBuf;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::System::DataExchange as D;
use windows_sys::Win32::System::Memory as M;

pub enum Clip {
    /// Picture files copied.
    Files(Vec<PathBuf>),
    /// An image: PNG bytes, its size, where it came from (if the clipboard says).
    Image { png: Vec<u8>, w: u32, h: u32, source: Option<String> },
    /// An idex folder copied (it has an idex.json).
    Idex(PathBuf),
}

/// Empties the clipboard (objects copied in Drawdoo: Ctrl+V then pastes them, not an older image).
pub fn clear(owner: F::HWND) {
    unsafe {
        if D::OpenClipboard(owner) != 0 {
            D::EmptyClipboard();
            D::CloseClipboard();
        }
    }
}

const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const CF_DIBV5: u32 = 17;

/// Picture files are those a picture can be made of.
pub fn is_picture(p: &std::path::Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "ico" | "wbmp"))
}

fn format(name: &str) -> u32 {
    let w = crate::sys::wide(name);
    unsafe { D::RegisterClipboardFormatW(w.as_ptr()) }
}

/// The bytes of a clipboard format (the clipboard open).
unsafe fn bytes(fmt: u32) -> Option<Vec<u8>> {
    unsafe {
        if fmt == 0 || D::IsClipboardFormatAvailable(fmt) == 0 {
            return None;
        }
        let h = D::GetClipboardData(fmt);
        if h.is_null() {
            return None;
        }
        let size = M::GlobalSize(h as _);
        let p = M::GlobalLock(h as _) as *const u8;
        if p.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(p, size).to_vec();
        M::GlobalUnlock(h as _);
        Some(out)
    }
}

fn utf16(b: &[u8]) -> String {
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&w)
}

/// What the clipboard holds that can be a picture (None: nothing).
pub fn read(owner: F::HWND) -> Option<Clip> {
    unsafe {
        let mut opened = false;
        for _ in 0..10 {
            if D::OpenClipboard(owner) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            return None;
        }
        let out = read_open();
        D::CloseClipboard();
        out
    }
}

unsafe fn read_open() -> Option<Clip> {
    unsafe {
        // Files copied (Explorer): the picture files among them.
        if D::IsClipboardFormatAvailable(CF_HDROP) != 0 {
            let h = D::GetClipboardData(CF_HDROP);
            if !h.is_null() {
                let drop = h as windows_sys::Win32::UI::Shell::HDROP;
                let n = windows_sys::Win32::UI::Shell::DragQueryFileW(drop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
                let mut files = Vec::new();
                for i in 0..n {
                    let len = windows_sys::Win32::UI::Shell::DragQueryFileW(drop, i, std::ptr::null_mut(), 0) as usize;
                    let mut buf = vec![0u16; len + 1];
                    windows_sys::Win32::UI::Shell::DragQueryFileW(drop, i, buf.as_mut_ptr(), (len + 1) as u32);
                    let p = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
                    if p.is_dir() && p.join("idex.json").is_file() {
                        return Some(Clip::Idex(p));
                    }
                    if is_picture(&p) {
                        files.push(p);
                    }
                }
                if !files.is_empty() {
                    return Some(Clip::Files(files));
                }
            }
        }
        // Where a copied image came from, if the clipboard says.
        let source = bytes(format("FileNameW"))
            .map(|b| utf16(&b))
            .filter(|s| !s.is_empty())
            .or_else(|| bytes(format("HTML Format")).and_then(|b| html_source(&String::from_utf8_lossy(&b))))
            .or_else(|| bytes(format("UniformResourceLocatorW")).map(|b| utf16(&b)).filter(|s| !s.is_empty()));
        // The image: PNG if there is one (it keeps transparency), else the bitmap.
        if let Some(png) = bytes(format("PNG")) {
            if let Some(img) = images::deferred_from_encoded_data(Data::new_copy(&png), None) {
                return Some(Clip::Image { w: img.width() as u32, h: img.height() as u32, png, source });
            }
        }
        for fmt in [CF_DIBV5, CF_DIB] {
            if let Some(dib) = bytes(fmt) {
                if let Some((w, h, rgba)) = dib_to_rgba(&dib) {
                    if let Some(png) = encode_png(w, h, &rgba) {
                        return Some(Clip::Image { png, w, h, source });
                    }
                }
            }
        }
        None
    }
}

/// An image's address in copied web content: its <img src> (absolute), else the page's SourceURL.
fn html_source(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    if let Some(i) = lower.find("<img") {
        let rest = &html[i..];
        let rl = &lower[i..];
        if let Some(j) = rl.find("src=") {
            let after = &rest[j + 4..];
            let q = after.chars().next()?;
            let s = if q == '"' || q == '\'' { after[1..].split(q).next() } else { after.split([' ', '>']).next() };
            if let Some(s) = s.filter(|s| s.starts_with("http") || s.starts_with("file:")) {
                return Some(s.to_string());
            }
        }
    }
    html.lines().find_map(|l| l.strip_prefix("SourceURL:")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A DIB (32 or 24 bits a pixel) as RGBA rows, top first.
fn dib_to_rgba(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let u32_at = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let hsize = u32_at(0)? as usize;
    let w = u32_at(4)? as i32;
    let h = u32_at(8)? as i32;
    let bpp = u16::from_le_bytes([*b.get(14)?, *b.get(15)?]) as usize;
    let comp = u32_at(16)?;
    let used = u32_at(32).unwrap_or(0) as usize;
    if w <= 0 || h == 0 || !(bpp == 32 || bpp == 24) || !(comp == 0 || comp == 3) {
        return None;
    }
    let (w, top_down, hh) = (w as usize, h < 0, h.unsigned_abs() as usize);
    let masks = if comp == 3 && hsize == 40 { 12 } else { 0 };
    let start = hsize + masks + used * 4;
    let stride = (w * bpp).div_ceil(32) * 4;
    if b.len() < start + stride * hh {
        return None;
    }
    let mut out = vec![0u8; w * hh * 4];
    let mut any_alpha = false;
    for y in 0..hh {
        let src_row = if top_down { y } else { hh - 1 - y };
        let row = &b[start + src_row * stride..];
        for x in 0..w {
            let o = (y * w + x) * 4;
            if bpp == 32 {
                let px = &row[x * 4..x * 4 + 4];
                out[o..o + 4].copy_from_slice(&[px[2], px[1], px[0], px[3]]);
                any_alpha |= px[3] != 0;
            } else {
                let px = &row[x * 3..x * 3 + 3];
                out[o..o + 4].copy_from_slice(&[px[2], px[1], px[0], 255]);
            }
        }
    }
    if bpp == 32 && !any_alpha {
        // Bitmaps whose alpha is all 0 mean "opaque".
        for p in out.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    Some((w as u32, hh as u32, out))
}

/// RGBA rows as PNG bytes.
pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let info = ImageInfo::new((w as i32, h as i32), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let img = images::raster_from_data(&info, Data::new_copy(rgba), (w * 4) as usize)?;
    img.encode(None, EncodedImageFormat::PNG, None).map(|d| d.as_bytes().to_vec())
}

/// A picture file's size in pixels (decoding only its header where it can).
pub fn picture_size(p: &std::path::Path) -> Option<(u32, u32)> {
    let bytes = std::fs::read(p).ok()?;
    let img = images::deferred_from_encoded_data(Data::new_copy(&bytes), None)?;
    Some((img.width() as u32, img.height() as u32))
}
