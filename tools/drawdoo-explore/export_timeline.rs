//! Exploration (2026-12-01): a drawdoo's objects in their final form, with when each appeared and was last
//! edited (from its operations log), as JSON for an animation renderer.
use drawdoo_core::editor::make_geo;
use drawdoo_core::model::Doc;
use drawdoo_core::ops::Op;
use serde_json::json;
fn main() {
    let path = std::env::args().nth(1).expect("a drawdoo .json");
    let doc: Doc = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let ops_path = path.trim_end_matches(".json").to_string() + ".ops.jsonl";
    let ops: Vec<Op> = std::fs::read_to_string(&ops_path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let mut out = Vec::new();
    for o in &doc.objects {
        let touching: Vec<&Op> = ops.iter().filter(|op| op.action != "targets" && op.changes.iter().any(|c| c.id == o.id)).collect();
        let first = touching.iter().map(|op| op.t).min().unwrap_or(o.created);
        let last = touching.iter().map(|op| op.t).max().unwrap_or(o.modified);
        let g = make_geo(o, 1.0);
        let samples: Vec<[f64; 3]> = g.shaft.iter().map(|s| [s.p.x, s.p.y, s.w]).collect();
        let head: Option<Vec<[f64; 2]>> = g.head.map(|h| h.outline().iter().map(|p| [p.x, p.y]).collect());
        out.push(json!({"id": o.id, "name": o.name, "kind": o.kind, "closed": o.is_closed_shape(), "color": o.color,
            "first": first, "last": last, "edits": touching.len(), "samples": samples, "head": head}));
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}
