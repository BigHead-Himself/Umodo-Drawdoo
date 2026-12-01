//! The shape model as plain math (no drawing, no system code), as tested in
//! `tools/drawdoo-feasibility`:
//! - closed objects: every point is a corner OUTSIDE the curve; its curvature
//!   rounds the corner, 0 = sharp, 1 = the corner's arc reaches the middle of
//!   both edges. Each corner is one rational quadratic Bezier (a conic arc), so
//!   4 corners at curvature 1 are an EXACT ellipse (a circle for a square);
//! - open objects: every point is ON the curve; its curvature is how smoothly
//!   the curve passes through it, 0 = a sharp corner, 1 = smooth (handles along
//!   the bisector, a third of each neighbouring chord long);
//! - negative curvature (down to -1) pinches a point instead of rounding it, a
//!   funnel: the curve comes to a cusp AT the point, its two sides bowed in
//!   (both handles along the axis toward the neighbours). On a closed object
//!   the corner becomes such a spike and its two edges curves; on a straight
//!   run there is nothing to pinch, so it stays straight;
//! - width: each point has a thickness, interpolated along the curve;
//! - free-hand lines: samples -> fitted points (corners found, points added
//!   where the curve strays).
//!
//! The curve between point i and the next is "edge i". On a closed object the
//! first half of corner i's arc belongs to edge i-1 and the second half to
//! edge i, so every piece of the curve belongs to exactly one edge.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct V {
    pub x: f64,
    pub y: f64,
}

pub const fn v(x: f64, y: f64) -> V {
    V { x, y }
}

impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        v(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        v(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for V {
    type Output = V;
    fn mul(self, k: f64) -> V {
        v(self.x * k, self.y * k)
    }
}
impl Neg for V {
    type Output = V;
    fn neg(self) -> V {
        v(-self.x, -self.y)
    }
}

impl V {
    pub fn dot(self, o: V) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: V) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn dist(self, o: V) -> f64 {
        (self - o).len()
    }
    pub fn norm(self) -> V {
        let l = self.len();
        if l < 1e-12 { v(0.0, 0.0) } else { self * (1.0 / l) }
    }
    /// A quarter turn (clockwise on a screen, where y grows downwards).
    pub fn perp(self) -> V {
        v(-self.y, self.x)
    }
    /// To the left of this direction as seen on a screen (y downwards): up for
    /// a direction to the right.
    pub fn left(self) -> V {
        v(self.y, -self.x)
    }
    pub fn lerp(self, o: V, t: f64) -> V {
        self + (o - self) * t
    }
    pub fn rotate(self, a: f64) -> V {
        let (s, c) = a.sin_cos();
        v(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}

/// A point of the model as the geometry sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GPt {
    pub p: V,
    pub thick: f64,
    pub curv: f64,
    /// Even corners: the curve through the point reaches as far along both of
    /// its sides, by the shorter one (a rounded rectangle's corners all look
    /// alike, round, not stretched along the longer side). Free corners (false):
    /// each side by its own length, so a rectangle at curvature 1 is its ellipse.
    pub even: bool,
}

pub fn gpt(x: f64, y: f64, thick: f64, curv: f64) -> GPt {
    GPt { p: v(x, y), thick, curv, even: false }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line(V, V),
    /// Start, handle, handle, end.
    Cubic(V, V, V, V),
    /// Start, corner (control point), end, weight: a conic arc.
    Conic(V, V, V, f64),
}

impl Piece {
    pub fn at(&self, t: f64) -> V {
        match *self {
            Piece::Line(a, b) => a.lerp(b, t),
            Piece::Cubic(a, b, c, d) => {
                let u = 1.0 - t;
                a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
            }
            Piece::Conic(a, c, b, w) => conic_at(a, c, b, w, t),
        }
    }
    fn control_len(&self) -> f64 {
        match *self {
            Piece::Line(a, b) => (b - a).len(),
            Piece::Cubic(a, b, c, d) => (b - a).len() + (c - b).len() + (d - c).len(),
            Piece::Conic(a, c, b, _) => (c - a).len() + (b - c).len(),
        }
    }
}

pub fn conic_at(a: V, c: V, b: V, w: f64, t: f64) -> V {
    let u = 1.0 - t;
    let (k0, k1, k2) = (u * u, 2.0 * w * u * t, t * t);
    (a * k0 + c * k1 + b * k2) * (1.0 / (k0 + k1 + k2))
}

/// A piece of the curve, the width at its start, middle and end, and the edge
/// each half belongs to.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub piece: Piece,
    pub w: [f64; 3],
    pub edge: [usize; 2],
}

impl Seg {
    pub fn width(&self, t: f64) -> f64 {
        if t < 0.5 { self.w[0] + (self.w[1] - self.w[0]) * 2.0 * t } else { self.w[1] + (self.w[2] - self.w[1]) * (2.0 * t - 1.0) }
    }
    pub fn edge_at(&self, t: f64) -> usize {
        if t < 0.5 { self.edge[0] } else { self.edge[1] }
    }
}

/// The curve of an object as pieces (empty for a lone point). A closed object
/// needs 3 points or more; with fewer it is drawn as an open one.
pub fn pieces(pts: &[GPt], closed: bool) -> Vec<Seg> {
    if closed && pts.len() >= 3 { closed_pieces(pts) } else { open_pieces(pts) }
}

/// How far along each edge a corner's arc starts, for curvature c: about c
/// times half the shorter edge while c is small (round corners of equal
/// radius, as a rounded rectangle has), and exactly half of each edge at c = 1
/// (where the arcs of neighbouring corners meet, so a rectangle becomes its
/// ellipse).
pub fn corner_reach(c: f64, half_a: f64, half_b: f64) -> (f64, f64) {
    let c = c.clamp(0.0, 1.0);
    let m = half_a.min(half_b);
    (c * (m * (1.0 - c) + half_a * c), c * (m * (1.0 - c) + half_b * c))
}

/// How long a pinched point's handles are at curvature -1: this share of how
/// far each neighbour lies along the pinch's axis.
pub const PINCH: f64 = 0.5;

/// The axis of a pinch at `p` between neighbours `a` and `b`: across the
/// curve's direction there, toward the side the neighbours are on (where a
/// funnel opens). Zero when the three points are in a straight line.
pub fn pinch_axis(a: V, p: V, b: V) -> V {
    let (u, w) = ((p - a).norm(), (b - p).norm());
    let d = u + w;
    if d.len() < 1e-9 {
        // A hairpin: the axis points back along it, at the neighbours.
        return ((a + b) * 0.5 - p).norm();
    }
    let ax = d.norm().perp();
    let mouth = (a + b) * 0.5 - p;
    let k = ax.dot(mouth);
    if k.abs() < 1e-9 * (1.0 + mouth.len()) {
        return v(0.0, 0.0);
    }
    if k < 0.0 { -ax } else { ax }
}

/// One corner of a closed object: its arc from `s` to `e` around the corner
/// `q` with weight `w`, the widths at s, q and e, and how far the curve turns
/// there (radians). A pinched corner (negative curvature) is a spike: `s`, `q`
/// and `e` are the point itself, and `pinch` holds the handles of the edge
/// coming in and of the edge going out.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub s: V,
    pub q: V,
    pub e: V,
    pub w: f64,
    pub ws: f64,
    pub wq: f64,
    pub we: f64,
    pub turn: f64,
    pub curv: f64,
    pub pinch: Option<(V, V)>,
}

impl Corner {
    pub fn sharp(&self) -> bool {
        (self.e - self.s).len() <= 1e-9
    }
    pub fn at(&self, t: f64) -> V {
        if self.sharp() { self.q } else { conic_at(self.s, self.q, self.e, self.w, t) }
    }
    pub fn width(&self, t: f64) -> f64 {
        if t < 0.5 { self.ws + (self.wq - self.ws) * 2.0 * t } else { self.wq + (self.we - self.wq) * (2.0 * t - 1.0) }
    }
}

pub fn corners(pts: &[GPt]) -> Vec<Corner> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (la, lb) = ((a.p - p.p).len(), (b.p - p.p).len());
        let (ua, ub) = ((a.p - p.p).norm(), (b.p - p.p).norm());
        let angle = ua.dot(ub).clamp(-1.0, 1.0).acos();
        let curv = p.curv.clamp(-1.0, 1.0);
        if curv < 0.0 {
            // A spike: the edges leave the point along the corner's bisector, into the corner.
            let ax = (ua + ub).norm();
            let k = -curv * PINCH;
            let (mut ka, mut kb) = ((a.p - p.p).dot(ax).max(0.0), (b.p - p.p).dot(ax).max(0.0));
            if p.even {
                ka = ka.min(kb);
                kb = ka;
            }
            let h_in = p.p + ax * (k * ka);
            let h_out = p.p + ax * (k * kb);
            let pinch = (ax.len() > 0.0).then_some((h_in, h_out));
            out.push(Corner { s: p.p, q: p.p, e: p.p, w: 1.0, ws: p.thick, wq: p.thick, we: p.thick, turn: std::f64::consts::PI - angle, curv, pinch });
            continue;
        }
        // Even corners: both sides reach by the shorter one (a round corner, however long the other side).
        let (ha, hb) = if p.even { (la.min(lb) / 2.0, la.min(lb) / 2.0) } else { (la / 2.0, lb / 2.0) };
        let (da, db) = corner_reach(curv, ha, hb);
        let s = p.p + ua * da;
        let e = p.p + ub * db;
        let ws = p.thick + (a.thick - p.thick) * if la > 0.0 { da / la } else { 0.0 };
        let we = p.thick + (b.thick - p.thick) * if lb > 0.0 { db / lb } else { 0.0 };
        // The weight that makes the arc circular when both reaches are equal: sin(half the corner's angle).
        let w = (angle / 2.0).sin();
        out.push(Corner { s, q: p.p, e, w, ws, wq: p.thick, we, turn: std::f64::consts::PI - angle, curv, pinch: None });
    }
    out
}

fn closed_pieces(pts: &[GPt]) -> Vec<Seg> {
    let n = pts.len();
    let cs = corners(pts);
    let mut out = Vec::new();
    for i in 0..n {
        let c = cs[i];
        if !c.sharp() {
            out.push(Seg { piece: Piece::Conic(c.s, c.q, c.e, c.w), w: [c.ws, c.wq, c.we], edge: [(i + n - 1) % n, i] });
        }
        let next = cs[(i + 1) % n];
        let w = [c.we, (c.we + next.ws) / 2.0, next.ws];
        if c.pinch.is_some() || next.pinch.is_some() {
            // An edge to or from a spike: a curve leaving the spike along its bisector.
            let (a, b) = (c.e, next.s);
            let h1 = c.pinch.map(|h| h.1).unwrap_or(a + (b - a) * (1.0 / 3.0));
            let h2 = next.pinch.map(|h| h.0).unwrap_or(b + (a - b) * (1.0 / 3.0));
            out.push(Seg { piece: Piece::Cubic(a, h1, h2, b), w, edge: [i, i] });
        } else if (next.s - c.e).len() > 1e-9 {
            out.push(Seg { piece: Piece::Line(c.e, next.s), w, edge: [i, i] });
        }
    }
    out
}

/// The direction a smooth curve takes through point i (the bisector of its two chords).
fn through(pts: &[GPt], i: usize) -> V {
    let a = (pts[i].p - pts[i - 1].p).norm();
    let b = (pts[i + 1].p - pts[i].p).norm();
    let d = a + b;
    if d.len() < 1e-9 { a.perp() } else { d.norm() }
}

/// The handles into and out of middle point i of an open curve: along the
/// curve's direction for curvature 0 to 1; for a pinch (below 0) both along
/// the axis toward the neighbours, so the curve comes to a cusp there.
fn handles(pts: &[GPt], i: usize) -> (V, V) {
    let (a, p, b) = (pts[i - 1].p, pts[i].p, pts[i + 1].p);
    let c = pts[i].curv.clamp(-1.0, 1.0);
    let even = pts[i].even;
    if c >= 0.0 {
        let d = through(pts, i);
        let (mut la, mut lb) = ((p - a).len(), (b - p).len());
        if even {
            la = la.min(lb);
            lb = la;
        }
        return (p - d * (c * la / 3.0), p + d * (c * lb / 3.0));
    }
    let ax = pinch_axis(a, p, b);
    let k = -c * PINCH;
    let (mut ka, mut kb) = ((a - p).dot(ax).max(0.0), (b - p).dot(ax).max(0.0));
    if even {
        ka = ka.min(kb);
        kb = ka;
    }
    (p + ax * (k * ka), p + ax * (k * kb))
}

fn open_pieces(pts: &[GPt]) -> Vec<Seg> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let hs: Vec<(V, V)> = (0..n).map(|i| if i == 0 || i == n - 1 { (pts[i].p, pts[i].p) } else { handles(pts, i) }).collect();
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (p, q) = (pts[i], pts[i + 1]);
        let mut h1 = hs[i].1;
        let mut h2 = hs[i + 1].0;
        // An end point aims at its neighbour's handle, so the curve leaves it smoothly.
        if i == 0 {
            h1 = p.p + (h2 - p.p) * (p.curv.clamp(0.0, 1.0) * 0.5);
        }
        if i + 1 == n - 1 {
            h2 = q.p + (h1 - q.p) * (q.curv.clamp(0.0, 1.0) * 0.5);
        }
        out.push(Seg { piece: Piece::Cubic(p.p, h1, h2, q.p), w: [p.thick, (p.thick + q.thick) / 2.0, q.thick], edge: [i, i] });
    }
    out
}

/// A point of the flattened curve, the width there, and the edge of the
/// polyline segment that ends at it (the first sample: of the one it starts).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub p: V,
    pub w: f64,
    pub edge: usize,
}

/// The curve as samples about `step` pixels apart.
pub fn flatten(segs: &[Seg], step: f64) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::new();
    for s in segs {
        let k = ((s.piece.control_len() / step).ceil() as usize).clamp(2, 4000);
        let first = if out.is_empty() { 0 } else { 1 };
        for j in first..=k {
            let t = j as f64 / k as f64;
            let tm = (j as f64 - 0.5).max(0.0) / k as f64;
            out.push(Sample { p: s.piece.at(t), w: s.width(t), edge: s.edge_at(tm) });
        }
    }
    out
}

/// The curve as few samples as keep it within `tol` pixels: each piece is
/// halved until the middle (and quarters) of each part lie within `tol` of its
/// chord, and at least at its middle, where the middle width sits.
pub fn flatten_adaptive(segs: &[Seg], tol: f64) -> Vec<Sample> {
    #[allow(clippy::too_many_arguments)]
    fn split(s: &Seg, t0: f64, t1: f64, p0: V, p1: V, tol: f64, depth: u32, out: &mut Vec<Sample>) {
        let tm = (t0 + t1) / 2.0;
        let pm = s.piece.at(tm);
        let (d, _) = dist_to_seg(pm, p0, p1);
        let q1 = s.piece.at((t0 + tm) / 2.0);
        let q3 = s.piece.at((tm + t1) / 2.0);
        let dq = dist_to_seg(q1, p0, p1).0.max(dist_to_seg(q3, p0, p1).0);
        if depth < 14 && (d > tol || dq > tol || t1 - t0 > 0.5) {
            split(s, t0, tm, p0, pm, tol, depth + 1, out);
            split(s, tm, t1, pm, p1, tol, depth + 1, out);
        } else {
            out.push(Sample { p: p1, w: s.width(t1), edge: s.edge_at(tm) });
        }
    }
    let mut out: Vec<Sample> = Vec::new();
    for s in segs {
        let p0 = s.piece.at(0.0);
        if out.is_empty() {
            out.push(Sample { p: p0, w: s.w[0], edge: s.edge[0] });
        }
        split(s, 0.0, 1.0, p0, s.piece.at(1.0), tol, 0, &mut out);
    }
    out
}

/// The samples of an object's curve, ready for drawing and hit testing: a
/// lone point is one sample.
pub fn samples(pts: &[GPt], closed: bool, tol: f64) -> Vec<Sample> {
    let segs = pieces(pts, closed);
    if segs.is_empty() {
        return pts.iter().map(|p| Sample { p: p.p, w: p.thick, edge: 0 }).collect();
    }
    flatten_adaptive(&segs, tol)
}

/// The arrow head of an open shape: the tip, the two back corners (barbs), and
/// the control point of its base, which curves in toward the tip.
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub tip: V,
    pub left: V,
    pub right: V,
    pub base: V,
}

/// How far the middle of an arrow head's base is pulled toward its tip, as a
/// share of the head's length.
pub const HEAD_NOTCH: f64 = 0.22;

impl Head {
    pub fn len(&self) -> f64 {
        let back = (self.left + self.right) * 0.5;
        (self.tip - back).len()
    }

    /// Its outline: the two sides and the base curved in toward the tip, each
    /// of the three corners a little rounded, as a polygon.
    pub fn outline(&self) -> Vec<V> {
        let len = self.len().max(1e-6);
        // The base: a quadratic from the right barb through `base` to the left one.
        let k = 10;
        let mut raw: Vec<V> = vec![self.tip];
        for j in 0..=k {
            let t = j as f64 / k as f64;
            let u = 1.0 - t;
            raw.push(self.right * (u * u) + self.base * (2.0 * u * t) + self.left * (t * t));
        }
        // Corners rounded: the tip, and the barbs (raw[1] and the last).
        let n = raw.len();
        let corners = [(0usize, 0.07 * len), (1, 0.06 * len), (n - 1, 0.06 * len)];
        let mut out: Vec<V> = Vec::with_capacity(n + 20);
        for (i, &p) in raw.iter().enumerate() {
            let Some(&(_, r)) = corners.iter().find(|c| c.0 == i) else {
                out.push(p);
                continue;
            };
            let prev = raw[(i + n - 1) % n];
            let next = raw[(i + 1) % n];
            let r = r.min(0.45 * (prev - p).len()).min(0.45 * (next - p).len());
            let a = p + (prev - p).norm() * r;
            let b = p + (next - p).norm() * r;
            for j in 0..=6 {
                let t = j as f64 / 6.0;
                let u = 1.0 - t;
                out.push(a * (u * u) + p * (2.0 * u * t) + b * (t * t));
            }
        }
        out
    }

    /// The same head with its base (the back, from barb to barb) `k` times as long: the glitch look
    /// draws its heads twice as wide, so their pixels still read as a head.
    pub fn widened(&self, k: f64) -> Head {
        let back = (self.left + self.right) * 0.5;
        Head { tip: self.tip, left: back + (self.left - back) * k, right: back + (self.right - back) * k, base: self.base }
    }

    /// Whether `q` lies inside the outline.
    pub fn contains(&self, q: V) -> bool {
        in_polygon(&self.outline(), q)
    }
}

/// Whether `q` lies inside the polygon (even-odd rule).
pub fn in_polygon(poly: &[V], q: V) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
        j = i;
    }
    c
}

/// Head size from the thickness of the point it sits on (the plan: the head
/// follows the end point).
pub fn head_len(thick: f64) -> f64 {
    8.0 + 3.2 * thick
}

/// The arrow head at the end of the samples; the samples are cut where the
/// shaft should stop (inside the head, past the middle of its curved-in base).
pub fn arrow_head(samples: &mut Vec<Sample>, thick_end: f64, scale: f64) -> Option<Head> {
    let n = samples.len();
    if n < 2 {
        return None;
    }
    let tip = samples[n - 1].p;
    let len = head_len(thick_end / scale.max(0.1)) * scale.max(0.1);
    // The place `d` back along the curve from the tip: the point, the sample before it, how far past that sample.
    let back_at = |s: &[Sample], d: f64| -> (V, usize, f64) {
        let mut acc = 0.0;
        for j in (0..s.len() - 1).rev() {
            let seg = (s[j + 1].p - s[j].p).len();
            if seg > 0.0 && acc + seg >= d {
                let t = 1.0 - (d - acc) / seg;
                return (s[j].p.lerp(s[j + 1].p, t), j, t);
            }
            acc += seg;
        }
        (s[0].p, 0, 0.0)
    };
    let (base, _, _) = back_at(samples, len);
    let dir = (tip - base).norm();
    if dir.len() == 0.0 {
        return None;
    }
    let back = tip - dir * len;
    let half = len * 0.42;
    // The shaft stops inside the head, beyond the middle of its curved-in base (and its round end too).
    let (cut, j, t) = back_at(samples, len * 0.55);
    let w = samples[j].w + (samples[(j + 1).min(n - 1)].w - samples[j].w) * t;
    let edge = samples[(j + 1).min(n - 1)].edge;
    samples.truncate(j + 1);
    samples.push(Sample { p: cut, w, edge });
    Some(Head { tip, left: back + dir.perp() * half, right: back - dir.perp() * half, base: back + dir * (2.0 * HEAD_NOTCH * len) })
}

/// The union of the hulls of consecutive sample circles: a stroke of varying
/// width with round ends and joins, as convex quads (the circles themselves
/// are drawn apart).
pub fn hull_quads(samples: &[Sample], closed: bool) -> Vec<[V; 4]> {
    let mut quads = Vec::new();
    let n = samples.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    for i in 0..count {
        let (a, b) = (samples[i], samples[(i + 1) % n]);
        let (r1, r2) = (a.w / 2.0, b.w / 2.0);
        let d = (b.p - a.p).len();
        if d <= (r1 - r2).abs() + 1e-9 {
            continue; // one circle holds the other
        }
        let u = (b.p - a.p) * (1.0 / d);
        let phi = ((r1 - r2) / d).clamp(-1.0, 1.0).acos();
        let (n1, n2) = (u.rotate(phi), u.rotate(-phi));
        quads.push([a.p + n1 * r1, b.p + n1 * r2, b.p + n2 * r2, a.p + n2 * r1]);
    }
    quads
}

pub fn signed_area(poly: &[V]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i].cross(poly[(i + 1) % n])).sum::<f64>() / 2.0
}

/// Left, top, right, bottom of the samples, grown by half their width.
pub fn bounds(samples: &[Sample]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for s in samples {
        let r = s.w / 2.0;
        b[0] = b[0].min(s.p.x - r);
        b[1] = b[1].min(s.p.y - r);
        b[2] = b[2].max(s.p.x + r);
        b[3] = b[3].max(s.p.y + r);
    }
    b
}

pub fn length(samples: &[Sample], closed: bool) -> f64 {
    let mut l: f64 = samples.windows(2).map(|w| (w[1].p - w[0].p).len()).sum();
    if closed && samples.len() > 2 {
        l += (samples[0].p - samples[samples.len() - 1].p).len();
    }
    l
}

// ---------------------------------------------------------------- distances (hit testing)

/// The distance from p to the segment ab, and where on it (0..1).
pub fn dist_to_seg(p: V, a: V, b: V) -> (f64, f64) {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 < 1e-12 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    ((p - (a + ab * t)).len(), t)
}

/// The distance between the segments ab and cd.
pub fn seg_seg_dist(a: V, b: V, c: V, d: V) -> f64 {
    let (r, s) = (b - a, d - c);
    let den = r.cross(s);
    if den.abs() > 1e-12 {
        let t = (c - a).cross(s) / den;
        let u = (c - a).cross(r) / den;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    dist_to_seg(a, c, d).0.min(dist_to_seg(b, c, d).0).min(dist_to_seg(c, a, b).0).min(dist_to_seg(d, a, b).0)
}

/// The nearest place on a polyline: distance, the segment (samples j to j+1),
/// and the position on it. A lone sample: its distance, 0, 0.
pub fn nearest_on(samples: &[Sample], p: V, closed: bool) -> (f64, usize, f64) {
    let mut best = (f64::MAX, 0, 0.0);
    let n = samples.len();
    if n == 0 {
        return best;
    }
    if n == 1 {
        return ((samples[0].p - p).len(), 0, 0.0);
    }
    let count = if closed { n } else { n - 1 };
    for i in 0..count {
        let (d, t) = dist_to_seg(p, samples[i].p, samples[(i + 1) % n].p);
        if d < best.0 {
            best = (d, i, t);
        }
    }
    best
}

/// Whether p lies inside the closed polyline (even-odd rule).
pub fn inside(samples: &[Sample], p: V) -> bool {
    let n = samples.len();
    if n < 3 {
        return false;
    }
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (samples[i].p, samples[j].p);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
        j = i;
    }
    c
}

// ---------------------------------------------------------------- how much an edit changes a curve

/// Edges `start`, `start + 1`... (`len` of them) of a curve with `n` points,
/// wrapping round a closed one.
pub fn edge_window(start: isize, len: usize, n: usize, closed: bool) -> impl Fn(usize) -> bool {
    move |e: usize| {
        if closed && n > 0 {
            ((e as isize - start).rem_euclid(n as isize) as usize) < len
        } else {
            (e as isize) >= start && (e as isize) < start + len as isize
        }
    }
}

/// The points of a curve on the edges `keep` accepts, `tol` pixels apart at most.
pub fn points_on(pts: &[GPt], closed: bool, keep: &dyn Fn(usize) -> bool, tol: f64) -> Vec<V> {
    let segs = pieces(pts, closed);
    if segs.is_empty() {
        return pts.iter().map(|p| p.p).collect();
    }
    segs.into_iter().filter(|s| keep(s.edge[0]) || keep(s.edge[1])).flat_map(|s| flatten_adaptive(&[s], tol)).map(|s| s.p).collect()
}

/// The largest distance from the points `from` to the curve `pts` on the edges
/// `keep` accepts (each piece measured on its own, so no false link between
/// pieces makes a gap look smaller than it is).
pub fn gap_to(from: &[V], pts: &[GPt], closed: bool, keep: &dyn Fn(usize) -> bool, tol: f64) -> f64 {
    let segs = pieces(pts, closed);
    let polys: Vec<Vec<V>> = if segs.is_empty() {
        vec![pts.iter().map(|p| p.p).collect()]
    } else {
        segs.into_iter().filter(|s| keep(s.edge[0]) || keep(s.edge[1])).map(|s| flatten_adaptive(&[s], tol).into_iter().map(|x| x.p).collect()).collect()
    };
    let mut worst: f64 = 0.0;
    for &p in from {
        let mut best = f64::MAX;
        for poly in &polys {
            if poly.len() == 1 {
                best = best.min(p.dist(poly[0]));
            }
            for w in poly.windows(2) {
                best = best.min(dist_to_seg(p, w[0], w[1]).0);
            }
        }
        if best < f64::MAX {
            worst = worst.max(best);
        }
    }
    worst
}

/// Chooses the curvature of the points `free` (indices of `pts`) again so the
/// curve on `keep`'s edges comes as close as it can to the points `target`
/// (two rounds over the points, curvature `min_c` to 1 in tenths; `min_c` may
/// be negative, down to -1). The gap left.
#[allow(clippy::too_many_arguments)]
pub fn refit_curvature(target: &[V], pts: &mut [GPt], closed: bool, free: &[usize], keep: &dyn Fn(usize) -> bool, tol: f64, min_c: f64) -> f64 {
    let mut best = gap_to(target, pts, closed, keep, tol);
    let lo = (min_c.clamp(-1.0, 1.0) * 10.0).floor() as i32;
    for _ in 0..2 {
        for &i in free {
            if i >= pts.len() {
                continue;
            }
            let keep_c = pts[i].curv;
            let mut best_c = keep_c;
            for k in lo..=10 {
                let c = k as f64 / 10.0;
                if c < min_c - 1e-9 || (c - keep_c).abs() < 1e-9 {
                    continue;
                }
                pts[i].curv = c;
                let g = gap_to(target, pts, closed, keep, tol);
                if g < best - 1e-9 {
                    best = g;
                    best_c = c;
                }
            }
            pts[i].curv = best_c;
        }
    }
    best
}

/// The curve on the edges `keep` accepts, one polyline per piece, `tol` pixels apart at most.
pub fn polys_on(pts: &[GPt], closed: bool, keep: &dyn Fn(usize) -> bool, tol: f64) -> Vec<Vec<V>> {
    let segs = pieces(pts, closed);
    if segs.is_empty() {
        return vec![pts.iter().map(|p| p.p).collect()];
    }
    segs.into_iter().filter(|s| keep(s.edge[0]) || keep(s.edge[1])).map(|s| flatten_adaptive(&[s], tol).into_iter().map(|x| x.p).collect()).collect()
}

/// The mean squared distance from the points to the polylines.
fn mean_sq(from: &[V], polys: &[Vec<V>]) -> f64 {
    if from.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    for &p in from {
        let mut best = f64::MAX;
        for poly in polys {
            if poly.len() == 1 {
                best = best.min((p - poly[0]).dot(p - poly[0]));
            }
            for w in poly.windows(2) {
                let d = dist_to_seg(p, w[0], w[1]).0;
                best = best.min(d * d);
            }
        }
        if best < f64::MAX {
            sum += best;
        }
    }
    sum / from.len() as f64
}

/// The mean and the largest squared distance from the points to the polylines.
fn sq_dists(from: &[V], polys: &[Vec<V>]) -> (f64, f64) {
    if from.is_empty() {
        return (0.0, 0.0);
    }
    let (mut sum, mut worst) = (0.0, 0.0f64);
    for &p in from {
        let mut best = f64::MAX;
        for poly in polys {
            if poly.len() == 1 {
                best = best.min((p - poly[0]).dot(p - poly[0]));
            }
            for w in poly.windows(2) {
                let d = dist_to_seg(p, w[0], w[1]).0;
                best = best.min(d * d);
            }
        }
        if best < f64::MAX {
            sum += best;
            worst = worst.max(best);
        }
    }
    (sum / from.len() as f64, worst)
}

/// How far a curve is from a target curve, minding the worst place too: the mean squared distance
/// both ways plus a third of the largest squared distance (an even error and a local dent both count).
fn shape_cost(target: &[V], target_polys: &[Vec<V>], pts: &[GPt], closed: bool) -> f64 {
    let polys = polys_on(pts, closed, &|_| true, 0.5);
    let mine: Vec<V> = polys.iter().flatten().copied().collect();
    let (a, wa) = sq_dists(target, &polys);
    let (b, wb) = sq_dists(&mine, target_polys);
    a + b + (wa.max(wb)) / 3.0
}

/// How far a curve's edges `keep` are from a target curve (its points and polylines): the mean
/// squared distance both ways, so neither a gap nor an extra bulge goes unseen.
fn mismatch(target: &[V], target_polys: &[Vec<V>], pts: &[GPt], closed: bool, keep: &dyn Fn(usize) -> bool) -> f64 {
    let polys = polys_on(pts, closed, keep, 0.5);
    let mine: Vec<V> = polys.iter().flatten().copied().collect();
    mean_sq(target, &polys) + mean_sq(&mine, target_polys)
}

/// A point was inserted at index `k` of `pts`, splitting edge `e` of the curve `old`: chooses the
/// curvature of the points `vars` (the new one and its neighbours, as the caller allows, `min_c` to 1)
/// and, when `move_by` > 0, the new point's place within `move_by` of where it is, so the curve round
/// it comes as close as it can to the old one there (a coordinate search on the mean squared distance,
/// both ways). The root mean square distance left.
#[allow(clippy::too_many_arguments)]
pub fn fit_inserted(old: &[GPt], closed: bool, e: usize, pts: &mut [GPt], k: usize, vars: &[usize], move_by: f64, min_c: f64) -> f64 {
    let n_old = old.len();
    let n = pts.len();
    let keep_old = edge_window(e as isize - 1, 3, n_old, closed);
    let keep_new = edge_window(k as isize - 2, 4, n, closed);
    let target_polys = polys_on(old, closed, &keep_old, 0.5);
    let target: Vec<V> = target_polys.iter().flatten().copied().collect();
    let p0 = pts[k].p;
    let cost = |pts: &[GPt]| mismatch(&target, &target_polys, pts, closed, &keep_new);
    let mut best = cost(pts);
    let lo = min_c.clamp(-1.0, 1.0);
    let (mut step_c, mut step_p) = (0.25, move_by / 3.0);
    for _ in 0..80 {
        let mut improved = false;
        for &i in vars {
            if i >= n {
                continue;
            }
            for dir in [1.0, -1.0] {
                let keep = pts[i].curv;
                let c = (keep + dir * step_c).clamp(lo, 1.0);
                if (c - keep).abs() < 1e-12 {
                    continue;
                }
                pts[i].curv = c;
                let f = cost(pts);
                if f < best - 1e-9 {
                    best = f;
                    improved = true;
                } else {
                    pts[i].curv = keep;
                }
            }
        }
        if move_by > 0.0 {
            for d in [v(1.0, 0.0), v(-1.0, 0.0), v(0.0, 1.0), v(0.0, -1.0)] {
                let keep = pts[k].p;
                let q = keep + d * step_p;
                if q.dist(p0) > move_by {
                    continue;
                }
                pts[k].p = q;
                let f = cost(pts);
                if f < best - 1e-9 {
                    best = f;
                    improved = true;
                } else {
                    pts[k].p = keep;
                }
            }
        }
        if !improved {
            step_c /= 2.0;
            step_p /= 2.0;
            if step_c < 0.01 && (move_by <= 0.0 || step_p < 0.2) {
                break;
            }
        }
    }
    best.sqrt()
}

/// The root mean square distance between two closed or open curves, both ways (how much an edit
/// changed a shape).
pub fn curve_gap(a: &[GPt], b: &[GPt], closed: bool) -> f64 {
    let pa = polys_on(a, closed, &|_| true, 0.5);
    let ta: Vec<V> = pa.iter().flatten().copied().collect();
    mismatch(&ta, &pa, b, closed, &|_| true).sqrt()
}

/// A closed curve as a polyline with the length along it at each point.
struct Loop {
    p: Vec<V>,
    at: Vec<f64>,
    len: f64,
}

impl Loop {
    fn new(pts: &[GPt]) -> Loop {
        let mut p: Vec<V> = flatten(&pieces(pts, true), 0.5).into_iter().map(|s| s.p).collect();
        if let Some(&f) = p.first() {
            p.push(f);
        }
        let mut at = vec![0.0];
        for w in p.windows(2) {
            at.push(at.last().unwrap() + w[0].dist(w[1]));
        }
        let len = *at.last().unwrap_or(&0.0);
        Loop { p, at, len }
    }
    /// How far along the loop the place nearest `q` is.
    fn pos(&self, q: V) -> f64 {
        let mut best = (f64::MAX, 0.0);
        for (j, w) in self.p.windows(2).enumerate() {
            let (d, t) = dist_to_seg(q, w[0], w[1]);
            if d < best.0 {
                best = (d, self.at[j] + t * (self.at[j + 1] - self.at[j]));
            }
        }
        best.1
    }
    /// The place `s` along the loop (wrapping round).
    fn point(&self, s: f64) -> V {
        let s = s.rem_euclid(self.len.max(1e-9));
        let j = match self.at.binary_search_by(|x| x.total_cmp(&s)) {
            Ok(j) => j.min(self.p.len() - 2),
            Err(j) => j.saturating_sub(1).min(self.p.len() - 2),
        };
        let span = (self.at[j + 1] - self.at[j]).max(1e-12);
        self.p[j].lerp(self.p[j + 1], (s - self.at[j]) / span)
    }
}

/// A point inserted on a closed curve, keeping its shape by moving corners too: the places where each
/// corner's arc is at its middle (the curve's own points, one per corner) get the clicked place
/// (`at`, on edge `e`) among them; every corner is then put where its arc's middle passes its place
/// (`fit_closed`). Where corners are fully rounded (curvature 0.95 or more) their places may slide
/// along the curve: tried spread evenly (a circle's corners become a regular polygon: still exactly
/// the circle) and as they were, then moved a little at a time while the curve gets closer to the old
/// one. A sharper new corner's place stays between a quarter and three quarters of the way between its
/// neighbours'. The new points (the inserted one at `e + 1`), or None.
pub fn insert_on_closed(old: &[GPt], e: usize, at: V, curv: f64, thick: f64, even: bool) -> Option<Vec<GPt>> {
    let n = old.len();
    if n < 3 || e >= n {
        return None;
    }
    let lp = Loop::new(old);
    if lp.len <= 0.0 {
        return None;
    }
    let cs = corners(old);
    let k = e + 1;
    let mut pts: Vec<GPt> = old.to_vec();
    pts.insert(k, GPt { p: at, thick, curv, even });
    let m = pts.len();
    let mut s: Vec<f64> = (0..n).map(|j| lp.pos(cs[j].at(0.5))).collect();
    let s_at = lp.pos(at);
    s.insert(k, s_at);
    // Unwrapped from the new place: every place's distance forward along the loop from it.
    let fwd: Vec<f64> = s.iter().map(|x| (x - s_at).rem_euclid(lp.len)).collect();
    let round = |j: usize| pts[j].curv >= 0.95;
    let mut out = fwd.clone();
    if (0..m).all(round) {
        for (i, o) in out.iter_mut().enumerate() {
            *o = lp.len * ((i + m - k) % m) as f64 / m as f64;
        }
    } else if round(k) {
        // The run of fully rounded corners round the new one, between two fixed ones.
        let mut a = (k + m - 1) % m;
        while round(a) {
            a = (a + m - 1) % m;
        }
        let mut b = (k + 1) % m;
        while round(b) {
            b = (b + 1) % m;
        }
        let (sa, sb) = (fwd[a] - lp.len, fwd[b]);
        let before = (k + m - a) % m;
        for i in 1..before {
            out[(a + i) % m] = sa + (0.0 - sa) * i as f64 / before as f64;
        }
        let after = (b + m - k) % m;
        for i in 1..after {
            out[(k + i) % m] = sb * i as f64 / after as f64;
        }
    } else {
        let (sa, sb) = (fwd[(k + m - 1) % m] - lp.len, fwd[(k + 1) % m]);
        out[k] = 0.0f64.clamp(sa + 0.25 * (sb - sa), sa + 0.75 * (sb - sa));
    }
    // The old curve, to measure against.
    let target_polys = polys_on(old, true, &|_| true, 0.5);
    let target: Vec<V> = target_polys.iter().flatten().copied().collect();
    let build = |o: &[f64]| -> Option<Vec<GPt>> {
        let anchors: Vec<GPt> = (0..m).map(|j| GPt { p: lp.point(s_at + o[j]), ..pts[j] }).collect();
        fit_closed(&anchors)
    };
    let cost = |o: &[f64]| build(o).map(|g| shape_cost(&target, &target_polys, &g, true)).unwrap_or(f64::MAX);
    // The places that may slide: fully rounded corners' (and a sharper new one's, within its range).
    let (sa, sb) = (fwd[(k + m - 1) % m] - lp.len, fwd[(k + 1) % m]);
    let range = |j: usize| -> Option<(f64, f64)> {
        if j == k {
            return (!round(k)).then_some((sa + 0.25 * (sb - sa), sa + 0.75 * (sb - sa)));
        }
        round(j).then_some((f64::MIN, f64::MAX))
    };
    // Starting places: as worked out above; the old places with the new one among them; and, when every
    // corner is round, spread evenly by corner rather than by length (each old corner's stretch of curve,
    // from the middle of one edge to the next, counts the same: for an ellipse that is its own angle).
    let mut kept = fwd.clone();
    kept[k] = out[k];
    let mut starts = vec![out, kept];
    if (0..m).all(round) {
        // The old places (arc middles), as lengths along the loop from the new place, in order.
        let s_m: Vec<f64> = (0..n).map(|j| (lp.pos(cs[j].at(0.5)) - s_at).rem_euclid(lp.len)).collect();
        let mut marks: Vec<f64> = s_m.clone();
        marks.sort_by(|a, b| a.total_cmp(b));
        // Stretch boundaries (old arc middles) going round from the new place, with the wrap.
        let first = marks[0];
        let mut bounds: Vec<f64> = marks.clone();
        bounds.push(first + lp.len);
        // Where the new place sits in its stretch (it is before `first`, in the last stretch).
        let last = marks[n - 1] - lp.len;
        let frac0 = (0.0 - last) / (first - last).max(1e-9);
        let to_len = |u: f64| -> f64 {
            // u counts stretches from the new place: 0 at it, n at it again.
            let x = (u + frac0).rem_euclid(n as f64);
            let i = (x.floor() as usize).min(n - 1);
            let t = x - i as f64;
            let (a, b) = if i == 0 { (last, first) } else { (bounds[i - 1], bounds[i]) };
            (a + (b - a) * t).rem_euclid(lp.len)
        };
        let mut by_corner = vec![0.0; m];
        for (i, o) in by_corner.iter_mut().enumerate() {
            let q = (i + m - k) % m;
            *o = if q == 0 { 0.0 } else { to_len(n as f64 * q as f64 / m as f64) };
        }
        starts.push(by_corner);
        // An ellipse (D, S: four free round corners on a parallelogram): evenly by its own angle, the
        // stretched image of a circle's regular polygon.
        let q: Vec<V> = old.iter().map(|p| p.p).collect();
        if n == 4 && old.iter().all(|p| !p.even) && (q[0] + q[2] - q[1] - q[3]).len() < 1e-6 * (1.0 + q[0].dist(q[2])) {
            let c = (q[0] + q[2]) * 0.5;
            let (u, w) = ((q[1] + q[2]) * 0.5 - c, (q[2] + q[3]) * 0.5 - c);
            let det = u.cross(w);
            if det.abs() > 1e-9 {
                // (cos, sin) of the clicked place: at - c = u cos + w sin.
                let d = at - c;
                let (co, si) = (d.cross(w) / det, u.cross(d) / det);
                let phi = si.atan2(co);
                let mut by_angle = vec![0.0; m];
                for (i, o) in by_angle.iter_mut().enumerate() {
                    let qn = (i + m - k) % m;
                    let a = phi + std::f64::consts::TAU * qn as f64 / m as f64;
                    *o = (lp.pos(c + u * a.cos() + w * a.sin()) - s_at).rem_euclid(lp.len);
                }
                starts.push(by_angle);
            }
        }
    }
    let mut best: Option<(f64, Vec<f64>)> = None;
    for start in starts {
        let mut o = start;
        let mut f = cost(&o);
        if f == f64::MAX {
            continue;
        }
        let mut step = lp.len / (8.0 * m as f64);
        for _ in 0..40 {
            let mut improved = false;
            for j in 0..m {
                let Some((lo, hi)) = range(j) else { continue };
                for dir in [1.0, -1.0] {
                    let keep = o[j];
                    let x = (keep + dir * step).clamp(lo, hi);
                    // Places keep their order round the loop.
                    let (prev, next) = (o[(j + m - 1) % m], o[(j + 1) % m]);
                    let ordered = |a: f64, b: f64| b >= a;
                    if !(ordered(prev, x) && ordered(x, next)) || (x - keep).abs() < 1e-9 {
                        continue;
                    }
                    o[j] = x;
                    let g = cost(&o);
                    if g < f - 1e-9 {
                        f = g;
                        improved = true;
                    } else {
                        o[j] = keep;
                    }
                }
            }
            if !improved {
                step /= 2.0;
                if step < 0.25 {
                    break;
                }
            }
        }
        if best.as_ref().is_none_or(|b| f < b.0) {
            best = Some((f, o));
        }
    }
    best.and_then(|(_, o)| build(&o))
}

/// An open curve made closed: its points become corners, which lie outside a closed curve, so each
/// is moved until the middle of its corner's arc lies where the open curve went through the point
/// (sharp and pinched corners are on the curve already and stay). The closed curve then passes
/// through every place the open one did. None when it does not settle.
pub fn fit_closed(open: &[GPt]) -> Option<Vec<GPt>> {
    let n = open.len();
    if n < 3 {
        return None;
    }
    let mut q = open.to_vec();
    let size = open.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.p.x.min(p.p.y)), hi.max(p.p.x.max(p.p.y))));
    let span = (size.1 - size.0).max(1.0);
    for _ in 0..200 {
        let cs = corners(&q);
        let mut worst: f64 = 0.0;
        for i in 0..n {
            let d = open[i].p - cs[i].at(0.5);
            worst = worst.max(d.len());
            q[i].p = q[i].p + d * 0.7;
        }
        if q.iter().any(|p| !p.p.x.is_finite() || !p.p.y.is_finite() || p.p.dist(open[0].p) > 10.0 * span) {
            return None;
        }
        if worst < 0.02 {
            break;
        }
    }
    let cs = corners(&q);
    let left = (0..n).map(|i| (open[i].p - cs[i].at(0.5)).len()).fold(0.0, f64::max);
    (left < 1.0).then_some(q)
}

// ---------------------------------------------------------------- free-hand fitting

/// Points every `step` pixels along the path (the first and last kept).
pub fn resample(raw: &[V], step: f64) -> Vec<V> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut out = vec![raw[0]];
    let mut carry = 0.0;
    for w in raw.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b - a).len();
        if d < 1e-9 {
            continue;
        }
        let mut t = step - carry;
        while t <= d {
            out.push(a.lerp(b, t / d));
            t += step;
        }
        carry = d - (t - step);
    }
    if (out[out.len() - 1] - raw[raw.len() - 1]).len() > 1e-6 {
        out.push(raw[raw.len() - 1]);
    }
    out
}

fn smooth(q: &[V], passes: usize) -> Vec<V> {
    let mut a = q.to_vec();
    let n = a.len();
    if n < 5 {
        return a;
    }
    for _ in 0..passes {
        let b = a.clone();
        for i in 2..n - 2 {
            a[i] = (b[i - 2] + b[i - 1] * 4.0 + b[i] * 6.0 + b[i + 1] * 4.0 + b[i + 2]) * (1.0 / 16.0);
        }
    }
    a
}

/// The turning angle at each sample, measured over `m` samples on each side.
fn turning(q: &[V], m: usize) -> Vec<f64> {
    let n = q.len();
    (0..n)
        .map(|i| {
            if i < m || i + m >= n {
                return 0.0;
            }
            let a = (q[i] - q[i - m]).norm();
            let b = (q[i + m] - q[i]).norm();
            a.dot(b).clamp(-1.0, 1.0).acos()
        })
        .collect()
}

fn dev_to_curve(samples: &[V], fitted: &[Sample]) -> Vec<f64> {
    let mut out = Vec::with_capacity(samples.len());
    let mut j0 = 0usize;
    let n = fitted.len();
    for &p in samples {
        let mut best = (f64::MAX, j0);
        let lo = j0.saturating_sub(40);
        let hi = (j0 + 400).min(n.saturating_sub(1));
        for j in lo..hi {
            let (d, _) = dist_to_seg(p, fitted[j].p, fitted[j + 1].p);
            if d < best.0 {
                best = (d, j);
            }
        }
        if best.0 > 20.0 {
            for j in 0..n.saturating_sub(1) {
                let (d, _) = dist_to_seg(p, fitted[j].p, fitted[j + 1].p);
                if d < best.0 {
                    best = (d, j);
                }
            }
        }
        j0 = best.1;
        out.push(if best.0 == f64::MAX { 0.0 } else { best.0 });
    }
    out
}

/// Fits a free-hand stroke: resample every 1.5 px, smooth lightly (tremor and
/// pixel steps), find corners (turning more than `corner_deg` within about
/// 6 px), smooth each run between corners again over about `smooth_px` (the
/// hand's wobble; the corners stay where they are), then put points on the
/// smoothed stroke where the fitted curve strays more than `eps` pixels from
/// it. Corners get curvature 0, other points 1; all get thickness `thick` (the
/// caller sets the ends).
pub fn fit_freehand(raw: &[V], eps: f64, corner_deg: f64, thick: f64, smooth_px: f64) -> Vec<GPt> {
    let mut q = smooth(&resample(raw, 1.5), 3);
    let n = q.len();
    if n < 2 {
        return q.iter().map(|&p| GPt { p, thick, curv: 0.0, even: false }).collect();
    }
    let m = 4;
    let turn = turning(&q, m);
    let limit = corner_deg.to_radians();
    let mut corners = Vec::new();
    let mut i = 0;
    while i < n {
        if turn[i] > limit {
            let mut j = i;
            let mut best = i;
            while j < n && turn[j] > limit * 0.6 {
                if turn[j] > turn[best] {
                    best = j;
                }
                j += 1;
            }
            corners.push(best);
            i = j + m;
        } else {
            i += 1;
        }
    }
    let mut chosen: Vec<usize> = vec![0, n - 1];
    chosen.extend(&corners);
    chosen.sort_unstable();
    chosen.dedup();
    // One pass of the 1-4-6-4-1 kernel spreads a sample over one sample's variance.
    let passes = ((smooth_px / 1.5).powi(2)).round() as usize;
    if passes > 0 {
        for w in chosen.windows(2) {
            let (a, b) = (w[0], w[1]);
            if b > a + 4 {
                let run = smooth(&q[a..=b], passes);
                q[a..=b].copy_from_slice(&run);
            }
        }
    }
    let q = q;
    let is_corner = |k: usize| corners.contains(&k);
    let build = |idx: &[usize]| -> Vec<GPt> { idx.iter().map(|&k| GPt { p: q[k], thick, curv: if is_corner(k) { 0.0 } else { 1.0 }, even: false }).collect() };
    loop {
        let pts = build(&chosen);
        let fitted = flatten(&open_pieces(&pts), 1.0);
        let devs = dev_to_curve(&q, &fitted);
        let mut worst: Option<(f64, usize)> = None;
        for w in chosen.windows(2) {
            for k in w[0] + 1..w[1] {
                if devs[k] > eps && worst.is_none_or(|(d, _)| devs[k] > d) {
                    worst = Some((devs[k], k));
                }
            }
        }
        match worst {
            Some((_, k)) if chosen.len() < 400 => {
                chosen.push(k);
                chosen.sort_unstable();
            }
            _ => break,
        }
    }
    build(&chosen)
}

/// The largest distance from the raw stroke to the fitted curve.
pub fn fit_error(raw: &[V], pts: &[GPt]) -> f64 {
    let fitted = flatten(&open_pieces(pts), 1.0);
    dev_to_curve(raw, &fitted).into_iter().fold(0.0, f64::max)
}

// ---------------------------------------------------------------- opening a closed curve

/// The on-curve points (open-object semantics) that follow a closed object's
/// curve from the middle of corner `a`'s arc forward to the middle of corner
/// `b`'s arc: what is left when the edges from b round to a are taken away.
/// `b == a` keeps every edge but cuts the loop open at corner a. A sharp
/// corner stays one point (curvature 0) and says which corner it was; an arc
/// becomes points about 15 degrees apart (curvature 1), and an arc's end
/// next to a straight edge is curvature 0, so straight edges stay straight.
pub fn closed_run_to_open(pts: &[GPt], a: usize, b: usize) -> Vec<(GPt, Option<usize>)> {
    let n = pts.len();
    let cs = corners(pts);
    let mut out: Vec<(GPt, Option<usize>)> = Vec::new();
    let line_before = |i: usize| (cs[i].s - cs[(i + n - 1) % n].e).len() > 1e-6;
    let line_after = |i: usize| (cs[(i + 1) % n].s - cs[i].e).len() > 1e-6;
    let push = |p: GPt, src: Option<usize>, out: &mut Vec<(GPt, Option<usize>)>| {
        if let Some(last) = out.last_mut() {
            if (last.0.p - p.p).len() < 1e-6 {
                // Two arcs meeting (no straight edge between): one smooth point.
                last.0.curv = last.0.curv.max(p.curv);
                return;
            }
        }
        out.push((p, src));
    };
    let portion = |i: usize, t0: f64, t1: f64, out: &mut Vec<(GPt, Option<usize>)>| {
        let c = cs[i];
        if c.sharp() {
            // A spike stays a pinch (an open curve's negative curvature is the same cusp).
            let curv = if c.pinch.is_some() { c.curv } else { 0.0 };
            push(GPt { p: c.q, thick: c.wq, curv, even: pts[i].even }, Some(i), out);
            return;
        }
        let k = ((c.turn * (t1 - t0)).abs() / 15f64.to_radians()).ceil().max(1.0) as usize;
        for j in 0..=k {
            let t = t0 + (t1 - t0) * j as f64 / k as f64;
            let mut curv = 1.0;
            if (t <= 1e-9 && line_before(i)) || (t >= 1.0 - 1e-9 && line_after(i)) {
                curv = 0.0;
            }
            push(GPt { p: c.at(t), thick: c.width(t), curv, even: pts[i].even }, None, out);
        }
    };
    portion(a, 0.5, 1.0, &mut out);
    let mut i = (a + 1) % n;
    let mut guard = 0;
    while i != b && guard < n {
        portion(i, 0.0, 1.0, &mut out);
        i = (i + 1) % n;
        guard += 1;
    }
    portion(b, 0.0, 0.5, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64, c: f64) -> Vec<GPt> {
        vec![gpt(x0, y0, 2.0, c), gpt(x1, y0, 2.0, c), gpt(x1, y1, 2.0, c), gpt(x0, y1, 2.0, c)]
    }

    #[test]
    fn four_corners_at_full_curvature_are_the_exact_ellipse() {
        let segs = pieces(&rect(0.0, 0.0, 400.0, 200.0, 1.0), true);
        let s = flatten(&segs, 1.0);
        let worst = s.iter().map(|s| (((s.p.x - 200.0) / 200.0).powi(2) + ((s.p.y - 100.0) / 100.0).powi(2) - 1.0).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-9, "{worst}");
    }

    #[test]
    fn every_sample_knows_its_edge() {
        let pts = rect(0.0, 0.0, 100.0, 100.0, 0.5);
        let s = samples(&pts, true, 0.2);
        for x in &s {
            // Edge 0 runs along the top (from the middle of corner 0's arc to the middle of corner 1's).
            if x.p.y < 1.0 && x.p.x > 30.0 && x.p.x < 70.0 {
                assert_eq!(x.edge, 0);
            }
            if x.p.x > 99.0 && x.p.y > 30.0 && x.p.y < 70.0 {
                assert_eq!(x.edge, 1);
            }
        }
        let open = samples(&[gpt(0.0, 0.0, 2.0, 0.0), gpt(100.0, 0.0, 2.0, 0.0), gpt(100.0, 100.0, 2.0, 0.0)], false, 0.2);
        assert_eq!(open.iter().filter(|s| s.edge == 1).count() >= 1, true);
        assert!(open.iter().all(|s| s.edge <= 1));
    }

    #[test]
    fn an_opened_closed_curve_keeps_its_shape() {
        // A rounded rectangle cut open at the middle of corner 0's arc: the on-curve points draw the
        // same curve within a pixel.
        let pts = rect(100.0, 100.0, 500.0, 340.0, 0.3);
        let closed = samples(&pts, true, 0.2);
        let open: Vec<GPt> = closed_run_to_open(&pts, 0, 0).into_iter().map(|(p, _)| p).collect();
        let s = samples(&open, false, 0.2);
        let worst = s.iter().map(|x| nearest_on(&closed, x.p, true).0).fold(0.0, f64::max);
        assert!(worst < 1.0, "{worst}");
        // A circle too.
        let circle = rect(0.0, 0.0, 300.0, 300.0, 1.0);
        let cs = samples(&circle, true, 0.2);
        let open: Vec<GPt> = closed_run_to_open(&circle, 1, 3).into_iter().map(|(p, _)| p).collect();
        let s = samples(&open, false, 0.2);
        let worst = s.iter().map(|x| ((x.p - v(150.0, 150.0)).len() - 150.0).abs()).fold(0.0, f64::max);
        assert!(worst < 0.5, "{worst}");
        assert!(nearest_on(&cs, open[0].p, true).0 < 1e-6);
        // Sharp corners stay the corners.
        let sharp = rect(0.0, 0.0, 10.0, 10.0, 0.0);
        let o = closed_run_to_open(&sharp, 1, 0);
        assert_eq!(o.iter().map(|(p, s)| (p.p, *s)).collect::<Vec<_>>(), vec![(v(10.0, 0.0), Some(1)), (v(10.0, 10.0), Some(2)), (v(0.0, 10.0), Some(3)), (v(0.0, 0.0), Some(0))]);
    }

    #[test]
    fn segments_cross_or_not() {
        assert_eq!(seg_seg_dist(v(0.0, 0.0), v(10.0, 10.0), v(0.0, 10.0), v(10.0, 0.0)), 0.0);
        assert!((seg_seg_dist(v(0.0, 0.0), v(10.0, 0.0), v(0.0, 5.0), v(10.0, 5.0)) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn inside_a_closed_curve() {
        let s = samples(&rect(0.0, 0.0, 100.0, 100.0, 1.0), true, 0.2);
        assert!(inside(&s, v(50.0, 50.0)));
        assert!(!inside(&s, v(3.0, 3.0)), "outside the circle, inside its square");
    }

    #[test]
    fn a_freehand_circle_fits_in_few_points() {
        let raw: Vec<V> = (0..=400).map(|k| {
            let a = k as f64 / 400.0 * std::f64::consts::TAU;
            v(200.0 + 120.0 * a.cos(), 200.0 + 120.0 * a.sin())
        }).collect();
        let pts = fit_freehand(&raw, 1.25, 55.0, 4.0, 0.0);
        assert!(pts.len() < 30, "{}", pts.len());
        assert!(fit_error(&raw, &pts) < 2.0);
    }

    #[test]
    fn a_shaky_freehand_circle_comes_out_smooth_with_fewer_points() {
        // A circle drawn by a shaky hand: a wobble of 1.5 px every few pixels.
        let raw: Vec<V> = (0..=900)
            .map(|k| {
                let a = k as f64 / 900.0 * std::f64::consts::TAU;
                let r = 120.0 + 1.5 * (a * 97.0).sin() + 0.8 * (a * 41.0).cos();
                v(200.0 + r * a.cos(), 200.0 + r * a.sin())
            })
            .collect();
        let before = fit_freehand(&raw, 1.25, 55.0, 4.0, 0.0);
        let after = fit_freehand(&raw, 2.0, 55.0, 4.0, 4.0);
        assert!(after.len() * 2 <= before.len(), "{} points, were {}", after.len(), before.len());
        // Still the circle: every point of the fitted curve within 2.5 px of radius 120.
        let s = samples(&after, false, 0.2);
        let worst = s.iter().map(|x| ((x.p - v(200.0, 200.0)).len() - 120.0).abs()).fold(0.0, f64::max);
        assert!(worst < 2.5, "{worst}");
        // No corners found in a wobble.
        assert!(after[1..after.len() - 1].iter().all(|p| p.curv == 1.0));
    }

    #[test]
    fn a_pinched_point_is_a_funnel_and_a_straight_run_stays_straight() {
        // A V: (0, 0) -> (100, 100) -> (200, 0), its middle at curvature -1.
        let pts = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(100.0, 100.0, 2.0, -1.0), gpt(200.0, 0.0, 2.0, 1.0)];
        let s = samples(&pts, false, 0.1);
        // The curve still goes through the point...
        assert!(s.iter().any(|x| x.p.dist(v(100.0, 100.0)) < 0.5));
        // ...arrives there along the axis (straight up into it: x stays near 100 just before the tip)...
        let near: Vec<&Sample> = s.iter().filter(|x| x.p.y > 90.0 && x.p.y < 99.5).collect();
        assert!(!near.is_empty() && near.iter().all(|x| (x.p.x - 100.0).abs() < 4.0), "{:?}", near.iter().map(|x| x.p).collect::<Vec<_>>());
        // ...and its sides bow in, toward the inside of the V: at x = 50 the curve is above the chord's y = 50.
        let at50 = s.iter().min_by(|a, b| (a.p.x - 50.0).abs().total_cmp(&(b.p.x - 50.0).abs())).unwrap();
        assert!(at50.p.y < 45.0, "{:?}", at50.p);
        // Straight: nothing to pinch.
        let line = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(100.0, 0.0, 2.0, -1.0), gpt(200.0, 0.0, 2.0, 1.0)];
        assert!(samples(&line, false, 0.1).iter().all(|x| x.p.y.abs() < 1e-9));
    }

    #[test]
    fn a_square_pinched_at_every_corner_is_a_four_pointed_star() {
        let s = samples(&rect(0.0, 0.0, 100.0, 100.0, -1.0), true, 0.1);
        // Through every corner...
        for c in [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 100.0), v(0.0, 100.0)] {
            assert!(s.iter().any(|x| x.p.dist(c) < 0.5), "{c:?}");
        }
        // ...its sides bowed in: the top edge's middle well below y = 0, inside the square.
        let top = s.iter().filter(|x| (x.p.x - 50.0).abs() < 2.0 && x.p.y < 50.0).map(|x| x.p.y).fold(f64::MAX, f64::min);
        assert!(top > 10.0 && top < 35.0, "{top}");
        // Half pinched: in between.
        let half = samples(&rect(0.0, 0.0, 100.0, 100.0, -0.5), true, 0.1);
        let top_half = half.iter().filter(|x| (x.p.x - 50.0).abs() < 2.0 && x.p.y < 50.0).map(|x| x.p.y).fold(f64::MAX, f64::min);
        assert!(top_half > 2.0 && top_half < top, "{top_half}");
    }

    #[test]
    fn an_arrow_heads_base_curves_in_and_its_corners_are_round() {
        let mut s: Vec<Sample> = (0..=100).map(|k| Sample { p: v(k as f64 * 3.0, 100.0), w: 4.0, edge: 0 }).collect();
        let h = arrow_head(&mut s, 4.0, 1.0).unwrap();
        let len = head_len(4.0);
        assert!((h.len() - len).abs() < 1e-6);
        // The base's middle is pulled toward the tip: the back corner's middle is outside, a point past the notch inside.
        let back = (h.left + h.right) * 0.5;
        assert!(!h.contains(back + v(0.5, 0.0)));
        assert!(h.contains(back + v((HEAD_NOTCH + 0.05) * len, 0.0)));
        // The shaft ends inside the head.
        assert!(h.contains(s.last().unwrap().p));
        // The tip is rounded: the outline does not quite reach it.
        let reach = h.outline().iter().map(|p| p.x).fold(f64::MIN, f64::max);
        assert!(reach < 300.0 - 0.2 && reach > 300.0 - 0.07 * len, "{reach}");
    }

    #[test]
    fn a_point_inserted_on_a_curve_keeps_it_as_it_was() {
        // An open S-curve: a point inserted half way along an edge, its neighbours refitted.
        let old = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(150.0, 80.0, 2.0, 1.0), gpt(300.0, 0.0, 2.0, 1.0), gpt(450.0, 90.0, 2.0, 1.0)];
        let s = samples(&old, false, 0.2);
        let at = s.iter().filter(|x| x.edge == 1).nth(s.iter().filter(|x| x.edge == 1).count() / 2).unwrap().p;
        let mut naive = old.clone();
        naive.insert(2, gpt(at.x, at.y, 2.0, 1.0));
        let keep = edge_window(0, 4, 5, false);
        let before = gap_to(&points_on(&old, false, &|_| true, 0.5), &naive, false, &keep, 0.5);
        let mut fitted = naive.clone();
        fit_inserted(&old, false, 1, &mut fitted, 2, &[1, 2, 3], 0.0, 0.0);
        let after = gap_to(&points_on(&old, false, &|_| true, 0.5), &fitted, false, &keep, 0.5);
        assert!(after < before, "{after} vs {before}");
        assert!(after < 2.5, "{after}");
        assert_eq!(fitted[2].p, at, "an open curve's point stays where it was put");
        // A closed one: a rounded rectangle, the new corner allowed to move 40 px.
        let rr = vec![gpt(0.0, 0.0, 2.0, 0.6), gpt(400.0, 0.0, 2.0, 0.6), gpt(400.0, 200.0, 2.0, 0.6), gpt(0.0, 200.0, 2.0, 0.6)];
        let cs = samples(&rr, true, 0.2);
        let at = cs.iter().find(|x| x.edge == 0 && x.p.x > 340.0 && x.p.y > 3.0).unwrap().p;
        let mut g = rr.clone();
        g.insert(1, gpt(at.x, at.y, 2.0, 1.0));
        // Measured where it can change: the old edges 3, 0 and 1 against the new 4, 0, 1 and 2.
        let target = points_on(&rr, true, &edge_window(-1, 3, 4, true), 0.5);
        let keep = edge_window(-1, 4, 5, true);
        let before = gap_to(&target, &g, true, &keep, 0.5);
        fit_inserted(&rr, true, 0, &mut g, 1, &[0, 1, 2], 40.0, 0.0);
        let after = gap_to(&target, &g, true, &keep, 0.5);
        // (A closed curve's corners round by the lengths of their edges, which the new corner shortens:
        // the fit gets it much closer, not exact.)
        assert!(after < 0.6 * before, "{after} vs {before}");
        assert!(g[1].p.dist(at) <= 40.0 + 1e-9);
    }

    #[test]
    fn closing_an_open_curve_moves_its_points_out_so_the_curve_stays() {
        // Half a circle of radius 100 through 5 smooth points: closed, the curve still passes them all.
        let open: Vec<GPt> = (0..5).map(|i| {
            let a = std::f64::consts::PI * i as f64 / 4.0;
            gpt(200.0 + 100.0 * a.cos(), 200.0 - 100.0 * a.sin(), 2.0, 1.0)
        }).collect();
        let closed = fit_closed(&open).expect("settles");
        let s = samples(&closed, true, 0.2);
        for p in &open {
            assert!(nearest_on(&s, p.p, true).0 < 0.5, "{:?}", p.p);
        }
        // Its points moved outward (corners lie outside a closed curve); the ends' too.
        assert!(closed[2].p.y < open[2].p.y - 5.0);
        // The old way (points kept) cuts well inside the half circle.
        let kept = samples(&open, true, 0.2);
        assert!(nearest_on(&kept, open[2].p, true).0 > 5.0);
    }

    #[test]
    fn even_corners_round_both_sides_alike() {
        // A 400 x 200 rectangle at full curvature: free corners give its ellipse; even ones a stadium
        // (round ends 200 across, the long sides straight between them).
        let mut pts = rect(0.0, 0.0, 400.0, 200.0, 1.0);
        for p in &mut pts {
            p.even = true;
        }
        let s = samples(&pts, true, 0.2);
        let top: Vec<&Sample> = s.iter().filter(|x| x.p.x > 105.0 && x.p.x < 295.0 && x.p.y < 100.0).collect();
        assert!(!top.is_empty() && top.iter().all(|x| x.p.y.abs() < 1e-6));
        for x in s.iter().filter(|x| x.p.x < 100.0) {
            assert!(((x.p - v(100.0, 100.0)).len() - 100.0).abs() < 1e-6, "{:?}", x.p);
        }
        // Half rounded: even corners reach as far along both sides; free ones further along the longer.
        let mut half = rect(0.0, 0.0, 400.0, 200.0, 0.5);
        for p in &mut half {
            p.even = true;
        }
        let c = corners(&half)[0];
        assert!((c.s.dist(v(0.0, 0.0)) - c.e.dist(v(0.0, 0.0))).abs() < 1e-9);
        let free = corners(&rect(0.0, 0.0, 400.0, 200.0, 0.5))[0];
        assert!((free.s.dist(v(0.0, 0.0)) - free.e.dist(v(0.0, 0.0))).abs() > 10.0);
        // An open curve: even handles are as long on both sides, by the shorter chord.
        let mut open = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(100.0, 0.0, 2.0, 1.0), gpt(400.0, 100.0, 2.0, 1.0)];
        open[1].even = true;
        let segs = pieces(&open, false);
        let (Piece::Cubic(_, _, h_in, p1), Piece::Cubic(_, h_out, _, _)) = (segs[0].piece, segs[1].piece) else { panic!() };
        assert!(((h_in - p1).len() - (h_out - p1).len()).abs() < 1e-9);
        assert!(((h_in - p1).len() - 100.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn dissolving_a_point_on_a_straight_run_changes_nothing() {
        let pts = vec![gpt(0.0, 0.0, 2.0, 0.0), gpt(50.0, 0.0, 2.0, 1.0), gpt(100.0, 0.0, 2.0, 0.0), gpt(100.0, 80.0, 2.0, 0.0)];
        let target = points_on(&pts, false, &|_| true, 0.5);
        let mut fewer = vec![pts[0], pts[2], pts[3]];
        fewer[1].curv = 0.7;
        let g = refit_curvature(&target, &mut fewer, false, &[0, 1], &|_| true, 0.5, 0.0);
        assert!(g < 0.6, "{g}");
        assert_eq!(fewer[1].curv, 0.0, "the corner at (100, 0) is sharp again");
    }
}
