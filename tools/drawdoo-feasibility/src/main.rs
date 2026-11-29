//! Drawdoo feasibility tests (2026-11-29). `drawdoo-feasibility [geom] [bench] [window] [input] [text]`
//! (none: all). Results: results\results.json and pictures in results\.
//!
//! - geom: the shape model (exact ellipse at full curvature, smooth open curves), the stroke of varying
//!   width as one union (no darker overlaps when see-through), free-hand fitting, hit testing speed,
//!   pictures of the shapes and of how visible the default marks are.
//! - bench: drawing a scene of 60 objects with Skia on the processor, full HD and 4K.
//! - window: a full-screen see-through window (UpdateLayeredWindow): time per frame, whole and dirty
//!   part; is it in Mindoo's screen recording (ddagrab, gdigrab), and is a window hidden from capture
//!   left out; does a nearly invisible veil catch the mouse.
//! - input: Drawdoo's hook against AutoHotkey's (a separate test script, not Master): who sees a key
//!   first, swallowing, after AutoHotkey reloads; raw input (Mindoo's capture) for swallowed input.
//!   Only the test's own marked events on keys no keyboard has; the user's input is never touched.
//! - text: typing from virtual keys with the user's layouts (ABNT2 dead keys), as a hook would.

mod geom;
mod render;
#[cfg(windows)]
mod win;

use geom::{Lcg, Pt, Sample, Shape, V, pt, v};
use render::{Built, PointState};
use serde_json::{Map, Value, json};
use skia_safe::{Color, Color4f, IRect, ImageInfo, Rect, Surface, surfaces};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn results_dir() -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("results");
    std::fs::create_dir_all(&d).ok();
    d
}

fn save_png(surface: &mut Surface, name: &str) {
    let pm = surface.peek_pixels().expect("raster pixels");
    let mut out = Vec::new();
    skia_safe::png_encoder::encode(&pm, &mut out, &skia_safe::png_encoder::Options::default());
    std::fs::write(results_dir().join(name), out).expect("write png");
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn stats(xs: &[f64]) -> Value {
    let mut s = xs.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mean = s.iter().sum::<f64>() / s.len() as f64;
    json!({"mean_ms": round(mean, 3), "median_ms": round(s[s.len() / 2], 3), "p95_ms": round(s[(s.len() * 95 / 100).min(s.len() - 1)], 3), "max_ms": round(s[s.len() - 1], 3)})
}

fn round(x: f64, d: i32) -> f64 {
    let k = 10f64.powi(d);
    (x * k).round() / k
}

// ---------------------------------------------------------------- shapes

/// A rectangle (or square) as the plan has it: 4 corner points, cyclical; grows from the centre.
fn rect_shape(cx: f64, cy: f64, w: f64, h: f64, curv: f64, thick: f64, angle: f64) -> Shape {
    let corners = [v(-w / 2.0, -h / 2.0), v(w / 2.0, -h / 2.0), v(w / 2.0, h / 2.0), v(-w / 2.0, h / 2.0)];
    Shape { pts: corners.iter().map(|c| { let p = c.rotate(angle) + v(cx, cy); pt(p.x, p.y, thick, curv) }).collect(), closed: true, arrow: false }
}

/// An arrow with the plan's thickness preset: 5 % at the tail, 80 % in the middle, 100 % at the head.
fn arrow_shape(points: &[V], thick: f64) -> Shape {
    let n = points.len();
    Shape {
        pts: points.iter().enumerate().map(|(i, p)| {
            let t = if i == 0 { 0.05 } else if i == n - 1 { 1.0 } else { 0.8 };
            pt(p.x, p.y, (thick * t).max(1.0), 1.0)
        }).collect(),
        closed: false,
        arrow: true,
    }
}

fn bounds(b: &Built) -> Rect {
    let mut r = Rect::new_empty();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for s in &b.samples {
        x0 = x0.min(s.p.x - s.w);
        y0 = y0.min(s.p.y - s.w);
        x1 = x1.max(s.p.x + s.w);
        y1 = y1.max(s.p.y + s.w);
    }
    if x0 <= x1 {
        r = Rect::new(x0 as f32 - 30.0, y0 as f32 - 30.0, x1 as f32 + 30.0, y1 as f32 + 30.0);
    }
    r
}

fn freehand_path(kind: usize, at: V, size: f64) -> impl Fn(f64) -> V {
    move |f: f64| {
        let tau = std::f64::consts::TAU;
        match kind {
            // a circle drawn by hand, closing a little past the start
            0 => at + v((f * (tau + 0.25)).cos(), (f * (tau + 0.25)).sin()) * size,
            // a zigzag with 5 sharp corners
            1 => {
                let seg = (f * 5.0).min(4.9999);
                let i = seg.floor();
                let t = seg - i;
                let x = (i + t) * size * 0.5;
                let y = if (i as i32) % 2 == 0 { t } else { 1.0 - t } * size * 0.6;
                at + v(x, y)
            }
            // a spiral, three turns
            2 => {
                let a = f * 3.0 * tau;
                at + v(a.cos(), a.sin()) * (size * (0.1 + 0.9 * f))
            }
            // a signature-like wave
            _ => at + v(f * size * 2.5, (f * 9.0).sin() * size * 0.25 + (f * 23.0).sin() * size * 0.08),
        }
    }
}

fn scene(scale: f64) -> Vec<(Shape, Color4f)> {
    let mut r = Lcg(7);
    let mut out = Vec::new();
    for i in 0..20 {
        let s = rect_shape(100.0 + r.next() * 1700.0, 80.0 + r.next() * 900.0, 80.0 + r.next() * 320.0, 60.0 + r.next() * 240.0, r.next(), 2.0 + (i % 4) as f64, r.next() * 0.6);
        out.push((s, render::hsva(r.next() as f32 * 360.0, 0.8, 0.8, 1.0)));
    }
    for _ in 0..20 {
        let a = v(100.0 + r.next() * 1600.0, 100.0 + r.next() * 850.0);
        let b = a + v(r.sym() * 300.0, r.sym() * 200.0);
        let m = a.lerp(b, 0.5) + (b - a).perp().norm() * (r.sym() * 80.0);
        out.push((arrow_shape(&[a, m, b], 2.0 + r.next() * 8.0), render::hsva(r.next() as f32 * 360.0, 0.8, 0.8, 1.0)));
    }
    for i in 0..20 {
        let at = v(100.0 + r.next() * 1500.0, 150.0 + r.next() * 800.0);
        let raw = geom::hand(freehand_path(i % 4, at, 60.0 + r.next() * 90.0), 1.2, 100 + i as u64);
        let fit = geom::fit_freehand(&raw, 1.25, 55.0);
        out.push((Shape { pts: fit.pts, closed: false, arrow: false }, render::hsva(r.next() as f32 * 360.0, 0.8, 0.8, 1.0)));
    }
    for (s, _) in out.iter_mut() {
        for p in s.pts.iter_mut() {
            p.p = p.p * scale;
            p.thick *= scale;
        }
    }
    out
}

fn draw_all(canvas: &skia_safe::Canvas, built: &[(Built, Color4f)]) {
    for (b, c) in built {
        render::draw_built(canvas, b, *c, false);
    }
}

// ---------------------------------------------------------------- geom

fn test_geom(res: &mut Map<String, Value>) {
    let mut out = Map::new();

    // 1. Four corners at curvature 1 make the exact ellipse inscribed in the rectangle.
    let (a, b) = (200.0, 100.0);
    let s = rect_shape(0.0, 0.0, 2.0 * a, 2.0 * b, 1.0, 2.0, 0.0);
    let samples = geom::flatten(&geom::pieces(&s), 0.5);
    let worst = samples.iter().map(|q| (((q.p.x / a).powi(2) + (q.p.y / b).powi(2)).sqrt() - 1.0).abs() * b).fold(0.0, f64::max);
    let sq = rect_shape(0.0, 0.0, 200.0, 200.0, 1.0, 2.0, 0.0);
    let circle_err = geom::flatten(&geom::pieces(&sq), 0.5).iter().map(|q| (q.p.len() - 100.0).abs()).fold(0.0, f64::max);
    // Curvature 0.3 on a 200 px square: corner arcs of radius 30, round (equal reach on both edges).
    let rr = rect_shape(0.0, 0.0, 200.0, 200.0, 0.3, 2.0, 0.0);
    let segs = geom::pieces(&rr);
    let corner_center = v(70.0, 70.0);
    let arc_err = segs.iter().filter(|s| matches!(s.piece, geom::Piece::Conic(..)))
        .flat_map(|s| (0..=50).map(move |k| s.piece.at(k as f64 / 50.0)))
        .filter(|p| p.x > 69.0 && p.y > 69.0)
        .map(|p| ((p - corner_center).len() - 30.0).abs())
        .fold(0.0, f64::max);
    let reach_wide = geom::corner_reach(0.3, 200.0, 100.0);
    out.insert("closed_curves".into(), json!({
        "ellipse_400x200_curv1_max_error_px": worst,
        "circle_200_curv1_max_radius_error_px": circle_err,
        "square_200_curv0.3_corner_is_circle_r30_max_error_px": arc_err,
        "rect_400x200_curv0.3_reach_on_long_and_short_edge_px": [round(reach_wide.0, 2), round(reach_wide.1, 2)],
        "pieces_per_rounded_rectangle": segs.len(),
    }));

    // 2. Open curves: smooth at curvature 1 (tangent continuous at every point), straight at 0.
    let pts = [v(0.0, 0.0), v(120.0, -60.0), v(260.0, 20.0), v(330.0, -90.0), v(480.0, -40.0)];
    let mut sh = Shape { pts: pts.iter().map(|p| pt(p.x, p.y, 2.0, 1.0)).collect(), closed: false, arrow: false };
    let segs = geom::pieces(&sh);
    let mut kink: f64 = 0.0;
    for w in segs.windows(2) {
        let (geom::Piece::Cubic(_, _, c2, d), geom::Piece::Cubic(a2, b2, _, _)) = (w[0].piece, w[1].piece) else { continue };
        let t_in = (d - c2).norm();
        let t_out = (b2 - a2).norm();
        kink = kink.max(t_in.dot(t_out).clamp(-1.0, 1.0).acos().to_degrees());
    }
    let smooth = geom::flatten(&segs, 1.0);
    let ymin = smooth.iter().map(|s| s.p.y).fold(f64::MAX, f64::min);
    let ymax = smooth.iter().map(|s| s.p.y).fold(f64::MIN, f64::max);
    for p in sh.pts.iter_mut() {
        p.curv = 0.0;
    }
    let straight = geom::flatten(&geom::pieces(&sh), 1.0);
    let mut off_chord: f64 = 0.0;
    for q in &straight {
        let d = pts.windows(2).map(|w| geom::dist_to_seg(q.p, w[0], w[1]).0).fold(f64::MAX, f64::min);
        off_chord = off_chord.max(d);
    }
    out.insert("open_curves".into(), json!({
        "curv1_max_tangent_kink_deg": round(kink, 4),
        "curv1_y_range_vs_points_y_range": [round(ymin, 1), round(ymax, 1), -90.0, 20.0],
        "curv0_max_distance_from_straight_segments_px": off_chord,
    }));

    // 3. A see-through stroke that crosses itself: one union path vs pieces drawn one by one.
    let mut surf = surfaces::raster_n32_premul((400, 300)).unwrap();
    let cross = Shape { pts: vec![pt(40.0, 40.0, 14.0, 0.0), pt(360.0, 260.0, 14.0, 0.0), pt(360.0, 40.0, 14.0, 0.0), pt(40.0, 260.0, 14.0, 0.0)], closed: false, arrow: false };
    render::ADAPTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
    let b = render::build(&cross);
    render::ADAPTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
    surf.canvas().clear(Color::TRANSPARENT);
    render::draw_built(surf.canvas(), &b, Color4f::new(1.0, 0.2, 0.2, 0.5), false);
    let alpha_at = |surf: &mut Surface, x: i32, y: i32| -> u8 {
        let pm = surf.peek_pixels().unwrap();
        let bytes = pm.bytes().unwrap();
        bytes[(y as usize * 400 + x as usize) * 4 + 3]
    };
    let (union_cross, union_plain) = (alpha_at(&mut surf, 200, 150), alpha_at(&mut surf, 100, 81));
    // The same, drawn piece by piece (each circle and quad on its own).
    surf.canvas().clear(Color::TRANSPARENT);
    let paint = render::paint(Color4f::new(1.0, 0.2, 0.2, 0.5));
    for s in &b.samples {
        surf.canvas().draw_circle((s.p.x as f32, s.p.y as f32), (s.w / 2.0) as f32, &paint);
    }
    let (pieces_cross, pieces_plain) = (alpha_at(&mut surf, 200, 150), alpha_at(&mut surf, 100, 81));
    out.insert("see_through_stroke_alpha".into(), json!({
        "union_path_at_crossing": union_cross, "union_path_elsewhere": union_plain,
        "piece_by_piece_at_crossing": pieces_cross, "piece_by_piece_elsewhere": pieces_plain,
        "expected": 128,
    }));

    // 4. Free-hand fitting: the plan's "a point every N px" vs corners + points where the curve strays.
    let mut fits = Map::new();
    let names = ["circle", "zigzag_5_corners", "spiral_3_turns", "signature_wave"];
    for (k, name) in names.iter().enumerate() {
        let raw = geom::hand(freehand_path(k, v(400.0, 300.0), 110.0), 1.4, 11 + k as u64);
        let t = Instant::now();
        let fit = geom::fit_freehand(&raw, 1.25, 55.0);
        let fit_ms = ms(t);
        let every = geom::fit_every(&raw, 20.0);
        fits.insert(name.to_string(), json!({
            "mouse_events": raw.len(),
            "fitted": {"points": fit.pts.len(), "corners": fit.corners, "max_dev_px": round(fit.max_dev_smoothed, 2), "mean_dev_px": round(fit.mean_dev_smoothed, 2), "max_dev_from_raw_px": round(fit.max_dev_raw, 2), "fit_ms": round(fit_ms, 2)},
            "every_20px": {"points": every.pts.len(), "max_dev_px": round(every.max_dev_smoothed, 2), "mean_dev_px": round(every.mean_dev_smoothed, 2)},
        }));
    }
    out.insert("freehand_fitting".into(), Value::Object(fits));

    // 5. Hit testing: nearest point and nearest place on a curve among 200 objects, no index.
    let mut r = Lcg(3);
    let mut sc = scene(1.0);
    sc.extend(scene(1.0).into_iter().map(|(mut s, c)| { for p in s.pts.iter_mut() { p.p = p.p + v(13.0, 7.0); } (s, c) }));
    sc.extend(scene(1.0).into_iter().take(80));
    let built: Vec<Built> = sc.iter().map(|(s, _)| render::build(s)).collect();
    let boxes: Vec<Rect> = built.iter().map(bounds).collect();
    let n_points: usize = sc.iter().map(|(s, _)| s.pts.len()).sum();
    let n_samples: usize = built.iter().map(|b| b.samples.len()).sum();
    let queries: Vec<V> = (0..1000).map(|_| v(r.next() * 1920.0, r.next() * 1080.0)).collect();
    let t = Instant::now();
    let mut found = 0usize;
    for q in &queries {
        let mut best = f64::MAX;
        for (i, (s, _)) in sc.iter().enumerate() {
            for p in &s.pts {
                best = best.min((p.p - *q).len());
            }
            let (d, _, _) = geom::nearest_on(&built[i].samples, *q, s.closed);
            best = best.min(d);
        }
        if best < 70.0 {
            found += 1;
        }
    }
    let brute_us = ms(t) * 1000.0 / queries.len() as f64;
    let t = Instant::now();
    for q in &queries {
        let mut best = f64::MAX;
        for (i, (s, _)) in sc.iter().enumerate() {
            let bx = boxes[i];
            if (q.x as f32) < bx.left - 70.0 || (q.x as f32) > bx.right + 70.0 || (q.y as f32) < bx.top - 70.0 || (q.y as f32) > bx.bottom + 70.0 {
                continue;
            }
            for p in &s.pts {
                best = best.min((p.p - *q).len());
            }
            let (d, _, _) = geom::nearest_on(&built[i].samples, *q, s.closed);
            best = best.min(d);
        }
        std::hint::black_box(best);
    }
    let boxed_us = ms(t) * 1000.0 / queries.len() as f64;
    out.insert("hit_testing".into(), json!({
        "objects": sc.len(), "points": n_points, "curve_samples": n_samples,
        "queries_within_70px_of_something_pct": round(found as f64 * 100.0 / queries.len() as f64, 1),
        "per_query_us_brute": round(brute_us, 1), "per_query_us_with_boxes": round(boxed_us, 1),
    }));

    // 6. How much of a full HD screen lies within 70 px (the plan's insert zone) or 24 px of a curve,
    // for drawings of 5 to 60 objects (rectangles, arrows and free-hand lines, mixed).
    let base = scene(1.0);
    let mixed: Vec<&(Shape, Color4f)> = (0..20).flat_map(|i| [&base[i], &base[20 + i], &base[40 + i]]).collect();
    let mut cover = Map::new();
    for n in [5usize, 10, 20, 60] {
        let built: Vec<(Built, bool)> = mixed[..n].iter().map(|(s, _)| (render::build(s), s.closed)).collect();
        let (mut in70, mut in24, mut total) = (0usize, 0usize, 0usize);
        for gy in (0..1080).step_by(12) {
            for gx in (0..1920).step_by(12) {
                let q = v(gx as f64, gy as f64);
                let d = built.iter().map(|(b, closed)| geom::nearest_on(&b.samples, q, *closed).0).fold(f64::MAX, f64::min);
                total += 1;
                in70 += (d <= 70.0) as usize;
                in24 += (d <= 24.0) as usize;
            }
        }
        cover.insert(format!("{n}_objects"), json!({"within_70px_pct": round(in70 as f64 * 100.0 / total as f64, 1), "within_24px_pct": round(in24 as f64 * 100.0 / total as f64, 1)}));
    }
    out.insert("insert_zone_coverage_full_hd".into(), Value::Object(cover));

    res.insert("geom".into(), Value::Object(out));
    pictures();
}

/// Pictures: the shapes of the plan, and how visible the default marks are on different backgrounds.
fn pictures() {
    let (w, h) = (1700, 1000);
    let mut surf = surfaces::raster_n32_premul((w, h)).unwrap();
    let c = surf.canvas();
    c.clear(Color::from_rgb(0x2b, 0x2b, 0x2b));
    let white = Color4f::new(1.0, 1.0, 1.0, 1.0);
    let grey = Color4f::new(0.75, 0.75, 0.75, 1.0);
    render::text(c, "Closed objects: 4 points outside the curve, curvature 0 / 0.25 / 0.5 / 0.75 / 1 (rectangle -> ellipse, square -> circle)", v(30.0, 34.0), 17.0, white);
    for (i, k) in [0.0, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
        let x = 150.0 + i as f64 * 290.0;
        let r = rect_shape(x, 135.0, 220.0, 130.0, *k, 2.0, 0.0);
        render::draw_built(c, &render::build(&r), white, false);
        for p in &r.pts {
            render::draw_point(c, p.p, PointState::Unselected, false, false);
        }
        render::text(c, &format!("{}-{} c={k}", if *k >= 1.0 { "ellipse" } else { "rectangle" }, i + 1), v(x - 60.0, 230.0), 14.0, grey);
        let s = rect_shape(x, 330.0, 130.0, 130.0, *k, 3.0, if i == 2 { 0.35 } else { 0.0 });
        render::draw_built(c, &render::build(&s), render::hsva(i as f32 * 60.0, 0.8, 0.8, 1.0), false);
        for (j, p) in s.pts.iter().enumerate() {
            let st = if j == 1 { PointState::Active } else { PointState::Selected };
            render::draw_point(c, p.p, st, false, false);
        }
        render::text(c, &format!("{}-{}{}", if *k >= 1.0 { "circle" } else { "square" }, i + 6, if i == 2 { " (rotated)" } else { "" }), v(x - 50.0, 425.0), 14.0, grey);
    }

    render::text(c, "Open objects: points on the curve", v(30.0, 480.0), 17.0, white);
    // A straight line (2 points), with the blue insert dot shown near its end.
    let line = Shape { pts: vec![pt(60.0, 560.0, 2.0, 1.0), pt(250.0, 640.0, 2.0, 1.0)], closed: false, arrow: false };
    render::draw_built(c, &render::build(&line), white, false);
    render::draw_point(c, line.pts[0].p, PointState::Unselected, true, false);
    render::draw_point(c, line.pts[1].p, PointState::Selected, true, false);
    render::draw_insert_dot(c, v(290.0, 660.0), false);
    render::text(c, "line: 2 points, insert dot past an end", v(40.0, 700.0), 14.0, grey);
    // An arrow, 3 points, the middle one moved off the line (the wheel's handle emulation).
    let ar = arrow_shape(&[v(330.0, 640.0), v(430.0, 540.0), v(560.0, 620.0)], 6.0);
    render::draw_built(c, &render::build(&ar), render::hsva(40.0, 0.8, 0.8, 1.0), false);
    for (j, p) in ar.pts.iter().enumerate() {
        render::draw_point(c, p.p, if j == 1 { PointState::Active } else { PointState::Unselected }, j != 1, false);
    }
    render::text(c, "arrow: 5 % / 80 % / 100 % (6 px)", v(330.0, 700.0), 14.0, grey);
    // A longer arrow with the curve's green insert dot.
    let ar2 = arrow_shape(&[v(600.0, 560.0), v(650.0, 650.0), v(760.0, 600.0), v(830.0, 660.0)], 3.0);
    let b2 = render::build(&ar2);
    render::draw_built(c, &b2, render::hsva(200.0, 0.8, 0.8, 1.0), false);
    let (_, si, st) = geom::nearest_on(&b2.samples, v(705.0, 640.0), false);
    let on = b2.samples[si].p.lerp(b2.samples[(si + 1).min(b2.samples.len() - 1)].p, st);
    render::draw_insert_dot(c, on, true);
    render::text(c, "arrow: 4 points, green dot on the curve", v(600.0, 700.0), 14.0, grey);
    // Free-hand: the mouse events (small red dots) and the fitted curve with its points.
    for (k, at, label) in [(0usize, v(980.0, 600.0), "free-hand circle"), (1, v(1130.0, 540.0), "free-hand zigzag")] {
        let raw = geom::hand(freehand_path(k, at, if k == 0 { 70.0 } else { 120.0 }), 1.3, 40 + k as u64);
        for p in &raw {
            c.draw_circle((p.x as f32, p.y as f32), 1.0, &render::paint(Color4f::new(1.0, 0.3, 0.3, 0.6)));
        }
        let fit = geom::fit_freehand(&raw, 1.25, 55.0);
        let sh = Shape { pts: fit.pts.clone(), closed: false, arrow: false };
        render::draw_built(c, &render::build(&sh), white, false);
        for p in &sh.pts {
            render::draw_point(c, p.p, PointState::Unselected, false, false);
        }
        render::text(c, &format!("{label}: {} mouse events -> {} points, {} corners", raw.len(), fit.pts.len(), fit.corners), v(at.x - 60.0, 700.0), 14.0, grey);
    }
    // The popup scroll bar, one value and "Various".
    render::draw_popup_bar(c, 1530.0, 560.0, &[0.4], 0.4);
    render::draw_popup_bar(c, 1620.0, 560.0, &[0.2, 0.45, 0.7], 0.45);
    render::text(c, "popup scroll bar", v(1500.0, 890.0), 14.0, grey);

    render::text(c, "Width per point (1 -> 30 -> 1 px), and a see-through stroke crossing itself (one union, no darker crossing)", v(30.0, 770.0), 17.0, white);
    let wide = Shape { pts: vec![pt(60.0, 900.0, 1.0, 1.0), pt(250.0, 820.0, 30.0, 1.0), pt(450.0, 930.0, 8.0, 1.0), pt(650.0, 850.0, 1.0, 1.0)], closed: false, arrow: false };
    render::draw_built(c, &render::build(&wide), render::hsva(120.0, 0.8, 0.8, 1.0), false);
    let cross = Shape { pts: vec![pt(760.0, 820.0, 14.0, 1.0), pt(1000.0, 960.0, 14.0, 1.0), pt(1000.0, 820.0, 14.0, 1.0), pt(760.0, 960.0, 14.0, 1.0)], closed: false, arrow: false };
    render::draw_built(c, &render::build(&cross), Color4f::new(1.0, 0.35, 0.35, 0.5), false);
    save_png(&mut surf, "shapes.png");

    // Visibility: the default white 2 px stroke and the grey points, on white, grey and dark.
    let (w, h) = (1500, 560);
    let mut surf = surfaces::raster_n32_premul((w, h)).unwrap();
    let c = surf.canvas();
    let bgs = [(Color::WHITE, "white page", Color4f::new(0.0, 0.0, 0.0, 1.0)), (Color::from_rgb(0xbd, 0xbd, 0xbd), "light grey UI", Color4f::new(0.0, 0.0, 0.0, 1.0)), (Color::from_rgb(0x3d, 0x3d, 0x3d), "Blender grey", Color4f::new(1.0, 1.0, 1.0, 1.0)), (Color::from_rgb(0x1e, 0x1e, 0x1e), "dark", Color4f::new(1.0, 1.0, 1.0, 1.0))];
    for (i, (bg, name, ink)) in bgs.iter().enumerate() {
        let x0 = i as f32 * 375.0;
        c.draw_rect(Rect::from_xywh(x0, 0.0, 375.0, h as f32), &render::paint(Color4f::from(*bg)));
        // Some "content" lines, as text on a page.
        for k in 0..12 {
            let y = 60.0 + k as f32 * 40.0;
            c.draw_rect(Rect::from_xywh(x0 + 20.0, y, 200.0 + ((k * 37) % 120) as f32, 6.0), &render::paint(Color4f::new(ink.r, ink.g, ink.b, 0.25)));
        }
        render::text(c, name, v(x0 as f64 + 20.0, 30.0), 16.0, *ink);
        for (row, halo) in [(0, false), (1, true)] {
            let y = 140.0 + row as f64 * 230.0;
            let r = rect_shape(x0 as f64 + 110.0, y, 150.0, 90.0, 0.25, 2.0, 0.0);
            render::draw_built(c, &render::build(&r), Color4f::new(1.0, 1.0, 1.0, 1.0), halo);
            let a = arrow_shape(&[v(x0 as f64 + 220.0, y + 60.0), v(x0 as f64 + 280.0, y - 10.0), v(x0 as f64 + 340.0, y - 40.0)], 2.0);
            render::draw_built(c, &render::build(&a), Color4f::new(1.0, 1.0, 1.0, 1.0), halo);
            render::draw_point(c, r.pts[0].p, PointState::Unselected, false, halo);
            render::draw_point(c, r.pts[1].p, PointState::Selected, false, halo);
            render::draw_point(c, r.pts[2].p, PointState::Active, false, halo);
            render::draw_point(c, a.pts[0].p, PointState::Unselected, true, halo);
            render::text(c, if halo { "with a thin dark edge" } else { "as the plan says (white, grey points)" }, v(x0 as f64 + 20.0, y + 95.0), 13.0, *ink);
        }
    }
    save_png(&mut surf, "visibility.png");
}

// ---------------------------------------------------------------- bench

fn test_bench(res: &mut Map<String, Value>) {
    let mut out = Map::new();
    for (label, scale, w, h, adaptive) in [("full_hd_every_pixel", 1.0, 1920, 1080, false), ("full_hd", 1.0, 1920, 1080, true), ("4k", 2.0, 3840, 2160, true)] {
        render::ADAPTIVE.store(adaptive, std::sync::atomic::Ordering::Relaxed);
        let sc = scene(scale);
        let mut surf = surfaces::raster_n32_premul((w, h)).unwrap();
        let samples: usize = sc.iter().map(|(s, _)| render::build(s).samples.len()).sum();
        // Skia's own stroker, one width per object (no taper): what Skia costs at its fastest.
        let lines: Vec<(skia_safe::Path, f32, Color4f)> = sc.iter().map(|(s, c)| (render::centerline(s), (s.pts.iter().map(|p| p.thick).sum::<f64>() / s.pts.len() as f64) as f32, *c)).collect();
        let mut stroker = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            let c = surf.canvas();
            c.clear(Color::TRANSPARENT);
            for (p, wdt, col) in &lines {
                let mut pa = render::paint(*col);
                pa.set_style(skia_safe::PaintStyle::Stroke);
                pa.set_stroke_width(*wdt);
                pa.set_stroke_cap(skia_safe::paint::Cap::Round);
                pa.set_stroke_join(skia_safe::paint::Join::Round);
                c.draw_path(p, &pa);
            }
            stroker.push(ms(t));
        }
        // A drag: everything else drawn once into a picture kept aside; each frame shows that picture,
        // then the moved object.
        let built0: Vec<(Built, Color4f)> = sc.iter().map(|(s, c)| (render::build(s), *c)).collect();
        let mut keep = surfaces::raster_n32_premul((w, h)).unwrap();
        keep.canvas().clear(Color::TRANSPARENT);
        draw_all(keep.canvas(), &built0[1..]);
        let kept = keep.image_snapshot();
        let mut drag = Vec::new();
        let mut moved = sc[0].0.clone();
        for _ in 0..15 {
            let t = Instant::now();
            for p in moved.pts.iter_mut() {
                p.p = p.p + v(3.0, 1.0);
            }
            let b = render::build(&moved);
            let c = surf.canvas();
            c.clear(Color::TRANSPARENT);
            c.draw_image(&kept, (0, 0), None);
            render::draw_built(c, &b, sc[0].1, false);
            drag.push(ms(t));
        }
        out.insert(format!("{label}_samples"), json!(samples));
        out.insert(format!("{label}_skia_stroker_one_width"), stats(&stroker));
        out.insert(format!("{label}_drag_kept_picture_plus_one"), stats(&drag));
        // Everything built again and drawn, each frame.
        let mut full = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            let built: Vec<(Built, Color4f)> = sc.iter().map(|(s, c)| (render::build(s), *c)).collect();
            let c = surf.canvas();
            c.clear(Color::TRANSPARENT);
            draw_all(c, &built);
            full.push(ms(t));
        }
        // Built once (paths kept), drawn each frame: what a drag of one object costs, plus rebuilding it.
        let built: Vec<(Built, Color4f)> = sc.iter().map(|(s, c)| (render::build(s), *c)).collect();
        let mut cached = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            let c = surf.canvas();
            c.clear(Color::TRANSPARENT);
            draw_all(c, &built);
            cached.push(ms(t));
        }
        let mut one = Vec::new();
        for (s, _) in sc.iter().take(60) {
            let t = Instant::now();
            std::hint::black_box(render::build(s));
            one.push(ms(t));
        }
        let mut clear = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            surf.canvas().clear(Color::TRANSPARENT);
            clear.push(ms(t));
        }
        if label == "full_hd" {
            save_png(&mut surf, "bench-scene-empty.png");
            let c = surf.canvas();
            c.clear(Color::from_rgb(0x2b, 0x2b, 0x2b));
            draw_all(c, &built);
            save_png(&mut surf, "bench-scene.png");
        }
        out.insert(label.into(), json!({
            "objects": sc.len(),
            "build_and_draw_all": stats(&full),
            "draw_all_cached": stats(&cached),
            "build_one_object": stats(&one),
            "clear_only": stats(&clear),
        }));
    }
    res.insert("bench".into(), Value::Object(out));
}

// ---------------------------------------------------------------- window

#[cfg(windows)]
fn read_png_bgra(path: &Path) -> Option<(i32, i32, Vec<u8>)> {
    let bytes = std::fs::read(path).ok()?;
    let img = skia_safe::images::deferred_from_encoded_data(skia_safe::Data::new_copy(&bytes), None)?;
    let (w, h) = (img.width(), img.height());
    let info = ImageInfo::new_n32_premul((w, h), None);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    img.read_pixels(&info, &mut buf, (w * 4) as usize, (0, 0), skia_safe::image::CachingHint::Allow).then_some((w, h, buf))
}

#[cfg(windows)]
fn fill_layer(layer: &mut win::Layer, rgba: [u8; 4]) {
    let (w, h) = (layer.w, layer.h);
    let info = ImageInfo::new_n32_premul((w, h), None);
    let mut s = surfaces::wrap_pixels(&info, layer.pixels(), None, None).unwrap();
    let a = rgba[3] as f32 / 255.0;
    // Premultiplied: the colour scaled by its alpha.
    s.canvas().clear(Color::from_argb(rgba[3], (rgba[0] as f32 * a) as u8, (rgba[1] as f32 * a) as u8, (rgba[2] as f32 * a) as u8));
}

#[cfg(windows)]
fn test_window(res: &mut Map<String, Value>) {
    let mut out = Map::new();
    let (sw, sh) = win::screen_size();
    out.insert("screen".into(), json!([sw, sh]));

    // 1. A full-screen see-through, click-through overlay: drawing + putting it on screen, per frame.
    {
        let sc = scene(sw as f64 / 1920.0);
        let mut built: Vec<(Built, Color4f)> = sc.iter().map(|(s, c)| (render::build(s), *c)).collect();
        let boxes: Vec<Rect> = built.iter().map(|(b, _)| bounds(b)).collect();
        let mut layer = win::Layer::new(0, 0, sw, sh, true, false).unwrap();
        let info = ImageInfo::new_n32_premul((sw, sh), None);
        {
            let mut s = surfaces::wrap_pixels(&info, layer.pixels(), None, None).unwrap();
            s.canvas().clear(Color::TRANSPARENT);
            draw_all(s.canvas(), &built);
        }
        layer.update(None);
        layer.show();
        win::sleep_pumping(150);
        let mut moved = sc[0].0.clone();
        let (mut draw_full, mut ulw_full, mut draw_dirty, mut ulw_dirty) = (vec![], vec![], vec![], vec![]);
        // Whole frame each time: one object follows a path (a drag), everything is drawn again.
        for f in 0..60 {
            let t = Instant::now();
            for p in moved.pts.iter_mut() {
                p.p = p.p + v(6.0, (f as f64 * 0.3).sin() * 4.0);
            }
            built[0].0 = render::build(&moved);
            {
                let mut s = surfaces::wrap_pixels(&info, layer.pixels(), None, None).unwrap();
                let c = s.canvas();
                c.clear(Color::TRANSPARENT);
                draw_all(c, &built);
            }
            draw_full.push(ms(t));
            let t = Instant::now();
            layer.update(None);
            ulw_full.push(ms(t));
            win::pump();
        }
        // Only the part that changed: drawn again within it, and only it handed over.
        let mut old = bounds(&built[0].0);
        for f in 0..60 {
            let t = Instant::now();
            for p in moved.pts.iter_mut() {
                p.p = p.p + v(-6.0, (f as f64 * 0.3).cos() * 4.0);
            }
            built[0].0 = render::build(&moved);
            let new = bounds(&built[0].0);
            let mut dirty = old;
            dirty.join(new);
            let ir = IRect::new(dirty.left.floor().max(0.0) as i32, dirty.top.floor().max(0.0) as i32, (dirty.right.ceil() as i32).min(sw), (dirty.bottom.ceil() as i32).min(sh));
            {
                let mut s = surfaces::wrap_pixels(&info, layer.pixels(), None, None).unwrap();
                let c = s.canvas();
                c.save();
                c.clip_irect(ir, None);
                c.clear(Color::TRANSPARENT);
                for (i, (b, col)) in built.iter().enumerate() {
                    let bx = if i == 0 { new } else { boxes[i] };
                    if bx.intersects(Rect::from(ir)) {
                        render::draw_built(c, b, *col, false);
                    }
                }
                c.restore();
            }
            draw_dirty.push(ms(t));
            let t = Instant::now();
            layer.update(Some([ir.left, ir.top, ir.right, ir.bottom]));
            ulw_dirty.push(ms(t));
            old = new;
            win::pump();
        }
        // Handing over alone, nothing drawn.
        let mut ulw_only = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            layer.update(None);
            ulw_only.push(ms(t));
        }
        let mut ulw_only_dirty = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            layer.update(Some([800, 400, 1100, 700]));
            ulw_only_dirty.push(ms(t));
        }
        drop(layer);
        let mut small = win::Layer::new(100, 100, 400, 400, true, false).unwrap();
        fill_layer(&mut small, [255, 255, 255, 0]);
        small.update(None);
        small.show();
        let mut ulw_small = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            small.update(None);
            ulw_small.push(ms(t));
        }
        drop(small);
        out.insert("overlay_frame".into(), json!({
            "objects": built.len(),
            "whole_frame_draw": stats(&draw_full), "whole_frame_update_layered_window": stats(&ulw_full),
            "dirty_part_draw": stats(&draw_dirty), "dirty_part_update_layered_window": stats(&ulw_dirty),
            "update_only_whole_screen": stats(&ulw_only), "update_only_300px_dirty": stats(&ulw_only_dirty),
            "update_only_400px_window": stats(&ulw_small),
        }));
    }

    // 2. In the screen recording? Window A (normal) and window B (hidden from capture).
    {
        let mut a = win::Layer::new(40, 40, 120, 120, true, false).unwrap();
        let mut b = win::Layer::new(200, 40, 120, 120, true, true).unwrap();
        fill_layer(&mut a, [255, 0, 255, 255]);
        fill_layer(&mut b, [0, 255, 255, 255]);
        a.update(None);
        b.update(None);
        a.show();
        b.show();
        win::sleep_pumping(300);
        let ffmpeg = r"F:\SOFTWARE\FFMPEG\bin\ffmpeg.exe";
        let mut cap = Map::new();
        for (name, args) in [
            ("ddagrab", vec!["-f", "lavfi", "-i", "ddagrab=output_idx=0:framerate=10:draw_mouse=0", "-vf", "hwdownload,format=bgra"]),
            ("gdigrab", vec!["-f", "gdigrab", "-framerate", "10", "-draw_mouse", "0", "-i", "desktop"]),
        ] {
            let png = results_dir().join(format!("capture-{name}.png"));
            let _ = std::fs::remove_file(&png);
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.args(["-hide_banner", "-loglevel", "error", "-y"]).args(&args).args(["-frames:v", "1"]).arg(&png);
            let child = cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn();
            let mut status = String::new();
            if let Ok(mut ch) = child {
                let t = Instant::now();
                loop {
                    win::pump();
                    if let Ok(Some(st)) = ch.try_wait() {
                        status = format!("{st}");
                        break;
                    }
                    if t.elapsed().as_secs() > 20 {
                        let _ = ch.kill();
                        status = "timeout".into();
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            let px = read_png_bgra(&png).map(|(w, _, buf)| {
                let at = |x: i32, y: i32| { let i = ((y * w + x) * 4) as usize; [buf[i + 2], buf[i + 1], buf[i], buf[i + 3]] };
                (at(100, 100), at(260, 100))
            });
            cap.insert(name.into(), match px {
                Some((pa, pb)) => json!({"status": status, "window_A_rgba": pa, "A_in_recording": pa[0] > 200 && pa[1] < 60 && pa[2] > 200,
                                         "window_B_hidden_from_capture_rgba": pb, "B_in_recording": pb[0] < 60 && pb[1] > 200 && pb[2] > 200}),
                None => json!({"status": status, "error": "no picture"}),
            });
        }
        out.insert("screen_capture".into(), Value::Object(cap));
    }

    // 3. A veil: alpha 1 of 255 (invisible) catches the mouse; alpha 0 lets it through.
    {
        let mut c = win::Layer::new(40, 220, 160, 160, false, false).unwrap();
        fill_layer(&mut c, [0, 0, 0, 1]);
        c.update(None);
        c.show();
        win::sleep_pumping(100);
        let with_veil = win::window_at(120, 300);
        let hit_with_veil = with_veil == c.hwnd;
        fill_layer(&mut c, [0, 0, 0, 0]);
        c.update(None);
        win::sleep_pumping(100);
        let without = win::window_at(120, 300);
        out.insert("veil_hit_test".into(), json!({
            "alpha_1_window_under_point_is_overlay": hit_with_veil,
            "alpha_0_window_under_point_is_overlay": without == c.hwnd,
            "alpha_0_window_under_point_class": win::class_of(without),
        }));
    }
    res.insert("window".into(), Value::Object(out));
}

// ---------------------------------------------------------------- input

#[cfg(windows)]
fn test_input(res: &mut Map<String, Value>) {
    use std::sync::atomic::Ordering::SeqCst;
    use win::*;
    let mut out = Map::new();
    let dir = results_dir();
    let ahk_exe = r"F:\SOFTWARE\AutoHotkey\AutoHotkey.exe";
    let script = dir.join("ahk-hook-test.ahk");
    let log = dir.join("ahk-hook-test.log");
    std::fs::write(&script, "#NoEnv\r\n#NoTrayIcon\r\n#SingleInstance Off\r\n#InstallKeybdHook\r\nSetBatchLines, -1\r\nout := A_Args[1]\r\nFileAppend, ready`n, %out%\r\nreturn\r\n\r\n; vk98: a key no keyboard has\r\n$vk98::FileAppend, fired`n, %out%\r\n").unwrap();
    let fired = || std::fs::read_to_string(&log).map(|s| s.matches("fired").count()).unwrap_or(0);
    let start_ahk = || -> std::process::Child {
        let _ = std::fs::remove_file(&log);
        let ch = std::process::Command::new(ahk_exe).arg(&script).arg(&log).spawn().expect("AutoHotkey");
        let t = Instant::now();
        while !std::fs::read_to_string(&log).map(|s| s.contains("ready")).unwrap_or(false) && t.elapsed().as_secs() < 8 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        ch
    };

    let raw = raw_input_thread();
    let hooks = hook_thread();
    std::thread::sleep(std::time::Duration::from_millis(300));
    hook_cmd(CMD_INSTALL_B); // the safety net, lowest of the test's hooks
    if !(hooks_set()[2] && hooks_set()[3]) {
        hook_cmd(CMD_REMOVE_ALL);
        res.insert("input".into(), json!({"error": "the bottom hooks could not be set; nothing was sent"}));
        return;
    }
    let mut ahk = start_ahk();
    hook_cmd(CMD_INSTALL_A); // "Drawdoo": set after AutoHotkey's, so called before it
    out.insert("hooks_set".into(), json!(hooks_set()));

    let snap = || [A_KEYS.load(SeqCst), B_KEYS.load(SeqCst), RAW_KEYS.load(SeqCst), A_MOUSE.load(SeqCst), B_MOUSE.load(SeqCst), RAW_MOUSE.load(SeqCst)];
    let mut phases = Vec::new();
    let mut key_phase = |name: &str, swallow: bool, fired_before: usize| -> Value {
        A_SWALLOW.store(swallow, SeqCst);
        let s0 = snap();
        let sent = tap(0x98);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let s1 = snap();
        json!({"phase": name, "drawdoo_swallows": swallow, "events_sent": sent,
               "drawdoo_hook_saw": s1[0] - s0[0], "autohotkey_hotkey_fired": fired() - fired_before,
               "reached_bottom_hook": s1[1] - s0[1], "raw_input_saw": s1[2] - s0[2]})
    };
    phases.push(key_phase("1: Drawdoo's hook set after AutoHotkey's, swallowing", true, fired()));
    phases.push(key_phase("2: Drawdoo's hook passing the key on", false, fired()));
    let _ = ahk.kill();
    let _ = ahk.wait();
    ahk = start_ahk(); // AutoHotkey reloaded: its hook is set again, now after Drawdoo's
    // Wait until its hotkey answers (its hook is set), then see who comes first.
    let mut alive = Value::Null;
    for _ in 0..10 {
        let p = key_phase("3a: after AutoHotkey reloaded, Drawdoo passing (is AutoHotkey's hook set yet?)", false, fired());
        let ok = p["autohotkey_hotkey_fired"].as_u64() == Some(1);
        alive = p;
        if ok {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    phases.push(alive);
    phases.push(key_phase("3b: after AutoHotkey reloaded, Drawdoo swallowing", true, fired()));
    hook_cmd(CMD_INSTALL_A); // Drawdoo sets its hooks again (as it would on each activation)
    phases.push(key_phase("4: Drawdoo's hook set again", true, fired()));
    for (name, swallow) in [("5: mouse (wheel, right click), Drawdoo swallowing", true), ("6: mouse, Drawdoo passing (bottom hook stops it)", false)] {
        A_SWALLOW.store(swallow, SeqCst);
        let s0 = snap();
        let sent = wheel_and_right_click();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let s1 = snap();
        phases.push(json!({"phase": name, "drawdoo_swallows": swallow, "events_sent": sent,
                           "drawdoo_hook_saw": s1[3] - s0[3], "reached_bottom_hook": s1[4] - s0[4], "raw_input_saw": s1[5] - s0[5]}));
    }
    // Control: vk97 let through every hook (no program does anything with it): does raw input see keys?
    A_SWALLOW.store(false, SeqCst);
    B_PASS_VK97.store(true, SeqCst);
    let s0 = snap();
    let sent = tap(0x97);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let s1 = snap();
    B_PASS_VK97.store(false, SeqCst);
    phases.push(json!({"phase": "7: control, vk97 swallowed by no hook", "events_sent": sent,
                       "drawdoo_hook_saw": s1[0] - s0[0], "reached_bottom_hook": s1[1] - s0[1], "raw_input_saw": s1[2] - s0[2]}));
    hook_cmd(CMD_REMOVE_ALL);
    let _ = ahk.kill();
    let _ = ahk.wait();
    hook_cmd(CMD_QUIT);
    let _ = hooks.join();
    post_quit_to(RAW_THREAD.load(SeqCst));
    let _ = raw.join();
    out.insert("phases".into(), Value::Array(phases));
    res.insert("input".into(), Value::Object(out));
}

// ---------------------------------------------------------------- text

#[cfg(windows)]
fn test_text(res: &mut Map<String, Value>) {
    let mut out = Map::new();
    for hkl in win::keyboard_layouts() {
        let lang = hkl & 0xFFFF;
        // Keys of the Brazilian ABNT2 layout: the acute (´) and tilde (~) dead keys, Ç; same keys on US.
        let seqs: Vec<(&str, Vec<(u16, bool)>)> = vec![
            ("´ then e", vec![(0xDB, false), (0x45, false)]),
            ("~ then a", vec![(0xDE, false), (0x41, false)]),
            ("shift+~ (^) then e", vec![(0xDE, true), (0x45, false)]),
            ("´ then space", vec![(0xDB, false), (0x20, false)]),
            ("the key right of L", vec![(0xBA, false)]),
            ("círculo", vec![(0x43, false), (0xDB, false), (0x49, false), (0x52, false), (0x43, false), (0x55, false), (0x4C, false), (0x4F, false)]),
        ];
        let mut m = Map::new();
        for (name, keys) in seqs {
            m.insert(name.into(), json!(win::type_keys(hkl, &keys)));
        }
        out.insert(format!("{:#010x} (language {:#06x})", hkl as u32, lang), Value::Object(m));
    }
    res.insert("text".into(), Value::Object(out));
}

fn main() {
    #[cfg(windows)]
    win::dpi_aware();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = args.is_empty();
    let want = |k: &str| all || args.iter().any(|a| a == k);
    let path = results_dir().join("results.json");
    let mut res: Map<String, Value> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let started = Instant::now();
    if want("geom") {
        test_geom(&mut res);
    }
    if want("bench") {
        test_bench(&mut res);
    }
    #[cfg(windows)]
    {
        if want("window") {
            test_window(&mut res);
        }
        if want("input") {
            test_input(&mut res);
        }
        if want("text") {
            test_text(&mut res);
        }
    }
    res.insert("ran".into(), json!({"args": args, "seconds": round(started.elapsed().as_secs_f64(), 2)}));
    let text = serde_json::to_string_pretty(&Value::Object(res)).unwrap();
    std::fs::write(&path, &text).unwrap();
    println!("{text}");
    let _: Option<Pt> = None;
    let _: Option<Sample> = None;
}
