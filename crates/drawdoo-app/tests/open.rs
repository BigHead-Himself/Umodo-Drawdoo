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
    q.at(750.0, 600.0);
    q.wheel(-500.0);
    until(&mut q, "the third of them too", |q| q.says("Three ideas"));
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

#[test]
fn the_window_for_recordings() {
    umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    let w = World::with("drawdoo-recordings", vec![umodo_drawdoo::app]);
    let mut q = w.window("drawdoo", "explore", json!({}));
    run(&mut q, "drawdoo", "recordings", json!({}));
    until(&mut q, "it is open", |q| q.shell.windows.iter().any(|w| w.popup));
    let id = q.shell.windows.iter().find(|w| w.popup).unwrap().id;
    let size = q.shell.sizes[&id];
    q.win = id;
    q.size(size.x, size.y);
    rest(&mut q);
    // As it opens, all of it is there, with nothing around it that is much too large.
    let ends = |q: &umodo_shell::quiet::Quiet| {
        let of = |s: &str| q.need(s);
        (of("Record Drawdoo"), of("windows"), of("The magnifier shows"))
    };
    let (record, windows, magnifier) = ends(&q);
    assert!(record.min.y > 36.0 && windows.max.x < size.x - 20.0 && windows.max.x > size.x - 60.0, "{windows:?} in {size:?}");
    assert!(magnifier.max.y < size.y - 12.0 && magnifier.max.y > size.y - 60.0, "{magnifier:?} in {size:?}");
    // As small as it gets, its title ends before its buttons.
    q.size(220.0, 120.0);
    rest(&mut q);
    let title = q.stage.texts.iter().filter(|t| t.1.max.y < 32.0 && t.0.starts_with("Re")).map(|t| t.1).next().expect("the title");
    assert!(title.max.x <= 220.0 - 132.0, "{title:?}");
}
