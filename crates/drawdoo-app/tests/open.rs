//! Drawdoos that are there already: they are opened, looked at from near and far, and what the pointer is on is known everywhere.

use serde_json::json;
use umodo_try::{World, rest, run, until};

#[test]
fn opening() {
    umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    let w = World::with("drawdoo-open", vec![umodo_drawdoo::app]);
    let mut q = w.window("drawdoo", "explore", json!({"seek": "By Space"}));
    q.size(1500.0, 950.0);
    until(&mut q, "they are grouped", |q| q.says("Harbor Lights") && q.says("Kiln & Co"));
    q.double_click("Three ideas");
    until(&mut q, "it is open", |q| q.says("Free hand") && q.says("Also works in one color"));
    let percent = |q: &umodo_shell::quiet::Quiet| q.stage.texts.iter().find_map(|t| t.0.strip_suffix(" %").and_then(|n| n.parse::<f64>().ok())).unwrap();
    let was = percent(&q);
    q.at(700.0, 500.0);
    q.wheel(3.0);
    rest(&mut q);
    assert!(percent(&q) > was, "{was} {}", percent(&q));
    run(&mut q, "drawdoo", "zoom-one", json!({}));
    until(&mut q, "its actual size", |q| q.says("100 %"));
    run(&mut q, "drawdoo", "select-all", json!({}));
    until(&mut q, "all is selected", |_| w.held("drawdoo:selected/").iter().any(|c| c != "drawdoo:selected/0"));
    assert!(w.held("drawdoo:mode").contains(&"drawdoo:mode/board".to_string()));
    run(&mut q, "drawdoo", "select-none", json!({}));
    until(&mut q, "nothing is", |_| w.held("drawdoo:selected").is_empty());
    // A command of the panel, and its place in the menu of all commands.
    run(&mut q, "drawdoo", "names", json!({}));
    until(&mut q, "names are on the board", |q| q.says("Seed") && q.says("Leaf"));
}
