//! The plan's gestures, fed to the editor as input events.

use drawdoo_edit::editor::{Art, Btn, Config, CursorShape, Defaults, Effect, Editor, Group, Input, Loupe, PointState, RecentFile, Ui, vary_color, vk};
use drawdoo_edit::model::{Doc, Kind, PointExt, Space};

fn ed() -> Editor {
    let doc = Doc::new("drawdoo-00001".into(), 0, Space::default());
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

/// Presses at `a`, moves to `b` in steps, lets go; an object being created is then ended with a click
/// (creating stays on when the key or button goes up).
fn drag_btn(e: &mut Editor, b: Btn, a: (f64, f64), to: (f64, f64)) {
    mv(e, a.0, a.1);
    btn(e, b, true);
    for k in 1..=10 {
        let t = k as f64 / 10.0;
        mv(e, a.0 + (to.0 - a.0) * t, a.1 + (to.1 - a.1) * t);
    }
    btn(e, b, false);
    end_creating(e);
}

/// An Lmouse click where the pointer is, if an object is being created.
fn end_creating(e: &mut Editor) {
    if e.creating() {
        btn(e, Btn::L, true);
        btn(e, Btn::L, false);
    }
}

fn drag_key(e: &mut Editor, k: u16, a: (f64, f64), to: (f64, f64)) {
    mv(e, a.0, a.1);
    key(e, k, true);
    for s in 1..=10 {
        let t = s as f64 / 10.0;
        mv(e, a.0 + (to.0 - a.0) * t, a.1 + (to.1 - a.1) * t);
    }
    key(e, k, false);
    end_creating(e);
}

/// A point's roundness as the bar's fraction (the mean of its two sides).
fn round_frac(e: &Editor, oi: usize, pi: usize) -> f64 {
    let o = &e.doc.objects[oi];
    let g = o.gpts();
    let c = o.is_closed_shape();
    (drawdoo_edit::geom::fraction_of(&g, c, pi, 0) + drawdoo_edit::geom::fraction_of(&g, c, pi, 1)) / 2.0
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
    end_creating(&mut e);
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
    end_creating(&mut e);
    let pts = xy(&e, 0);
    assert_eq!(pts.len(), 4, "{pts:?}");
    assert_eq!(pts[3], (900.0, 400.0));
    // The middle point sits half way, moved up (left of a line drawn rightwards) by 2 x 4 % of 200 px.
    assert_eq!(pts[2], (800.0, 384.0));
    assert_eq!(e.doc.objects[0].points[2].curvature, 1.0, "the bend's middle point is smooth");
    // The line was never bent: sharp ends; the extension goes on as it was (sharp).
    let c: Vec<f64> = e.doc.objects[0].points.iter().map(|p| p.curvature).collect();
    assert_eq!(c, vec![0.0, 0.0, 1.0, 0.0]);
}

#[test]
fn a_press_on_the_curve_inserts_a_point_there() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (500.0, 100.0));
    // Pressed 10 px off the curve: the point goes on the curve (the green dot) and the pointer with it,
    // so the drag carries it to where the pointer goes.
    mv(&mut e, 300.0, 110.0);
    btn(&mut e, Btn::L, true);
    assert_eq!(e.effects.last(), Some(&Effect::Warp(300, 100)));
    assert_eq!(xy(&e, 0)[1], (300.0, 100.0));
    mv(&mut e, 300.0, 200.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects.len(), 1);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (300.0, 200.0), (500.0, 100.0)]);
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
    end_creating(&mut e);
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
    end_creating(&mut e);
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
    // D starts with even roundness (all the way: a stadium); 2 tapped makes it free: the ellipse.
    tap(&mut e, vk::K2);
    e.input(Input::Wheel { notches: 9.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let o = &e.doc.objects[0];
    assert_eq!((o.kind, o.name.as_str(), o.closed), (Kind::Ellipse, "ellipse-1", true));
    assert_eq!(xy(&e, 0), vec![(400.0, 450.0), (600.0, 450.0), (600.0, 550.0), (400.0, 550.0)]);
    // Sharp corners rounded all the way, each side by itself: half of each side.
    assert!(o.points.iter().all(|p| p.curvature == 0.0 && !p.even));
    assert_eq!(o.points[0].round, [50.0, 100.0]);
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
    end_creating(&mut e);
    key(&mut e, vk::SPACE, false);
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (180.0, 100.0), (180.0, 180.0), (100.0, 180.0)]);
    assert_eq!(e.doc.objects[0].kind, Kind::Square);
    // The wheel rounds it: 0.15 and two notches.
    let c = round_frac(&e, 0, 0);
    assert!((c - 0.35).abs() < 1e-9, "{c}");
    assert_eq!(e.doc.objects[0].points[0].round, [14.0, 14.0]);
    drag_key(&mut e, vk::S, (500.0, 500.0), (550.0, 550.0));
    assert!((round_frac(&e, 1, 0) - 0.35).abs() < 1e-9);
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
    end_creating(&mut e);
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
        end_creating(&mut e);
    }
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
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
    end_creating(&mut e);
    mv(&mut e, 525.0, 100.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 700.0, 100.0);
    key(&mut e, vk::A, false);
    end_creating(&mut e);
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
    key(&mut e, vk::K3, true);
    // The pointer's moves are swallowed and handed over as distances; the editor places the pointer.
    assert!(e.effects.contains(&Effect::Relative(true)));
    let bar = e.popup().unwrap();
    // Thickness 2 of 1..30: the pointer a 29th of the way up.
    assert!((bar.pointer - 1.0 / 29.0).abs() < 1e-9);
    mv(&mut e, 600.0, 600.0 - 300.0 * 8.0 / 29.0);
    key(&mut e, vk::K3, false);
    assert!((e.doc.objects[0].points[1].thickness - 10.0).abs() < 1e-6);
    mv(&mut e, 600.0, 600.0);
    key(&mut e, vk::K3, true);
    mv(&mut e, 600.0, 400.0);
    tap(&mut e, vk::ESC);
    key(&mut e, vk::K3, false);
    assert!((e.doc.objects[0].points[1].thickness - 10.0).abs() < 1e-6);
    assert!(e.effects.contains(&Effect::Relative(false)));
}

#[test]
fn f_joins_two_lines_and_closes_one() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (500.0, 100.0), (400.0, 300.0));
    // Select the first line's end and the second's start (Ctrl+LButton adds), then F.
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    mv(&mut e, 500.0, 100.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    mv(&mut e, 300.0, 100.0);
    key(&mut e, vk::LCTRL, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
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
    end_creating(&mut e);
    // Select the last two points (300, 500) with Shift, copy, paste at (1000, 600).
    mv(&mut e, 300.0, 100.0);
    key(&mut e, vk::SHIFT, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::SHIFT, false);
    assert_eq!(e.selected().len(), 2);
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::C);
    mv(&mut e, 1000.0, 600.0);
    tap(&mut e, vk::V);
    key(&mut e, vk::LCTRL, false);
    // Ctrl+C asked the host to empty the clipboard; Ctrl+V asks it to look there first (nothing: the
    // objects copied in Drawdoo).
    assert!(e.effects.contains(&Effect::Copied) && e.effects.contains(&Effect::Paste));
    e.paste();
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
        end_creating(&mut e);
    }
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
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
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    // 15 px from the end: selects it.
    mv(&mut e, 715.0, 400.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.selected(), &[e.doc.objects[0].points[1].id]);
    // 40 px away: outside both zones, a new point.
    mv(&mut e, 740.0, 400.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects.len(), 2);
    // A middle point selects from 18 px; 20 px from the curve is still its insert zone (36 px).
    drag_btn(&mut e, Btn::L, (400.0, 800.0), (700.0, 800.0));
    mv(&mut e, 725.0, 800.0);
    key(&mut e, vk::A, true);
    mv(&mut e, 1000.0, 800.0);
    key(&mut e, vk::A, false);
    end_creating(&mut e);
    let mid = e.doc.objects[2].points[1].id;
    // (The extension kept the end it grew from selected: nothing selected first.)
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    mv(&mut e, 717.0, 800.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.selected(), &[mid]);
    mv(&mut e, 550.0, 835.0);
    assert!(matches!(e.hint, Some(drawdoo_edit::editor::Hint::Curve(_))));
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
    end_creating(&mut e);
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
    key(&mut e, vk::K3, true);
    mv(&mut e, 300.0, 500.0 - 300.0 * 14.0 / 29.0);
    key(&mut e, vk::K3, false);
    assert!((e.doc.objects[0].points[1].thickness - 16.0).abs() < 1e-6);
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::LCTRL, false);
    mv(&mut e, 800.0, 600.0);
    key(&mut e, vk::K3, true);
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
    key(&mut e, vk::K3, false);
}

#[test]
fn alt_x_dissolves_a_point_and_its_neighbours_stay_joined() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (325.0, 100.0), (500.0, 100.0));
    assert_eq!(e.doc.objects[0].points.len(), 3);
    // The extension kept the end it grew from selected: nothing selected now.
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::LALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::LALT, false);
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
fn shift_x_held_dissolves_the_least_useful_points_with_the_wheel() {
    let mut e = ed();
    // A free-hand wave: several points.
    mv(&mut e, 100.0, 300.0);
    key(&mut e, vk::Q, true);
    for k in 0..=400 {
        let x = 100.0 + k as f64 * 2.0;
        mv(&mut e, x, 300.0 + 60.0 * (x / 90.0).sin());
    }
    key(&mut e, vk::Q, false);
    end_creating(&mut e);
    let n0 = e.doc.objects[0].points.len();
    assert!(n0 >= 6, "{n0}");
    // The free line's last point is active. Shift+X pressed and let go: nothing.
    let ops = e.history.ops.len();
    key(&mut e, vk::LSHIFT, true);
    tap(&mut e, vk::X);
    key(&mut e, vk::LSHIFT, false);
    assert_eq!(e.doc.objects[0].points.len(), n0);
    assert_eq!(e.history.ops.len(), ops);
    // Held, the wheel down three notches: three points fewer; up once: one back; up past the start: no more.
    key(&mut e, vk::LSHIFT, true);
    key(&mut e, vk::X, true);
    e.input(Input::Wheel { notches: -3.0 });
    assert_eq!(e.doc.objects[0].points.len(), n0 - 3);
    e.input(Input::Wheel { notches: 1.0 });
    assert_eq!(e.doc.objects[0].points.len(), n0 - 2);
    e.input(Input::Wheel { notches: 5.0 });
    assert_eq!(e.doc.objects[0].points.len(), n0);
    e.input(Input::Wheel { notches: -2.0 });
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
    // Tab+N: names on; a selected object shows its name, and stops when nothing of it is selected.
    let ops = e.history.ops.len();
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::N);
    key(&mut e, vk::TAB, false);
    assert!(e.names);
    assert_eq!(e.history.ops.len(), ops, "a view setting, not an edit");
    let o = e.doc.objects[0].clone();
    assert!(e.name_shown(&o));
    let v0 = e.draw_version;
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert!(!e.name_shown(&o));
    assert!(e.draw_version > v0, "the drawing is drawn again without the name");
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::N);
    key(&mut e, vk::TAB, false);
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
    end_creating(&mut e);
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
    let s = e.selection_summary(|id| id.to_string());
    assert_eq!(s["active"]["name"], "line-1");
    assert_eq!(s["active"]["point"], 1);
    assert_eq!(s["selected"][0]["selected"], 1);
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert!(e.selection_summary(|id| id.to_string())["active"].is_null());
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
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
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
    // Alt+A away from points: nothing selected (on a point it selects only that one).
    mv(&mut e, 1700.0, 1000.0);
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
    end_creating(&mut e);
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
    end_creating(&mut e);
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
    end_creating(&mut e);
    let o = &e.doc.objects[0];
    // Centre moved by (100, 50) to (600, 550); half size 50 + 10.
    assert_eq!(xy(&e, 0), vec![(540.0, 490.0), (660.0, 490.0), (660.0, 610.0), (540.0, 610.0)]);
    assert!(o.points[0].curvature == 0.0);
    assert!(round_frac(&e, 0, 0) > Config::default().rect_curvature + 0.2, "the wheel worked while moving");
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
    end_creating(&mut e);
    let n0 = e.doc.objects[0].points.len();
    key(&mut e, vk::LSHIFT, true);
    key(&mut e, vk::X, true);
    e.input(Input::Wheel { notches: -4.0 });
    key(&mut e, vk::X, false);
    key(&mut e, vk::LSHIFT, false);
    let o = &e.doc.objects[0];
    assert_eq!(o.points.len(), n0 - 4);
    let n = o.points.len();
    assert!(o.points[1..n - 1].iter().all(|p| p.curvature >= 0.5), "{:?}", o.points.iter().map(|p| p.curvature).collect::<Vec<_>>());
}

#[test]
fn f5_is_a_menu_of_the_looks() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    let v0 = e.draw_version;
    tap(&mut e, vk::F5);
    assert!(e.menu_open());
    tap(&mut e, vk::G);
    assert_eq!(e.art, Art::Glitch);
    assert!(e.draw_version > v0);
    assert!(!e.menu_open());
    tap(&mut e, vk::F5);
    tap(&mut e, vk::S);
    assert_eq!(e.art, Art::Scribbles);
    // F5 again closes it, nothing changed.
    tap(&mut e, vk::F5);
    tap(&mut e, vk::F5);
    assert!(!e.menu_open());
    assert_eq!(e.art, Art::Scribbles);
    tap(&mut e, vk::F5);
    tap(&mut e, vk::D);
    assert_eq!(e.art, Art::None);
}

fn capture_item(e: &Editor, key: char) -> (String, bool) {
    match &e.ui {
        Ui::Context(cm) => cm.menu.items.iter().find(|it| it.key == key && !it.header).map(|it| (it.label.clone(), it.enabled)).expect("the item"),
        _ => panic!("F6's menu is not open"),
    }
}

#[test]
fn f6_switches_what_recordings_the_magnifier_and_snips_show() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    tap(&mut e, vk::F6);
    assert!(e.menu_open());
    assert!(e.effects.contains(&Effect::QueryMindoo));
    // Sections nest: the items under Recorded are two levels deep, after a title one level deep.
    if let Ui::Context(cm) = &e.ui {
        let i = cm.menu.items.iter().position(|it| it.header && it.label == "Recorded").unwrap();
        assert_eq!(cm.menu.items[i].level, 1);
        assert_eq!((cm.menu.items[i + 1].key, cm.menu.items[i + 1].level), ('q', 2));
    }
    // Mindoo isn't running: its item is greyed.
    assert!(!capture_item(&e, '1').1);
    e.effects.clear();
    // W: widgets recorded; the menu stays, the host is told.
    tap(&mut e, vk::W);
    assert!(e.capture.rec_widgets && e.menu_open());
    assert!(e.effects.contains(&Effect::CaptureChanged));
    assert_eq!(capture_item(&e, 'w').0, "Widgets: On");
    // Objects are recorded, so the magnifier shows them whatever its own switch says.
    assert_eq!(capture_item(&e, 'a'), ("Objects: On (recorded)".to_string(), false));
    // Mindoo answers: running, not recorded; 1 records it.
    e.set_mindoo(Some(false));
    assert_eq!(capture_item(&e, '1'), ("Record Mindoo: Off".to_string(), true));
    e.effects.clear();
    tap(&mut e, vk::K1);
    assert!(e.effects.contains(&Effect::MindooRecorded(true)));
    assert_eq!(e.mindoo, Some(true));
    // 2: Drawdoo out of everything; what is under it is greyed and can't be switched.
    tap(&mut e, vk::K2);
    assert!(!e.capture.record);
    assert!(!capture_item(&e, 'q').1);
    tap(&mut e, vk::Q);
    assert!(e.capture.rec_objects);
    tap(&mut e, vk::K2);
    tap(&mut e, vk::Z);
    assert!(e.capture.snip_objects);
    // F6 again closes it.
    tap(&mut e, vk::F6);
    assert!(!e.menu_open());
}

#[test]
fn f4_copies_the_last_object_sets_defaults_and_varies_new_colours() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    let line = Group::Line;
    let fac = |e: &Editor, g: Group| e.factory_of(g);
    // Copying is on: a new line copies the last line's colour and thickness (ends and middle).
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    {
        let o = &mut e.doc.objects[0];
        o.color = [200.0, 80.0, 80.0, 100.0];
        for p in &mut o.points {
            p.thickness = 6.0;
        }
        o.modified = e.now;
    }
    drag_btn(&mut e, Btn::L, (100.0, 300.0), (300.0, 300.0));
    let o = &e.doc.objects[1];
    assert_eq!(o.color, [200.0, 80.0, 80.0, 100.0]);
    assert!(o.points.iter().all(|p| p.thickness == 6.0));
    // A rectangle copies what it shares with the last object (a line): the colour only; its thickness and
    // curvature are its kind's (no rectangle yet).
    drag_key(&mut e, vk::D, (800.0, 500.0), (900.0, 560.0));
    let r = &e.doc.objects[2];
    assert_eq!(r.color, [200.0, 80.0, 80.0, 100.0]);
    assert!(r.points.iter().all(|p| p.even && p.thickness == 2.0 && p.curvature == 0.0));
    assert!((round_frac(&e, 2, 0) - 0.15).abs() < 1e-9);
    // F4: 3 (the active object is the rectangle) and 4 off: new rectangles start from their defaults.
    mv(&mut e, 600.0, 600.0);
    tap(&mut e, vk::F4);
    assert!(matches!(e.ui, Ui::Defaults(_)));
    tap(&mut e, vk::K3);
    assert!(!e.defaults.copies_kind(Group::Rect));
    assert!(e.defaults.copies_kind(line), "only the active object's kind");
    tap(&mut e, vk::K4);
    assert!(!e.defaults.copy_any);
    tap(&mut e, vk::F4);
    drag_key(&mut e, vk::D, (800.0, 800.0), (900.0, 860.0));
    assert_eq!(e.doc.objects[3].color, drawdoo_edit::model::DEFAULT_COLOR);
    // 1: the active object (the new rectangle, made thicker) as its kind's default; only its kind's.
    for p in &mut e.doc.objects[3].points {
        p.thickness = 5.0;
    }
    tap(&mut e, vk::F4);
    if let Ui::Defaults(p) = &e.ui {
        // Copying of its kind is off now: no warning on 1 and 2.
        assert!(p.tips[0].is_none());
    }
    tap(&mut e, vk::K1);
    assert_eq!(e.defaults_of(Group::Rect).thick_mid, Some(5.0));
    assert_eq!(e.defaults_of(Group::Square).thick_mid, fac(&e, Group::Square).thick_mid);
    // 2: every kind, as far as each stores the setting: a line's middle thickness, not its ends'.
    tap(&mut e, vk::K2);
    assert_eq!(e.defaults_of(line).thick_mid, Some(5.0));
    assert_eq!(e.defaults_of(line).thick_ends, fac(&e, line).thick_ends);
    assert_eq!(e.defaults_of(Group::Arrow).thick_mid, Some(5.0));
    assert_eq!(e.defaults_of(Group::Arrow).thick_head, fac(&e, Group::Arrow).thick_head);
    // The slider: the wheel over the panel, 5 % a notch; colours vary from the kind's last.
    let r = match &e.ui {
        Ui::Defaults(p) => p.rect,
        _ => panic!("the panel"),
    };
    mv(&mut e, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    e.input(Input::Wheel { notches: 6.0 });
    assert!((e.defaults.vary - 0.3).abs() < 1e-9);
    tap(&mut e, vk::F4);
    drag_key(&mut e, vk::Z, (100.0, 700.0), (300.0, 700.0));
    let c1 = e.doc.objects[4].color;
    assert_eq!(c1, vary_color(drawdoo_edit::model::DEFAULT_COLOR, 0.3, e.doc.objects[4].id));
    // R twice: as Drawdoo came, copying on again.
    tap(&mut e, vk::F4);
    tap(&mut e, vk::R);
    assert_eq!(e.defaults.vary, 0.3, "the first R only arms it");
    tap(&mut e, vk::R);
    assert_eq!(e.defaults, Defaults::factory(2.0, 4.0, 4.0, 1.0, 0.15));
    if let Ui::Defaults(p) = &e.ui {
        // Copying is on for the active object's kind again: 1 and 2 warn.
        assert!(p.tips[0].as_deref().is_some_and(|t| t.contains("will get overwritten")));
    }
}

#[test]
fn an_extension_takes_the_curvature_of_the_point_before_its_end_and_keeps_the_selection() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    let (p0, p1) = (e.doc.objects[0].points[0].id, e.doc.objects[0].points[1].id);
    e.doc.objects[0].points[0].curvature = 0.3;
    // Both points selected; then extend from the end (within its 36 px insert zone).
    e.input(Input::Key { vk: vk::CTRL, down: true });
    e.input(Input::Key { vk: vk::A, down: true });
    e.input(Input::Key { vk: vk::A, down: false });
    e.input(Input::Key { vk: vk::CTRL, down: false });
    drag_btn(&mut e, Btn::L, (330.0, 100.0), (420.0, 160.0));
    let o = &e.doc.objects[0];
    assert_eq!(o.points.len(), 3);
    assert_eq!(o.points[1].curvature, 0.3, "the end it grew from");
    assert_eq!(o.points[2].curvature, 0.3, "the new point");
    let new = o.points[2].id;
    assert_eq!(e.selected().len(), 3, "the selection stays");
    assert!(e.selected().contains(&p0) && e.selected().contains(&p1));
    assert_eq!(e.active(), Some(new));
}

#[test]
fn ctrl_and_shift_in_an_insert_zone_make_sharp_and_smooth_points() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    e.doc.objects[0].points[0].curvature = 0.6;
    // Ctrl+LButton in the end's insert zone: the new point and the end it grew from at 0.
    key(&mut e, vk::CTRL, true);
    drag_btn(&mut e, Btn::L, (330.0, 100.0), (420.0, 200.0));
    key(&mut e, vk::CTRL, false);
    let o = &e.doc.objects[0];
    assert_eq!(o.points.len(), 3);
    assert_eq!((o.points[1].curvature, o.points[2].curvature), (0.0, 0.0));
    // The move was not held to an axis: Ctrl was part of the press.
    assert_eq!((o.points[2].x.round(), o.points[2].y.round()), (420.0, 200.0));
    // Ctrl+LButton on the curve: a sharp point inserted; Shift+LButton: a smooth one.
    key(&mut e, vk::CTRL, true);
    drag_btn(&mut e, Btn::L, (200.0, 115.0), (200.0, 140.0));
    key(&mut e, vk::CTRL, false);
    assert_eq!(e.doc.objects[0].points.len(), 4);
    assert_eq!(e.doc.objects[0].points[1].curvature, 0.0);
    key(&mut e, vk::SHIFT, true);
    drag_btn(&mut e, Btn::L, (140.0, 110.0), (140.0, 125.0));
    key(&mut e, vk::SHIFT, false);
    assert_eq!(e.doc.objects[0].points.len(), 5);
    assert_eq!(e.doc.objects[0].points[1].curvature, 1.0);
    // Ctrl+LButton on a point still takes it in and out of the selection.
    let first = e.doc.objects[0].points[0].id;
    key(&mut e, vk::CTRL, true);
    mv(&mut e, 100.0, 100.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::CTRL, false);
    assert!(e.selected().contains(&first));
}

#[test]
fn keys_while_extending_change_the_selected_points_and_2_twice_their_even_roundness() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    mv(&mut e, 330.0, 100.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 380.0, 130.0);
    mv(&mut e, 420.0, 160.0);
    // 3 tapped: the wheel thickens the selected points (the end it grew from and the new one).
    tap(&mut e, vk::K3);
    e.input(Input::Wheel { notches: 3.0 });
    // 2: the wheel rounds them; 2 again, with the wheel rounding already: even / free.
    tap(&mut e, vk::K2);
    tap(&mut e, vk::K2);
    mv(&mut e, 440.0, 170.0);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let o = &e.doc.objects[0];
    let k = 1.1f64.powi(3);
    assert!((o.points[1].thickness - 2.0 * k).abs() < 1e-9, "{}", o.points[1].thickness);
    assert!((o.points[2].thickness - 2.0 * k).abs() < 1e-9);
    assert_eq!(o.points[0].thickness, 2.0, "not selected");
    assert!(o.points[1].even && o.points[2].even && !o.points[0].even);
    assert_eq!((o.points[2].x.round(), o.points[2].y.round()), (440.0, 170.0));
    let n = e.history.ops.len();
    assert!(e.history.ops[n - 1].note.contains("wheel: thickness") && e.history.ops[n - 1].note.contains("even / free switched"), "{}", e.history.ops[n - 1].note);
    // R while inserting: the selected points turn about their centre, the new one under the pointer.
    mv(&mut e, 200.0, 115.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 200.0, 130.0);
    tap(&mut e, vk::R);
    e.input(Input::Wheel { notches: 2.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects[0].points.len(), 4);
}

#[test]
fn key_2_switches_even_and_free_roundness_and_d_starts_even() {
    let mut e = ed();
    // D: even roundness; the wheel up to all the way round gives a stadium, still a rectangle.
    mv(&mut e, 500.0, 300.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 330.0);
    mv(&mut e, 700.0, 350.0);
    e.input(Input::Wheel { notches: 10.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let o = &e.doc.objects[0];
    assert!(o.points.iter().all(|p| p.even && p.curvature == 0.0));
    assert!((round_frac(&e, 0, 0) - 1.0).abs() < 1e-9);
    assert_eq!(o.kind, drawdoo_edit::model::Kind::Rectangle);
    assert!(drawdoo_edit::describe::looks_like(o).contains("stadium"), "{}", drawdoo_edit::describe::looks_like(o));
    // 2 while drawing the next: free roundness, and all the way round is the ellipse.
    mv(&mut e, 500.0, 700.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 730.0);
    tap(&mut e, vk::K2);
    mv(&mut e, 700.0, 750.0);
    e.input(Input::Wheel { notches: 10.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let o = &e.doc.objects[1];
    assert!(o.points.iter().all(|p| !p.even));
    assert_eq!(o.kind, drawdoo_edit::model::Kind::Ellipse);
    // 2 tapped with nothing under way: its bar stays; 2 again: the selected points (all 4 corners of the
    // ellipse) even; a click confirms, one operation.
    let n = e.history.ops.len();
    tap(&mut e, vk::K2);
    assert!(e.popup().is_some(), "a tap: the bar stays");
    tap(&mut e, vk::K2);
    assert!(e.doc.objects[1].points.iter().all(|p| p.even));
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(e.popup().is_none());
    assert_eq!(e.history.ops.len(), n + 1);
    assert_eq!(e.history.ops[n].action, "roundness");
    // An arrow: free by default; while drawing it, 2 (the wheel rounds) and 2 again: even.
    mv(&mut e, 100.0, 900.0);
    key(&mut e, vk::Z, true);
    mv(&mut e, 200.0, 900.0);
    tap(&mut e, vk::K2);
    tap(&mut e, vk::K2);
    mv(&mut e, 300.0, 920.0);
    key(&mut e, vk::Z, false);
    end_creating(&mut e);
    assert!(e.doc.objects[2].points.iter().all(|p| p.even));
}

#[test]
fn alt_click_on_a_point_selects_only_it() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    drag_btn(&mut e, Btn::L, (100.0, 300.0), (300.0, 300.0));
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::CTRL, false);
    assert_eq!(e.selected().len(), 4);
    let p = e.doc.objects[0].points[0].id;
    key(&mut e, vk::ALT, true);
    mv(&mut e, 104.0, 103.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.selected(), &[p]);
    assert_eq!(e.active(), Some(p));
    // Away from points: nothing.
    mv(&mut e, 700.0, 700.0);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    assert!(e.selected().is_empty());
}

#[test]
fn f2_renames_and_f3s_menu_lists_the_recent_files() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    tap(&mut e, vk::F2);
    assert!(matches!(&e.ui, Ui::Text(t) if t.title.starts_with("Rename line-")));
    tap(&mut e, vk::ESC);
    e.effects.clear();
    // The recent ideks: F3's menu, R (F1 until 2026-12-04).
    tap(&mut e, vk::F3);
    let Ui::Context(m) = &e.ui else { panic!("F3's menu") };
    assert!(m.menu.items.iter().any(|i| i.key == 'r' && i.label == "Recent spaces"));
    tap(&mut e, vk::R);
    assert_eq!(e.effects, vec![Effect::ListRecent]);
    e.effects.clear();
    let f = |n: &str, cur: bool| RecentFile { name: n.into(), path: format!("C:/d/{n}.json"), when: "just now".into(), objects: 1, current: cur };
    let files: Vec<RecentFile> = (0..40).map(|i| f(&format!("drawdoo-{:05}", 40 - i), i == 0)).collect();
    e.show_recent(files);
    let Ui::Recent(m) = &e.ui else { panic!("no menu") };
    assert_eq!(m.at, 0);
    assert!(m.max_scroll > 0.0, "40 files scroll");
    // The wheel scrolls; Down and Enter open the next one.
    e.input(Input::Wheel { notches: -2.0 });
    let Ui::Recent(m) = &e.ui else { panic!() };
    assert!(m.scroll > 0.0);
    tap(&mut e, vk::DOWN);
    tap(&mut e, vk::ENTER);
    assert_eq!(e.effects, vec![Effect::OpenPath("C:/d/drawdoo-00039.json".into())]);
    assert!(matches!(e.ui, Ui::None));
}

#[test]
fn the_colour_panel_fills_closed_shapes_and_the_eyedropper_takes_a_pixel() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    // A line alone: one column.
    mv(&mut e, 900.0, 300.0);
    tap(&mut e, vk::K4);
    let Ui::Color(p) = &e.ui else { panic!() };
    assert_eq!(p.cols.len(), 1);
    tap(&mut e, vk::K4);
    // A rectangle: the line and its inside, see-through at first.
    drag_key(&mut e, vk::D, (600.0, 600.0), (700.0, 660.0));
    mv(&mut e, 900.0, 300.0);
    tap(&mut e, vk::K4);
    let Ui::Color(p) = &e.ui else { panic!() };
    assert_eq!(p.cols.len(), 2);
    assert!(p.cols[1].fill && p.cols[1].hsva[3] == 0.0);
    // The inside's hue slider, padlock locked: S, V 80 and opaque.
    let t = p.cols[1].tracks[0];
    let sample = p.cols[1].sample;
    mv(&mut e, t[0] + t[2] * 0.5, t[1] + t[3] / 2.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let fill = e.doc.objects[1].fill.expect("filled");
    assert!((fill[0] - 180.0).abs() < 1.0 && fill[1] == 80.0 && fill[2] == 80.0 && fill[3] == 100.0, "{fill:?}");
    assert_eq!(e.doc.objects[1].color, drawdoo_edit::model::DEFAULT_COLOR, "the line keeps its colour");
    // The eyedropper: the panel hides; a click takes the loupe's middle pixel.
    mv(&mut e, sample[0] + 5.0, sample[1] + 5.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert!(e.sampling());
    assert_eq!(e.cursor_shape(), CursorShape::Cross);
    mv(&mut e, 50.0, 50.0);
    let mut rgb = vec![[0u8, 0, 0]; 9];
    rgb[4] = [255, 0, 0];
    e.loupe = Some(Loupe { n: 3, at: (50, 50), rgb });
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert!(!e.sampling());
    assert_eq!(e.doc.objects[1].fill, Some([0.0, 100.0, 100.0, 100.0]));
    assert!(e.history.ops.last().unwrap().note.contains("#ff0000"));
    // Alpha 0 on the inside: nothing again.
    let Ui::Color(p) = &e.ui else { panic!() };
    let a = p.cols[1].tracks[3];
    mv(&mut e, a[0] - 3.0, a[1] + a[3] / 2.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects[1].fill, None);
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
    end_creating(&mut e);
    // (The straight line's ends were sharp, so the extension's are too: make the middle one smooth.)
    e.doc.objects[0].points[1].curvature = 1.0;
    // The middle point (300, 500) alone (Alt+LButton), curvature 1: the pointer at the bar's top.
    mv(&mut e, 300.0, 500.0);
    key(&mut e, vk::ALT, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::ALT, false);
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
    // A rectangle's wheel rounds it, down to 0 (sharp); with 1, its curvature goes below 0 (pinched).
    mv(&mut e, 900.0, 300.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 1000.0, 360.0);
    e.input(Input::Wheel { notches: -5.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let r = e.doc.objects.last().unwrap();
    assert!(r.points.iter().all(|p| p.curvature == 0.0 && p.round == [0.0, 0.0]));
    assert_eq!(r.kind, Kind::Rectangle);
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 1000.0, 660.0);
    tap(&mut e, vk::K1);
    e.input(Input::Wheel { notches: -5.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let r = e.doc.objects.last().unwrap();
    assert!(r.points.iter().all(|p| (p.curvature + 0.5).abs() < 1e-9 && p.round == [0.0, 0.0]), "{:?}", r.points.iter().map(|p| (p.curvature, p.round)).collect::<Vec<_>>());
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
    tap(&mut e, vk::K3);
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
    end_creating(&mut e);
    let op = e.history.ops.last().unwrap();
    assert_eq!(op.note, "drew line-1 (wheel: thickness, turn)");
    // 3 while drawing a rectangle: its hue (the padlock is locked: S and V 80).
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 1000.0, 650.0);
    tap(&mut e, vk::K4);
    e.input(Input::Wheel { notches: 3.0 });
    // E: bigger, about its centre.
    tap(&mut e, vk::E);
    e.input(Input::Wheel { notches: 2.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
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
    key(&mut e, vk::K3, true);
    e.input(Input::Wheel { notches: 1.0 });
    key(&mut e, vk::K3, false);
    // 2 let go: the wheel's usual job on a dragged end, bending its segment.
    e.input(Input::Wheel { notches: 1.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let t: Vec<f64> = e.doc.objects[0].points.iter().map(|p| (p.thickness * 1000.0).round() / 1000.0).collect();
    assert_eq!(t, vec![2.0, 2.1, 2.2], "only the selected point, only while 2 was held; then a bend's middle point");
    let op = e.history.ops.last().unwrap();
    assert_eq!((op.action.as_str(), op.note.as_str()), ("moved", "moved 1 point of line-1, its end segment bent (wheel: thickness)"));
    // Undo, and select both points for what follows.
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::Z);
    key(&mut e, vk::CTRL, false);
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
    end_creating(&mut e);
    assert_eq!(xy(&e, 0), vec![(200.0, 200.0), (200.0, 0.0)]);
}

#[test]
fn a_corner_far_from_its_curve_can_be_clicked() {
    // The user's "unselectable-points" (drawdoo-00004): an ellipse whose corners were dragged far out.
    let mut e = ed();
    let mut o = drawdoo_edit::model::Object::new(1, Kind::Ellipse, 0);
    o.closed = true;
    o.points = [(364.0, 624.0), (866.0, 447.0), (313.0, 885.0), (250.0, 504.0)]
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| drawdoo_edit::model::Point::at(394 + i as u64, drawdoo_edit::geom::v(x, y), 2.0, 1.0, 0))
        .collect();
    e.doc.objects.push(o);
    e.doc.ids = drawdoo_edit::model::Ids { next_object: 2, next_point: 400 };
    for (x, y, id) in [(866.0, 447.0, 395), (313.0, 885.0, 396)] {
        mv(&mut e, x + 3.0, y - 2.0);
        btn(&mut e, Btn::L, true);
        btn(&mut e, Btn::L, false);
        end_creating(&mut e);
        assert_eq!(e.selected(), &[id]);
    }
}

#[test]
fn space_n_renames_the_file_and_tab_n_shows_names() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    e.idek_name = "idek-00007".into();
    key(&mut e, vk::SPACE, true);
    tap(&mut e, vk::N);
    key(&mut e, vk::SPACE, false);
    // A menu: D the drawdoo, I the idek.
    assert!(matches!(&e.ui, Ui::Context(m) if m.kind == drawdoo_edit::editor::MenuKind::Rename));
    tap(&mut e, vk::D);
    assert!(matches!(&e.ui, Ui::Text(t) if t.target == drawdoo_edit::editor::RenameTarget::File));
    assert!(!e.names);
    tap(&mut e, vk::ESC);
    tap(&mut e, vk::INSERT);
    tap(&mut e, 0x49);
    assert!(matches!(&e.ui, Ui::Text(t) if t.target == drawdoo_edit::editor::RenameTarget::Idek && t.line.text == "idek-00007"));
    // Typed and Enter: the host is asked to rename the idek's folder.
    e.input(Input::Char('w'));
    tap(&mut e, vk::ENTER);
    assert!(e.effects.contains(&Effect::RenameIdek("w".into())));
    tap(&mut e, vk::ESC);
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::N);
    key(&mut e, vk::TAB, false);
    assert!(e.names);
}

#[test]
fn a_straight_new_line_gets_sharp_ends_and_a_bent_one_keeps_them_smooth() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    assert!(e.doc.objects[0].points.iter().all(|p| p.curvature == 0.0));
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 200.0, 300.0);
    mv(&mut e, 300.0, 300.0);
    e.input(Input::Wheel { notches: 2.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert!(e.doc.objects[1].points.iter().all(|p| p.curvature == 1.0));
}

#[test]
fn ctrl_lbutton_elsewhere_draws_a_line_held_to_an_axis_while_ctrl_is_held() {
    let mut e = ed();
    key(&mut e, vk::CTRL, true);
    mv(&mut e, 100.0, 100.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 200.0, 130.0);
    mv(&mut e, 300.0, 140.0);
    assert_eq!(xy(&e, 0)[1], (300.0, 100.0), "held to the X axis");
    key(&mut e, vk::CTRL, false);
    mv(&mut e, 310.0, 160.0);
    assert_eq!(xy(&e, 0)[1], (310.0, 160.0), "free once Ctrl is let go");
    key(&mut e, vk::CTRL, true);
    mv(&mut e, 320.0, 170.0);
    assert_eq!(xy(&e, 0)[1], (320.0, 100.0), "and held again");
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::CTRL, false);
    assert_eq!(e.doc.objects.len(), 1);
    // Ctrl+LButton inserting: Ctrl let go, then pressed again, holds the point to the axis.
    drag_btn(&mut e, Btn::L, (100.0, 400.0), (500.0, 400.0));
    key(&mut e, vk::CTRL, true);
    mv(&mut e, 300.0, 410.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 330.0, 450.0);
    let p = e.doc.objects[1].points[1].p();
    assert_eq!((p.x.round(), p.y.round()), (330.0, 450.0), "Ctrl of the press holds nothing");
    key(&mut e, vk::CTRL, false);
    key(&mut e, vk::CTRL, true);
    mv(&mut e, 360.0, 470.0);
    let p = e.doc.objects[1].points[1].p();
    assert_eq!((p.x.round(), p.y.round()), (300.0, 470.0), "held to the Y axis through where it was inserted");
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::CTRL, false);
}

#[test]
fn the_wheel_sets_an_inserted_points_curvature_and_insertion_keeps_the_curve() {
    let mut e = ed();
    // A bent line: insert on it, the neighbours are refitted, the point stays on the curve.
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 300.0, 300.0);
    mv(&mut e, 500.0, 300.0);
    e.input(Input::Wheel { notches: 6.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let before = e.doc.objects[0].clone();
    let g = drawdoo_edit::editor::make_geo(&before, 1.0);
    let on = g.samples.iter().find(|s| s.p.x > 190.0 && s.edge == 0).unwrap().p;
    mv(&mut e, on.x, on.y + 12.0);
    btn(&mut e, Btn::L, true);
    let o = &e.doc.objects[0];
    assert_eq!(o.points.len(), 4);
    let ins = o.points[1].p();
    // On the curve, where the green dot was (the curve's point nearest the pointer).
    assert!(drawdoo_edit::geom::nearest_on(&g.samples, ins, false).0 < 0.5, "{ins:?}");
    assert!(ins.dist(drawdoo_edit::geom::v(on.x, on.y + 12.0)) <= 12.0 + 1e-6);
    // The curve is close to what it was.
    let after = drawdoo_edit::editor::make_geo(o, 1.0);
    let worst = g.samples.iter().map(|s| drawdoo_edit::geom::nearest_on(&after.samples, s.p, false).0).fold(0.0, f64::max);
    // (The point must stay on the dot, and shorter chords give shorter handles: close, not exact.)
    assert!(worst < 4.0, "{worst}");
    // The wheel: the new point's curvature, 0.1 a notch.
    let c0 = e.doc.objects[0].points[1].curvature;
    e.input(Input::Wheel { notches: -2.0 });
    assert!((e.doc.objects[0].points[1].curvature - (c0 - 0.2).clamp(-1.0, 1.0)).abs() < 1e-9);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert!(e.history.ops.last().unwrap().note.contains("wheel: curvature"));
    // A closed shape: the new corner may go a little way, the pointer with it.
    drag_key(&mut e, vk::D, (900.0, 500.0), (1100.0, 600.0));
    // Its top edge runs straight along y = 400 between the rounded corners.
    let at = drawdoo_edit::geom::v(780.0, 400.0);
    mv(&mut e, at.x, at.y - 5.0);
    e.effects.clear();
    btn(&mut e, Btn::L, true);
    let o = &e.doc.objects[1];
    assert_eq!(o.points.len(), 5);
    let c = o.points[1].p();
    assert!(c.dist(at) <= 60.0 + 1e-6);
    assert!(e.effects.contains(&Effect::Warp(c.x.round() as i32, c.y.round() as i32)));
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
}

#[test]
fn f_closes_keeping_the_curve_and_ctrl_f_keeps_the_points() {
    let close_arc = |ctrl: bool| {
        let mut e = ed();
        // An arc through three points, all smooth.
        mv(&mut e, 100.0, 300.0);
        btn(&mut e, Btn::L, true);
        mv(&mut e, 300.0, 300.0);
        mv(&mut e, 500.0, 300.0);
        e.input(Input::Wheel { notches: 10.0 });
        btn(&mut e, Btn::L, false);
        end_creating(&mut e);
        for p in &mut e.doc.objects[0].points {
            p.curvature = 1.0;
        }
        let before = e.doc.objects[0].clone();
        if ctrl {
            key(&mut e, vk::CTRL, true);
        }
        tap(&mut e, vk::F);
        if ctrl {
            key(&mut e, vk::CTRL, false);
        }
        (before, e.doc.objects[0].clone())
    };
    // F and Ctrl+F alike: the points stay, and so does the curve through them; only the closing segment is new.
    for ctrl in [false, true] {
        let (open, closed) = close_arc(ctrl);
        assert!(closed.closed);
        assert_eq!(closed.points.iter().map(|p| p.p()).collect::<Vec<_>>(), open.points.iter().map(|p| p.p()).collect::<Vec<_>>());
        let s = drawdoo_edit::editor::make_geo(&closed, 1.0).samples;
        for q in &drawdoo_edit::editor::make_geo(&open, 1.0).samples {
            assert!(drawdoo_edit::geom::nearest_on(&s, q.p, true).0 < 0.5, "the old curve stays: {:?}", q.p);
        }
    }
}

#[test]
fn dragging_an_end_the_wheel_bends_its_segment() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    mv(&mut e, 300.0, 100.0);
    btn(&mut e, Btn::L, true);
    e.input(Input::Wheel { notches: 2.0 });
    e.input(Input::Delta { dx: 100.0, dy: 0.0 });
    // Half way, up (left of the direction from the neighbour to the end) by 2 x 4 % of 300 px.
    assert_eq!(xy(&e, 0), vec![(100.0, 100.0), (250.0, 76.0), (400.0, 100.0)]);
    // Back to no bend: the middle point goes.
    e.input(Input::Wheel { notches: -2.0 });
    assert_eq!(e.doc.objects[0].points.len(), 2);
    e.input(Input::Wheel { notches: -1.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects[0].points.len(), 3);
    assert_eq!(xy(&e, 0)[1], (250.0, 112.0));
}

#[test]
fn a_point_inserted_on_a_circle_keeps_it_a_circle() {
    let mut e = ed();
    // S with the wheel all the way: a circle of radius 100 round (500, 500).
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::S, true);
    mv(&mut e, 560.0, 560.0);
    mv(&mut e, 600.0, 600.0);
    e.input(Input::Wheel { notches: 10.0 });
    key(&mut e, vk::S, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects[0].kind, drawdoo_edit::model::Kind::Circle);
    let round = |e: &Editor| {
        let g = drawdoo_edit::editor::make_geo(&e.doc.objects[0], 1.0);
        g.samples.iter().map(|s| (s.p.dist(drawdoo_edit::geom::v(500.0, 500.0)) - 100.0).abs()).fold(0.0, f64::max)
    };
    assert!(round(&e) < 1e-6);
    // A press on the middle of an arc (up and right), a little outside the curve, and one on the right.
    for at in [(500.0 + 74.0, 500.0 - 74.0), (604.0, 500.0)] {
        mv(&mut e, at.0, at.1);
        btn(&mut e, Btn::L, true);
        let n = e.doc.objects[0].points.len();
        assert!(round(&e) < 2.0, "{} points: off the circle by {}", n, round(&e));
        btn(&mut e, Btn::L, false);
        end_creating(&mut e);
    }
    assert_eq!(e.doc.objects[0].points.len(), 6);
}

#[test]
fn the_wheel_while_dragging_several_points_sets_their_curvature() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_key(&mut e, vk::D, (500.0, 500.0), (600.0, 560.0));
    // All four corners are selected: press on one, the wheel down twice.
    let c0 = e.doc.objects[0].points[0].curvature;
    let p = e.doc.objects[0].points[2].p();
    mv(&mut e, p.x, p.y);
    btn(&mut e, Btn::L, true);
    e.input(Input::Wheel { notches: -2.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert!(e.doc.objects[0].points.iter().all(|q| (q.curvature - (c0 - 0.2).max(-1.0)).abs() < 1e-9));
    assert!(e.history.ops.last().unwrap().note.contains("wheel: curvature"));
}

#[test]
fn ctrl_while_drawing_a_rectangle_holds_its_scaling_to_an_axis() {
    let mut e = ed();
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 560.0, 540.0);
    mv(&mut e, 600.0, 560.0);
    key(&mut e, vk::CTRL, true);
    // Mostly sideways from where Ctrl went down: only the width changes.
    mv(&mut e, 650.0, 575.0);
    let b = e.doc.objects[0].point_bounds();
    assert_eq!((b[0].round(), b[1].round(), b[2].round(), b[3].round()), (350.0, 440.0, 650.0, 560.0));
    key(&mut e, vk::CTRL, false);
    mv(&mut e, 650.0, 600.0);
    let b = e.doc.objects[0].point_bounds();
    assert_eq!((b[1].round(), b[3].round()), (400.0, 600.0), "free again");
    key(&mut e, vk::D, false);
    end_creating(&mut e);
}

#[test]
fn align_centres_on_the_active_point_and_on_the_active_objects_centre() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    drag_key(&mut e, vk::D, (300.0, 300.0), (350.0, 330.0));
    drag_key(&mut e, vk::D, (800.0, 600.0), (900.0, 640.0));
    // Select both, the active point on the second (its top-left corner, (700, 560)).
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::CTRL, false);
    mv(&mut e, 700.0, 560.0);
    key(&mut e, vk::CTRL, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::CTRL, false);
    let act = e.active().unwrap();
    assert_eq!(e.doc.locate(act).unwrap().0, 1);
    mv(&mut e, 1200.0, 200.0);
    tap(&mut e, vk::OEM3);
    tap(&mut e, vk::Z);
    let c = e.centre_of(e.doc.objects[0].id).unwrap();
    assert!((c.x - 700.0).abs() < 0.5 && (c.y - 560.0).abs() < 0.5, "{c:?}");
    mv(&mut e, 1200.0, 200.0);
    tap(&mut e, vk::OEM3);
    tap(&mut e, vk::X);
    let c = e.centre_of(e.doc.objects[0].id).unwrap();
    assert!((c.x - 800.0).abs() < 0.5 && (c.y - 600.0).abs() < 0.5, "{c:?}");
}

#[test]
fn a_moved_object_keeps_at_least_half_on_the_screen() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_key(&mut e, vk::D, (300.0, 300.0), (400.0, 360.0));
    // Space-drag it far to the left: its centre stops at the screen's edge.
    mv(&mut e, 300.0, 240.0);
    key(&mut e, vk::SPACE, true);
    for k in 1..=20 {
        mv(&mut e, 300.0 - 40.0 * k as f64, 240.0);
    }
    key(&mut e, vk::SPACE, false);
    let c = e.centre_of(e.doc.objects[0].id).unwrap();
    assert!(c.x >= -0.5 && c.x < 1.0, "{c:?}");
}

#[test]
fn rbutton_clicked_brings_a_context_menu_and_free_hand_is_q_only() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    // RButton dragged: nothing drawn.
    drag_btn(&mut e, Btn::R, (100.0, 100.0), (300.0, 200.0));
    assert!(e.doc.objects.is_empty());
    assert!(matches!(e.ui, Ui::None));
    // Clicked on the empty screen: the general menu.
    mv(&mut e, 500.0, 500.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    let Ui::Context(m) = &e.ui else { panic!("a menu") };
    assert!(m.target.is_none());
    tap(&mut e, vk::ESC);
    // On a line: its menu; X deletes it.
    drag_btn(&mut e, Btn::L, (100.0, 300.0), (400.0, 300.0));
    mv(&mut e, 250.0, 305.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    let Ui::Context(m) = &e.ui else { panic!("a menu") };
    assert_eq!(m.target, Some(e.doc.objects[0].id));
    tap(&mut e, vk::X);
    assert!(e.doc.objects.is_empty());
    assert_eq!(e.history.ops.last().unwrap().action, "deleted-object");
}

#[test]
fn parented_objects_move_and_turn_with_their_parent() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    // A parent rectangle round (500, 500) and a line beside it.
    drag_key(&mut e, vk::D, (500.0, 500.0), (600.0, 560.0));
    drag_btn(&mut e, Btn::L, (700.0, 500.0), (800.0, 500.0));
    let (pid, kid) = (e.doc.objects[0].id, e.doc.objects[1].id);
    // The line's end is selected; Ctrl+LButton a corner of the rectangle: it is active. T.
    let corner = e.doc.objects[0].points[0].p();
    mv(&mut e, corner.x, corner.y);
    key(&mut e, vk::CTRL, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::CTRL, false);
    tap(&mut e, vk::T);
    assert_eq!(e.doc.get(kid).unwrap().parent, Some(pid));
    assert_eq!(e.history.ops.last().unwrap().action, "parented");
    assert_eq!(e.parent_links().len(), 1);
    assert!(e.parent_links()[0].4, "the parent has the active point");
    // The parent can't become its child's child.
    key(&mut e, vk::CTRL, true);
    let lp = e.doc.get(kid).unwrap().points[0].p();
    mv(&mut e, lp.x, lp.y);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::CTRL, false);
    // Space-drag the parent by (0, 100): the child too.
    let before: Vec<(f64, f64)> = xy(&e, 1);
    mv(&mut e, 400.0, 470.0);
    key(&mut e, vk::SPACE, true);
    for k in 1..=10 {
        mv(&mut e, 400.0, 470.0 + 10.0 * k as f64);
    }
    key(&mut e, vk::SPACE, false);
    let after: Vec<(f64, f64)> = xy(&e, 1);
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((b.0 - a.0, b.1 - a.1), (0.0, 100.0));
    }
    let op = e.history.ops.last().unwrap();
    assert_eq!(op.changes.len(), 2, "one operation moves both");
    // Turn the parent by its R bar: the child turns about the same centre.
    let all: Vec<_> = e.doc.objects[0].points.iter().map(|p| p.id).collect();
    let _ = all;
    mv(&mut e, 500.0, 600.0);
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::TAB, false);
    let ctr = e.centre_of(pid).unwrap();
    let kid_before = e.doc.get(kid).unwrap().points[0].p();
    key(&mut e, vk::R, true);
    e.input(Input::Delta { dx: 0.0, dy: -75.0 });
    key(&mut e, vk::R, false);
    let kid_after = e.doc.get(kid).unwrap().points[0].p();
    assert!(((kid_after - ctr).len() - (kid_before - ctr).len()).abs() < 0.01, "turned about the parent's centre");
    assert!(kid_after.dist(kid_before) > 10.0);
    // Alt+T on the child: no parent; deleting a parent frees its children.
    let lp = e.doc.get(kid).unwrap().points[0].p();
    mv(&mut e, lp.x, lp.y);
    key(&mut e, vk::ALT, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    tap(&mut e, vk::T);
    key(&mut e, vk::ALT, false);
    assert_eq!(e.doc.get(kid).unwrap().parent, None);
    // Tab+T: the lines hidden.
    key(&mut e, vk::TAB, true);
    tap(&mut e, vk::T);
    key(&mut e, vk::TAB, false);
    assert!(!e.parent_lines);
}

#[test]
fn a_pasted_picture_is_a_locked_rectangle_at_its_pixel_size() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    mv(&mut e, 600.0, 400.0);
    let id = e.add_picture("pictures/cat.png".into(), 400, 300, Some(r"C:\Users\x\cat.png".into()), false).unwrap();
    let o = e.doc.get(id).unwrap().clone();
    assert_eq!(o.kind, drawdoo_edit::model::Kind::Picture);
    assert_eq!(xy(&e, 0), vec![(400.0, 250.0), (800.0, 250.0), (800.0, 550.0), (400.0, 550.0)]);
    let pic = o.picture.as_ref().unwrap();
    assert!(pic.lock_aspect && pic.lock_rotation && pic.selectable);
    assert_eq!(pic.source.as_deref(), Some(r"C:\Users\x\cat.png"));
    assert!(o.points.iter().all(|p| p.even), "even corners");
    assert!(drawdoo_edit::describe::looks_like(&o).contains(r"from C:\Users\x\cat.png"));
    // Too big for the screen: shrunk to fit (90 %), its aspect kept.
    let big = e.add_picture("pictures/big.png".into(), 4000, 2000, None, false).unwrap();
    let b = e.doc.get(big).unwrap().point_bounds();
    assert!(((b[2] - b[0]) - 1728.0).abs() < 0.5 && ((b[3] - b[1]) - 864.0).abs() < 0.5, "{b:?}");
    // A corner dragged (all four selected, so press one, then select it alone): the aspect stays.
    let corner = e.doc.get(id).unwrap().points[2].p();
    mv(&mut e, corner.x, corner.y);
    key(&mut e, vk::ALT, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    key(&mut e, vk::ALT, false);
    btn(&mut e, Btn::L, true);
    e.input(Input::Delta { dx: 200.0, dy: 0.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let q: Vec<drawdoo_edit::geom::V> = e.doc.get(id).unwrap().points.iter().map(|p| p.p()).collect();
    let (w, h) = ((q[1] - q[0]).len(), (q[3] - q[0]).len());
    assert!((w / h - 4.0 / 3.0).abs() < 1e-6, "{w} x {h}");
    assert!(w > 590.0, "it grew: {w}");
    assert_eq!((q[0].x.round(), q[0].y.round()), (400.0, 250.0), "the opposite corner stayed");
    // Deleting one corner: the picture stays whole.
    mv(&mut e, q[2].x, q[2].y);
    tap(&mut e, vk::X);
    assert_eq!(e.doc.get(id).unwrap().points.len(), 4);
}

#[test]
fn only_capslock_d_screen_pictures_count_as_screen_backgrounds() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    let screen = e.add_picture("pictures/screen.png".into(), 1920, 1080, Some(drawdoo_edit::editor::SCREEN_SOURCE.into()), true).unwrap();
    let pasted = e.add_picture("pictures/a.png".into(), 200, 100, Some(r"C:\x\a.png".into()), false).unwrap();
    let unsourced = e.add_picture("pictures/b.png".into(), 1920, 1080, None, true).unwrap();
    let bg = |id| Editor::is_screen_background(e.doc.get(id).unwrap());
    assert!(bg(screen));
    assert!(!bg(pasted) && !bg(unsourced));
}

#[test]
fn a_screen_picture_lies_under_everything_and_new_objects_on_it_become_its_children() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 100.0));
    let id = e.add_picture("pictures/screen.png".into(), 1920, 1080, None, true).unwrap();
    assert_eq!(e.doc.objects[0].id, id, "the bottom layer");
    let o = e.doc.get(id).unwrap();
    let pic = o.picture.as_ref().unwrap();
    assert!(!pic.selectable && pic.parent_here);
    // Not selectable: Ctrl+A leaves it, a press where it is draws (as if it were not there).
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::CTRL, false);
    assert!(e.selected().iter().all(|p| e.doc.locate(*p).unwrap().0 != 0));
    drag_btn(&mut e, Btn::L, (960.0, 540.0), (1160.0, 640.0));
    let line = e.doc.objects.last().unwrap().clone();
    assert_eq!(line.parent, Some(id), "new objects go to it");
    // In the picture's own pixels (the picture covers the screen 1:1).
    let on = drawdoo_edit::describe::looks(&line, &e.doc).on.unwrap();
    assert_eq!((on.picture, on.points), (id, vec![[960.0, 540.0], [1160.0, 640.0]]));
    // RButton on one of its points: its menu; E: selectable again, every padlock locked.
    mv(&mut e, 0.0, 0.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    assert!(matches!(&e.ui, Ui::Context(m) if m.kind == drawdoo_edit::editor::MenuKind::Picture));
    tap(&mut e, vk::E);
    let pic = e.doc.get(id).unwrap().picture.clone().unwrap();
    assert!(pic.selectable && pic.lock_aspect && pic.lock_scale && pic.lock_position && pic.lock_rotation);
}

#[test]
fn a_pictures_colours_are_blender_hsv_and_fit_to_screen_keeps_its_aspect_ratio() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    mv(&mut e, 300.0, 300.0);
    let id = e.add_picture("pictures/a.png".into(), 200, 100, None, false).unwrap();
    mv(&mut e, 1000.0, 200.0);
    tap(&mut e, vk::K4);
    let Ui::Color(p) = &e.ui else { panic!() };
    let col = p.cols.iter().position(|c| c.picture).expect("a picture column");
    assert!(!p.cols.iter().any(|c| c.fill), "no inside column for a picture");
    assert_eq!(p.cols[col].hsva, [0.5, 1.0, 1.0, 100.0]);
    // Saturation half way along its bar: 1 (unchanged); all the way left: 0 (grey).
    let t = p.cols[col].tracks[1];
    mv(&mut e, t[0] - 3.0, t[1] + t[3] / 2.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.get(id).unwrap().picture.as_ref().unwrap().hsv, [0.5, 0.0, 1.0]);
    tap(&mut e, vk::ESC);
    // Fit to screen: as large as fits, centred, its aspect kept.
    let c = e.doc.get(id).unwrap().points[0].p();
    mv(&mut e, c.x + 50.0, c.y + 50.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    tap(&mut e, vk::F);
    let b = e.doc.get(id).unwrap().point_bounds();
    assert_eq!((b[0].round(), b[1].round(), b[2].round(), b[3].round()), (0.0, 60.0, 1920.0, 1020.0));
}

/// Opens `id`'s menu (RButton near its first corner) and taps `k`.
fn picture_menu(e: &mut Editor, id: u64, k: u16) {
    let c = e.doc.get(id).unwrap().points[0].p();
    mv(e, c.x + 30.0, c.y + 30.0);
    btn(e, Btn::R, true);
    btn(e, Btn::R, false);
    assert!(matches!(&e.ui, Ui::Context(m) if m.kind == drawdoo_edit::editor::MenuKind::Picture));
    tap(e, k);
}

/// Puts `id`'s corners there, as if dragged one by one (the document handed back to the editor).
fn set_corners(e: &mut Editor, id: u64, q: [(f64, f64); 4]) {
    let mut doc = e.doc.clone();
    for (p, q) in doc.get_mut(id).unwrap().points.iter_mut().zip(q) {
        p.x = q.0;
        p.y = q.1;
    }
    e.replace_doc(doc, Vec::new());
}

fn rounded(b: [f64; 4]) -> (f64, f64, f64, f64) {
    (b[0].round(), b[1].round(), b[2].round(), b[3].round())
}

#[test]
fn fit_to_screen_keeps_the_ratio_shown_when_locked_and_fills_the_screen_when_free() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1040.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    mv(&mut e, 600.0, 500.0);
    // A 200 x 100 image, shown 600 x 200 (its corners dragged with the ratio free): 3 to 1, not the file's 2 to 1.
    let id = e.add_picture("pictures/a.png".into(), 200, 100, None, false).unwrap();
    set_corners(&mut e, id, [(300.0, 400.0), (900.0, 400.0), (900.0, 600.0), (300.0, 600.0)]);
    assert!(e.doc.get(id).unwrap().picture.as_ref().unwrap().lock_aspect);
    // Locked: as large as fits the whole screen (not only its work area), 3 to 1, centred.
    picture_menu(&mut e, id, vk::F);
    assert_eq!(rounded(e.doc.get(id).unwrap().point_bounds()), (0.0, 220.0, 1920.0, 860.0));
    // Free: over the whole screen, all four edges.
    picture_menu(&mut e, id, vk::A);
    assert!(!e.doc.get(id).unwrap().picture.as_ref().unwrap().lock_aspect);
    picture_menu(&mut e, id, vk::F);
    assert_eq!(rounded(e.doc.get(id).unwrap().point_bounds()), (0.0, 0.0, 1920.0, 1080.0));
    // A distorted picture (one corner dragged with the ratio free), then locked: the ratio of its frame (the
    // average of its opposite sides), not turned back to what it was (the fit was taken back before).
    set_corners(&mut e, id, [(100.0, 100.0), (500.0, 100.0), (600.0, 300.0), (100.0, 300.0)]);
    picture_menu(&mut e, id, vk::A);
    picture_menu(&mut e, id, vk::F);
    let o = e.doc.get(id).unwrap();
    let q: Vec<(f64, f64)> = o.points.iter().map(|p| (p.x.round(), p.y.round())).collect();
    // Frame 450 x 200 + the sides' slant: width (400 + 500) / 2, height the average of (0, 200) and (100, 200).
    let (fw, fh) = (450.0f64, (200.0f64 * 200.0 + 50.0 * 50.0).sqrt());
    let k = (1920.0 / fw).min(1080.0 / fh);
    let (w, h) = ((fw * k).round(), (fh * k).round());
    assert_eq!(q[0], ((960.0 - w / 2.0).round(), (540.0 - h / 2.0).round()));
    assert_eq!(q[2], ((960.0 + w / 2.0).round(), (540.0 + h / 2.0).round()));
    assert!(q[0].1 == 0.0 || q[0].0 == 0.0, "it reaches the screen's edges on one axis: {q:?}");
    assert_eq!(q[1].1, q[0].1, "not turned");
}

#[test]
fn creating_goes_on_after_the_key_is_let_go_until_a_click() {
    let mut e = ed();
    mv(&mut e, 100.0, 100.0);
    key(&mut e, vk::S, true);
    mv(&mut e, 150.0, 150.0);
    key(&mut e, vk::S, false);
    assert!(e.creating());
    // Still growing (from its centre) with the pointer.
    mv(&mut e, 200.0, 200.0);
    assert_eq!(xy(&e, 0), vec![(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)]);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(!e.creating());
    assert_eq!(e.doc.objects.len(), 1);
    assert_eq!(e.doc.objects[0].kind, Kind::Square);
    // A line: pressed, let go, still drawn; the click ends it where the pointer is.
    mv(&mut e, 400.0, 400.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 450.0, 400.0);
    btn(&mut e, Btn::L, false);
    mv(&mut e, 600.0, 400.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert_eq!(xy(&e, 1), vec![(400.0, 400.0), (600.0, 400.0)]);
    // Clicked twice without moving: a point.
    mv(&mut e, 800.0, 800.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert_eq!(e.doc.objects[2].name, "point-3");
}

#[test]
fn d_while_drawing_a_square_makes_a_rectangle_and_shift_swaps_them_while_held() {
    let mut e = ed();
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::S, true);
    key(&mut e, vk::S, false);
    mv(&mut e, 600.0, 550.0);
    assert_eq!(xy(&e, 0), vec![(400.0, 400.0), (600.0, 400.0), (600.0, 600.0), (400.0, 600.0)]);
    tap(&mut e, vk::D);
    assert_eq!(xy(&e, 0), vec![(400.0, 450.0), (600.0, 450.0), (600.0, 550.0), (400.0, 550.0)]);
    key(&mut e, vk::LSHIFT, true);
    assert_eq!(xy(&e, 0)[0], (400.0, 400.0), "Shift held: a square again");
    key(&mut e, vk::LSHIFT, false);
    assert_eq!(xy(&e, 0)[0], (400.0, 450.0));
    tap(&mut e, vk::S);
    tap(&mut e, vk::D);
    end_creating(&mut e);
    assert_eq!(e.doc.objects[0].kind, Kind::Rectangle);
}

#[test]
fn v_held_with_the_wheel_while_drawing_gives_more_or_fewer_points() {
    let mut e = ed();
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 600.0);
    key(&mut e, vk::V, true);
    e.input(Input::Wheel { notches: -1.0 });
    assert_eq!(e.doc.objects[0].points.len(), 3);
    e.input(Input::Wheel { notches: 2.0 });
    assert_eq!(e.doc.objects[0].points.len(), 5);
    key(&mut e, vk::V, false);
    key(&mut e, vk::D, false);
    // Without V the wheel rounds it again.
    e.input(Input::Wheel { notches: 1.0 });
    end_creating(&mut e);
    let o = &e.doc.objects[0];
    assert_eq!((o.kind, o.name.as_str()), (Kind::Pentagon, "pentagon-1"));
    assert!(drawdoo_edit::describe::looks_like(o).contains("rounded pentagon"), "{}", drawdoo_edit::describe::looks_like(o));
    // Its points lie in the box drawn (400..600 both ways), the top one in the middle.
    assert!(o.points.iter().all(|p| p.x > 399.0 && p.x < 601.0 && p.y > 399.0 && p.y < 601.0));
    assert_eq!(xy(&e, 0)[0], (500.0, 400.0));
}

#[test]
fn two_tapped_keeps_its_bar_until_a_click_and_two_again_switches_even_and_free() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    drag_key(&mut e, vk::D, (500.0, 500.0), (600.0, 560.0));
    assert!(e.doc.objects[0].points.iter().all(|p| p.even));
    mv(&mut e, 900.0, 600.0);
    let n = e.history.ops.len();
    tap(&mut e, vk::K2);
    assert!(e.popup().is_some(), "a quick tap: the bar stays");
    tap(&mut e, vk::K2);
    assert!(e.doc.objects[0].points.iter().all(|p| !p.even), "2 again: free");
    // The bar follows the pointer until a click confirms it.
    e.input(Input::Delta { dx: 0.0, dy: -30.0 });
    assert!(e.popup().is_some());
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(e.popup().is_none());
    assert_eq!(e.history.ops.len(), n + 1);
    assert_eq!(e.history.ops[n].action, "roundness");
    // Held: the bar shows after a moment, and the pointer sets the roundness.
    key(&mut e, vk::K2, true);
    assert!(e.popup().is_none(), "not yet");
    e.now += 300;
    e.tick();
    let bar = e.popup().unwrap();
    assert!(bar.label.contains("0.15") || bar.title.contains("Roundness"), "{} {}", bar.title, bar.label);
    e.input(Input::Delta { dx: 0.0, dy: -100.0 });
    key(&mut e, vk::K2, false);
    let f = round_frac(&e, 0, 0);
    assert!(f > 0.3, "{f}");
    assert_eq!(e.history.ops.last().unwrap().action, "roundness");
}

#[test]
fn r_and_e_with_one_point_selected_turn_and_scale_its_handles() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    // An arc through three points, all smooth; the middle point alone selected.
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 300.0, 300.0);
    mv(&mut e, 500.0, 300.0);
    e.input(Input::Wheel { notches: 6.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let mid = e.doc.objects[0].points[1].id;
    let at = e.doc.objects[0].points[1].p();
    mv(&mut e, at.x, at.y);
    key(&mut e, vk::ALT, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::ALT, false);
    assert_eq!(e.selected(), &[mid]);
    let before = e.doc.objects[0].points.iter().map(|p| p.p()).collect::<Vec<_>>();
    // E: its handles grow; the points stay where they are.
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::E, true);
    e.input(Input::Delta { dx: 0.0, dy: -80.0 });
    key(&mut e, vk::E, false);
    let p = &e.doc.objects[0].points[1];
    let h = p.handles.expect("its handles are set by hand now");
    assert!(h.len[0] > 1.05 && h.len[1] > 1.05, "{h:?}");
    assert_eq!(e.doc.objects[0].points.iter().map(|p| p.p()).collect::<Vec<_>>(), before);
    // R: they turn together (still aligned).
    key(&mut e, vk::R, true);
    e.input(Input::Delta { dx: 0.0, dy: -40.0 });
    key(&mut e, vk::R, false);
    let h = e.doc.objects[0].points[1].handles.unwrap();
    assert!(h.turn[0].abs() > 0.05 && (h.turn[0] - h.turn[1]).abs() < 1e-9, "{h:?}");
    assert_eq!(e.history.ops.last().unwrap().action, "handles");
}

#[test]
fn ticks_show_on_rounded_corners_and_drag_wheel_x_and_lwin_change_them() {
    let mut e = ed();
    // A rectangle 200 x 120, rounded 0.45 (27 px), even.
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 560.0);
    e.input(Input::Wheel { notches: 3.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let close = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
    assert!(close(e.doc.objects[0].points[0].round, [27.0, 27.0]));
    assert_eq!(e.grips().ticks.len(), 8, "its points are selected: all their ticks show");
    // A press on a tick selects it; dragged along its side, both sides (even) follow.
    mv(&mut e, 427.0, 440.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 440.0, 441.0);
    mv(&mut e, 450.0, 442.0);
    btn(&mut e, Btn::L, false);
    assert!(close(e.doc.objects[0].points[0].round, [50.0, 50.0]), "{:?}", e.doc.objects[0].points[0].round);
    assert_eq!(e.history.ops.last().unwrap().action, "roundness");
    assert!(e.selected().is_empty());
    assert_eq!(e.grips().ticks.iter().filter(|t| t.3).count(), 1);
    // The wheel: a notch less (0.1 of the bar).
    e.input(Input::Wheel { notches: -1.0 });
    assert!(close(e.doc.objects[0].points[0].round, [44.0, 44.0]), "{:?}", e.doc.objects[0].points[0].round);
    // LAlt and the wheel: that side only, and the corner goes free.
    key(&mut e, vk::LALT, true);
    e.input(Input::Wheel { notches: -1.0 });
    key(&mut e, vk::LALT, false);
    let r = e.doc.objects[0].points[0].round;
    assert!(!e.doc.objects[0].points[0].even && (r[0] - 44.0).abs() < 1e-6 && r[1] < 44.0, "{r:?}");
    // X on a tick: its side's roundness goes.
    mv(&mut e, 400.0, 484.0);
    tap(&mut e, vk::X);
    assert_eq!(e.doc.objects[0].points[0].round[0], 0.0);
    assert_eq!(e.doc.objects[0].points.len(), 4);
    // LWin+click on a tick: the corner becomes two points on the curve.
    mv(&mut e, 590.0, 450.0);
    let at = e.grips().ticks.iter().map(|t| t.0).find(|p| p.dist(drawdoo_edit::geom::v(600.0, 440.0)) < 60.0).unwrap();
    mv(&mut e, at.x, at.y);
    key(&mut e, vk::LWIN, true);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::LWIN, false);
    assert_eq!(e.doc.objects[0].points.len(), 5);
    assert_eq!(e.history.ops.last().unwrap().action, "baked");
    assert!(!e.show_handles, "LWin used with a click: no tap");
}

#[test]
fn lwin_shows_handles_which_drag_aligned_or_alone_and_lwin_click_aligns_them() {
    let mut e = ed();
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 300.0, 300.0);
    mv(&mut e, 500.0, 300.0);
    e.input(Input::Wheel { notches: 6.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    let mid = e.doc.objects[0].points[1].p();
    mv(&mut e, mid.x, mid.y + 30.0);
    assert!(e.grips().handles.is_empty());
    tap(&mut e, vk::LWIN);
    assert!(e.show_handles);
    let hs = e.grips().handles;
    let out = hs.iter().find(|h| h.0.dist(mid) < 0.5 && h.1.x > mid.x).unwrap().1;
    assert!(hs.iter().all(|h| h.2), "automatic");
    // Dragged: the other handle turns with it.
    mv(&mut e, out.x, out.y);
    btn(&mut e, Btn::L, true);
    mv(&mut e, out.x, out.y - 15.0);
    mv(&mut e, out.x, out.y - 30.0);
    btn(&mut e, Btn::L, false);
    let h = e.doc.objects[0].points[1].handles.expect("set by hand");
    assert!(h.aligned() && h.turn[0].abs() > 0.05, "{h:?}");
    assert!(e.pinned(e.doc.objects[0].points[1].id));
    // With LWin: alone (they break).
    mv(&mut e, mid.x, mid.y + 30.0);
    let inn = e.grips().handles.iter().find(|h| h.0.dist(mid) < 0.5 && h.1.x < mid.x).unwrap().1;
    key(&mut e, vk::LWIN, true);
    mv(&mut e, inn.x, inn.y);
    btn(&mut e, Btn::L, true);
    mv(&mut e, inn.x, inn.y + 20.0);
    mv(&mut e, inn.x, inn.y + 40.0);
    btn(&mut e, Btn::L, false);
    let h = e.doc.objects[0].points[1].handles.unwrap();
    assert!(!h.aligned(), "{h:?}");
    // LWin+click, wherever it is: the selected points' handles aligned again (still set by hand).
    key(&mut e, vk::LWIN, false);
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::CTRL, false);
    key(&mut e, vk::LWIN, true);
    mv(&mut e, 900.0, 900.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    let h = e.doc.objects[0].points[1].handles.unwrap();
    assert!(h.aligned(), "{h:?}");
    // LAlt+drag on a tip: alone too (they break again).
    key(&mut e, vk::LWIN, false);
    mv(&mut e, mid.x, mid.y + 30.0);
    let inn = e.grips().handles.iter().find(|h| h.0.dist(mid) < 0.5 && h.1.x < mid.x).unwrap().1;
    mv(&mut e, inn.x, inn.y);
    key(&mut e, vk::LALT, true);
    btn(&mut e, Btn::L, true);
    mv(&mut e, inn.x, inn.y + 20.0);
    mv(&mut e, inn.x, inn.y + 40.0);
    btn(&mut e, Btn::L, false);
    key(&mut e, vk::LALT, false);
    assert!(!e.doc.objects[0].points[1].handles.unwrap().aligned());
    // LWin+Rmouse, wherever it is: the selected points sharp (curvature 0), hand-set handles aligned.
    key(&mut e, vk::LWIN, true);
    mv(&mut e, 900.0, 900.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    key(&mut e, vk::LWIN, false);
    assert!(matches!(e.ui, Ui::None), "no menu");
    assert!(e.doc.objects[0].points.iter().all(|p| p.curvature == 0.0));
    assert!(e.doc.objects[0].points[1].handles.unwrap().aligned());
    assert!(e.show_handles, "LWin used: still shown");
}

#[test]
fn lalt_with_the_wheel_changes_one_side_and_lalt_tapped_3_puts_the_thickness_back() {
    let mut e = ed();
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    mv(&mut e, 100.0, 300.0);
    btn(&mut e, Btn::L, true);
    mv(&mut e, 300.0, 300.0);
    mv(&mut e, 500.0, 300.0);
    e.input(Input::Wheel { notches: 6.0 });
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    // The middle point pressed, LAlt, the wheel: one side's curvature (towards the nearer neighbour).
    let mid = e.doc.objects[0].points[1].p();
    mv(&mut e, mid.x, mid.y);
    btn(&mut e, Btn::L, true);
    key(&mut e, vk::LALT, true);
    e.input(Input::Wheel { notches: -3.0 });
    key(&mut e, vk::LALT, false);
    btn(&mut e, Btn::L, false);
    let h = e.doc.objects[0].points[1].handles.expect("one side changed");
    assert!((h.len[0] - h.len[1]).abs() > 0.2, "{h:?}");
    // 3's bar: thicker; LAlt and a quick 3: as made.
    let t0: Vec<f64> = e.doc.objects[0].points.iter().map(|p| p.thickness).collect();
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::CTRL, false);
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::K3, true);
    e.input(Input::Delta { dx: 0.0, dy: -100.0 });
    key(&mut e, vk::K3, false);
    assert!(e.doc.objects[0].points[0].thickness > t0[0] + 1.0);
    key(&mut e, vk::LALT, true);
    tap(&mut e, vk::K3);
    key(&mut e, vk::LALT, false);
    assert_eq!(e.doc.objects[0].points.iter().map(|p| p.thickness).collect::<Vec<_>>(), t0);
    assert_eq!(e.history.ops.last().unwrap().action, "reset");
    // LAlt and a quick 1: the curvature and handles as made.
    key(&mut e, vk::LALT, true);
    tap(&mut e, vk::K1);
    key(&mut e, vk::LALT, false);
    assert!(e.doc.objects[0].points[1].handles.is_none());
}

#[test]
fn f1_with_a_key_sets_what_lmouse_draws_and_f2_flips_s_and_d() {
    let mut e = ed();
    key(&mut e, vk::F1, true);
    tap(&mut e, vk::Q);
    key(&mut e, vk::F1, false);
    assert_eq!(e.defaults.lmouse, drawdoo_edit::stored::Make::Free);
    assert!(!e.effects.contains(&Effect::ListRecent), "F1 with a key: not its own job");
    mv(&mut e, 100.0, 100.0);
    btn(&mut e, Btn::L, true);
    for k in 1..=30 {
        mv(&mut e, 100.0 + k as f64 * 5.0, 100.0 + (k as f64 * 0.3).sin() * 20.0);
    }
    btn(&mut e, Btn::L, false);
    end_creating(&mut e);
    assert_eq!(e.doc.objects[0].kind, Kind::Free);
    key(&mut e, vk::F1, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::F1, false);
    assert!(!e.mag.on, "F1 with a key: not the magnifier");
    tap(&mut e, vk::F1);
    assert!(e.mag.on, "F1 alone: the magnifier");
    tap(&mut e, vk::F1);
    assert!(!e.mag.on);
    // F2 and S: S grows from a corner.
    key(&mut e, vk::F2, true);
    tap(&mut e, vk::S);
    key(&mut e, vk::F2, false);
    drag_key(&mut e, vk::S, (500.0, 500.0), (550.0, 550.0));
    assert_eq!(xy(&e, 1)[0], (500.0, 500.0));
}

#[test]
fn pictures_distort_with_the_aspect_free_and_mirror_mode_keeps_the_image_in_place() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    mv(&mut e, 500.0, 400.0);
    let id = e.add_picture("pictures/a.png".into(), 200, 100, None, false).unwrap();
    {
        let o = e.doc.get(id).unwrap();
        assert_eq!(o.picture.as_ref().unwrap().tex, vec![[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]]);
        assert_eq!(o.points[0].thickness, 1.0, "a 1 px border");
    }
    // The aspect ratio locked (as it comes): one corner dragged resizes it, steadily (no jumping back).
    let c0 = e.doc.get(id).unwrap().points[2].p();
    mv(&mut e, 1700.0, 1000.0);
    key(&mut e, vk::ALT, true);
    tap(&mut e, vk::A);
    key(&mut e, vk::ALT, false);
    mv(&mut e, c0.x, c0.y);
    btn(&mut e, Btn::L, true);
    let mut sizes = Vec::new();
    for k in 1..=6 {
        e.input(Input::Delta { dx: 10.0, dy: 5.0 });
        let o = e.doc.get(id).unwrap();
        sizes.push((o.points[1].p() - o.points[0].p()).len().round());
        let _ = k;
    }
    btn(&mut e, Btn::L, false);
    assert!(sizes.windows(2).all(|w| w[1] >= w[0]), "{sizes:?}");
    // The aspect ratio free: a corner dragged distorts it (the others stay).
    e.doc.get_mut(id).unwrap().picture.as_mut().unwrap().lock_aspect = false;
    let before: Vec<_> = e.doc.get(id).unwrap().points.iter().map(|p| p.p()).collect();
    mv(&mut e, before[2].x, before[2].y);
    btn(&mut e, Btn::L, true);
    e.input(Input::Delta { dx: 40.0, dy: -20.0 });
    btn(&mut e, Btn::L, false);
    let after: Vec<_> = e.doc.get(id).unwrap().points.iter().map(|p| p.p()).collect();
    assert_eq!((after[0], after[1], after[3]), (before[0], before[1], before[3]));
    assert!(after[2].dist(before[2] + drawdoo_edit::geom::v(40.0, -20.0)) < 0.5, "{:?}", after[2]);
}

#[test]
fn two_held_with_a_tick_selected_sets_that_sides_roundness() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    // A free rectangle 200 x 120, rounded 0.45.
    mv(&mut e, 500.0, 500.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 600.0, 560.0);
    tap(&mut e, vk::K2);
    e.input(Input::Wheel { notches: 3.0 });
    key(&mut e, vk::D, false);
    end_creating(&mut e);
    let r0 = e.doc.objects[0].points[0].round;
    assert!(!e.doc.objects[0].points[0].even && r0[1] > 40.0, "{r0:?}");
    // The top left corner's outgoing tick (along the top side) selected, then 2 held: only that side.
    let at = drawdoo_edit::geom::v(400.0 + r0[1], 440.0);
    mv(&mut e, at.x, at.y);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    mv(&mut e, 900.0, 600.0);
    key(&mut e, vk::K2, true);
    e.input(Input::Delta { dx: 0.0, dy: 90.0 });
    key(&mut e, vk::K2, false);
    let r = e.doc.objects[0].points[0].round;
    assert!(r[1] < r0[1] - 5.0 && (r[0] - r0[0]).abs() < 1e-9, "{r0:?} -> {r:?}");
}

/// A rectangle 200 x 100 from (400, 450), nothing selected.
fn a_rectangle(e: &mut Editor) -> u64 {
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    mv(e, 500.0, 500.0);
    key(e, vk::D, true);
    mv(e, 600.0, 550.0);
    key(e, vk::D, false);
    end_creating(e);
    key(e, vk::ALT, true);
    tap(e, vk::A);
    key(e, vk::ALT, false);
    e.doc.objects.last().unwrap().id
}

/// RButton on (x, y), then the menu item with letter `k`.
fn menu_item(e: &mut Editor, x: f64, y: f64, k: u16) {
    mv(e, x, y);
    btn(e, Btn::R, true);
    btn(e, Btn::R, false);
    assert!(matches!(&e.ui, Ui::Context(_)), "a menu at {x} {y}");
    tap(e, k);
}

#[test]
fn any_object_may_lock_its_aspect_ratio_then_a_dragged_corner_scales_it() {
    let mut e = ed();
    let id = a_rectangle(&mut e);
    assert!(!e.doc.get(id).unwrap().lock_aspect, "free, as before");
    menu_item(&mut e, 600.0, 550.0, vk::L);
    assert!(e.doc.get(id).unwrap().lock_aspect);
    assert!(!matches!(e.ui, Ui::Context(_)), "the menu closed");
    // The bottom right corner dragged 40 px to the right: the whole rectangle grows 1.2 times from its
    // top left corner (the opposite one), proportions kept.
    mv(&mut e, 600.0, 550.0);
    btn(&mut e, Btn::L, true);
    for _ in 0..4 {
        e.input(Input::Delta { dx: 10.0, dy: 0.0 });
    }
    btn(&mut e, Btn::L, false);
    assert_eq!(xy(&e, 0), vec![(400.0, 450.0), (640.0, 450.0), (640.0, 570.0), (400.0, 570.0)]);
    // Saved with the object; undone in one step.
    assert_eq!(saved(&e, id)["locks"], serde_json::json!(["proportions"]));
    key(&mut e, vk::CTRL, true);
    tap(&mut e, vk::Z);
    key(&mut e, vk::CTRL, false);
    assert_eq!(xy(&e, 0), vec![(400.0, 450.0), (600.0, 450.0), (600.0, 550.0), (400.0, 550.0)]);
    // Free again (the same item): a dragged corner moves alone.
    menu_item(&mut e, 600.0, 550.0, vk::L);
    assert!(!e.doc.get(id).unwrap().lock_aspect);
    mv(&mut e, 600.0, 550.0);
    btn(&mut e, Btn::L, true);
    for _ in 0..4 {
        e.input(Input::Delta { dx: 10.0, dy: 0.0 });
    }
    btn(&mut e, Btn::L, false);
    assert_eq!(xy(&e, 0), vec![(400.0, 450.0), (600.0, 450.0), (640.0, 550.0), (400.0, 550.0)]);
}

/// An object as the file says it.
fn saved(e: &Editor, id: u64) -> serde_json::Value {
    let text = draw_core::file::Open::text_of(&e.doc, std::path::Path::new("."), |_| None);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["objects"][e.doc.index(id).unwrap()].clone()
}

#[test]
fn any_object_may_take_new_objects_drawn_on_it_as_children() {
    let mut e = ed();
    let id = a_rectangle(&mut e);
    menu_item(&mut e, 600.0, 550.0, vk::P);
    assert!(e.doc.get(id).unwrap().parent_here);
    assert_eq!(saved(&e, id)["takes-in"], serde_json::json!(true));
    // A line drawn on it: its child; one drawn elsewhere: no parent.
    drag_btn(&mut e, Btn::L, (450.0, 500.0), (550.0, 520.0));
    let on = e.doc.objects.last().unwrap().clone();
    assert_ne!(on.id, id);
    assert_eq!(on.parent, Some(id));
    drag_btn(&mut e, Btn::L, (1000.0, 800.0), (1100.0, 800.0));
    assert_eq!(e.doc.objects.last().unwrap().parent, None);
    // An open object (a slanted line) with it on: what starts within its bounds goes to it.
    drag_btn(&mut e, Btn::L, (1200.0, 300.0), (1400.0, 500.0));
    let line = e.doc.objects.last().unwrap().id;
    e.doc.get_mut(line).unwrap().parent_here = true;
    drag_btn(&mut e, Btn::L, (1380.0, 320.0), (1500.0, 320.0));
    assert_eq!(e.doc.objects.last().unwrap().parent, Some(line));
    // Off again: no more children.
    menu_item(&mut e, 600.0, 550.0, vk::P);
    assert!(!e.doc.get(id).unwrap().parent_here);
}

#[test]
fn the_snip_is_click_move_click_and_its_rbutton_going_up_changes_nothing() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    // LWin+RButton (command 24): the first corner where the pointer is; drawn as any object, it goes on after.
    mv(&mut e, 100.0, 100.0);
    e.begin_snip();
    assert!(e.snipping() && e.creating());
    // The RButton let go (AutoHotkey's command 25, or the hooks): it goes on following the pointer.
    e.snip_released(Btn::R);
    btn(&mut e, Btn::R, false);
    assert!(e.snipping());
    for k in 1..=10 {
        mv(&mut e, 100.0 + 20.0 * k as f64, 100.0 + 10.0 * k as f64);
    }
    assert!(e.snipping() && e.creating(), "no button held, the rectangle follows");
    // A Lmouse click: the opposite corner, the picture taken.
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(!e.snipping() && !e.creating());
    let id = e.doc.objects.last().unwrap().id;
    assert_eq!(xy(&e, e.doc.objects.len() - 1), vec![(100.0, 100.0), (300.0, 100.0), (300.0, 200.0), (100.0, 200.0)]);
    assert!(e.effects.contains(&Effect::Grab(id)));
    // A click on the first corner itself (no move yet): nothing to take; it goes on.
    e.effects.clear();
    let n = e.doc.objects.len();
    mv(&mut e, 500.0, 500.0);
    e.begin_snip();
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(e.snipping() && e.doc.objects.len() == n);
    mv(&mut e, 530.0, 515.0);
    mv(&mut e, 560.0, 530.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(!e.snipping() && e.doc.objects.len() == n + 1);
    assert_eq!(xy(&e, n)[0], (500.0, 500.0));
    // A Rmouse click while it follows: nothing made.
    e.effects.clear();
    e.begin_snip();
    mv(&mut e, 700.0, 650.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    assert!(!e.snipping() && e.doc.objects.len() == n + 1 && e.effects.contains(&Effect::SnipEnded));
}

#[test]
fn the_snip_draws_a_sharp_rectangle_from_its_corner_that_becomes_a_pinned_picture() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    // A screen picture with "Parent new objects here" on: the pin is not its child.
    let bg = e.add_picture("pictures/screen.png".into(), 1920, 1080, None, true).unwrap();
    // LWin+RButton, the RButton let go: the rectangle follows the pointer from its first corner; a click ends it.
    mv(&mut e, 100.0, 100.0);
    e.begin_snip();
    btn(&mut e, Btn::R, false);
    assert!(e.snipping() && e.creating());
    mv(&mut e, 200.0, 150.0);
    mv(&mut e, 300.0, 200.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    // The wheel does nothing to it.
    e.input(Input::Wheel { notches: 5.0 });
    assert!(!e.snipping());
    let id = e.doc.objects.last().unwrap().id;
    assert_eq!(xy(&e, e.doc.objects.len() - 1), vec![(100.0, 100.0), (300.0, 100.0), (300.0, 200.0), (100.0, 200.0)]);
    assert!(e.doc.objects.last().unwrap().points.iter().all(|p| p.round == [0.0; 2]), "sharp");
    assert!(e.effects.contains(&Effect::Grab(id)), "{:?}", e.effects);
    e.effects.clear();
    // The host's capture: a picture pinned on top, its aspect ratio locked, nobody's child.
    e.grabbed(id, "pictures/snip.png".into(), 200, 100, drawdoo_edit::geom::v(100.0, 100.0));
    let o = e.doc.objects.last().unwrap();
    let pic = o.picture.as_ref().unwrap();
    assert_eq!((o.id, o.kind, o.parent), (id, Kind::Picture, None));
    // A snip is only options every object has: Sticky on.
    assert!(o.sticky && pic.lock_aspect && pic.selectable);
    assert_ne!(e.doc.objects[0].id, id);
    assert_eq!(e.doc.objects[0].id, bg);
    // Pressed anywhere on it: dragged whole; let go, its points are too (a pin shows no handles).
    drag_btn(&mut e, Btn::L, (150.0, 150.0), (170.0, 160.0));
    assert_eq!(xy(&e, e.doc.objects.len() - 1), vec![(120.0, 110.0), (320.0, 110.0), (320.0, 210.0), (120.0, 210.0)]);
    assert!(e.selected().is_empty(), "{:?}", e.selected());
    // A click on it: nothing changes, nothing stays selected.
    mv(&mut e, 200.0, 160.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    assert!(e.selected().is_empty());
    assert_eq!(xy(&e, e.doc.objects.len() - 1)[0], (120.0, 110.0));
    // Dragged by a corner: scaled from the opposite one, never distorted.
    mv(&mut e, 320.0, 210.0);
    btn(&mut e, Btn::L, true);
    for _ in 0..4 {
        e.input(Input::Delta { dx: 20.0, dy: 0.0 });
    }
    btn(&mut e, Btn::L, false);
    let q: Vec<(f64, f64)> = xy(&e, e.doc.objects.len() - 1);
    let (w, h) = (q[1].0 - q[0].0, q[3].1 - q[0].1);
    assert!((w / h - 2.0).abs() < 0.02 && w > 250.0, "{q:?}");
    assert_eq!(q[0], (120.0, 110.0), "the opposite corner stays: {q:?}");
    assert!(e.selected().is_empty());
    // Esc while snipping: nothing made.
    let n = e.doc.objects.len();
    mv(&mut e, 500.0, 500.0);
    e.begin_snip();
    mv(&mut e, 600.0, 600.0);
    tap(&mut e, vk::ESC);
    assert!(!e.snipping() && e.doc.objects.len() == n && e.effects.contains(&Effect::SnipEnded));
}

#[test]
fn sticky_is_an_option_of_every_object_and_a_snip_without_it_is_an_ordinary_picture() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    // A slanted line, made sticky from its menu (RButton on its stroke, T).
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (700.0, 500.0));
    let line = e.doc.objects[0].id;
    tap(&mut e, vk::ESC);
    mv(&mut e, 400.0, 300.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    let Ui::Context(m) = &e.ui else { panic!("{:?}", e.ui) };
    let it = m.menu.items.iter().find(|i| i.key == 't').expect("a Sticky item");
    assert_eq!(it.label, "Sticky: Off");
    assert!(!it.tip.is_empty());
    tap(&mut e, vk::T);
    assert!(e.doc.get(line).unwrap().sticky);
    // Where Drawdoo takes the mouse while it is off: along the stroke and round the points, not the whole box.
    let rects = e.sticky_rects(16.0);
    let covered = |x: f64, y: f64| rects.iter().any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
    assert!(covered(400.0, 300.0) && covered(100.0, 100.0) && covered(700.0, 500.0) && covered(250.0, 200.0));
    assert!(!covered(650.0, 150.0) && !covered(150.0, 450.0), "the box's empty corners pass");
    // Pressed on its stroke: dragged whole; let go, nothing stays selected.
    drag_btn(&mut e, Btn::L, (400.0, 300.0), (450.0, 320.0));
    assert_eq!(xy(&e, 0), vec![(150.0, 120.0), (750.0, 520.0)]);
    assert!(e.selected().is_empty());
    // A snip turned not sticky: an ordinary picture (a press inside draws, as on any picture).
    mv(&mut e, 1000.0, 600.0);
    e.begin_snip();
    mv(&mut e, 1200.0, 700.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    let snip = e.doc.objects.last().unwrap().id;
    e.grabbed(snip, "pictures/snip.png".into(), 200, 100, drawdoo_edit::geom::v(1000.0, 600.0));
    assert!(e.doc.get(snip).unwrap().sticky);
    mv(&mut e, 1100.0, 650.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    assert!(matches!(&e.ui, Ui::Context(m) if m.kind == drawdoo_edit::editor::MenuKind::Picture));
    tap(&mut e, vk::T);
    assert!(!e.doc.get(snip).unwrap().sticky);
    let n = e.doc.objects.len();
    drag_btn(&mut e, Btn::L, (1050.0, 630.0), (1150.0, 680.0));
    assert_eq!(e.doc.objects.len(), n + 1, "a new line drawn on it");
    assert_eq!(xy(&e, n - 1)[0], (1000.0, 600.0), "the picture stayed");
}

#[test]
fn f1_toggles_the_magnifier_and_f2_f3_with_the_wheel_set_its_size_and_zoom() {
    let mut e = ed();
    let (size0, zoom0) = (e.mag.size, e.mag.zoom);
    tap(&mut e, vk::F1);
    assert!(e.mag.on);
    // F2 held + wheel: larger; F2 let go: no rename.
    key(&mut e, vk::F2, true);
    e.input(Input::Wheel { notches: 2.0 });
    key(&mut e, vk::F2, false);
    assert!(e.mag.size > size0 && e.mag.zoom == zoom0);
    assert!(matches!(e.ui, Ui::None), "no rename while the magnifier is on");
    // F3 held + wheel: more zoom; no menu.
    key(&mut e, vk::F3, true);
    e.input(Input::Wheel { notches: 3.0 });
    key(&mut e, vk::F3, false);
    assert!(e.mag.zoom > zoom0);
    assert!(matches!(e.ui, Ui::None), "no F3 menu while the magnifier is on");
    // The tips bar says so.
    assert!(e.tips_now().iter().any(|t| t.text == "Magnifier: its zoom"));
    // Limits.
    key(&mut e, vk::F2, true);
    e.input(Input::Wheel { notches: -100.0 });
    key(&mut e, vk::F2, false);
    assert!(e.mag.size >= 80.0);
    // F4 and the wheel: the host makes the mouse slower, or faster again. Its panel stays away.
    e.effects.clear();
    key(&mut e, vk::F4, true);
    e.input(Input::Wheel { notches: -2.0 });
    e.input(Input::Wheel { notches: 1.0 });
    key(&mut e, vk::F4, false);
    assert_eq!(e.effects.iter().filter(|f| matches!(f, Effect::SlowMouse(_))).cloned().collect::<Vec<_>>(), [Effect::SlowMouse(-2.0), Effect::SlowMouse(1.0)]);
    assert!(matches!(e.ui, Ui::None), "no settings of new objects while the magnifier is on");
    // Off: F2 renames and F3 opens its menu again; the wheel with them does nothing to the magnifier.
    tap(&mut e, vk::F1);
    assert!(!e.mag.on);
    tap(&mut e, vk::F3);
    assert!(matches!(&e.ui, Ui::Context(m) if m.menu.title.starts_with("Space")));
}

#[test]
fn a_clip_grows_from_its_centre_with_g_and_from_its_corner_with_space_g() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    let clip = |e: &mut Editor, space: bool| {
        mv(e, 500.0, 500.0);
        if space {
            key(e, vk::SPACE, true);
        }
        key(e, vk::G, true);
        mv(e, 550.0, 520.0);
        mv(e, 600.0, 540.0);
        key(e, vk::G, false);
        if space {
            key(e, vk::SPACE, false);
        }
        e.effects.clear();
        btn(e, Btn::L, true);
        btn(e, Btn::L, false);
        let id = e.doc.objects.last().unwrap().id;
        assert!(e.effects.contains(&Effect::Grab(id)), "{:?}", e.effects);
        xy(e, e.doc.objects.len() - 1)
    };
    assert_eq!(clip(&mut e, false), [(400.0, 460.0), (600.0, 460.0), (600.0, 540.0), (400.0, 540.0)]);
    assert_eq!(clip(&mut e, true), [(500.0, 500.0), (600.0, 500.0), (600.0, 540.0), (500.0, 540.0)]);

    // What Space+G did before is in the menu of closed shapes, where there is a screen under them.
    mv(&mut e, 1000.0, 600.0);
    key(&mut e, vk::D, true);
    mv(&mut e, 1100.0, 650.0);
    key(&mut e, vk::D, false);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    let id = e.doc.objects.last().unwrap().id;
    let labels = |e: &Editor| match &e.ui {
        Ui::Context(m) => m.menu.items.iter().map(|i| i.label.clone()).collect::<Vec<_>>(),
        _ => vec![],
    };
    let open = |e: &mut Editor| {
        e.effects.clear();
        mv(e, 1000.0, 550.0);
        btn(e, Btn::R, true);
        btn(e, Btn::R, false);
    };
    open(&mut e);
    assert!(labels(&e).iter().any(|l| l.starts_with("Comment")) && !labels(&e).contains(&"Fill with the screen".to_string()), "{:?}", labels(&e));
    tap(&mut e, vk::ESC);
    e.over_screen = true;
    open(&mut e);
    assert!(labels(&e).contains(&"Fill with the screen".to_string()));
    tap(&mut e, vk::G);
    assert!(e.effects.contains(&Effect::Grab(id)));
    // And its comment.
    open(&mut e);
    tap(&mut e, vk::W);
    assert!(e.wants_text());
    for c in "look here".chars() {
        e.input(Input::Char(c));
    }
    tap(&mut e, vk::ENTER);
    assert_eq!(e.doc.get(id).unwrap().comments, ["look here"]);
}

#[test]
fn copy_image_is_on_every_pictures_menu_and_pasting_it_makes_another_one_like_it() {
    let mut e = ed();
    e.screen = [0.0, 0.0, 1920.0, 1080.0];
    e.desktop = [0.0, 0.0, 1920.0, 1080.0];
    // A snip.
    mv(&mut e, 100.0, 100.0);
    e.begin_snip();
    mv(&mut e, 300.0, 200.0);
    btn(&mut e, Btn::L, true);
    btn(&mut e, Btn::L, false);
    let id = e.doc.objects[0].id;
    e.grabbed(id, "pictures/snip.png".into(), 200, 100, drawdoo_edit::geom::v(100.0, 100.0));
    let snip = e.doc.get(id).unwrap().clone();
    assert!(drawdoo_edit::editor::shows_whole_image(&snip));
    // RButton on it, I: the host copies it.
    e.effects.clear();
    mv(&mut e, 200.0, 150.0);
    btn(&mut e, Btn::R, true);
    btn(&mut e, Btn::R, false);
    assert!(matches!(&e.ui, Ui::Context(m) if m.menu.items.iter().any(|i| i.key == 'i' && i.label == "Copy image" && i.enabled)));
    tap(&mut e, 0x49);
    assert!(e.effects.contains(&Effect::CopyPicture(id)), "{:?}", e.effects);
    // Pasted (the host hands the object back): another snip, sticky too, centred on the pointer.
    mv(&mut e, 1000.0, 500.0);
    e.paste_objects(&[snip.clone()], false);
    let o = e.doc.objects.last().unwrap();
    assert!(e.doc.objects.len() == 2 && o.id != id && o.sticky && Editor::is_snip(o));
    assert_eq!(xy(&e, 1), vec![(900.0, 450.0), (1100.0, 450.0), (1100.0, 550.0), (900.0, 550.0)]);
    // Both hide what is behind them; a screen picture only while Drawdoo is fully on.
    e.add_picture("pictures/screen.png".into(), 1920, 1080, Some("a screenshot of the whole screen".into()), true).unwrap();
    let what = |e: &mut Editor, on| e.picture_covers(on).into_iter().map(|c| (c.1, c.2)).collect::<Vec<_>>();
    assert_eq!(what(&mut e, true), vec![("screen", [0.0, 0.0, 1920.0, 1080.0]), ("snip", [100.0, 100.0, 300.0, 200.0]), ("snip", [900.0, 450.0, 1100.0, 550.0])]);
    assert_eq!(what(&mut e, false).len(), 2);
    // A corner dragged free of the ratio: no longer the whole image as it is.
    let mut o = snip.clone();
    o.points[2].x += 40.0;
    assert!(!drawdoo_edit::editor::shows_whole_image(&o));
    // Pasted while shown in place (Mirror): its image goes with its points.
    let mut o = snip.clone();
    let pic = o.picture.as_mut().unwrap();
    (pic.mode, pic.frame) = (drawdoo_edit::model::PicMode::Mirror, Some([[100.0, 100.0], [200.0, 0.0], [0.0, 100.0]]));
    e.paste_objects(&[o], false);
    assert_eq!(e.doc.objects.last().unwrap().picture.as_ref().unwrap().frame.unwrap()[0], [900.0, 450.0]);
}

#[test]
fn a_text_field_knows_the_usual_keys() {
    let mut e = ed();
    drag_btn(&mut e, Btn::L, (100.0, 100.0), (300.0, 150.0));
    e.wide = Some(std::sync::Arc::new(|s| s.chars().count() as f64 * 10.0));
    tap(&mut e, vk::N);
    for c in "the red lamp".chars() {
        e.input(Input::Char(c));
    }
    let line = |e: &Editor| match &e.ui {
        drawdoo_edit::editor::Ui::Text(t) => (t.line.text.clone(), t.line.picked()),
        u => panic!("{u:?}"),
    };
    // Ctrl and an arrow jump over a word, with Shift they select it.
    key(&mut e, vk::LCTRL, true);
    tap(&mut e, vk::LEFT);
    key(&mut e, vk::LSHIFT, true);
    tap(&mut e, vk::LEFT);
    key(&mut e, vk::LSHIFT, false);
    assert_eq!(line(&e), ("the red lamp".into(), "red ".into()));
    e.effects.clear();
    tap(&mut e, vk::X);
    assert_eq!(e.effects, [Effect::CopyText("red ".into())]);
    e.effects.clear();
    tap(&mut e, vk::V);
    assert_eq!(e.effects, [Effect::PasteText]);
    e.put_text("old\r\n");
    assert_eq!(line(&e).0, "the oldlamp");
    // Undone here, not in the drawing.
    tap(&mut e, vk::Z);
    tap(&mut e, vk::Z);
    assert_eq!(line(&e).0, "the red lamp");
    key(&mut e, vk::LCTRL, false);
    // The mouse: a click, a drag, twice for a word.
    let drawdoo_edit::editor::Ui::Text(t) = &e.ui else { panic!() };
    let at = |n: f64| (t.rect[0] + 18.0 + n * 10.0, t.rect[1] + 45.0);
    let (a, b, c) = (at(4.1), at(7.1), at(9.0));
    e.input(Input::Move { x: a.0, y: a.1 });
    e.input(Input::Button { b: Btn::L, down: true });
    e.input(Input::Move { x: b.0, y: b.1 });
    e.input(Input::Button { b: Btn::L, down: false });
    assert_eq!(line(&e).1, "red");
    e.input(Input::Move { x: c.0, y: c.1 });
    for _ in 0..2 {
        e.input(Input::Button { b: Btn::L, down: true });
        e.input(Input::Button { b: Btn::L, down: false });
    }
    assert_eq!(line(&e).1, "lamp");
    e.input(Input::Char('b'));
    tap(&mut e, vk::ENTER);
    assert_eq!(e.doc.objects[0].name, "the red b");
}
