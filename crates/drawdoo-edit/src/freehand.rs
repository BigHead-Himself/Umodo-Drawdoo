//! Free-hand lines, smoothed and fitted to few points while they are drawn: `Freehand` takes the pointer's
//! places one by one and keeps the line as it stands. Behind the pointer its points are placed for good and
//! never move again; only the last stretch, too short or too fresh to decide on, still follows the pointer.
//! Letting go fits that stretch alone, so it takes no longer for a long line than for a short one.
//!
//! The steps, each done once for every part of the line:
//! 1. a sample every 1.5 px along the pointer's way (`r`);
//! 2. tremor and pixel steps smoothed away (`a`);
//! 3. corners: a turn of more than `corner_deg` within about 6 px;
//! 4. between corners, smoothed again over about `smooth_px`, the hand's wobble (`q`);
//! 5. points on `q`: wherever the curve through them strays more than `eps` from it, one more, where it
//!    strays most. A corner is a point too.
//!
//! A part is done once what comes next can't change it by a visible amount (0.001 px or so). It is worked
//! out every `BATCH` samples of the line, so how often the pointer reports makes no difference.

use crate::geom::{GPt, Piece, Sample, Seg, V, dist_to_seg, flatten_adaptive, handle_points, pieces};

/// Pixels between the samples of a stroke.
const STEP: f64 = 1.5;
/// Passes over the tremor (step 2).
const TREMOR: usize = 3;
/// Samples on each side that a turn is measured over.
const TURN: usize = 4;
/// New samples until the line is worked on again (12 px).
const BATCH: usize = 8;
/// Points that must follow a point (the pointer's own place not counted) before it is placed for good.
const AHEAD: usize = 1;
/// A stretch between two corners gets this many points at most.
const MOST: usize = 400;

/// The 1-4-6-4-1 kernel, `passes` times; the first two and the last two samples stay.
fn smooth(q: &[V], passes: usize) -> Vec<V> {
    let mut a = q.to_vec();
    let n = a.len();
    if n < 5 {
        return a;
    }
    let mut b = a.clone();
    for _ in 0..passes {
        for (o, w) in b[2..n - 2].iter_mut().zip(a.windows(5)) {
            *o = (w[0] + w[1] * 4.0 + w[2] * 6.0 + w[3] * 4.0 + w[4]) * (1.0 / 16.0);
        }
        std::mem::swap(&mut a, &mut b);
    }
    a
}

/// A free-hand line being drawn.
#[derive(Clone, Debug)]
pub struct Freehand {
    eps: f64,
    /// A corner's turn, in radians.
    limit: f64,
    /// Its thickness, and its first point's.
    thick: f64,
    ends: f64,
    /// Passes over the hand's wobble (step 4), and how many samples away they still matter.
    passes: usize,
    reach: usize,
    /// The pointer's last place, how far it is past the last sample, how long its way was.
    last: Option<V>,
    carry: f64,
    len: f64,
    r: Vec<V>,
    /// Of `a` and `q`: the samples that are done.
    a: Vec<V>,
    q: Vec<V>,
    /// Corners looked for up to here; those found.
    scan: usize,
    corners: Vec<usize>,
    /// The points placed for good (as samples), the first one the stroke's start.
    placed: Vec<usize>,
    /// The point after the last placed one, as it was when that one was placed.
    after: Option<usize>,
    /// Where the next point would go now.
    next: Option<usize>,
    /// The curve through the placed points as far as nothing can change it any more, and the points it reaches.
    done: Vec<Sample>,
    reached: usize,
}

impl Freehand {
    /// `thick`: the line's thickness, `ends`: its first point's (the last one's is the caller's).
    pub fn new(eps: f64, corner_deg: f64, thick: f64, ends: f64, smooth_px: f64) -> Freehand {
        // One pass of the kernel spreads a sample over one sample's variance.
        let passes = (smooth_px / STEP).powi(2).round() as usize;
        Freehand {
            eps,
            limit: corner_deg.to_radians(),
            thick,
            ends,
            passes,
            reach: if passes == 0 { 0 } else { (4.0 * (passes as f64).sqrt()).ceil() as usize + 2 },
            last: None,
            carry: 0.0,
            len: 0.0,
            r: Vec::new(),
            a: Vec::new(),
            q: Vec::new(),
            scan: 0,
            corners: Vec::new(),
            placed: vec![0],
            after: None,
            next: None,
            done: Vec::new(),
            reached: 0,
        }
    }

    pub fn thick(&self) -> f64 {
        self.thick
    }

    pub fn ends(&self) -> f64 {
        self.ends
    }

    /// How long the pointer's way was.
    pub fn len(&self) -> f64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.last.is_none()
    }

    /// The pointer's last place.
    pub fn last(&self) -> Option<V> {
        self.last
    }

    /// The part of the line that is as it will stay.
    pub fn done(&self) -> &[Sample] {
        &self.done
    }

    /// The pointer's next place.
    pub fn push(&mut self, p: V) {
        let Some(a) = self.last.replace(p) else {
            self.r.push(p);
            return;
        };
        let d = a.dist(p);
        self.len += d;
        if d < 1e-9 {
            return;
        }
        let mut t = STEP - self.carry;
        while t <= d {
            self.r.push(a.lerp(p, t / d));
            t += STEP;
            if self.r.len().is_multiple_of(BATCH) {
                self.advance();
            }
        }
        self.carry = d - (t - STEP);
    }

    /// The whole line moved by `d`.
    pub fn shift(&mut self, d: V) {
        for p in self.r.iter_mut().chain(&mut self.a).chain(&mut self.q).chain(&mut self.last) {
            *p = *p + d;
        }
        for s in &mut self.done {
            s.p = s.p + d;
        }
    }

    /// The line's points, the pointer let go here: those placed, and the last stretch's.
    pub fn finish(mut self) -> Vec<GPt> {
        let (rest, corners) = self.rest();
        self.q.extend(rest);
        self.corners.extend(corners);
        if self.q.len() < 2 {
            return self.q.iter().map(|&p| GPt { p, thick: self.thick, curv: 0.0, ..GPt::default() }).collect();
        }
        self.place(true);
        self.placed.iter().map(|&k| self.point(k)).collect()
    }

    /// The line as it stands: the curve through the placed points, then the smoothed stroke up to the
    /// pointer; from its first point's thickness to its own by the second point, as the finished line has it.
    pub fn samples(&self) -> Vec<Sample> {
        let (rest, _) = self.rest();
        let n = self.q.len() + rest.len();
        let mut out = self.done.clone();
        // The thin start: up to the second point, or where it would be now (a line of two points gets a middle one).
        let second = self.placed.get(1).copied().or(self.next).unwrap_or(n.saturating_sub(1).div_ceil(2)).max(1);
        let from = if out.is_empty() { 0 } else { self.placed[self.reached] + 1 };
        for (k, &p) in self.q.iter().chain(&rest).enumerate().skip(from) {
            let w = self.ends + (self.thick - self.ends) * (k as f64 / second as f64).min(1.0);
            out.push(Sample { p, w, edge: self.reached });
        }
        out
    }

    fn is_corner(&self, k: usize) -> bool {
        self.corners.binary_search(&k).is_ok()
    }

    /// The point at sample k.
    fn point(&self, k: usize) -> GPt {
        GPt { p: self.q[k], thick: self.thick, curv: if self.is_corner(k) { 0.0 } else { 1.0 }, ..GPt::default() }
    }

    /// Everything that the samples so far decide.
    fn advance(&mut self) {
        let n = self.r.len();
        // Tremor: a pass changes with what lies two samples on.
        let to = n.saturating_sub(2 * TREMOR);
        if to <= self.a.len() {
            return;
        }
        let from = self.a.len().saturating_sub(2 * TREMOR + 2);
        let s = smooth(&self.r[from..], TREMOR);
        self.a.extend_from_slice(&s[self.a.len() - from..to - from]);
        // Corners: up to where turns can be measured.
        let m = self.a.len().saturating_sub(TURN);
        let mut found = std::mem::take(&mut self.corners);
        self.scan = corners(&self.a, 0, self.scan, m, false, self.limit, &mut found);
        self.corners = found;
        // The hand's wobble: whole runs up to the corners found, then as far as the next corner can't matter.
        let open = self.scan.min(m);
        let q = self.wobble(&self.a, 0, &self.corners, open);
        let keep = self.corners.last().map_or(0, |c| c + 1).max(open.saturating_sub(self.reach));
        if keep > self.q.len() {
            self.q.extend_from_slice(&q[..keep - self.q.len()]);
        }
        self.place(false);
    }

    /// What follows the done samples of `q` if the stroke ends here, and its corners.
    fn rest(&self) -> (Vec<V>, Vec<usize>) {
        // The pointer's own place is the last sample.
        let end = self.last.filter(|l| self.r.last().is_some_and(|s| s.dist(*l) > 1e-6));
        // From here on: enough of what is done for the smoothing and the turns.
        let from = self.a.len().saturating_sub(2 * TREMOR + 2);
        let mut r = self.r[from..].to_vec();
        r.extend(end);
        let s = smooth(&r, TREMOR);
        let base = self.scan.saturating_sub(TURN).min(self.q.len().saturating_sub(self.reach)).min(self.a.len());
        let mut a = self.a[base..].to_vec();
        a.extend_from_slice(&s[self.a.len() - from..]);
        let n = base + a.len();
        let mut found = Vec::new();
        corners(&a, base, self.scan, n.saturating_sub(TURN), true, self.limit, &mut found);
        let q = self.wobble(&a, base, &found, n);
        (q, found)
    }

    /// The samples of `q` from its end up to `to`, from `a` (whose first sample is number `base`), smoothed
    /// between the corners (those known, then `more`).
    fn wobble(&self, a: &[V], base: usize, more: &[usize], to: usize) -> Vec<V> {
        let done = self.q.len();
        if to <= done {
            return Vec::new();
        }
        let mut out = a[done - base..to - base].to_vec();
        if self.passes == 0 {
            return out;
        }
        let mut start = self.corners.iter().rev().find(|&&c| c < done).copied().unwrap_or(0);
        for end in more.iter().copied().filter(|&c| c >= done && c < to).chain([to - 1]) {
            let from = start.max(done.saturating_sub(self.reach));
            if end > from + 4 {
                let s = smooth(&a[from - base..=end - base], self.passes);
                let k = from.max(done);
                out[k - done..=end - done].copy_from_slice(&s[k - from..]);
            }
            start = end;
        }
        out
    }

    /// Places the points that the samples of `q` decide (all of them, if the stroke is over).
    fn place(&mut self, over: bool) {
        while let Some(f) = self.q.len().checked_sub(1) {
            let c = self.placed[self.placed.len() - 1];
            if f <= c {
                break;
            }
            let corner = self.corners.iter().copied().find(|&k| k > c && k <= f);
            let end = corner.unwrap_or(f);
            let mut new = self.fit(end);
            if corner.is_some() || over {
                self.placed.append(&mut new);
                self.placed.push(end);
                (self.after, self.next) = (None, None);
            } else {
                self.next = new.first().copied();
                if new.len() <= AHEAD {
                    break;
                }
                self.placed.push(new[0]);
                self.after = new.get(1).copied();
            }
        }
        if over {
            return;
        }
        // The curve between two points hangs on the ones beside them too; a corner ends that.
        while let Some(&k) = self.placed.get(self.reached + 1) {
            if self.placed.len() < self.reached + 3 && !self.is_corner(k) {
                break;
            }
            let i = self.reached;
            let from = i.saturating_sub(1);
            let mut pts: Vec<GPt> = self.placed[from..self.placed.len().min(i + 3)].iter().map(|&k| self.point(k)).collect();
            if from == 0 {
                pts[0].thick = self.ends;
            }
            let seg: Vec<Seg> = pieces(&pts, false).into_iter().filter(|s| s.edge[0] == i - from).map(|s| Seg { edge: [i, i], ..s }).collect();
            let skip = !self.done.is_empty() as usize;
            self.done.extend(flatten_adaptive(&seg, 0.2).into_iter().skip(skip));
            self.reached += 1;
        }
    }

    /// The points between the last placed one and sample `end`: wherever the curve strays more than `eps`
    /// from the stroke, one more, where it strays most.
    fn fit(&self, end: usize) -> Vec<usize> {
        let c = self.placed.len() - 1;
        // The last placed point's own curve still bends with what follows it (not at a corner).
        let before = (c > 0 && !self.is_corner(self.placed[c])) as usize;
        let mut at: Vec<usize> = self.placed[c - before..].to_vec();
        at.push(end);
        // The point before those, for the handles of the first one.
        let first = (c > before).then(|| self.placed[c - before - 1]);
        let mut worst: Vec<(f64, usize)> = (0..at.len() - 1).map(|i| self.stray(first, &at, i)).collect();
        let mut hint = self.after.filter(|&k| k > self.placed[c] && k < end);
        let mut leave = false;
        while at.len() < MOST {
            let mut w = (self.eps, 0, 0);
            for (i, &(d, k)) in worst.iter().enumerate() {
                if d > w.0 && !(leave && i < before) {
                    w = (d, i, k);
                }
            }
            let (d, i, mut k) = w;
            if d <= self.eps {
                break;
            }
            if i < before {
                // No point can go before a placed one: the one it was placed with keeps its curve as it was.
                match hint.take().filter(|k| !at.contains(k)) {
                    Some(h) => k = h,
                    None => {
                        leave = true;
                        continue;
                    }
                }
            }
            let j = at.partition_point(|&x| x < k);
            at.insert(j, k);
            worst.insert(j, (0.0, 0));
            for (e, w) in worst.iter_mut().enumerate().take(j + 2).skip(j.saturating_sub(2)) {
                *w = self.stray(first, &at, e);
            }
        }
        at[before + 1..at.len() - 1].to_vec()
    }

    /// How far, at most, the stroke lies from the curve between points `i` and `i + 1` of `at`, and where.
    fn stray(&self, first: Option<usize>, at: &[usize], i: usize) -> (f64, usize) {
        let (a, b) = (at[i], at[i + 1]);
        if b < a + 2 {
            return (0.0, a);
        }
        let prev = if i > 0 { Some(at[i - 1]) } else { first };
        let pts: Vec<GPt> = prev.into_iter().chain([a, b]).chain(at.get(i + 2).copied()).map(|k| self.point(k)).collect();
        let hs = handle_points(&pts, false);
        let j = prev.is_some() as usize;
        let c = [pts[j].p, hs[j].1, hs[j + 1].0, pts[j + 1].p];
        let piece = Piece::Cubic(c[0], c[1], c[2], c[3]);
        let m = (((c[1] - c[0]).len() + (c[2] - c[1]).len() + (c[3] - c[2]).len()) / 3.0).ceil().clamp(2.0, 2000.0) as usize;
        let line: Vec<V> = (0..=m).map(|k| piece.at(k as f64 / m as f64)).collect();
        let long = line.windows(2).map(|w| w[0].dist(w[1])).fold(1e-9, f64::max);
        let mut worst = (0.0, a);
        let mut near = 0;
        for (k, &p) in self.q.iter().enumerate().take(b).skip(a + 1) {
            // The nearest place on the curve, the last sample's first; what lies too far along it to be nearer is skipped.
            let mut best = dist_to_seg(p, line[near], line[near + 1]).0;
            let mut s = 0;
            while s < m {
                let far = p.dist(line[s]) - best;
                if far > long {
                    s += (far / long) as usize;
                    continue;
                }
                let d = dist_to_seg(p, line[s], line[s + 1]).0;
                if d < best {
                    (best, near) = (d, s);
                }
                s += 1;
            }
            if best > worst.0 {
                worst = (best, k);
            }
        }
        worst
    }
}

/// Looks for corners in `a` (whose first sample is number `base`) from sample `scan` up to `to`: where the
/// stroke turns most, wherever it turns more than `limit`. One that isn't over at `to` waits, unless the
/// stroke ends there. Where to go on from.
fn corners(a: &[V], base: usize, scan: usize, to: usize, over: bool, limit: f64, found: &mut Vec<usize>) -> usize {
    let turn = |i: usize| -> f64 {
        if i < TURN || i >= to {
            return 0.0;
        }
        let (x, p, y) = (a[i - TURN - base], a[i - base], a[i + TURN - base]);
        (p - x).norm().dot((y - p).norm()).clamp(-1.0, 1.0).acos()
    };
    let mut i = scan;
    while i < to {
        if turn(i) <= limit {
            i += 1;
            continue;
        }
        let (mut j, mut best) = (i, (0.0, i));
        while j < to {
            let t = turn(j);
            if t <= limit * 0.6 {
                break;
            }
            if t > best.0 {
                best = (t, j);
            }
            j += 1;
        }
        if j == to && !over {
            break;
        }
        found.push(best.1);
        i = j + TURN;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{nearest_on, samples, v};
    use std::f64::consts::TAU;

    fn drawn(raw: &[V], eps: f64, smooth_px: f64) -> Freehand {
        let mut f = Freehand::new(eps, 55.0, 4.0, 1.0, smooth_px);
        raw.iter().for_each(|&p| f.push(p));
        f
    }

    fn fit(raw: &[V], eps: f64, smooth_px: f64) -> Vec<GPt> {
        drawn(raw, eps, smooth_px).finish()
    }

    /// Loops and waves with a tremor, and a sharp corner about every 700 px.
    fn scrawl(n: usize) -> Vec<V> {
        let mut p = v(300.0, 300.0);
        let mut dir: f64 = 0.0;
        (0..n)
            .map(|k| {
                dir += 0.018 * (k as f64 * 0.011).sin() + 0.006;
                if k % 350 == 349 {
                    dir += 2.0;
                }
                p = p + v(dir.cos(), dir.sin()) * 2.0;
                p + v((k as f64 * 1.7).sin(), (k as f64 * 2.3).cos()) * 0.5
            })
            .collect()
    }

    #[test]
    fn a_freehand_circle_fits_in_few_points() {
        let raw: Vec<V> = (0..=400).map(|k| k as f64 / 400.0 * TAU).map(|a| v(200.0 + 120.0 * a.cos(), 200.0 + 120.0 * a.sin())).collect();
        let pts = fit(&raw, 1.25, 0.0);
        assert!(pts.len() < 30, "{}", pts.len());
        let s = samples(&pts, false, 0.05);
        assert!(raw.iter().all(|&p| nearest_on(&s, p, false).0 < 2.0));
    }

    #[test]
    fn a_shaky_freehand_circle_comes_out_smooth_with_fewer_points() {
        let raw: Vec<V> = (0..=900)
            .map(|k| {
                let a = k as f64 / 900.0 * TAU;
                let r = 120.0 + 1.5 * (a * 97.0).sin() + 0.8 * (a * 41.0).cos();
                v(200.0 + r * a.cos(), 200.0 + r * a.sin())
            })
            .collect();
        let before = fit(&raw, 1.25, 0.0);
        let after = fit(&raw, 2.0, 4.0);
        assert!(after.len() * 2 <= before.len(), "{} points, were {}", after.len(), before.len());
        let s = samples(&after, false, 0.2);
        let worst = s.iter().map(|x| ((x.p - v(200.0, 200.0)).len() - 120.0).abs()).fold(0.0, f64::max);
        assert!(worst < 2.5, "{worst}");
        assert!(after[1..after.len() - 1].iter().all(|p| p.curv == 1.0));
    }

    #[test]
    fn what_is_done_while_drawing_never_moves_and_is_the_finished_line() {
        let raw = scrawl(1500);
        let mut f = drawn(&[], 4.0, 6.0);
        let mut was: Vec<Sample> = Vec::new();
        for (i, &p) in raw.iter().enumerate() {
            f.push(p);
            assert!(f.done().starts_with(&was), "at {i}");
            was = f.done().to_vec();
            // Up to the pointer, with no gap where the done part ends.
            let s = f.samples();
            assert!(s[s.len() - 1].p.dist(p) < 1e-9);
            assert!(s.windows(2).all(|w| w[0].p.dist(w[1].p) < 60.0));
        }
        let all: f64 = raw.windows(2).map(|w| w[0].dist(w[1])).sum();
        let done: f64 = was.windows(2).map(|w| w[0].p.dist(w[1].p)).sum();
        assert!(done > all * 0.7, "{done} of {all}");
        let mut pts = f.finish();
        pts[0].thick = 1.0;
        assert!(samples(&pts, false, 0.2).starts_with(&was));
        assert!(pts.iter().filter(|p| p.curv == 0.0).count() >= 4, "its corners stay sharp");
        assert!(pts.len() < 60, "{}", pts.len());
        // The finished line follows the pointer's way.
        let s = samples(&pts, false, 0.1);
        let worst = raw.iter().map(|&p| nearest_on(&s, p, false).0).fold(0.0, f64::max);
        assert!(worst < 6.5, "{worst}");
    }

    #[test]
    fn how_often_the_pointer_reports_makes_no_difference() {
        let raw = scrawl(900);
        // The same way in steps of a third.
        let fine: Vec<V> = std::iter::once(raw[0]).chain(raw.windows(2).flat_map(|w| [w[0].lerp(w[1], 1.0 / 3.0), w[0].lerp(w[1], 2.0 / 3.0), w[1]])).collect();
        let (a, b) = (fit(&raw, 4.0, 6.0), fit(&fine, 4.0, 6.0));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(a, b)| a.p.dist(b.p) < 1e-6));
    }

    #[test]
    fn the_line_starts_thin_while_it_is_drawn_and_stays_so() {
        let raw = scrawl(400);
        let mut f = drawn(&raw[..1], 4.0, 6.0);
        assert_eq!(f.samples().len(), 1);
        for (i, &p) in raw.iter().enumerate().skip(1) {
            f.push(p);
            let s = f.samples();
            assert_eq!(s[0].w, 1.0, "at {i}");
            assert!(s.windows(2).all(|w| w[1].w >= w[0].w - 1e-9), "at {i}: it only gets thicker");
            if i > 5 {
                assert!((s[s.len() - 1].w - 4.0).abs() < 1e-9, "at {i}: as thick as the line at the pointer");
            }
        }
    }

    #[test]
    fn a_line_moved_while_it_is_drawn_goes_on_from_there() {
        let raw = scrawl(600);
        let d = v(37.0, -12.0);
        let mut f = drawn(&raw[..300], 4.0, 6.0);
        f.shift(d);
        raw[300..].iter().for_each(|&p| f.push(p + d));
        let (a, b) = (f.finish(), fit(&raw, 4.0, 6.0));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(a, b)| a.p.dist(b.p + d) < 1e-6));
    }

    #[test]
    fn the_shortest_strokes() {
        assert!(fit(&[], 4.0, 6.0).is_empty());
        assert_eq!(fit(&[v(5.0, 5.0)], 4.0, 6.0).len(), 1);
        for n in 2..30 {
            let raw: Vec<V> = (0..n).map(|k| v(10.0 + k as f64 * 0.7, 20.0)).collect();
            let pts = fit(&raw, 4.0, 6.0);
            assert_eq!(pts.len(), 2, "{n}");
            assert!(pts[0].p.dist(raw[0]) < 1e-9 && pts[1].p.dist(raw[n - 1]) < 1e-9);
        }
    }
}
