//! A drawdoo from its first line to its file, with the panels beside it.

use draw_core::file::Open;
use draw_core::model::Doc;
use serde_json::json;
use std::path::{Path, PathBuf};
use umodo_try::{World, rest, run, until};

fn doc(p: &Path) -> Option<Doc> {
    Open::load(p).ok().map(|d| d.1)
}

#[test]
fn a_drawdoo() {
    umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    let w = World::with("drawdoo", vec![umodo_drawdoo::app]);
    let all = w.home.join("your-stuff/Base/Drawdoos");
    let mut q = w.window("drawdoo", "explore", json!({}));
    q.size(1500.0, 950.0);
    until(&mut q, "all drawdoos are there", |q| q.says("Shot 1") && q.says("Three ideas") && q.says("How the week goes"));

    run(&mut q, "drawdoo", "new", json!({}));
    until(&mut q, "a board is there", |q| q.says("Free hand"));
    let p: PathBuf = all.join("space-00002/drawdoo-00001.draw");
    assert!(!p.exists(), "nothing is written before something is drawn");

    // A line goes on when the button is let go, and ends with a click.
    q.drag((600.0, 500.0), (800.0, 520.0));
    q.at(900.0, 600.0);
    assert!(w.held("drawdoo:").contains(&"drawdoo:drawing".to_string()) && q.says("Give up"));
    q.click_at(900.0, 600.0);
    rest(&mut q);
    assert!(!q.says("Give up"));
    until(&mut q, "it is in its file", |_| doc(&p).is_some_and(|d| d.objects.len() == 1));
    let line = doc(&p).unwrap().objects.remove(0);
    let (a, b) = (&line.points[0], &line.points[1]);
    assert_eq!((line.points.len(), (b.x - a.x).round(), (b.y - a.y).round()), (2, 300.0, 100.0));

    // All that is selected gets thicker by its number.
    q.hot("Ctrl+A");
    rest(&mut q);
    assert!(w.held("drawdoo:").contains(&"drawdoo:selected/2".to_string()), "{:?}", w.held("drawdoo:"));
    let t = q.need("Thickness");
    let thick = |p: &Path| doc(p).map_or(0.0, |d| d.objects[0].points[0].thickness);
    let before = thick(&p);
    q.drag((t.max.x + 34.0, t.center().y), (t.max.x + 62.0, t.center().y));
    until(&mut q, "the line is thicker", |_| thick(&p) > before + 4.0);
    // That was one step, however long the slider was dragged.
    q.at(700.0, 400.0);
    q.hot("Ctrl+Z");
    until(&mut q, "it is as thin as before", |_| thick(&p) == before);

    // Q draws by hand, as far as the pointer goes. A click ends it.
    q.at(500.0, 300.0);
    q.hot("Q");
    for i in 0..60 {
        let i = i as f32;
        q.at(500.0 + i * 6.0, 300.0 + (i / 6.0).sin() * 40.0);
        q.frame();
    }
    q.click_at(860.0, 300.0);
    until(&mut q, "there is a second object", |_| doc(&p).is_some_and(|d| d.objects.len() == 2 && d.objects[1].points.len() > 4));

    // It gets a name.
    q.hot("F2");
    rest(&mut q);
    q.write("Wave");
    q.hot("Enter");
    until(&mut q, "it has its name", |_| doc(&p).is_some_and(|d| d.objects[1].name == "Wave"));

    // Sections that wait until they are needed.
    run(&mut q, "drawdoo", "new-objects", json!({}));
    until(&mut q, "it is there", |q| q.says("As the one before, of any kind"));
    q.shell.section(q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap(), "objects", Some(true));
    until(&mut q, "all objects are listed", |q| q.says("Wave"));

    // The list knows it too.
    let q2 = &mut w.window("drawdoo", "explore", json!({"seek": "Table"}));
    until(q2, "it is among the others", |q| q.says("drawdoo-00001") && q.says("space-00002"));
}
