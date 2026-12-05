//! Research (2026-12-04): can every Drawdoo shape be handed to draw-core as anchors with explicit handles?
//! Reads drawdoos (copies), converts each object (`canon::shapes`), measures how far the canonical curve strays
//! from Drawdoo's own (both flattened finely), checks that Drawdoo gets its model back (`canon::restore`), times
//! the conversion, and writes each drawdoo as a canonical drawing (JSON) for the core's tests.
//!
//! cargo run --release --example canon_check -- <drawdoos folder> <output folder>

use draw_core::shape::{Drawing, Shape};
use drawdoo_edit::canon;
use drawdoo_edit::geom::{self, Sample};
use drawdoo_edit::model::{Object, ObjectExt};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "json") && p.file_name().is_some_and(|n| n != "idex.json") {
                out.push(p);
            }
        }
    }
}

/// Drawdoo's own curve, finely flattened (and cut where its arrow head starts).
fn drawdoo_polyline(o: &Object) -> Vec<[f64; 2]> {
    let g = o.gpts();
    let mut s: Vec<Sample> = geom::samples(&g, o.closed, 0.02);
    if o.arrow && !o.is_closed_shape() && s.len() > 2 {
        let thick = o.points.last().map(|p| p.thickness).unwrap_or(2.0);
        let _ = geom::arrow_head(&mut s, thick, 1.0);
    }
    s.iter().map(|x| [x.p.x, x.p.y]).collect()
}

fn hausdorff(a: &[[f64; 2]], a_closed: bool, b: &[[f64; 2]], b_closed: bool) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut d: f64 = 0.0;
    for p in a {
        d = d.max(draw_core::curve::nearest(b, b_closed, *p).0);
    }
    for p in b {
        d = d.max(draw_core::curve::nearest(a, a_closed, *p).0);
    }
    d
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = PathBuf::from(args.get(1).expect("drawdoos folder"));
    let dst = PathBuf::from(args.get(2).expect("output folder"));
    std::fs::create_dir_all(&dst).ok();
    let mut list = Vec::new();
    files(&src, &mut list);
    list.sort();
    let (mut objects, mut points, mut anchors, mut over_05, mut over_01, mut restored, mut translucent, mut pictures, mut arrows) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut worst: Vec<(f64, String)> = Vec::new();
    let mut all_d: Vec<f64> = Vec::new();
    let (mut conv_us, mut bytes_dd, mut bytes_canon, mut bytes_canon_ext) = (0f64, 0usize, 0usize, 0usize);
    let mut per_file = String::new();
    for f in &list {
        let Ok(doc) = draw_core::file::read(f) else {
            writeln!(per_file, "- {}: not read", f.display()).ok();
            continue;
        };
        bytes_dd += serde_json::to_vec(&doc.objects).map(|v| v.len()).unwrap_or(0);
        let mut drawing = Drawing::default();
        let mut drawing_ext = Drawing::default();
        let t = Instant::now();
        let mut shapes_of: Vec<(Object, Vec<Shape>)> = Vec::new();
        for o in &doc.objects {
            let tex = o.picture.as_ref().map(|p| {
                drawing.textures.push(p.file.clone());
                (drawing.textures.len() - 1) as u32
            });
            let ss = canon::shapes(o, 1.0, true, tex);
            shapes_of.push((o.clone(), ss));
        }
        conv_us += t.elapsed().as_secs_f64() * 1e6;
        for (o, ss) in &shapes_of {
            objects += 1;
            points += o.points.len();
            anchors += ss.iter().map(|s| s.anchors.len()).sum::<usize>();
            if o.color[3] < 99.9 {
                translucent += 1;
            }
            if o.picture.is_some() {
                pictures += 1;
            }
            if o.arrow && !o.is_closed_shape() {
                arrows += 1;
            }
            if canon::restore(&ss[0]).as_ref() == Some(o) {
                restored += 1;
            } else if std::env::var("WHY").is_ok() {
                eprintln!("not restored {}: {}", o.name, why_not_restored(o, &ss[0]));
            }
            if o.points.len() >= 2 {
                let a = drawdoo_polyline(o);
                let b = draw_core::curve::flatten(&ss[0], 0.02, 0.0, &|_| false).points();
                let d = hausdorff(&a, o.is_closed_shape(), &b, ss[0].is_closed());
                all_d.push(d);
                if d > 0.5 {
                    over_05 += 1;
                }
                if d > 0.1 {
                    over_01 += 1;
                }
                worst.push((d, format!("{} / {} ({:?}, {} points)", f.file_name().unwrap().to_string_lossy(), o.name, o.kind, o.points.len())));
            }
            for s in ss {
                let mut plain = s.clone();
                plain.ext.clear();
                drawing.shapes.push(plain);
                drawing_ext.shapes.push(s.clone());
            }
        }
        drawing_ext.textures = drawing.textures.clone();
        let j = serde_json::to_vec(&drawing).unwrap();
        let je = serde_json::to_vec(&drawing_ext).unwrap();
        bytes_canon += j.len();
        bytes_canon_ext += je.len();
        let name = f.file_stem().unwrap().to_string_lossy().to_string();
        std::fs::write(dst.join(format!("{name}.canon.json")), &j).ok();
        std::fs::write(dst.join(format!("{name}.canon-ext.json")), &je).ok();
        writeln!(per_file, "- {}: {} objects, {} shapes", name, doc.objects.len(), drawing.shapes.len()).ok();
    }
    all_d.sort_by(|a, b| a.partial_cmp(b).unwrap());
    worst.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let pct = |p: f64| all_d.get(((all_d.len() as f64 - 1.0) * p) as usize).copied().unwrap_or(0.0);
    let mut md = String::new();
    writeln!(md, "# Drawdoo's shapes as anchors with handles ({} drawdoos, copies)\n", list.len()).ok();
    writeln!(md, "- Objects: {objects} ({points} points; {translucent} see-through, {pictures} pictures, {arrows} arrows); canonical anchors: {anchors}").ok();
    writeln!(md, "- Distance between Drawdoo's curve and the canonical one (both flattened to 0.02 px), per object with 2+ points: median {:.4} px, 99th percentile {:.4} px, largest {:.4} px; over 0.1 px: {over_01}, over 0.5 px: {over_05}", pct(0.5), pct(0.99), all_d.last().copied().unwrap_or(0.0)).ok();
    writeln!(md, "- Drawdoo's model given back by `canon::restore` (anchors unchanged): {restored} of {objects}").ok();
    writeln!(md, "- Conversion: {:.0} us for all, {:.1} us per object", conv_us, conv_us / objects.max(1) as f64).ok();
    writeln!(md, "- JSON: Drawdoo's objects {} kB; canonical shapes {} kB; with Drawdoo's model kept in ext {} kB", bytes_dd / 1024, bytes_canon / 1024, bytes_canon_ext / 1024).ok();
    writeln!(md, "\nLargest distances:\n").ok();
    for (d, w) in worst.iter().take(8) {
        writeln!(md, "- {:.4} px: {}", d, w).ok();
    }
    writeln!(md, "\nFiles:\n\n{per_file}").ok();
    std::fs::write(dst.join("canon-check.md"), &md).ok();
    print!("{md}");
}

#[allow(dead_code)]
pub fn why_not_restored(o: &Object, s: &Shape) -> String {
    let d = s.ext.get("drawdoo").unwrap();
    let back: Result<Object, _> = serde_json::from_value(d.get("object").unwrap().clone());
    match back {
        Err(e) => format!("deserialize: {e}"),
        Ok(b) => {
            let a = serde_json::to_string(o).unwrap();
            let c = serde_json::to_string(&b).unwrap();
            let i = a.bytes().zip(c.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(c.len()));
            format!("differs at {i}: {} | {}", &a[i.saturating_sub(40)..(i + 40).min(a.len())], &c[i.saturating_sub(40)..(i + 40).min(c.len())])
        }
    }
}
