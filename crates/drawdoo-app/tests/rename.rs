//! Drawdoos and their spaces get other names, from the list and from the board, whether they are open or not.

use draw_core::file::Open;
use serde_json::json;
use std::path::Path;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, run, until};

fn toast(q: &Quiet, part: &str) -> bool {
    q.shell.toasts.iter().any(|t| t.text.contains(part))
}

/// The row with this name, and in it "Rename", the new name, and Enter.
fn rename(q: &mut Quiet, was: &str, to: &str) {
    q.click(was);
    q.hot("F2");
    rest(q);
    q.hot("Ctrl+A");
    q.write(to);
    q.hot("Enter");
}

fn look(q: &Quiet, name: &str) {
    if let Ok(d) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{d}/{name}.png"));
    }
}

#[test]
fn renaming() {
    umodo_drawdoo::free::OFF.store(true, std::sync::atomic::Ordering::Relaxed);
    let w = World::with("drawdoo-rename", vec![umodo_drawdoo::app]);
    let all = w.home.join("your-stuff/Base/Drawdoos");
    let mut q = w.window("drawdoo", "explore", json!({"seek": "Table"}));
    q.size(1500.0, 950.0);
    until(&mut q, "all drawdoos are there", |q| q.says("Shot 1") && q.says("Harbor Lights"));
    let space = all.join("Harbor Lights");
    assert!(space.join("Shot 1.draw").exists());

    // The new name shows at once, in the list and on the disk.
    rename(&mut q, "Shot 1", "Lamp at night");
    until(&mut q, "the drawdoo has its name", |q| q.says("Lamp at night") && !q.says("Shot 1"));
    assert!(space.join("Lamp at night.draw").exists() && !space.join("Shot 1.draw").exists());

    // Names that can't be used, or not as they are, say why.
    rename(&mut q, "Lamp at night", "nul");
    until(&mut q, "why not", |q| toast(q, "Windows keeps the name"));
    assert!(space.join("Lamp at night.draw").exists() && q.says("Lamp at night"));
    rename(&mut q, "Lamp at night", "1/2 shots");
    until(&mut q, "what it is called instead", |q| q.says("1-2 shots") && toast(q, "can't have"));
    rename(&mut q, "1-2 shots", "Lamp at night");
    until(&mut q, "the name from before", |q| q.says("Lamp at night"));

    // Its space, from its menu. Everything else in it comes along.
    let there = std::fs::read_dir(&space).unwrap().count();
    q.right_click("Lamp at night");
    rest(&mut q);
    look(&q, "drawdoo-item-menu");
    q.click("Rename its space");
    rest(&mut q);
    look(&q, "drawdoo-rename-space");
    q.hot("Ctrl+A");
    q.write("Harbor Nights");
    q.hot("Enter");
    until(&mut q, "the space has its name", |q| q.says("Harbor Nights") && !q.says("Harbor Lights"));
    let space = all.join("Harbor Nights");
    assert!(!all.join("Harbor Lights").exists() && std::fs::read_dir(&space).unwrap().count() == there);

    // One that is open goes on under its new name: what is drawn from then on is in the same file.
    let objects = |p: &Path| Open::load(p).ok().map_or(0, |d| d.1.objects.len());
    let p = space.join("Lamp at night.draw");
    let was = objects(&p);
    let mut b = w.window("drawdoo", "board", json!({ "path": p }));
    until(&mut b, "a board with it", |q| q.says("Free hand") && q.says("Lamp at night"));
    b.click("Harbor Nights");
    rest(&mut b);
    look(&b, "drawdoo-space-menu");
    b.click("Rename the drawdoo");
    rest(&mut b);
    b.hot("Ctrl+A");
    b.write("Lamp by day");
    b.hot("Enter");
    until(&mut b, "the board says so", |q| q.says("Lamp by day"));
    assert!(space.join("Lamp by day.draw").exists() && !p.exists());
    look(&b, "drawdoo-board-renamed");
    let p = space.join("Lamp by day.draw");
    run(&mut b, "drawdoo", "select-none", json!({}));
    b.drag((300.0, 800.0), (450.0, 810.0));
    b.click_at(540.0, 830.0);
    until(&mut b, "a line more, in the same file", |_| objects(&p) == was + 1);
    let mut all: Vec<String> = std::fs::read_dir(&space).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into()).filter(|n: &String| n.ends_with(".draw")).collect();
    all.sort();
    assert_eq!(all, ["Lamp by day.draw", "Shot 2.draw"]);

    // After a new start, all of it is still there.
    let mut q = w.window("drawdoo", "explore", json!({"seek": "Table"}));
    until(&mut q, "the names of before", |q| q.says("Lamp by day") && q.says("Harbor Nights") && !q.says("Shot 1") && !q.says("Harbor Lights"));
}
