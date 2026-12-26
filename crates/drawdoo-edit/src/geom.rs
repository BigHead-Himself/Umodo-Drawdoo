//! The shape model as plain math (no drawing, no system code).
//!
//! Every point lies ON the curve, for open and closed objects alike (the research note "Drawdoo - points
//! always on the curve for closed objects", second pass):
//! - a point's two handles are automatic unless pinned. The automatic tangent is the circle rule's (the
//!   tangent of the circle through the point and its two neighbours), blended toward the bisector of its two
//!   chords where they disagree a lot (hairpins). Each handle is `c L / (3 cos^2(a/2))` long: c the curvature
//!   (1 smooth, 0 sharp), L the chord on that side, a the angle between the tangent and that chord (at most
//!   90 degrees). A circular arc comes out exact (0.03 %): a square at curvature 1 is its circumscribed circle;
//! - `handles` pins them, relative to the automatic ones: a turn per handle (equal turns: aligned; different:
//!   broken) and a length per handle (as a curvature). A pinned side of length 0 next to a longer one takes
//!   the straight side's direction (where an arc meets a straight side);
//! - an open object's end aims at its neighbour's handle;
//! - negative curvature (down to -1, automatic handles only) pinches a point instead of rounding it, a
//!   funnel: the curve comes to a cusp AT the point, its two sides bowed in (both handles along the axis
//!   toward the neighbours); on a straight run there is nothing to pinch, so it stays straight;
//! - roundness: a corner (a point where the curve turns sharply) can be rounded off by a conic arc that starts
//!   `round[0]` px back along the incoming side and ends `round[1]` px along the outgoing one (two reaches on
//!   one segment that would overlap are scaled down together). The point then lies outside the curve, as a
//!   modifier; `bake` makes the arc's two ends real points on the curve;
//! - width: each point has a thickness, interpolated along the curve;
//! - free-hand lines: samples -> fitted points (corners found, points added where the curve strays).
//!
//! The curve between point i and the next is "edge i". A rounded corner's arc is split at its middle: the
//! first half belongs to the edge before the corner, the second to the edge after it, so every piece of the
//! curve belongs to exactly one edge.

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

/// A point's handles pinned (not automatic), relative to the automatic ones: each handle's turn from the
/// automatic tangent (radians; equal turns: the two handles aligned, a smooth point; different: broken) and
/// each handle's length as a curvature (1: an arc's). Index 0: the incoming handle, 1: the outgoing one.
/// Pinned handles: data, so draw-core's (`draw_core::model::Handles`).
pub use draw_core::model::Handles;

/// A point of the model as the geometry sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GPt {
    pub p: V,
    pub thick: f64,
    pub curv: f64,
    /// Even roundness: both sides of the corner round alike (one reach). Free: each side its own.
    pub even: bool,
    /// Pinned handles (None: automatic).
    pub handles: Option<Handles>,
    /// Roundness: how far the rounded corner reaches back along the incoming side and on along the
    /// outgoing one, in pixels ([0, 0]: not rounded).
    pub round: [f64; 2],
}

impl Default for GPt {
    fn default() -> GPt {
        GPt { p: v(0.0, 0.0), thick: 2.0, curv: 0.0, even: false, handles: None, round: [0.0; 2] }
    }
}

pub fn gpt(x: f64, y: f64, thick: f64, curv: f64) -> GPt {
    GPt { p: v(x, y), thick, curv, ..GPt::default() }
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
            Piece::Cubic(a, b, c, d) => bez([a, b, c, d], t),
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

/// A cubic Bezier at t.
pub fn bez(c: [V; 4], t: f64) -> V {
    let u = 1.0 - t;
    c[0] * (u * u * u) + c[1] * (3.0 * u * u * t) + c[2] * (3.0 * u * t * t) + c[3] * (t * t * t)
}

/// The direction a cubic goes at t (unit; where its derivative vanishes, the direction it leaves or comes in).
pub fn bez_dir(c: [V; 4], t: f64) -> V {
    let u = 1.0 - t;
    let d = (c[1] - c[0]) * (3.0 * u * u) + (c[2] - c[1]) * (6.0 * u * t) + (c[3] - c[2]) * (3.0 * t * t);
    if d.len() > 1e-9 {
        return d.norm();
    }
    let (a, b) = (bez(c, (t - 1e-4).max(0.0)), bez(c, (t + 1e-4).min(1.0)));
    if (b - a).len() > 1e-12 {
        return (b - a).norm();
    }
    (c[3] - c[0]).norm()
}

/// The two halves of a cubic split at t (de Casteljau).
pub fn split_cubic(c: [V; 4], t: f64) -> ([V; 4], [V; 4]) {
    let a = c[0].lerp(c[1], t);
    let b = c[1].lerp(c[2], t);
    let d = c[2].lerp(c[3], t);
    let e = a.lerp(b, t);
    let f = b.lerp(d, t);
    let g = e.lerp(f, t);
    ([c[0], a, e, g], [g, f, d, c[3]])
}

/// The part of a cubic between t0 and t1.
pub fn sub_cubic(c: [V; 4], t0: f64, t1: f64) -> [V; 4] {
    let mut c = c;
    let mut t1 = t1;
    if t0 > 1e-12 {
        c = split_cubic(c, t0).1;
        t1 = if t0 < 1.0 { (t1 - t0) / (1.0 - t0) } else { 1.0 };
    }
    if t1 < 1.0 - 1e-12 {
        c = split_cubic(c, t1.max(0.0)).0;
    }
    c
}

/// A cubic's length (to a fraction of a pixel).
pub fn cubic_len(c: [V; 4]) -> f64 {
    let k = ((c[1] - c[0]).len() + (c[2] - c[1]).len() + (c[3] - c[2]).len()).ceil().clamp(8.0, 256.0) as usize;
    let mut l = 0.0;
    let mut prev = c[0];
    for j in 1..=k {
        let q = bez(c, j as f64 / k as f64);
        l += (q - prev).len();
        prev = q;
    }
    l
}

/// A cubic's speed (length of its derivative) at t.
fn bez_speed(c: [V; 4], t: f64) -> f64 {
    let u = 1.0 - t;
    ((c[1] - c[0]) * (3.0 * u * u) + (c[2] - c[1]) * (6.0 * u * t) + (c[3] - c[2]) * (3.0 * t * t)).len()
}

/// A cubic's length from its start to t (Gauss-Legendre, 16 points on each of 4 quarters).
fn bez_len_to(c: [V; 4], t: f64) -> f64 {
    const X: [f64; 8] = [0.0950125098376374, 0.2816035507792589, 0.4580167776572274, 0.6178762444026438, 0.7554044083550030, 0.8656312023878318, 0.9445750230732326, 0.9894009349916499];
    const W: [f64; 8] = [0.1894506104550685, 0.1826034150449236, 0.1691565193950025, 0.1495959888165767, 0.1246289712555339, 0.0951585116824928, 0.0622535239386479, 0.0271524594117541];
    let mut total = 0.0;
    let q = 4;
    for k in 0..q {
        let (a, b) = (t * k as f64 / q as f64, t * (k + 1) as f64 / q as f64);
        let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
        for i in 0..8 {
            total += W[i] * h * (bez_speed(c, m - h * X[i]) + bez_speed(c, m + h * X[i]));
        }
    }
    total
}

/// Where along a cubic (its parameter) the length from its start reaches `d` (`from_end`: from its end).
pub fn cubic_t_at(c: [V; 4], d: f64, from_end: bool) -> f64 {
    let total = bez_len_to(c, 1.0);
    if total <= 1e-12 {
        return if from_end { 1.0 } else { 0.0 };
    }
    let want = if from_end { total - d } else { d }.clamp(0.0, total);
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let mut t = want / total;
    for _ in 0..60 {
        let f = bez_len_to(c, t) - want;
        if f.abs() < 1e-10 {
            break;
        }
        if f > 0.0 { hi = t } else { lo = t }
        let sp = bez_speed(c, t);
        let nt = if sp > 1e-9 { t - f / sp } else { (lo + hi) / 2.0 };
        t = if nt > lo && nt < hi { nt } else { (lo + hi) / 2.0 };
    }
    t
}

/// The parameter of the place on a cubic nearest `q`.
pub fn cubic_nearest_t(c: [V; 4], q: V) -> f64 {
    let k = 64;
    let mut best = (f64::MAX, 0.0);
    for j in 0..=k {
        let t = j as f64 / k as f64;
        let d = (bez(c, t) - q).len();
        if d < best.0 {
            best = (d, t);
        }
    }
    // Golden-section refinement round the best sample.
    let (mut lo, mut hi) = ((best.1 - 1.0 / k as f64).max(0.0), (best.1 + 1.0 / k as f64).min(1.0));
    for _ in 0..40 {
        let m1 = lo + (hi - lo) * 0.382;
        let m2 = lo + (hi - lo) * 0.618;
        if (bez(c, m1) - q).len() < (bez(c, m2) - q).len() {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    (lo + hi) / 2.0
}

/// A piece of the curve, the width at its start, middle and end, the edge each half belongs to, and the
/// rounded corner it is the arc of (if it is one).
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub piece: Piece,
    pub w: [f64; 3],
    pub edge: [usize; 2],
    pub corner: Option<usize>,
}

impl Seg {
    pub fn width(&self, t: f64) -> f64 {
        if t < 0.5 { self.w[0] + (self.w[1] - self.w[0]) * 2.0 * t } else { self.w[1] + (self.w[2] - self.w[1]) * (2.0 * t - 1.0) }
    }
    pub fn edge_at(&self, t: f64) -> usize {
        if t < 0.5 { self.edge[0] } else { self.edge[1] }
    }
}

/// How long a pinched point's handles are at curvature -1: this share of how
/// far each neighbour lies along the pinch's axis.
pub const PINCH: f64 = 0.5;

/// Where the circle rule's tangent starts giving way to the bisector of the chords, and where the bisector
/// has taken over (radians between them): a hairpin's circle can point almost backwards.
pub const GUARD_FROM: f64 = 50.0 * std::f64::consts::PI / 180.0;
pub const GUARD_TO: f64 = 70.0 * std::f64::consts::PI / 180.0;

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

pub fn circumcentre(a: V, b: V, c: V) -> Option<V> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    let scale = (b - a).len().max((c - b).len()).max(1e-9);
    if d.abs() < 1e-9 * scale * scale {
        return None;
    }
    let (a2, b2, c2) = (a.dot(a), b.dot(b), c.dot(c));
    Some(v((a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d, (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d))
}

fn smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The angle that turns direction `from` into direction `to` (radians, as `V::rotate` turns).
pub fn signed_angle(from: V, to: V) -> f64 {
    from.cross(to).atan2(from.dot(to))
}

/// The automatic tangent (unit) at `p` between its neighbours `a` and `b`: the circle rule, guarded.
pub fn auto_dir(a: V, p: V, b: V) -> V {
    let (ui, uo) = ((p - a).norm(), (b - p).norm());
    let s = ui + uo;
    let bis = if s.len() < 1e-9 {
        let u = if ui.len() > 0.0 { ui } else { uo };
        u.perp()
    } else {
        s.norm()
    };
    let ab = b - a;
    if ab.len() < 1e-9 || ui.len() == 0.0 || uo.len() == 0.0 {
        return bis;
    }
    let Some(c) = circumcentre(a, p, b) else { return bis };
    let mut t = (p - c).perp().norm();
    if t.dot(ab) < 0.0 {
        t = -t;
    }
    let dev = t.dot(bis).clamp(-1.0, 1.0).acos();
    let w = smoothstep((dev - GUARD_FROM) / (GUARD_TO - GUARD_FROM));
    let d = t * (1.0 - w) + bis * w;
    if d.len() < 1e-9 { bis } else { d.norm() }
}

/// The direction a point's pinned handles turn from: the automatic tangent, or, where one side is pinned
/// to length 0 and the other is not, that straight side's direction.
fn base_dir(a: V, p: V, b: V, h: &Handles) -> V {
    let (ui, uo) = ((p - a).norm(), (b - p).norm());
    if h.len[0] <= 1e-12 && h.len[1] > 1e-12 && ui.len() > 0.0 {
        return ui;
    }
    if h.len[1] <= 1e-12 && h.len[0] > 1e-12 && uo.len() > 0.0 {
        return uo;
    }
    auto_dir(a, p, b)
}

/// A handle's length for curvature `c` on a side whose chord is `chord`, the handle going along `d`: an
/// arc's, `c L / (3 cos^2(a/2))`, the angle a at most 90 degrees.
pub fn side_len(c: f64, chord: V, d: V) -> f64 {
    let l = chord.len();
    if c <= 0.0 || l < 1e-12 {
        return 0.0;
    }
    let a = (d.dot(chord) / l).abs().clamp(0.0, 1.0).acos().min(std::f64::consts::FRAC_PI_2);
    c * l / (3.0 * (a / 2.0).cos().powi(2))
}

/// A middle point's two handles (as points), between neighbours `a` and `b`.
fn middle_handles(a: V, q: &GPt, b: V) -> (V, V) {
    let p = q.p;
    match q.handles {
        None if q.curv < 0.0 => {
            let ax = pinch_axis(a, p, b);
            let k = -q.curv.max(-1.0) * PINCH;
            let (ka, kb) = ((a - p).dot(ax).max(0.0), (b - p).dot(ax).max(0.0));
            (p + ax * (k * ka), p + ax * (k * kb))
        }
        None => {
            let d = auto_dir(a, p, b);
            let c = q.curv.min(1.0);
            (p - d * side_len(c, p - a, d), p + d * side_len(c, b - p, d))
        }
        Some(h) => {
            let base = base_dir(a, p, b, &h);
            let (di, dout) = (base.rotate(h.turn[0]), base.rotate(h.turn[1]));
            (p - di * side_len(h.len[0], p - a, di), p + dout * side_len(h.len[1], b - p, dout))
        }
    }
}

/// An open object's end's handle: it aims at its neighbour's handle (`toward`; the neighbour itself if that
/// handle is on the end), half way at curvature 1. `side`: 1 for the first point (its outgoing handle), 0 for
/// the last (its incoming one).
fn end_handle(q: &GPt, toward: V, nb: V, side: usize) -> V {
    let p = q.p;
    let aim = if (toward - p).len() > 1e-9 { toward - p } else { nb - p };
    match q.handles {
        None => p + aim * (q.curv.clamp(0.0, 1.0) * 0.5),
        Some(h) => p + aim.rotate(h.turn[side]) * (h.len[side].max(0.0) * 0.5),
    }
}

/// Whether point i is a middle point (has two neighbours).
fn is_middle(i: usize, n: usize, cyc: bool) -> bool {
    cyc || (i > 0 && i + 1 < n)
}

/// Whether a point at `p` with handle tips `hin` (incoming) and `hout` (outgoing) is smooth: both handles
/// there and in one line through it, on opposite sides. Not for a cusp, a pinch (both on one side) or a
/// handle of no length.
pub fn in_line(p: V, hin: V, hout: V) -> bool {
    let (a, b) = (p - hin, hout - p);
    if a.len() < 1e-9 || b.len() < 1e-9 {
        return false;
    }
    let (a, b) = (a.norm(), b.norm());
    a.dot(b) > 0.0 && a.cross(b).abs() < 1e-6
}

/// Every point's handles as points: (incoming, outgoing); an end's missing one is the point itself.
pub fn handle_points(pts: &[GPt], closed: bool) -> Vec<(V, V)> {
    let n = pts.len();
    let mut hs: Vec<(V, V)> = pts.iter().map(|q| (q.p, q.p)).collect();
    if n < 2 {
        return hs;
    }
    let cyc = closed && n >= 3;
    for i in 0..n {
        if is_middle(i, n, cyc) {
            hs[i] = middle_handles(pts[(i + n - 1) % n].p, &pts[i], pts[(i + 1) % n].p);
        }
    }
    if !cyc {
        hs[0].1 = end_handle(&pts[0], hs[1].0, pts[1].p, 1);
        let m = n - 1;
        hs[m].0 = end_handle(&pts[m], hs[m - 1].1, pts[m - 1].p, 0);
    }
    hs
}

/// Edge i's cubic (from point i to the next).
fn edge_cubics(pts: &[GPt], closed: bool, hs: &[(V, V)]) -> Vec<[V; 4]> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let m = if closed && n >= 3 { n } else { n - 1 };
    (0..m)
        .map(|i| {
            let j = (i + 1) % n;
            [pts[i].p, hs[i].1, hs[j].0, pts[j].p]
        })
        .collect()
}

/// Whether the curve turns sharply at a point with these handles (a corner roundness can round): a handle of
/// length 0, or two handles not in line.
fn is_corner(p: V, h: (V, V)) -> bool {
    let (din, dout) = (p - h.0, h.1 - p);
    if din.len() < 1e-6 || dout.len() < 1e-6 {
        return true;
    }
    din.norm().dot(dout.norm()) < (2.0f64).to_radians().cos()
}

/// A rounded corner's arc: where it starts on the incoming edge and ends on the outgoing one (parameters), its
/// ends, its control point and weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub t_in: f64,
    pub t_out: f64,
    pub s: V,
    pub q: V,
    pub e: V,
    pub w: f64,
    /// The directions the curve goes at s and at e.
    pub ds: V,
    pub de: V,
}

/// The rounded corners' arcs, per point (None: not rounded, or nothing to round).
fn round_arcs(pts: &[GPt], closed: bool, hs: &[(V, V)], cubics: &[[V; 4]]) -> Vec<Option<Arc>> {
    let n = pts.len();
    let cyc = closed && n >= 3;
    let mut out = vec![None; n];
    if n < 3 {
        return out;
    }
    let mut want = vec![[0.0f64; 2]; n];
    for i in 0..n {
        let q = &pts[i];
        if !is_middle(i, n, cyc) || (q.round[0] <= 0.0 && q.round[1] <= 0.0) || (q.handles.is_none() && q.curv < 0.0) || !is_corner(q.p, hs[i]) {
            continue;
        }
        want[i] = [q.round[0].max(0.0), q.round[1].max(0.0)];
    }
    if want.iter().all(|w| w[0] <= 0.0 && w[1] <= 0.0) {
        return out;
    }
    // Two reaches that would overlap on one edge are scaled down together.
    let mut reach = want.clone();
    for (e, c) in cubics.iter().enumerate() {
        let j = (e + 1) % n;
        let sum = want[e][1] + want[j][0];
        if sum <= 0.0 {
            continue;
        }
        let l = cubic_len(*c);
        if sum > l {
            let k = l / sum;
            reach[e][1] = want[e][1] * k;
            reach[j][0] = want[j][0] * k;
        }
    }
    for i in 0..n {
        if reach[i][0] <= 1e-9 && reach[i][1] <= 1e-9 {
            continue;
        }
        let ein = (i + n - 1) % n;
        let (cin, cout) = (cubics[ein], cubics[i]);
        let t_in = if reach[i][0] > 1e-9 { cubic_t_at(cin, reach[i][0], true) } else { 1.0 };
        let t_out = if reach[i][1] > 1e-9 { cubic_t_at(cout, reach[i][1], false) } else { 0.0 };
        let (s, e) = (bez(cin, t_in), bez(cout, t_out));
        let (ds, de) = (bez_dir(cin, t_in), bez_dir(cout, t_out));
        let den = ds.cross(de);
        if den.abs() < 1e-9 {
            continue;
        }
        let k = (e - s).cross(de) / den;
        let q = s + ds * k;
        if k <= 1e-9 || (e - q).dot(de) <= 1e-9 {
            continue;
        }
        let turn = ds.dot(de).clamp(-1.0, 1.0).acos();
        out[i] = Some(Arc { t_in, t_out, s, q, e, w: (turn / 2.0).cos(), ds, de });
    }
    out
}

/// The curve of an object as pieces (empty for a lone point). A closed object needs 3 points or more; with
/// fewer it is drawn as an open one.
pub fn pieces(pts: &[GPt], closed: bool) -> Vec<Seg> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let cyc = closed && n >= 3;
    let hs = handle_points(pts, closed);
    let cubics = edge_cubics(pts, closed, &hs);
    let arcs = round_arcs(pts, closed, &hs, &cubics);
    let m = cubics.len();
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let mut out = Vec::with_capacity(2 * m);
    for i in 0..m {
        let j = (i + 1) % n;
        if let Some(a) = arcs[i] {
            let ein = (i + n - 1) % n;
            let ws = lerp(pts[ein].thick, pts[i].thick, a.t_in);
            let we = lerp(pts[i].thick, pts[j].thick, a.t_out);
            out.push(Seg { piece: Piece::Conic(a.s, a.q, a.e, a.w), w: [ws, pts[i].thick, we], edge: [ein, i], corner: Some(i) });
        }
        let t0 = arcs[i].map(|a| a.t_out).unwrap_or(0.0);
        let t1 = arcs[j].filter(|_| cyc || j + 1 < n).map(|a| a.t_in).unwrap_or(1.0);
        if t1 - t0 > 1e-9 {
            let c = sub_cubic(cubics[i], t0, t1);
            let (ta, tb) = (pts[i].thick, pts[j].thick);
            out.push(Seg { piece: Piece::Cubic(c[0], c[1], c[2], c[3]), w: [lerp(ta, tb, t0), lerp(ta, tb, (t0 + t1) / 2.0), lerp(ta, tb, t1)], edge: [i, i], corner: None });
        }
    }
    out
}

/// Per point, whether a roundness can round it: a middle point that is a corner (sharp, or with broken
/// handles), not smooth and not pinched. Elsewhere a roundness does nothing (and shows nothing).
pub fn roundable(pts: &[GPt], closed: bool) -> Vec<bool> {
    let n = pts.len();
    let cyc = closed && n >= 3;
    if n < 3 {
        return vec![false; n];
    }
    let hs = handle_points(pts, closed);
    (0..n).map(|i| is_middle(i, n, cyc) && !(pts[i].handles.is_none() && pts[i].curv < 0.0) && is_corner(pts[i].p, hs[i])).collect()
}

/// The rounded corners' arcs of an object, per point.
pub fn arcs(pts: &[GPt], closed: bool) -> Vec<Option<Arc>> {
    let hs = handle_points(pts, closed);
    let cubics = edge_cubics(pts, closed, &hs);
    round_arcs(pts, closed, &hs, &cubics)
}

/// A rounded corner's would-be point (a tick): the corner (point index), the side (0 where the arc starts,
/// 1 where it ends), where it is and the direction the curve goes there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub i: usize,
    pub side: usize,
    pub at: V,
    pub dir: V,
}

pub fn ticks(pts: &[GPt], closed: bool) -> Vec<Tick> {
    let mut out = Vec::new();
    for (i, a) in arcs(pts, closed).into_iter().enumerate() {
        let Some(a) = a else { continue };
        if pts[i].round[0] > 0.0 {
            out.push(Tick { i, side: 0, at: a.s, dir: a.ds });
        }
        if pts[i].round[1] > 0.0 {
            out.push(Tick { i, side: 1, at: a.e, dir: a.de });
        }
    }
    out
}

/// The rounded corner whose arc passes nearest `at` (within `tol`), if any.
pub fn corner_at(pts: &[GPt], closed: bool, at: V, tol: f64) -> Option<usize> {
    let mut best: Option<(f64, Option<usize>)> = None;
    for s in pieces(pts, closed) {
        let k = 24;
        for j in 0..=k {
            let d = (s.piece.at(j as f64 / k as f64) - at).len();
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, s.corner));
            }
        }
    }
    best.filter(|b| b.0 <= tol).and_then(|b| b.1)
}

/// The handles that point i would have if it were automatic.
fn auto_handles(pts: &[GPt], closed: bool, i: usize) -> (V, V) {
    let mut q = pts.to_vec();
    q[i].handles = None;
    handle_points(&q, closed)[i]
}

/// Pins point i's handles to `want_in` / `want_out` (as points; None: as they are now), relative to its
/// neighbours as they are now. Ends have one handle (the other is ignored).
pub fn pin(pts: &mut [GPt], closed: bool, i: usize, want_in: Option<V>, want_out: Option<V>) {
    let n = pts.len();
    if n < 2 || i >= n {
        return;
    }
    let cyc = closed && n >= 3;
    let hs = handle_points(pts, closed);
    let p = pts[i].p;
    let win = want_in.unwrap_or(hs[i].0);
    let wout = want_out.unwrap_or(hs[i].1);
    if is_middle(i, n, cyc) {
        let (a, b) = (pts[(i + n - 1) % n].p, pts[(i + 1) % n].p);
        let (vin, vout) = (p - win, wout - p);
        let (zin, zout) = (vin.len() < 1e-9, vout.len() < 1e-9);
        let probe = Handles { turn: [0.0; 2], len: [if zin { 0.0 } else { 1.0 }, if zout { 0.0 } else { 1.0 }] };
        let base = base_dir(a, p, b, &probe);
        let tout = if zout { None } else { Some(signed_angle(base, vout.norm())) };
        let tin = if zin { None } else { Some(signed_angle(base, vin.norm())) };
        let (tin, tout) = match (tin, tout) {
            (Some(x), Some(y)) => (x, y),
            (Some(x), None) => (x, x),
            (None, Some(y)) => (y, y),
            (None, None) => (0.0, 0.0),
        };
        let unit_in = side_len(1.0, p - a, base.rotate(tin));
        let unit_out = side_len(1.0, b - p, base.rotate(tout));
        let lin = if zin || unit_in <= 1e-12 { 0.0 } else { vin.len() / unit_in };
        let lout = if zout || unit_out <= 1e-12 { 0.0 } else { vout.len() / unit_out };
        pts[i].handles = Some(Handles { turn: [tin, tout], len: [lin, lout] });
    } else {
        // An end: its one handle, relative to where it aims.
        let (side, toward, nb, want) = if i == 0 { (1, hs[1].0, pts[1].p, wout) } else { (0, hs[n - 2].1, pts[n - 2].p, win) };
        let aim = if (toward - p).len() > 1e-9 { toward - p } else { nb - p };
        let w = want - p;
        let mut h = pts[i].handles.unwrap_or(Handles { turn: [0.0; 2], len: [pts[i].curv.clamp(0.0, 1.0); 2] });
        if w.len() < 1e-9 || aim.len() < 1e-9 {
            h.len[side] = 0.0;
        } else {
            h.turn[side] = signed_angle(aim.norm(), w.norm());
            h.len[side] = w.len() / (0.5 * aim.len());
        }
        h.turn[1 - side] = h.turn[side];
        h.len[1 - side] = 0.0;
        pts[i].handles = Some(h);
    }
}

/// Pins several points' handles (middle points first, ends after them: an end aims at its neighbour's
/// handle). A point whose automatic handles come within `keep_auto` px of what it is pinned to stays automatic.
pub fn pin_many(pts: &mut [GPt], closed: bool, wants: &[(usize, Option<V>, Option<V>)], keep_auto: f64) {
    let n = pts.len();
    let cyc = closed && n >= 3;
    for pass in 0..2 {
        for &(i, win, wout) in wants {
            if i >= n || (pass == 0) != is_middle(i, n, cyc) {
                continue;
            }
            if keep_auto > 0.0 && pts[i].curv >= 0.0 {
                let (ai, ao) = auto_handles(pts, closed, i);
                let near = |w: Option<V>, a: V| w.is_none_or(|w| (w - a).len() <= keep_auto);
                let ends_ok = if is_middle(i, n, cyc) { near(win, ai) && near(wout, ao) } else if i == 0 { near(wout, ao) } else { near(win, ai) };
                if ends_ok {
                    pts[i].handles = None;
                    continue;
                }
            }
            pin(pts, closed, i, win, wout);
        }
    }
}

/// Splits edge e at the place nearest `at`: a new point there whose handles, and the handles of the two
/// points of that edge on it, are the edge's two halves (de Casteljau). Nothing of the curve changes; points
/// whose automatic handles do the same stay automatic. The new points and the new point's index.
pub fn split(pts: &[GPt], closed: bool, e: usize, at: V) -> Option<(Vec<GPt>, usize)> {
    let n = pts.len();
    let cyc = closed && n >= 3;
    let m = if cyc { n } else { n.saturating_sub(1) };
    if e >= m {
        return None;
    }
    let hs = handle_points(pts, closed);
    let j = (e + 1) % n;
    let c = [pts[e].p, hs[e].1, hs[j].0, pts[j].p];
    let t = cubic_nearest_t(c, at).clamp(1e-4, 1.0 - 1e-4);
    let (l, r) = split_cubic(c, t);
    let k = e + 1;
    let mut out = pts.to_vec();
    let new = GPt { p: l[3], thick: pts[e].thick + (pts[j].thick - pts[e].thick) * t, curv: 1.0, even: pts[e].even && pts[j].even, handles: None, round: [0.0; 2] };
    out.insert(k, new);
    let bi = if j == 0 { 0 } else { j + 1 };
    let a_in = is_middle(e, n, cyc).then_some(hs[e].0);
    let b_out = is_middle(j, n, cyc).then_some(hs[j].1);
    pin_many(&mut out, closed, &[(e, a_in, Some(l[1])), (k, Some(l[2]), Some(r[1])), (bi, Some(r[2]), b_out)], 0.1);
    Some((out, k))
}

/// The far handles of the points beside point k: the incoming one of the point before it, the outgoing one
/// of the point after it (None where that point is an end).
pub fn far_handles(pts: &[GPt], closed: bool, k: usize) -> (Option<V>, Option<V>) {
    let n = pts.len();
    let cyc = closed && n >= 3;
    if k >= n || n < 3 {
        return (None, None);
    }
    let hs = handle_points(pts, closed);
    let a = (k + n - 1) % n;
    let b = (k + 1) % n;
    let fa = (a != k && (cyc || k > 0) && is_middle(a, n, cyc)).then_some(hs[a].0);
    let fb = (b != k && (cyc || k + 1 < n) && is_middle(b, n, cyc)).then_some(hs[b].1);
    (fa, fb)
}

/// Point k automatic, the points beside it keeping `far` (their far handles, as points: see `far_handles`)
/// and their near handles in line with them at their automatic length: whatever happens to point k, nothing
/// beyond its neighbours changes. A neighbour whose far handle has length 0 (a sharp point) is left as it is.
pub fn keep_beside(pts: &mut [GPt], closed: bool, k: usize, far: (Option<V>, Option<V>)) {
    let n = pts.len();
    if k >= n || n < 3 {
        return;
    }
    pts[k].handles = None;
    let mut wants = Vec::new();
    if let Some(fa) = far.0 {
        let a = (k + n - 1) % n;
        let pa = pts[a].p;
        let d = (pa - fa).norm();
        if d.len() > 0.0 {
            let out = pa + d * side_len(pts[a].curv.max(0.0), pts[k].p - pa, d);
            wants.push((a, Some(fa), Some(out)));
        }
    }
    if let Some(fb) = far.1 {
        let b = (k + 1) % n;
        let pb = pts[b].p;
        let d = (fb - pb).norm();
        if d.len() > 0.0 {
            let inn = pb - d * side_len(pts[b].curv.max(0.0), pb - pts[k].p, d);
            wants.push((b, Some(inn), Some(fb)));
        }
    }
    pin_many(pts, closed, &wants, 0.1);
}

/// The new point `k` (just split in) made automatic for a drag, the points beside it keeping their far
/// handles (`keep_beside` with the far handles they have now).
pub fn loosen(pts: &mut [GPt], closed: bool, k: usize) {
    let far = far_handles(pts, closed, k);
    keep_beside(pts, closed, k, far);
}

/// The rounded corner at point i made real: its arc's two ends become points on the curve (their handles the
/// arc's and the sides'), the corner point goes. The new points and the index of the first new one.
pub fn bake(pts: &[GPt], closed: bool, i: usize) -> Option<(Vec<GPt>, usize)> {
    let n = pts.len();
    let cyc = closed && n >= 3;
    if i >= n || !is_middle(i, n, cyc) {
        return None;
    }
    let hs = handle_points(pts, closed);
    let cubics = edge_cubics(pts, closed, &hs);
    let arcs = round_arcs(pts, closed, &hs, &cubics);
    let a = arcs[i]?;
    let (ia, ib) = ((i + n - 1) % n, (i + 1) % n);
    let ein = ia;
    let k = 4.0 * a.w / (3.0 * (1.0 + a.w));
    let s_out = a.s + (a.q - a.s) * k;
    let e_in = a.e + (a.q - a.e) * k;
    let left = sub_cubic(cubics[ein], 0.0, a.t_in);
    let right = sub_cubic(cubics[i], a.t_out, 1.0);
    let lerp = |x: f64, y: f64, t: f64| x + (y - x) * t;
    let q = &pts[i];
    let s_pt = GPt { p: a.s, thick: lerp(pts[ia].thick, q.thick, a.t_in), curv: 1.0, even: q.even, handles: None, round: [0.0; 2] };
    let e_pt = GPt { p: a.e, thick: lerp(q.thick, pts[ib].thick, a.t_out), curv: 1.0, even: q.even, handles: None, round: [0.0; 2] };
    let mut out = pts.to_vec();
    out.remove(i);
    out.insert(i, e_pt);
    out.insert(i, s_pt);
    let (si, ei) = (i, i + 1);
    let fix = |x: usize| if x > i { x + 1 } else { x };
    let (ia2, ib2) = (fix(ia), fix(ib));
    let mut wants: Vec<(usize, Option<V>, Option<V>)> = Vec::new();
    // The neighbours keep their far handles; their near ones become the sides' remaining parts.
    let ia_in = if is_middle(ia, n, cyc) { Some(hs[ia].0) } else { None };
    wants.push((ia2, ia_in, Some(left[1])));
    let ib_out = if is_middle(ib, n, cyc) { Some(hs[ib].1) } else { None };
    wants.push((ib2, Some(right[2]), ib_out));
    // A tick with no reach on its side is the corner point itself: its side has no handle of its own.
    let s_in = if a.t_in >= 1.0 - 1e-9 { hs[i].0 } else { left[2] };
    let e_out = if a.t_out <= 1e-9 { hs[i].1 } else { right[1] };
    wants.push((si, Some(s_in), Some(s_out)));
    wants.push((ei, Some(e_in), Some(e_out)));
    pin_many(&mut out, closed, &wants, 0.1);
    Some((out, si))
}

/// An open object made closed: its two ends keep their handles (the old segments stay exactly as they were),
/// their new handles on the closing segment in line with them, as long as their curvature makes them.
pub fn close_keeping(pts: &[GPt]) -> Vec<GPt> {
    let n = pts.len();
    let mut out = pts.to_vec();
    if n < 3 {
        return out;
    }
    let hs = handle_points(pts, false);
    let m = n - 1;
    let (p0, pm) = (pts[0].p, pts[m].p);
    let out0 = hs[0].1;
    let in_m = hs[m].0;
    let d0 = (out0 - p0).norm();
    let dm = (pm - in_m).norm();
    let in0 = if d0.len() > 0.0 { p0 - d0 * side_len(pts[0].curv.max(0.0), p0 - pm, d0) } else { p0 };
    let out_m = if dm.len() > 0.0 { pm + dm * side_len(pts[m].curv.max(0.0), p0 - pm, dm) } else { pm };
    pin_many(&mut out, true, &[(0, Some(in0), Some(out0)), (m, Some(in_m), Some(out_m))], 0.1);
    out
}

/// The points `idx` (in order) of an object as an open object of their own, its two ends keeping the
/// handles they had (the curve between them stays as it was). Rounded corners at the ends should be baked
/// first (an end has no corner to round).
pub fn run_keeping(pts: &[GPt], closed: bool, idx: &[usize]) -> Vec<GPt> {
    let hs = handle_points(pts, closed);
    let mut out: Vec<GPt> = idx.iter().map(|&i| pts[i]).collect();
    let k = out.len();
    if k < 2 {
        for q in &mut out {
            q.handles = None;
            q.round = [0.0; 2];
        }
        return out;
    }
    out[0].round = [0.0; 2];
    out[k - 1].round = [0.0; 2];
    let (first, last) = (idx[0], idx[k - 1]);
    pin_many(&mut out, false, &[(0, None, Some(hs[first].1)), (k - 1, Some(hs[last].0), None)], 0.1);
    out
}

/// The roundness reach (px) that a fraction `f` (0..1) of a corner's roundness means at point i: half the
/// shorter side times f when even, half each side times f when free.
pub fn reach_of(pts: &[GPt], closed: bool, i: usize, f: f64) -> [f64; 2] {
    let n = pts.len();
    let cyc = closed && n >= 3;
    if n < 3 || !is_middle(i, n, cyc) {
        return [0.0; 2];
    }
    let p = pts[i].p;
    let (la, lb) = ((p - pts[(i + n - 1) % n].p).len() / 2.0, (pts[(i + 1) % n].p - p).len() / 2.0);
    let f = f.max(0.0);
    if pts[i].even {
        let m = la.min(lb);
        [m * f, m * f]
    } else {
        [la * f, lb * f]
    }
}

/// The fraction (0..1, the bar's) a corner's reach on `side` means now (the inverse of `reach_of`).
pub fn fraction_of(pts: &[GPt], closed: bool, i: usize, side: usize) -> f64 {
    let one = reach_of(pts, closed, i, 1.0);
    if one[side] <= 1e-9 { 0.0 } else { pts[i].round[side] / one[side] }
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

/// How long the curve is along each edge (from point i to the next one; a rounded corner's arc belongs half to
/// the edge before it, half to the one after it, as in `Sample::edge`).
pub fn edge_lengths(pts: &[GPt], closed: bool) -> Vec<f64> {
    let n = pts.len();
    let mut out = vec![0.0; if closed && n >= 3 { n } else { n.saturating_sub(1) }];
    for s in pieces(pts, closed) {
        match s.piece {
            Piece::Line(a, b) => out[s.edge[0]] += (b - a).len(),
            Piece::Cubic(a, b, c, d) => out[s.edge[0]] += bez_len_to([a, b, c, d], 1.0),
            Piece::Conic(..) => {
                // 128 chords: off by less than 0.01 % on a half circle.
                let mut prev = s.piece.at(0.0);
                for k in 1..=128 {
                    let q = s.piece.at(k as f64 / 128.0);
                    out[s.edge[(k > 64) as usize]] += (q - prev).len();
                    prev = q;
                }
            }
        }
    }
    out
}

/// The length of the curve between points i and j, given its `edge_lengths`: on a closed one (`n` points, as many
/// edges) the shorter way round.
pub fn length_between(edges: &[f64], n: usize, i: usize, j: usize) -> f64 {
    let (a, b) = (i.min(j), i.max(j));
    let along: f64 = edges[a..b].iter().sum();
    if edges.len() == n && n > 0 { along.min(edges.iter().sum::<f64>() - along) } else { along }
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
        return q.iter().map(|&p| GPt { p, thick, curv: 0.0, ..GPt::default() }).collect();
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
    let build = |idx: &[usize]| -> Vec<GPt> { idx.iter().map(|&k| GPt { p: q[k], thick, curv: if is_corner(k) { 0.0 } else { 1.0 }, ..GPt::default() }).collect() };
    loop {
        let pts = build(&chosen);
        let fitted = flatten(&pieces(&pts, false), 1.0);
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
    let fitted = flatten(&pieces(pts, false), 1.0);
    dev_to_curve(raw, &fitted).into_iter().fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64, c: f64) -> Vec<GPt> {
        vec![gpt(x0, y0, 2.0, c), gpt(x1, y0, 2.0, c), gpt(x1, y1, 2.0, c), gpt(x0, y1, 2.0, c)]
    }

    fn rounded(x0: f64, y0: f64, x1: f64, y1: f64, reach: [[f64; 2]; 4], even: bool) -> Vec<GPt> {
        let mut r = rect(x0, y0, x1, y1, 0.0);
        for (p, q) in r.iter_mut().zip(reach) {
            p.round = q;
            p.even = even;
        }
        r
    }

    /// The largest distance from curve a to curve b and back.
    fn gap(a: &[GPt], ca: bool, b: &[GPt], cb: bool) -> f64 {
        let (sa, sb) = (samples(a, ca, 0.05), samples(b, cb, 0.05));
        let ab = sa.iter().map(|s| nearest_on(&sb, s.p, cb).0).fold(0.0, f64::max);
        let ba = sb.iter().map(|s| nearest_on(&sa, s.p, ca).0).fold(0.0, f64::max);
        ab.max(ba)
    }

    #[test]
    fn a_square_at_curvature_1_is_its_circumscribed_circle() {
        let s = samples(&rect(0.0, 0.0, 200.0, 200.0, 1.0), true, 0.05);
        let r = 100.0 * 2f64.sqrt();
        let worst = s.iter().map(|x| ((x.p - v(100.0, 100.0)).len() - r).abs()).fold(0.0, f64::max);
        assert!(worst < 0.05, "{worst}");
    }

    #[test]
    fn a_circle_through_points_at_any_spacing_stays_a_circle() {
        for angles in [[0.0, 40.0, 150.0, 200.0, 290.0], [10.0, 20.0, 100.0, 250.0, 260.0]] {
            let pts: Vec<GPt> = angles.iter().map(|a: &f64| gpt(100.0 + 90.0 * a.to_radians().cos(), 100.0 + 90.0 * a.to_radians().sin(), 2.0, 1.0)).collect();
            let s = samples(&pts, true, 0.05);
            let worst = s.iter().map(|x| ((x.p - v(100.0, 100.0)).len() - 90.0).abs()).fold(0.0, f64::max);
            // One cubic per edge: a 150-degree edge is 0.6 % off its arc.
            assert!(worst < 0.6, "{angles:?}: {worst}");
        }
    }

    #[test]
    fn roundness_rounds_corners_exactly() {
        // A square rounded all the way: the circle in it.
        let c = rounded(0.0, 0.0, 200.0, 200.0, [[100.0, 100.0]; 4], true);
        let s = samples(&c, true, 0.05);
        let worst = s.iter().map(|x| ((x.p - v(100.0, 100.0)).len() - 100.0).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-6, "{worst}");
        // A 400 x 200 rectangle, reach 50: circular corners of radius 50, straight sides between them.
        let r = rounded(0.0, 0.0, 400.0, 200.0, [[50.0, 50.0]; 4], true);
        for x in samples(&r, true, 0.05) {
            if x.p.x < 50.0 && x.p.y < 50.0 {
                assert!(((x.p - v(50.0, 50.0)).len() - 50.0).abs() < 1e-6, "{:?}", x.p);
            }
            if x.p.x > 60.0 && x.p.x < 340.0 && x.p.y < 100.0 {
                assert!(x.p.y.abs() < 1e-9);
            }
        }
        // Free corners reaching half of each side: the ellipse 400 x 200.
        let e = rounded(0.0, 0.0, 400.0, 200.0, [[100.0, 200.0], [200.0, 100.0], [100.0, 200.0], [200.0, 100.0]], false);
        let worst = samples(&e, true, 0.05).iter().map(|x| (((x.p.x - 200.0) / 200.0).powi(2) + ((x.p.y - 100.0) / 100.0).powi(2) - 1.0).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-9, "{worst}");
        // Reaches that would overlap on a side are scaled down together.
        let o = rounded(0.0, 0.0, 100.0, 100.0, [[80.0, 80.0]; 4], true);
        let worst = samples(&o, true, 0.05).iter().map(|x| ((x.p - v(50.0, 50.0)).len() - 50.0).abs()).fold(0.0, f64::max);
        assert!(worst < 0.1, "{worst}");
    }

    #[test]
    fn a_smooth_point_has_no_corner_to_round() {
        let mut r = rect(0.0, 0.0, 200.0, 200.0, 1.0);
        r[0].round = [50.0, 50.0];
        assert!(arcs(&r, true)[0].is_none());
        assert!(gap(&r, true, &rect(0.0, 0.0, 200.0, 200.0, 1.0), true) < 1e-9);
    }

    #[test]
    fn every_sample_knows_its_edge() {
        let pts = rounded(0.0, 0.0, 100.0, 100.0, [[25.0, 25.0]; 4], true);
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
        assert!(open.iter().any(|s| s.edge == 1));
        assert!(open.iter().all(|s| s.edge <= 1));
    }

    #[test]
    fn pinned_handles_are_what_they_were_pinned_to() {
        let mut pts = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(120.0, -40.0, 2.0, 1.0), gpt(250.0, 30.0, 2.0, 1.0), gpt(330.0, 160.0, 2.0, 1.0), gpt(150.0, 200.0, 2.0, 1.0)];
        for closed in [false, true] {
            let want = [(1usize, v(70.0, -70.0), v(160.0, -10.0)), (2, v(220.0, 60.0), v(290.0, 20.0))];
            for &(i, a, b) in &want {
                pin(&mut pts, closed, i, Some(a), Some(b));
            }
            let hs = handle_points(&pts, closed);
            for &(i, a, b) in &want {
                assert!((hs[i].0 - a).len() < 1e-9 && (hs[i].1 - b).len() < 1e-9, "{closed} {i}: {:?}", hs[i]);
            }
            pin(&mut pts, closed, 0, None, Some(v(30.0, 20.0)));
            assert!((handle_points(&pts, closed)[0].1 - v(30.0, 20.0)).len() < 1e-9);
        }
    }

    #[test]
    fn splitting_keeps_the_curve() {
        let open = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(150.0, 80.0, 2.0, 1.0), gpt(300.0, 0.0, 2.0, 1.0), gpt(450.0, 90.0, 2.0, 1.0)];
        let blob = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(200.0, -30.0, 2.0, 0.6), gpt(260.0, 120.0, 2.0, 1.0), gpt(90.0, 210.0, 2.0, 0.0), gpt(-40.0, 90.0, 2.0, 1.0)];
        let rr = rounded(0.0, 0.0, 400.0, 200.0, [[50.0, 50.0]; 4], true);
        for (pts, closed) in [(&open, false), (&blob, true), (&rr, true)] {
            let s = samples(pts, closed, 0.2);
            for k in [s.len() / 7, s.len() / 3, s.len() / 2, 5 * s.len() / 6] {
                let at = s[k].p;
                let e = s[k].edge;
                if corner_at(pts, closed, at, 0.5).is_some() {
                    continue;
                }
                let (after, i) = split(pts, closed, e, at).unwrap();
                assert_eq!(after.len(), pts.len() + 1);
                assert!((after[i].p - at).len() < 0.5, "{:?} {:?}", after[i].p, at);
                let g = gap(pts, closed, &after, closed);
                assert!(g < 0.05, "closed {closed}, sample {k}: {g}");
            }
        }
    }

    #[test]
    fn a_split_loosened_for_a_drag_keeps_the_far_segments() {
        let blob = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(200.0, -30.0, 2.0, 1.0), gpt(260.0, 120.0, 2.0, 1.0), gpt(90.0, 210.0, 2.0, 1.0), gpt(-40.0, 90.0, 2.0, 1.0)];
        let s = samples(&blob, true, 0.2);
        let edge_of = |pts: &[GPt], e: usize| -> Vec<V> { samples(pts, true, 0.05).into_iter().filter(|x| x.edge == e).map(|x| x.p).collect() };
        let k = s.iter().position(|x| x.edge == 1).unwrap() + 10;
        let (mut after, i) = split(&blob, true, 1, s[k].p).unwrap();
        let far = far_handles(&after, true, i);
        loosen(&mut after, true, i);
        // Then dragged 30 px (the neighbours keeping their far handles all the while): the segments beyond the
        // new point's neighbours stay.
        after[i].p = after[i].p + v(20.0, 22.0);
        keep_beside(&mut after, true, i, far);
        for (old_e, new_e) in [(0usize, 0usize), (3, 4)] {
            let (a, b) = (edge_of(&blob, old_e), edge_of(&after, new_e));
            let worst = a.iter().map(|p| b.iter().map(|q| (*q - *p).len()).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
            assert!(worst < 0.5, "edge {old_e}: {worst}");
        }
    }

    #[test]
    fn baking_keeps_the_curve() {
        let rr = rounded(0.0, 0.0, 400.0, 200.0, [[50.0, 50.0]; 4], true);
        let circle = rounded(0.0, 0.0, 200.0, 200.0, [[100.0, 100.0]; 4], true);
        let free = rounded(0.0, 0.0, 400.0, 200.0, [[30.0, 70.0], [70.0, 30.0], [30.0, 70.0], [70.0, 30.0]], false);
        for pts in [&rr, &circle, &free] {
            let (b1, i) = bake(pts, true, 0).unwrap();
            assert_eq!(b1.len(), pts.len() + 1);
            assert!(b1[i].round == [0.0; 2] && b1[i + 1].round == [0.0; 2]);
            let g = gap(pts, true, &b1, true);
            assert!(g < 0.06, "{g}");
            // Another corner too.
            let (b2, _) = bake(&b1, true, 3).unwrap();
            let g = gap(pts, true, &b2, true);
            assert!(g < 0.06, "{g}");
        }
    }

    #[test]
    fn closing_keeps_the_old_segments() {
        let open = vec![gpt(659.0, 403.0, 2.0, 1.0), gpt(391.4, 530.5, 2.0, 1.0), gpt(574.7, 717.4, 2.0, 1.0), gpt(775.0, 597.0, 2.0, 0.0)];
        let closed = close_keeping(&open);
        let so: Vec<Sample> = samples(&open, false, 0.05);
        let sc = samples(&closed, true, 0.05);
        let worst = so.iter().map(|x| nearest_on(&sc, x.p, true).0).fold(0.0, f64::max);
        assert!(worst < 0.05, "{worst}");
    }

    #[test]
    fn a_run_cut_out_keeps_its_curve() {
        let blob = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(200.0, -30.0, 2.0, 1.0), gpt(260.0, 120.0, 2.0, 0.5), gpt(90.0, 210.0, 2.0, 1.0), gpt(-40.0, 90.0, 2.0, 1.0)];
        let run = run_keeping(&blob, true, &[1, 2, 3, 4]);
        let sb = samples(&blob, true, 0.05);
        let worst = samples(&run, false, 0.05).iter().map(|x| nearest_on(&sb, x.p, true).0).fold(0.0, f64::max);
        assert!(worst < 0.05, "{worst}");
    }

    #[test]
    fn ticks_sit_where_the_arcs_end() {
        let r = rounded(0.0, 0.0, 400.0, 200.0, [[50.0, 50.0]; 4], true);
        let t = ticks(&r, true);
        assert_eq!(t.len(), 8);
        assert!(t.iter().any(|k| k.i == 0 && k.side == 0 && (k.at - v(0.0, 50.0)).len() < 1e-6));
        assert!(t.iter().any(|k| k.i == 0 && k.side == 1 && (k.at - v(50.0, 0.0)).len() < 1e-6));
        assert_eq!(corner_at(&r, true, v(14.7, 14.7), 1.0), Some(0));
        assert_eq!(corner_at(&r, true, v(200.0, 0.0), 1.0), None);
    }

    #[test]
    fn segments_cross_or_not() {
        assert_eq!(seg_seg_dist(v(0.0, 0.0), v(10.0, 10.0), v(0.0, 10.0), v(10.0, 0.0)), 0.0);
        assert!((seg_seg_dist(v(0.0, 0.0), v(10.0, 0.0), v(0.0, 5.0), v(10.0, 5.0)) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn inside_a_closed_curve() {
        let s = samples(&rounded(0.0, 0.0, 100.0, 100.0, [[50.0, 50.0]; 4], true), true, 0.2);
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
        let s = samples(&after, false, 0.2);
        let worst = s.iter().map(|x| ((x.p - v(200.0, 200.0)).len() - 120.0).abs()).fold(0.0, f64::max);
        assert!(worst < 2.5, "{worst}");
        assert!(after[1..after.len() - 1].iter().all(|p| p.curv == 1.0));
    }

    #[test]
    fn a_pinched_point_is_a_funnel_and_a_straight_run_stays_straight() {
        let pts = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(100.0, 100.0, 2.0, -1.0), gpt(200.0, 0.0, 2.0, 1.0)];
        let s = samples(&pts, false, 0.1);
        assert!(s.iter().any(|x| x.p.dist(v(100.0, 100.0)) < 0.5));
        let near: Vec<&Sample> = s.iter().filter(|x| x.p.y > 90.0 && x.p.y < 99.5).collect();
        assert!(!near.is_empty() && near.iter().all(|x| (x.p.x - 100.0).abs() < 4.0), "{:?}", near.iter().map(|x| x.p).collect::<Vec<_>>());
        let at50 = s.iter().min_by(|a, b| (a.p.x - 50.0).abs().total_cmp(&(b.p.x - 50.0).abs())).unwrap();
        assert!(at50.p.y < 45.0, "{:?}", at50.p);
        let line = vec![gpt(0.0, 0.0, 2.0, 1.0), gpt(100.0, 0.0, 2.0, -1.0), gpt(200.0, 0.0, 2.0, 1.0)];
        assert!(samples(&line, false, 0.1).iter().all(|x| x.p.y.abs() < 1e-9));
    }

    #[test]
    fn a_square_pinched_at_every_corner_is_a_four_pointed_star() {
        let s = samples(&rect(0.0, 0.0, 100.0, 100.0, -1.0), true, 0.1);
        for c in [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 100.0), v(0.0, 100.0)] {
            assert!(s.iter().any(|x| x.p.dist(c) < 0.5), "{c:?}");
        }
        let top = s.iter().filter(|x| (x.p.x - 50.0).abs() < 2.0 && x.p.y < 50.0).map(|x| x.p.y).fold(f64::MAX, f64::min);
        assert!(top > 10.0 && top < 35.0, "{top}");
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
        let back = (h.left + h.right) * 0.5;
        assert!(!h.contains(back + v(0.5, 0.0)));
        assert!(h.contains(back + v((HEAD_NOTCH + 0.05) * len, 0.0)));
        assert!(h.contains(s.last().unwrap().p));
        let reach = h.outline().iter().map(|p| p.x).fold(f64::MIN, f64::max);
        assert!(reach < 300.0 - 0.2 && reach > 300.0 - 0.07 * len, "{reach}");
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
