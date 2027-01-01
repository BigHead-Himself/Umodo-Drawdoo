//! Drawing with Skia: the objects (each stroke one path, the union of its
//! sample circles and the hulls between them, so a see-through stroke is not
//! darker where it crosses itself), the thin edge that keeps every colour
//! visible (dark at value 30 on light objects, light at 70 on dark ones, same
//! hue and saturation), the plan's point marks, insert dots, the popup bar,
//! batch circle, menus, colour panel, text fields and short notes; the two
//! artistic looks: glitch pixels (F5) and scribbles (F6, pencil strokes with a
//! paper grain tied to the screen).

use drawdoo_edit::editor::{ColorPanel, Editor, Geo, HSVA_MAX, Hint, Menu, PointState, PopupView, TextField};
use drawdoo_edit::geom::{self, Sample, V};
use drawdoo_edit::glitch::{self, Pix};
use drawdoo_edit::model::{Id, Object, PointExt};
use drawdoo_edit::scribble;
use drawdoo_edit::readout::ColorFormat;
use drawdoo_edit::tips::{How, MouseKey, Tip, TipKey};
use skia_safe::{BlendMode, Canvas, Color, Color4f, Data, Font, FontMgr, FontStyle, Image, ImageInfo, Paint, PaintJoin, PaintStyle, Path, PathBuilder, Point, RRect, Rect, SamplingOptions, TileMode, Typeface, font::Edging, gradient, images, shaders};
use std::collections::HashMap;

pub fn hsv(h: f64, s: f64, v: f64, a: f64) -> Color4f {
    let (h, s, v) = ((h.rem_euclid(360.0)) / 60.0, (s / 100.0).clamp(0.0, 1.0), (v / 100.0).clamp(0.0, 1.0));
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Color4f::new((r + m) as f32, (g + m) as f32, (b + m) as f32, (a / 100.0).clamp(0.0, 1.0) as f32)
}

/// The edge of the decisions: value 30 around objects of value 50 or more,
/// value 70 around darker ones; the same hue and saturation.
pub fn edge_of(c: [f64; 4]) -> [f64; 4] {
    [c[0], c[1], if c[2] >= 50.0 { 30.0 } else { 70.0 }, c[3]]
}

fn paint(c: Color4f) -> Paint {
    let mut p = Paint::new(c, None);
    p.set_anti_alias(true);
    p
}

fn pt(p: V) -> Point {
    Point::new(p.x as f32, p.y as f32)
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color4f {
    Color4f::new(r, g, b, a)
}

/// The stroke as one path (non-zero fill: the union). `grow` widens every sample (the edge).
pub fn stroke_path(samples: &[Sample], closed: bool, grow: f64) -> Path {
    let mut b = PathBuilder::new();
    let grown: Vec<Sample> = samples.iter().map(|s| Sample { w: s.w + 2.0 * grow, ..*s }).collect();
    for s in &grown {
        b.add_circle(pt(s.p), (s.w / 2.0) as f32, None);
    }
    for mut q in geom::hull_quads(&grown, closed) {
        if geom::signed_area(&q) < 0.0 {
            q.reverse();
        }
        let pts: Vec<Point> = q.iter().map(|&p| pt(p)).collect();
        b.add_polygon(&pts, true);
    }
    b.detach()
}

/// The arrow head's outline (its base curved in, its corners round); its edge is the same path
/// drawn wider (`edge_paint`).
fn head_path(h: &geom::Head) -> Path {
    let mut b = PathBuilder::new();
    let pts: Vec<Point> = h.outline().iter().map(|&p| pt(p)).collect();
    b.add_polygon(&pts, true);
    b.detach()
}

struct Cached {
    rev: u64,
    fill: Path,
    edge: Path,
    head: Option<Path>,
}

thread_local! {
    static FACE: Typeface = {
        let mgr = FontMgr::new();
        mgr.match_family_style("Segoe UI", FontStyle::normal()).or_else(|| mgr.legacy_make_typeface(None, FontStyle::normal())).expect("a font")
    };
    static BOLD: Typeface = {
        let mgr = FontMgr::new();
        mgr.match_family_style("Segoe UI", FontStyle::bold()).or_else(|| mgr.legacy_make_typeface(None, FontStyle::bold())).expect("a font")
    };
}

pub fn font(size: f32, bold: bool) -> Font {
    let tf = if bold { BOLD.with(|f| f.clone()) } else { FACE.with(|f| f.clone()) };
    let mut f = Font::from_typeface(tf, size);
    f.set_edging(Edging::AntiAlias);
    f.set_subpixel(true);
    f
}

fn text(c: &Canvas, s: &str, x: f32, y: f32, size: f32, col: Color4f, bold: bool) -> f32 {
    let f = font(size, bold);
    c.draw_str(s, (x, y), &f, &paint(col));
    f.measure_str(s, None).0
}

pub fn text_w(s: &str, size: f32, bold: bool) -> f32 {
    font(size, bold).measure_str(s, None).0
}

fn r4(r: [f64; 4]) -> Rect {
    Rect::from_xywh(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32)
}

const PANEL: Color4f = Color4f { r: 0.118, g: 0.122, b: 0.133, a: 0.97 };
const BORDER: Color4f = Color4f { r: 0.24, g: 0.25, b: 0.27, a: 1.0 };
const TEXT: Color4f = Color4f { r: 0.90, g: 0.90, b: 0.91, a: 1.0 };
const DIM: Color4f = Color4f { r: 0.55, g: 0.57, b: 0.60, a: 1.0 };
const ACCENT: Color4f = Color4f { r: 0.98, g: 0.92, b: 0.55, a: 1.0 };
const KEYBOX: Color4f = Color4f { r: 0.17, g: 0.18, b: 0.19, a: 1.0 };
const HOVER: Color4f = Color4f { r: 0.98, g: 0.92, b: 0.55, a: 0.14 };

fn panel(c: &Canvas, r: Rect, s: f32) {
    let mut shadow = paint(rgba(0.0, 0.0, 0.0, 0.45));
    shadow.set_mask_filter(skia_safe::MaskFilter::blur(skia_safe::BlurStyle::Normal, 6.0 * s, None));
    c.draw_rrect(RRect::new_rect_xy(r.with_offset((0.0, 2.0 * s)), 8.0 * s, 8.0 * s), &shadow);
    c.draw_rrect(RRect::new_rect_xy(r, 8.0 * s, 8.0 * s), &paint(PANEL));
    let mut b = paint(BORDER);
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(s);
    c.draw_rrect(RRect::new_rect_xy(r.with_inset((0.5 * s, 0.5 * s)), 8.0 * s, 8.0 * s), &b);
}

#[derive(Default)]
pub struct Renderer {
    /// The open idek's folder (pictures' files are relative to it).
    pub base: std::path::PathBuf,
    cache: HashMap<Id, Cached>,
    /// The glitch look's pixels per object, by (rev, scale).
    art: HashMap<Id, (u64, u64, Vec<Pix>)>,
    /// The scribbles look's strokes per object (outline, alpha), by (rev, scale).
    scrib: HashMap<Id, (u64, u64, Vec<(Path, f32)>)>,
}

/// A paper grain: 256 px square, its alpha 0.45 to 1 (fine noise over a soft 4 px one), tiling.
fn paper() -> Option<Image> {
    let n = 256usize;
    let hash = |x: usize, y: usize, salt: u64| -> f64 {
        let mut z = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ salt;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    let lat = 4usize;
    let m = n / lat;
    let lv = |i: usize, j: usize| hash(i % m, j % m, 7);
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f64 / lat as f64, y as f64 / lat as f64);
            let (i, j) = (fx.floor() as usize, fy.floor() as usize);
            let (sx, sy) = (smooth(fx - i as f64), smooth(fy - j as f64));
            let a = lv(i, j) + (lv(i + 1, j) - lv(i, j)) * sx;
            let b = lv(i, j + 1) + (lv(i + 1, j + 1) - lv(i, j + 1)) * sx;
            let grain = 0.55 * (a + (b - a) * sy) + 0.45 * hash(x, y, 3);
            let v = ((0.45 + 0.55 * grain).clamp(0.0, 1.0) * 255.0).round() as u8;
            let o = (y * n + x) * 4;
            px[o..o + 4].copy_from_slice(&[v, v, v, v]);
        }
    }
    images::raster_from_data(&ImageInfo::new_n32_premul((n as i32, n as i32), None), Data::new_copy(&px), n * 4)
}

thread_local! {
    static PAPER: Option<Image> = paper();
}

/// A pencil of this colour: its alpha times the paper grain, the grain tied to the screen (the
/// canvas's own coordinates are the desktop's), not to the object.
fn pencil(col: Color4f) -> Paint {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    let grain = PAPER.with(|img| img.as_ref().and_then(|i| i.to_shader((TileMode::Repeat, TileMode::Repeat), SamplingOptions::default(), None)));
    match grain {
        Some(g) => {
            p.set_shader(shaders::blend(BlendMode::DstIn, shaders::color(col.to_color()), g));
        }
        None => {
            p.set_color4f(col, None);
        }
    }
    p
}

fn scribble_paths(o: &Object, g: &Geo, scale: f64) -> Vec<(Path, f32)> {
    scribble::strokes(o, g, scale)
        .into_iter()
        .filter_map(|st| {
            let ol = st.outline();
            if ol.len() < 3 {
                return None;
            }
            let pts: Vec<Point> = ol.iter().map(|&p| pt(p)).collect();
            let mut b = PathBuilder::new();
            b.add_polygon(&pts, true);
            Some((b.detach(), st.alpha as f32))
        })
        .collect()
}

thread_local! {
    /// Pictures' images, by file (None: could not be read), kept while Drawdoo runs.
    static IMAGES: std::cell::RefCell<HashMap<std::path::PathBuf, Option<Image>>> = std::cell::RefCell::new(HashMap::new());
}

/// Blender's Hue/Saturation/Value node as a colour matrix: the hue turned by (h - 0.5) of a full turn,
/// the saturation and the value multiplied (None: unchanged).
fn hsv_filter(hsv: [f64; 3]) -> Option<skia_safe::ColorFilter> {
    if (hsv[0] - 0.5).abs() < 1e-6 && (hsv[1] - 1.0).abs() < 1e-6 && (hsv[2] - 1.0).abs() < 1e-6 {
        return None;
    }
    let a = ((hsv[0] - 0.5) * std::f64::consts::TAU) as f32;
    let (c, s) = (a.cos(), a.sin());
    let (lr, lg, lb) = (0.213f32, 0.715f32, 0.072f32);
    let hue = [
        [lr + c * (1.0 - lr) - s * lr, lg - c * lg - s * lg, lb - c * lb + s * (1.0 - lb)],
        [lr - c * lr + s * 0.143, lg + c * (1.0 - lg) + s * 0.140, lb - c * lb - s * 0.283],
        [lr - c * lr - s * (1.0 - lr), lg - c * lg + s * lg, lb + c * (1.0 - lb) + s * lb],
    ];
    let sat = hsv[1] as f32;
    let satm = [[lr * (1.0 - sat) + sat, lg * (1.0 - sat), lb * (1.0 - sat)], [lr * (1.0 - sat), lg * (1.0 - sat) + sat, lb * (1.0 - sat)], [lr * (1.0 - sat), lg * (1.0 - sat), lb * (1.0 - sat) + sat]];
    let val = hsv[2] as f32;
    let mut m = [[0f32; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = val * (0..3).map(|k| satm[i][k] * hue[k][j]).sum::<f32>();
        }
    }
    let arr = [m[0][0], m[0][1], m[0][2], 0.0, 0.0, m[1][0], m[1][1], m[1][2], 0.0, 0.0, m[2][0], m[2][1], m[2][2], 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    Some(skia_safe::color_filters::matrix_row_major(&arr, None))
}

/// A triangle fan with texture coordinates and no colours. Built with Skia's builder: `Vertices::new_copy`
/// asserts that the colours are as many as the positions (skia-safe 0.157), so an empty colour list there
/// panics, and the picture drawn that way ended the program.
fn textured_fan(pos: &[Point], tex: &[Point]) -> skia_safe::Vertices {
    let mut b = skia_safe::vertices::Builder::new(skia_safe::vertices::VertexMode::TriangleFan, pos.len(), 0, skia_safe::vertices::BuilderFlags::HAS_TEX_COORDS);
    b.positions().copy_from_slice(pos);
    if let Some(t) = b.tex_coords() {
        t.copy_from_slice(tex);
    }
    b.detach()
}

/// A picture's image on its rectangle (the image's top left on its first corner), clipped to its rounded
/// outline, its colours as its HSV says, at its opacity. A picture whose file cannot be read: a grey box
/// with a cross.
pub fn draw_picture(c: &Canvas, o: &Object, g: &Geo, base: &std::path::Path) {
    let Some(pic) = &o.picture else { return };
    if o.points.len() < 3 || g.samples.len() < 3 {
        return;
    }
    let file = base.join(pic.file.replace('/', "\\"));
    let img = IMAGES.with(|m| {
        m.borrow_mut()
            .entry(file.clone())
            .or_insert_with(|| std::fs::read(&file).ok().and_then(|b| images::deferred_from_encoded_data(Data::new_copy(&b), None)).and_then(|i| i.make_raster_image(None, None)))
            .clone()
    });
    let q: Vec<V> = o.points.iter().map(|p| p.p()).collect();
    let pts: Vec<Point> = g.samples.iter().map(|x| pt(x.p)).collect();
    let mut b = PathBuilder::new();
    b.add_polygon(&pts, true);
    let outline = b.detach();
    c.save();
    c.clip_path(&outline, None, true);
    match img {
        Some(img) => {
            let (iw, ih) = (img.width().max(1) as f64, img.height().max(1) as f64);
            let mut p = Paint::default();
            p.set_anti_alias(true);
            p.set_alpha_f((pic.opacity / 100.0).clamp(0.0, 1.0) as f32);
            if let Some(f) = hsv_filter(pic.hsv) {
                p.set_color_filter(f);
            }
            let sampling = SamplingOptions::new(skia_safe::FilterMode::Linear, skia_safe::MipmapMode::None);
            let n = q.len();
            match pic.mode {
                drawdoo_edit::model::PicMode::Clip if pic.tex.len() == n => {
                    // On its points: triangles from the centre to each side (moved points distort it).
                    let ctr = q.iter().fold(geom::v(0.0, 0.0), |a, x| a + *x) * (1.0 / n as f64);
                    let tc = pic.tex.iter().fold((0.0, 0.0), |a, t| (a.0 + t[0], a.1 + t[1]));
                    let mut pos = vec![pt(ctr)];
                    let mut tex = vec![Point::new((tc.0 / n as f64) as f32, (tc.1 / n as f64) as f32)];
                    for k in 0..=n {
                        pos.push(pt(q[k % n]));
                        let t = pic.tex[k % n];
                        tex.push(Point::new(t[0] as f32, t[1] as f32));
                    }
                    if let Some(sh) = img.to_shader((TileMode::Clamp, TileMode::Clamp), sampling, None) {
                        p.set_shader(sh);
                        c.draw_vertices(&textured_fan(&pos, &tex), BlendMode::Modulate, &p);
                    }
                }
                mode => {
                    // In place (Mirror, Edge; an older picture: its first, second and last corners).
                    let f = pic.frame.unwrap_or([[q[0].x, q[0].y], [q[1].x - q[0].x, q[1].y - q[0].y], [q[n - 1].x - q[0].x, q[n - 1].y - q[0].y]]);
                    let m = skia_safe::Matrix::new_all((f[1][0] / iw) as f32, (f[2][0] / ih) as f32, f[0][0] as f32, (f[1][1] / iw) as f32, (f[2][1] / ih) as f32, f[0][1] as f32, 0.0, 0.0, 1.0);
                    let tm = match mode {
                        drawdoo_edit::model::PicMode::Mirror => TileMode::Mirror,
                        drawdoo_edit::model::PicMode::Edge => TileMode::Clamp,
                        _ => TileMode::Decal,
                    };
                    if let Some(sh) = img.to_shader((tm, tm), sampling, &m) {
                        p.set_shader(sh);
                        c.draw_path(&outline, &p);
                    }
                }
            }
        }
        None => {
            c.draw_path(&outline, &paint(rgba(0.45, 0.45, 0.47, 0.6)));
            let mut x = paint(rgba(0.9, 0.3, 0.3, 0.8));
            x.set_style(PaintStyle::Stroke);
            x.set_stroke_width(2.0);
            c.draw_line(pt(q[0]), pt(q[2]), &x);
            c.draw_line(pt(q[1]), pt(q[3]), &x);
        }
    }
    c.restore();
}

/// The inside of a closed shape (its `fill`), under its stroke: the curve's own outline filled. The
/// artistic looks draw it too, under their pixels or pencil strokes.
pub fn draw_fill(c: &Canvas, o: &Object, g: &Geo) {
    let Some(f) = o.fill.filter(|f| f[3] > 0.0) else { return };
    if !o.is_closed_shape() || g.samples.len() < 3 {
        return;
    }
    let pts: Vec<Point> = g.samples.iter().map(|x| pt(x.p)).collect();
    let mut b = PathBuilder::new();
    b.add_polygon(&pts, true);
    c.draw_path(&b.detach(), &paint(hsv(f[0], f[1], f[2], f[3])));
}

/// The strokes of one object: a faint shadow under the firm ones (visible on any background), then
/// every stroke in the object's colour.
fn draw_scribbles(c: &Canvas, paths: &[(Path, f32)], col: [f64; 4], s: f64) {
    let a = (col[3] / 100.0).clamp(0.0, 1.0) as f32;
    let ink = pencil(hsv(col[0], col[1], col[2], 100.0));
    let e = edge_of(col);
    let shade = pencil(hsv(e[0], e[1], e[2], 100.0));
    c.save();
    c.translate(((0.8 * s) as f32, (0.8 * s) as f32));
    for (p, al) in paths {
        if *al > 0.55 {
            let mut sp = shade.clone();
            sp.set_alpha_f(al * a * 0.45);
            c.draw_path(p, &sp);
        }
    }
    c.restore();
    for (p, al) in paths {
        let mut ip = ink.clone();
        ip.set_alpha_f(al * a);
        c.draw_path(p, &ip);
    }
}

/// Room round the points over glitch pixels (the user's view only): each point's own size and 3 px
/// more, cleared back to the veil (`veil`: alpha 1, so clicks still come to Drawdoo) or nothing.
pub fn holes(c: &Canvas, pts: &[(V, f64)], s: f64, veil: bool) {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_blend_mode(BlendMode::Src);
    p.set_color(if veil { Color::from_argb(1, 0, 0, 0) } else { Color::TRANSPARENT });
    for &(q, d) in pts {
        c.draw_circle(pt(q), (d / 2.0 + 3.0 * s) as f32, &p);
    }
}

/// Flat boxes: those lined up with the screen crisp (no smoothing), turned ones smoothed.
pub fn draw_pixels(c: &Canvas, px: &[Pix]) {
    for p in px {
        let mut paint = Paint::new(hsv(p.color[0], p.color[1], p.color[2], p.color[3]), None);
        if p.angle == 0.0 {
            paint.set_anti_alias(false);
            c.draw_rect(Rect::from_xywh((p.x - p.w / 2.0) as f32, (p.y - p.h / 2.0) as f32, p.w as f32, p.h as f32), &paint);
        } else {
            paint.set_anti_alias(true);
            c.save();
            c.translate((p.x as f32, p.y as f32));
            c.rotate(p.angle.to_degrees() as f32, None);
            c.draw_rect(Rect::from_xywh((-p.w / 2.0) as f32, (-p.h / 2.0) as f32, p.w as f32, p.h as f32), &paint);
            c.restore();
        }
    }
}

/// How far the artistic mode's pixels may reach beyond an object's box (sprinkles, ghosts, streaks).
pub fn art_margin(s: f64) -> f64 {
    90.0 * s
}

impl Renderer {
    /// A renderer whose pictures' files are in `base` (the open idek).
    pub fn with_base(base: std::path::PathBuf) -> Renderer {
        Renderer { base, ..Renderer::default() }
    }

    /// Forgets the paths of objects that are gone.
    pub fn retain(&mut self, live: &[Id]) {
        self.cache.retain(|id, _| live.contains(id));
        self.art.retain(|id, _| live.contains(id));
        self.scrib.retain(|id, _| live.contains(id));
    }

    /// The object in the scribbles look (F6): pencil strokes.
    pub fn object_scribbles(&mut self, c: &Canvas, o: &Object, g: &Geo, rev: u64, scale: f64) {
        let e = self.scrib.entry(o.id).or_insert_with(|| (u64::MAX, 0, Vec::new()));
        if e.0 != rev || e.1 != scale.to_bits() {
            *e = (rev, scale.to_bits(), scribble_paths(o, g, scale));
        }
        draw_picture(c, o, g, &self.base);
        draw_fill(c, o, g);
        draw_scribbles(c, &e.2, o.color, scale);
    }

    /// A free-hand line while it is drawn (`Editor::preview`), in pencil.
    pub fn preview_scribbles(&self, c: &Canvas, o: &Object, g: &Geo, scale: f64) {
        draw_scribbles(c, &scribble_paths(o, g, scale), o.color, scale);
    }

    /// The object in the glitch look (F5): glitchy flat-colour pixels.
    pub fn object_art(&mut self, c: &Canvas, o: &Object, g: &Geo, rev: u64, scale: f64) {
        let e = self.art.entry(o.id).or_insert_with(|| (u64::MAX, 0, Vec::new()));
        if e.0 != rev || e.1 != scale.to_bits() {
            *e = (rev, scale.to_bits(), glitch::pixels(o, g, scale));
        }
        draw_picture(c, o, g, &self.base);
        draw_fill(c, o, g);
        draw_pixels(c, &e.2);
    }

    /// A free-hand line while it is drawn, as pixels.
    pub fn preview_art(&self, c: &Canvas, o: &Object, g: &Geo, scale: f64) {
        draw_pixels(c, &glitch::pixels(o, g, scale));
    }

    pub fn object(&mut self, c: &Canvas, o: &Object, g: &Geo, rev: u64, scale: f64) {
        let e = self.cache.entry(o.id).or_insert_with(|| Cached { rev: u64::MAX, fill: Path::new(), edge: Path::new(), head: None });
        if e.rev != rev {
            let closed = o.is_closed_shape();
            e.fill = stroke_path(&g.shaft, closed, 0.0);
            e.edge = stroke_path(&g.shaft, closed, 1.0 * scale);
            e.head = g.head.as_ref().map(head_path);
            e.rev = rev;
        }
        draw_picture(c, o, g, &self.base);
        draw_fill(c, o, g);
        let a = (o.color[3] / 100.0).clamp(0.0, 1.0);
        let opaque = |col: [f64; 4]| hsv(col[0], col[1], col[2], 100.0);
        let fill = paint(opaque(o.color));
        let edge = paint(opaque(edge_of(o.color)));
        let layer = a < 0.999;
        if layer {
            let b = g.bbox;
            let pad = 4.0 * scale;
            let bounds = Rect::from_ltrb((b[0] - pad) as f32, (b[1] - pad) as f32, (b[2] + pad) as f32, (b[3] + pad) as f32);
            c.save_layer_alpha_f(bounds, a as f32);
        }
        c.draw_path(&e.edge, &edge);
        if let Some(h) = &e.head {
            // The head's edge: its outline drawn 1 px wider all round, round at the corners.
            let mut he = edge.clone();
            he.set_style(PaintStyle::StrokeAndFill);
            he.set_stroke_width((2.0 * scale) as f32);
            he.set_stroke_join(PaintJoin::Round);
            c.draw_path(h, &he);
        }
        c.draw_path(&e.fill, &fill);
        if let Some(h) = &e.head {
            c.draw_path(h, &fill);
        }
        if layer {
            c.restore();
        }
    }

    /// A free-hand line while it is drawn, in the colour it will get.
    pub fn preview(&self, c: &Canvas, o: &Object, g: &Geo, scale: f64) {
        let e = edge_of(o.color);
        c.draw_path(&stroke_path(&g.samples, false, scale), &paint(hsv(e[0], e[1], e[2], 100.0)));
        c.draw_path(&stroke_path(&g.samples, false, 0.0), &paint(hsv(o.color[0], o.color[1], o.color[2], 100.0)));
    }
}

/// One point mark, `d` pixels wide: subtle grey (unselected, 6 to 12 px as
/// the pointer comes near), light grey (selected, 16 px), pale yellow (active,
/// 16 px), those two fully opaque, with a thin dark ring; `insert`: the pale
/// blue dot of an extremity whose insert zone the pointer is in.
pub fn mark(c: &Canvas, p: V, d: f64, state: PointState, insert: bool, s: f64) {
    let (fill, border, edge) = match state {
        PointState::Unselected => (rgba(0.62, 0.62, 0.62, 0.45), rgba(0.80, 0.80, 0.80, 0.75), rgba(0.30, 0.30, 0.30, 0.55)),
        PointState::Selected => (rgba(0.85, 0.85, 0.85, 1.0), rgba(0.97, 0.97, 0.97, 1.0), rgba(0.30, 0.30, 0.30, 1.0)),
        PointState::Active => (rgba(0.98, 0.92, 0.55, 1.0), rgba(1.0, 0.97, 0.75, 1.0), rgba(0.30, 0.28, 0.17, 1.0)),
    };
    let r = (d / 2.0) as f32;
    if state == PointState::Unselected {
        // Readable on any background, like a cursor's black-and-white edge, yet see-through: a dark outer
        // ring, a light inner one, a faint fill.
        let s32 = s as f32;
        let mut dark = paint(rgba(0.02, 0.02, 0.03, 0.62));
        dark.set_style(PaintStyle::Stroke);
        dark.set_stroke_width(1.6 * s32);
        c.draw_circle(pt(p), r + 0.3 * s32, &dark);
        c.draw_circle(pt(p), (r - 1.2 * s32).max(0.5), &paint(rgba(0.80, 0.80, 0.82, 0.30)));
        let mut light = paint(rgba(0.98, 0.98, 1.0, 0.82));
        light.set_style(PaintStyle::Stroke);
        light.set_stroke_width(1.3 * s32);
        c.draw_circle(pt(p), (r - 1.0 * s32).max(0.6), &light);
        let _ = (fill, border, edge);
        if insert {
            dot(c, p, rgba(0.62, 0.80, 1.0, 1.0), 2.8 * s);
        }
        return;
    }
    let mut ring = paint(edge);
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(1.2 * s as f32);
    c.draw_circle(pt(p), r + 0.8 * s as f32, &ring);
    c.draw_circle(pt(p), r, &paint(fill));
    let mut b = paint(border);
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(s as f32);
    c.draw_circle(pt(p), r - 0.5 * s as f32, &b);
    if insert {
        dot(c, p, rgba(0.62, 0.80, 1.0, 1.0), 2.8 * s);
    }
}

fn dot(c: &Canvas, p: V, col: Color4f, r: f64) {
    c.draw_circle(pt(p), (r + r * 0.45) as f32, &paint(rgba(0.12, 0.14, 0.18, 0.85)));
    c.draw_circle(pt(p), r as f32, &paint(col));
}

/// The points of one object: the selected ones always, the others when
/// `near` (they show only near the pointer, growing as it comes closer).
pub fn marks(c: &Canvas, o: &Object, ed: &Editor, near: bool, s: f64) {
    let ext = match ed.hint {
        Some(Hint::Extremity(at)) => Some(at),
        _ => None,
    };
    // Unselected first, so the selected and active ones sit on top.
    for pass in 0..2 {
        for (i, p) in o.points.iter().enumerate() {
            let st = ed.point_state(p.id);
            if (st == PointState::Unselected) != (pass == 0) || (st == PointState::Unselected && !near) {
                continue;
            }
            let d = ed.mark_size(o, i);
            if d > 0.0 {
                mark(c, p.p(), d, st, ext.is_some_and(|e| e.dist(p.p()) < 0.5), s);
                handles_ring(c, p.p(), d, p.handles.is_some(), s);
            }
        }
    }
}

/// The unselected points near the pointer (of objects not drawn with `marks(.., near)`).
pub fn near_marks(c: &Canvas, near: &[(Id, V, f64)], ed: &Editor, s: f64) {
    let ext = match ed.hint {
        Some(Hint::Extremity(at)) => Some(at),
        _ => None,
    };
    for &(id, p, d) in near {
        mark(c, p, d, PointState::Unselected, ext.is_some_and(|e| e.dist(p) < 0.5), s);
        handles_ring(c, p, d, ed.pinned(id), s);
    }
}

const PALE_PURPLE: (f32, f32, f32) = (0.80, 0.72, 1.0);
const PALE_ORANGE: (f32, f32, f32) = (1.0, 0.76, 0.50);

/// A ring round a point mark `d` wide: pale orange, its handles are set by hand; pale purple, automatic.
pub fn handles_ring(c: &Canvas, p: V, d: f64, pinned: bool, s: f64) {
    let (r, g, b) = if pinned { PALE_ORANGE } else { PALE_PURPLE };
    let mut ring = paint(rgba(r, g, b, if pinned { 0.95 } else { 0.80 }));
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(1.6 * s as f32);
    c.draw_circle(pt(p), (d / 2.0 + 1.8 * s) as f32, &ring);
}

/// Handles (`Editor::grips`: from the point to the tip) and ticks (short strokes across the curve where a
/// rounded corner's would-be points are): automatic handles and even ticks pale purple, hand-set handles
/// and free ticks pale orange; selected ones bigger; the one under the pointer bigger still and brighter.
pub fn grips(c: &Canvas, g: &drawdoo_edit::editor::Grips, s: f64) {
    let col = |purple: bool, hot: bool| {
        let (r, g, b) = if purple { PALE_PURPLE } else { PALE_ORANGE };
        if hot {
            let up = |x: f32| x + (1.0 - x) * 0.55;
            rgba(up(r), up(g), up(b), 1.0)
        } else {
            rgba(r, g, b, 0.95)
        }
    };
    let dark = rgba(0.04, 0.04, 0.06, 0.65);
    let line = |a: V, b: V, col: Color4f, w: f64| {
        let mut p = paint(col);
        p.set_style(PaintStyle::Stroke);
        p.set_stroke_width(w as f32);
        c.draw_line(pt(a), pt(b), &p);
    };
    for &(from, tip, auto, sel, hot) in &g.handles {
        line(from, tip, dark, if hot { 3.4 } else { 2.8 } * s);
        line(from, tip, col(auto, hot), if hot { 1.8 } else { 1.3 } * s);
        let r = if hot { 6.2 } else if sel { 4.6 } else { 3.4 } * s;
        c.draw_circle(pt(tip), (r + 1.2 * s) as f32, &paint(dark));
        c.draw_circle(pt(tip), r as f32, &paint(col(auto, hot)));
    }
    for &(at, dir, even, sel, hot) in &g.ticks {
        let n = geom::v(-dir.y, dir.x) * (if hot { 12.0 } else if sel { 9.0 } else { 7.0 } * s);
        line(at - n, at + n, dark, if hot { 6.0 } else if sel { 4.8 } else { 3.6 } * s);
        line(at - n, at + n, col(even, hot), if hot { 3.8 } else if sel { 2.8 } else { 1.7 } * s);
    }
}

/// Where `grips` draws (for the editing layer's changed area).
pub fn grips_rect(g: &drawdoo_edit::editor::Grips, s: f64) -> Option<[f64; 4]> {
    let m = 16.0 * s;
    let mut r: Option<[f64; 4]> = None;
    let mut add = |p: V| {
        let b = [p.x - m, p.y - m, p.x + m, p.y + m];
        r = Some(match r {
            None => b,
            Some(a) => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
        });
    };
    for &(from, tip, ..) in &g.handles {
        add(from);
        add(tip);
    }
    for &(at, ..) in &g.ticks {
        add(at);
    }
    r
}

/// How far a box must move to be on the screen `bounds` (a margin of `m` kept).
fn onto(r: [f64; 4], bounds: [f64; 4], m: f64) -> (f64, f64) {
    let shift = |lo: f64, hi: f64, blo: f64, bhi: f64| {
        if hi - lo > bhi - blo - 2.0 * m {
            blo + m - lo
        } else if lo < blo + m {
            blo + m - lo
        } else if hi > bhi - m {
            bhi - m - hi
        } else {
            0.0
        }
    };
    (shift(r[0], r[2], bounds[0], bounds[2]), shift(r[1], r[3], bounds[1], bounds[3]))
}

/// Where an object's name goes when it is shown (Space+N): centred above its
/// highest point (between them when several are as high, as a rectangle's
/// top corners), clear of the stroke, kept on the screen `bounds` when the
/// object goes off it. Left, top, right, bottom of the label.
pub fn name_rect(o: &Object, g: &Geo, s: f64, bounds: [f64; 4]) -> Option<[f64; 4]> {
    let r = name_rect_free(o, g, s)?;
    let (dx, dy) = onto(r, bounds, 2.0 * s);
    Some([r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy])
}

fn name_rect_free(o: &Object, g: &Geo, s: f64) -> Option<[f64; 4]> {
    if o.points.is_empty() {
        return None;
    }
    let top_y = o.points.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    let (lo, hi) = o.points.iter().filter(|p| p.y <= top_y + 1.0).fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let cx = (lo + hi) / 2.0;
    let size = 13.0 * s as f32;
    let w = text_w(&o.name, size, true) as f64 + 12.0 * s;
    // The stroke may rise above its points (a curve bulging up): stay above it under the label.
    let stroke_top = g.samples.iter().filter(|x| (x.p.x - cx).abs() <= w / 2.0 + x.w).map(|x| x.p.y - x.w / 2.0).fold(top_y, f64::min);
    let h = 20.0 * s;
    let bottom = stroke_top - 6.0 * s;
    Some([cx - w / 2.0, bottom - h, cx + w / 2.0, bottom])
}

/// The object's name above it, in the drawing: the text in the object's
/// colour on a rounded box of the same hue and saturation, 80 % opaque, its
/// value 40 away from the text's.
pub fn name_label(c: &Canvas, o: &Object, g: &Geo, s: f64, bounds: [f64; 4]) {
    let Some(r) = name_rect(o, g, s, bounds) else { return };
    label_box(c, o.color, r, &[o.name.clone()], s);
}

/// A label in an object's colour on a rounded box of the same hue and saturation, 80 % opaque, its value
/// 40 away from the text's: a name, or a comment's lines.
fn label_box(c: &Canvas, col: [f64; 4], r: [f64; 4], lines: &[String], s: f64) {
    let box_v = if col[2] >= 50.0 { col[2] - 40.0 } else { col[2] + 40.0 };
    let rect = Rect::from_ltrb(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32);
    c.draw_round_rect(rect, 5.0 * s as f32, 5.0 * s as f32, &paint(hsv(col[0], col[1], box_v, 80.0)));
    let size = 13.0 * s as f32;
    for (k, l) in lines.iter().enumerate() {
        let w = text_w(l, size, true);
        let y = rect.top + 14.5 * s as f32 + k as f32 * LABEL_LINE * s as f32;
        text(c, l, rect.center_x() - w / 2.0, y, size, hsv(col[0], col[1], col[2], 100.0), true);
    }
}

/// A label's lines are this far apart (full-HD pixels).
const LABEL_LINE: f32 = 16.0;

/// Where an object's comments go (Tab+C): stacked below its lowest point (centred under it, between them
/// when several are as low), clear of the stroke; at most three, then a box "..." for the rest; kept on the
/// screen `bounds` when the object goes off it. Each box and its lines.
pub fn comment_boxes(o: &Object, g: &Geo, s: f64, bounds: [f64; 4]) -> Vec<([f64; 4], Vec<String>)> {
    if o.points.is_empty() || o.comments.is_empty() {
        return Vec::new();
    }
    let bot_y = o.points.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    let (lo, hi) = o.points.iter().filter(|p| p.y >= bot_y - 1.0).fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let cx = (lo + hi) / 2.0;
    let size = 13.0 * s as f32;
    let mut texts: Vec<Vec<String>> = o
        .comments
        .iter()
        .take(3)
        .map(|c| {
            let l: Vec<String> = c.lines().map(|l| l.to_string()).collect();
            if l.is_empty() { vec![String::new()] } else { l }
        })
        .collect();
    if o.comments.len() > 3 {
        texts.push(vec!["...".to_string()]);
    }
    let widths: Vec<f64> = texts.iter().map(|t| t.iter().map(|l| text_w(l, size, true) as f64).fold(0.0, f64::max) + 12.0 * s).collect();
    let widest = widths.iter().copied().fold(0.0, f64::max);
    // The stroke may sink below its points (a curve bulging down): stay below it under the labels.
    let stroke_bot = g.samples.iter().filter(|x| (x.p.x - cx).abs() <= widest / 2.0 + x.w).map(|x| x.p.y + x.w / 2.0).fold(bot_y, f64::max);
    let mut top = stroke_bot + 6.0 * s;
    let mut out = Vec::new();
    for (t, w) in texts.into_iter().zip(widths) {
        let h = 20.0 * s + LABEL_LINE as f64 * s * (t.len() as f64 - 1.0);
        out.push(([cx - w / 2.0, top, cx + w / 2.0, top + h], t));
        top += h + 4.0 * s;
    }
    let block = out.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, (r, _)| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])]);
    let (dx, dy) = onto(block, bounds, 2.0 * s);
    for (r, _) in &mut out {
        *r = [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy];
    }
    out
}

/// Where `comment_labels` draws (left, top, right, bottom), if anywhere.
pub fn comments_rect(o: &Object, g: &Geo, s: f64, bounds: [f64; 4]) -> Option<[f64; 4]> {
    let b = comment_boxes(o, g, s, bounds);
    if b.is_empty() {
        return None;
    }
    Some(b.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, (r, _)| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])]))
}

/// An object's comments below it (Tab+C), in the names' looks.
pub fn comment_labels(c: &Canvas, o: &Object, g: &Geo, s: f64, bounds: [f64; 4]) {
    for (r, lines) in comment_boxes(o, g, s, bounds) {
        label_box(c, o.color, r, &lines, s);
    }
}

/// One laid-out line of the cheat sheet (`y` from the top of its content).
pub struct CheatLine {
    pub key: String,
    pub text: String,
    pub header: bool,
    pub y: f32,
}

pub struct CheatLayout {
    pub rect: [f64; 4],
    pub lines: Vec<CheatLine>,
    pub key_w: f32,
    pub max_scroll: f64,
}

const CHEAT_SIZE: f32 = 12.5;
const CHEAT_LINE: f32 = 16.0;

/// Breaks `t` into lines no wider than `w`.
fn wrap(t: &str, size: f32, w: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in t.split(' ') {
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && text_w(&next, size, false) > w {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The cheat sheet's box (centred a quarter of the way in from the left or
/// right of the screen's work area, whichever side has less drawing, and
/// vertically centred, growing up and down with its content) and its lines;
/// it scrolls when the work area is not tall enough.
pub fn cheat_layout(entries: &[(&str, &str)], screen: [f64; 4], right: bool, s: f64) -> CheatLayout {
    let s32 = s as f32;
    let size = CHEAT_SIZE * s32;
    let lh = CHEAT_LINE * s32;
    let w = (540.0 * s32).min((screen[2] - screen[0]) as f32 * 0.46);
    let pad = 14.0 * s32;
    let key_w = entries.iter().filter(|(k, _)| !k.is_empty() && *k != "#").map(|(k, _)| text_w(k, size, true)).fold(0.0, f32::max).min(w * 0.45) + 12.0 * s32;
    let mut lines = Vec::new();
    let mut y = 0.0f32;
    for (k, t) in entries {
        if *k == "#" {
            if y > 0.0 {
                y += 0.45 * lh;
            }
            lines.push(CheatLine { key: String::new(), text: t.to_string(), header: true, y });
            y += lh * 1.1;
            continue;
        }
        // Lines without a key (the basics) take the whole width.
        let (tw, indent) = if k.is_empty() { (w - 2.0 * pad, false) } else { (w - 2.0 * pad - key_w, true) };
        for (i, part) in wrap(t, size, tw).into_iter().enumerate() {
            let key = if i == 0 && indent { k.to_string() } else if indent { " ".to_string() } else { String::new() };
            lines.push(CheatLine { key, text: part, header: false, y });
            y += lh;
        }
    }
    let content_h = y;
    let title_h = 30.0 * s32;
    let avail = (screen[3] - screen[1]) as f32 - 24.0 * s32;
    let want = content_h + 2.0 * pad + title_h;
    let h = want.min(avail);
    let sw = (screen[2] - screen[0]) as f32;
    let x = screen[0] as f32 + sw * if right { 0.75 } else { 0.25 } - w / 2.0;
    let cy = ((screen[1] + screen[3]) / 2.0) as f32;
    let top = cy - h / 2.0;
    CheatLayout { rect: [x as f64, top as f64, w as f64, h as f64], lines, key_w, max_scroll: (want - h).max(0.0) as f64 }
}

/// The cheat sheet (CapsLock): a see-through rounded box of keys and what they do.
pub fn cheat_sheet(c: &Canvas, l: &CheatLayout, scroll: f64, s: f64) {
    let s32 = s as f32;
    let r = r4(l.rect);
    let rr = RRect::new_rect_xy(r, 12.0 * s32, 12.0 * s32);
    c.draw_rrect(rr, &paint(rgba(0.08, 0.085, 0.095, 0.80)));
    let mut b = paint(rgba(0.35, 0.36, 0.39, 0.9));
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(s32);
    c.draw_rrect(rr, &b);
    let pad = 14.0 * s32;
    let size = CHEAT_SIZE * s32;
    text(c, "Drawdoo keys", r.left + pad, r.top + pad + 12.0 * s32, 14.0 * s32, TEXT, true);
    let hint = "CapsLock hides this";
    let hw = text_w(hint, 11.0 * s32, false);
    text(c, hint, r.right - pad - hw, r.top + pad + 11.0 * s32, 11.0 * s32, DIM, false);
    let body_top = r.top + pad + 30.0 * s32;
    c.save();
    c.clip_rect(Rect::from_ltrb(r.left, body_top - 4.0 * s32, r.right, r.bottom - 6.0 * s32), None, true);
    let off = body_top - scroll as f32;
    for line in &l.lines {
        let y = off + line.y + size;
        if y < body_top - 20.0 * s32 || y > r.bottom + 20.0 * s32 {
            continue;
        }
        if line.header {
            text(c, &line.text, r.left + pad, y + 2.0 * s32, 13.0 * s32, ACCENT, true);
            continue;
        }
        if line.key.is_empty() {
            text(c, &line.text, r.left + pad, y, size, rgba(0.72, 0.74, 0.77, 1.0), false);
        } else {
            text(c, line.key.trim(), r.left + pad, y, size, TEXT, true);
            text(c, &line.text, r.left + pad + l.key_w, y, size, rgba(0.80, 0.81, 0.83, 1.0), false);
        }
    }
    c.restore();
    if l.max_scroll > 0.0 {
        // The scroll bar.
        let track_h = r.bottom - body_top - 10.0 * s32;
        let frac = (r.height() / (r.height() + l.max_scroll as f32)).clamp(0.1, 1.0);
        let th = track_h * frac;
        let ty = body_top + (track_h - th) * (scroll / l.max_scroll) as f32;
        c.draw_round_rect(Rect::from_xywh(r.right - 7.0 * s32, ty, 4.0 * s32, th), 2.0 * s32, 2.0 * s32, &paint(rgba(0.8, 0.8, 0.82, 0.55)));
    }
}

pub fn hint(c: &Canvas, h: Hint, s: f64) {
    match h {
        Hint::Extremity(at) => dot(c, at, rgba(0.62, 0.80, 1.0, 1.0), 2.8 * s),
        Hint::Curve(at) => dot(c, at, rgba(0.62, 0.95, 0.66, 1.0), 3.5 * s),
    }
}

pub fn batch(c: &Canvas, centre: V, r: f64, under: &[V], s: f64) {
    c.draw_circle(pt(centre), r as f32, &paint(rgba(0.62, 0.80, 1.0, 0.12)));
    let mut ring = paint(rgba(0.62, 0.80, 1.0, 0.75));
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(1.5 * s as f32);
    c.draw_circle(pt(centre), r as f32, &ring);
    for &p in under {
        dot(c, p, rgba(0.45, 0.70, 1.0, 1.0), 2.5 * s);
    }
}

pub fn batch_rect(centre: V, r: f64, s: f64) -> [f64; 4] {
    let r = r + 3.0 * s;
    [centre.x - r, centre.y - r, centre.x + r, centre.y + r]
}

/// The popup scroll bar: 300 px across the pointer, the value on top, a
/// circle where the pointer is; with several values, a small mark for each.
pub fn popup(c: &Canvas, p: &PopupView, s: f64) {
    let s32 = s as f32;
    let (x, top, h) = (p.x as f32, p.top as f32, p.h as f32);
    let bar = Rect::from_xywh(x - 5.0 * s32, top, 10.0 * s32, h);
    c.draw_round_rect(bar, 5.0 * s32, 5.0 * s32, &paint(rgba(0.12, 0.12, 0.13, 0.55)));
    c.draw_round_rect(bar.with_inset((1.5 * s32, 1.5 * s32)), 4.0 * s32, 4.0 * s32, &paint(rgba(0.85, 0.85, 0.85, 0.35)));
    let y_of = |f: f64| top + h * (1.0 - f as f32);
    for &m in &p.marks {
        c.draw_circle((x, y_of(m)), 3.2 * s32, &paint(rgba(0.95, 0.95, 0.95, 0.95)));
    }
    let lw = text_w(&p.label, 15.0 * s32, true);
    let tw = text_w(&p.title, 11.0 * s32, false);
    let w = lw.max(tw) + 16.0 * s32;
    let label_box = Rect::from_xywh(x - w / 2.0, top - 46.0 * s32, w, 40.0 * s32);
    c.draw_round_rect(label_box, 6.0 * s32, 6.0 * s32, &paint(PANEL));
    text(c, &p.title, x - tw / 2.0, top - 32.0 * s32, 11.0 * s32, DIM, false);
    text(c, &p.label, x - lw / 2.0, top - 13.0 * s32, 15.0 * s32, TEXT, true);
    let py = y_of(p.pointer);
    c.draw_circle((x, py), 8.0 * s32, &paint(rgba(0.12, 0.12, 0.13, 0.9)));
    c.draw_circle((x, py), 6.5 * s32, &paint(rgba(0.97, 0.97, 0.97, 1.0)));
}

pub fn popup_rect(p: &PopupView, s: f64) -> [f64; 4] {
    let half = 90.0 * s;
    [p.x - half, p.top - 52.0 * s, p.x + half, p.top + p.h + 12.0 * s]
}

pub fn menu(c: &Canvas, m: &Menu, cursor: V, screen: [f64; 4], s: f64) {
    let s32 = s as f32;
    let r = r4(m.rect);
    panel(c, r, s32);
    text(c, &m.title, r.left + 14.0 * s32, r.top + 23.0 * s32, 14.0 * s32, TEXT, true);
    if let Some(it) = m.items.iter().find(|it| !it.tip.is_empty() && hovering(it.rect, cursor)) {
        menu_tip(c, m, it, screen, s);
    }
    for it in &m.items {
        let row = r4(it.rect);
        // Sections (F6's menu): each level indented; a section's title small and dim, with a rule after it.
        let indent = (drawdoo_edit::editor::MENU_INDENT * it.level as f64) as f32 * s32;
        if it.header {
            // (A section at the top level: no further left than the menu's title.)
            let x = (row.left + 8.0 * s32 + indent - drawdoo_edit::editor::MENU_INDENT as f32 * s32 * 0.5).max(row.left + 10.0 * s32);
            let col = if it.enabled { ACCENT } else { DIM };
            text(c, &it.label, x, row.bottom - 6.5 * s32, 12.0 * s32, col, true);
            let tw = text_w(&it.label, 12.0 * s32, true);
            let mut rule = paint(if it.enabled { rgba(0.55, 0.57, 0.62, 0.35) } else { rgba(0.55, 0.57, 0.62, 0.18) });
            rule.set_style(PaintStyle::Stroke);
            rule.set_stroke_width(1.0 * s32);
            let y = row.bottom - 10.5 * s32;
            c.draw_line((x + tw + 8.0 * s32, y), (row.right - 8.0 * s32, y), &rule);
            continue;
        }
        let row = Rect::from_ltrb(row.left + indent, row.top, row.right, row.bottom);
        let hover = cursor.x >= it.rect[0] && cursor.x < it.rect[0] + it.rect[2] && cursor.y >= it.rect[1] && cursor.y < it.rect[1] + it.rect[3];
        if hover && it.enabled {
            c.draw_round_rect(row, 5.0 * s32, 5.0 * s32, &paint(HOVER));
        }
        let kb = Rect::from_xywh(row.left + 6.0 * s32, row.top + 4.0 * s32, row.height() - 8.0 * s32, row.height() - 8.0 * s32);
        c.draw_round_rect(kb, 3.0 * s32, 3.0 * s32, &paint(KEYBOX));
        let k = it.key.to_ascii_uppercase().to_string();
        let kw = text_w(&k, 13.0 * s32, true);
        text(c, &k, kb.center_x() - kw / 2.0, kb.bottom - 5.5 * s32, 13.0 * s32, if it.enabled { ACCENT } else { DIM }, true);
        text(c, &it.label, kb.right + 9.0 * s32, row.bottom - 8.5 * s32, 13.5 * s32, if it.enabled { TEXT } else { DIM }, false);
    }
}

fn padlock(c: &Canvas, r: Rect, locked: bool, s: f32) {
    let col = if locked { ACCENT } else { DIM };
    let body = Rect::from_xywh(r.left + 4.0 * s, r.top + r.height() * 0.45, r.width() - 8.0 * s, r.height() * 0.45);
    c.draw_round_rect(body, 2.0 * s, 2.0 * s, &paint(col));
    let mut sh = paint(col);
    sh.set_style(PaintStyle::Stroke);
    sh.set_stroke_width(2.0 * s);
    let w = body.width() * 0.62;
    let arc = Rect::from_xywh(body.center_x() - w / 2.0 + if locked { 0.0 } else { 4.0 * s }, r.top + 3.0 * s, w, r.height() * 0.6);
    c.draw_arc(arc, 180.0, 180.0, false, &sh);
    let x0 = arc.left;
    let x1 = arc.right;
    let ym = arc.center_y();
    c.draw_line((x1, ym), (x1, body.top), &sh);
    if locked {
        c.draw_line((x0, ym), (x0, body.top), &sh);
    }
}

fn hovering(r: [f64; 4], p: V) -> bool {
    p.x >= r[0] && p.x < r[0] + r[2] && p.y >= r[1] && p.y < r[1] + r[3]
}

/// A small grey and white checkerboard (under see-through colours).
fn checker(c: &Canvas, r: Rect, s: f32) {
    c.save();
    c.clip_rrect(RRect::new_rect_xy(r, 4.0 * s, 4.0 * s), None, true);
    c.draw_rect(r, &paint(rgba(0.85, 0.85, 0.86, 1.0)));
    let k = 5.0 * s;
    let dark = paint(rgba(0.55, 0.55, 0.57, 1.0));
    let mut y = r.top;
    let mut row = 0;
    while y < r.bottom {
        let mut x = r.left + if row % 2 == 0 { 0.0 } else { k };
        while x < r.right {
            c.draw_rect(Rect::from_xywh(x, y, k, k), &dark);
            x += 2.0 * k;
        }
        y += k;
        row += 1;
    }
    c.restore();
}

fn swatch(c: &Canvas, r: Rect, col: [f64; 4], s: f32) {
    checker(c, r, s);
    c.draw_round_rect(r, 4.0 * s, 4.0 * s, &paint(hsv(col[0], col[1], col[2], col[3])));
    let mut ring = paint(BORDER);
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(s);
    c.draw_round_rect(r, 4.0 * s, 4.0 * s, &ring);
}

/// The eyedropper's button: a pipette.
fn eyedropper(c: &Canvas, r: Rect, hover: bool, s: f32) {
    c.draw_round_rect(r, 5.0 * s, 5.0 * s, &paint(if hover { rgba(0.30, 0.31, 0.33, 1.0) } else { rgba(0.22, 0.23, 0.25, 1.0) }));
    let (x0, y0) = (r.left + 0.28 * r.width(), r.bottom - 0.25 * r.height());
    let (x1, y1) = (r.right - 0.32 * r.width(), r.top + 0.36 * r.height());
    let mut line = paint(TEXT);
    line.set_style(PaintStyle::Stroke);
    line.set_stroke_width(2.2 * s);
    line.set_stroke_cap(skia_safe::PaintCap::Round);
    c.draw_line((x0, y0), (x1, y1), &line);
    c.draw_circle((x1 + 2.6 * s, y1 - 2.6 * s), 3.6 * s, &paint(TEXT));
    c.draw_circle((x0 - 0.6 * s, y0 + 0.6 * s), 1.4 * s, &paint(ACCENT));
}

pub fn color_panel(c: &Canvas, p: &ColorPanel, cursor: V) {
    let s = p.scale as f32;
    let r = r4(p.rect);
    panel(c, r, s);
    text(c, "Colour", r.left + 12.0 * s, r.top + 30.0 * s, 14.0 * s, TEXT, true);
    let lr = r4(p.lock);
    let lock_text = match (p.locked, p.cols.len() > 1) {
        (true, true) => "S, V locked (and the line's A)",
        (true, false) => "S, V, A locked",
        _ => "unlocked",
    };
    let lw = text_w(lock_text, 11.5 * s, false);
    text(c, lock_text, lr.left - 8.0 * s - lw, r.top + 29.0 * s, 11.5 * s, DIM, false);
    padlock(c, lr, p.locked, s);
    let names = ["H", "S", "V", "A"];
    for (ci, col) in p.cols.iter().enumerate() {
        let sw = r4(col.swatch);
        let cx = col.default[0] as f32;
        text(c, &col.title, cx, sw.bottom - 4.0 * s, 13.0 * s, TEXT, true);
        swatch(c, sw, col.hsva, s);
        if col.fill && col.hsva[3] <= 0.0 {
            text(c, "none", sw.right + 6.0 * s, sw.bottom - 5.0 * s, 11.0 * s, DIM, false);
        }
        if col.sample[2] > 0.0 {
            eyedropper(c, r4(col.sample), hovering(col.sample, cursor), s);
        }
        for i in 0..4 {
            let enabled = col.enabled(i, p.locked);
            let t = r4(col.tracks[i]);
            text(c, names[i], cx + 2.0 * s, t.center_y() + 5.0 * s, 13.0 * s, if enabled { TEXT } else { DIM }, true);
            // The track shows what moving along it gives.
            let steps: Vec<Color4f> = (0..=12)
                .map(|k| {
                    let f = k as f64 / 12.0;
                    if col.picture {
                        // A picture's sliders: a grey ramp (the hue: the spectrum), its middle unchanged.
                        return if i == 0 { hsv(f * 360.0, 70.0, 85.0, 100.0) } else { hsv(0.0, 0.0, 25.0 + 60.0 * f, 100.0) };
                    }
                    let mut cc = col.hsva;
                    cc[i] = f * HSVA_MAX[i];
                    if i == 0 {
                        cc[1] = cc[1].max(60.0);
                        cc[2] = cc[2].max(60.0);
                    }
                    cc[3] = if i == 3 { cc[3] } else { 100.0 };
                    hsv(cc[0], cc[1], cc[2], cc[3])
                })
                .collect();
            let grad = gradient::Gradient::new(gradient::Colors::new_evenly_spaced(&steps, TileMode::Clamp, None), gradient::Interpolation::default());
            let shader = gradient::shaders::linear_gradient((Point::new(t.left, t.top), Point::new(t.right, t.top)), &grad, None);
            let mut gp = Paint::default();
            gp.set_anti_alias(true);
            gp.set_shader(shader);
            if !enabled {
                gp.set_alpha_f(0.35);
            }
            if i == 3 {
                checker(c, t, s * 0.6);
            }
            c.draw_round_rect(t, 4.0 * s, 4.0 * s, &gp);
            let f = (col.hsva[i] / col.maxs[i]) as f32;
            let kx = t.left + f * t.width();
            c.draw_circle((kx, t.center_y()), 7.0 * s, &paint(rgba(0.10, 0.10, 0.11, 1.0)));
            c.draw_circle((kx, t.center_y()), 5.5 * s, &paint(if enabled { TEXT } else { DIM }));
            let fr = r4(col.fields[i]);
            c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &paint(KEYBOX));
            let editing = p.editing.as_ref().filter(|(kc, k, _)| *kc == ci && *k == i).map(|e| &e.2);
            let val = match editing {
                Some(l) => l.text.clone(),
                None if col.picture && i < 3 => format!("{:.2}", col.hsva[i]),
                None => format!("{:.0}", col.hsva[i]),
            };
            if let Some(l) = editing {
                let mut b = paint(ACCENT);
                b.set_style(PaintStyle::Stroke);
                b.set_stroke_width(s);
                c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &b);
                for (_, before, picked) in l.marked() {
                    let (x, w) = (text_w(&before, 13.0 * s, false), text_w(&picked, 13.0 * s, false));
                    c.draw_rect(Rect::from_xywh(fr.left + 7.0 * s + x, fr.top + 4.0 * s, w + 2.0 * s, fr.height() - 8.0 * s), &paint(rgba(0.98, 0.92, 0.55, 0.30)));
                }
            }
            text(c, &val, fr.left + 7.0 * s, fr.bottom - 7.0 * s, 13.0 * s, if enabled { TEXT } else { DIM }, false);
            if let Some(l) = editing {
                let w = text_w(&l.place().1, 13.0 * s, false);
                c.draw_line((fr.left + 8.0 * s + w, fr.top + 5.0 * s), (fr.left + 8.0 * s + w, fr.bottom - 5.0 * s), &paint(ACCENT));
            }
        }
        let d = r4(col.default);
        c.draw_round_rect(d, 5.0 * s, 5.0 * s, &paint(if hovering(col.default, cursor) { rgba(0.30, 0.31, 0.33, 1.0) } else { rgba(0.22, 0.23, 0.25, 1.0) }));
        let w = text_w("DEFAULT", 12.5 * s, true);
        text(c, "DEFAULT", d.center_x() - w / 2.0, d.bottom - 10.0 * s, 12.5 * s, TEXT, true);
    }
}

const LOUPE_R: f64 = 66.0;

/// Where the loupe's circle goes: up and to the right of the pointer, turned round near the screen's
/// edges.
fn loupe_centre(cursor: V, screen: [f64; 4], s: f64) -> V {
    let r = LOUPE_R * s;
    let off = 22.0 * s + r;
    let mut x = cursor.x + off;
    let mut y = cursor.y - off;
    if x + r > screen[2] - 4.0 * s {
        x = cursor.x - off;
    }
    if y - r < screen[1] + 4.0 * s {
        y = cursor.y + off;
    }
    V { x, y }
}

/// The loupe's box (with its label under it).
pub fn loupe_rect(cursor: V, screen: [f64; 4], s: f64) -> [f64; 4] {
    let c = loupe_centre(cursor, screen, s);
    let r = LOUPE_R * s + 4.0 * s;
    [c.x - r - 40.0 * s, c.y - r, c.x + r + 40.0 * s, c.y + r + 34.0 * s]
}

/// The eyedropper's loupe: the pixels round the pointer, large, the middle one (the one a click takes)
/// framed, its colour written under it.
pub fn loupe(c: &Canvas, l: &drawdoo_edit::editor::Loupe, cursor: V, screen: [f64; 4], s: f64) {
    let s32 = s as f32;
    let ctr = loupe_centre(cursor, screen, s);
    let r = (LOUPE_R * s) as f32;
    let (cx, cy) = (ctr.x as f32, ctr.y as f32);
    let n = l.n.max(1);
    let cell = 2.0 * r / n as f32;
    let circle = Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r);
    let mut shadow = paint(rgba(0.0, 0.0, 0.0, 0.45));
    shadow.set_mask_filter(skia_safe::MaskFilter::blur(skia_safe::BlurStyle::Normal, 5.0 * s32, None));
    c.draw_circle((cx, cy + 2.0 * s32), r, &shadow);
    c.save();
    c.clip_rrect(RRect::new_oval(circle), None, true);
    for row in 0..n {
        for col in 0..n {
            let Some(px) = l.rgb.get(row * n + col) else { continue };
            let mut p = Paint::new(Color4f::new(px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0, 1.0), None);
            p.set_anti_alias(false);
            c.draw_rect(Rect::from_xywh(circle.left + col as f32 * cell, circle.top + row as f32 * cell, cell + 0.6, cell + 0.6), &p);
        }
    }
    let mut grid = paint(rgba(0.5, 0.5, 0.5, 0.25));
    grid.set_style(PaintStyle::Stroke);
    grid.set_stroke_width(0.6 * s32);
    for k in 1..n {
        let o = k as f32 * cell;
        c.draw_line((circle.left + o, circle.top), (circle.left + o, circle.bottom), &grid);
        c.draw_line((circle.left, circle.top + o), (circle.right, circle.top + o), &grid);
    }
    // The middle pixel: framed black and white, so it shows on any colour.
    let m = (n / 2) as f32;
    let mid = Rect::from_xywh(circle.left + m * cell, circle.top + m * cell, cell, cell);
    let mut outer = paint(rgba(0.0, 0.0, 0.0, 0.9));
    outer.set_style(PaintStyle::Stroke);
    outer.set_stroke_width(2.2 * s32);
    c.draw_rect(mid.with_outset((1.2 * s32, 1.2 * s32)), &outer);
    let mut inner = paint(rgba(1.0, 1.0, 1.0, 0.95));
    inner.set_style(PaintStyle::Stroke);
    inner.set_stroke_width(1.0 * s32);
    c.draw_rect(mid, &inner);
    c.restore();
    let mut ring = paint(rgba(0.08, 0.08, 0.09, 0.95));
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(3.0 * s32);
    c.draw_circle((cx, cy), r, &ring);
    let mut ring2 = paint(rgba(0.9, 0.9, 0.92, 0.9));
    ring2.set_style(PaintStyle::Stroke);
    ring2.set_stroke_width(1.2 * s32);
    c.draw_circle((cx, cy), r - 1.5 * s32, &ring2);
    // The colour, written.
    if let Some(px) = l.centre() {
        let h = drawdoo_edit::editor::rgb_to_hsv(px[0], px[1], px[2]);
        let label = format!("#{:02x}{:02x}{:02x}  H {:.0} S {:.0} V {:.0}", px[0], px[1], px[2], h[0], h[1], h[2]);
        let size = 12.0 * s32;
        let w = text_w(&label, size, false) + 30.0 * s32;
        let bx = Rect::from_xywh(cx - w / 2.0, cy + r + 6.0 * s32, w, 24.0 * s32);
        c.draw_round_rect(bx, 6.0 * s32, 6.0 * s32, &paint(PANEL));
        c.draw_round_rect(Rect::from_xywh(bx.left + 6.0 * s32, bx.top + 6.0 * s32, 12.0 * s32, 12.0 * s32), 2.0 * s32, 2.0 * s32, &paint(Color4f::new(px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0, 1.0)));
        text(c, &label, bx.left + 24.0 * s32, bx.bottom - 7.5 * s32, size, TEXT, false);
    }
}

/// The widest a menu item's tooltip gets, and its text size, in full-HD pixels.
const TIP_W: f64 = 340.0;
const TIP_SIZE: f32 = 12.5;

/// The tooltip of the menu item under the pointer: beside the menu at the item's height, on the side with room
/// (right first), its text wrapped; kept on the screen.
fn menu_tip(c: &Canvas, m: &Menu, it: &drawdoo_edit::editor::MenuItem, screen: [f64; 4], s: f64) {
    let s32 = s as f32;
    let size = TIP_SIZE * s32;
    let lines = wrap(&it.tip, size, (TIP_W * s) as f32 - 20.0 * s32);
    let w = lines.iter().map(|l| text_w(l, size, false)).fold(0.0f32, f32::max) + 20.0 * s32;
    let line_h = 17.0 * s32;
    let h = line_h * lines.len() as f32 + 12.0 * s32;
    let (ml, mr) = (m.rect[0] as f32, (m.rect[0] + m.rect[2]) as f32);
    let gap = 6.0 * s32;
    let x = if mr + gap + w <= screen[2] as f32 || ml - gap - w < screen[0] as f32 { mr + gap } else { ml - gap - w };
    let x = x.min(screen[2] as f32 - w).max(screen[0] as f32);
    let y = (it.rect[1] as f32).min(screen[3] as f32 - h).max(screen[1] as f32);
    let bx = Rect::from_xywh(x, y, w, h);
    let mut shadow = paint(rgba(0.0, 0.0, 0.0, 0.35));
    shadow.set_mask_filter(skia_safe::MaskFilter::blur(skia_safe::BlurStyle::Normal, 4.0 * s32, None));
    c.draw_round_rect(bx.with_offset((0.0, 2.0 * s32)), 6.0 * s32, 6.0 * s32, &shadow);
    c.draw_round_rect(bx, 6.0 * s32, 6.0 * s32, &paint(rgba(0.20, 0.17, 0.08, 0.97)));
    let mut b = paint(ACCENT);
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(s32);
    c.draw_round_rect(bx, 6.0 * s32, 6.0 * s32, &b);
    for (i, l) in lines.iter().enumerate() {
        text(c, l, x + 10.0 * s32, y + 6.0 * s32 + line_h * (i as f32 + 1.0) - 4.5 * s32, size, TEXT, false);
    }
}

/// Where a menu's tooltips may reach (beside it, on either side), to be drawn again as the pointer moves.
pub fn menu_tip_rect(m: &Menu, s: f64) -> [f64; 4] {
    let w = (TIP_W + 16.0) * s;
    [m.rect[0] - w, m.rect[1] - 16.0 * s, m.rect[0] + m.rect[2] + w, m.rect[1] + m.rect[3] + 140.0 * s]
}

/// F1's magnifier: the copy of the screen under it (`px`, `n` x `n` RGBA centred on the pixel `at`) drawn
/// `zoom` times larger round that pixel, in a circle `d` across; the pixel under the pointer framed. Its
/// pixels stay square from 2 times on (precision), smooth below.
pub fn magnifier(c: &Canvas, px: &[u8], n: i32, centre: (f64, f64), zoom: f64, d: f64, s: f64) {
    let s32 = s as f32;
    let info = ImageInfo::new((n, n), skia_safe::ColorType::RGBA8888, skia_safe::AlphaType::Opaque, None);
    let Some(img) = images::raster_from_data(&info, Data::new_copy(px), n as usize * 4) else { return };
    let (z, r) = (zoom as f32, (d / 2.0) as f32);
    let (cx, cy) = (centre.0 as f32, centre.1 as f32);
    // The copy is drawn centred on `centre` (the pointer's pixel there): on the pointer, or beside it.
    let circle = Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r);
    let mut shadow = paint(rgba(0.0, 0.0, 0.0, 0.45));
    shadow.set_mask_filter(skia_safe::MaskFilter::blur(skia_safe::BlurStyle::Normal, 6.0 * s32, None));
    c.draw_circle((cx, cy + 2.0 * s32), r, &shadow);
    c.save();
    c.clip_rrect(RRect::new_oval(circle), None, true);
    // Screen x maps to centre + (x - at) * zoom: the copy's left edge (at - n/2) lands at centre - (n/2) * zoom.
    let half = (n / 2) as f32;
    let (ox, oy) = (cx - 0.5, cy - 0.5);
    let dst = Rect::from_xywh(ox - half * z, oy - half * z, n as f32 * z, n as f32 * z);
    let filter = if zoom >= 2.0 { skia_safe::FilterMode::Nearest } else { skia_safe::FilterMode::Linear };
    c.draw_image_rect_with_sampling_options(&img, None, dst, SamplingOptions::new(filter, skia_safe::MipmapMode::None), &Paint::default());
    // The pixel under the pointer, framed black and white (it shows on any colour).
    let pix = Rect::from_xywh(ox, oy, z, z);
    let mut outer = paint(rgba(0.0, 0.0, 0.0, 0.85));
    outer.set_style(PaintStyle::Stroke);
    outer.set_stroke_width(2.0 * s32);
    c.draw_rect(pix.with_outset((1.0 * s32, 1.0 * s32)), &outer);
    let mut inner = paint(rgba(1.0, 1.0, 1.0, 0.9));
    inner.set_style(PaintStyle::Stroke);
    inner.set_stroke_width(0.8 * s32);
    c.draw_rect(pix, &inner);
    c.restore();
    let mut ring = paint(rgba(0.08, 0.08, 0.09, 0.95));
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(3.0 * s32);
    c.draw_circle((cx, cy), r, &ring);
    let mut ring2 = paint(rgba(0.9, 0.9, 0.92, 0.9));
    ring2.set_style(PaintStyle::Stroke);
    ring2.set_stroke_width(1.2 * s32);
    c.draw_circle((cx, cy), r - 1.5 * s32, &ring2);
}

/// Where the magnifier is drawn (its shadow included), around its centre.
pub fn magnifier_rect(centre: (f64, f64), d: f64, s: f64) -> [f64; 4] {
    let r = d / 2.0 + 10.0 * s;
    [centre.0 - r, centre.1 - r, centre.0 + r, centre.1 + r + 4.0 * s]
}

/// The magnifier's centre beside the pointer (while it is recorded): diagonally off it, so that its disc stays clear of
/// what it shows, which is a disc around the pointer too. That is largest at the smallest zoom, and it is as far away at
/// every other one: turning the zoom doesn't move it. Up and right first, else another corner that keeps it on the screen.
pub fn magnifier_beside(at: (i32, i32), d: f64, screen: [f64; 4], s: f64) -> (f64, f64) {
    let r = d / 2.0;
    let k = (r + r / drawdoo_edit::editor::MAG_ZOOMS.0 + 14.0 * s) / std::f64::consts::SQRT_2;
    let (px, py) = (at.0 as f64 + 0.5, at.1 as f64 + 0.5);
    let room = r + 12.0 * s;
    let fits = |c: (f64, f64)| c.0 - room >= screen[0] && c.0 + room <= screen[2] && c.1 - room >= screen[1] && c.1 + room <= screen[3];
    let ways = [(1.0, -1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    ways.iter().map(|(dx, dy)| (px + dx * k, py + dy * k)).find(|c| fits(*c)).unwrap_or((px + k, py - k))
}

/// One row of a menu: hover band, key box, label.
fn menu_row(c: &Canvas, it: &drawdoo_edit::editor::MenuItem, cursor: V, label_col: Option<Color4f>, s32: f32) {
    let row = r4(it.rect);
    if hovering(it.rect, cursor) && it.enabled {
        c.draw_round_rect(row, 5.0 * s32, 5.0 * s32, &paint(HOVER));
    }
    let kb = Rect::from_xywh(row.left + 6.0 * s32, row.top + 4.0 * s32, row.height() - 8.0 * s32, row.height() - 8.0 * s32);
    c.draw_round_rect(kb, 3.0 * s32, 3.0 * s32, &paint(KEYBOX));
    let k = it.key.to_ascii_uppercase().to_string();
    let kw = text_w(&k, 13.0 * s32, true);
    text(c, &k, kb.center_x() - kw / 2.0, kb.bottom - 5.5 * s32, 13.0 * s32, if it.enabled { ACCENT } else { DIM }, true);
    let col = if !it.enabled { DIM } else { label_col.unwrap_or(TEXT) };
    text(c, &it.label, kb.right + 9.0 * s32, row.bottom - 9.5 * s32, 13.0 * s32, col, false);
}

/// F4: the defaults of new objects.
pub fn defaults_panel(c: &Canvas, p: &drawdoo_edit::editor::DefaultsPanel, cursor: V) {
    let s = p.scale as f32;
    let r = r4(p.rect);
    panel(c, r, s);
    text(c, "Defaults of new objects", r.left + 14.0 * s, r.top + 23.0 * s, 14.0 * s, TEXT, true);
    let hint = "F4 or Esc closes";
    let hw = text_w(hint, 11.0 * s, false);
    text(c, hint, r.right - 14.0 * s - hw, r.top + 22.0 * s, 11.0 * s, DIM, false);
    for it in &p.items {
        let armed = it.key == 'r' && p.armed;
        menu_row(c, it, cursor, armed.then_some(ACCENT), s);
    }
    // The vary slider.
    let t = r4(p.track);
    text(c, "Vary each object's colour from its kind's last colour", t.left, t.top - 8.0 * s, 12.5 * s, TEXT, false);
    c.draw_round_rect(t, 4.0 * s, 4.0 * s, &paint(rgba(0.25, 0.26, 0.28, 1.0)));
    let kx = t.left + p.vary as f32 * t.width();
    c.draw_round_rect(Rect::from_ltrb(t.left, t.top, kx.max(t.left + 0.1), t.bottom), 4.0 * s, 4.0 * s, &paint(rgba(0.98, 0.92, 0.55, 0.65)));
    c.draw_circle((kx, t.center_y()), 7.0 * s, &paint(rgba(0.10, 0.10, 0.11, 1.0)));
    c.draw_circle((kx, t.center_y()), 5.5 * s, &paint(TEXT));
    let val = format!("{:.0} %", p.vary * 100.0);
    text(c, &val, t.right + 12.0 * s, t.bottom + 1.0 * s, 13.0 * s, TEXT, true);
    // Each kind's default colour (and, with "vary" up, a few of the colours it gives).
    for (g, col, rr) in &p.swatches {
        let b = r4(*rr);
        checker(c, b, s);
        let bands = if p.vary > 0.0 { 5 } else { 1 };
        let bw = b.width() / bands as f32;
        c.save();
        c.clip_rrect(RRect::new_rect_xy(b, 4.0 * s, 4.0 * s), None, true);
        for k in 0..bands {
            let cc = if k == 0 { *col } else { drawdoo_edit::editor::vary_color(*col, p.vary, k as u64 * 7 + 3) };
            c.draw_rect(Rect::from_xywh(b.left + k as f32 * bw, b.top, bw + 0.5, b.height()), &paint(hsv(cc[0], cc[1], cc[2], cc[3])));
        }
        c.restore();
        let mut ring = paint(BORDER);
        ring.set_style(PaintStyle::Stroke);
        ring.set_stroke_width(s);
        c.draw_round_rect(b, 4.0 * s, 4.0 * s, &ring);
        let label = g.short();
        let lw = text_w(label, 11.0 * s, false);
        text(c, label, b.center_x() - lw / 2.0, b.bottom + 14.0 * s, 11.0 * s, DIM, false);
    }
    // The note of the item under the pointer.
    for (it, tip) in p.items.iter().zip(&p.tips) {
        if let Some(tip) = tip {
            if hovering(it.rect, cursor) {
                let size = 12.0 * s;
                let w = text_w(tip, size, false) + 20.0 * s;
                let x = (cursor.x as f32 + 14.0 * s).min(r.right + 200.0 * s);
                let y = cursor.y as f32 + 18.0 * s;
                let bx = Rect::from_xywh(x, y, w, 26.0 * s);
                c.draw_round_rect(bx, 5.0 * s, 5.0 * s, &paint(rgba(0.20, 0.17, 0.08, 0.97)));
                let mut b = paint(ACCENT);
                b.set_style(PaintStyle::Stroke);
                b.set_stroke_width(s);
                c.draw_round_rect(bx, 5.0 * s, 5.0 * s, &b);
                text(c, tip, x + 10.0 * s, y + 17.5 * s, size, TEXT, false);
            }
        }
    }
}

/// Where the defaults panel's notes may reach (beyond its box).
pub fn defaults_tip_rect(p: &drawdoo_edit::editor::DefaultsPanel) -> [f64; 4] {
    let s = p.scale;
    [p.rect[0] - 16.0 * s, p.rect[1] - 16.0 * s, p.rect[0] + p.rect[2] + 700.0 * s, p.rect[1] + p.rect[3] + 60.0 * s]
}

/// The dotted lines from children to their parents (Tab+T): grey; grey-green with bigger dots when the
/// parent has the active point.
pub fn parent_links(c: &Canvas, links: &[(Id, V, Id, V, bool)], only: Option<&[Id]>, s: f64) {
    let s32 = s as f32;
    for &(kid, a, parent, b, hot) in links {
        if let Some(ids) = only {
            if !ids.contains(&kid) && !ids.contains(&parent) {
                continue;
            }
        }
        let (r, gap, col) = if hot { (2.1 * s32, 7.0 * s32, rgba(0.55, 0.72, 0.50, 0.95)) } else { (1.4 * s32, 6.0 * s32, rgba(0.62, 0.63, 0.65, 0.85)) };
        let len = a.dist(b) as f32;
        let k = (len / gap).floor().max(1.0) as usize;
        let dark = paint(rgba(0.05, 0.05, 0.06, 0.55));
        let p = paint(col);
        for i in 0..=k {
            let q = a.lerp(b, i as f64 / k as f64);
            c.draw_circle(pt(q), r + 0.8 * s32, &dark);
            c.draw_circle(pt(q), r, &p);
        }
        // The parent's end: a small ring.
        let mut ring = paint(col);
        ring.set_style(PaintStyle::Stroke);
        ring.set_stroke_width(1.5 * s32);
        c.draw_circle(pt(b), 5.0 * s32, &ring);
    }
}

/// The box of a parent link (to draw it again when it moves).
pub fn link_rect(a: V, b: V, s: f64) -> [f64; 4] {
    let m = 8.0 * s;
    [a.x.min(b.x) - m, a.y.min(b.y) - m, a.x.max(b.x) + m, a.y.max(b.y) + m]
}

/// F1: the recent files, newest first.
pub fn recent_menu(c: &Canvas, m: &drawdoo_edit::editor::RecentMenu, cursor: V) {
    let s = m.scale as f32;
    let r = r4(m.rect);
    panel(c, r, s);
    text(c, &m.title, r.left + 14.0 * s, r.top + 23.0 * s, 14.0 * s, TEXT, true);
    let l = r4(m.list);
    let hover = m.row_at(cursor);
    c.save();
    c.clip_rect(l, None, true);
    let row_h = m.row_h as f32;
    let first = (m.scroll / m.row_h).floor().max(0.0) as usize;
    let size = 13.0 * s;
    for i in first..m.files.len() {
        let y = l.top + i as f32 * row_h - m.scroll as f32;
        if y > l.bottom {
            break;
        }
        let f = &m.files[i];
        let row = Rect::from_xywh(l.left, y, l.width(), row_h);
        if hover == Some(i) || i == m.at {
            c.draw_round_rect(row, 5.0 * s, 5.0 * s, &paint(if hover == Some(i) { HOVER } else { rgba(1.0, 1.0, 1.0, 0.06) }));
        }
        let right = format!("{} · {} object{}", f.when, f.objects, if f.objects == 1 { "" } else { "s" });
        let rw = text_w(&right, 11.5 * s, false);
        text(c, &right, row.right - 10.0 * s - rw, row.bottom - 8.5 * s, 11.5 * s, DIM, false);
        // The name, cut to fit.
        let room = row.width() - rw - 40.0 * s;
        let mut name = f.name.clone();
        while text_w(&name, size, f.current) > room && name.chars().count() > 4 {
            name.pop();
            if text_w(&format!("{name}…"), size, f.current) <= room {
                name.push('…');
                break;
            }
        }
        if f.current {
            c.draw_circle((row.left + 10.0 * s, row.center_y()), 3.2 * s, &paint(ACCENT));
        }
        text(c, &name, row.left + 20.0 * s, row.bottom - 8.5 * s, size, if f.current { ACCENT } else { TEXT }, f.current);
    }
    c.restore();
    if m.max_scroll > 0.0 {
        let frac = (l.height() / (l.height() + m.max_scroll as f32)).clamp(0.08, 1.0);
        let th = l.height() * frac;
        let ty = l.top + (l.height() - th) * (m.scroll / m.max_scroll) as f32;
        c.draw_round_rect(Rect::from_xywh(r.right - 7.0 * s, ty, 4.0 * s, th), 2.0 * s, 2.0 * s, &paint(rgba(0.8, 0.8, 0.82, 0.55)));
    }
    let foot = "Click or Enter opens · Up / Down · Wheel scrolls · F1 or Esc closes";
    text(c, foot, r.left + 14.0 * s, r.bottom - 9.0 * s, 11.0 * s, DIM, false);
}

pub fn text_field(c: &Canvas, t: &TextField, s: f64) {
    let s = s as f32;
    let r = r4(t.rect);
    panel(c, r, s);
    text(c, &t.title, r.left + 12.0 * s, r.top + 22.0 * s, 12.5 * s, DIM, false);
    let lines: Vec<&str> = t.line.text.split('\n').collect();
    let fr = Rect::from_xywh(r.left + 10.0 * s, r.top + 30.0 * s, r.width() - 20.0 * s, 30.0 * s + 20.0 * s * (lines.len() as f32 - 1.0));
    c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &paint(KEYBOX));
    let mut b = paint(ACCENT);
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(s);
    c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &b);
    let size = 14.0 * s;
    for (row, before, picked) in t.line.marked() {
        let (x, w) = (text_w(&before, size, false), text_w(&picked, size, false));
        c.draw_rect(Rect::from_xywh(fr.left + 7.0 * s + x, fr.top + (5.0 + 20.0 * row as f32) * s, w + 2.0 * s, 20.0 * s), &paint(rgba(0.98, 0.92, 0.55, 0.30)));
    }
    // Lines 20 px apart (a comment's: Shift+Enter), the caret on its own line.
    for (k, l) in lines.iter().enumerate() {
        text(c, l, fr.left + 8.0 * s, fr.top + 21.0 * s + 20.0 * s * k as f32, size, TEXT, false);
    }
    let (row, before) = t.line.place();
    let cx = fr.left + 8.5 * s + text_w(&before, size, false);
    let ty = fr.top + 20.0 * s * row as f32;
    c.draw_line((cx, ty + 6.0 * s), (cx, ty + 24.0 * s), &paint(ACCENT));
}

/// A short note at the top of the screen under the pointer.
pub fn toast(c: &Canvas, msg: &str, screen: [f64; 4], s: f64) -> [f64; 4] {
    let s32 = s as f32;
    let size = 14.0 * s32;
    let w = text_w(msg, size, false) + 28.0 * s32;
    let h = 32.0 * s32;
    let x = ((screen[0] + screen[2]) / 2.0) as f32 - w / 2.0;
    let y = screen[1] as f32 + 36.0 * s32;
    let r = Rect::from_xywh(x, y, w, h);
    panel(c, r, s32);
    text(c, msg, x + 14.0 * s32, y + h - 11.0 * s32, size, TEXT, false);
    [x as f64 - 12.0 * s, y as f64 - 12.0 * s, (x + w) as f64 + 12.0 * s, (y + h) as f64 + 14.0 * s]
}

pub fn toast_rect(msg: &str, screen: [f64; 4], s: f64) -> [f64; 4] {
    let w = text_w(msg, 14.0 * s as f32, false) as f64 + 28.0 * s;
    let x = (screen[0] + screen[2]) / 2.0 - w / 2.0;
    let y = screen[1] + 36.0 * s;
    [x - 12.0 * s, y - 12.0 * s, x + w + 12.0 * s, y + 32.0 * s + 14.0 * s]
}

// ------------------------------------------------------------------ the tips bar

/// The tips bar's last section when not every tip fits: a click on it opens the cheat sheet.
pub const TIPS_MORE: &str = "More on cheat sheet";
const TIP_TEXT: f32 = 12.0;
const TIP_KEY: f32 = 10.5;

/// Where each section of the tips bar goes (left, top, right, bottom): a tip (its index), or None for
/// "More on cheat sheet".
pub struct TipsLayout {
    pub sections: Vec<(Option<usize>, [f64; 4])>,
}

impl TipsLayout {
    /// Where "More on cheat sheet" is, if every tip did not fit.
    pub fn more(&self) -> Option<[f64; 4]> {
        self.sections.iter().find(|(i, _)| i.is_none()).map(|(_, r)| *r)
    }
    pub fn shown(&self) -> usize {
        self.sections.iter().filter(|(i, _)| i.is_some()).count()
    }
}

fn tip_key_w(k: &TipKey, s: f64) -> f64 {
    match k {
        TipKey::Key(n) => text_w(n, TIP_KEY * s as f32, true) as f64 + 8.0 * s,
        TipKey::Mouse(_) => 13.0 * s,
    }
}

/// How wide a tip's section is: its keys, how they are used, its text.
pub fn tip_width(t: &Tip, s: f64) -> f64 {
    let mut w = 5.0 * s;
    for (i, k) in t.keys.iter().enumerate() {
        w += tip_key_w(k, s) + if i > 0 { 2.0 * s } else { 0.0 };
    }
    if !t.keys.is_empty() {
        w += 4.0 * s;
    }
    if t.how.is_some() {
        w += 15.0 * s + 4.0 * s;
    }
    w + text_w(t.text, TIP_TEXT * s as f32, false) as f64 + 7.0 * s
}

/// The tips in order, line after line, in a bar `lines` lines of 22 px high; when they do not all fit,
/// as many as fit with "More on cheat sheet" after them.
pub fn tips_layout(tips: &[Tip], rect: [f64; 4], lines: usize, s: f64) -> TipsLayout {
    let (line_h, gap, margin) = (22.0 * s, 4.0 * s, 5.0 * s);
    let more_w = text_w(TIPS_MORE, TIP_TEXT * s as f32, true) as f64 + 16.0 * s;
    let widths: Vec<f64> = tips.iter().map(|t| tip_width(t, s)).collect();
    let section = |line: usize, x: f64, w: f64| {
        let top = rect[1] + line as f64 * line_h;
        [x, top + 2.0 * s, x + w, top + line_h - 2.0 * s]
    };
    // `reserve`: room kept at the end of the last line for "More on cheat sheet".
    let place = |reserve: bool| {
        let mut out = Vec::new();
        let right = |line: usize| rect[2] - margin - if reserve && line + 1 == lines { more_w + gap } else { 0.0 };
        let (mut line, mut x) = (0usize, rect[0] + margin);
        for (i, &w) in widths.iter().enumerate() {
            if x + w > right(line) && x > rect[0] + margin {
                line += 1;
                x = rect[0] + margin;
            }
            if line >= lines || x + w > right(line) {
                return (out, false);
            }
            out.push((Some(i), section(line, x, w)));
            x += w + gap;
        }
        (out, true)
    };
    let (out, all) = place(false);
    if all {
        return TipsLayout { sections: out };
    }
    let (mut out, ..) = place(true);
    // After the last tip on the last line (or at its start).
    let last = section(lines - 1, 0.0, 0.0)[1];
    let x = out.iter().filter(|(_, r)| (r[1] - last).abs() < 0.5).map(|(_, r)| r[2] + gap).fold(rect[0] + margin, f64::max);
    out.push((None, section(lines - 1, x, more_w)));
    TipsLayout { sections: out }
}

/// The top of a mouse (its two buttons and the wheel), `which` lit; the wheel with an up / down arrow.
fn mouse_icon(c: &Canvas, x: f64, cy: f64, which: MouseKey, s: f64) {
    let s32 = s as f32;
    // Only its top: the buttons over a sliver of the body.
    let (w, h) = (10.5 * s32, 10.5 * s32);
    let (l, t) = (x as f32 + 1.2 * s32, cy as f32 - h / 2.0 + 0.3 * s32);
    let body = RRect::new_rect_radii(Rect::from_xywh(l, t, w, h), &[Point::new(w / 2.0, w * 0.6), Point::new(w / 2.0, w * 0.6), Point::new(2.0 * s32, 2.0 * s32), Point::new(2.0 * s32, 2.0 * s32)]);
    let split = t + h * 0.7;
    let mid = l + w / 2.0;
    c.draw_rrect(body, &paint(rgba(0.30, 0.31, 0.33, 1.0)));
    let lit = rgba(0.98, 0.92, 0.55, 1.0);
    if matches!(which, MouseKey::Left | MouseKey::Right) {
        c.save();
        c.clip_rrect(body, None, true);
        let r = if which == MouseKey::Left { Rect::from_ltrb(l, t, mid, split) } else { Rect::from_ltrb(mid, t, l + w, split) };
        c.draw_rect(r, &paint(lit));
        c.restore();
    }
    let mut line = paint(rgba(0.08, 0.08, 0.09, 1.0));
    line.set_style(PaintStyle::Stroke);
    line.set_stroke_width(0.9 * s32);
    c.draw_line((mid, t), (mid, split), &line);
    c.draw_line((l, split), (l + w, split), &line);
    let mut edge = paint(rgba(0.85, 0.86, 0.88, 1.0));
    edge.set_style(PaintStyle::Stroke);
    edge.set_stroke_width(s32);
    c.draw_rrect(body, &edge);
    // The wheel (lit for the middle button and the wheel).
    let wheel = Rect::from_xywh(mid - 1.3 * s32, t + 1.8 * s32, 2.6 * s32, 3.8 * s32);
    let on = matches!(which, MouseKey::Middle | MouseKey::Wheel);
    c.draw_round_rect(wheel, 1.3 * s32, 1.3 * s32, &paint(if on { lit } else { rgba(0.85, 0.86, 0.88, 1.0) }));
    if which == MouseKey::Wheel {
        // An up / down arrow over the wheel.
        let (top, bot) = (cy as f32 - 7.6 * s32, cy as f32 + 2.6 * s32);
        let mut dark = paint(rgba(0.03, 0.03, 0.04, 1.0));
        dark.set_style(PaintStyle::Stroke);
        dark.set_stroke_width(3.2 * s32);
        let mut light = paint(lit);
        light.set_style(PaintStyle::Stroke);
        light.set_stroke_width(1.4 * s32);
        let a = 2.6 * s32;
        for p in [&dark, &light] {
            c.draw_line((mid, top), (mid, bot), p);
            c.draw_line((mid - a, top + a), (mid, top), p);
            c.draw_line((mid + a, top + a), (mid, top), p);
            c.draw_line((mid - a, bot - a), (mid, bot), p);
            c.draw_line((mid + a, bot - a), (mid, bot), p);
        }
    }
}

fn tips_band(c: &Canvas, rect: [f64; 4], s32: f32) {
    let band = Rect::from_ltrb(rect[0] as f32, rect[1] as f32, rect[2] as f32, rect[3] as f32);
    c.draw_rect(band, &paint(rgba(0.105, 0.108, 0.118, 0.98)));
    c.draw_line((band.left, band.top + 0.5 * s32), (band.right, band.top + 0.5 * s32), &paint(BORDER));
}

/// The readout at the tips bar's right end (`drawdoo_edit::readout`): where its two boxes go (left, top, right,
/// bottom), as high as the bar: the length (when there is one) and the colour. The tips keep left of it.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadoutLayout {
    length: Option<[f64; 4]>,
    color: [f64; 4],
    /// Each way of writing the colour: where its label and its value start, and its line (0, 1; 0.5: the middle).
    cells: Vec<(ColorFormat, f64, f64, f64)>,
}

/// The colour's square in the readout.
const READOUT_SWATCH: f64 = 26.0;

impl ReadoutLayout {
    pub fn left(&self) -> f64 {
        self.length.unwrap_or(self.color)[0]
    }
    /// What of the bar it covers.
    pub fn rect(&self) -> [f64; 4] {
        [self.left(), self.color[1], self.color[2], self.color[3]]
    }
}

fn length_text(l: f64) -> String {
    format!("{l:.0} px")
}

/// Fixed places: they hold whatever the colour is, and any length below 100000 px, so nothing moves as those change.
/// The ways of writing the colour go two under each other, then beside.
pub fn readout_layout(formats: &[ColorFormat], length: Option<f64>, rect: [f64; 4], s: f64) -> ReadoutLayout {
    let s32 = s as f32;
    let (top, bottom) = (rect[1] + 2.0 * s, rect[3] - 2.0 * s);
    let (pad, gap) = (6.0 * s, 4.0 * s);
    let mut x = pad + READOUT_SWATCH * s + 7.0 * s;
    let mut cells = Vec::new();
    for (k, col) in formats.chunks(2).enumerate() {
        x += if k > 0 { 12.0 * s } else { 0.0 };
        let lw = col.iter().map(|f| text_w(f.label(), TIP_KEY * s32, true) as f64).fold(0.0, f64::max) + 5.0 * s;
        for (i, f) in col.iter().enumerate() {
            cells.push((*f, x, x + lw, if formats.len() == 1 { 0.5 } else { i as f64 }));
        }
        x += lw + col.iter().map(|f| text_w(f.widest(), TIP_TEXT * s32, false) as f64).fold(0.0, f64::max);
    }
    let right = rect[2] - 5.0 * s;
    let left = right - x - pad;
    for c in &mut cells {
        c.1 += left;
        c.2 += left;
    }
    let length = length.map(|l| {
        let w = text_w("88888 px", TIP_TEXT * s32, false).max(text_w(&length_text(l), TIP_TEXT * s32, false)).max(text_w("LENGTH", TIP_KEY * s32, true)) as f64 + 2.0 * pad;
        [left - gap - w, top, left - gap, bottom]
    });
    ReadoutLayout { length, color: [left, top, right, bottom], cells }
}

/// The readout, over the bar's band (drawn again under it: it changes by itself), in the bar's own pixels.
pub fn readout(c: &Canvas, l: &ReadoutLayout, pixel: Option<[u8; 3]>, length: Option<f64>, rect: [f64; 4], s: f64) {
    let s32 = s as f32;
    let ltrb = |r: [f64; 4]| Rect::from_ltrb(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32);
    c.save();
    c.translate((-rect[0] as f32, -rect[1] as f32));
    c.clip_rect(Rect::from_ltrb(l.left() as f32, rect[1] as f32, l.color[2] as f32, rect[3] as f32), None, false);
    c.clear(Color::TRANSPARENT);
    tips_band(c, rect, s32);
    let back = paint(rgba(0.062, 0.064, 0.072, 1.0));
    // The text's baseline on line 0 or 1.
    let line = |k: f64| (rect[1] + (11.0 + 22.0 * k) * s) as f32 + 4.2 * s32;
    if let (Some(r), Some(len)) = (l.length, length) {
        c.draw_round_rect(ltrb(r), 5.0 * s32, 5.0 * s32, &back);
        let x = (r[0] + 6.0 * s) as f32;
        text(c, "LENGTH", x, line(0.0), TIP_KEY * s32, DIM, true);
        text(c, &length_text(len), x, line(1.0), TIP_TEXT * s32, TEXT, false);
    }
    c.draw_round_rect(ltrb(l.color), 5.0 * s32, 5.0 * s32, &back);
    let side = READOUT_SWATCH * s;
    let sw = Rect::from_xywh((l.color[0] + 6.0 * s) as f32, ((l.color[1] + l.color[3] - side) / 2.0) as f32, side as f32, side as f32);
    if let Some(p) = pixel {
        c.draw_round_rect(sw, 3.0 * s32, 3.0 * s32, &paint(Color4f::new(p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0)));
    }
    let mut edge = paint(rgba(0.40, 0.41, 0.44, 1.0));
    edge.set_style(PaintStyle::Stroke);
    edge.set_stroke_width(s32);
    c.draw_round_rect(sw, 3.0 * s32, 3.0 * s32, &edge);
    for &(f, x, vx, k) in &l.cells {
        text(c, f.label(), x as f32, line(k), TIP_KEY * s32, DIM, true);
        if let Some(p) = pixel {
            text(c, &f.text(p), vx as f32, line(k), TIP_TEXT * s32, TEXT, false);
        }
    }
    c.restore();
}

/// The tips bar over the bottom of the screen (`rect`), drawn in the canvas's own pixels from `rect`'s
/// top left: a dark band, each tip in a slightly darker rounded section: its keys as keycaps (mouse
/// buttons and the wheel as a small mouse), how they are used as a dark circle with a letter, its text.
pub fn tips_bar(c: &Canvas, tips: &[Tip], l: &TipsLayout, rect: [f64; 4], hover_more: bool, s: f64) {
    let s32 = s as f32;
    c.save();
    c.translate((-rect[0] as f32, -rect[1] as f32));
    tips_band(c, rect, s32);
    for &(i, r) in &l.sections {
        let row = Rect::from_ltrb(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32);
        let cy = (r[1] + r[3]) / 2.0;
        let Some(i) = i else {
            c.draw_round_rect(row, 5.0 * s32, 5.0 * s32, &paint(rgba(0.18, 0.17, 0.10, 1.0)));
            if hover_more {
                c.draw_round_rect(row, 5.0 * s32, 5.0 * s32, &paint(HOVER));
            }
            let tw = text_w(TIPS_MORE, TIP_TEXT * s32, true);
            text(c, TIPS_MORE, row.center_x() - tw / 2.0, cy as f32 + 4.2 * s32, TIP_TEXT * s32, ACCENT, true);
            continue;
        };
        let t = &tips[i];
        c.draw_round_rect(row, 5.0 * s32, 5.0 * s32, &paint(rgba(0.062, 0.064, 0.072, 1.0)));
        let mut x = r[0] + 5.0 * s;
        for (k, key) in t.keys.iter().enumerate() {
            if k > 0 {
                x += 2.0 * s;
            }
            let w = tip_key_w(key, s);
            match key {
                TipKey::Key(n) => {
                    let cap = Rect::from_xywh(x as f32, cy as f32 - 7.5 * s32, w as f32, 15.0 * s32);
                    c.draw_round_rect(cap, 3.0 * s32, 3.0 * s32, &paint(rgba(0.25, 0.26, 0.28, 1.0)));
                    let nw = text_w(n, TIP_KEY * s32, true);
                    text(c, n, cap.center_x() - nw / 2.0, cy as f32 + 3.8 * s32, TIP_KEY * s32, TEXT, true);
                }
                TipKey::Mouse(m) => mouse_icon(c, x, cy, *m, s),
            }
            x += w;
        }
        if !t.keys.is_empty() {
            x += 4.0 * s;
        }
        if let Some(h) = t.how {
            let ctr = Point::new((x + 7.5 * s) as f32, cy as f32);
            c.draw_circle(ctr, 7.5 * s32, &paint(rgba(0.02, 0.02, 0.025, 1.0)));
            let mut ring = paint(rgba(0.40, 0.41, 0.44, 1.0));
            ring.set_style(PaintStyle::Stroke);
            ring.set_stroke_width(0.8 * s32);
            c.draw_circle(ctr, 7.1 * s32, &ring);
            let lw = text_w(h.letter(), 9.5 * s32, true);
            text(c, h.letter(), ctr.x - lw / 2.0, cy as f32 + 3.4 * s32, 9.5 * s32, if h == How::Quick { TEXT } else { ACCENT }, true);
            x += 19.0 * s;
        }
        text(c, t.text, x as f32, cy as f32 + 4.2 * s32, TIP_TEXT * s32, TEXT, false);
    }
    c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawdoo_edit::editor::Config;
    use drawdoo_edit::model::{Doc, PicMode, Space};
    use skia_safe::surfaces;

    /// A picture drawn through the real Skia path (its textured fan, and the in-place modes): the
    /// program once ended there (skia-safe's `Vertices::new_copy` asserts its colours' count).
    #[test]
    fn the_magnifier_beside_the_pointer_is_as_far_away_at_every_zoom_and_never_shows_itself() {
        for s in [1.0, 1.25, 1.5, 2.0] {
            let screen = [0.0, 0.0, 1920.0 * s, 1080.0 * s];
            let (w, h) = (screen[2], screen[3]);
            for d in [80.0, 180.0, 300.0, 420.0, 900.0].map(|d| d * s) {
                let mut far = vec![];
                for (x, y) in [(0.5, 0.5), (0.02, 0.02), (0.98, 0.02), (0.02, 0.98), (0.98, 0.98)] {
                    let at = ((w * x) as i32, (h * y) as i32);
                    let c = magnifier_beside(at, d, screen, s);
                    let off = (c.0 - at.0 as f64 - 0.5).hypot(c.1 - at.1 as f64 - 0.5);
                    far.push(off);
                    // What shows in it is a disc around the pointer, the larger the smaller the zoom is. Its edge and shadow are 10 wide.
                    let mut zoom = drawdoo_edit::editor::MAG_ZOOMS.0;
                    while zoom <= drawdoo_edit::editor::MAG_ZOOMS.1 {
                        assert!(off >= d / 2.0 + d / 2.0 / zoom + 10.0 * s, "{d} across, {zoom} times");
                        zoom *= 1.15;
                    }
                }
                assert!(far.iter().all(|f| (f - far[0]).abs() < 1e-6), "{far:?}");
            }
        }
    }

    #[test]
    fn a_picture_is_drawn_with_skia_in_every_mode() {
        let dir = std::env::temp_dir().join(format!("drawdoo-render-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pictures")).unwrap();
        // A 40 x 20 red image.
        let rgba: Vec<u8> = (0..40 * 20).flat_map(|_| [255u8, 0, 0, 255]).collect();
        std::fs::write(dir.join("pictures").join("red.png"), crate::clipboard::encode_png(40, 20, &rgba).unwrap()).unwrap();
        for mode in [PicMode::Clip, PicMode::Mirror, PicMode::Edge] {
            let mut e = Editor::new(Doc::new("drawdoo-00001".into(), 0, Space::default()), Vec::new(), Config::default());
            e.cursor = geom::v(100.0, 50.0);
            let id = e.add_picture("pictures/red.png".into(), 40, 20, None, false).unwrap();
            e.doc.get_mut(id).unwrap().picture.as_mut().unwrap().mode = mode;
            e.prepare();
            let o = e.doc.get(id).unwrap().clone();
            let g = e.geo(id).unwrap();
            let mut s = surfaces::raster_n32_premul((200, 100)).unwrap();
            s.canvas().clear(Color::WHITE);
            draw_picture(s.canvas(), &o, g, &dir);
            let info = ImageInfo::new_n32_premul((200, 100), None);
            let mut px = vec![0u8; 200 * 100 * 4];
            assert!(s.read_pixels(&info, &mut px, 200 * 4, (0, 0)));
            // The picture's middle (100, 50) is red (BGRA on Windows' N32, RGBA elsewhere: red is
            // the one channel that is high, whichever end it is at).
            let at = (50 * 200 + 100) * 4;
            let (a, b, c) = (px[at], px[at + 1], px[at + 2]);
            assert!(b < 40 && ((a > 200 && c < 40) || (c > 200 && a < 40)), "{mode:?}: the picture's middle is {:?}", &px[at..at + 4]);
            // Far from it, the white background.
            let out = (5 * 200 + 5) * 4;
            assert_eq!(&px[out..out + 3], &[255, 255, 255], "{mode:?}: outside the picture");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
