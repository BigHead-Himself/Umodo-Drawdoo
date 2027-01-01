//! The panels of the board. What a key does at the pointer has a control here.

use crate::acts::get;
use crate::board::{Board, Click, Ends};
use crate::{Drawdoo, free, recordings};
use drawdoo_edit::editor::panel::{Axis, Flag, Part, Side};
use drawdoo_edit::editor::{Art, Dialog, Effect, Group, HSVA_MAX, WheelMode, vk};
use drawdoo_edit::model::PicMode;
use drawdoo_edit::readout::ColorFormat;
use drawdoo_edit::stored::Make;
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use metalcore::{Btn, Choice, Drop, Field, Metal, Num, Setv, Slide, Tips, flow, icons, nest, pop, show, th, toggle};
use umodo_sdk::{Area, Cx};

const WHEEL: [(Option<WheelMode>, &str, u16); 7] = [
    (None, "Bend or roundness", 0),
    (Some(WheelMode::Curvature), "Curvature", vk::K1),
    (Some(WheelMode::Roundness), "Roundness", vk::K2),
    (Some(WheelMode::Thickness), "Thickness", vk::K3),
    (Some(WheelMode::Hue), "Hue", vk::K4),
    (Some(WheelMode::Scale), "Size", vk::E),
    (Some(WheelMode::Rotate), "Turn", vk::R),
];

/// A button for an action. `text`: with its name on it.
fn button(ui: &mut Ui, name: &str, text: bool, on: bool, todo: &mut Vec<String>) {
    let a = get(name);
    if ui.add(Btn::new(if text { a.title } else { "" }).icon(a.icon).tip(a.tip(text)).hot(a.key()).on(on)).clicked() {
        todo.push(name.into());
    }
}

fn buttons(ui: &mut Ui, names: &[&str], todo: &mut Vec<String>) {
    wrapped(ui, |ui| names.iter().for_each(|n| button(ui, n, true, false, todo)));
}

fn wrapped(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        f(ui);
    });
}

/// A slider for a value of the selected points.
fn value(ui: &mut Ui, b: &mut Board, part: Part, icon: &str, title: &str, tip: &str, (from, to, step): (f64, f64, f64), unit: &str, ends: [&str; 2], todo: &mut Vec<String>) {
    let now = b.ed.value(part);
    ui.add_enabled_ui(now.is_some(), |ui| {
        let (was, mixed) = now.unwrap_or((if part == Part::Size { 1.0 } else { 0.0 }, false));
        let mut v = if part == Part::Size { was * 100.0 } else { was };
        let before = v;
        let mut back = false;
        let mut undo = || back = true;
        let did = Setv::new(icon, title).tip(tip).copy(!ends[0].is_empty()).show(ui, Some(&mut undo), |ui, room| {
            let boxed = 48.0f32.min(room);
            let mut changed = false;
            if room > 84.0 {
                changed |= ui.add(Slide::new(&mut v, from, to).step(step).long(room - boxed - 4.0)).changed();
            }
            changed | ui.add(Num::new(&mut v).range(from, to).step(step).unit(unit).mixed(mixed).wide(boxed)).changed()
        });
        if back {
            todo.push(ends[1].into());
        } else if did.copied {
            todo.push(ends[0].into());
        } else if v != before {
            let way = b.tools.way;
            b.ed.put(part, if part == Part::Size { v / 100.0 } else { v }, way);
        }
    });
}

fn hex(c: [f64; 4]) -> String {
    let [r, g, b, _] = draw_core::form::rgba(c);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn swatch(ui: &mut Ui, c: Color32, size: Vec2) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let t = th(ui);
    let p = ui.painter();
    p.rect_filled(r, 4.0, Color32::from_gray(150));
    p.rect_filled(Rect::from_min_max(r.min, r.center()), 0.0, Color32::from_gray(95));
    p.rect_filled(Rect::from_min_max(r.center(), r.max), 0.0, Color32::from_gray(95));
    p.rect(r, 4.0, c, Stroke::new(1.0, if resp.hovered() { t.c.border_strong } else { t.c.border }), StrokeKind::Inside);
    resp
}

impl Drawdoo {
    pub fn panel(&mut self, ui: &mut Ui, cx: &mut Cx, a: Area, name: &str) {
        let mut todo: Vec<String> = vec![];
        let mut free: Vec<usize> = vec![];
        // It is beside free mode, over the screen.
        let lent = self.free.area == Some(a);
        if lent && !self.free.has() {
            return drop(ui.faint("Free mode doesn't answer"));
        }
        let state = if lent { Some(free::ACTIVE | free::VISIBLE) } else if name == "drawdoo" { self.free.state() } else { None };
        let Some(b) = self.boards.get_mut(&a) else { return };
        match name {
            "draw" => draw(ui, b, lent),
            "points" => select(ui, b, &mut todo),
            "edit" => edit(ui, b, &mut todo),
            "shape" => shape(ui, b, &mut todo),
            "color" => color(ui, b, &mut todo),
            "handles" => handles(ui, b, &mut todo),
            "object" => object(ui, b, lent, &mut todo),
            "objects" => objects(ui, b),
            "drawdoo" => drawdoo(ui, cx, a, b, (lent, state), &mut free),
            "show" => shown(ui, b, lent, &mut todo),
            "magnifier" => magnifier(ui, b),
            "new-objects" => new_objects(ui, b, &mut todo),
            "recordings" => {
                if let Some(c) = egui::ScrollArea::horizontal().id_salt("recordings").auto_shrink([false, true]).show(ui, recordings::show).inner {
                    b.ed.capture = c;
                }
            }
            "pointer" => pointer(ui, b, &mut todo),
            _ => {}
        }
        for t in todo {
            if t == "color" { cx.run("drawdoo", "color", serde_json::json!({"from": a})) } else if !b.ed.act(&t) { cx.toast("triangle-alert", format!("{t} is not known")) }
        }
        if !lent {
            b.effects(cx, a);
        }
        if b.ed.is_changing() && !ui.input(|i| i.pointer.any_down()) {
            b.ed.settle();
        }
        for f in free {
            self.free(cx, f);
        }
    }
}

/// `lent`: it is beside free mode, over the screen.
fn draw(ui: &mut Ui, b: &mut Board, lent: bool) {
    let makes = [
        (Make::Free, "pencil", "Free hand", "F1+Q"),
        (Make::Line, "slash", "Line", "F1+A"),
        (Make::Arrow, "move-up-right", "Arrow", "F1+Z"),
        (Make::Square, "square", "Square", "F1+S"),
        (Make::Rect, "rectangle-horizontal", "Rectangle", "F1+D"),
    ];
    wrapped(ui, |ui| {
        for (m, icon, title, hot) in makes {
            if ui.add(Btn::new(title).icon(icon).tip(format!("What a drag on the empty board draws. {} alone draws one from the pointer", &hot[3..])).hot(hot).on(b.ed.defaults.lmouse == m && !b.tools.screen)).clicked() {
                (b.ed.defaults.lmouse, b.tools.screen) = (m, false);
            }
        }
        let tip = if lent { "What a drag on the empty board draws: a rectangle that becomes what is under it. G alone draws one from the pointer" } else { "In free mode only" };
        if ui.add_enabled(lent, Btn::new("Picture of the screen").icon("camera").tip(tip).hot("G").on(b.tools.screen)).clicked() {
            b.tools.screen = !b.tools.screen;
        }
    });
    ui.add_space(4.0);
    wrapped(ui, |ui| {
        let corner = b.ed.defaults.s_flip;
        if ui.add(Btn::new(if corner { "From a corner" } else { "From the center" }).icon(if corner { "square-dot" } else { "square-square" }).tip("How squares and rectangles grow. Shift while drawing: the other way; Space+S, Space+D: once. Also F2+D").hot("F2+S")).clicked() {
            (b.ed.defaults.s_flip, b.ed.defaults.d_flip) = (!corner, !corner);
        }
        for (on, icon, text, tip, hot) in [(&mut b.tools.axis, "move-3d", "Hold the axis", "Lines go straight along X or Y", "Ctrl"), (&mut b.tools.ignore, "crosshair", "Ignore what is under the pointer", "Starts something new also on top of a point, an end or a curve", "Space")] {
            if ui.add(Btn::new(text).icon(icon).tip(tip).hot(hot).on(*on)).clicked() {
                *on = !*on;
            }
        }
        let mut n = b.tools.ends as usize;
        if toggle::cycle(ui, &mut n, &[("spline", "Points as they fit", "New points in a curve keep its shape"), ("chevron-up", "Sharp points", "Once: Ctrl+Click"), ("spline", "Smooth points", "Once: Shift+Click")]).changed() {
            b.tools.ends = [Ends::Usual, Ends::Sharp, Ends::Smooth][n];
        }
    });
    let busy = b.ed.busy();
    ui.add_space(4.0);
    ui.add_enabled_ui(b.ed.sides().is_some(), |ui| {
        let mut n = b.ed.sides().unwrap_or(4);
        if Setv::new("hexagon", "Corners").tip("Of the square or rectangle that is being drawn").slide(ui, &mut n, 3.0, 12.0, 1.0, "", 4).changed {
            b.ed.set_sides(n);
        }
    });
    if busy {
        ui.add_space(4.0);
        wrapped(ui, |ui| {
            if ui.add(Btn::new("End").icon("check").tip("What is being drawn is done").hot("Click").main()).clicked() {
                b.ed.end(true);
            }
            if ui.add(Btn::new("Give up").icon("x").tip("Takes it away again").hot("Esc")).clicked() {
                b.ed.end(false);
            }
            let moving = b.ed.is_held(vk::SPACE);
            if ui.add(Btn::new("Move it").icon("move").tip("Moves the shape instead of making it larger").hot("Space").on(moving)).clicked() {
                b.ed.input(drawdoo_edit::editor::Input::Key { vk: vk::SPACE, down: !moving });
            }
        });
        let now = b.ed.wheel_does();
        let mut n = WHEEL.iter().position(|w| w.0 == now);
        let was = n;
        Drop::new(WHEEL.iter().map(|w| Choice::new("mouse", w.1)).collect::<Vec<_>>()).tip("What the wheel changes. 1, 2, 3, 4, E or R; the same key again: back to bending").show(ui, &mut n);
        if let (Some(n), Some(w)) = (n, was) && n != w {
            b.ed.tap(&[], WHEEL[if n == 0 { w } else { n }].2);
        }
    }
}

fn select(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    buttons(ui, &["select-all", "select-none", "select-one", "select-nearest", "select-active", "select-whole", "select-swap", "select-fewer", "select-more"], todo);
    ui.add_space(2.0);
    wrapped(ui, |ui| {
        button(ui, "hide-points", true, b.ed.hidden_count() > 0, todo);
        let mut n = b.tools.click as usize;
        if toggle::cycle(ui, &mut n, &[("mouse-pointer", "Only that one", "What clicking a point does"), ("mouse-pointer-click", "Add it", "What clicking a point does. Ctrl+Click"), ("route", "All up to it", "What clicking a point does. Shift+Click")]).changed() {
            b.tools.click = [Click::Only, Click::Add, Click::Path][n];
        }
    });
    nest("circle-dashed", "Circle").id("circle").show(ui, |ui| {
        let mut on = b.ed.circle().is_some();
        if toggle::switch(ui, &mut on, "Acts on every point it goes over").changed() {
            todo.push("circle".into());
        }
        let mut r = b.ed.circle().unwrap_or(40.0);
        ui.add_enabled_ui(b.ed.circle().is_some(), |ui| {
            if Setv::new("circle", "Size").tip("Wheel").slide(ui, &mut r, 6.0, 300.0, 1.0, "", 40.0).changed {
                b.ed.set_circle(Some(r));
            }
            wrapped(ui, |ui| {
                for (k, icon, title, hot) in [(vk::A, "plus", "Select", "A"), (vk::Q, "minus", "Unselect", "Q"), (vk::X, "x", "Delete", "X"), (vk::LALT, "circle-dashed", "Dissolve", "Alt"), (vk::S, "scissors", "Delete segments", "S")] {
                    if ui.add(Btn::new(title).icon(icon).tip("What dragging the circle does").hot(hot).on(b.tools.circle == k)).clicked() {
                        b.tools.circle = k;
                    }
                }
            });
        });
    });
}

fn edit(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    wrapped(ui, |ui| ["undo", "redo", "copy", "paste", "paste-here"].iter().for_each(|n| button(ui, n, false, false, todo)));
    ui.add_space(2.0);
    buttons(ui, &["delete", "delete-segment", "dissolve"], todo);
    let spare = b.ed.spare_points() as f64 + b.ed.value(Part::Simplify).map_or(0.0, |v| v.0);
    value(ui, b, Part::Simplify, "chart-spline", "Simplify", "Points that the curve can do without go. Shift+X held, and Wheel", (0.0, spare.max(1.0), 1.0), "", ["", "undo"], todo);
    ui.add_space(2.0);
    wrapped(ui, |ui| {
        button(ui, "close", true, false, todo);
        if ui.add(Btn::new("Move the nearest").icon("move").tip("Dragging moves the nearest object, whatever is selected").hot("Space").on(b.tools.nearest)).clicked() {
            b.tools.nearest = !b.tools.nearest;
        }
        button(ui, "arrow", true, false, todo);
        let m = ui.add(Btn::new("Mirror").icon("flip-horizontal-2").tip("The selected points, or a copy of them").hot("Space+M").arrow());
        pop::menu(&m, |ui| {
            for (copy, title) in [("", "Turn over"), ("-copy", "Duplicate")] {
                pop::menu_title(ui, title);
                for (around, text) in [("middle", "on the center"), ("active", "on the active point"), ("pointer", "on the pointer")] {
                    for (x, axis, icon) in [("x", "X", "flip-horizontal-2"), ("y", "Y", "flip-vertical-2")] {
                        if pop::menu_item(ui, icon, &format!("{axis}, {text}"), "").clicked() {
                            todo.push(format!("mirror-{x}-{around}{copy}"));
                        }
                    }
                }
            }
        });
        let m = ui.add(Btn::new("Align").icon("align-center-vertical").tip("Points, or whole objects").hot("`").arrow());
        pop::menu(&m, |ui| {
            pop::menu_title(ui, "Points");
            for (n, icon, text) in [(0, "align-center-vertical", "X of the active point"), (1, "align-center-horizontal", "Y of the active point"), (2, "align-center-vertical", "X in the middle of them all"), (3, "align-center-horizontal", "Y in the middle of them all")] {
                if pop::menu_item(ui, icon, text, "").clicked() {
                    todo.push(format!("align-{n}"));
                }
            }
            pop::menu_title(ui, "Objects");
            for (n, icon, text) in [(4, "align-start-vertical", "Left edge"), (5, "align-end-vertical", "Right edge"), (6, "align-start-horizontal", "Top edge"), (7, "align-end-horizontal", "Bottom edge"), (8, "crosshair", "Center on the active point"), (9, "target", "Center on the active object's")] {
                if pop::menu_item(ui, icon, text, "").clicked() {
                    todo.push(format!("align-{n}"));
                }
            }
        });
    });
    ui.add_space(2.0);
    buttons(ui, &["layer-up", "layer-down", "parent", "unparent", "rename", "comment"], todo);
}

fn shape(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    value(ui, b, Part::Curvature, "spline", "Curvature", "1 smooth, 0 a sharp corner, below that pinched. Hold 1 and move", (-1.0, 1.0, 0.01), "", ["copy-curvature", "born-curvature"], todo);
    value(ui, b, Part::Roundness, "square-round-corner", "Roundness", "Of sharp corners. Hold 2 and move", (0.0, 1.0, 0.01), "", ["copy-roundness", "born-roundness"], todo);
    let some = !b.ed.selected().is_empty();
    ui.add_enabled_ui(some, |ui| {
        let even = b.ed.is_even();
        let mut n = even;
        if toggle::segments(ui, &mut n, &[(true, "", "Even", "Both sides of a corner alike. 2 again"), (false, "", "Free", "Each side of a corner by itself. 2 again")]) && n != even {
            todo.push("even".into());
        }
    });
    value(ui, b, Part::Thickness, "pencil-line", "Thickness", "Hold 3 and move", (0.5, 60.0, 0.5), "", ["copy-thickness", "born-thickness"], todo);
    value(ui, b, Part::Size, "scaling", "Size", "Of what is selected. Hold E and move", (5.0, 400.0, 1.0), "%", ["", "born-size"], todo);
    value(ui, b, Part::Turn, "rotate-cw", "Turn", "Of what is selected. Hold R and move", (-180.0, 180.0, 1.0), "°", ["", "born-turn"], todo);
    ui.add_space(2.0);
    let w = &mut b.tools.way;
    toggle::segments(ui, &mut w.axis, &[(Axis::Both, "", "Both", "Size: in both directions"), (Axis::X, "", "X only", "Size: only wider or narrower. E again"), (Axis::Y, "", "Y only", "Size: only higher or lower. E again")]);
    toggle::segments(ui, &mut w.active, &[(false, "", "Around the center", "For Size and Turn"), (true, "", "Around the active point", "For Size and Turn. Tab+R, Tab+E")]);
    toggle::segments(ui, &mut w.side, &[(Side::Both, "", "Both sides", "Curvature and roundness on both sides of a point"), (Side::Before, "", "Before it", "Only on the side of the point before. Left Alt and Wheel"), (Side::After, "", "After it", "Only on the side of the next point. Left Win and Wheel")]);
}

fn color(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    let tints = b.ed.tints();
    if tints.is_empty() {
        ui.faint("Select something to color it.");
        return;
    }
    for t in tints {
        let k = t.fill as usize;
        let c = t.hsva;
        ui.horizontal(|ui| {
            let shown = if t.picture { Color32::from_gray(128) } else { draw_core::paint::color(c) };
            if !t.picture {
                swatch(ui, shown, vec2(30.0, 20.0)).tip(hex(c));
            }
            ui.ent("", if t.picture { "Picture" } else if t.fill { "Inside" } else { "Line" });
            if !t.picture {
                let on = b.pick == Some(t.fill);
                if ui.add(Btn::new("").icon("pipette").tip("Take a color from the board: click on it").on(on)).clicked() {
                    b.pick = (!on).then_some(t.fill);
                }
            }
            if ui.add(Btn::new("Default").tip("The color that new ones of its kind get")).clicked() {
                b.ed.default_color(t.fill);
            }
            if !t.fill && !t.picture {
                button(ui, "copy-color", false, false, todo);
            }
        });
        let names = if t.picture { ["Hue", "Saturation", "Value", "Opacity"] } else { ["Hue", "Saturation", "Value", "Opacity"] };
        for i in 0..4 {
            let mut n = c;
            let mut kept = b.tools.kept[k][i];
            let most = t.most[i];
            let scale: Vec<Color32> = if t.picture { vec![] } else {
                (0..=12).map(|s| {
                    let mut x = [c[0], c[1], c[2], 100.0];
                    x[i] = HSVA_MAX[i] * s as f64 / 12.0;
                    if i == 0 { (x[1], x[2]) = (80.0, 90.0) }
                    draw_core::paint::color(x)
                }).collect()
            };
            let step = if most <= 2.0 { 0.01 } else { 1.0 };
            let did = Setv::new("", names[i]).lock(&mut kept).show(ui, None, |ui, room| {
                let boxed = 48.0f32.min(room);
                let mut ch = false;
                if room > 90.0 {
                    let mut s = Slide::new(&mut n[i], 0.0, most).step(step).long(room - boxed - 4.0);
                    if !scale.is_empty() {
                        s = s.colors(scale);
                    }
                    ch |= ui.add(s).changed();
                }
                ch | ui.add(Num::new(&mut n[i]).range(0.0, most).step(step).mixed(t.mixed[i]).wide(boxed)).changed()
            });
            b.tools.kept[k][i] = kept;
            if did.changed {
                let mut keep = b.tools.kept[k];
                keep[i] = false;
                b.ed.put_color(&t, n, keep);
            }
        }
        ui.add_space(4.0);
    }
}

fn handles(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    wrapped(ui, |ui| {
        button(ui, "handles", true, b.ed.show_handles, todo);
        ["handles-align", "handles-auto", "sharp", "smooth", "as-two", "no-roundness"].iter().for_each(|n| button(ui, n, true, false, todo));
    });
}

fn object(ui: &mut Ui, b: &mut Board, lent: bool, todo: &mut Vec<String>) {
    let Some(o) = b.ed.active_object().cloned() else {
        ui.faint("Select an object to see its settings.");
        return;
    };
    let id = egui::Id::unique(("drawdoo-name", o.id));
    let mut n = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| o.name.clone());
    let f = Field::new(&mut n).icon("type").tip("Its name").show(ui);
    if f.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, n.clone()));
    } else {
        if n != o.name && ui.data(|d| d.get_temp::<String>(id)).is_some() {
            b.ed.rename(o.id, &n);
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    for (f, text, tip) in [
        (Flag::Proportions, "Keep the proportions", ""),
        (Flag::Place, "Lock the place", ""),
        (Flag::Size, "Lock the size", ""),
        (Flag::Turn, "Lock the turn", ""),
        (Flag::Sticky, "Sticky", "Stays in sight and works while free mode is off"),
        (Flag::Parent, "New objects become its children", ""),
        (Flag::Selectable, "Can be selected", ""),
    ] {
        if let Some(mut on) = b.ed.flag(f) {
            let r = toggle::switch(ui, &mut on, text);
            if r.changed() {
                b.ed.set_flag(f, on);
            }
            if !tip.is_empty() {
                r.tip(tip);
            }
        }
    }
    if !o.comments.is_empty() {
        button(ui, "delete-comments", true, false, todo);
    }
    if lent && (o.closed || o.picture.is_some()) && ui.add(Btn::new("Fill with the screen").icon("camera").tip("What is on the screen under it becomes its picture, without the drawdoo")).clicked() {
        b.ed.effects.push(Effect::Grab(o.id));
    }
    if let Some(p) = &o.picture {
        nest("image", "Picture").id("picture").show(ui, |ui| {
            let mut m = p.mode;
            if toggle::segments(ui, &mut m, &[(PicMode::Clip, "", "Clip", "The picture goes with its points"), (PicMode::Mirror, "", "Mirror", "Where the shape is larger, it goes on mirrored"), (PicMode::Edge, "", "Edge", "Where the shape is larger, its edge goes on")]) {
                b.ed.put_picture_mode(m);
            }
            wrapped(ui, |ui| ["copy-image", "fit"].iter().for_each(|n| button(ui, n, true, false, todo)));
        });
    }
}

fn objects(ui: &mut Ui, b: &mut Board) {
    let t = th(ui);
    let active = b.ed.active_object().map(|o| o.id);
    let l: Vec<_> = b.ed.doc.objects.iter().enumerate().rev().map(|(n, o)| (n, o.id, o.name.clone(), o.color, o.picture.is_some(), o.parent.is_some(), o.comments.join("\n"), o.points.iter().any(|p| b.ed.selected().contains(&p.id)))).collect();
    if l.is_empty() {
        show::nothing(ui, "shapes", "Nothing drawn yet", "Press on the board: a line begins.");
        return;
    }
    let mut rows = vec![];
    let mut drop_at = None;
    flow::scroll_y(ui, "objects", |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (n, id, name, c, pic, child, comment, chosen) in &l {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::click_and_drag());
            rows.push((r, *n));
            let p = ui.painter();
            if *chosen || resp.hovered() {
                p.rect_filled(r, 4.0, if Some(*id) == active { t.c.accent.gamma_multiply(0.28) } else if *chosen { t.c.accent.gamma_multiply(0.15) } else { t.c.row_hover });
            }
            let x = r.min.x + 6.0 + if *child { 14.0 } else { 0.0 };
            if *pic { icons::paint(p, pos2(x + 6.0, r.center().y), "image", 13.0, t.c.text_2) } else { p.circle(pos2(x + 6.0, r.center().y), 5.0, draw_core::paint::color(*c), Stroke::new(1.0, t.c.border_strong)); }
            let g = metalcore::draw::line(ui, name, t.font(), t.c.text, (r.max.x - x - 44.0).max(20.0));
            metalcore::draw::put(ui.painter(), Rect::from_min_max(pos2(x + 18.0, r.min.y), r.max), g, t.c.text);
            if !comment.is_empty() {
                icons::paint(ui.painter(), pos2(r.max.x - 12.0, r.center().y), "message-square", 12.0, t.c.muted);
            }
            if resp.clicked() {
                b.ed.choose(*id, ui.input(|i| i.modifiers.ctrl || i.modifiers.shift));
            }
            if resp.dragged() && let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                drop_at = Some((*id, at, false));
            }
            if resp.drag_stopped() && let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                drop_at = Some((*id, at, true));
            }
            pop::context_menu(&resp, |ui| {
                if pop::menu_item(ui, "bring-to-front", "To the top", "").clicked() {
                    b.ed.restack(*id, usize::MAX, None);
                }
                if pop::menu_item(ui, "send-to-back", "To the bottom", "").clicked() {
                    b.ed.restack(*id, 0, None);
                }
                pop::menu_line(ui);
                if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                    b.ed.remove(*id);
                }
            });
            if !comment.is_empty() { resp.tip(comment) } else { resp.tip("Click selects it. Drag it to another layer.") };
        }
    });
    if let Some((id, at, done)) = drop_at && let Some(k) = rows.iter().position(|r| at.y < r.0.center().y).or(Some(rows.len())) {
        let y = rows.get(k).map_or_else(|| rows.last().map_or(0.0, |r| r.0.max.y), |r| r.0.min.y);
        ui.painter().hline(rows[0].0.x_range(), y, Stroke::new(2.0, t.c.accent));
        if done {
            // The list goes from the top down, the layers from the bottom up.
            let all = rows.len();
            let from = rows.iter().position(|r| b.ed.doc.objects.get(r.1).is_some_and(|o| o.id == id)).unwrap_or(0);
            let to = if k > from { k - 1 } else { k };
            if to != from {
                b.ed.restack(id, all - 1 - to, None);
            }
        }
    }
}

fn drawdoo(ui: &mut Ui, cx: &mut Cx, a: Area, b: &mut Board, (lent, s): (bool, Option<usize>), run: &mut Vec<usize>) {
    let names = ui.available_width() > 860.0;
    let name = |s: &'static str| if names { s } else { "" };
    let tip = |s: &'static str, more: &str| if names { more.to_string() } else { format!("{s}. {more}") };
    wrapped(ui, |ui| {
        let m = ui.add(Btn::new(b.store.idek_name()).icon("folder").tip("The space that this drawdoo is in").hot("F3").arrow());
        let recent = m.clicked().then(|| b.store.recent(12));
        let key = m.id.with("recent");
        if let Some(r) = recent {
            ui.data_mut(|d| d.insert_temp(key, r.into_iter().map(|r| (r.name, r.path.to_string_lossy().to_string(), r.objects)).collect::<Vec<_>>()));
        }
        pop::menu(&m, |ui| {
            pop::menu_title(ui, "Spaces used last");
            for (n, p, k) in ui.data(|d| d.get_temp::<Vec<(String, String, usize)>>(key)).unwrap_or_default() {
                if !pop::menu_item(ui, "folder", &n, &k.to_string()).clicked() {
                } else if lent {
                    b.ed.effects.push(Effect::OpenPath(p));
                } else {
                    cx.open("board", umodo_sdk::How::Here, Some(a), serde_json::json!({"space": p}));
                }
            }
            pop::menu_line(ui);
            if lent {
                for (icon, text, what) in [("folder-open", "Open another one…", Dialog::OpenIdek), ("copy-plus", "Save it as a new one…", Dialog::SaveIdekAs)] {
                    if pop::menu_item(ui, icon, text, "").clicked() {
                        b.ed.effects.push(Effect::Dialog(what));
                    }
                }
            } else if pop::menu_item(ui, "layout-grid", "All of them", "").clicked() {
                cx.open("explore", umodo_sdk::How::Tab, Some(a), serde_json::json!({"seek": "By Space"}));
            }
            if pop::menu_item(ui, "type", "Rename the drawdoo", "Space+N").clicked() {
                b.ed.rename_drawdoo();
            }
            if pop::menu_item(ui, "folder-pen", "Rename the space", "Space+N").clicked() {
                b.ed.rename_space();
            }
        });
        if ui.add(Btn::new(name("New drawdoo")).icon("plus").tip(tip("New drawdoo", "In a space of its own")).hot("Ctrl+N")).clicked() {
            cx.run("drawdoo", "new", serde_json::json!({"from": a}));
        }
        if lent {
            let m = ui.add(Btn::new(name("Import")).icon("import").tip(tip("Import", "Everything in it comes into this drawdoo")).hot("F3").arrow());
            pop::menu(&m, |ui| {
                for (icon, text, what) in [("image", "Pictures…", Dialog::ImportPictures), ("pencil", "Drawdoos…", Dialog::ImportDrawdoos), ("folder", "A space…", Dialog::ImportIdek)] {
                    if pop::menu_item(ui, icon, text, "").clicked() {
                        b.ed.effects.push(Effect::Dialog(what));
                    }
                }
            });
        }
        if ui.add(Btn::new("").icon("folder-search").tip("Show it in its folder")).clicked() {
            let p = if b.ed.doc.on_disk { b.store.path_of(&b.ed.doc.name) } else { b.store.idek.clone() };
            cx.run("", "run", serde_json::json!({"does": {"do": "show-in-folder", "with": {"path": p}}}));
            // That window is to be seen, and used.
            if lent {
                run.push(free::cmd::OFF);
            }
        }
        ui.separator();
        if lent || free::there() {
            let mut on = s.is_some_and(|s| s & free::ACTIVE != 0);
            if toggle::switch(ui, &mut on, "Free mode").tip(if lent { "Off: what is drawn stays, and the mouse is for the programs under it again" } else { "Draws over the whole screen, with every program under it" }).changed() {
                run.push(free::cmd::TOGGLE);
            }
            let hidden = s.is_some_and(|s| s & free::VISIBLE == 0);
            ui.add_enabled_ui(s.is_some(), |ui| {
                if ui.add(Btn::new(name("Hide")).icon("eye-off").tip(tip("Hide", "What free mode has drawn")).on(hidden)).clicked() {
                    run.push(if hidden { free::cmd::SHOW } else { free::cmd::HIDE });
                }
            });
            if ui.add(Btn::new(name("Screen as picture")).icon("camera").tip(tip("Screen as picture", "In free mode, under everything else"))).clicked() {
                run.push(free::cmd::SCREEN);
            }
            if ui.add(Btn::new(name("Snip")).icon("crop").tip(tip("Snip", "Cuts a piece out of the screen, and leaves it there")).hot("Win+Right-click")).clicked() {
                run.push(free::cmd::SNIP);
            }
            ui.add_enabled_ui(s.is_some(), |ui| {
                if ui.add(Btn::new(name("Quit")).icon("power").tip(tip("Quit", "Ends free mode, until it is used again"))).clicked() {
                    run.push(free::cmd::QUIT);
                }
            });
        } else {
            ui.add_enabled(false, Btn::new("Free mode").icon("monitor").tip("Draws over the whole screen. It is only there on Windows so far"));
        }
    });
}

fn shown(ui: &mut Ui, b: &mut Board, lent: bool, todo: &mut Vec<String>) {
    // Beside the board, one row has to do.
    let names = ui.available_width() > 640.0;
    wrapped(ui, |ui| {
        for (n, on) in [("names", b.ed.names), ("comments", b.ed.comments), ("links", b.ed.parent_lines), ("points-shown", b.ed.draw_points), ("tips", b.ed.tips), ("magnifier", b.ed.mag.on)] {
            if lent || n != "tips" {
                button(ui, n, names, on, todo);
            }
        }
        let mut n = Some([Art::None, Art::Glitch, Art::Scribbles].iter().position(|a| *a == b.ed.art).unwrap_or(0));
        Drop::new(vec![Choice::new("brush", "Default"), Choice::new("grid-2x2", "Glitch"), Choice::new("pencil-line", "Scribbles")]).tip("How lines look. F5").show(ui, &mut n);
        b.ed.set_art([Art::None, Art::Glitch, Art::Scribbles][n.unwrap_or(0)]);
        // Over the screen, everything is as large as it is.
        if lent {
            return;
        }
        if ui.add(Btn::new(format!("{:.0} %", b.zoom * 100.0)).icon("zoom-in").tip("A click: actual size. The wheel zooms, the right button moves the board").hot("Ctrl+1")).clicked() {
            b.zoom_to(1.0);
        }
        if ui.add(Btn::new("").icon("maximize").tip("Show everything").hot("Home")).clicked() {
            b.show_all(false);
        }
    });
}

fn magnifier(ui: &mut Ui, b: &mut Board) {
    let m = &mut b.ed.mag;
    toggle::switch(ui, &mut m.on, "Magnifier").tip("F1");
    Setv::new("circle", "Size").tip("F2+Wheel").slide(ui, &mut m.size, 80.0, 900.0, 10.0, "", 260.0);
    Setv::new("zoom-in", "Zoom").tip("F3+Wheel").slide(ui, &mut m.zoom, 1.25, 12.0, 0.25, "×", 2.5);
    toggle::check(ui, &mut b.ed.capture.mag_widgets, "It shows points and handles too");
}

fn new_objects(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    let has = b.ed.active_object().is_some();
    ui.add_enabled_ui(has, |ui| {
        wrapped(ui, |ui| {
            for (n, text, tip) in [("default-kind", "As the active object, for its kind", "New objects of its kind get its settings"), ("default-all", "As the active object, for every kind", "All new objects get its settings, as far as they have them")] {
                if ui.add(Btn::new(text).tip(tip)).clicked() {
                    todo.push(n.into());
                }
            }
        });
    });
    let mut k = b.ed.copies_kind();
    let who = b.ed.rule_for().map_or("of the same kind".to_string(), |g| format!("({})", g.words()));
    if toggle::switch(ui, &mut k, &format!("As the one before, {who}")).changed() {
        b.ed.set_copies_kind(k);
    }
    toggle::switch(ui, &mut b.ed.defaults.copy_any, "As the one before, of any kind");
    let mut f = b.ed.defaults.vary * 100.0;
    if Setv::new("rainbow", "Change of color").tip("How far each new object goes from the color of the one before").slide(ui, &mut f, 0.0, 100.0, 1.0, "%", 0.0).changed {
        b.ed.defaults.vary = f / 100.0;
    }
    wrapped(ui, |ui| {
        for g in Group::ALL.into_iter().filter(|g| *g != Group::Picture) {
            swatch(ui, draw_core::paint::color(b.ed.next_color(g)), vec2(18.0, 18.0)).tip("The color that the next one gets");
            ui.label(g.short());
            ui.add_space(6.0);
        }
        if ui.add(Btn::new("Back to how it came").icon("undo-2")).clicked() {
            b.ed.first_defaults();
        }
    });
}

fn pointer(ui: &mut Ui, b: &mut Board, todo: &mut Vec<String>) {
    wrapped(ui, |ui| {
        let l = b.ed.length_now();
        ui.ent("ruler", &l.map_or("Length of the curve: –".to_string(), |l| format!("Length of the curve: {l:.0}"))).tip("From the active point to the farthest one that is selected in the same object");
        ui.separator();
        if let Some(c) = b.ed.pixel {
            swatch(ui, Color32::from_rgb(c[0], c[1], c[2]), vec2(30.0, 18.0)).tip("Under the pointer");
            ui.label(format!("HSV {}", b.say_pixel(ColorFormat::Hsv)));
        }
        let all = [ColorFormat::Hex, ColorFormat::Rgb, ColorFormat::Hsl, ColorFormat::Hsv];
        let mut n = all.iter().position(|f| *f == b.ed.readout.copy);
        Drop::new(all.iter().map(|f| Choice::new("", format!("{} {}", f.label(), b.say_pixel(*f)))).collect::<Vec<_>>()).tip("What copying writes").show(ui, &mut n);
        b.ed.readout.copy = all[n.unwrap_or(0)];
        button(ui, "copy-pixel", false, false, todo);
        ui.faint(&format!("{:.0}, {:.0}", b.ed.cursor.x, b.ed.cursor.y));
    });
}
