//! What an object looks like, in words and numbers, for the AI that reads a
//! drawdoo (Mindoo's AI1, later Curator's): written into the file with each
//! save, as the object's "looks".

use crate::geom::{self, V, v};
use crate::model::{Doc, Kind, Object, ObjectExt, PointExt};
use draw_core::form::{Looks, OnPicture};

fn xy(p: V) -> String {
    format!("({}, {})", p.x.round(), p.y.round())
}

/// The corner angle at point i of a closed object, in degrees.
fn corner_angle(o: &Object, i: usize) -> f64 {
    let n = o.points.len();
    let (a, p, b) = (o.points[(i + n - 1) % n].p(), o.points[i].p(), o.points[(i + 1) % n].p());
    (a - p).norm().dot((b - p).norm()).clamp(-1.0, 1.0).acos().to_degrees()
}

/// "a circle", "a rounded rectangle 300 x 120", "an arrow from (10, 20) to (300, 40)"...
pub fn looks_like(o: &Object) -> String {
    let n = o.points.len();
    if n == 0 {
        return "nothing".into();
    }
    if let (Some(pic), 4) = (&o.picture, n) {
        // A picture: its image, where it came from, how big it is on the screen, where.
        let p: Vec<V> = o.points.iter().map(|p| p.p()).collect();
        let (w, h) = ((p[1] - p[0]).len(), (p[3] - p[0]).len());
        let centre = (p[0] + p[2]) * 0.5;
        let tilt = (p[1] - p[0]).y.atan2((p[1] - p[0]).x).to_degrees();
        let turned = if tilt.abs() > 0.5 { format!(", turned {tilt:.0}°") } else { String::new() };
        let from = pic.source.as_ref().map(|s| format!(", from {s}")).unwrap_or_default();
        return format!("a picture ({}, {} x {} pixels{from}) shown {:.0} x {:.0}{turned}, centred at {}", pic.file, pic.w, pic.h, w, h, xy(centre));
    }
    if n == 1 {
        return format!("a point at {}", xy(o.points[0].p()));
    }
    let curv_max = o.points.iter().map(|p| p.curvature).fold(-1.0, f64::max);
    let curv_min = o.points.iter().map(|p| p.curvature).fold(1.0, f64::min);
    // Negative curvature pinches a point (the curve comes to a spike there, its sides bowed in).
    let pinched = curv_min < -0.02;
    // Roundness, as the bar shows it (0 sharp, 1 rounded all the way: half the side).
    let g = o.gpts();
    let shut = o.is_closed_shape();
    let fr: Vec<f64> = (0..n).map(|i| (geom::fraction_of(&g, shut, i, 0) + geom::fraction_of(&g, shut, i, 1)) / 2.0).collect();
    let round_min = fr.iter().copied().fold(1.0, f64::min);
    let round_max = fr.iter().copied().fold(0.0, f64::max);
    let sharp = curv_max <= 0.02 && round_max <= 0.02;
    if o.is_closed_shape() {
        if n == 4 && (0..4).all(|i| (corner_angle(o, i) - 90.0).abs() < 3.0) {
            let p: Vec<V> = o.points.iter().map(|p| p.p()).collect();
            let w = (p[1] - p[0]).len();
            let h = (p[2] - p[1]).len();
            let square = (w - h).abs() <= 0.02 * w.max(h);
            let centre = (p[0] + p[2]) * 0.5;
            let tilt = (p[1] - p[0]).y.atan2((p[1] - p[0]).x).to_degrees();
            let tilt = ((tilt + 45.0).rem_euclid(90.0)) - 45.0;
            let turned = if tilt.abs() > 1.0 { format!(", turned {:.0}°", tilt) } else { String::new() };
            let size = if square { format!("{:.0} wide", w) } else { format!("{:.0} x {:.0}", w, h) };
            // Even roundness rounds both sides by the shorter one: a rectangle rounded all the way is a stadium.
            let even = o.points.iter().all(|p| p.even);
            let what = if round_min >= 0.98 && curv_max <= 0.02 && !pinched {
                if square {
                    format!("a circle {:.0} across", w)
                } else if even {
                    format!("a stadium {size} (a rectangle with fully rounded ends)")
                } else {
                    format!("an ellipse {size}")
                }
            } else if curv_min >= 0.98 {
                // Smooth points: the curve passes through the corners.
                if square {
                    format!("a circle through its corners, {:.0} across", w * std::f64::consts::SQRT_2)
                } else {
                    format!("an oval through its corners, {size}")
                }
            } else if sharp && pinched {
                let sq = if square { "square" } else { "rectangle" };
                format!("a pinched {sq} {size} (a star: its corners spikes, its sides bowed in)")
            } else if sharp {
                if square { format!("a square {size}") } else { format!("a rectangle {size}") }
            } else if pinched {
                let sq = if square { "square" } else { "rectangle" };
                format!("a {sq} {size} with rounded and pinched corners")
            } else if square {
                format!("a rounded square {size}")
            } else {
                format!("a rounded rectangle {size}")
            };
            return format!("{what}{turned}, centred at {}", xy(centre));
        }
        let c = o.points.iter().fold(v(0.0, 0.0), |a, p| a + p.p()) * (1.0 / n as f64);
        let round = match (!sharp, pinched) {
            (true, true) => "rounded and pinched ",
            (true, false) => "rounded ",
            (false, true) => "pinched (star-like) ",
            _ => "",
        };
        let name = match o.kind {
            Kind::Triangle => "triangle",
            Kind::Pentagon => "pentagon",
            Kind::Hexagon => "hexagon",
            _ => "",
        };
        if !name.is_empty() {
            return format!("a {round}{name}, centred at {}", xy(c));
        }
        return format!("a {round}closed shape with {n} corners, centred at {}", xy(c));
    }
    let (a, b) = (o.points[0].p(), o.points[n - 1].p());
    let pinches = o.points[1..n - 1].iter().filter(|p| p.curvature < -0.02).count();
    let meet = match (n > 2 && (a - b).len() < 20.0, pinches) {
        (m, 0) => if m { " (its ends meet)".to_string() } else { String::new() },
        (m, k) => format!("{} (pinched to a spike at {k} point{})", if m { " (its ends meet)" } else { "" }, if k == 1 { "" } else { "s" }),
    };
    if o.arrow {
        let bent = if n > 2 && o.points[1..n - 1].iter().any(|p| geom::dist_to_seg(p.p(), a, b).0 > 6.0) { "a curved arrow" } else { "an arrow" };
        return format!("{bent} from {} to {} (the head at {}){meet}", xy(a), xy(b), xy(b));
    }
    if n == 2 {
        return format!("a straight line from {} to {}", xy(a), xy(b));
    }
    if o.kind == Kind::Free {
        return format!("a free-hand line from {} to {}{meet}", xy(a), xy(b));
    }
    let shape = if !sharp { "a curve" } else { "a line" };
    format!("{shape} through {n} points from {} to {}{meet}", xy(a), xy(b))
}

/// What an object looks like: in words, its box, its length, and where it is on the picture that it is in.
pub fn looks(o: &Object, doc: &Doc) -> Looks {
    let s = geom::samples(&o.gpts(), o.closed, 0.25);
    let b = if s.is_empty() { [0.0; 4] } else { geom::bounds(&s) };
    let mut like = looks_like(o);
    if o.is_closed_shape() && o.fill.is_some_and(|f| f[3] > 0.0) {
        like.push_str(", filled");
    }
    if o.sticky {
        // A snip, or Sticky turned on: on the screen while Drawdoo is otherwise off.
        like.push_str(", sticky (stays on the screen and usable while Drawdoo is off)");
    }
    let on = o.parent.and_then(|p| doc.get(p)).and_then(|p| on_picture(p, o));
    Looks { like, area: [b[0], b[1], b[2] - b[0], b[3] - b[1]].map(f64::round), length: Some(geom::length(&s, o.is_closed_shape()).round()), on }
}

/// Where `o` is on the picture `pic`, in the picture's pixels (x right, y down from its top-left corner), whatever its place,
/// size and turn on the screen.
pub fn on_picture(pic: &Object, o: &Object) -> Option<OnPicture> {
    let p = pic.picture.as_ref()?;
    if pic.points.len() != 4 {
        return None;
    }
    let q: Vec<V> = pic.points.iter().map(|p| p.p()).collect();
    let (u, w) = (q[1] - q[0], q[3] - q[0]);
    let det = u.cross(w);
    if det.abs() < 1e-9 {
        return None;
    }
    let to = |at: V| {
        let d = at - q[0];
        [d.cross(w) / det * p.w as f64, u.cross(d) / det * p.h as f64]
    };
    // Its line, which can go beyond its points.
    let line = geom::samples(&o.gpts(), o.closed, 0.25);
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for [x, y] in line.iter().map(|s| to(s.p)).chain(o.points.iter().map(|p| to(p.p())).filter(|_| line.is_empty())) {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    let points = o.points.iter().map(|p| to(p.p())).collect();
    (b[0] <= b[2]).then_some(OnPicture { picture: pic.id, area: [b[0], b[1], b[2] - b[0], b[3] - b[1]], points })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Point;

    fn shape(kind: Kind, closed: bool, pts: &[(f64, f64)], c: f64) -> Object {
        let mut o = Object::new(1, kind, 0);
        o.closed = closed;
        o.points = pts.iter().enumerate().map(|(i, &(x, y))| Point::at(i as u64, v(x, y), 2.0, c, 0)).collect();
        o
    }

    #[test]
    fn shapes_in_words() {
        let sq = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        let rounded = |mut o: Object, f: f64| {
            let g = o.gpts();
            for i in 0..o.points.len() {
                o.points[i].round = geom::reach_of(&g, true, i, f);
            }
            o
        };
        assert_eq!(looks_like(&rounded(shape(Kind::Circle, true, &sq, 0.0), 1.0)), "a circle 100 across, centred at (50, 50)");
        assert_eq!(looks_like(&shape(Kind::Square, true, &sq, 1.0)), "a circle through its corners, 141 across, centred at (50, 50)");
        assert_eq!(looks_like(&rounded(shape(Kind::Square, true, &sq, 0.0), 0.3)), "a rounded square 100 wide, centred at (50, 50)");
        assert_eq!(looks_like(&shape(Kind::Square, true, &sq, 0.2)), "a rounded square 100 wide, centred at (50, 50)");
        let r = [(0.0, 0.0), (300.0, 0.0), (300.0, 100.0), (0.0, 100.0)];
        assert_eq!(looks_like(&shape(Kind::Rectangle, true, &r, 0.0)), "a rectangle 300 x 100, centred at (150, 50)");
        assert_eq!(looks_like(&shape(Kind::Square, true, &sq, -1.0)), "a pinched square 100 wide (a star: its corners spikes, its sides bowed in), centred at (50, 50)");
        let mut a = shape(Kind::Arrow, false, &[(0.0, 0.0), (50.0, 0.0), (100.0, 0.0)], 1.0);
        a.arrow = true;
        assert_eq!(looks_like(&a), "an arrow from (0, 0) to (100, 0) (the head at (100, 0))");
        let l = looks(&a, &Doc::new("a".into(), 0, Default::default()));
        assert_eq!((l.area, l.length, l.on), ([-1.0, -1.0, 102.0, 2.0], Some(100.0), None));
    }
}
