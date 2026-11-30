//! The plan's gestures, fed to the editor as input events.

use drawdoo_core::editor::{Art, Btn, Config, CursorShape, Effect, Editor, Input, NewColor, PointState, Ui, varied, vk};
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
    // 25 px right of the end: its insert zone (16 to 36 px). Press, move on, wheel up twice, let go.
    mv(&mut e, 725.0, 400.0);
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
    // New points, and the end it grew from (a middle point now), get the most curvature.
    assert!(e.doc.objects[0].points.iter().all(|p| p.curvature == 1.0));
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
    mv(&mut e, 325.0, 100.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 500.0, 100.0);
    key(&mut e, vk::A, false);
    mv(&mut e, 525.0, 100.0);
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
    // The pointer's moves are swallowed and handed over as distances; the editor places the pointer.
    assert!(e.effects.contains(&Effect::Relative(true)));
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
    assert!(e.effects.contains(&Effect::Relative(false)));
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
    mv(&mut e, 325.0, 100.0);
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

#[test]
fn line_ends_have_a_16_px_selection_zone_and_a_36_px_insert_zone() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (400.0, 400.0), (700.0, 400.0));
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    // 15 px from the end: selects it.
    mv(&mut e, 715.0, 400.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert_eq!(e.selected(), &[e.doc.objects[0].points[1].id]);
    // 40 px away: outside both zones, a new point.
    mv(&mut e, 740.0, 400.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert_eq!(e.doc.objects.len(), 2);
    // A middle point selects from 18 px; 20 px from the curve is still its insert zone (36 px).
    drag_btn(&mut e, Btn::L, (400.0, 800.0), (700.0, 800.0));
    mv(&mut e, 725.0, 800.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 1000.0, 800.0);
    key(&mut e, vk::A, false);
    let mid = e.doc.objects[2].points[1].id;
    mv(&mut e, 717.0, 800.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert_eq!(e.selected(), &[mid]);
    mv(&mut e, 550.0, 835.0);
    assert!(matches!(e.hint, Some(drawdoo_core::editor::Hint::Curve(_))));
}

#[test]
fn dragging_a_point_keeps_the_pointer_on_its_centre() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (400.0, 400.0), (700.0, 400.0));
    // Press 10 px beside the end, drag 50 px down.
    mv(&mut e, 710.0, 400.0);
    btn(&mut e, Btn::L, true);
    assert_eq!(e.cursor_shape(), CursorShape::Point);
    e.effects.clear();
    mv(&mut e, 710.0, 450.0);
    assert!(e.effects.contains(&Effect::Relative(true)));
    // The pointer is put on the point (700, 450), not 10 px beside it.
    assert!(e.effects.contains(&Effect::Warp(700, 450)), "{:?}", e.effects);
    // From now on the host hands over distances.
    e.input(Input::Delta { dx: 0.0, dy: 50.0 });
    assert!(e.effects.contains(&Effect::Warp(700, 500)));
    btn(&mut e, Btn::L, false);
    assert!(e.effects.contains(&Effect::Relative(false)));
    assert_eq!(xy(&e, 0), vec![(400.0, 400.0), (700.0, 500.0)]);
    assert_eq!((e.cursor.x, e.cursor.y), (700.0, 500.0));
}

#[test]
fn several_values_keep_moving_after_the_pointer_reaches_the_bar_end() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 500.0), (300.0, 500.0));
    // Thickness 2 at the start, 16 at the end.
    mv(&mut e, 300.0, 500.0);
    key(&mut e, vk::K2, true);
    mv(&mut e, 300.0, 500.0 - 300.0 * 14.0 / 29.0);
    key(&mut e, vk::K2, false);
    assert!((e.doc.objects[0].points[1].thickness - 16.0).abs() < 1e-6);
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::LCTRL, false);
    mv(&mut e, 800.0, 600.0);
    key(&mut e, vk::K2, true);
    assert_eq!(e.popup().unwrap().label, "Various");
    // Far up: the pointer stops at the bar's top, the values go on until both are 30.
    for _ in 0..20 {
        e.input(Input::Delta { dx: 0.0, dy: -40.0 });
    }
    assert_eq!(e.popup().unwrap().pointer, 1.0);
    let t: Vec<f64> = e.doc.objects[0].points.iter().map(|p| (p.thickness * 1000.0).round() / 1000.0).collect();
    assert_eq!(t, vec![30.0, 30.0]);
    // Back down: the values come down at once (the pointer was held at the top, not the values), each
    // by the same amount: the end, pushed past 30 first, stays there until the spread is back.
    e.input(Input::Delta { dx: 0.0, dy: 300.0 * 4.0 / 29.0 });
    let t: Vec<f64> = e.doc.objects[0].points.iter().map(|p| (p.thickness * 1000.0).round() / 1000.0).collect();
    assert_eq!(t, vec![26.0, 30.0]);
    // The pointer (the values' unclamped mean) comes back onto the bar only once that mean is below the top.
    assert_eq!(e.popup().unwrap().pointer, 1.0);
    e.input(Input::Delta { dx: 0.0, dy: 300.0 * 6.0 / 29.0 });
    assert!(e.popup().unwrap().pointer < 1.0);
    key(&mut e, vk::K2, false);
}

#[test]
fn alt_x_dissolves_a_point_and_its_neighbours_stay_joined() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (325.0, 100.0), (500.0, 100.0));
    assert_eq!(e.doc.objects[0].points.len(), 3);
    // Over the middle point (300, 100): Alt+X.
    mv(&mut e, 300.0, 100.0);
    key(&mut e, vk::LALT, true);
    tap(&mut e, vk::X);
    key(&mut e, vk::LALT, false);
    assert_eq!(e.doc.objects.len(), 1, "not split");
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (500.0, 100.0)]);
    assert_eq!(e.history.ops.last().unwrap().action, "dissolved");
}

#[test]
fn shift_x_held_dissolves_the_least_useful_points_every_half_second() {
    let mut e = ed();
    // A free-hand wave: several points.
    mv(&mut e, 100.0, 300.0);
    key(&mut e, vk::Q, true);
    for k in 0..=400 {
        let x = 100.0 + k as f64 * 2.0;
        mv(&mut e, x, 300.0 + 60.0 * (x / 90.0).sin());
    }
    key(&mut e, vk::Q, false);
    let n0 = e.doc.objects[0].points.len();
    assert!(n0 >= 6, "{n0}");
    // The free line's last point is active. Shift+X, held for half a second.
    key(&mut e, vk::LSHIFT, true);
    key(&mut e, vk::X, true);
    assert_eq!(e.doc.objects[0].points.len(), n0 - 1);
    let next = e.next_tick().unwrap();
    assert_eq!(next, e.now + 500);
    e.now = next;
    e.tick();
    assert_eq!(e.doc.objects[0].points.len(), n0 - 2);
    key(&mut e, vk::X, false);
    key(&mut e, vk::LSHIFT, false);
    assert!(e.next_tick().is_none());
    let op = e.history.ops.last().unwrap();
    assert_eq!(op.action, "simplified");
    assert!(op.note.starts_with("dissolved the 2 least useful points of free-1"), "{}", op.note);
    // The ends stay.
    assert_eq!(xy(&e, 0)[0], (100.0, 300.0));
}

#[test]
fn space_and_a_drag_move_the_nearest_object_whatever_is_selected() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (100.0, 400.0), (300.0, 400.0));
    // The second line's end is selected; Space near the first line, drag.
    mv(&mut e, 200.0, 150.0);
    key(&mut e, vk::SPACE, true);
    mv(&mut e, 220.0, 170.0);
    mv(&mut e, 250.0, 200.0);
    key(&mut e, vk::SPACE, false);
    assert_eq!(xy(&e, 0), vec![(150.0, 150.0), (350.0, 150.0)]);
    assert_eq!(xy(&e, 1), vec![(100.0, 400.0), (300.0, 400.0)]);
    assert_eq!(e.selected(), &[e.doc.objects[1].points[1].id], "the selection stays");
    assert_eq!(e.history.ops.last().unwrap().note, "moved line-1 (Space)");
}

#[test]
fn tab_mbutton_selects_whole_objects_and_space_n_shows_their_names() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    assert_eq!(e.selected().len(), 1);
    key(&mut e, vk::TAB, true);
    btn(&mut e, Btn::M, true);
    btn(&mut e, Btn::M, false);
    key(&mut e, vk::TAB, false);
    assert_eq!(e.selected().len(), 2);
    assert_eq!(e.doc.objects[0].points.len(), 2, "MButton with Tab deletes nothing");
    // Space+N: names on; a selected object shows its name, and stops when nothing of it is selected.
    let ops = e.history.ops.len();
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::N);
    key(&mut e, vk::SPACE, false);
    assert!(e.names);
    assert_eq!(e.history.ops.len(), ops, "a view setting, not an edit");
    let o = e.doc.objects[0].clone();
    assert!(e.name_shown(&o));
    let v0 = e.draw_version;
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert!(!e.name_shown(&o));
    assert!(e.draw_version > v0, "the drawing is drawn again without the name");
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::N);
    key(&mut e, vk::SPACE, false);
    assert!(!e.names);
}

#[test]
fn esc_in_batch_mode_only_leaves_it_and_alt_dissolves_under_the_circle() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (325.0, 100.0), (500.0, 100.0));
    tap(&mut e, vk::C);
    mv(&mut e, 300.0, 100.0);
    key(&mut e, vk::LALT, true);
    key(&mut e, vk::LALT, false);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (500.0, 100.0)]);
    assert_eq!(e.history.ops.last().unwrap().action, "dissolved");
    tap(&mut e, vk::ESC);
    assert!(e.batch.is_none());
    assert!(!e.effects.contains(&Effect::Deactivate { hide: true }));
    tap(&mut e, vk::ESC);
    assert!(e.effects.contains(&Effect::Deactivate { hide: true }));
}

#[test]
fn tab_1_says_which_layer_the_object_is_on() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (100.0, 400.0), (300.0, 400.0));
    drag_btn(&mut e, Btn::L, (100.0, 700.0), (300.0, 700.0));
    // Select the first line (the bottom one), move it up.
    mv(&mut e, 300.0, 100.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::K1);
    key(&mut e, vk::TAB, false);
    assert_eq!(e.toast.as_ref().unwrap().0, "moved line-1 up in the layer stack: layer 2 of 3");
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::K1);
    tap(&mut e, vk::K1);
    key(&mut e, vk::TAB, false);
    assert_eq!(e.toast.as_ref().unwrap().0, "line-1 layer 3 of 3 (already at the top)");
}

#[test]
fn the_selection_summary_names_the_object_with_the_active_point() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    let s = e.selection_summary();
    assert_eq!(s["active"]["name"], "line-1");
    assert_eq!(s["active"]["index"], 1);
    assert_eq!(s["selected"][0]["selected"], 1);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert!(e.selection_summary()["active"].is_null());
}

#[test]
fn unselected_points_show_near_the_pointer_only() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    let o = e.doc.objects[0].clone();
    // The start is unselected: hidden 100 px away (and off the line), 6 px at 70 px, 12 px inside its
    // selection zone.
    mv(&mut e, 200.0, 200.0);
    assert_eq!(e.mark_size(&o, 0), 0.0);
    mv(&mut e, 170.0, 100.0);
    assert!((e.mark_size(&o, 0) - 6.0).abs() < 1e-9);
    mv(&mut e, 110.0, 100.0);
    assert_eq!(e.mark_size(&o, 0), 12.0);
    // The selected end: 16 px wherever the pointer is.
    assert_eq!(e.mark_size(&o, 1), 16.0);
}

#[test]
fn the_cheat_sheet_goes_on_the_side_with_less_drawing() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1040.0];
    drag_btn(&mut e, Btn::L, (1500.0, 100.0), (1800.0, 300.0));
    e.toggle_cheat();
    assert!(e.cheat);
    assert!(!e.cheat_right, "the drawing is on the right");
    e.toggle_cheat();
    assert!(!e.cheat);
}

#[test]
fn selecting_redraws_the_drawing_only_while_names_are_on() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    let v0 = e.draw_version;
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert_eq!(e.draw_version, v0, "points are on the editing layer");
    // Moving the pointer over empty screen draws nothing again.
    mv(&mut e, 900.0, 900.0);
    e.dirty = false;
    mv(&mut e, 950.0, 900.0);
    assert!(!e.dirty);
    // Near a point it does (the point grows as the pointer comes).
    mv(&mut e, 150.0, 140.0);
    assert!(e.dirty);
}

#[test]
fn in_a_curves_insert_zone_all_its_points_show_and_no_others() {
    let mut e = ed();
    // A long line with a middle point far from where the pointer will be, and another line nearby.
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (900.0, 100.0));
    drag_btn(&mut e, Btn::L, (925.0, 100.0), (1300.0, 100.0));
    drag_btn(&mut e, Btn::L, (500.0, 160.0), (700.0, 160.0));
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    let long = e.doc.objects[0].clone();
    let other = e.doc.objects[1].clone();
    // 10 px under the long line, at x 600: its insert zone (the green dot).
    mv(&mut e, 600.0, 110.0);
    assert_eq!(e.hover_curve(), Some(long.id));
    for i in 0..long.points.len() {
        assert!(e.mark_size(&long, i) >= 6.0, "point {i} of the long line shows");
    }
    // The other line's start (500, 160) is 50 px away, but hidden.
    assert_eq!(e.mark_size(&other, 0), 0.0);
    // Tab+LButton: every point of the nearest object, nothing else.
    key(&mut e, vk::TAB, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::TAB, false);
    assert_eq!(e.selected().len(), long.points.len());
    assert!(long.points.iter().all(|p| e.point_state(p.id) != PointState::Unselected));
}

#[test]
fn a_short_free_line_keeps_a_middle_point() {
    let mut e = ed();
    mv(&mut e, 100.0, 100.0);
    key(&mut e, vk::Q, true);
    for k in 1..=6 {
        mv(&mut e, 100.0 + k as f64 * 2.0, 100.0);
    }
    key(&mut e, vk::Q, false);
    let o = &e.doc.objects[0];
    assert_eq!(o.points.len(), 3);
    assert_eq!(o.points.iter().map(|p| p.thickness).collect::<Vec<_>>(), vec![1.0, 4.0, 1.0]);
}

#[test]
fn space_while_drawing_a_square_moves_it_and_the_wheel_still_rounds_it() {
    let mut e = ed();
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::S, true);
    mv(&mut e, 550.0, 550.0);
    // Space: the square follows the pointer instead of growing.
    key(&mut e, vk::SPACE, true);
    mv(&mut e, 600.0, 580.0);
    mv(&mut e, 650.0, 600.0);
    e.input(Input::Wheel { notches: 3.0 });
    key(&mut e, vk::SPACE, false);
    // Let go of Space: it grows again, from where it is now.
    mv(&mut e, 660.0, 610.0);
    key(&mut e, vk::S, false);
    let o = &e.doc.objects[0];
    // Centre moved by (100, 50) to (600, 550); half size 50 + 10.
    assert_eq!(xy(&e, 0), vec![(540.0, 490.0), (660.0, 490.0), (660.0, 610.0), (540.0, 610.0)]);
    assert!(o.points[0].curvature > Config::default().rect_curvature, "the wheel worked while moving");
}

#[test]
fn shift_x_keeps_a_free_line_smooth() {
    let mut e = ed();
    let wave = |x: f64| 300.0 + 60.0 * (x / 90.0).sin() + 25.0 * (x / 37.0).cos();
    mv(&mut e, 100.0, wave(100.0));
    key(&mut e, vk::Q, true);
    for k in 0..=400 {
        let x = 100.0 + k as f64 * 2.0;
        mv(&mut e, x, wave(x));
    }
    key(&mut e, vk::Q, false);
    for _ in 0..4 {
        key(&mut e, vk::LSHIFT, true);
        tap(&mut e, vk::X);
        key(&mut e, vk::LSHIFT, false);
    }
    let o = &e.doc.objects[0];
    let n = o.points.len();
    assert!(o.points[1..n - 1].iter().all(|p| p.curvature >= 0.5), "{:?}", o.points.iter().map(|p| p.curvature).collect::<Vec<_>>());
}

#[test]
fn f5_and_f6_switch_the_art_and_f4_the_colour_of_new_objects() {
    let mut e = ed();
    let v0 = e.draw_version;
    tap(&mut e, vk::F5);
    assert_eq!(e.art, Art::Glitch);
    assert!(e.draw_version > v0);
    tap(&mut e, vk::F6);
    assert_eq!(e.art, Art::Scribbles);
    tap(&mut e, vk::F6);
    assert_eq!(e.art, Art::None);
    // F4: the previous object's colour, then varied, then the default again.
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    e.doc.objects[0].color = [200.0, 80.0, 80.0, 100.0];
    tap(&mut e, vk::F4);
    assert_eq!(e.new_color, NewColor::Previous);
    drag_key(&mut e, vk::Z, (100.0, 300.0), (300.0, 300.0));
    assert_eq!(e.doc.objects[1].color, [200.0, 80.0, 80.0, 100.0]);
    tap(&mut e, vk::F4);
    assert_eq!(e.new_color, NewColor::Varied);
    drag_key(&mut e, vk::D, (500.0, 500.0), (600.0, 560.0));
    // The padlock is locked: the hue only, a fifth of the way round.
    assert_eq!(e.doc.objects[2].color, [272.0, 80.0, 80.0, 100.0]);
    e.color_locked = false;
    drag_btn(&mut e, Btn::L, (100.0, 700.0), (300.0, 700.0));
    assert_eq!(e.doc.objects[3].color, varied([272.0, 80.0, 80.0, 100.0], false));
    assert_eq!(e.doc.objects[3].color, [344.0, 100.0, 100.0, 100.0]);
    tap(&mut e, vk::F4);
    assert_eq!(e.new_color, NewColor::Default);
    drag_btn(&mut e, Btn::L, (100.0, 900.0), (300.0, 900.0));
    assert_eq!(e.doc.objects[4].color, drawdoo_core::model::DEFAULT_COLOR);
}

#[test]
fn the_curvature_bar_runs_from_minus_one_to_one() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 500.0), (300.0, 500.0));
    mv(&mut e, 325.0, 500.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 500.0, 400.0);
    key(&mut e, vk::A, false);
    // The middle point (300, 500), curvature 1: the pointer at the bar's top.
    mv(&mut e, 300.0, 500.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    mv(&mut e, 700.0, 600.0);
    key(&mut e, vk::K1, true);
    let bar = e.popup().unwrap();
    assert_eq!((bar.pointer, bar.label.as_str()), (1.0, "1.00"));
    // Half way down: curvature 0; all the way: -1, a pinch.
    e.input(Input::Delta { dx: 0.0, dy: 150.0 });
    assert_eq!(e.popup().unwrap().label, "0.00");
    e.input(Input::Delta { dx: 0.0, dy: 150.0 });
    assert_eq!(e.popup().unwrap().label, "-1.00");
    key(&mut e, vk::K1, false);
    assert_eq!(e.doc.objects[0].points[1].curvature, -1.0);
    // The rectangle's wheel goes below 0 too.
    mv(&mut e, 900.0, 300.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 1000.0, 360.0);
    e.input(Input::Wheel { notches: -5.0 });
    key(&mut e, vk::D, false);
    let r = e.doc.objects.last().unwrap();
    assert!(r.points.iter().all(|p| (p.curvature - (Config::default().rect_curvature - 0.5)).abs() < 1e-9));
    assert_eq!(r.kind, Kind::Rectangle);
}

#[test]
fn keys_while_drawing_give_the_wheel_another_job_and_again_take_it_back() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    mv(&mut e, 400.0, 400.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 500.0, 400.0);
    mv(&mut e, 600.0, 400.0);
    // 2: thickness, in proportion, of all its points.
    tap(&mut e, vk::K2);
    e.input(Input::Wheel { notches: 2.0 });
    let t: Vec<f64> = e.doc.objects[0].points.iter().map(|p| (p.thickness * 1000.0).round() / 1000.0).collect();
    assert_eq!(t, vec![2.42, 2.42]);
    assert_eq!(e.doc.objects[0].points.len(), 2, "no bend while the wheel does thickness");
    // R: a quarter turn about its middle (wheel up: counterclockwise); the pointer goes to the tip.
    tap(&mut e, vk::R);
    e.effects.clear();
    e.input(Input::Wheel { notches: 18.0 });
    assert_eq!(xy(&e, 0), vec![(500.0, 500.0), (500.0, 300.0)]);
    assert!(e.effects.contains(&Effect::Warp(500, 300)), "{:?}", e.effects);
    assert_eq!((e.cursor.x, e.cursor.y), (500.0, 300.0));
    // It goes on from there: the tip follows the pointer.
    mv(&mut e, 520.0, 280.0);
    assert_eq!(xy(&e, 0)[1], (520.0, 280.0));
    // R again: the wheel bends the new segment again (the usual).
    tap(&mut e, vk::R);
    e.input(Input::Wheel { notches: 1.0 });
    assert_eq!(e.doc.objects[0].points.len(), 3);
    key(&mut e, vk::A, false);
    let op = e.history.ops.last().unwrap();
    assert_eq!(op.note, "drew line-1 (wheel: thickness, turn)");
    // 3 while drawing a rectangle: its hue (the padlock is locked: S and V 80).
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 1000.0, 650.0);
    tap(&mut e, vk::K3);
    e.input(Input::Wheel { notches: 3.0 });
    // E: bigger, about its centre.
    tap(&mut e, vk::E);
    e.input(Input::Wheel { notches: 2.0 });
    key(&mut e, vk::D, false);
    let r = e.doc.objects.last().unwrap();
    assert_eq!(r.color, [30.0, 80.0, 80.0, 100.0]);
    let k = 1.06f64.powi(2);
    assert_eq!(xy(&e, e.doc.objects.len() - 1)[2], ((900.0 + 100.0 * k).round(), (600.0 + 50.0 * k).round()));
}

#[test]
fn holding_a_key_while_dragging_points_changes_them_with_the_wheel_while_held() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    // Press on the end, hold 2, wheel up once, let 2 go: back to the usual; the press became a drag.
    mv(&mut e, 300.0, 100.0);
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::K2, true);
    e.input(Input::Wheel { notches: 1.0 });
    key(&mut e, vk::K2, false);
    e.input(Input::Wheel { notches: 1.0 });
    btn(&mut e, Btn::L, false);
    let t: Vec<f64> = e.doc.objects[0].points.iter().map(|p| (p.thickness * 1000.0).round() / 1000.0).collect();
    assert_eq!(t, vec![2.0, 2.2], "only the selected point, only while 2 was held");
    let op = e.history.ops.last().unwrap();
    assert_eq!((op.action.as_str(), op.note.as_str()), ("moved", "moved 1 point of line-1 (wheel: thickness)"));
    // Both points selected, LButton held on one: R held turns them about their centre.
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::LCTRL, false);
    mv(&mut e, 300.0, 100.0);
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::R, true);
    e.input(Input::Wheel { notches: 18.0 });
    key(&mut e, vk::R, false);
    btn(&mut e, Btn::L, false);
    assert_eq!(xy(&e, 0), vec![(200.0, 200.0), (200.0, 0.0)]);
}

#[test]
fn a_corner_far_from_its_curve_can_be_clicked() {
    // The user's "unselectable-points" (drawdoo-00004): an ellipse whose corners were dragged far out.
    let mut e = ed();
    let mut o = drawdoo_core::model::Object::new(1, Kind::Ellipse, 0);
    o.closed = true;
    o.points = [(364.0, 624.0), (866.0, 447.0), (313.0, 885.0), (250.0, 504.0)]
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| drawdoo_core::model::Point { id: 394 + i as u64, x, y, thickness: 2.0, curvature: 1.0, created: 0, modified: 0 })
        .collect();
    e.doc.objects.push(o);
    e.doc.ids = drawdoo_core::model::Ids { next_object: 2, next_point: 400 };
    for (x, y, id) in [(866.0, 447.0, 395), (313.0, 885.0, 396)] {
        mv(&mut e, x + 3.0, y - 2.0);
        btn(&mut e, Btn::L, true);
        btn(&mut e, Btn::L, false);
        assert_eq!(e.selected(), &[id]);
    }
}
