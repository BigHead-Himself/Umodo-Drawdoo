//! Round 2 of the point-on-curve branch: curvature or roundness, handles and ticks, sticky bars, mirror,
//! paste in place, comments (`crates/drawdoo/POINT_ON_CURVE.md`).

use drawdoo_edit::editor::{Btn, Config, CursorShape, Editor, Input, Ui, vk};
use drawdoo_edit::geom::{self, v};
use drawdoo_edit::model::{Doc, ObjectExt, PointExt, Space};

fn ed() -> Editor {
    let doc = Doc::new("drawdoo-00001".into(), 0, Space::default());
    let mut e = Editor::new(doc, Vec::new(), Config::default());
    e.now = 1_000_000;
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e
}

fn mv(e: &mut Editor, x: f64, y: f64) {
    e.now += 4;
    e.input(Input::Move { x, y });
}

fn key(e: &mut Editor, k: u16, down: bool) {
    e.now += 4;
    e.input(Input::Key { vk: k, down });
}

fn tap(e: &mut Editor, k: u16) {
    key(e, k, true);
    key(e, k, false);
}

fn btn(e: &mut Editor, b: Btn, down: bool) {
    e.now += 4;
    e.input(Input::Button { b, down });
}

fn click(e: &mut Editor, b: Btn) {
    btn(e, b, true);
    btn(e, b, false);
}

fn wheel(e: &mut Editor, n: f64) {
    e.now += 4;
    e.input(Input::Wheel { notches: n });
}

fn end_creating(e: &mut Editor) {
    if e.creating() {
        click(e, Btn::L);
    }
}

fn select_all(e: &mut Editor) {
    key(e, vk::CTRL, true);
    tap(e, vk::A);
    key(e, vk::CTRL, false);
}

/// A rectangle 400..600 x 440..560 (D from its centre), its corners rounded by `notches` of the wheel.
fn rect(e: &mut Editor, notches: f64) {
    mv(e, 500.0, 500.0);
    key(e, vk::D, true);
    mv(e, 600.0, 560.0);
    if notches != 0.0 {
        wheel(e, notches);
    }
    key(e, vk::D, false);
    end_creating(e);
}

/// A line 100,300 .. 500,300 through a middle point, bent by the wheel (smooth middle point).
fn bent_line(e: &mut Editor) {
    mv(e, 100.0, 300.0);
    btn(e, Btn::L, true);
    mv(e, 300.0, 300.0);
    mv(e, 500.0, 300.0);
    wheel(e, 6.0);
    btn(e, Btn::L, false);
    end_creating(e);
}

#[test]
fn rectangles_start_sharp_so_the_wheel_rounds_them_and_curvature_and_roundness_exclude_each_other() {
    let mut e = ed();
    rect(&mut e, 3.0);
    let o = &e.doc.objects[0];
    assert!(o.points.iter().all(|p| p.curvature == 0.0 && p.round[0] > 0.0), "{:?}", o.points);
    // 1 held, the wheel turned while a point is pressed: its curvature, and its roundness goes.
    let p0 = e.doc.objects[0].points[0].p();
    select_all(&mut e);
    mv(&mut e, p0.x, p0.y);
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::K1, true);
    wheel(&mut e, 2.0);
    key(&mut e, vk::K1, false);
    btn(&mut e, Btn::L, false);
    let o = &e.doc.objects[0];
    assert!(o.points.iter().all(|p| p.round == [0.0; 2] && (p.curvature - 0.2).abs() < 1e-9), "{:?}", o.points);
    // And roundness back: the curvature goes to 0.
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::K2, true);
    wheel(&mut e, 3.0);
    key(&mut e, vk::K2, false);
    btn(&mut e, Btn::L, false);
    let o = &e.doc.objects[0];
    assert!(o.points.iter().all(|p| p.round[0] > 0.0 && p.curvature == 0.0), "{:?}", o.points);
}

#[test]
fn the_curvature_stops_at_zero_on_its_way_across_and_tiny_values_are_zero() {
    use drawdoo_edit::model::{snap_curvature, step_curvature};
    assert_eq!(step_curvature(0.05, -0.1), 0.0);
    assert_eq!(step_curvature(0.0, -0.1), -0.1);
    assert_eq!(step_curvature(-0.03, 0.1), 0.0);
    // What a wheel's small steps leave near 0 (the heythere drawdoo's rectangle-5: 0.0033, shown 0.00).
    assert_eq!(snap_curvature(0.0033333333333334103), 0.0);
    assert_eq!(snap_curvature(1.7), 1.0);
}

#[test]
fn changing_the_curvature_of_hand_set_handles_makes_them_automatic() {
    let mut e = ed();
    bent_line(&mut e);
    let mid = e.doc.objects[0].points[1].p();
    // LAlt and the wheel on the pressed middle point: its incoming side only (set by hand).
    mv(&mut e, mid.x, mid.y);
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::LALT, true);
    wheel(&mut e, -3.0);
    key(&mut e, vk::LALT, false);
    btn(&mut e, Btn::L, false);
    let h = e.doc.objects[0].points[1].handles.expect("set by hand");
    assert!(h.len[0] < h.len[1] - 0.2, "LAlt: the incoming side {h:?}");
    // LWin and the wheel: the outgoing side.
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::LWIN, true);
    wheel(&mut e, -3.0);
    key(&mut e, vk::LWIN, false);
    btn(&mut e, Btn::L, false);
    let h2 = e.doc.objects[0].points[1].handles.unwrap();
    assert!((h2.len[0] - h.len[0]).abs() < 1e-9 && h2.len[1] < h.len[1] - 0.2, "LWin: the outgoing side {h2:?}");
    // The wheel alone: the curvature, the handles automatic again.
    btn(&mut e, Btn::L, true);
    wheel(&mut e, 1.0);
    btn(&mut e, Btn::L, false);
    assert!(e.doc.objects[0].points[1].handles.is_none());
}

#[test]
fn an_inserted_point_keeps_the_handles_one_sided_wheel_gave_it_while_it_moves_on() {
    let mut e = ed();
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 300.0, 300.0);
    mv(&mut e, 500.0, 300.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    // The green dot on the line: insert, drag, LAlt and the wheel, drag on.
    mv(&mut e, 300.0, 310.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 300.0, 330.0);
    mv(&mut e, 300.0, 350.0);
    key(&mut e, vk::LALT, true);
    wheel(&mut e, 4.0);
    key(&mut e, vk::LALT, false);
    let h = e.doc.objects[0].points[1].handles.expect("one side set by hand");
    mv(&mut e, 310.0, 360.0);
    mv(&mut e, 320.0, 370.0);
    let h2 = e.doc.objects[0].points[1].handles.expect("still set by hand after moving");
    assert_eq!(h, h2);
    btn(&mut e, Btn::L, false);
    assert!(e.doc.objects[0].points[1].handles.is_some());
}

#[test]
fn toasts_show_six_to_twelve_seconds_and_a_key_after_six_hides_them() {
    let mut e = ed();
    e.toast("hello", 900);
    e.now += 2000;
    mv(&mut e, 10.0, 10.0);
    tap(&mut e, vk::SHIFT);
    assert!(e.toast.is_some(), "a key before 6 s: still shown");
    e.now += 5000;
    mv(&mut e, 20.0, 20.0);
    assert!(e.toast.is_some(), "moves do not hide it");
    key(&mut e, vk::SHIFT, true);
    assert!(e.toast.is_none(), "a key after 6 s hides it");
    key(&mut e, vk::SHIFT, false);
    e.toast("again", 900);
    e.now += 12_500;
    mv(&mut e, 30.0, 30.0);
    assert!(e.toast.is_none(), "gone after 12 s");
}

#[test]
fn sharp_points_show_handle_stubs_and_hovering_a_grip_hides_the_pointer_and_dots() {
    let mut e = ed();
    rect(&mut e, -2.0);
    // Sharp corners (curvature 0, no roundness): LWin shows stubs to pull the handles out.
    mv(&mut e, 410.0, 450.0);
    tap(&mut e, vk::LWIN);
    let g = e.grips();
    let corner = v(400.0, 440.0);
    let stubs: Vec<_> = g.handles.iter().filter(|h| h.0.dist(corner) < 0.5).collect();
    assert_eq!(stubs.len(), 2, "{:?}", g.handles);
    // On a stub's tip: no pointer, no dot, it grows.
    let tip = stubs[0].1;
    mv(&mut e, tip.x, tip.y);
    assert_eq!(e.cursor_shape(), CursorShape::Hidden);
    assert!(e.hint.is_none());
    assert!(e.grips().handles.iter().any(|h| h.4), "hovered");
    // Pulled out: a handle with a length.
    btn(&mut e, Btn::L, true);
    mv(&mut e, tip.x + 20.0, tip.y + 10.0);
    mv(&mut e, tip.x + 40.0, tip.y + 20.0);
    btn(&mut e, Btn::L, false);
    assert!(e.doc.objects[0].points[0].handles.is_some());
    // LWin again: hidden, none stays (not the one just dragged either).
    mv(&mut e, 410.0, 450.0);
    tap(&mut e, vk::LWIN);
    assert!(e.grips().handles.is_empty());
}

#[test]
fn shift_drags_a_tick_free_and_ctrl_even_with_its_pair() {
    let mut e = ed();
    rect(&mut e, 3.0);
    // Point 0 (400, 440) rounded 27 px both ways, even. Shift and a drag of its top tick: that side alone.
    mv(&mut e, 427.0, 440.0);
    key(&mut e, vk::SHIFT, true);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 440.0, 441.0);
    mv(&mut e, 450.0, 441.0);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::SHIFT, false);
    let p = &e.doc.objects[0].points[0];
    assert!(!p.even && (p.round[1] - 50.0).abs() < 1e-6 && (p.round[0] - 27.0).abs() < 1e-6, "{:?} {}", p.round, p.even);
    // Ctrl pressed after the press: even again, both sides as this one.
    mv(&mut e, 450.0, 440.0);
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::CTRL, true);
    mv(&mut e, 445.0, 441.0);
    mv(&mut e, 440.0, 441.0);
    key(&mut e, vk::CTRL, false);
    btn(&mut e, Btn::L, false);
    let p = &e.doc.objects[0].points[0];
    assert!(p.even && (p.round[0] - 40.0).abs() < 1e-6 && (p.round[1] - 40.0).abs() < 1e-6, "{:?} {}", p.round, p.even);
}

#[test]
fn tab_y_swaps_the_selection_within_the_objects_with_a_selected_point() {
    let mut e = ed();
    rect(&mut e, 0.0);
    mv(&mut e, 900.0, 900.0);
    key(&mut e, vk::ALT, true);
    click(&mut e, Btn::L);
    key(&mut e, vk::ALT, false);
    mv(&mut e, 400.0, 440.0);
    click(&mut e, Btn::L);
    let first = e.doc.objects[0].points[0].id;
    assert_eq!(e.selected(), &[first]);
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::Y);
    key(&mut e, vk::TAB, false);
    let sel = e.selected().to_vec();
    assert_eq!(sel.len(), 3);
    assert!(!sel.contains(&first));
}

#[test]
fn e_tapped_stays_and_e_again_scales_x_only_then_y_only() {
    let mut e = ed();
    rect(&mut e, 0.0);
    select_all(&mut e);
    mv(&mut e, 900.0, 600.0);
    tap(&mut e, vk::E);
    assert!(e.popup().is_some(), "tapped: it stays");
    tap(&mut e, vk::E);
    assert_eq!(e.popup().unwrap().title, "Scale X");
    // Right: wider only.
    e.input(Input::Delta { dx: 60.0, dy: 0.0 });
    let xs: Vec<f64> = e.doc.objects[0].points.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = e.doc.objects[0].points.iter().map(|p| p.y).collect();
    assert!(xs[1] - xs[0] > 201.0, "{xs:?}");
    assert_eq!(ys, vec![440.0, 440.0, 560.0, 560.0]);
    click(&mut e, Btn::L);
    assert!(e.popup().is_none());
    assert_eq!(e.history.ops.last().unwrap().action, "scaled");
    // E held with Ctrl: held to the axis the pointer moves along (up: taller only).
    let w = e.doc.objects[0].points[1].x - e.doc.objects[0].points[0].x;
    key(&mut e, vk::E, true);
    key(&mut e, vk::CTRL, true);
    e.input(Input::Delta { dx: 0.0, dy: -60.0 });
    e.now += 300;
    key(&mut e, vk::E, false);
    key(&mut e, vk::CTRL, false);
    let o = &e.doc.objects[0];
    assert!((o.points[1].x - o.points[0].x - w).abs() < 1e-6);
    assert!(o.points[2].y - o.points[0].y > 121.0);
}

#[test]
fn space_m_mirrors_the_selected_points_or_with_duplicate_on_a_copy() {
    let mut e = ed();
    // A line 100,300 -> 300,400 selected; mirrored left-right on its centre.
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 200.0, 350.0);
    mv(&mut e, 300.0, 400.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    select_all(&mut e);
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::M);
    key(&mut e, vk::SPACE, false);
    assert!(matches!(&e.ui, Ui::Context(_)));
    tap(&mut e, vk::K1);
    let o = &e.doc.objects[0];
    assert_eq!((o.points[0].x, o.points[0].y, o.points[1].x, o.points[1].y), (300.0, 300.0, 100.0, 400.0));
    // Duplicate on (the menu stays), then Y on the pointer (pressed with the pointer there).
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::M);
    key(&mut e, vk::SPACE, false);
    tap(&mut e, vk::D);
    assert!(matches!(&e.ui, Ui::Context(_)), "the menu stays");
    mv(&mut e, 900.0, 500.0);
    tap(&mut e, vk::K6);
    assert_eq!(e.doc.objects.len(), 2);
    let c = &e.doc.objects[1];
    assert_eq!((c.points[0].x, c.points[0].y, c.points[1].x, c.points[1].y), (300.0, 700.0, 100.0, 600.0));
    assert_eq!(e.selected().len(), 2);
    assert!(e.selected().contains(&c.points[0].id));
}

#[test]
fn ctrl_shift_v_pastes_where_copied_on_top() {
    let mut e = ed();
    rect(&mut e, 0.0);
    select_all(&mut e);
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::C);
    key(&mut e, vk::CTRL, false);
    mv(&mut e, 1200.0, 900.0);
    key(&mut e, vk::CTRL, true);
    key(&mut e, vk::SHIFT, true);
    tap(&mut e, vk::V);
    key(&mut e, vk::SHIFT, false);
    key(&mut e, vk::CTRL, false);
    assert_eq!(e.doc.objects.len(), 2);
    let (a, b) = (&e.doc.objects[0], &e.doc.objects[1]);
    assert_eq!(a.points.iter().map(|p| p.p()).collect::<Vec<_>>(), b.points.iter().map(|p| p.p()).collect::<Vec<_>>());
    assert!(e.selected().contains(&b.points[0].id));
}

#[test]
fn space_c_adds_a_comment_with_lines_and_tab_c_hides_them() {
    let mut e = ed();
    rect(&mut e, 0.0);
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::C);
    key(&mut e, vk::SPACE, false);
    assert!(e.wants_text());
    for ch in "first".chars() {
        e.input(Input::Char(ch));
    }
    key(&mut e, vk::SHIFT, true);
    tap(&mut e, vk::ENTER);
    key(&mut e, vk::SHIFT, false);
    for ch in "second".chars() {
        e.input(Input::Char(ch));
    }
    tap(&mut e, vk::ENTER);
    assert!(!e.wants_text());
    assert_eq!(e.doc.objects[0].comments, vec!["first\nsecond".to_string()]);
    assert!(e.comments_shown(&e.doc.objects[0]));
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::C);
    key(&mut e, vk::TAB, false);
    assert!(!e.comments_shown(&e.doc.objects[0]));
}

#[test]
fn rmouse_on_a_tick_a_handle_or_a_point_brings_their_menus() {
    let mut e = ed();
    rect(&mut e, 3.0);
    // On a tick: the rounded corner's menu; O: its roundness off.
    mv(&mut e, 427.0, 440.0);
    click(&mut e, Btn::R);
    let Ui::Context(cm) = &e.ui else { panic!("no menu") };
    assert!(cm.menu.title.starts_with("A rounded corner"), "{}", cm.menu.title);
    tap(&mut e, vk::O);
    assert_eq!(e.doc.objects[0].points[0].round, [0.0; 2]);
    // On a point: its handles and roundness too; M: smooth.
    mv(&mut e, 600.0, 440.0);
    click(&mut e, Btn::R);
    let Ui::Context(cm) = &e.ui else { panic!("no menu") };
    assert!(cm.menu.items.iter().any(|i| i.key == 'm'));
    tap(&mut e, vk::M);
    let p = &e.doc.objects[0].points[1];
    assert!(p.curvature == 1.0 && p.round == [0.0; 2], "{p:?}");
    // On a handle's tip (LWin shows them): its menu; Z: that handle's length 0.
    mv(&mut e, 590.0, 450.0);
    tap(&mut e, vk::LWIN);
    let mid = e.doc.objects[0].points[1].p();
    let tip = e.grips().handles.iter().find(|h| h.0.dist(mid) < 0.5).unwrap().1;
    mv(&mut e, tip.x, tip.y);
    click(&mut e, Btn::R);
    let Ui::Context(cm) = &e.ui else { panic!("no menu") };
    assert!(cm.menu.title.starts_with("A handle"), "{}", cm.menu.title);
    tap(&mut e, vk::Z);
    assert!(e.doc.objects[0].points[1].handles.is_some());
}

#[test]
fn the_tips_bar_follows_the_context_and_its_more_opens_the_cheat_sheet() {
    let mut e = ed();
    // F3's menu: the tips bar on; menus and bars keep above it.
    tap(&mut e, vk::F3);
    tap(&mut e, vk::T);
    assert!(e.tips);
    e.set_screen([0.0, 0.0, 1920.0, 1040.0], [0.0, 0.0, 1920.0, 1080.0], 1.0);
    let bar = e.tips_rect().unwrap();
    assert_eq!(bar, [0.0, 1036.0, 1920.0, 1080.0]);
    assert_eq!(e.screen[3], 1036.0);
    // Nothing under way: drawing first; on a point: what a press does there.
    mv(&mut e, 300.0, 300.0);
    assert_eq!(e.tips_now()[0].text, "Draw a line (or what F1 chose); a click: a point");
    rect(&mut e, -2.0);
    mv(&mut e, 400.0, 440.0);
    assert_eq!(e.tips_now()[0].text, "Move the selected points (this one too)");
    // Tab held: its combinations only.
    key(&mut e, vk::TAB, true);
    let t = e.tips_now();
    assert!(t.iter().all(|x| x.keys.contains(&drawdoo_edit::tips::TipKey::Key("Tab"))), "{t:?}");
    key(&mut e, vk::TAB, false);
    // Creating: an Lmouse click ends it.
    mv(&mut e, 900.0, 300.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 950.0, 350.0);
    assert_eq!(e.tips_now()[0].text, "Done: the new object ends here");
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    // A click on the bar draws nothing; on "More on cheat sheet" the cheat sheet opens.
    let n = e.doc.objects.len();
    e.tips_more = Some([1700.0, 1060.0, 1840.0, 1078.0]);
    mv(&mut e, 900.0, 1060.0);
    assert_eq!(e.cursor_shape(), CursorShape::Arrow);
    click(&mut e, Btn::L);
    end_creating(&mut e);
    assert_eq!(e.doc.objects.len(), n);
    assert!(!e.cheat);
    mv(&mut e, 1750.0, 1070.0);
    click(&mut e, Btn::L);
    assert!(e.cheat);
}

/// The object of a drawdoo, with these numbers for its points.
fn object_of(text: &str, points: &[u64]) -> drawdoo_edit::model::Object {
    let mut o = draw_core::file::Open::read_text(text, "No handle visible").unwrap().objects.remove(0);
    assert_eq!(o.points.len(), points.len());
    o.points.iter_mut().zip(points).for_each(|(p, id)| p.id = *id);
    o
}

/// The user's "No handle visible" drawdoo: square-2's point 5 had a roundness left from before a dissolve and
/// an insert made it smooth (curvature 0.8, handles set by hand): the roundness rounded nothing and hid its
/// handles. Its handles show; the next change to the object takes that roundness away.
#[test]
fn a_roundness_that_rounds_nothing_hides_no_handles_and_goes_at_the_next_change() {
    let o = object_of(include_str!("no_handle_square.draw"), &[4, 47, 5, 6, 7]);
    let mut doc = Doc::new("No handle visible".into(), 0, Space::default());
    doc.ids.next_object = 10;
    doc.ids.next_point = 100;
    doc.objects.push(o);
    let mut e = Editor::new(doc, Vec::new(), Config::default());
    e.now = 1_000_000;
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    let p5 = e.doc.objects[0].points.iter().find(|p| p.id == 5).unwrap().p();
    assert!(e.doc.objects[0].points.iter().find(|p| p.id == 5).unwrap().round != [0.0; 2]);
    mv(&mut e, p5.x + 20.0, p5.y + 20.0);
    tap(&mut e, vk::LWIN);
    let shown = e.grips().handles.iter().filter(|h| h.0.dist(p5) < 0.5).count();
    assert_eq!(shown, 2, "point 5's handles");
    // Moved: the roundness that rounded nothing goes.
    mv(&mut e, p5.x, p5.y);
    btn(&mut e, Btn::L, true);
    mv(&mut e, p5.x + 10.0, p5.y);
    mv(&mut e, p5.x + 20.0, p5.y);
    btn(&mut e, Btn::L, false);
    let q = e.doc.objects[0].points.iter().find(|p| p.id == 5).unwrap();
    assert_eq!(q.round, [0.0; 2]);
    assert!(q.handles.is_some(), "its handles stay");
    // Point 7, a real rounded corner, keeps its roundness.
    assert!(e.doc.objects[0].points.iter().find(|p| p.id == 7).unwrap().round != [0.0; 2]);
}

/// polygon-6 of the user's "No handle visible" drawdoo, its handles automatic: a pinched closed shape
/// (every point at curvature -1), point 50 smooth instead (curvature 0.8) when `smooth_50`.
fn pinched_polygon(smooth_50: bool) -> Editor {
    let mut o = object_of(include_str!("pinched_polygon.draw"), &[49, 50, 51, 52, 53, 54, 56]);
    assert!(o.points.iter().all(|p| p.curvature == -1.0 && p.handles.is_none()));
    if smooth_50 {
        o.points.iter_mut().find(|p| p.id == 50).unwrap().curvature = 0.8;
    }
    let mut doc = Doc::new("No handle visible".into(), 0, Space::default());
    doc.ids.next_object = 10;
    doc.ids.next_point = 100;
    doc.objects.push(o);
    let mut e = Editor::new(doc, Vec::new(), Config::default());
    e.now = 1_000_000;
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e
}

/// Point `id`'s handle tips (incoming, outgoing) and its index.
fn tips(e: &Editor, id: u64) -> (usize, (drawdoo_edit::geom::V, drawdoo_edit::geom::V)) {
    let o = &e.doc.objects[0];
    let i = o.points.iter().position(|p| p.id == id).unwrap();
    (i, drawdoo_edit::geom::handle_points(&o.gpts(), o.is_closed_shape())[i])
}

/// A handle's tip dragged by `by` with Lmouse (the handles shown with a LWin tap).
fn drag_tip(e: &mut Editor, near: drawdoo_edit::geom::V, tip: drawdoo_edit::geom::V, by: drawdoo_edit::geom::V) {
    mv(e, near.x + 25.0, near.y + 25.0);
    if !e.show_handles {
        tap(e, vk::LWIN);
    }
    assert!(e.grips().handles.iter().any(|h| h.1.dist(tip) < 0.5), "the tip at {tip:?} is shown");
    mv(e, tip.x, tip.y);
    btn(e, Btn::L, true);
    mv(e, tip.x + by.x * 0.5, tip.y + by.y * 0.5);
    mv(e, tip.x + by.x, tip.y + by.y);
    btn(e, Btn::L, false);
}

/// The user's recodoo 00004: dragging an automatic handle of a pinched corner made the other handle jump
/// into line with it. The other stays where the automatic one was; the handles set by hand are broken.
#[test]
fn an_automatic_handle_dragged_at_a_pinched_corner_leaves_the_other_where_it_was() {
    let mut e = pinched_polygon(false);
    // Point 52, the bottom spike.
    let (i, (hin, hout)) = tips(&e, 52);
    let p = e.doc.objects[0].points[i].p();
    assert!(!drawdoo_edit::geom::in_line(p, hin, hout), "a pinch: {hin:?} {hout:?} around {p:?}");
    // The longer handle dragged, square to itself.
    let (side, tip) = if hout.dist(p) >= hin.dist(p) { (1, hout) } else { (0, hin) };
    let other = if side == 1 { hin } else { hout };
    assert!(tip.dist(p) > 15.0 && tip.dist(other) > 15.0, "{tip:?} {other:?} {p:?}");
    let by = (tip - p).norm().perp() * 30.0;
    drag_tip(&mut e, p, tip, by);
    let h = e.doc.objects[0].points[i].handles.expect("set by hand");
    assert!(!h.aligned(), "broken: {h:?}");
    let (_, (hin2, hout2)) = tips(&e, 52);
    let (moved, kept) = if side == 1 { (hout2, hin2) } else { (hin2, hout2) };
    assert!(kept.dist(other) < 1e-6, "the other handle stays: {other:?} -> {kept:?}");
    assert!(moved.dist(tip + by) < 1e-6, "the dragged one follows the pointer: {:?} -> {moved:?}", tip + by);
    // And now the other one dragged: it alone moves.
    let by2 = (other - p).norm().perp() * -20.0;
    drag_tip(&mut e, p, other, by2);
    let (_, (hin3, hout3)) = tips(&e, 52);
    let (moved3, kept3) = if side == 1 { (hout3, hin3) } else { (hin3, hout3) };
    assert!(moved3.dist(moved) < 1e-6, "the first stays: {moved:?} -> {moved3:?}");
    assert!(kept3.dist(other + by2) < 1e-6, "{:?} -> {kept3:?}", other + by2);
    // The rest of the shape untouched.
    assert!(e.doc.objects[0].points.iter().filter(|q| q.id != 52).all(|q| q.handles.is_none()));
}

/// A smooth point's automatic handles are in line: dragging one turns the other with it (its length kept),
/// as before.
#[test]
fn an_automatic_handle_dragged_at_a_smooth_point_turns_the_other_with_it() {
    let mut e = pinched_polygon(true);
    let (i, (hin, hout)) = tips(&e, 50);
    let p = e.doc.objects[0].points[i].p();
    assert!(drawdoo_edit::geom::in_line(p, hin, hout), "smooth: {hin:?} {hout:?} around {p:?}");
    let by = (hout - p).norm().perp() * 25.0;
    drag_tip(&mut e, p, hout, by);
    let h = e.doc.objects[0].points[i].handles.expect("set by hand");
    assert!(h.aligned(), "{h:?}");
    let (_, (hin2, hout2)) = tips(&e, 50);
    assert!(hout2.dist(hout + by) < 1e-6, "{:?} -> {hout2:?}", hout + by);
    assert!((hin2.dist(p) - hin.dist(p)).abs() < 1e-6, "the other keeps its length");
    assert!(drawdoo_edit::geom::in_line(p, hin2, hout2) && hin2.dist(hin) > 1.0, "and turns with it: {hin:?} -> {hin2:?}");
}

/// Ctrl+Lmouse on the points at these places: each added to the selection, the last one active.
fn also_select(e: &mut Editor, at: &[(f64, f64)]) {
    key(e, vk::CTRL, true);
    for &(x, y) in at {
        mv(e, x, y);
        click(e, Btn::L);
    }
    key(e, vk::CTRL, false);
}

#[test]
fn the_length_goes_from_the_active_point_to_the_farthest_selected_one_along_the_curve() {
    let mut e = ed();
    assert_eq!(e.selected_length(), None);
    // A straight line 100,300 .. 500,300: one point selected, then both.
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 500.0, 300.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    mv(&mut e, 100.0, 300.0);
    click(&mut e, Btn::L);
    assert_eq!(e.selected_length(), None);
    also_select(&mut e, &[(500.0, 300.0)]);
    assert!((e.selected_length().unwrap() - 400.0).abs() < 1e-6);
    // The other point let go and the active one dragged away: selected again, the length has followed.
    also_select(&mut e, &[(100.0, 300.0)]);
    assert_eq!(e.selected_length(), None);
    mv(&mut e, 500.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 600.0, 350.0);
    btn(&mut e, Btn::L, false);
    also_select(&mut e, &[(100.0, 300.0)]);
    let far = v(500.0, 50.0).len();
    assert!((e.selected_length().unwrap() - far).abs() < 1e-6, "{:?}", e.selected_length());
    // Points selected in another object don't count.
    mv(&mut e, 900.0, 700.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 1200.0, 700.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    select_all(&mut e);
    also_select(&mut e, &[(100.0, 300.0), (100.0, 300.0)]);
    assert_eq!(e.selected().len(), 4);
    assert!((e.selected_length().unwrap() - far).abs() < 1e-6, "{:?}", e.selected_length());
    also_select(&mut e, &[(600.0, 350.0)]);
    assert_eq!(e.selected().len(), 3);
    assert_eq!(e.selected_length(), None);
}

#[test]
fn a_closed_shapes_length_goes_the_shorter_way_round_its_arcs_counted_as_drawn() {
    // A rectangle 400..600 x 440..560, its corners a little rounded: every corner selected, so the farthest is the
    // opposite one, half the way round.
    let mut e = ed();
    rect(&mut e, 0.0);
    select_all(&mut e);
    let round = drawdoo_edit::geom::length(&drawdoo_edit::geom::samples(&e.doc.objects[0].gpts(), true, 0.005), true);
    let half = e.selected_length().unwrap();
    assert!((half - round / 2.0).abs() < 0.1 && half < 320.0, "{half} of {round}");
    // Two neighbours only: the side between them (from arc's middle to arc's middle), not the way round the others.
    mv(&mut e, 400.0, 440.0);
    key(&mut e, vk::LALT, true);
    click(&mut e, Btn::L);
    key(&mut e, vk::LALT, false);
    also_select(&mut e, &[(600.0, 440.0)]);
    let side = e.selected_length().unwrap();
    assert!(side < 200.0 && side > 190.0, "{side}");
    // Sharp corners: the sides themselves.
    let sharp: Vec<_> = e.doc.objects[0].gpts().into_iter().map(|q| drawdoo_edit::geom::GPt { round: [0.0; 2], ..q }).collect();
    let sides: Vec<f64> = drawdoo_edit::geom::edge_lengths(&sharp, true).iter().map(|l| l.round()).collect();
    assert_eq!(sides, [200.0, 120.0, 200.0, 120.0]);
    // A square rounded all the way (a circle of diameter 200): half its circumference.
    let mut g = Vec::new();
    for (x, y) in [(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)] {
        g.push(drawdoo_edit::geom::GPt { p: v(x, y), round: [100.0, 100.0], ..Default::default() });
    }
    let edges = drawdoo_edit::geom::edge_lengths(&g, true);
    let half = drawdoo_edit::geom::length_between(&edges, 4, 0, 2);
    assert!((half - 100.0 * std::f64::consts::PI).abs() < 0.05, "{half}");
    assert!((drawdoo_edit::geom::length_between(&edges, 4, 3, 0) - 50.0 * std::f64::consts::PI).abs() < 0.05);
    // As long as the curve drawn.
    let drawn = drawdoo_edit::geom::length(&drawdoo_edit::geom::samples(&g, true, 0.01), true);
    assert!((edges.iter().sum::<f64>() - drawn).abs() < 0.2, "{drawn}");
}

#[test]
fn a_bent_lines_length_is_the_curves_not_the_chords() {
    let mut e = ed();
    bent_line(&mut e);
    select_all(&mut e);
    // The last point is active, the first one the farthest: the whole curve, longer than the 400 px between them.
    assert_eq!(e.doc.objects[0].points.len(), 3);
    let (l, g) = (e.selected_length().unwrap(), e.doc.objects[0].gpts());
    let drawn = drawdoo_edit::geom::length(&drawdoo_edit::geom::samples(&g, false, 0.005), false);
    assert!(l > 405.0 && (l - drawn).abs() < 0.2, "{l} {drawn}");
}

#[test]
fn vkc0_c_copies_the_colour_and_f6_says_how_it_is_written() {
    use drawdoo_edit::editor::Effect;
    use drawdoo_edit::readout::{ColorFormat, Readout};
    let mut e = ed();
    mv(&mut e, 500.0, 500.0);
    let combo = |e: &mut Editor| {
        e.effects.clear();
        key(e, vk::OEM3, true);
        tap(e, vk::C);
        key(e, vk::OEM3, false);
        e.effects.iter().filter(|x| matches!(x, Effect::CopyColor)).count()
    };
    assert_eq!(combo(&mut e), 1);
    // Neither batch mode (C) nor the align menu (vkC0 alone) came of it.
    assert!(e.batch.is_none() && matches!(e.ui, Ui::None));
    // While drawing too, which goes on.
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 560.0);
    key(&mut e, vk::D, false);
    assert!(e.creating());
    assert_eq!(combo(&mut e), 1);
    assert!(e.creating());
    click(&mut e, Btn::L);
    // Ctrl+C with vkC0 held still copies the points.
    key(&mut e, vk::OEM3, true);
    key(&mut e, vk::CTRL, true);
    e.effects.clear();
    tap(&mut e, vk::C);
    assert!(e.effects.contains(&Effect::Copied) && !e.effects.contains(&Effect::CopyColor));
    key(&mut e, vk::CTRL, false);
    key(&mut e, vk::OEM3, false);
    // vkC0 held: the bar says so.
    key(&mut e, vk::OEM3, true);
    assert!(e.tips_now().iter().any(|t| t.text.starts_with("Copy the colour under the pointer")));
    key(&mut e, vk::OEM3, false);
    // F6: T shows HEX too, R takes RGB out, J: HSL is copied; the menu stays, recordings are left as they were.
    if !matches!(e.ui, Ui::None) {
        tap(&mut e, vk::ESC);
    }
    assert_eq!(e.readout, Readout::default());
    let was = e.capture;
    tap(&mut e, vk::F6);
    e.effects.clear();
    for k in [b'T', b'R', b'J'] {
        tap(&mut e, k as u16);
    }
    assert_eq!(e.readout.shown(), [ColorFormat::Hsv, ColorFormat::Hex]);
    assert_eq!(e.readout.copy, ColorFormat::Hsl);
    assert!(e.menu_open() && e.capture == was && !e.effects.contains(&Effect::CaptureChanged));
    let Ui::Context(cm) = &e.ui else { panic!() };
    let label = |k: char| cm.menu.items.iter().find(|i| i.key == k && !i.header).unwrap().label.clone();
    assert_eq!(['r', 't', 'y', 'f', 'j'].map(label), ["RGB: Off", "HEX: On", "HSL: Off", "HSV", "HSL (on)"]);
    // Every key of the menu is another one.
    let mut keys: Vec<char> = cm.menu.items.iter().filter(|i| !i.header).map(|i| i.key).collect();
    let n = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), n);
}

/// Every point, handle and tick that shows now.
fn marks_shown(e: &Editor) -> usize {
    let g = e.grips();
    let sel: usize = e.doc.objects.iter().map(|o| (0..o.points.len()).filter(|&i| e.selected().contains(&o.points[i].id) && e.mark_size(o, i) > 0.0).count()).sum();
    sel + e.near_points().len() + g.handles.len() + g.ticks.len()
}

fn tab_h(e: &mut Editor) {
    key(e, vk::TAB, true);
    tap(e, vk::H);
    key(e, vk::TAB, false);
}

#[test]
fn points_and_handles_hide_while_an_object_is_drawn_until_tab_h_shows_them() {
    let mut e = ed();
    rect(&mut e, 5.0);
    end_creating(&mut e);
    // LWin tapped: handles near the pointer show too.
    tap(&mut e, vk::LWIN);
    select_all(&mut e);
    mv(&mut e, 600.0, 445.0);
    assert!(!e.draw_points, "hidden at first");
    assert!(!e.points_hidden() && marks_shown(&e) > 4, "nothing under way: they show");
    for k in [vk::D, vk::S, vk::Q, vk::Z] {
        mv(&mut e, 800.0, 300.0);
        e.dirty = false;
        key(&mut e, k, true);
        assert!(e.creating() && e.dirty, "key {k:#x}: drawn again as drawing begins");
        key(&mut e, k, false);
        for i in 1..=8 {
            mv(&mut e, 800.0 + 15.0 * i as f64, 300.0 + 10.0 * i as f64);
        }
        assert_eq!(marks_shown(&e), 0, "key {k:#x}: no object's points, handles or ticks");
        // Tab+H while drawing: shown, drawing goes on.
        let n = e.doc.objects.len();
        tab_h(&mut e);
        assert!(e.creating() && !e.points_hidden() && e.doc.objects.len() == n, "key {k:#x}");
        // (Q has no object until its line is done.)
        assert!(k == vk::Q || marks_shown(&e) > 0, "key {k:#x}");
        tab_h(&mut e);
        assert!(e.creating() && marks_shown(&e) == 0, "key {k:#x}");
        click(&mut e, Btn::L);
        assert!(!e.creating() && marks_shown(&e) > 0, "key {k:#x}: done, they show");
    }
}

#[test]
fn tab_h_before_drawing_counts_for_it_and_h_alone_does_nothing() {
    let mut e = ed();
    tab_h(&mut e);
    assert!(e.draw_points);
    mv(&mut e, 300.0, 300.0);
    click(&mut e, Btn::L);
    mv(&mut e, 400.0, 340.0);
    // The tip follows the pointer selected; the other end is out of reach of the pointer.
    assert!(e.creating() && !e.points_hidden() && marks_shown(&e) == 1);
    tap(&mut e, vk::H);
    assert!(e.draw_points && e.creating());
    tab_h(&mut e);
    assert!(e.points_hidden());
    // Esc: cancelled as ever; the choice stays.
    tap(&mut e, vk::ESC);
    assert!(!e.creating() && !e.draw_points && e.doc.objects.is_empty());
}

#[test]
fn points_hide_while_extending_but_show_while_dragged_or_inserted() {
    let mut e = ed();
    mv(&mut e, 300.0, 300.0);
    click(&mut e, Btn::L);
    mv(&mut e, 600.0, 300.0);
    click(&mut e, Btn::L);
    assert_eq!(e.doc.objects.len(), 1);
    // Extending from the end's insert zone: as drawing.
    mv(&mut e, 625.0, 300.0);
    assert!(e.hint.is_some());
    click(&mut e, Btn::L);
    mv(&mut e, 700.0, 380.0);
    assert!(e.creating() && e.points_hidden() && marks_shown(&e) == 0);
    click(&mut e, Btn::L);
    // A point dragged, a point inserted: editing, not drawing.
    mv(&mut e, 300.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 310.0, 330.0);
    assert!(e.busy() && !e.points_hidden() && marks_shown(&e) > 0);
    btn(&mut e, Btn::L, false);
    mv(&mut e, 450.0, 315.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 455.0, 340.0);
    assert!(e.busy() && !e.points_hidden() && marks_shown(&e) > 0);
    btn(&mut e, Btn::L, false);
}

#[test]
fn a_snip_hides_its_points_too_and_tab_h_shows_them() {
    let mut e = ed();
    mv(&mut e, 300.0, 300.0);
    e.begin_snip();
    mv(&mut e, 500.0, 420.0);
    assert!(e.snipping() && marks_shown(&e) == 0);
    tab_h(&mut e);
    assert!(e.snipping() && e.creating() && marks_shown(&e) > 0);
    // H alone, and other keys: still nothing.
    tap(&mut e, vk::H);
    tap(&mut e, vk::T);
    assert!(e.draw_points && e.snipping());
    tap(&mut e, vk::ESC);
    assert!(!e.snipping());
}

#[test]
fn a_free_line_is_fitted_and_thin_at_its_start_while_it_is_drawn() {
    let mut e = ed();
    let at = |k: usize| (300.0 + 2.0 * k as f64, 400.0 + 90.0 * (k as f64 * 0.03).sin() + (k % 2) as f64 * 0.8);
    mv(&mut e, at(0).0, at(0).1);
    key(&mut e, vk::Q, true);
    for k in 1..=400 {
        mv(&mut e, at(k).0, at(k).1);
    }
    let (o, g) = e.preview().expect("the line being drawn");
    let (first, last) = (g.samples[0], g.samples[g.samples.len() - 1]);
    // Thin at its first point already, as thick as the line at the pointer, where it ends.
    assert_eq!((first.w, last.w), (1.0, 4.0));
    assert!(last.p.dist(v(at(400).0, at(400).1)) < 1e-9);
    // Its tremor is gone well behind the pointer: the curve needs few samples there.
    assert!(g.samples.iter().filter(|s| s.p.x < 700.0).count() < 90, "{}", g.samples.iter().filter(|s| s.p.x < 700.0).count());
    key(&mut e, vk::Q, false);
    if e.creating() {
        click(&mut e, Btn::L);
    }
    assert!(e.preview().is_none());
    // The finished line: the same object (so its look keeps its strokes), its first half exactly as it was shown.
    e.prepare();
    let done = e.doc.objects[0].clone();
    assert_eq!((done.id, done.color), (o.id, o.color));
    assert_eq!((done.points[0].thickness, done.points[1].thickness, done.points.last().unwrap().thickness), (1.0, 4.0, 1.0));
    let s = &e.geo(done.id).unwrap().samples;
    assert!(g.samples.iter().zip(s).take_while(|(a, _)| a.p.x < 700.0).all(|(a, b)| a.p == b.p && a.w == b.w));
    // The pointer's own way stays in the history.
    assert_eq!(e.history.ops[0].path.len(), 401);
}

// ------------------------------------------------------------------ scaling keeps an object what it is (#21)

/// The object's curve now is the curve of `was`, moved, turned and scaled (by its first side); the scale.
fn same_shape(was: &drawdoo_edit::model::Object, o: &drawdoo_edit::model::Object) -> f64 {
    let (a, b) = (was.gpts(), o.gpts());
    let (u, w) = (a[1].p - a[0].p, b[1].p - b[0].p);
    let (k, turn) = (w.len() / u.len(), u.cross(w).atan2(u.dot(w)));
    let (pa, pb) = (geom::pieces(&a, was.is_closed_shape()), geom::pieces(&b, o.is_closed_shape()));
    assert_eq!(pa.len(), pb.len(), "as many pieces");
    for (x, y) in pa.iter().zip(&pb) {
        for t in [0.0, 0.3, 0.7, 1.0] {
            let want = b[0].p + (x.piece.at(t) - a[0].p).rotate(turn) * k;
            assert!(want.dist(y.piece.at(t)) < 1e-6, "{want:?} is at {:?} (scale {k})", y.piece.at(t));
        }
    }
    k
}

/// E held, the pointer moved up by `up` px, E let go.
fn scale_by_e(e: &mut Editor, up: f64) {
    mv(e, 900.0, 600.0);
    key(e, vk::E, true);
    e.input(Input::Delta { dx: 0.0, dy: -up });
    e.now += 300;
    key(e, vk::E, false);
}

#[test]
fn a_scaled_object_stays_the_same_object_its_roundness_scaling_with_it() {
    // Even corners, a stadium, free corners, an ellipse, one side of a corner alone, five corners.
    for shape in 0..6 {
        let mut e = ed();
        rect(&mut e, [4.0, 40.0, 4.0, 40.0, 4.0, 4.0][shape]);
        {
            let o = &mut e.doc.objects[0];
            let g = o.gpts();
            for (i, p) in o.points.iter_mut().enumerate() {
                if matches!(shape, 2 | 3) {
                    p.even = false;
                    let mut free = g.clone();
                    free[i].even = false;
                    p.round = geom::reach_of(&free, true, i, if shape == 3 { 1.0 } else { 0.4 });
                }
            }
            if shape == 4 {
                o.points[1].even = false;
                o.points[1].round[0] = 0.0;
            }
            if shape == 5 {
                let mut p = o.points[0].clone();
                p.id = 99;
                p.set(v(380.0, 505.0));
                o.points.push(p);
            }
        }
        // (Changed behind the editor's back: selected anew.)
        select_all(&mut e);
        let was = e.doc.objects[0].clone();
        assert!(was.points.iter().any(|p| p.round != [0.0; 2]));
        scale_by_e(&mut e, 40.0);
        let bigger = e.doc.objects[0].clone();
        let k = same_shape(&was, &bigger);
        assert!(k > 1.2, "shape {shape}: {k}");
        scale_by_e(&mut e, -90.0);
        let smaller = e.doc.objects[0].clone();
        let k = same_shape(&was, &smaller);
        assert!(k < 0.8, "shape {shape}: {k}");
        // One step each to undo.
        key(&mut e, vk::CTRL, true);
        tap(&mut e, vk::Z);
        assert_eq!(e.doc.objects[0], bigger);
        tap(&mut e, vk::Z);
        key(&mut e, vk::CTRL, false);
        assert_eq!(e.doc.objects[0], was);
    }
}

#[test]
fn e_there_and_back_changes_nothing() {
    let mut e = ed();
    rect(&mut e, 4.0);
    select_all(&mut e);
    let was = e.doc.objects[0].clone();
    let ops = e.history.ops.len();
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::E, true);
    e.input(Input::Delta { dx: 0.0, dy: -40.0 });
    same_shape(&was, &e.doc.objects[0]);
    assert!(e.doc.objects[0].points[0].round[0] > was.points[0].round[0] * 1.2, "while it is held too");
    tap(&mut e, vk::ESC);
    key(&mut e, vk::E, false);
    assert_eq!(e.doc.objects[0], was);
    assert_eq!(e.history.ops.len(), ops);
}

#[test]
fn e_held_to_an_axis_keeps_the_roundness_the_bar_shows() {
    for even in [true, false] {
        let mut e = ed();
        rect(&mut e, 4.0);
        for p in &mut e.doc.objects[0].points {
            p.even = even;
        }
        select_all(&mut e);
        let part = |e: &Editor| -> Vec<[f64; 2]> { (0..4).map(|i| [0, 1].map(|s| geom::fraction_of(&e.doc.objects[0].gpts(), true, i, s))).collect() };
        let was = part(&e);
        for up in [-60.0, 60.0] {
            mv(&mut e, 900.0, 600.0);
            tap(&mut e, vk::E);
            tap(&mut e, vk::E);
            let w = e.doc.objects[0].points[1].x - e.doc.objects[0].points[0].x;
            e.input(Input::Delta { dx: up, dy: 0.0 });
            click(&mut e, Btn::L);
            assert!((e.doc.objects[0].points[1].x - e.doc.objects[0].points[0].x - w).abs() > 20.0);
            for (a, b) in was.iter().flatten().zip(part(&e).iter().flatten()) {
                assert!((a - b).abs() < 1e-9, "even {even}: {a} became {b}");
            }
        }
    }
}

#[test]
fn the_wheels_size_a_locked_corner_a_parent_and_the_size_as_made_scale_the_roundness_too() {
    let mut e = ed();
    rect(&mut e, 4.0);
    let was = e.doc.objects[0].clone();
    // Dragged whole (pressed inside, all selected) with E and the wheel; then its roundness with 2 and the wheel.
    mv(&mut e, 500.0, 500.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 520.0, 510.0);
    tap(&mut e, vk::E);
    wheel(&mut e, 5.0);
    mv(&mut e, 560.0, 530.0);
    let k = same_shape(&was, &e.doc.objects[0]);
    assert!((k - 1.06f64.powi(5)).abs() < 1e-9, "{k}");
    tap(&mut e, vk::K2);
    wheel(&mut e, 3.0);
    let rounder = e.doc.objects[0].clone();
    assert!(rounder.points[0].round[0] > was.points[0].round[0] * k * 1.05, "rounder than scaled");
    tap(&mut e, vk::E);
    wheel(&mut e, -8.0);
    let k = same_shape(&rounder, &e.doc.objects[0]);
    assert!((k - 1.06f64.powi(-8)).abs() < 1e-9, "{k}");
    btn(&mut e, Btn::L, false);
    // LAlt+E: its size as made, as round as it is now; LAlt+2: its roundness as made too.
    let small = e.doc.objects[0].clone();
    for (key_, like) in [(vk::E, &small), (vk::K2, &was)] {
        key(&mut e, vk::ALT, true);
        tap(&mut e, key_);
        key(&mut e, vk::ALT, false);
        same_shape(like, &e.doc.objects[0]);
    }
    // LAlt+2 at another size: as round as made, for that size.
    scale_by_e(&mut e, 40.0);
    key(&mut e, vk::K2, true);
    e.input(Input::Delta { dx: 0.0, dy: -30.0 });
    e.now += 300;
    key(&mut e, vk::K2, false);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::K2);
    key(&mut e, vk::ALT, false);
    assert!(same_shape(&was, &e.doc.objects[0]) > 1.2);
    // A corner dragged with the aspect ratio locked, and a child going with it.
    let mut e = ed();
    rect(&mut e, 4.0);
    let mut kid = e.doc.objects[0].clone();
    kid.id = 50;
    kid.parent = Some(e.doc.objects[0].id);
    for (i, p) in kid.points.iter_mut().enumerate() {
        p.id = 60 + i as u64;
        p.x += 300.0;
    }
    e.doc.objects[0].lock_aspect = true;
    e.doc.objects.push(kid);
    let was = e.doc.objects.clone();
    mv(&mut e, 600.0, 560.0);
    key(&mut e, vk::ALT, true);
    click(&mut e, Btn::L);
    key(&mut e, vk::ALT, false);
    btn(&mut e, Btn::L, true);
    for _ in 0..6 {
        e.input(Input::Delta { dx: 10.0, dy: 6.0 });
    }
    btn(&mut e, Btn::L, false);
    for (a, b) in was.iter().zip(&e.doc.objects) {
        assert!((same_shape(a, b) - 1.3).abs() < 1e-6, "{}", b.name);
    }
    // Free again: a corner dragged alone is no scaling, the roundness stays as many pixels.
    e.doc.objects[0].lock_aspect = false;
    let was = e.doc.objects[0].clone();
    let c = was.points[2].p();
    mv(&mut e, c.x, c.y);
    btn(&mut e, Btn::L, true);
    e.input(Input::Delta { dx: 30.0, dy: 0.0 });
    btn(&mut e, Btn::L, false);
    assert!(e.doc.objects[0].points[2].x > c.x + 20.0);
    assert!(was.points.iter().zip(&e.doc.objects[0].points).all(|(a, b)| a.round == b.round));
}

// ------------------------------------------------------------------ vkC0+H: hidden points (#22)

fn hide(e: &mut Editor) {
    key(e, vk::OEM3, true);
    tap(e, vk::H);
    key(e, vk::OEM3, false);
}

#[test]
fn vkc0_h_hides_the_selected_points_and_nothing_selects_them_until_it_brings_them_back() {
    let mut e = ed();
    rect(&mut e, 4.0);
    let id = e.doc.objects[0].id;
    let was = e.doc.objects[0].clone();
    select_all(&mut e);
    hide(&mut e);
    assert!(matches!(e.ui, Ui::None), "not the align menu");
    assert_eq!((e.hidden_count(), e.selected().len(), e.active()), (4, 0, None));
    let mut was = was;
    was.points.iter_mut().for_each(|p| p.hidden = true);
    assert_eq!(e.doc.objects[0], was, "else the drawing is the same");
    // No mark, tick, hint or hover on its corner or its curve.
    let c = was.points[2].p();
    mv(&mut e, c.x, c.y);
    assert_eq!(e.mark_size(&was, 2), 0.0);
    assert!(e.near_points().is_empty() && e.grips().ticks.is_empty() && e.hint.is_none());
    assert_eq!(e.cursor_shape(), CursorShape::Cross);
    // Ctrl+A, Tab+A and a circle of batch mode find nothing.
    select_all(&mut e);
    assert!(e.selected().is_empty());
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::TAB, false);
    assert!(e.selected().is_empty());
    tap(&mut e, vk::C);
    for k in [vk::A, vk::X, vk::S] {
        tap(&mut e, k);
    }
    tap(&mut e, vk::C);
    // X, Space+X and Space-drag there leave it alone.
    tap(&mut e, vk::X);
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::X);
    key(&mut e, vk::SPACE, false);
    key(&mut e, vk::SPACE, true);
    mv(&mut e, c.x + 60.0, c.y);
    key(&mut e, vk::SPACE, false);
    assert_eq!(e.doc.objects, vec![was.clone()]);
    // A line drawn from its corner is a new line.
    mv(&mut e, c.x, c.y);
    btn(&mut e, Btn::L, true);
    mv(&mut e, c.x + 100.0, c.y + 50.0);
    mv(&mut e, c.x + 200.0, c.y + 100.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects.len(), 2);
    assert_eq!(e.doc.objects[0], was);
    // Read back from its file: still hidden. (The line's end is selected: with nothing selected, all come back.)
    let mut again = Editor::new(e.doc.clone(), e.history.ops.clone(), Config::default());
    assert_eq!(again.hidden_count(), 4);
    let ops = e.history.ops.len();
    for e in [&mut e, &mut again] {
        key(e, vk::ALT, true);
        tap(e, vk::A);
        key(e, vk::ALT, false);
        mv(e, 1500.0, 900.0);
        key(e, vk::ALT, true);
        tap(e, vk::A);
        key(e, vk::ALT, false);
        hide(e);
        assert_eq!(e.hidden_count(), 0);
    }
    assert_eq!(e.history.ops.len(), ops + 1);
    assert_eq!(Editor::new(e.doc.clone(), e.history.ops.clone(), Config::default()).hidden_count(), 0);
    mv(&mut e, c.x, c.y);
    click(&mut e, Btn::L);
    assert!(was.points.iter().any(|p| e.selected().contains(&p.id)) || e.doc.objects[1].points.iter().any(|p| e.selected().contains(&p.id)));
    // Undo takes back the line, not the hiding.
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::Z);
    key(&mut e, vk::CTRL, false);
    assert_eq!(e.doc.objects.iter().map(|o| o.id).collect::<Vec<_>>(), vec![id]);
    // Nothing hidden, nothing selected: only a note.
    key(&mut e, vk::ALT, true);
    mv(&mut e, 1500.0, 900.0);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    let ops = e.history.ops.len();
    hide(&mut e);
    assert_eq!(e.history.ops.len(), ops);
}

/// Hiding is no step: whatever is taken back or done again, the points that are hidden now stay hidden, and the others show.
#[test]
fn what_is_hidden_stays_hidden_through_undo_and_redo() {
    fn ctrl(e: &mut Editor, k: u16) {
        key(e, vk::CTRL, true);
        tap(e, k);
        key(e, vk::CTRL, false);
    }
    let hidden = |e: &Editor| e.doc.objects.iter().flat_map(|o| &o.points).filter(|p| p.hidden).count();
    let mut e = ed();
    rect(&mut e, 0.0);
    let at = |e: &Editor| e.doc.objects[0].points[0].y;
    let was = at(&e);
    mv(&mut e, 500.0, 700.0);
    key(&mut e, vk::SPACE, true);
    mv(&mut e, 500.0, 720.0);
    mv(&mut e, 500.0, 750.0);
    key(&mut e, vk::SPACE, false);
    assert_eq!(at(&e), was + 50.0);
    select_all(&mut e);
    hide(&mut e);
    assert_eq!((hidden(&e), e.hidden_count()), (4, 4));
    // The move was before.
    ctrl(&mut e, vk::Z);
    assert_eq!((at(&e), hidden(&e), e.hidden_count()), (was, 4, 4));
    ctrl(&mut e, vk::Y);
    assert_eq!((at(&e), hidden(&e), e.hidden_count()), (was + 50.0, 4, 4));
    // All back, and once more the step from before: they show.
    hide(&mut e);
    ctrl(&mut e, vk::Z);
    assert_eq!((at(&e), hidden(&e), e.hidden_count()), (was, 0, 0));
    // Something that is gone comes back as it went.
    select_all(&mut e);
    hide(&mut e);
    ctrl(&mut e, vk::Z);
    assert!(e.doc.objects.is_empty() && e.hidden_count() == 0);
    ctrl(&mut e, vk::Y);
    assert_eq!((e.doc.objects.len(), hidden(&e)), (1, e.hidden_count()));
    // The steps say what was done, and none of them is one to take back.
    let did: Vec<&str> = e.history.ops.iter().map(|o| &o.action[..]).filter(|a| ["hid", "showed"].contains(a)).collect();
    assert_eq!(did, ["hid", "showed", "hid"]);
}

#[test]
fn an_object_with_some_points_hidden_keeps_the_others_in_use_and_moves_whole() {
    let mut e = ed();
    rect(&mut e, 0.0);
    // The two upper corners hidden, one after the other (they add up).
    for x in [400.0, 600.0] {
        mv(&mut e, x, 440.0);
        key(&mut e, vk::ALT, true);
        tap(&mut e, vk::A);
        key(&mut e, vk::ALT, false);
        assert_eq!(e.selected().len(), 1);
        hide(&mut e);
    }
    assert_eq!(e.hidden_count(), 2);
    let o = e.doc.objects[0].clone();
    select_all(&mut e);
    assert_eq!(e.selected(), &[o.points[2].id, o.points[3].id]);
    // Tab+Y and Tab+Wheel up keep off them.
    key(&mut e, vk::TAB, true);
    wheel(&mut e, 1.0);
    key(&mut e, vk::TAB, false);
    assert_eq!(e.selected().len(), 2);
    // The edge between them takes no point; one with a point in sight does.
    mv(&mut e, 500.0, 440.0);
    assert!(e.hint.is_none());
    mv(&mut e, 600.0, 500.0);
    assert!(e.hint.is_some());
    // Space-drag moves the object whole.
    mv(&mut e, 500.0, 700.0);
    key(&mut e, vk::SPACE, true);
    for k in 1..=10 {
        mv(&mut e, 500.0, 700.0 + 5.0 * k as f64);
    }
    key(&mut e, vk::SPACE, false);
    for (a, b) in o.points.iter().zip(&e.doc.objects[0].points) {
        assert_eq!((b.x, b.y), (a.x, a.y + 50.0));
    }
    // A line's hidden end is not extended.
    let mut e = ed();
    bent_line(&mut e);
    select_all(&mut e);
    mv(&mut e, 500.0, 300.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    hide(&mut e);
    mv(&mut e, 525.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 600.0, 300.0);
    mv(&mut e, 700.0, 300.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects.len(), 2, "a new line");
}

#[test]
fn a_sticky_object_with_a_point_hidden_moves_whole_and_with_all_hidden_lets_the_pointer_through() {
    let mut e = ed();
    rect(&mut e, 0.0);
    e.doc.objects[0].sticky = true;
    let o = e.doc.objects[0].clone();
    mv(&mut e, 400.0, 440.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    hide(&mut e);
    mv(&mut e, 500.0, 500.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 520.0, 500.0);
    mv(&mut e, 550.0, 500.0);
    btn(&mut e, Btn::L, false);
    let dx = e.doc.objects[0].points[0].x - o.points[0].x;
    assert!(dx > 20.0);
    assert!(o.points.iter().zip(&e.doc.objects[0].points).all(|(a, b)| (b.x - a.x - dx).abs() < 1e-9 && a.y == b.y));
    assert!(!e.sticky_rects(4.0).is_empty());
    select_all(&mut e);
    hide(&mut e);
    assert_eq!(e.hidden_count(), 4);
    assert!(e.sticky_rects(4.0).is_empty());
}
