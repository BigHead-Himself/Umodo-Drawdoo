//! The plan's gestures, fed to the editor as input events.

use drawdoo_core::editor::{Btn, Config, Effect, Editor, Input, PointState, Ui, vk};
use drawdoo_core::model::{Doc, Kind, Space};

fn ed() -> Editor {
    let doc = Doc::new(1, "drawdoo-00001".into(), 0, Space::default());
    let mut e = Editor::new(doc, Vec::new(), Config::default());
    e.now = 1_000_000;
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

/// Presses at `a`, moves to `b` in steps, lets go.
fn drag_btn(e: &mut Editor, b: Btn, a: (f64, f64), to: (f64, f64)) {
    mv(e, a.0, a.1);
    btn(e, b, true);
    for k in 1..=10 {
        let t = k as f64 / 10.0;
        mv(e, a.0 + (to.0 - a.0) * t, a.1 + (to.1 - a.1) * t);
    }
    btn(e, b, false);
}

fn drag_key(e: &mut Editor, k: u16, a: (f64, f64), to: (f64, f64)) {
    mv(e, a.0, a.1);
    key(e, k, true);
    for s in 1..=10 {
        let t = s as f64 / 10.0;
        mv(e, a.0 + (to.0 - a.0) * t, a.1 + (to.1 - a.1) * t);
    }
    key(e, k, false);
}

fn xy(e: &Editor, oi: usize) -> Vec<(f64, f64)> {
    e.doc.objects[oi].points.iter().map(|p| (p.x.round(), p.y.round())).collect()
}

#[test]
fn a_click_in_the_outer_zone_leaves_a_point_and_a_drag_a_line() {
    let mut e = ed();
    mv(&mut e, 100.0, 100.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert_eq!(e.doc.objects.len(), 1);
    assert_eq!(e.doc.objects[0].name, "point-1");
    drag_btn(&mut e, Btn::L, (400.0, 400.0), (700.0, 400.0));
    assert_eq!(e.doc.objects.len(), 2);
    let line = &e.doc.objects[1];
    assert_eq!((line.kind, line.name.as_str()), (Kind::Line, "line-2"));
    assert_eq!(xy(&e, 1), vec![(400.0, 400.0), (700.0, 400.0)]);
    // The new end is the selected, active point.
    assert_eq!(e.point_state(line.points[1].id), PointState::Active);
    assert_eq!(e.point_state(line.points[0].id), PointState::Unselected);
    assert_eq!(e.history.ops.len(), 2);
    assert!(e.effects.contains(&Effect::Saved));
}

#[test]
fn an_extremity_extends_and_the_wheel_bends_the_new_segment() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (400.0, 400.0), (700.0, 400.0));
    // 40 px right of the end: its insert zone. Press, move on, wheel up twice, let go.
    mv(&mut e, 740.0, 400.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 900.0, 400.0);
    e.input(Input::Wheel { notches: 2.0 });
    key(&mut e, vk::A, false);
    let pts = xy(&e, 0);
    assert_eq!(pts.len(), 4, "{pts:?}");
    assert_eq!(pts[3], (900.0, 400.0));
    // The middle point sits half way, moved up (left of a line drawn rightwards) by 2 x 4 % of 200 px.
    assert_eq!(pts[2], (800.0, 384.0));
    assert_eq!(e.doc.objects[0].points[2].curvature, 1.0);
}

#[test]
fn a_press_on_the_curve_inserts_a_point_there() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (500.0, 100.0));
    drag_btn(&mut e, Btn::L, (300.0, 110.0), (300.0, 200.0));
    assert_eq!(e.doc.objects.len(), 1);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (300.0, 190.0), (500.0, 100.0)]);
}

#[test]
fn ctrl_after_the_press_locks_the_axis() {
    let mut e = ed();
    mv(&mut e, 100.0, 100.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 200.0, 130.0);
    key(&mut e, vk::LCTRL, true);
    mv(&mut e, 300.0, 140.0);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::LCTRL, false);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (300.0, 100.0)]);
}

#[test]
fn space_a_ignores_insert_zones_and_space_may_be_let_go() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (500.0, 100.0));
    // Right on the line's curve: Space+A starts a new object anyway; Space let go half way.
    mv(&mut e, 300.0, 105.0);
    key(&mut e, vk::SPACE, true);
    key(&mut e, vk::A, true);
    key(&mut e, vk::SPACE, false);
    mv(&mut e, 300.0, 300.0);
    key(&mut e, vk::A, false);
    assert_eq!(e.doc.objects.len(), 2);
    assert_eq!(xy(&e, 1), vec![(300.0, 105.0), (300.0, 300.0)]);
}

#[test]
fn z_draws_an_arrow_with_its_thickness_preset() {
    let mut e = ed();
    drag_key(&mut e, vk::Z, (100.0, 500.0), (500.0, 500.0));
    let a = &e.doc.objects[0];
    assert_eq!((a.kind, a.arrow, a.points.len()), (Kind::Arrow, true, 3));
    let t: Vec<f64> = a.points.iter().map(|p| p.thickness).collect();
    assert_eq!(t, vec![1.0, 3.2, 4.0]);
    assert_eq!(e.history.ops[0].note, "drew arrow-1");
    assert_eq!(e.point_state(a.points[2].id), PointState::Active);
    // Space+Z: back to a line.
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::Z);
    key(&mut e, vk::SPACE, false);
    assert!(!e.doc.objects[0].arrow);
}

#[test]
fn d_grows_a_rectangle_from_its_centre_and_the_wheel_makes_it_an_ellipse() {
    let mut e = ed();
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 550.0);
    e.input(Input::Wheel { notches: 9.0 });
    key(&mut e, vk::D, false);
    let o = &e.doc.objects[0];
    assert_eq!((o.kind, o.name.as_str(), o.closed), (Kind::Ellipse, "ellipse-1", true));
    assert_eq!(xy(&e, 0), vec![(400.0, 450.0), (600.0, 450.0), (600.0, 550.0), (400.0, 550.0)]);
    assert!(o.points.iter().all(|p| p.curvature == 1.0));
    // All four corners are selected: a drag inside moves the whole shape.
    drag_btn(&mut e, Btn::L, (500.0, 500.0), (520.0, 530.0));
    assert_eq!(xy(&e, 0)[0], (420.0, 480.0));
}

#[test]
fn space_s_grows_a_square_from_its_corner_and_s_remembers_its_rounding() {
    let mut e = ed();
    mv(&mut e, 100.0, 100.0);
    key(&mut e, vk::SPACE, true);
    key(&mut e, vk::S, true);
    mv(&mut e, 180.0, 150.0);
    e.input(Input::Wheel { notches: 2.0 });
    key(&mut e, vk::S, false);
    key(&mut e, vk::SPACE, false);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (180.0, 100.0), (180.0, 180.0), (100.0, 180.0)]);
    assert_eq!(e.doc.objects[0].kind, Kind::Square);
    let c = e.doc.objects[0].points[0].curvature;
    assert!((c - 0.35).abs() < 1e-9, "{c}");
    drag_key(&mut e, vk::S, (500.0, 500.0), (550.0, 550.0));
    assert!((e.doc.objects[1].points[0].curvature - 0.35).abs() < 1e-9);
}

#[test]
fn q_draws_a_free_line_fitted_to_few_points() {
    let mut e = ed();
    mv(&mut e, 300.0, 200.0);
    key(&mut e, vk::Q, true);
    for k in 0..=300 {
        let a = k as f64 / 300.0 * std::f64::consts::TAU * 0.9;
        mv(&mut e, 200.0 + 100.0 * a.cos(), 200.0 + 100.0 * a.sin());
    }
    key(&mut e, vk::Q, false);
    let o = &e.doc.objects[0];
    assert_eq!((o.kind, o.name.as_str()), (Kind::Free, "free-1"));
    assert!(o.points.len() > 4 && o.points.len() < 30, "{}", o.points.len());
    assert_eq!(o.points[0].thickness, 1.0);
    assert_eq!(o.points[1].thickness, 4.0);
    assert!(!e.history.ops[0].path.is_empty(), "the raw stroke is kept for Mindoo");
}

#[test]
fn x_deletes_the_selection_or_the_point_under_the_pointer_and_undo_brings_them_back() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (100.0, 400.0), (300.0, 400.0));
    // The second line's end is selected. X over the first line's start: that point alone goes.
    mv(&mut e, 100.0, 100.0);
    tap(&mut e, vk::X);
    assert_eq!(e.doc.objects.len(), 2);
    assert_eq!(e.doc.objects[0].points.len(), 1, "the other end stays as a lone point");
    assert_eq!(e.selected().len(), 1, "the selection stays");
    // X elsewhere: the selected point goes.
    mv(&mut e, 900.0, 900.0);
    tap(&mut e, vk::X);
    assert_eq!(e.doc.objects[1].points.len(), 1);
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::Z);
    tap(&mut e, vk::Z);
    key(&mut e, vk::LCTRL, false);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (300.0, 100.0)]);
    assert_eq!(xy(&e, 1), vec![(100.0, 400.0), (300.0, 400.0)]);
    let acts: Vec<&str> = e.history.ops.iter().map(|o| o.action.as_str()).collect();
    assert_eq!(acts, vec!["drew", "drew", "deleted-points", "deleted-points", "undo", "undo"]);
}

#[test]
fn dragging_with_x_deletes_every_point_it_crosses() {
    let mut e = ed();
    for x in [100.0, 200.0, 300.0] {
        mv(&mut e, x, 100.0);
        btn(&mut e, Btn::L, true);
        btn(&mut e, Btn::L, false);
    }
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert!(e.selected().is_empty());
    drag_btn(&mut e, Btn::M, (50.0, 100.0), (350.0, 100.0));
    assert!(e.doc.objects.is_empty());
}

#[test]
fn space_x_deletes_a_segment_and_splits_the_line() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    mv(&mut e, 340.0, 100.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 500.0, 100.0);
    key(&mut e, vk::A, false);
    mv(&mut e, 540.0, 100.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 700.0, 100.0);
    key(&mut e, vk::A, false);
    assert_eq!(e.doc.objects[0].points.len(), 4);
    // The middle segment (300 -> 500).
    mv(&mut e, 400.0, 110.0);
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::X);
    key(&mut e, vk::SPACE, false);
    assert_eq!(e.doc.objects.len(), 2);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (300.0, 100.0)]);
    assert_eq!(xy(&e, 1), vec![(500.0, 100.0), (700.0, 100.0)]);
    assert_eq!(e.doc.objects[1].name, "line-2");
}

#[test]
fn the_thickness_bar_follows_the_pointer_and_esc_puts_it_back() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 500.0), (300.0, 500.0));
    mv(&mut e, 600.0, 600.0);
    key(&mut e, vk::K2, true);
    assert!(matches!(e.effects.iter().find(|x| matches!(x, Effect::Clip(Some(_)))), Some(_)));
    let bar = e.popup().unwrap();
    // Thickness 2 of 1..30: the pointer a 29th of the way up.
    assert!((bar.pointer - 1.0 / 29.0).abs() < 1e-9);
    mv(&mut e, 600.0, 600.0 - 300.0 * 8.0 / 29.0);
    key(&mut e, vk::K2, false);
    assert!((e.doc.objects[0].points[1].thickness - 10.0).abs() < 1e-6);
    mv(&mut e, 600.0, 600.0);
    key(&mut e, vk::K2, true);
    mv(&mut e, 600.0, 400.0);
    tap(&mut e, vk::ESC);
    key(&mut e, vk::K2, false);
    assert!((e.doc.objects[0].points[1].thickness - 10.0).abs() < 1e-6);
    assert!(e.effects.contains(&Effect::Clip(None)));
}

#[test]
fn f_joins_two_lines_and_closes_one() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (500.0, 100.0), (400.0, 300.0));
    // Select the first line's end and the second's start (Ctrl+LButton adds), then F.
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    mv(&mut e, 500.0, 100.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    mv(&mut e, 300.0, 100.0);
    key(&mut e, vk::LCTRL, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::LCTRL, false);
    tap(&mut e, vk::F);
    assert_eq!(e.doc.objects.len(), 1);
    assert_eq!(e.doc.objects[0].name, "line-1", "the name of the object with the active point");
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (300.0, 100.0), (500.0, 100.0), (400.0, 300.0)]);
    tap(&mut e, vk::F);
    assert!(e.doc.objects[0].closed);
}

#[test]
fn copy_and_paste_the_selected_points_only() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    mv(&mut e, 340.0, 100.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 500.0, 100.0);
    key(&mut e, vk::A, false);
    // Select the last two points (300, 500) with Shift, copy, paste at (1000, 600).
    mv(&mut e, 300.0, 100.0);
    key(&mut e, vk::SHIFT, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::SHIFT, false);
    assert_eq!(e.selected().len(), 2);
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::C);
    mv(&mut e, 1000.0, 600.0);
    tap(&mut e, vk::V);
    key(&mut e, vk::LCTRL, false);
    assert_eq!(e.doc.objects.len(), 2);
    assert_eq!(xy(&e, 1), vec![(900.0, 600.0), (1100.0, 600.0)]);
    assert_eq!(e.doc.objects[1].name, "line-2");
}

#[test]
fn batch_mode_selects_what_the_circle_passes_over() {
    let mut e = ed();
    for x in [100.0, 150.0, 400.0] {
        mv(&mut e, x, 100.0);
        btn(&mut e, Btn::L, true);
        btn(&mut e, Btn::L, false);
    }
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    tap(&mut e, vk::C);
    assert!(e.batch.is_some());
    // Other keys are inert in batch mode.
    tap(&mut e, vk::D);
    drag_key(&mut e, vk::A, (100.0, 100.0), (160.0, 100.0));
    assert_eq!(e.selected().len(), 2);
    tap(&mut e, vk::C);
    assert!(e.batch.is_none());
}

#[test]
fn vkc0_alone_opens_the_align_menu_and_a_key_chooses() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 150.0));
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::LCTRL, false);
    tap(&mut e, vk::OEM3);
    assert!(matches!(e.ui, Ui::Align(_)));
    tap(&mut e, vk::W); // same Y as the active point
    assert!(matches!(e.ui, Ui::None));
    let ys: Vec<f64> = e.doc.objects[0].points.iter().map(|p| p.y).collect();
    assert_eq!(ys[0], ys[1]);
}

#[test]
fn renaming_an_object_with_n() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 150.0));
    tap(&mut e, vk::N);
    assert!(e.wants_text());
    for c in "fat slider".chars() {
        e.input(Input::Char(c));
    }
    tap(&mut e, vk::ENTER);
    assert_eq!(e.doc.objects[0].name, "fat slider");
    assert!(e.doc.objects[0].renamed);
}

#[test]
fn esc_with_nothing_under_way_deactivates_and_hides() {
    let mut e = ed();
    tap(&mut e, vk::ESC);
    assert!(e.effects.contains(&Effect::Deactivate { hide: true }));
}
