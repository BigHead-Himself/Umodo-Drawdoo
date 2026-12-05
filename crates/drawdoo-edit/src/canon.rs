//! Drawdoo's objects as draw-core's canonical shapes (research, 2026-12-04, branch
//! research-core-drawing-service): anchors on the curve with explicit handles, widths per anchor, looks. This is
//! what a thin Drawdoo would hand the core: draw-core draws it without knowing curvature, roundness or
//! Drawdoo's automatic handles, which stay Drawdoo's ways of moving anchors and handles (kept in `ext`).
//!
//! - Each piece of Drawdoo's curve (`geom::pieces`) becomes one edge: a line (no handles), a cubic (its two
//!   handles), or a rounded corner's conic arc, cut at its middle into two cubics (the arc's middle becomes an
//!   anchor; error under 0.03 % of the radius for a circle's quarter).
//! - An arrow: the shaft cut where Drawdoo cuts it, and the head as a second, closed shape.
//! - Drawdoo's thin edge round every stroke (value 30 on light colours, 70 on dark) becomes a 1 px glow.

use crate::editor::make_geo;
use crate::geom::{self, Piece, V, v};
use crate::model::{Object, ObjectExt};
use draw_core::shape::{Anchor, Cap, Glow, Look, PictureFill, Rgbai, Shape};
use serde_json::json;

/// HSVA as Drawdoo stores it (hue 0-360, the rest 0-100) to straight RGBA 0-1.
pub fn rgba(c: [f64; 4]) -> [f32; 4] {
    let (h, s, val) = ((c[0].rem_euclid(360.0)) / 60.0, (c[1] / 100.0).clamp(0.0, 1.0), (c[2] / 100.0).clamp(0.0, 1.0));
    let ch = val * s;
    let x = ch * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (ch, x, 0.0),
        1 => (x, ch, 0.0),
        2 => (0.0, ch, x),
        3 => (0.0, x, ch),
        4 => (x, 0.0, ch),
        _ => (ch, 0.0, x),
    };
    let m = val - ch;
    [(r + m) as f32, (g + m) as f32, (b + m) as f32, (c[3] / 100.0).clamp(0.0, 1.0) as f32]
}

/// Drawdoo's edge colour (render.rs `edge_of`): value 30 round light colours, 70 round dark ones.
pub fn edge_of(c: [f64; 4]) -> [f64; 4] {
    [c[0], c[1], if c[2] >= 50.0 { 30.0 } else { 70.0 }, c[3]]
}

/// A conic arc as one cubic (exact at the middle for a circular arc).
pub fn conic_cubic(a: V, c: V, b: V, w: f64) -> [V; 4] {
    let k = 4.0 * w / (3.0 * (1.0 + w));
    [a, a + (c - a) * k, b + (c - b) * k, b]
}

/// A conic arc cut at its middle: two conics (start, control, end, weight).
pub fn split_conic(a: V, c: V, b: V, w: f64) -> ((V, V, V, f64), (V, V, V, f64)) {
    let m = (a + c * (2.0 * w) + b) * (1.0 / (2.0 * (1.0 + w)));
    let c1 = (a + c * w) * (1.0 / (1.0 + w));
    let c2 = (c * w + b) * (1.0 / (1.0 + w));
    let w1 = ((1.0 + w) / 2.0).sqrt();
    ((a, c1, m, w1), (m, c2, b, w1))
}

/// One edge of the canonical curve: its cubic and the widths at its ends.
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub c: [V; 4],
    pub w: [f64; 2],
}

/// Drawdoo's curve as cubic edges.
pub fn edges(o: &Object) -> Vec<Edge> {
    let g = o.gpts();
    let segs = geom::pieces(&g, o.closed);
    let mut out = Vec::with_capacity(segs.len() + 4);
    for s in &segs {
        match s.piece {
            Piece::Line(a, b) => out.push(Edge { c: [a, a, b, b], w: [s.w[0], s.w[2]] }),
            Piece::Cubic(a, b, c, d) => out.push(Edge { c: [a, b, c, d], w: [s.w[0], s.w[2]] }),
            Piece::Conic(a, c, b, w) => {
                let (l, r) = split_conic(a, c, b, w);
                out.push(Edge { c: conic_cubic(l.0, l.1, l.2, l.3), w: [s.w[0], s.w[1]] });
                out.push(Edge { c: conic_cubic(r.0, r.1, r.2, r.3), w: [s.w[1], s.w[2]] });
            }
        }
    }
    out
}

fn pt(p: V) -> [f64; 2] {
    [p.x, p.y]
}

/// Anchors from consecutive edges (closed: the last edge ends where the first starts).
fn anchors_of(id0: u64, edges: &[Edge], closed: bool) -> Vec<Anchor> {
    let n = edges.len();
    let mut out = Vec::with_capacity(n + 1);
    for (k, e) in edges.iter().enumerate() {
        let mut a = Anchor::new(id0 + k as u64, e.c[0].x, e.c[0].y, e.w[0] as f32);
        a.hout = pt(e.c[1] - e.c[0]);
        if k > 0 {
            let p = &edges[k - 1];
            a.hin = pt(p.c[2] - p.c[3]);
        } else if closed {
            let p = &edges[n - 1];
            a.hin = pt(p.c[2] - p.c[3]);
        }
        out.push(a);
    }
    if !closed && let Some(e) = edges.last() {
        let mut a = Anchor::new(id0 + n as u64, e.c[3].x, e.c[3].y, e.w[1] as f32);
        a.hin = pt(e.c[2] - e.c[3]);
        out.push(a);
    }
    out
}

/// What the converter keeps in the shape's `ext["drawdoo"]`, so Drawdoo can rebuild its own model if no other
/// app changed the anchors: the object (as Drawdoo stores it) and a signature of the anchors it made.
pub fn signature(anchors: &[Anchor]) -> u64 {
    // FNV-1a over the anchors' positions and handles (to 1/1000 px).
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for a in anchors {
        for v in [a.p[0], a.p[1], a.hin[0], a.hin[1], a.hout[0], a.hout[1]] {
            let q = (v * 1000.0).round() as i64;
            for b in q.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    h
}

/// The object as canonical shapes: the curve (or a lone point), then its arrow head if it has one. `ext`:
/// keep Drawdoo's own model in the first shape's `ext["drawdoo"]`. Pictures: `tex` is the picture's index
/// among the drawing's textures.
pub fn shapes(o: &Object, scale: f64, ext: bool, tex: Option<u32>) -> Vec<Shape> {
    let closed = o.is_closed_shape();
    let mut col = rgba(o.color);
    let alpha = col[3];
    col[3] = alpha;
    let e = rgba(edge_of(o.color));
    let edge = Glow { size: (1.0 * scale) as f32, color: [e[0], e[1], e[2], alpha] };
    let mut look = Look::default();
    look.stroke = Rgbai { c: col, i: 1.0 };
    look.fill = o.fill.filter(|f| f[3] > 0.0).map(|f| Rgbai { c: rgba(f), i: 1.0 }).unwrap_or(Rgbai::NONE);
    look.glow = edge;
    look.cap = Cap::Round;
    let mut out = Vec::new();
    let id0 = o.id * 10_000;
    if o.points.len() == 1 {
        let p = &o.points[0];
        let mut s = Shape::new(o.id, false, vec![Anchor::new(id0, p.x, p.y, p.thickness as f32)], look);
        s.name = o.name.clone();
        if ext {
            let sig = signature(&s.anchors);
            s.ext.insert("drawdoo".into(), json!({ "object": o, "sig": sig }));
        }
        out.push(s);
    } else if o.points.len() >= 2 {
        let mut es = edges(o);
        let mut head = None;
        if o.arrow && !closed {
            let g = make_geo(o, scale);
            if let (Some(h), Some(cut)) = (g.head, g.shaft.last().map(|s| s.p)) {
                // Cut the edges where Drawdoo's shaft stops.
                let mut best = (f64::MAX, 0usize, 1.0f64);
                for (k, ed) in es.iter().enumerate().rev() {
                    let t = geom::cubic_nearest_t(ed.c, cut);
                    let d = geom::bez(ed.c, t).dist(cut);
                    if d < best.0 {
                        best = (d, k, t);
                    }
                    if d < 0.05 {
                        break;
                    }
                }
                let (_, k, t) = best;
                let (first, _) = geom::split_cubic(es[k].c, t);
                let w = es[k].w[0] + (es[k].w[1] - es[k].w[0]) * t;
                es.truncate(k + 1);
                es[k] = Edge { c: first, w: [es[k].w[0], w] };
                head = Some(h);
            }
        }
        let anchors = anchors_of(id0, &es, closed);
        let mut s = Shape::new(o.id, closed, anchors, look.clone());
        s.name = o.name.clone();
        if let (Some(p), Some(t)) = (&o.picture, tex) {
            let frame = p.frame.map(|f| [f[0], f[1], f[2]]);
            s.look.picture = Some(PictureFill { tex: t, frame, opacity: (p.opacity / 100.0) as f32 });
            if frame.is_none() && p.tex.len() == o.points.len() && s.anchors.len() == o.points.len() {
                for (a, uv) in s.anchors.iter_mut().zip(&p.tex) {
                    a.uv = Some([(uv[0] / p.w.max(1) as f64) as f32, (uv[1] / p.h.max(1) as f64) as f32]);
                }
            }
        }
        if ext {
            let sig = signature(&s.anchors);
            s.ext.insert("drawdoo".into(), json!({ "object": o, "sig": sig }));
        }
        out.push(s);
        if let Some(h) = head {
            let pts = h.outline();
            let anchors: Vec<Anchor> = pts.iter().enumerate().map(|(i, p)| Anchor::new(id0 + 5_000 + i as u64, p.x, p.y, 0.0)).collect();
            let mut hl = look.clone();
            hl.fill = look.stroke;
            hl.stroke = Rgbai::NONE;
            let mut hs = Shape::new(head_id(o.id), true, anchors, hl);
            hs.name = format!("{} (head)", o.name);
            out.push(hs);
        }
    }
    out
}

/// The object back from canonical shapes, when Drawdoo made them and nobody changed their anchors since:
/// Some(its own model), else None (another app edited it: Drawdoo would then rebuild points from anchors).
pub fn restore(s: &Shape) -> Option<Object> {
    let d = s.ext.get("drawdoo")?;
    let sig = d.get("sig")?.as_u64()?;
    if sig != signature(&s.anchors) {
        return None;
    }
    serde_json::from_value(d.get("object")?.clone()).ok()
}

/// The id of an object's arrow-head shape (the object's id with bit 40 set: never another object's).
pub fn head_id(object: u64) -> u64 {
    object | (1 << 40)
}

/// Helper for tests: a point.
pub fn vp(x: f64, y: f64) -> V {
    v(x, y)
}
