//! Drawing with Skia: the objects (each stroke one path, the union of its
//! sample circles and the hulls between them, so a see-through stroke is not
//! darker where it crosses itself), the thin edge that keeps every colour
//! visible (dark at value 30 on light objects, light at 70 on dark ones, same
//! hue and saturation), the plan's point marks, insert dots, the popup bar,
//! batch circle, menus, colour panel, text fields and short notes.

use drawdoo_core::editor::{ColorPanel, Editor, Geo, HSVA_MAX, Hint, Menu, PointState, PopupView, TextField};
use drawdoo_core::geom::{self, Sample, V};
use drawdoo_core::model::{Id, Object};
use skia_safe::{Canvas, Color4f, Font, FontMgr, FontStyle, Paint, PaintStyle, Path, PathBuilder, Point, RRect, Rect, TileMode, Typeface, font::Edging, gradient};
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

fn head_path(h: &geom::Head, grow: f64) -> Path {
    let mut b = PathBuilder::new();
    if grow <= 0.0 {
        b.add_polygon(&[pt(h.tip), pt(h.left), pt(h.right)], true);
        return b.detach();
    }
    // Each corner pushed out from the middle by `grow`.
    let c = (h.tip + h.left + h.right) * (1.0 / 3.0);
    let out = |p: V| p + (p - c).norm() * (grow * 1.6);
    b.add_polygon(&[pt(out(h.tip)), pt(out(h.left)), pt(out(h.right))], true);
    b.detach()
}

struct Cached {
    rev: u64,
    fill: Path,
    edge: Path,
    head: Option<(Path, Path)>,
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

fn text_w(s: &str, size: f32, bold: bool) -> f32 {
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
    cache: HashMap<Id, Cached>,
}

impl Renderer {
    /// Forgets the paths of objects that are gone.
    pub fn retain(&mut self, live: &[Id]) {
        self.cache.retain(|id, _| live.contains(id));
    }

    pub fn object(&mut self, c: &Canvas, o: &Object, g: &Geo, rev: u64, scale: f64) {
        let e = self.cache.entry(o.id).or_insert_with(|| Cached { rev: u64::MAX, fill: Path::new(), edge: Path::new(), head: None });
        if e.rev != rev {
            let closed = o.is_closed_shape();
            e.fill = stroke_path(&g.shaft, closed, 0.0);
            e.edge = stroke_path(&g.shaft, closed, 1.0 * scale);
            e.head = g.head.as_ref().map(|h| (head_path(h, 0.0), head_path(h, 1.0 * scale)));
            e.rev = rev;
        }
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
        if let Some((_, he)) = &e.head {
            c.draw_path(he, &edge);
        }
        c.draw_path(&e.fill, &fill);
        if let Some((hf, _)) = &e.head {
            c.draw_path(hf, &fill);
        }
        if layer {
            c.restore();
        }
    }

    /// A free-hand stroke while it is drawn.
    pub fn preview(&self, c: &Canvas, raw: &[V], w: f64, scale: f64) {
        let s: Vec<Sample> = raw.iter().map(|&p| Sample { p, w, edge: 0 }).collect();
        c.draw_path(&stroke_path(&s, false, scale), &paint(hsv(0.0, 0.0, 30.0, 100.0)));
        c.draw_path(&stroke_path(&s, false, 0.0), &paint(hsv(0.0, 0.0, 100.0, 100.0)));
    }
}

/// One point mark: 6 px subtle grey (unselected), 12 px brighter (selected),
/// 12 px pale yellow (active), with a thin dark ring; `insert`: the pale blue
/// dot of an extremity whose insert zone the pointer is in.
pub fn mark(c: &Canvas, p: V, state: PointState, insert: bool, s: f64) {
    let (d, fill, border, edge) = match state {
        PointState::Unselected => (6.0, rgba(0.62, 0.62, 0.62, 0.45), rgba(0.80, 0.80, 0.80, 0.75), rgba(0.30, 0.30, 0.30, 0.55)),
        PointState::Selected => (12.0, rgba(0.85, 0.85, 0.85, 0.80), rgba(0.97, 0.97, 0.97, 0.95), rgba(0.30, 0.30, 0.30, 0.75)),
        PointState::Active => (12.0, rgba(0.98, 0.92, 0.55, 0.85), rgba(1.0, 0.97, 0.75, 1.0), rgba(0.30, 0.28, 0.17, 0.80)),
    };
    let r = (d / 2.0 * s) as f32;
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

/// The points of one object.
pub fn marks(c: &Canvas, o: &Object, ed: &Editor, s: f64) {
    let ext = match ed.hint {
        Some(Hint::Extremity(at)) => Some(at),
        _ => None,
    };
    // Unselected first, so the selected and active ones sit on top.
    for pass in 0..2 {
        for p in &o.points {
            let st = ed.point_state(p.id);
            if (st == PointState::Unselected) != (pass == 0) {
                continue;
            }
            mark(c, p.p(), st, ext.is_some_and(|e| e.dist(p.p()) < 0.5), s);
        }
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

pub fn menu(c: &Canvas, m: &Menu, cursor: V, s: f64) {
    let s32 = s as f32;
    let r = r4(m.rect);
    panel(c, r, s32);
    text(c, &m.title, r.left + 14.0 * s32, r.top + 23.0 * s32, 14.0 * s32, TEXT, true);
    for it in &m.items {
        let row = r4(it.rect);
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

pub fn color_panel(c: &Canvas, p: &ColorPanel, cursor: V) {
    let s = p.scale as f32;
    let r = r4(p.rect);
    panel(c, r, s);
    text(c, "Colour", r.left + 12.0 * s, r.top + 30.0 * s, 14.0 * s, TEXT, true);
    let sw = Rect::from_xywh(r.left + 74.0 * s, r.top + 15.0 * s, 46.0 * s, 20.0 * s);
    c.draw_round_rect(sw, 4.0 * s, 4.0 * s, &paint(hsv(p.hsva[0], p.hsva[1], p.hsva[2], p.hsva[3])));
    let mut ring = paint(BORDER);
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(s);
    c.draw_round_rect(sw, 4.0 * s, 4.0 * s, &ring);
    text(c, if p.locked { "S, V, A locked" } else { "unlocked" }, r.left + 130.0 * s, r.top + 30.0 * s, 11.5 * s, DIM, false);
    padlock(c, r4(p.lock), p.locked, s);
    let names = ["H", "S", "V", "A"];
    for i in 0..4 {
        let enabled = i == 0 || !p.locked;
        let t = r4(p.tracks[i]);
        text(c, names[i], r.left + 14.0 * s, t.center_y() + 5.0 * s, 13.0 * s, if enabled { TEXT } else { DIM }, true);
        // The track shows what moving along it gives.
        let steps: Vec<Color4f> = (0..=12)
            .map(|k| {
                let f = k as f64 / 12.0;
                let mut col = p.hsva;
                col[i] = f * HSVA_MAX[i];
                if i == 0 {
                    col[1] = col[1].max(60.0);
                    col[2] = col[2].max(60.0);
                }
                col[3] = if i == 3 { col[3] } else { 100.0 };
                hsv(col[0], col[1], col[2], col[3])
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
        c.draw_round_rect(t, 4.0 * s, 4.0 * s, &gp);
        let f = (p.hsva[i] / HSVA_MAX[i]) as f32;
        let kx = t.left + f * t.width();
        c.draw_circle((kx, t.center_y()), 7.0 * s, &paint(rgba(0.10, 0.10, 0.11, 1.0)));
        c.draw_circle((kx, t.center_y()), 5.5 * s, &paint(if enabled { TEXT } else { DIM }));
        let fr = r4(p.fields[i]);
        c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &paint(KEYBOX));
        let editing = p.editing.as_ref().filter(|(k, _, _)| *k == i);
        let val = match editing {
            Some((_, t, _)) => t.clone(),
            None => format!("{:.0}", p.hsva[i]),
        };
        if let Some((_, _, all)) = editing {
            let mut b = paint(ACCENT);
            b.set_style(PaintStyle::Stroke);
            b.set_stroke_width(s);
            c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &b);
            if *all {
                let w = text_w(&val, 13.0 * s, false);
                c.draw_rect(Rect::from_xywh(fr.left + 7.0 * s, fr.top + 4.0 * s, w + 2.0 * s, fr.height() - 8.0 * s), &paint(rgba(0.98, 0.92, 0.55, 0.30)));
            }
        }
        let w = text(c, &val, fr.left + 8.0 * s, fr.bottom - 7.0 * s, 13.0 * s, if enabled { TEXT } else { DIM }, false);
        if editing.is_some() {
            c.draw_line((fr.left + 9.0 * s + w, fr.top + 5.0 * s), (fr.left + 9.0 * s + w, fr.bottom - 5.0 * s), &paint(ACCENT));
        }
    }
    let d = r4(p.default);
    let hover = cursor.x >= p.default[0] && cursor.x < p.default[0] + p.default[2] && cursor.y >= p.default[1] && cursor.y < p.default[1] + p.default[3];
    c.draw_round_rect(d, 5.0 * s, 5.0 * s, &paint(if hover { rgba(0.30, 0.31, 0.33, 1.0) } else { rgba(0.22, 0.23, 0.25, 1.0) }));
    let w = text_w("DEFAULT", 12.5 * s, true);
    text(c, "DEFAULT", d.center_x() - w / 2.0, d.bottom - 10.0 * s, 12.5 * s, TEXT, true);
}

pub fn text_field(c: &Canvas, t: &TextField, s: f64) {
    let s = s as f32;
    let r = r4(t.rect);
    panel(c, r, s);
    text(c, &t.title, r.left + 12.0 * s, r.top + 22.0 * s, 12.5 * s, DIM, false);
    let fr = Rect::from_xywh(r.left + 10.0 * s, r.top + 30.0 * s, r.width() - 20.0 * s, 30.0 * s);
    c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &paint(KEYBOX));
    let mut b = paint(ACCENT);
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(s);
    c.draw_round_rect(fr, 4.0 * s, 4.0 * s, &b);
    let size = 14.0 * s;
    if t.all && !t.text.is_empty() {
        let w = text_w(&t.text, size, false);
        c.draw_rect(Rect::from_xywh(fr.left + 7.0 * s, fr.top + 5.0 * s, w + 2.0 * s, fr.height() - 10.0 * s), &paint(rgba(0.98, 0.92, 0.55, 0.30)));
    }
    text(c, &t.text, fr.left + 8.0 * s, fr.bottom - 9.0 * s, size, TEXT, false);
    let before: String = t.text.chars().take(t.caret).collect();
    let cx = fr.left + 8.5 * s + text_w(&before, size, false);
    c.draw_line((cx, fr.top + 6.0 * s), (cx, fr.bottom - 6.0 * s), &paint(ACCENT));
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
