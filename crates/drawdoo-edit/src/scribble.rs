//! The scribbles look (F6): an object drawn as pencil strokes along its curve
//! instead of a smooth stroke. Faint tries (the "anxious siblings"), smooth,
//! each a long way along the curve, a little off it and off its direction; one
//! confident line, darker and thick, follows it closely and for long stretches
//! at a time. Every stroke tapers at both of its ends and varies in width along
//! its length. Thicker curves get more strokes, darker ones, and several
//! confident passes side by side; where the curve thins (a free-hand line's or
//! an arrow's tail end), the bundle closes in and the strokes thin, down to a
//! small point at thickness 1. An arrow's head is a V without a base, of the
//! same kind of strokes, its corner one sharp, thick, pointed line.
//!
//! Everything is decided by the object's id and each stroke's number, and the
//! strokes are placed by their share of the curve's length, so an object that
//! stands still keeps its strokes and one being edited keeps them in place on
//! its new curve. A free-hand line's are placed by their distance from its
//! start instead, whatever its length: as it is drawn, each stroke begins as the
//! pencil comes by, grows with it to its own end and never moves again. Nothing
//! here draws: hosts fill each stroke's `outline` (and give it a paper texture:
//! see `drawdoo/src/render.rs`).

use crate::editor::Geo;
use crate::geom::{Sample, V, v};
use crate::model::{Kind, Object};
use std::f64::consts::TAU;

/// One pencil stroke: its middle line, its width there, how opaque it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub pts: Vec<V>,
    pub w: Vec<f64>,
    /// 0 to 1, times the object's own alpha.
    pub alpha: f64,
    /// The arrow head's V: its corner is drawn pointed (mitred), not rounded.
    pub sharp: bool,
}

impl Stroke {
    /// The stroke as a polygon to fill: its two sides, the second backwards. Joins are mitred (a
    /// sharp stroke's corner comes to a point beyond the line's own corner); elsewhere the mitre is
    /// kept short.
    pub fn outline(&self) -> Vec<V> {
        let n = self.pts.len();
        if n < 2 {
            return Vec::new();
        }
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for i in 0..n {
            let a = if i == 0 { self.pts[0] } else { self.pts[i - 1] };
            let b = if i + 1 == n { self.pts[n - 1] } else { self.pts[i + 1] };
            let d_in = (self.pts[i] - a).norm();
            let d_out = (b - self.pts[i]).norm();
            let mut nrm = (d_in + d_out).norm().perp();
            if nrm.len() == 0.0 {
                nrm = d_in.perp();
            }
            // Mitre: the offset lengthens as the line turns (1 / cos of half the turn).
            let ref_n = if i == 0 { d_out.perp() } else { d_in.perp() };
            let cos = nrm.dot(ref_n).abs().max(0.05);
            let limit = if self.sharp { 6.0 } else { 1.6 };
            let k = (1.0 / cos).min(limit);
            let h = self.w[i] / 2.0 * k;
            left.push(self.pts[i] + nrm * h);
            right.push(self.pts[i] - nrm * h);
        }
        right.reverse();
        left.extend(right);
        left
    }
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The k-th random number (0 to 1) of one stroke.
struct Dice(u64);

impl Dice {
    fn new(id: u64, kind: u64, i: u64) -> Dice {
        Dice(splitmix(splitmix(id ^ 0x5C21_B1E5) ^ kind.rotate_left(21) ^ i.rotate_left(42)))
    }
    fn at(&self, k: u64) -> f64 {
        (splitmix(self.0 ^ k.wrapping_mul(0xD1B5_4A32_D192_ED03)) >> 11) as f64 / (1u64 << 53) as f64
    }
    /// -1 to 1.
    fn pm(&self, k: u64) -> f64 {
        self.at(k) * 2.0 - 1.0
    }
}

/// A smooth wave along a stroke (u from 0 to 1, about `waves` ups and downs), -1 to 1.
fn wave(d: &Dice, k: u64, u: f64, waves: f64) -> f64 {
    let f1 = waves * (0.7 + 0.6 * d.at(k));
    let f2 = waves * (1.8 + 0.8 * d.at(k + 1));
    0.62 * (TAU * (f1 * u + d.at(k + 2))).sin() + 0.38 * (TAU * (f2 * u + d.at(k + 3))).sin()
}

/// The base curve, the same distance between every two points, with its width and length so far.
struct Base {
    p: Vec<V>,
    w: Vec<f64>,
    at: Vec<f64>,
    len: f64,
    closed: bool,
}

impl Base {
    fn new(samples: &[Sample], closed: bool, step: f64) -> Base {
        let mut pts: Vec<Sample> = samples.to_vec();
        if closed && pts.len() > 2 {
            pts.push(pts[0]);
        }
        let mut p = Vec::new();
        let mut w = Vec::new();
        let mut at = Vec::new();
        if pts.is_empty() {
            return Base { p, w, at, len: 0.0, closed };
        }
        p.push(pts[0].p);
        w.push(pts[0].w);
        at.push(0.0);
        let mut acc = 0.0;
        let mut carry = 0.0;
        for win in pts.windows(2) {
            let (a, b) = (win[0], win[1]);
            let d = a.p.dist(b.p);
            if d < 1e-9 {
                continue;
            }
            let mut t = step - carry;
            while t <= d {
                let f = t / d;
                p.push(a.p.lerp(b.p, f));
                w.push(a.w + (b.w - a.w) * f);
                at.push(acc + t);
                t += step;
            }
            carry = d - (t - step);
            acc += d;
        }
        if acc - at.last().copied().unwrap_or(0.0) > 1e-6 {
            let last = pts[pts.len() - 1];
            p.push(last.p);
            w.push(last.w);
            at.push(acc);
        }
        Base { p, w, at, len: acc, closed }
    }

    /// Where the curve is `d` along it (wrapping round a closed one), its normal and width there.
    fn at(&self, d: f64) -> (V, V, f64) {
        let n = self.p.len();
        if n == 0 {
            return (v(0.0, 0.0), v(0.0, -1.0), 1.0);
        }
        if n == 1 || self.len <= 0.0 {
            return (self.p[0], v(0.0, -1.0), self.w[0]);
        }
        let d = if self.closed { d.rem_euclid(self.len) } else { d.clamp(0.0, self.len) };
        let j = match self.at.binary_search_by(|x| x.total_cmp(&d)) {
            Ok(j) => j.min(n - 2),
            Err(j) => j.saturating_sub(1).min(n - 2),
        };
        let span = (self.at[j + 1] - self.at[j]).max(1e-9);
        let f = ((d - self.at[j]) / span).clamp(0.0, 1.0);
        let pos = self.p[j].lerp(self.p[j + 1], f);
        // The direction over a few points either side: steady normals on a curve sampled finely.
        let (a, b) = (j.saturating_sub(2), (j + 3).min(n - 1));
        let mut dir = (self.p[b] - self.p[a]).norm();
        if dir.len() == 0.0 {
            dir = (self.p[j + 1] - self.p[j]).norm();
        }
        (pos, dir.perp(), self.w[j] + (self.w[j + 1] - self.w[j]) * f)
    }
}

/// One stroke along the base from `d0` to `d1`, drawn as far as `to` (1: all of it; a line being drawn
/// hasn't come further): `off(u, wl)` pixels off the curve (along its normal), `width(u, wl)` wide,
/// `step` pixels between its points; `wl` is the curve's own width there (the strokes close in and thin
/// where it thins).
#[allow(clippy::too_many_arguments)]
fn along(base: &Base, d0: f64, d1: f64, to: f64, step: f64, off: &dyn Fn(f64, f64) -> f64, width: &dyn Fn(f64, f64) -> f64, alpha: f64) -> Stroke {
    let k = (((d1 - d0).abs() / step).ceil() as usize).clamp(2, 4000);
    let mut pts = Vec::with_capacity(k + 1);
    let mut w = Vec::with_capacity(k + 1);
    for i in 0..=k {
        if i > 0 && (i - 1) as f64 / k as f64 >= to {
            break;
        }
        let u = (i as f64 / k as f64).min(to);
        let (p, nrm, wl) = base.at(d0 + (d1 - d0) * u);
        pts.push(p + nrm * off(u, wl));
        w.push(width(u, wl).max(0.0));
    }
    Stroke { pts, w, alpha, sharp: false }
}

/// How far a bundle of strokes spreads where the curve is `wl` pixels wide (`s`: the screen's
/// scale): 1 from 4 px up, closing to 0.08 at 1 px (a small point), so thin ends draw to a point.
fn closing(wl: f64, s: f64) -> f64 {
    let t = ((wl / s - 1.0) / 3.0).clamp(0.0, 1.0);
    0.08 + 0.92 * t * t * (3.0 - 2.0 * t)
}

/// Thick in the middle, thin at both ends: 0 at u = 0 and 1, `blunt` near 0 keeps it full longer.
fn taper(u: f64, blunt: f64) -> f64 {
    (4.0 * u * (1.0 - u)).clamp(0.0, 1.0).powf(blunt)
}

/// `taper` for a free-hand line's stroke: thin over the first and last `ends` (a share of it), whether it
/// ends there or is drawn no further than `to` yet, so a short line's strokes are as firm as a long one's.
fn taper_to(u: f64, to: f64, ends: f64, blunt: f64) -> f64 {
    (u.min(to - u).max(0.0) / ends).min(1.0).powf(blunt)
}

/// The strokes that draw `o` (whose curve is `g`) in the scribbles look, faint ones first.
/// `scale`: the screen's scale.
pub fn strokes(o: &Object, g: &Geo, scale: f64) -> Vec<Stroke> {
    let s = scale;
    let closed = o.is_closed_shape();
    let mut faint = Vec::new();
    let mut firm = Vec::new();
    if g.samples.is_empty() {
        return faint;
    }
    // A free-hand line: nothing below may hang on how long it is by now, or its strokes slide while it is drawn.
    let from_start = o.kind == Kind::Free && !closed;
    // How thick the object is (full-HD pixels): more, darker, thicker strokes as it grows.
    let tb = if from_start && o.points.len() > 2 {
        let middle = &o.points[1..o.points.len() - 1];
        middle.iter().map(|p| p.thickness).sum::<f64>() / middle.len() as f64
    } else {
        g.samples.iter().map(|x| x.w).sum::<f64>() / g.samples.len() as f64
    };
    let tb = (tb / s).max(0.5);
    let heavy = ((tb - 1.5) / 10.0).clamp(0.0, 1.5);
    // The confident line: twice the faint tries' weight, and more.
    let firm_w = 2.0 * (0.9 + 0.08 * tb).min(3.4) * s;
    let base = Base::new(&g.samples, closed, 2.0 * s);
    let len = base.len;
    let id = o.id;

    if len < 2.0 * s {
        // A point: a few small loops of the pencil round it.
        let c = g.samples[0].p;
        let r0 = (g.samples[0].w / 2.0).max(2.0 * s);
        let loops = 3 + (heavy * 2.0) as u64;
        for i in 0..loops {
            let d = Dice::new(id, 7, i);
            let r = r0 + (0.3 + 1.4 * d.at(0)) * s;
            let a0 = d.at(1) * TAU;
            let turns = 0.8 + 0.5 * d.at(2);
            let k = 28;
            let mut pts = Vec::new();
            let mut w = Vec::new();
            for j in 0..=k {
                let u = j as f64 / k as f64;
                let a = a0 + u * turns * TAU;
                let rr = r * (1.0 + 0.12 * wave(&d, 3, u, 2.0));
                pts.push(c + v(a.cos(), a.sin()) * rr);
                w.push((0.7 + 0.5 * d.at(8)) * s * taper(u, 0.5));
            }
            let alpha = if i == 0 { 0.75 } else { 0.25 + 0.2 * d.at(9) };
            let st = Stroke { pts, w, alpha, sharp: false };
            if i == 0 { firm.push(st) } else { faint.push(st) }
        }
        faint.extend(firm);
        return faint;
    }

    // The anxious tries: faint and smooth, each a long way along the curve, a little off it and off
    // its direction.
    let density = (2.5 + 0.9 * tb).min(16.0);
    let count = if from_start {
        // Those whose turn has come: they reach 92 px back from their middle at most.
        ((density * (len / (100.0 * s) + 0.92)).ceil() as u64).clamp(1, 3000)
    } else {
        ((density * len / (100.0 * s)).ceil() as u64).clamp(1, 300)
    };
    for i in 0..count {
        let d = Dice::new(id, 1, i);
        let l = (44.0 + 140.0 * d.at(0)) * s;
        let l = if from_start { l } else { l.min(0.85 * len).max(4.0 * s) };
        let centre = if from_start { (i as f64 + d.at(1)) * 100.0 * s / density } else { d.at(1) * len };
        let (d0, d1) = if closed {
            (centre - l / 2.0, centre + l / 2.0)
        } else {
            ((centre - l / 2.0).max(0.0), if from_start { centre + l / 2.0 } else { (centre + l / 2.0).min(len) })
        };
        if (if from_start { d1.min(len) } else { d1 }) - d0 < 3.0 * s {
            continue;
        }
        let to = if from_start { ((len - d0) / (d1 - d0)).min(1.0) } else { 1.0 };
        // Off the curve by about the curve's own half-width, less where it thins.
        let side = d.pm(2);
        let drift = d.pm(3) * 3.5 * s;
        // One gentle bow along the whole stroke (no wobble).
        let bow = d.pm(4) * 1.2 * s;
        let w = (0.45 + 0.5 * d.at(6) + 0.04 * tb) * s;
        let alpha = (0.14 + 0.20 * d.at(7) + 0.10 * heavy).min(0.5);
        let tapered = |u: f64| if from_start { taper_to(u, to, 20.0 * s / (d1 - d0), 0.8) } else { taper(u, 0.8) };
        let off = |u: f64, wl: f64| closing(wl, s) * (side * (2.0 * s + 0.6 * wl) + drift * (u - 0.5) + bow * (std::f64::consts::PI * u).sin());
        let width = |u: f64, wl: f64| w * tapered(u) * (0.8 + 0.4 * (0.5 + 0.5 * wave(&d, 20, u, 1.5))) * (0.5 + 0.5 * closing(wl, s));
        faint.push(along(&base, d0, d1, to, 2.0 * s, &off, &width, alpha));
    }

    // The confident line: close to the curve, long stretches, one to four passes side by side.
    let passes = 1 + (tb >= 7.0) as u64 + (tb >= 15.0) as u64 + (tb >= 24.0) as u64;
    let chunk = if closed { 520.0 * s } else { 340.0 * s };
    for j in 0..passes {
        let d = Dice::new(id, 2, j);
        let spread = if passes > 1 { (j as f64 / (passes - 1) as f64 - 0.5) * 2.0 } else { 0.0 };
        let jitter = d.pm(0) * 0.4 * s;
        let w = firm_w * (0.9 + 0.25 * d.at(1)) * if passes > 1 { 0.8 } else { 1.0 };
        let alpha = (0.72 + 0.16 * d.at(2) + 0.1 * heavy).min(0.97);
        // The stretches: one for a short curve; for a long one, several with the pencil lifted between.
        let total = if closed { len * 1.03 } else { len };
        let pieces = ((total / chunk).ceil() as u64).max(1);
        // A free-hand line's stretches are whole ones from its start; the last is drawn as far as the line goes.
        let total = if from_start { chunk * pieces as f64 } else { total };
        let start = if closed { d.at(3) * len } else { 0.0 };
        for k in 0..pieces {
            let dk = Dice::new(id, 3 + j, k);
            let a = start + total * k as f64 / pieces as f64;
            let b = start + total * (k + 1) as f64 / pieces as f64;
            // Overlap a little where the pencil went down again; at an open curve's ends, stop just short.
            let over = (8.0 + 12.0 * dk.at(0)) * s;
            let mut d0 = if k == 0 { a } else { a - over };
            let mut d1 = if k + 1 == pieces { b } else { b + over * 0.3 };
            if from_start {
                d0 = if k == 0 { 3.0 * s * dk.at(1) } else { d0 };
                d1 = b + over * 0.3;
            } else if !closed {
                d0 = d0.max(if k == 0 { len * 0.02 * dk.at(1) } else { 0.0 });
                d1 = d1.min(if k + 1 == pieces { len * (1.0 - 0.02 * dk.at(2)) } else { len });
            }
            if (if from_start { d1.min(len) } else { d1 }) - d0 < 2.0 * s {
                continue;
            }
            let to = if from_start { ((len - d0) / (d1 - d0)).min(1.0) } else { 1.0 };
            let drift = dk.pm(3) * 0.8 * s;
            let waves = ((d1 - d0) / (100.0 * s) * 1.5).max(1.0);
            let tapered = |u: f64| if from_start { taper_to(u, to, 25.0 * s / (d1 - d0), 0.35) } else { taper(u, 0.35) };
            // The passes side by side across the curve's own width there: they meet where it thins.
            let off = |u: f64, wl: f64| closing(wl, s) * (spread * (wl / 2.0) * 0.55 + jitter + drift * (u - 0.5) + 0.35 * s * wave(&dk, 10, u, waves));
            let width = |u: f64, wl: f64| {
                let thin = (wl / (tb * s)).clamp(0.3, 1.0);
                w * tapered(u) * (0.85 + 0.3 * (0.5 + 0.5 * wave(&dk, 20, u, waves * 0.6))) * thin
            };
            firm.push(along(&base, d0, d1, to, 1.5 * s, &off, &width, alpha));
        }
    }

    // An arrow's head: a V of strokes, its corner one sharp, thick, pointed line.
    if let Some(h) = g.head {
        let arms = [h.left, h.right];
        for (ai, &end) in arms.iter().enumerate() {
            let arm = end - h.tip;
            let al = arm.len();
            if al < 1e-6 {
                continue;
            }
            let dir = arm * (1.0 / al);
            let nrm = dir.perp();
            let tries = 2 + (heavy * 2.0) as u64;
            for t in 0..tries {
                let d = Dice::new(id, 9 + ai as u64, t);
                let a = al * 0.15 * d.at(0);
                let b = al * (0.7 + 0.4 * d.at(1));
                let lateral = d.pm(2) * 1.5 * s;
                let drift = d.pm(3) * 2.0 * s;
                let k = ((b - a) / (2.0 * s)).ceil().max(2.0) as usize;
                let mut pts = Vec::new();
                let mut w = Vec::new();
                for i in 0..=k {
                    let u = i as f64 / k as f64;
                    let along_arm = a + (b - a) * u;
                    let off = lateral + drift * u + 0.6 * s * wave(&d, 10, u, 1.5);
                    pts.push(h.tip + dir * along_arm + nrm * off);
                    w.push((0.5 + 0.4 * d.at(4)) * s * taper(u, 0.8));
                }
                faint.push(Stroke { pts, w, alpha: (0.14 + 0.16 * d.at(5) + 0.1 * heavy).min(0.5), sharp: false });
            }
        }
        // The chevron: thin at the barbs, thickest at the tip.
        let d = Dice::new(id, 12, 0);
        let k = 14;
        let mut pts = Vec::new();
        let mut w = Vec::new();
        let left = h.tip + (h.left - h.tip) * (0.92 + 0.08 * d.at(0));
        let right = h.tip + (h.right - h.tip) * (0.92 + 0.08 * d.at(1));
        let tip_w = firm_w * 2.2;
        for i in 0..=k {
            let u = i as f64 / k as f64;
            pts.push(left.lerp(h.tip, u));
            w.push(firm_w * 0.25 + (tip_w - firm_w * 0.25) * u.powf(1.4));
        }
        for i in 1..=k {
            let u = i as f64 / k as f64;
            pts.push(h.tip.lerp(right, u));
            w.push(tip_w + (firm_w * 0.25 - tip_w) * u.powf(0.7));
        }
        firm.push(Stroke { pts, w, alpha: 0.85, sharp: true });
    }
    faint.extend(firm);
    faint
}

/// How far the scribbles may reach beyond an object's box.
pub fn margin(scale: f64) -> f64 {
    24.0 * scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::make_geo;
    use crate::model::{Point, PointExt};

    fn line(id: u64, pts: &[(f64, f64)], thick: f64) -> Object {
        let mut o = Object::new(id, Kind::Line, 0);
        o.points = pts.iter().enumerate().map(|(i, &(x, y))| Point::at(i as u64 + 1, crate::geom::v(x, y), thick, 1.0, 0)).collect();
        o
    }

    #[test]
    fn the_same_object_gives_the_same_strokes_along_its_curve() {
        let o = line(3, &[(100.0, 100.0), (600.0, 260.0)], 2.0);
        let g = make_geo(&o, 1.0);
        let a = strokes(&o, &g, 1.0);
        assert_eq!(a, strokes(&o, &g, 1.0), "deterministic");
        // The confident line (the last stroke) stays within 2 px of the curve and covers most of it.
        let firm = a.iter().filter(|s| s.alpha > 0.6).collect::<Vec<_>>();
        assert!(!firm.is_empty());
        for s in &firm {
            for p in &s.pts {
                assert!(crate::geom::nearest_on(&g.samples, *p, false).0 < 2.0, "{p:?}");
            }
        }
        let covered: f64 = firm.iter().map(|s| s.pts.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>()).sum();
        assert!(covered > 0.9 * crate::geom::length(&g.samples, false), "{covered}");
        // Faint tries, tapered: thin at both ends.
        let faint = a.iter().filter(|s| s.alpha < 0.5).collect::<Vec<_>>();
        assert!(faint.len() >= 10, "{}", faint.len());
        for s in &faint {
            assert!(s.w[0] < 0.05 && s.w[s.w.len() - 1] < 0.05);
        }
    }

    #[test]
    fn thicker_curves_get_more_and_darker_strokes() {
        let thin = line(1, &[(100.0, 100.0), (600.0, 100.0)], 2.0);
        let thick = line(1, &[(100.0, 100.0), (600.0, 100.0)], 16.0);
        let a = strokes(&thin, &make_geo(&thin, 1.0), 1.0);
        let b = strokes(&thick, &make_geo(&thick, 1.0), 1.0);
        assert!(b.len() > a.len() * 2, "{} vs {}", b.len(), a.len());
        let mean = |x: &[Stroke]| x.iter().map(|s| s.alpha).sum::<f64>() / x.len() as f64;
        assert!(mean(&b) > mean(&a));
    }

    #[test]
    fn where_the_curve_thins_to_1_px_the_strokes_close_to_a_point() {
        // Thick in the middle (16 px), 1 px at both ends: several confident passes side by side.
        let mut o = line(4, &[(100.0, 300.0), (400.0, 300.0), (700.0, 300.0)], 16.0);
        o.points[0].thickness = 1.0;
        o.points[2].thickness = 1.0;
        let g = make_geo(&o, 1.0);
        let st = strokes(&o, &g, 1.0);
        let firm: Vec<&Stroke> = st.iter().filter(|s| s.alpha > 0.6 && !s.sharp).collect();
        assert!(firm.len() >= 3, "{}", firm.len());
        // Near the ends every stroke is within a pixel and a half of the curve; in the middle they spread.
        let off = |p: &V| (p.y - 300.0).abs();
        let near_ends = st.iter().flat_map(|s| s.pts.iter()).filter(|p| p.x < 112.0 || p.x > 688.0);
        for p in near_ends {
            assert!(off(p) < 1.5, "{p:?}");
        }
        let spread = firm.iter().flat_map(|s| s.pts.iter()).filter(|p| (p.x - 400.0).abs() < 20.0).map(off).fold(0.0, f64::max);
        assert!(spread > 2.5, "{spread}");
        // The faint tries are smooth: along this straight curve, each one's distance from it rises and
        // falls at most twice (the curve's own swelling and one bow), never wobbling.
        for s in st.iter().filter(|s| s.alpha < 0.5) {
            let d: Vec<f64> = s.pts.iter().map(|p| p.y - 300.0).collect();
            let mut dir = 0.0;
            let mut changes = 0;
            let mut last = d[0];
            for &x in &d[1..] {
                let step = x - last;
                if step.abs() > 0.05 {
                    if dir != 0.0 && step.signum() != dir {
                        changes += 1;
                    }
                    dir = step.signum();
                    last = x;
                }
            }
            assert!(changes <= 2, "{changes}");
        }
    }

    #[test]
    fn a_free_lines_strokes_stay_where_they_are_while_it_grows() {
        // A wave drawn from left to right, as the editor shows it: thin at its start.
        let shown = |n: usize| -> Vec<Stroke> {
            let samples: Vec<Sample> = (0..n).map(|k| Sample { p: v(100.0 + k as f64 * 1.5, 300.0 + 40.0 * (k as f64 * 0.02).sin()), w: (1.0 + k as f64 * 0.05).min(4.0), edge: 0 }).collect();
            let mut o = line(7, &[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)], 4.0);
            o.kind = Kind::Free;
            o.points[0].thickness = 1.0;
            let bbox = crate::geom::bounds(&samples);
            strokes(&o, &Geo { shaft: samples.clone(), samples, head: None, bbox }, 1.0)
        };
        for n in (60..900).step_by(35) {
            let (a, b) = (shown(n), shown(n + 35));
            assert!(b.len() >= a.len());
            let end = 100.0 + (n - 1) as f64 * 1.5;
            for s in &a {
                // The same stroke later: every part of it stays where it was, only its tip (thin while it is
                // being drawn, and leaning as the last few pixels do) fills out.
                let t = b.iter().find(|t| t.pts[0].dist(s.pts[0]) < 1.0 && (t.alpha - s.alpha).abs() < 1e-9).unwrap_or_else(|| panic!("a stroke from {:?} is gone at {n}", s.pts[0]));
                for (i, p) in s.pts.iter().enumerate().filter(|(_, p)| p.x < end - 12.0) {
                    assert!(t.pts[i].dist(*p) < 1e-6, "{p:?} moved to {:?} at {n}", t.pts[i]);
                    assert!(t.w[i] >= s.w[i] - 1e-6);
                    if p.x < end - 60.0 {
                        assert!((t.w[i] - s.w[i]).abs() < 1e-6, "{} was {} at {n}", t.w[i], s.w[i]);
                    }
                }
            }
        }
    }

    #[test]
    fn an_arrow_head_is_a_v_with_a_pointed_corner() {
        let mut o = line(2, &[(100.0, 300.0), (300.0, 300.0), (500.0, 300.0)], 4.0);
        o.arrow = true;
        o.kind = Kind::Arrow;
        let g = make_geo(&o, 1.0);
        let st = strokes(&o, &g, 1.0);
        let v_stroke = st.iter().find(|s| s.sharp).expect("the chevron");
        let h = g.head.unwrap();
        // Thickest at the tip, and its outline comes to a point beyond it.
        let i = v_stroke.pts.iter().position(|p| p.dist(h.tip) < 1e-6).unwrap();
        assert!(v_stroke.w[i] >= v_stroke.w.iter().cloned().fold(0.0, f64::max) - 1e-9);
        let reach = v_stroke.outline().iter().map(|p| p.x).fold(f64::MIN, f64::max);
        assert!(reach > h.tip.x + 1.0, "{reach}");
        // No base: the V's line runs along its two arms only, not across between the barbs.
        let on_arm = |p: &V| crate::geom::dist_to_seg(*p, h.tip, h.left).0 < 1e-6 || crate::geom::dist_to_seg(*p, h.tip, h.right).0 < 1e-6;
        assert!(v_stroke.pts.iter().all(on_arm));
    }
}
