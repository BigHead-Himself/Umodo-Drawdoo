//! The glitch look (F5): an object drawn as flat-colour boxes ("pixels") on
//! a screen grid instead of a smooth stroke, with cheap glitch effects: some
//! boxes in an offset colour, some stretched or turned, small ones sprinkled
//! round bigger ones, see-through ones along the edges, bigger blocks here and
//! there, a cyan or magenta ghost beside a few. Everything is decided by a
//! hash of each grid cell, so an object that stands still keeps its pixels
//! (nothing flickers), and one that moves crawls across the grid as pixel art
//! does. Hosts draw the boxes (`Pix`) as they like; nothing here draws.

use crate::editor::Geo;
use crate::geom::{self, V, v};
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

/// The pixel size for a stroke this wide: about as wide as the stroke, 3 to 14 px.
fn cell_of(w: f64, s: f64) -> f64 {
    (w * 0.9).clamp(3.0 * s, 14.0 * s).round().max(2.0)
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
        if w <= c * 1.2 {
            // A stroke no wider than a pixel: the one cell under it, so a thin line is one pixel thick.
            let key = ((p.x / c).floor() as i64, (p.y / c).floor() as i64, c as i64);
            if !index.contains_key(&key) {
                index.insert(key, cells.len());
                cells.push((key.0, key.1, c, 0.0));
            }
            return;
        }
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
    let col = o.color;
    let mut shadows = Vec::new();
    let mut chroma = Vec::new();
    let mut ring = Vec::new();
    let mut head_px = Vec::new();
    // Near an arrow's head the shaft's pixels stay plain (no streaks, blocks, sprinkles or ghosts over it).
    let mut calm: Option<[f64; 4]> = None;
    // An arrow's head, so it reads as one: fine pixels filling its outline (about a twelfth of its
    // length), solid, ringed by a dark pixel outline as pixel-art sprites are, with a cyan and a
    // magenta copy split off to either side and an offset colour now and then: glitchy, yet clearly a
    // head. The shaft's bigger pixels stop at its outline. Its base (from barb to barb) is twice as
    // long as a smooth arrow's: pixels blur a narrow head into the shaft.
    if let Some(h) = g.head.map(|h| h.widened(2.0)) {
        let poly = h.outline();
        cells.retain(|&(cx, cy, c, _)| !geom::in_polygon(&poly, v((cx as f64 + 0.5) * c, (cy as f64 + 0.5) * c)));
        let shaft_c = cell_of(o.points.last().map(|p| p.thickness).unwrap_or(2.0 * s), s);
        let hc = (h.len() / 12.0).clamp(2.5 * s, (shaft_c * 0.5).max(2.5 * s)).round().max(2.0);
        let (lo, hi) = poly.iter().fold((v(f64::MAX, f64::MAX), v(f64::MIN, f64::MIN)), |(lo, hi), p| (v(lo.x.min(p.x), lo.y.min(p.y)), v(hi.x.max(p.x), hi.y.max(p.y))));
        let m = shaft_c * 1.5;
        calm = Some([lo.x - m, lo.y - m, hi.x + m, hi.y + m]);
        let (x0, x1) = ((lo.x / hc).floor() as i64 - 1, (hi.x / hc).floor() as i64 + 1);
        let (y0, y1) = ((lo.y / hc).floor() as i64 - 1, (hi.y / hc).floor() as i64 + 1);
        let inside: std::collections::HashSet<(i64, i64)> =
            (x0..=x1).flat_map(|cx| (y0..=y1).map(move |cy| (cx, cy))).filter(|&(cx, cy)| geom::in_polygon(&poly, v((cx as f64 + 0.5) * hc, (cy as f64 + 0.5) * hc))).collect();
        let split = (2.0 * s).max(hc * 0.75);
        let edge_col = shadow_color(col);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let centre = v((cx as f64 + 0.5) * hc, (cy as f64 + 0.5) * hc);
                if !inside.contains(&(cx, cy)) {
                    // The outline: a cell outside touching one inside.
                    if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| inside.contains(&(cx + dx, cy + dy))) {
                        ring.push(Pix { x: centre.x, y: centre.y, w: hc, h: hc, angle: 0.0, color: [edge_col[0], edge_col[1], edge_col[2], col[3] * 0.85] });
                    }
                    continue;
                }
                let d = Dice::new(cx, cy, hc as i64, o.id ^ 0x4EAD);
                let color = if d.at(3) < 0.06 { offset_color(col, d.at(4), d.at(5)) } else { col };
                chroma.push(Pix { x: centre.x - split, y: centre.y, w: hc, h: hc, angle: 0.0, color: [185.0, 75.0, 100.0, col[3] * 0.5] });
                chroma.push(Pix { x: centre.x + split, y: centre.y, w: hc, h: hc, angle: 0.0, color: [305.0, 70.0, 100.0, col[3] * 0.5] });
                head_px.push(Pix { x: centre.x, y: centre.y, w: hc, h: hc, angle: 0.0, color });
            }
        }
    }
    let calm_at = |p: V| calm.is_some_and(|b| p.x >= b[0] && p.x <= b[2] && p.y >= b[1] && p.y <= b[3]);

    let mut core = Vec::new();
    let mut big = Vec::new();
    let mut small = Vec::new();
    let mut ghosts = Vec::new();
    let mut bigs_done: HashMap<(i64, i64, i64), ()> = HashMap::new();
    for &(cx, cy, c, edge) in &cells {
        let d = Dice::new(cx, cy, c as i64, o.id);
        let centre = v((cx as f64 + 0.5) * c, (cy as f64 + 0.5) * c);
        let quiet = calm_at(centre);
        let mut color = col;
        // See-through pixels along the edges.
        let see_through = !quiet && edge > 0.7 && d.at(1) < 0.45;
        if see_through {
            color[3] = col[3] * (0.3 + 0.35 * d.at(2));
        }
        // Some in an offset colour.
        if d.at(3) < 0.12 {
            color = offset_color(color, d.at(4), d.at(5));
        }
        let (mut w, mut h, mut angle) = (c, c, 0.0);
        let shape = if quiet { 1.0 } else { d.at(6) };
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
        if quiet {
            continue;
        }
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
        // Small pixels sprinkled round some of them (the glitter), well away from the curve.
        if d.at(17) < 0.20 {
            let k = 1 + (d.at(18) * 3.0) as u64;
            for j in 0..k {
                let a = d.at(20 + j) * TAU;
                let dist = c * (2.4 + 3.2 * d.at(24 + j));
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
    out.extend(chroma);
    out.extend(ring);
    out.extend(core);
    out.extend(big);
    out.extend(small);
    out.extend(ghosts);
    // The head over the shaft's last pixels.
    out.extend(head_px);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::make_geo;
    use crate::model::{Kind, Point};

    fn line(id: u64, pts: &[(f64, f64)], thick: f64) -> Object {
        let mut o = Object::new(id, Kind::Line, 0);
        o.points = pts.iter().enumerate().map(|(i, &(x, y))| Point { id: i as u64 + 1, x, y, thickness: thick, curvature: 0.0, created: 0, modified: 0, even: false }).collect();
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
    fn an_arrow_head_is_finer_pixels_filling_its_outline() {
        let mut o = line(5, &[(100.0, 300.0), (300.0, 300.0), (500.0, 300.0)], 6.0);
        o.arrow = true;
        let g = make_geo(&o, 1.0);
        let h = g.head.unwrap();
        let poly = h.outline();
        let px = pixels(&o, &g, 1.0);
        let shaft_c = 6.0 * 0.9;
        // Head pixels: smaller than the shaft's, and the most of them inside the outline.
        let head: Vec<&Pix> = px.iter().filter(|p| p.w < shaft_c - 0.5 && p.color[3] > 99.0 && geom::in_polygon(&poly, v(p.x, p.y))).collect();
        assert!(head.len() > 15, "{}", head.len());
        // No shaft pixel (as big as the shaft's) has its centre inside the head.
        assert!(px.iter().filter(|p| (p.w - shaft_c.round()).abs() < 0.01 && p.angle == 0.0 && p.color[3] > 99.0).all(|p| !geom::in_polygon(&poly, v(p.x, p.y))));
        // A cyan and a magenta copy split off it.
        assert!(px.iter().any(|p| p.color[0] == 185.0) && px.iter().any(|p| p.color[0] == 305.0));
        // Its base twice as long as the smooth head's: head pixels reach past the smooth head's barbs.
        let half = h.left.dist(h.right) / 2.0;
        let reach = head_px_reach(&px, shaft_c, h.tip.y);
        assert!(reach > 1.6 * half && reach < 2.2 * half, "{reach} vs {half}");
    }

    /// How far the head's solid small pixels reach across the arrow (which runs along y = `axis_y`).
    fn head_px_reach(px: &[Pix], shaft_c: f64, axis_y: f64) -> f64 {
        px.iter().filter(|p| p.w < shaft_c - 0.5 && p.color[3] > 99.0 && p.x > 440.0).map(|p| (p.y - axis_y).abs()).fold(0.0, f64::max)
    }

    #[test]
    fn a_thin_straight_line_is_one_pixel_thick_and_glitters() {
        let o = line(6, &[(100.0, 101.0), (700.0, 101.0)], 2.0);
        let px = pixels(&o, &make_geo(&o, 1.0), 1.0);
        // Its own pixels (3 px, lined up): one row.
        let core: Vec<&Pix> = px.iter().filter(|p| p.w == 3.0 && p.h == 3.0 && p.angle == 0.0 && p.color[3] > 99.0 && p.color[0] == 0.0 && p.color[1] == 0.0).collect();
        assert!(core.len() > 100, "{}", core.len());
        let rows: std::collections::HashSet<i64> = core.iter().map(|p| (p.y * 10.0).round() as i64).collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        // The glitter: small pixels, several, some well off the line.
        let glitter: Vec<&Pix> = px.iter().filter(|p| p.w < 3.0 && (p.y - 101.0).abs() > 6.0).collect();
        assert!(glitter.len() >= 10, "{}", glitter.len());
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
