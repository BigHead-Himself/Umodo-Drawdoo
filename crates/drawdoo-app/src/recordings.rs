//! What of Drawdoo and Mindoo shows in recordings of the screen, in snips, and in the magnifier. The program of free mode
//! keeps what is Drawdoo's, and the one that records keeps whether Mindoo's windows are recorded.

use crate::free;
use drawdoo_edit::capture::{BITS, Capture};
use egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use metalcore::theme::mix;
use metalcore::widgets::draw;
use metalcore::{Metal, Tips, icons, th, toggle};

/// All switches of Drawdoo's.
const ALL: usize = (1 << BITS.len()) - 1;

/// What the two programs say. None: that one doesn't run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub drawdoo: Option<Capture>,
    /// Recordings show Mindoo's windows.
    pub mindoo: Option<bool>,
}

impl Now {
    pub fn ask() -> Now {
        let read = |bits: usize| {
            let mut c = Capture::default();
            c.set_bits(ALL as u32, bits as u32);
            c
        };
        Now { drawdoo: free::ask(free::cmd::CAPTURE, 0).map(read), mindoo: free::mindoo(free::cmd::MINDOO_RECORDED, 0).filter(|a| a & 1 != 0).map(|a| a & 2 != 0) }
    }

    /// Hands over what is different from `was`. It holds from the next picture on, also in a recording that runs.
    fn tell(&self, was: &Now) {
        if let (Some(new), Some(old)) = (self.drawdoo, was.drawdoo) {
            let (new, changed) = (new.bits() as usize, (new.bits() ^ old.bits()) as usize);
            if changed != 0 {
                let _ = free::ask(free::cmd::CAPTURE, (changed << 16 | new & ALL) as isize);
            }
        }
        if let Some(on) = self.mindoo.filter(|_| self.mindoo != was.mindoo) {
            let _ = free::mindoo(free::cmd::RECORD_MINDOO, on as isize);
        }
    }
}

/// The table, and what is above it if something doesn't run. It says what is chosen for Drawdoo, as far as free mode runs.
pub fn show(ui: &mut Ui) -> Option<Capture> {
    let mut now = Now::ask();
    let was = now;
    if now.drawdoo.is_none() {
        ui.faint(if free::there() { "Free mode doesn't run, so nothing of Drawdoo can be recorded now." } else { "Free mode, and with it recordings of it, are only there on Windows so far." });
        ui.add_space(4.0);
    }
    table(ui, &mut now);
    now.tell(&was);
    // Another program can change it too, such as free mode's own menu.
    ui.ctx().request_repaint_after_secs(0.5);
    now.drawdoo
}

/// Whether Mindoo's windows are recorded: a switch of Mindoo's, beside those of `BITS`.
const MINDOO: &str = "mindoo";

const COLUMNS: [(&str, &str, &str); 4] = [
    ("Drawdoo", "objects", "What is drawn"),
    ("Drawdoo", "widgets", "Points, handles, menus, names, comments and the tips bar, as they show on the screen"),
    ("Drawdoo", "magnifier", "What is under the pointer, larger (F1)"),
    ("Mindoo", "windows", "Its window beside the mouse, what was opened from it, and its tooltips"),
];

const ROWS: [(&str, &str, &str, [&str; 4]); 3] = [
    ("video", "Recordings", "Recordings of the screen, made with any program", ["rec_objects", "rec_widgets", "rec_magnifier", MINDOO]),
    ("crop", "Snips", "Pieces that are cut out of the screen", ["snip_objects", "snip_widgets", "snip_magnifier", "snip_mindoo"]),
    ("search", "The magnifier shows", "It copies the screen as recordings see it. What is recorded is always in it", ["mag_objects", "mag_widgets", "", "mag_mindoo"]),
];

/// The hues of the two apps, as their tabs have them.
const HUES: [f32; 2] = [265.0, 330.0];

/// Why a switch can't be used now.
fn why(now: &Now, name: &str) -> &'static str {
    let of_mindoo = name.ends_with(MINDOO);
    match now.drawdoo {
        _ if of_mindoo && now.mindoo.is_none() => "The program of Mindoo that records doesn't run",
        _ if name == "mag_mindoo" => "As in recordings: the magnifier copies the screen as they see it",
        None => "Free mode doesn't run",
        Some(c) if !c.record && !of_mindoo => "Nothing of Drawdoo is recorded",
        Some(_) => "It is recorded, so it is in what the magnifier copies",
    }
}

/// Returns where each switch is, and whether it can be used.
pub fn table(ui: &mut Ui, now: &mut Now) -> Vec<(&'static str, Rect, bool)> {
    let t = th(ui);
    let mut places = vec![];
    let (row, pad, gap) = (t.row() + 6.0, 8.0, 8.0);
    let line = (t.size.small * 1.35).round();
    let wide = |s: &str, f| draw::line(ui, s, f, t.c.text, f32::INFINITY).size().x;
    let names = ROWS.iter().map(|r| wide(r.1, t.font())).fold(0.0, f32::max).ceil() + 24.0 + pad;
    let one = COLUMNS.iter().map(|c| wide(c.0, t.small()).max(wide(c.1, t.small()))).fold(0.0, f32::max).ceil() + 18.0;
    let group = [3.0 * one + 2.0 * pad, one + 2.0 * pad];
    let (top, heads) = (t.row() + 8.0, 2.0 * line + 8.0);
    let size = vec2(names + group[0] + gap + group[1], top + heads + 3.0 * row + pad / 2.0);
    let all = ui.allocate_exact_size(size, Sense::hover()).0;
    let p = ui.painter().clone();

    // A block for what belongs to each of the two.
    let first = pos2(all.min.x + names, all.min.y);
    let blocks = [Rect::from_min_size(first, vec2(group[0], size.y)), Rect::from_min_size(first + vec2(group[0] + gap, 0.0), vec2(group[1], size.y))];
    for (b, hue) in blocks.iter().zip(HUES) {
        let fill = t.tinted(mix(t.c.raised, t.c.text, 0.035), hue);
        p.rect(*b, t.round(), fill, Stroke::new(t.shape.border, t.c.border), StrokeKind::Inside);
        let k = t.round().nw;
        p.rect_filled(b.with_max_y(b.min.y + top).shrink(t.shape.border), CornerRadius { nw: k, ne: k, sw: 0, se: 0 }, mix(fill, t.hue(hue), 0.22));
    }
    let rows = all.min.y + top + heads;
    for n in 0..3 {
        let y = (rows + n as f32 * row).round() - 0.5;
        for x in [all.min.x..=first.x - gap, blocks[0].min.x + 1.0..=blocks[0].max.x - 1.0, blocks[1].min.x + 1.0..=blocks[1].max.x - 1.0] {
            p.hline(x, y, Stroke::new(1.0, t.c.border.gamma_multiply(0.7)));
        }
    }

    // What each block is about. Drawdoo's has the switch for all that is in it.
    let inside = |ui: &mut Ui, r: Rect, name: &str, text: &str, on: &mut bool, can: bool| {
        let mut c = ui.new_child(UiBuilder::new().id_salt(name).max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        c.add_enabled_ui(can, |ui| toggle::check(ui, on, text)).inner
    };
    let head = |b: Rect| b.with_max_y(b.min.y + top).shrink2(vec2(pad, 0.0));
    let mut record = now.drawdoo.is_some_and(|c| c.record);
    let r = inside(ui, head(blocks[0]), "record", "Record Drawdoo", &mut record, now.drawdoo.is_some());
    places.push(("record", r.rect, now.drawdoo.is_some()));
    r.tip(if now.drawdoo.is_some() { "All of Drawdoo in recordings, snips and the magnifier, as chosen below. Off: nothing of it" } else { why(now, "record") });
    if let Some(c) = &mut now.drawdoo {
        c.record = record;
    }
    let m = head(blocks[1]);
    let g = draw::line(ui, "Mindoo", t.font(), t.c.text, m.width());
    let at = Rect::from_center_size(m.center(), vec2(g.size().x, m.height()));
    draw::put(&p, at, g, t.c.text);

    let middle = |n: usize| if n < 3 { blocks[0].min.x + pad + (n as f32 + 0.5) * one } else { blocks[1].center().x };
    for (n, (of, what, about)) in COLUMNS.iter().enumerate() {
        let off = if n < 3 { !record } else { now.mindoo.is_none() };
        let ink = if off { t.c.muted } else { t.c.text };
        let r = Rect::from_center_size(pos2(middle(n), all.min.y + top + heads / 2.0 + 1.0), vec2(one, 2.0 * line));
        for (k, (s, c)) in [(of, t.c.muted), (what, ink)].into_iter().enumerate() {
            let g = draw::line(ui, s, t.small(), c, one);
            let y = r.min.y + k as f32 * line;
            draw::put(&p, Rect::from_min_size(pos2(r.center().x - g.size().x / 2.0, y), vec2(one, line)), g, c);
        }
        ui.interact(r, ui.scope_id().with(("column", n)), Sense::hover()).tip(*about);
    }

    for (n, (icon, title, about, switches)) in ROWS.iter().enumerate() {
        let r = Rect::from_min_size(pos2(all.min.x, rows + n as f32 * row), vec2(names, row));
        icons::paint(&p, pos2(r.min.x + 9.0, r.center().y), icon, 15.0, t.c.text_2);
        draw::put(&p, r.with_min_x(r.min.x + 24.0), draw::line(ui, title, t.font(), t.c.text, names - 24.0), t.c.text);
        ui.interact(r, ui.scope_id().with(("row", n)), Sense::hover()).tip(*about);
        for (k, name) in switches.iter().enumerate() {
            let at = pos2(middle(k), r.center().y);
            if name.is_empty() {
                // The magnifier doesn't show itself.
                p.hline(at.x - 4.0..=at.x + 4.0, at.y.round() - 0.5, Stroke::new(1.0, t.c.faint));
                continue;
            }
            let bit = BITS.iter().position(|b| b == name);
            let (mut on, can) = match bit {
                Some(b) => now.drawdoo.unwrap_or_default().shows(b, now.mindoo),
                None => (now.mindoo.unwrap_or(false), now.mindoo.is_some()),
            };
            let can = can && (bit.is_none() || now.drawdoo.is_some());
            let on = if bit.is_some() && now.drawdoo.is_none() && *name != "mag_mindoo" { &mut false } else { &mut on };
            let r = inside(ui, Rect::from_center_size(at, Vec2::new(16.0, t.row())), name, "", on, can);
            places.push((*name, r.rect, can));
            if r.changed() {
                match bit {
                    Some(b) => if let Some(c) = &mut now.drawdoo { c.toggle(b) },
                    None => now.mindoo = Some(*on),
                }
            }
            if !can {
                r.tip(why(now, name));
            }
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{PointerButton, ScrollArea};
    use metalcore::render::Stage;

    type Places = Vec<(&'static str, Rect, bool)>;

    fn frame(s: &mut Stage, now: &mut Now) -> Places {
        let mut places = vec![];
        for _ in 0..3 {
            s.run(0.05, |ui| places = ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| table(ui, now)).inner);
        }
        places
    }

    fn all(record: bool, mindoo: Option<bool>) -> Now {
        Now { drawdoo: Some(Capture { record, rec_objects: false, rec_widgets: false, ..Default::default() }), mindoo }
    }

    #[test]
    fn each_switch_is_in_the_middle_of_its_column() {
        let mut s = Stage::new(700.0, 400.0);
        let places = frame(&mut s, &mut all(true, Some(true)));
        assert_eq!(places.len(), 12);
        for (n, (of, what, _)) in COLUMNS.iter().enumerate() {
            // Two lines: whose it is, and what.
            let below = s.find(what).unwrap();
            let above = s.texts.iter().filter(|t| t.0 == *of).map(|t| t.1).find(|r| (r.center().x - below.center().x).abs() < 2.0).unwrap_or_else(|| panic!("no {of} above {what}"));
            assert!(above.max.y <= below.min.y + 3.0);
            for name in ROWS.iter().map(|r| r.3[n]).filter(|n| !n.is_empty()) {
                let r = places.iter().find(|p| p.0 == name).unwrap().1;
                assert!((r.center().x - below.center().x).abs() < 2.0 && (r.width() - 16.0).abs() < 1.0, "{name} {r:?} {below:?}");
            }
        }
    }

    #[test]
    fn record_drawdoo_is_about_drawdoo_only() {
        let mut s = Stage::new(700.0, 400.0);
        let usable = |places: Places| places.into_iter().filter(|p| p.2).map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(usable(frame(&mut s, &mut all(true, Some(false)))), ["record", "rec_objects", "rec_widgets", "rec_magnifier", MINDOO, "snip_objects", "snip_widgets", "snip_magnifier", "snip_mindoo", "mag_objects", "mag_widgets"]);
        assert_eq!(usable(frame(&mut s, &mut all(false, Some(false)))), ["record", MINDOO, "snip_mindoo"]);
        assert_eq!(usable(frame(&mut s, &mut all(true, None))).len(), 9);
        // Without free mode, there is still what is Mindoo's.
        assert_eq!(usable(frame(&mut s, &mut Now { drawdoo: None, mindoo: Some(true) })), [MINDOO]);
        assert!(usable(frame(&mut s, &mut Now::default())).is_empty());
    }

    #[test]
    fn in_the_smallest_window_each_switch_can_be_reached() {
        let mut s = Stage::new(210.0, 80.0);
        let mut now = all(true, Some(false));
        let first = frame(&mut s, &mut now);
        for (n, (name, ..)) in first.iter().enumerate().filter(|(_, p)| p.2) {
            let was = now;
            // Scrolls until it is there.
            let mut r = first[n].1;
            for _ in 0..40 {
                r = frame(&mut s, &mut now)[n].1;
                let by = [r.max.x.max(200.0) - 200.0 - (10.0 - r.min.x.min(10.0)), r.max.y.max(70.0) - 70.0 - (8.0 - r.min.y.min(8.0))];
                if by == [0.0, 0.0] {
                    break;
                }
                s.mouse(100.0, 40.0);
                s.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(-by[0], -by[1]), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() });
                for _ in 0..12 {
                    frame(&mut s, &mut now);
                }
            }
            let c = pos2(r.min.x + 8.0, r.center().y);
            s.mouse(c.x, c.y);
            frame(&mut s, &mut now);
            for down in [true, false] {
                s.button(c.x, c.y, PointerButton::Primary, down);
                frame(&mut s, &mut now);
            }
            assert_ne!(now, was, "{name} at {r:?}");
            // Only this one has changed.
            match BITS.iter().position(|b| b == name) {
                Some(b) => assert_eq!((now.drawdoo.unwrap().bits() ^ was.drawdoo.unwrap().bits(), now.mindoo), (1 << b, was.mindoo), "{name}"),
                None => assert_eq!((now.drawdoo, now.mindoo), (was.drawdoo, Some(true))),
            }
            now = was;
        }
    }
}
