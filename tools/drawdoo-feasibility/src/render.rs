//! Drawing the shape model with Skia on the processor (Umodo's choice for its overlay menus), and the
//! editing marks of the plan: points in their three states, the insert dots, the popup scroll bar.

use crate::geom::{self, Sample, Shape, V};
use skia_safe::{
    Canvas, Color, Color4f, Font, FontMgr, FontStyle, Paint, PaintStyle, Path, PathBuilder, Point, Rect, Typeface, font::Edging,
};

pub fn hsva(h: f32, s: f32, v: f32, a: f32) -> Color4f {
    let h = (h.rem_euclid(360.0)) / 60.0;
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
    Color4f::new(r + m, g + m, b + m, a)
}

pub fn paint(c: Color4f) -> Paint {
    let mut p = Paint::new(c, None);
    p.set_anti_alias(true);
    p
}

fn pnt(p: V) -> Point {
    Point::new(p.x as f32, p.y as f32)
}

/// The stroke as one path: a circle at each sample plus the quad between neighbouring circles' tangent
/// points, all turning the same way, filled with the non-zero rule: their union, so a see-through
/// stroke that crosses itself is not darker where it crosses.
pub fn stroke_path(samples: &[Sample], closed: bool) -> Path {
    let mut b = PathBuilder::new();
    for s in samples {
        b.add_circle(pnt(s.p), (s.w / 2.0) as f32, None);
    }
    for mut q in geom::hull_quads(samples, closed) {
        if geom::signed_area(&q) < 0.0 {
            q.reverse();
        }
        let pts: Vec<Point> = q.iter().map(|&p| pnt(p)).collect();
        b.add_polygon(&pts, true);
    }
    b.detach()
}

/// A shape ready to draw: its stroke (and arrow head) as paths, and its samples for hit testing.
pub struct Built {
    pub stroke: Path,
    pub head: Option<Path>,
    pub samples: Vec<Sample>,
}

/// How the curve is cut into samples: every pixel (the first try), or as few as keep it within a
/// fifth of a pixel.
pub static ADAPTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn build(shape: &Shape) -> Built {
    let segs = geom::pieces(shape);
    let mut samples = if segs.is_empty() {
        shape.pts.iter().map(|p| Sample { p: p.p, w: p.thick }).collect()
    } else if ADAPTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        geom::flatten_adaptive(&segs, 0.2)
    } else {
        geom::flatten(&segs, 1.0)
    };
    let all = samples.clone();
    let mut head = None;
    if shape.arrow && !shape.closed && samples.len() > 2 {
        let end = shape.pts.last().map(|p| p.thick).unwrap_or(2.0);
        if let Some(h) = geom::arrow_head(&mut samples, end) {
            let mut b = PathBuilder::new();
            b.add_polygon(&[pnt(h.tip), pnt(h.left), pnt(h.right)], true);
            head = Some(b.detach());
        }
    }
    Built { stroke: stroke_path(&samples, shape.closed), head, samples: all }
}

/// The centre line as Skia's own curves (conics and cubics), for Skia's stroker: a baseline of one
/// width per object.
pub fn centerline(shape: &Shape) -> Path {
    let mut b = PathBuilder::new();
    let segs = geom::pieces(shape);
    if let Some(first) = segs.first() {
        b.move_to(pnt(first.piece.at(0.0)));
    }
    for s in &segs {
        match s.piece {
            geom::Piece::Line(_, e) => {
                b.line_to(pnt(e));
            }
            geom::Piece::Cubic(_, h1, h2, e) => {
                b.cubic_to(pnt(h1), pnt(h2), pnt(e));
            }
            geom::Piece::Conic(_, c, e, w) => {
                b.conic_to(pnt(c), pnt(e), w as f32);
            }
        }
    }
    if shape.closed {
        b.close();
    }
    b.detach()
}

/// Draws a built shape. `halo`: a thin dark edge around it, so a light stroke stays visible on a light
/// background (the plan's default colour is white).
pub fn draw_built(canvas: &Canvas, b: &Built, color: Color4f, halo: bool) {
    if halo {
        let mut edge = paint(Color4f::new(0.0, 0.0, 0.0, 0.55 * color.a));
        edge.set_style(PaintStyle::Stroke);
        edge.set_stroke_width(2.0);
        canvas.draw_path(&b.stroke, &edge);
        if let Some(h) = &b.head {
            canvas.draw_path(h, &edge);
        }
    }
    let fill = paint(color);
    canvas.draw_path(&b.stroke, &fill);
    if let Some(h) = &b.head {
        canvas.draw_path(h, &fill);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PointState {
    Unselected,
    Selected,
    Active,
}

/// A point mark as the plan describes it: 6 px subtle grey (unselected), 12 px brighter (selected),
/// 12 px pale yellow (active); `insert`: a pale blue dot in its middle (extremities). `halo`: a thin
/// dark ring around it, for light backgrounds.
pub fn draw_point(canvas: &Canvas, p: V, state: PointState, insert: bool, halo: bool) {
    let (d, fill, border) = match state {
        PointState::Unselected => (6.0, Color4f::new(0.62, 0.62, 0.62, 0.45), Color4f::new(0.80, 0.80, 0.80, 0.75)),
        PointState::Selected => (12.0, Color4f::new(0.85, 0.85, 0.85, 0.80), Color4f::new(0.97, 0.97, 0.97, 0.95)),
        PointState::Active => (12.0, Color4f::new(0.98, 0.92, 0.55, 0.85), Color4f::new(1.0, 0.97, 0.75, 1.0)),
    };
    let r = d / 2.0;
    if halo {
        let mut h = paint(Color4f::new(0.0, 0.0, 0.0, 0.6));
        h.set_style(PaintStyle::Stroke);
        h.set_stroke_width(1.5);
        canvas.draw_circle(pnt(p), r + 1.2, &h);
    }
    canvas.draw_circle(pnt(p), r, &paint(fill));
    let mut b = paint(border);
    b.set_style(PaintStyle::Stroke);
    b.set_stroke_width(1.0);
    canvas.draw_circle(pnt(p), r - 0.5, &b);
    if insert {
        canvas.draw_circle(pnt(p), 2.5, &paint(Color4f::new(0.62, 0.80, 1.0, 1.0)));
    }
}

/// The small dot that shows where a click would insert: blue at an extremity, green on a curve.
pub fn draw_insert_dot(canvas: &Canvas, p: V, on_curve: bool) {
    let c = if on_curve { Color4f::new(0.62, 0.95, 0.66, 1.0) } else { Color4f::new(0.62, 0.80, 1.0, 1.0) };
    canvas.draw_circle(pnt(p), 3.5, &paint(c));
}

thread_local! {
    static FACE: Typeface = {
        let mgr = FontMgr::new();
        mgr.match_family_style("Segoe UI", FontStyle::normal())
            .or_else(|| mgr.legacy_make_typeface(None, FontStyle::normal()))
            .expect("a font")
    };
}

pub fn font(size: f32) -> Font {
    FACE.with(|f| {
        let mut font = Font::from_typeface(f.clone(), size);
        font.set_edging(Edging::AntiAlias);
        font
    })
}

pub fn text(canvas: &Canvas, s: &str, at: V, size: f32, color: Color4f) {
    canvas.draw_str(s, pnt(at), &font(size), &paint(color));
}

/// The popup scroll bar: 300 px tall across the pointer, the value's number on top, a circle where the
/// pointer is; with several different values, a small mark per point and "Various".
pub fn draw_popup_bar(canvas: &Canvas, x: f32, top: f32, frac: &[f32], pointer_frac: f32) {
    let h = 300.0;
    let bar = Rect::from_xywh(x - 5.0, top, 10.0, h);
    canvas.draw_round_rect(bar, 5.0, 5.0, &paint(Color4f::new(0.85, 0.85, 0.85, 0.28)));
    let y_of = |f: f32| top + h * (1.0 - f);
    let label = if frac.len() == 1 {
        format!("{:.0}", frac[0] * 30.0)
    } else {
        for &f in frac {
            canvas.draw_circle((x, y_of(f)), 3.0, &paint(Color4f::new(0.95, 0.95, 0.95, 0.9)));
        }
        "Various".to_string()
    };
    let f = font(14.0);
    let w = f.measure_str(&label, None).0;
    canvas.draw_str(&label, (x - w / 2.0, top - 10.0), &f, &paint(Color4f::new(1.0, 1.0, 1.0, 0.95)));
    canvas.draw_circle((x, y_of(pointer_frac)), 7.0, &paint(Color4f::new(0.97, 0.97, 0.97, 1.0)));
}

pub fn clear(canvas: &Canvas, c: Color) {
    canvas.clear(c);
}
