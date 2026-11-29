//! The shape model of the Drawdoo plan, as plain math (no drawing, no system code):
//! - closed objects: every point is a corner OUTSIDE the curve; its curvature rounds the corner,
//!   0 = sharp, 1 = the corner's arc reaches the middle of both edges. Each corner is one rational
//!   quadratic Bezier (a conic arc), so 4 corners at curvature 1 are an EXACT ellipse (circle for a
//!   square), and anything between is a rounded rectangle;
//! - open objects: every point is ON the curve; its curvature is how smooth the curve passes through
//!   it, 0 = a sharp corner (straight segments), 1 = smooth (handles along the bisector, a third of
//!   each neighbouring chord long, which does not overshoot);
//! - width: each point has a thickness, interpolated along the curve;
//! - free-hand lines: samples -> fitted points (corners found, points added where the curve strays).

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
    pub fn norm(self) -> V {
        let l = self.len();
        if l < 1e-12 { v(0.0, 0.0) } else { self * (1.0 / l) }
    }
    /// A quarter turn (clockwise on a screen, where y grows downwards).
    pub fn perp(self) -> V {
        v(-self.y, self.x)
    }
    pub fn lerp(self, o: V, t: f64) -> V {
        self + (o - self) * t
    }
    pub fn rotate(self, a: f64) -> V {
        let (s, c) = a.sin_cos();
        v(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub p: V,
    pub thick: f64,
    pub curv: f64,
}

pub fn pt(x: f64, y: f64, thick: f64, curv: f64) -> Pt {
    Pt { p: v(x, y), thick, curv }
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub arrow: bool,
}

#[derive(Clone, Copy, Debug)]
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
            Piece::Conic(a, c, b, w) => {
                let u = 1.0 - t;
                let (k0, k1, k2) = (u * u, 2.0 * w * u * t, t * t);
                (a * k0 + c * k1 + b * k2) * (1.0 / (k0 + k1 + k2))
            }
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

/// A piece of the curve and the width at its start, middle and end.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub piece: Piece,
    pub w: [f64; 3],
}

/// The curve of a shape as pieces (empty for a lone point).
pub fn pieces(s: &Shape) -> Vec<Seg> {
    if s.closed && s.pts.len() >= 3 { closed_pieces(&s.pts) } else { open_pieces(&s.pts) }
}

/// How far along each edge a corner's arc starts, for curvature c: about c times half the shorter edge
/// while c is small (round corners of equal radius, as a rounded rectangle has), and exactly half of
/// each edge at c = 1 (where the arcs of neighbouring corners meet, so a rectangle becomes its ellipse).
pub fn corner_reach(c: f64, half_a: f64, half_b: f64) -> (f64, f64) {
    let c = c.clamp(0.0, 1.0);
    let m = half_a.min(half_b);
    (c * (m * (1.0 - c) + half_a * c), c * (m * (1.0 - c) + half_b * c))
}

fn closed_pieces(pts: &[Pt]) -> Vec<Seg> {
    let n = pts.len();
    // Per corner: where its arc starts (s) and ends (e), the widths there, and the arc's weight.
    let mut corner = Vec::with_capacity(n);
    for i in 0..n {
        let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (la, lb) = ((a.p - p.p).len(), (b.p - p.p).len());
        let (ua, ub) = ((a.p - p.p).norm(), (b.p - p.p).norm());
        let (da, db) = corner_reach(p.curv, la / 2.0, lb / 2.0);
        let s = p.p + ua * da;
        let e = p.p + ub * db;
        let ws = p.thick + (a.thick - p.thick) * if la > 0.0 { da / la } else { 0.0 };
        let we = p.thick + (b.thick - p.thick) * if lb > 0.0 { db / lb } else { 0.0 };
        // The weight that makes the arc circular when both reaches are equal: sin(half the corner's angle).
        let angle = ua.dot(ub).clamp(-1.0, 1.0).acos();
        let w = (angle / 2.0).sin();
        corner.push((s, e, ws, we, w));
    }
    let mut out = Vec::new();
    for i in 0..n {
        let (s, e, ws, we, w) = corner[i];
        if (e - s).len() > 1e-9 {
            out.push(Seg { piece: Piece::Conic(s, pts[i].p, e, w), w: [ws, pts[i].thick, we] });
        }
        let (s2, _, ws2, _, _) = corner[(i + 1) % n];
        if (s2 - e).len() > 1e-9 {
            out.push(Seg { piece: Piece::Line(e, s2), w: [we, (we + ws2) / 2.0, ws2] });
        }
    }
    out
}

/// The direction a smooth curve takes through point i (the bisector of its two chords).
fn through(pts: &[Pt], i: usize) -> V {
    let a = (pts[i].p - pts[i - 1].p).norm();
    let b = (pts[i + 1].p - pts[i].p).norm();
    let d = a + b;
    if d.len() < 1e-9 { a.perp() } else { d.norm() }
}

fn open_pieces(pts: &[Pt]) -> Vec<Seg> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let dirs: Vec<V> = (0..n).map(|i| if i == 0 || i == n - 1 { v(0.0, 0.0) } else { through(pts, i) }).collect();
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (p, q) = (pts[i], pts[i + 1]);
        let l = (q.p - p.p).len();
        let mut h1 = p.p + dirs[i] * (p.curv.clamp(0.0, 1.0) * l / 3.0);
        let mut h2 = q.p - dirs[i + 1] * (q.curv.clamp(0.0, 1.0) * l / 3.0);
        // An end point aims at its neighbour's handle, so the curve leaves it smoothly.
        if i == 0 {
            h1 = p.p + (h2 - p.p) * (p.curv.clamp(0.0, 1.0) * 0.5);
        }
        if i + 1 == n - 1 {
            h2 = q.p + (h1 - q.p) * (q.curv.clamp(0.0, 1.0) * 0.5);
        }
        out.push(Seg { piece: Piece::Cubic(p.p, h1, h2, q.p), w: [p.thick, (p.thick + q.thick) / 2.0, q.thick] });
    }
    out
}

/// A point of the flattened curve and the width there.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub p: V,
    pub w: f64,
}

/// The curve as samples about `step` pixels apart (the end of each piece is the start of the next).
pub fn flatten(segs: &[Seg], step: f64) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::new();
    for s in segs {
        let k = ((s.piece.control_len() / step).ceil() as usize).clamp(2, 4000);
        let first = if out.is_empty() { 0 } else { 1 };
        for j in first..=k {
            let t = j as f64 / k as f64;
            let w = if t < 0.5 { s.w[0] + (s.w[1] - s.w[0]) * 2.0 * t } else { s.w[1] + (s.w[2] - s.w[1]) * (2.0 * t - 1.0) };
            out.push(Sample { p: s.piece.at(t), w });
        }
    }
    out
}

/// The curve as few samples as keep it within `tol` pixels: each piece is halved until the middle of
/// each part lies within `tol` of its chord (and at least once, where the middle width sits).
pub fn flatten_adaptive(segs: &[Seg], tol: f64) -> Vec<Sample> {
    fn width(s: &Seg, t: f64) -> f64 {
        if t < 0.5 { s.w[0] + (s.w[1] - s.w[0]) * 2.0 * t } else { s.w[1] + (s.w[2] - s.w[1]) * (2.0 * t - 1.0) }
    }
    fn split(s: &Seg, t0: f64, t1: f64, p0: V, p1: V, tol: f64, depth: u32, out: &mut Vec<Sample>) {
        let tm = (t0 + t1) / 2.0;
        let pm = s.piece.at(tm);
        let (d, _) = dist_to_seg(pm, p0, p1);
        // Quarter points too, so an S-bend whose middle happens to sit on the chord is not missed.
        let q1 = s.piece.at((t0 + tm) / 2.0);
        let q3 = s.piece.at((tm + t1) / 2.0);
        let dq = dist_to_seg(q1, p0, p1).0.max(dist_to_seg(q3, p0, p1).0);
        if depth < 14 && (d > tol || dq > tol || t1 - t0 > 0.5) {
            split(s, t0, tm, p0, pm, tol, depth + 1, out);
            split(s, tm, t1, pm, p1, tol, depth + 1, out);
        } else {
            out.push(Sample { p: p1, w: width(s, t1) });
        }
    }
    let mut out: Vec<Sample> = Vec::new();
    for s in segs {
        let p0 = s.piece.at(0.0);
        if out.is_empty() {
            out.push(Sample { p: p0, w: s.w[0] });
        }
        split(s, 0.0, 1.0, p0, s.piece.at(1.0), tol, 0, &mut out);
    }
    out
}

/// The arrow head of an open shape: the tip, the two back corners, and where the shaft should stop.
pub struct Head {
    pub tip: V,
    pub left: V,
    pub right: V,
    pub shaft_end: usize,
}

/// Head size from the thickness of the point it sits on (the plan: the head follows the end point).
pub fn head_len(thick: f64) -> f64 {
    8.0 + 3.2 * thick
}

pub fn arrow_head(samples: &mut Vec<Sample>, thick_end: f64) -> Option<Head> {
    let tip = samples.last()?.p;
    let len = head_len(thick_end);
    let mut acc = 0.0;
    let mut base = None;
    for i in (0..samples.len().saturating_sub(1)).rev() {
        acc += (samples[i + 1].p - samples[i].p).len();
        if acc >= len {
            base = Some(i);
            break;
        }
    }
    let i = base.unwrap_or(0);
    let dir = (tip - samples[i].p).norm();
    if dir.len() == 0.0 {
        return None;
    }
    let back = tip - dir * len;
    let half = len * 0.42;
    // The shaft stops inside the head, a third of the way from its base to the tip.
    let stop = back + dir * (len / 3.0);
    let mut cut = samples.len() - 1;
    while cut > 0 && (samples[cut].p - tip).len() < (stop - tip).len() {
        cut -= 1;
    }
    samples.truncate(cut + 1);
    Some(Head { tip, left: back + dir.perp() * half, right: back - dir.perp() * half, shaft_end: cut })
}

/// The union of the hulls of consecutive sample circles: a stroke of varying width with round ends and
/// joins, as convex polygons (each the hull of two circles is the quad between their tangent points
/// plus the two circles; the circles are returned separately).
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

// ---------------------------------------------------------------- distances (hit testing)

pub fn dist_to_seg(p: V, a: V, b: V) -> (f64, f64) {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 < 1e-12 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    ((p - (a + ab * t)).len(), t)
}

/// The nearest place on a polyline: distance, and where (index of the segment, position on it).
pub fn nearest_on(samples: &[Sample], p: V, closed: bool) -> (f64, usize, f64) {
    let mut best = (f64::MAX, 0, 0.0);
    let n = samples.len();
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

// ---------------------------------------------------------------- free-hand fitting

#[derive(Debug, Clone)]
pub struct Fit {
    pub pts: Vec<Pt>,
    pub corners: usize,
    pub max_dev_smoothed: f64,
    pub mean_dev_smoothed: f64,
    pub max_dev_raw: f64,
}

/// Points every `step` pixels along the path (the first and last kept).
pub fn resample(raw: &[V], step: f64) -> Vec<V> {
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
    // Both run the same way: search near the last match, widening if needed.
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
        out.push(best.0);
    }
    out
}

/// Fits a free-hand stroke: resample every 1.5 px, smooth (tremor and pixel steps), find corners
/// (turning more than `corner_deg` within about 6 px), then put points on the smoothed stroke where the
/// fitted curve strays more than `eps` pixels from it. Corners get curvature 0, other points 1.
pub fn fit_freehand(raw: &[V], eps: f64, corner_deg: f64) -> Fit {
    let q = smooth(&resample(raw, 1.5), 3);
    let n = q.len();
    let m = 4;
    let turn = turning(&q, m);
    let limit = corner_deg.to_radians();
    let mut corners = Vec::new();
    let mut i = 0;
    while i < n {
        if turn[i] > limit {
            // The sharpest sample of this run.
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
    let is_corner = |k: usize| corners.contains(&k);
    let build = |idx: &[usize]| -> Vec<Pt> {
        idx.iter().map(|&k| Pt { p: q[k], thick: 4.0, curv: if is_corner(k) { 0.0 } else { 1.0 } }).collect()
    };
    let mut devs;
    loop {
        let pts = build(&chosen);
        let fitted = flatten(&open_pieces(&pts), 1.0);
        devs = dev_to_curve(&q, &fitted);
        // The worst sample between each pair of chosen points.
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
    let mut pts = build(&chosen);
    let last = pts.len() - 1;
    pts[0].thick = 1.0;
    pts[last].thick = 1.0;
    let fitted = flatten(&open_pieces(&pts), 1.0);
    let raw_dev = dev_to_curve(raw, &fitted);
    Fit {
        pts,
        corners: corners.len(),
        max_dev_smoothed: devs.iter().cloned().fold(0.0, f64::max),
        mean_dev_smoothed: devs.iter().sum::<f64>() / devs.len() as f64,
        max_dev_raw: raw_dev.iter().cloned().fold(0.0, f64::max),
    }
}

/// The plan's literal rule, for comparison: a point every `every` pixels travelled, all smooth.
pub fn fit_every(raw: &[V], every: f64) -> Fit {
    let q = smooth(&resample(raw, 1.5), 3);
    let picked = resample(&q, every);
    let pts: Vec<Pt> = picked.iter().map(|&p| Pt { p, thick: 4.0, curv: 1.0 }).collect();
    let fitted = flatten(&open_pieces(&pts), 1.0);
    let devs = dev_to_curve(&q, &fitted);
    let raw_dev = dev_to_curve(raw, &fitted);
    Fit {
        pts,
        corners: 0,
        max_dev_smoothed: devs.iter().cloned().fold(0.0, f64::max),
        mean_dev_smoothed: devs.iter().sum::<f64>() / devs.len() as f64,
        max_dev_raw: raw_dev.iter().cloned().fold(0.0, f64::max),
    }
}

// ---------------------------------------------------------------- synthetic hand strokes

/// A small deterministic random source.
pub struct Lcg(pub u64);
impl Lcg {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    pub fn sym(&mut self) -> f64 {
        self.next() * 2.0 - 1.0
    }
}

/// What a mouse reports for a path drawn by hand: whole pixels, one event per millisecond of a 1000 Hz
/// mouse (positions repeat when the hand is slow), a tremor of about a pixel, speed that varies.
pub fn hand(path: impl Fn(f64) -> V, seconds: f64, seed: u64) -> Vec<V> {
    let mut r = Lcg(seed);
    let steps = (seconds * 1000.0) as usize;
    // Speed varies along the stroke: slower near the start and the end.
    let speed: Vec<f64> = (0..=steps).map(|k| 0.35 + (k as f64 / steps as f64 * std::f64::consts::PI).sin()).collect();
    let total: f64 = speed.iter().sum();
    let (mut tx, mut ty, mut s) = (0.0, 0.0, 0.0);
    let mut out: Vec<V> = Vec::new();
    for sp in speed {
        s += sp;
        // Tremor: a slow random wander of about a pixel.
        tx = tx * 0.97 + r.sym() * 0.09;
        ty = ty * 0.97 + r.sym() * 0.09;
        let p = path(s / total) + v(tx * 3.0, ty * 3.0);
        let q = v(p.x.round(), p.y.round());
        if out.last().is_none_or(|l| *l != q) {
            out.push(q);
        }
    }
    out
}
