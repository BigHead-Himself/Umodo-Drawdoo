//! P: a picture from the clipboard. Picture files copied (Explorer) come as
//! their paths; a copied image comes as its pixels (PNG when the program put
//! one there, else a DIB), with where it came from when the clipboard says so:
//! the file it was copied from ("FileNameW"), or the image's address in a web
//! page ("HTML Format": the <img src>, else the page's SourceURL; or
//! "UniformResourceLocatorW").
//!
//! And to the clipboard (`set_image`, 2026-12-25): a snip as it is taken, a picture's "Copy image": as PNG and as a
//! bitmap for other programs, and as the Drawdoo object it is (its own format), so Ctrl+V in Drawdoo makes another one
//! like it. Whatever is copied anywhere next replaces all three.

use draw_core::file::Open;
use drawdoo_edit::model::{Doc, Object, Space};
use skia_safe::{AlphaType, ColorType, Data, EncodedImageFormat, ImageInfo, images};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::System::DataExchange as D;
use windows_sys::Win32::System::Memory as M;

pub enum Clip {
    /// Picture files copied.
    Files(Vec<PathBuf>),
    /// An image: PNG bytes, its size, where it came from (if the clipboard says).
    Image { png: Vec<u8>, w: u32, h: u32, source: Option<String> },
    /// An idek folder copied (it has a `_idek\id.json`).
    Idek(PathBuf),
    /// A picture Drawdoo put there: its object and its image file.
    Object { object: Box<Object>, file: PathBuf },
}

/// Drawdoo's own format: a drawdoo (`draw/1`, as in its files) with the object in it, whose picture says its whole path.
const OBJECT_FORMAT: &str = "Umodo Drawdoo";

/// The object as text, for the clipboard. `file`: its image.
pub fn text_of(o: &Object, file: &Path) -> String {
    let mut o = Object { parent: None, ..o.clone() };
    if let Some(p) = o.picture.as_mut() {
        p.file = file.display().to_string().replace('\\', "/");
    }
    let doc = Doc { objects: vec![o], ..Doc::new("clipboard".into(), 0, Space::default()) };
    Open::text_of(&doc, Path::new(""), |o| Some(drawdoo_edit::describe::looks(o, &doc)))
}

fn object_of(text: &str) -> Option<Clip> {
    let object = Open::read_text(text, "clipboard").ok()?.objects.into_iter().next()?;
    let file = PathBuf::from(object.picture.as_ref()?.file.replace('/', "\\"));
    file.is_file().then(|| Clip::Object { object: Box::new(object), file })
}

/// Opens the clipboard (another program may hold it for a moment: up to 0.2 s of tries).
fn open(owner: F::HWND) -> bool {
    for _ in 0..10 {
        if unsafe { D::OpenClipboard(owner) } != 0 {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

/// Bytes into a clipboard format (the clipboard open and emptied by us).
unsafe fn put(fmt: u32, data: &[u8]) -> bool {
    unsafe {
        let h = M::GlobalAlloc(M::GMEM_MOVEABLE, data.len());
        if h.is_null() {
            return false;
        }
        let p = M::GlobalLock(h) as *mut u8;
        if p.is_null() {
            F::GlobalFree(h);
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        M::GlobalUnlock(h);
        if D::SetClipboardData(fmt, h).is_null() {
            F::GlobalFree(h);
            return false;
        }
        true
    }
}

/// An image on the clipboard: PNG (it keeps transparency), a bitmap (24 bits, over white where it is see-through:
/// what every program can paste), and the Drawdoo object it is, for Drawdoo itself.
pub fn set_image(owner: F::HWND, w: u32, h: u32, rgba: &[u8], png: &[u8], own: &str) -> bool {
    let dib = rgba_to_dib(w, h, rgba);
    if !open(owner) {
        return false;
    }
    unsafe {
        D::EmptyClipboard();
        let ok = put(CF_DIB, &dib) & put(format("PNG"), png);
        put(format(OBJECT_FORMAT), own.as_bytes());
        D::CloseClipboard();
        ok
    }
}

/// Text on the clipboard (a colour: vkC0+C).
pub fn set_text(owner: F::HWND, s: &str) -> bool {
    let b: Vec<u8> = crate::sys::wide(s).iter().flat_map(|u| u.to_le_bytes()).collect();
    if !open(owner) {
        return false;
    }
    unsafe {
        D::EmptyClipboard();
        let ok = put(CF_UNICODETEXT, &b);
        D::CloseClipboard();
        ok
    }
}

/// RGBA rows (top first) as a CF_DIB: 24 bits a pixel, bottom first, see-through pixels over white.
fn rgba_to_dib(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let (wu, hu) = (w as usize, h as usize);
    let stride = (wu * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(40 + stride * hu);
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // BI_RGB
    out.extend(((stride * hu) as u32).to_le_bytes());
    out.extend([0u8; 16]);
    for y in (0..hu).rev() {
        let row = &rgba[y * wu * 4..(y + 1) * wu * 4];
        for px in row.chunks_exact(4) {
            let a = px[3] as u32;
            let over = |c: u8| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            out.extend([over(px[2]), over(px[1]), over(px[0])]);
        }
        out.resize(out.len() + stride - wu * 3, 0);
    }
    out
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
const CF_UNICODETEXT: u32 = 13;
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

/// The text on the clipboard.
pub fn text(owner: F::HWND) -> Option<String> {
    unsafe {
        if !open(owner) {
            return None;
        }
        let out = bytes(CF_UNICODETEXT).map(|b| utf16(&b));
        D::CloseClipboard();
        out
    }
}

/// What the clipboard holds that can be a picture (None: nothing).
pub fn read(owner: F::HWND) -> Option<Clip> {
    unsafe {
        if !open(owner) {
            return None;
        }
        let out = read_open();
        D::CloseClipboard();
        out
    }
}

unsafe fn read_open() -> Option<Clip> {
    unsafe {
        // A picture Drawdoo put there (as long as its image file is still there; else its image, below).
        let own = bytes(format(OBJECT_FORMAT)).and_then(|b| {
            let end = b.iter().rposition(|&c| c == b'}')?; // the memory block can be longer than what was put in it
            object_of(std::str::from_utf8(&b[..=end]).ok()?)
        });
        if own.is_some() {
            return own;
        }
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
                    if p.is_dir() && drawdoo_edit::store::is_idek(&p) {
                        return Some(Clip::Idek(p));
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

/// An image file's bytes as RGBA rows (top first, not premultiplied).
pub fn decode(file: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = images::deferred_from_encoded_data(Data::new_copy(file), None)?;
    let (w, h) = (img.width(), img.height());
    let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut out = vec![0u8; (w * h * 4) as usize];
    img.read_pixels(&info, &mut out, (w * 4) as usize, (0, 0), skia_safe::image::CachingHint::Disallow).then_some((w as u32, h as u32, out))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitmap_reads_back_as_it_was_and_see_through_becomes_white() {
        // 3 x 2: rows padded to 4 bytes, bottom first.
        let rgba: Vec<u8> = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 10, 20, 30, 255, 200, 100, 50, 255, 9, 9, 9, 0];
        let dib = rgba_to_dib(3, 2, &rgba);
        assert_eq!(dib.len(), 40 + 12 * 2);
        let (w, h, back) = dib_to_rgba(&dib).unwrap();
        assert_eq!((w, h), (3, 2));
        assert_eq!(&back[..20], &rgba[..20]);
        assert_eq!(&back[20..], &[255, 255, 255, 255]);
    }
}
