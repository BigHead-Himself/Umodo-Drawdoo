//! The artistic mode (F4): an object drawn as flat-colour boxes ("pixels") on
//! a screen grid instead of a smooth stroke, with cheap glitch effects: some
//! boxes in an offset colour, some stretched or turned, small ones sprinkled
//! round bigger ones, see-through ones along the edges, bigger blocks here and
//! there, a cyan or magenta ghost beside a few. Everything is decided by a
//! hash of each grid cell, so an object that stands still keeps its pixels
//! (nothing flickers), and one that moves crawls across the grid as pixel art
//! does. Hosts draw the boxes (`Pix`) as they like; nothing here draws.

use crate::editor::Geo;
use crate::geom::{V, v};
use crate::model::Object;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// One box, by its centre, size and turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pix {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Radians (0: lined up with the screen, drawn without smoothing).
    pub angle: f64,
    /// Hue 0-360, saturation, value, alpha 0-100.
    pub color: [f64; 4],
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The k-th random number (0 to 1) of a cell.
struct Dice(u64);

impl Dice {
    fn new(cx: i64, cy: i64, size: i64, salt: u64) -> Dice {
        Dice(splitmix(splitmix(splitmix(cx as u64 ^ 0x5151) ^ (cy as u64).rotate_left(17)) ^ (size as u64).rotate_left(33) ^ salt))
    }
    fn at(&self, k: u64) -> f64 {
        (splitmix(self.0 ^ k.wrapping_mul(0xD1B5_4A32_D192_ED03)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A colour beside the object's: another hue, a lighter or darker value, more
/// saturation; for white and greys (no hue to shift), a cyan, magenta or
/// yellow tint.
fn offset_color(c: [f64; 4], a: f64, b: f64) -> [f64; 4] {
    if c[1] < 15.0 {
        let hue = [190.0, 300.0, 50.0][((a * 3.0) as usize).min(2)];
        return [hue, 45.0 + 30.0 * b, c[2].max(60.0), c[3]];
    }
    match ((a * 3.0) as usize).min(2) {
        0 => [(c[0] + if b < 0.5 { -1.0 } else { 1.0 } * (20.0 + 30.0 * b)).rem_euclid(360.0), c[1], c[2], c[3]],
        1 => [c[0], c[1], if c[2] > 55.0 { c[2] - 15.0 - 20.0 * b } else { c[2] + 15.0 + 20.0 * b }, c[3]],
        _ => [c[0], (c[1] + 25.0 + 35.0 * b).min(100.0), c[2], c[3]],
    }
}

/// The darker (or lighter) box under each pixel that keeps it visible on any
/// background, like the smooth stroke's edge (value 30 under light colours, 70 under dark ones).
pub fn shadow_color(c: [f64; 4]) -> [f64; 4] {
    [c[0], c[1], if c[2] >= 50.0 { 30.0 } else { 70.0 }, c[3] * 0.55]
}

/// The pixel size for a stroke this wide: about as wide as the stroke, 4 to 14 px.
fn cell_of(w: f64, s: f64) -> f64 {
    (w * 0.9).clamp(4.0 * s, 14.0 * s).round().max(2.0)
}

/// The boxes that draw `o` (whose curve is `g`) in the artistic mode, in
/// drawing order (shadows first). `scale`: the screen's scale.
pub fn pixels(o: &Object, g: &Geo, scale: f64) -> Vec<Pix> {
    let s = scale;
    // The grid cells the stroke covers: (cx, cy, size) -> how near the middle of the stroke (0 middle, 1 edge).
    let mut index: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut cells: Vec<(i64, i64, f64, f64)> = Vec::new();
    let mut visit = |p: V, w: f64| {
        let c = cell_of(w, s);
        let reach = (w / 2.0).max(c * 0.5) + c * 0.25;
        let (x0, x1) = (((p.x - reach) / c).floor() as i64, ((p.x + reach) / c).floor() as i64);
        let (y0, y1) = (((p.y - reach) / c).floor() as i64, ((p.y + reach) / c).floor() as i64);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let centre = v((cx as f64 + 0.5) * c, (cy as f64 + 0.5) * c);
                let d = centre.dist(p);
                if d <= reach {
                    let edge = (d / reach).clamp(0.0, 1.0);
                    let key = (cx, cy, c as i64);
                    match index.get(&key) {
                        Some(&i) => cells[i].3 = cells[i].3.min(edge),
                        None => {
                            index.insert(key, cells.len());
                            cells.push((cx, cy, c, edge));
                        }
                    }
                }
            }
        }
    };
    let line = if g.head.is_some() { &g.shaft } else { &g.samples };
    if line.len() == 1 {
        visit(line[0].p, line[0].w.max(6.0 * s));
    }
    let closed = o.is_closed_shape();
    let n = line.len();
    let segs = if closed && n > 2 { n } else { n.saturating_sub(1) };
    for j in 0..segs {
        let (a, b) = (line[j], line[(j + 1) % n]);
        let c = cell_of((a.w + b.w) / 2.0, s);
        let k = ((a.p.dist(b.p) / (c * 0.5)).ceil() as usize).max(1);
        for i in 0..=k {
            let t = i as f64 / k as f64;
            visit(a.p.lerp(b.p, t), a.w + (b.w - a.w) * t);
        }
    }
    // An arrow's head: the cells inside its triangle.
    if let Some(h) = g.head {
        let c = cell_of(o.points.last().map(|p| p.thickness).unwrap_or(2.0 * s), s);
        let (lo, hi) = ([h.tip, h.left, h.right].iter().fold(v(f64::MAX, f64::MAX), |m, p| v(m.x.min(p.x), m.y.min(p.y))), [h.tip, h.left, h.right].iter().fold(v(f64::MIN, f64::MIN), |m, p| v(m.x.max(p.x), m.y.max(p.y))));
        let inside = |q: V| {
            let (a, b, cc) = (h.tip, h.left, h.right);
            let s1 = (b - a).cross(q - a);
            let s2 = (cc - b).cross(q - b);
            let s3 = (a - cc).cross(q - cc);
            (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0)
        };
        for cx in (lo.x / c).floor() as i64..=(hi.x / c).floor() as i64 {
            for cy in (lo.y / c).floor() as i64..=(hi.y / c).floor() as i64 {
                let centre = v((cx as f64 + 0.5) * c, (cy as f64 + 0.5) * c);
                let key = (cx, cy, c as i64);
                if inside(centre) && !index.contains_key(&key) {
                    index.insert(key, cells.len());
                    cells.push((cx, cy, c, 0.3));
                }
            }
        }
    }

    let col = o.color;
    let mut shadows = Vec::new();
    let mut core = Vec::new();
    let mut big = Vec::new();
    let mut small = Vec::new();
    let mut ghosts = Vec::new();
    let mut bigs_done: HashMap<(i64, i64, i64), ()> = HashMap::new();
    for &(cx, cy, c, edge) in &cells {
        let d = Dice::new(cx, cy, c as i64, o.id);
        let centre = v((cx as f64 + 0.5) * c, (cy as f64 + 0.5) * c);
        let mut color = col;
        // See-through pixels along the edges.
        let see_through = edge > 0.7 && d.at(1) < 0.45;
        if see_through {
            color[3] = col[3] * (0.3 + 0.35 * d.at(2));
        }
        // Some in an offset colour.
        if d.at(3) < 0.12 {
            color = offset_color(color, d.at(4), d.at(5));
        }
        let (mut w, mut h, mut angle) = (c, c, 0.0);
        let shape = d.at(6);
        if shape < 0.05 {
            // Stretched: mostly a sideways streak, sometimes upright, sometimes any direction.
            let (long, thin) = (c * (2.0 + 3.0 * d.at(7)), c * (0.35 + 0.35 * d.at(8)));
            (w, h) = if d.at(9) < 0.65 { (long, thin) } else { (thin, long) };
            if d.at(10) < 0.3 {
                angle = (d.at(11) - 0.5) * PI;
            }
        } else if shape < 0.09 {
            // Turned.
            angle = (0.1 + 0.8 * d.at(12)) * PI / 2.0;
        }
        let px = Pix { x: centre.x, y: centre.y, w, h, angle, color };
        if !see_through {
            let sh = 1.2 * s;
            shadows.push(Pix { x: centre.x + sh, y: centre.y + sh, w: w + sh, h: h + sh, angle, color: shadow_color(color) });
        }
        if angle == 0.0 && w == c { core.push(px) } else { big.push(px) }
        // Now and then a bigger block (two cells wide), in the middle of the stroke.
        if edge < 0.6 && d.at(13) < 0.07 {
            let (bx, by) = (cx.div_euclid(2), cy.div_euclid(2));
            if bigs_done.insert((bx, by, c as i64), ()).is_none() {
                let bc = v((bx as f64 * 2.0 + 1.0) * c, (by as f64 * 2.0 + 1.0) * c);
                let bcol = if d.at(14) < 0.5 { col } else { offset_color(col, d.at(15), d.at(16)) };
                shadows.push(Pix { x: bc.x + 1.2 * s, y: bc.y + 1.2 * s, w: 2.0 * c + 1.2 * s, h: 2.0 * c + 1.2 * s, angle: 0.0, color: shadow_color(bcol) });
                big.push(Pix { x: bc.x, y: bc.y, w: 2.0 * c, h: 2.0 * c, angle: 0.0, color: bcol });
            }
        }
        // A couple of small pixels sprinkled round some of them.
        if d.at(17) < 0.10 {
            let k = 1 + (d.at(18) * 3.0) as u64;
            for j in 0..k {
                let a = d.at(20 + j) * TAU;
                let dist = c * (1.2 + 1.6 * d.at(24 + j));
                let size = (c * (0.25 + 0.25 * d.at(28 + j))).max(1.5 * s);
                let mut sc = if d.at(32 + j) < 0.3 { offset_color(col, d.at(36 + j), d.at(40 + j)) } else { col };
                sc[3] = col[3] * (0.7 + 0.3 * d.at(44 + j));
                small.push(Pix { x: centre.x + a.cos() * dist, y: centre.y + a.sin() * dist, w: size, h: size, angle: 0.0, color: sc });
            }
        }
        // A cyan or magenta ghost beside a few (a colour channel slipped).
        if d.at(50) < 0.04 {
            let dx = c * (0.5 + d.at(51)) * if d.at(52) < 0.5 { -1.0 } else { 1.0 };
            let hue = if d.at(53) < 0.5 { 185.0 } else { 305.0 };
            ghosts.push(Pix { x: centre.x + dx, y: centre.y, w: c, h: c, angle: 0.0, color: [hue, 70.0, 100.0, col[3] * 0.45] });
        }
    }
    let mut out = shadows;
    out.extend(core);
    out.extend(big);
    out.extend(small);
    out.extend(ghosts);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::make_geo;
    use crate::model::{Kind, Point};

    fn line(id: u64, pts: &[(f64, f64)], thick: f64) -> Object {
        let mut o = Object::new(id, Kind::Line, 0);
        o.points = pts.iter().enumerate().map(|(i, &(x, y))| Point { id: i as u64 + 1, x, y, thickness: thick, curvature: 0.0, created: 0, modified: 0 }).collect();
        o
    }

    #[test]
    fn the_same_object_gives_the_same_pixels_and_they_cover_the_stroke() {
        let o = line(1, &[(100.0, 100.0), (500.0, 220.0)], 2.0);
        let g = make_geo(&o, 1.0);
        let a = pixels(&o, &g, 1.0);
        let b = pixels(&o, &g, 1.0);
        assert_eq!(a, b, "deterministic");
        assert!(a.len() > 100 && a.len() < 1000, "{}", a.len());
        // Every point of the stroke has a pixel within a cell of it.
        for s in &g.samples {
            assert!(a.iter().any(|p| (p.x - s.p.x).abs() <= 6.0 && (p.y - s.p.y).abs() <= 6.0), "{:?}", s.p);
        }
        // Some glitches: offset colours, stretched or turned ones, sprinkles.
        assert!(a.iter().any(|p| p.color[0] != 0.0 || p.color[1] != 0.0));
        assert!(a.iter().any(|p| p.angle != 0.0 || (p.w - p.h).abs() > 0.5));
    }

    #[test]
    fn thicker_strokes_get_bigger_pixels() {
        let thin = line(1, &[(100.0, 100.0), (500.0, 100.0)], 2.0);
        let thick = line(1, &[(100.0, 100.0), (500.0, 100.0)], 24.0);
        let size = |o: &Object| {
            let px = pixels(o, &make_geo(o, 1.0), 1.0);
            let mut ws: Vec<f64> = px.iter().map(|p| p.w).collect();
            ws.sort_by(|a, b| a.total_cmp(b));
            ws[ws.len() / 2]
        };
        assert!(size(&thick) > size(&thin) * 2.0);
    }
}
