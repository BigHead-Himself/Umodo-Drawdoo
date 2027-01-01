//! How the board looks: the drawdoo, which the core draws, and what the editor has to show on top of it.

use crate::board::Board;
use draw_core::form::{Names, put_object, rgba};
use draw_core::place::Place;
use drawdoo_edit::editor::{Art, CursorShape, Hint, Menu, PointState, Ui as Open};
use drawdoo_edit::geom::{V, v};
use drawdoo_edit::model::{Object, On};
use umodo_formats::types::common::Link;
use umodo_sdk::color::{Color, Theme, mix, theme};
use umodo_sdk::emath::{Align2, Pos2, Rect, Vec2, pos2, vec2};
use umodo_sdk::parts::board::{Drawing, Words, drawing};
use umodo_sdk::ui::{Back, Painter, Sense, Stroke, Ui, middle};

/// It is dark under every theme, since what is drawn starts out white.
pub const BOARD: [u8; 3] = [32, 34, 38];
const PURPLE: Color = Color::from_rgb(204, 184, 255);
const ORANGE: Color = Color::from_rgb(255, 194, 128);
const DARK: Color = Color::from_rgba(10, 10, 14, 160);
const WHITE: Color = gray(255);

pub const fn gray(g: u8) -> Color {
    Color::from_rgb(g, g, g)
}

/// A color as drawdoos have it: hue 0 to 360, the others 0 to 100.
pub fn ink(c: [f64; 4]) -> Color {
    let [r, g, b, a] = rgba(c);
    Color::from_rgba(r, g, b, a)
}

fn at(to: &Place, p: V) -> Pos2 {
    let q = to.pos(p);
    pos2(q.x as f32, q.y as f32)
}

fn part(to: &Place, b: [f64; 4]) -> Rect {
    let [l, t, r, b] = to.rect(b).map(|x| x as f32);
    Rect::from_min_max(pos2(l, t), pos2(r, b))
}

/// An object as the core is told of it: what it looks like, and nothing else.
fn words(o: &Object) -> Words {
    let o = Object { name: String::new(), born: None, comments: vec![], points_at: vec![], parent: None, ..o.clone() };
    let is = put_object(&o, None, &mut Names::default(), |file, _| Link::At(file.into()));
    serde_json::to_string(&is).unwrap_or_default().into()
}

fn mark(p: &Painter, at: Pos2, d: f32, s: PointState, insert: bool, pinned: bool) {
    let r = d / 2.0;
    match s {
        PointState::Unselected => {
            p.circle(at, r, Color::from_rgba(204, 204, 210, 76), Stroke::new(2.6, DARK));
            p.circle_stroke(at, (r - 1.0).max(0.6), Stroke::new(1.3, Color::from_rgba(250, 250, 255, 210)));
        }
        _ => {
            let c = if s == PointState::Active { Color::from_rgb(250, 235, 140) } else { gray(222) };
            p.circle(at, r, c, Stroke::new(1.6, gray(60)));
        }
    }
    if insert {
        p.circle_filled(at, 4.0, Color::from_rgb(30, 36, 46));
        p.circle_filled(at, 2.8, Color::from_rgb(158, 204, 255));
    }
    p.circle_stroke(at, r + 1.8, Stroke::new(1.6, if pinned { ORANGE } else { PURPLE }.gamma_multiply(0.85)));
}

fn canvas(ui: &mut Ui) -> Painter {
    ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
    ui.painter()
}

impl Board {
    /// The drawdoo. `room`: only in this part of the board.
    fn objects(&mut self, ui: &mut Ui, name: &str, to: &Place, room: Option<Rect>) {
        self.ed.prepare();
        let look = if self.ed.art == Art::None { "" } else { self.ed.art.word() };
        let [r, g, b] = BOARD;
        let ground = Color::from_rgb(r, g, b);
        let dots = if room.is_none() { mix(ground, WHITE, 0.11) } else { Color::default() };
        // On a canvas, that is what lies under it.
        let (ground, dots) = if self.layer && room.is_none() { Default::default() } else { (ground, dots) };
        let d = Drawing { middle: [to.at.x, to.at.y], zoom: to.zoom, at: room.map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]), look: look.into(), folder: self.store.idek.to_string_lossy().into(), ground, dots };
        let (ed, said) = (&self.ed, &mut self.said_as);
        said.retain(|id, _| ed.doc.get(*id).is_some());
        drawing(ui, name, d, |d| {
            for o in &ed.doc.objects {
                let w = said.entry(o.id).or_insert_with(|| (o.clone(), words(o)));
                if w.0 != *o {
                    *w = (o.clone(), words(o));
                }
                d.object(o.id, &w.1);
            }
            if let Some((o, g)) = ed.preview() {
                d.line(o.id, &words(&o), g.samples.iter().map(|s| [s.p.x as f32, s.p.y as f32, s.w as f32]).collect());
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let t = theme();
        let to = self.place();
        self.objects(ui, "all", &to, None);
        let p = canvas(ui);
        self.screens(&p, &to);
        if self.still {
            return;
        }
        self.marks(&p, &to);
        self.notes(&p, t, &to);
        if self.ed.mag.on && self.over {
            self.magnifier(ui, t);
        }
        let p = canvas(ui);
        self.popups(&p, t, &to);
    }

    /// The monitors that it was drawn over: marks around their corners. A canvas marks the main one itself.
    fn screens(&self, p: &Painter, to: &Place) {
        let s = &self.ed.doc.space;
        for m in s.monitors.iter().filter(|m| s.on == On::Screen && !(self.layer && m.primary)) {
            let r = part(to, m.rect.map(f64::from)).expand(2.0);
            let long = (r.width().min(r.height()) * 0.08).clamp(6.0, 46.0);
            for (at, x, y) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
                for by in [vec2(x * long, 0.0), vec2(0.0, y * long)] {
                    p.line_segment([at, at + by], Stroke::new(2.0, if m.primary { PURPLE.gamma_multiply(0.7) } else { gray(120) }));
                }
            }
        }
    }

    /// How the pointer looks over the board.
    pub fn cursor(&self) -> &'static str {
        match self.ed.cursor_shape() {
            _ if self.tools.nearest => "grab",
            CursorShape::Cross => "crosshair",
            CursorShape::Point => "pointer",
            CursorShape::Arrow => "default",
            CursorShape::Hidden => "none",
        }
    }

    fn marks(&mut self, p: &Painter, to: &Place) {
        let z = to.zoom;
        for (_, a, _, b, on) in self.ed.parent_links() {
            p.dashed([at(to, a), at(to, b)], Stroke::new(1.3, if on { Color::from_rgb(250, 235, 140) } else { gray(170) }), 3.0, 4.0);
        }
        if !self.ed.points_hidden() {
            let g = self.ed.grips();
            for (from, tip, auto, sel, hot) in g.handles {
                let c = mix(if auto { PURPLE } else { ORANGE }, WHITE, if hot { 0.55 } else { 0.0 });
                let l = [at(to, from), at(to, tip)];
                p.line_segment(l, Stroke::new(2.8, DARK));
                p.line_segment(l, Stroke::new(1.3, c));
                p.circle(l[1], if hot { 6.2 } else if sel { 4.6 } else { 3.4 }, c, Stroke::new(1.2, DARK));
            }
            for (place, dir, even, sel, hot) in g.ticks {
                let c = mix(if even { PURPLE } else { ORANGE }, WHITE, if hot { 0.55 } else { 0.0 });
                let n = vec2(-dir.y as f32, dir.x as f32) * if hot { 12.0 } else if sel { 9.0 } else { 7.0 };
                let a = at(to, place);
                p.line_segment([a - n, a + n], Stroke::new(if hot { 6.0 } else { 4.0 }, DARK));
                p.line_segment([a - n, a + n], Stroke::new(if hot { 3.8 } else if sel { 2.8 } else { 1.7 }, c));
            }
            let end = if let Some(Hint::Extremity(e)) = self.ed.hint { Some(e) } else { None };
            let is_end = |q: V| end.is_some_and(|e| e.dist(q) < 0.5);
            for (id, q, d) in self.ed.near_points().into_iter().filter(|_| self.over) {
                mark(p, at(to, q), (d * z) as f32, PointState::Unselected, is_end(q), self.ed.pinned(id));
            }
            for last in [false, true] {
                for o in &self.ed.doc.objects {
                    for (i, q) in o.points.iter().enumerate() {
                        let s = self.ed.point_state(q.id);
                        if s == PointState::Unselected || (s == PointState::Active) != last {
                            continue;
                        }
                        let d = self.ed.mark_size(o, i) * z;
                        if d > 0.0 {
                            let q0 = v(q.x, q.y);
                            mark(p, at(to, q0), d as f32, s, is_end(q0), q.handles.is_some());
                        }
                    }
                }
            }
            if let Some(Hint::Curve(q)) = self.ed.hint {
                p.circle(at(to, q), 4.0, Color::from_rgb(140, 226, 150), Stroke::new(1.6, DARK));
            }
        }
        if let Some((c, r, under)) = self.ed.batch_view() {
            p.circle(at(to, c), (r * z) as f32, Color::from_rgba(255, 255, 255, 10), Stroke::new(1.4, Color::from_rgba(255, 255, 255, 190)));
            for q in under {
                p.circle_stroke(at(to, q), 9.0, Stroke::new(1.6, Color::from_rgb(250, 235, 140)));
            }
        }
    }

    /// Names above objects, comments below them.
    fn notes(&mut self, p: &Painter, t: &Theme, to: &Place) {
        for o in &self.ed.doc.objects {
            let Some(g) = self.ed.geo(o.id) else { continue };
            let r = part(to, g.bbox);
            let c = mix(ink([o.color[0], o.color[1].min(60.0), 90.0, 100.0]), WHITE, 0.3);
            if self.ed.names {
                p.text(r.center_top() - vec2(0.0, 6.0), Align2::CENTER_BOTTOM, &o.name, t.small(), c);
            }
            if self.ed.comments_shown(o) {
                let back = Back { fill: t.c.raised, line: c.gamma_multiply(0.6), round: 5.0, pad: [7.0, 4.0] };
                p.note(r.center_bottom() + vec2(0.0, 8.0), Align2::CENTER_TOP, o.comments.join("\n"), t.font(), t.c.text, 260.0, back);
            }
        }
        if let Some((s, _)) = &self.ed.toast {
            let back = Back { fill: t.c.raised.gamma_multiply(0.97), line: t.c.border, round: 6.0, pad: [11.0, 5.0] };
            p.note(pos2(self.room.x / 2.0, 9.0), Align2::CENTER_TOP, s.clone(), t.font(), t.c.text, (self.room.x - 60.0).max(80.0), back);
        }
    }

    fn frame(&self, p: &Painter, t: &Theme, r: Rect) {
        p.rect(r, 7.0, t.c.panel, Stroke::new(1.0, t.c.border_strong));
    }

    fn popups(&self, p: &Painter, t: &Theme, to: &Place) {
        let xywh = |r: [f64; 4]| part(to, [r[0], r[1], r[0] + r[2], r[1] + r[3]]);
        let mouse = at(to, self.ed.cursor);
        if let Some(b) = self.ed.popup() {
            let (top, low) = (at(to, v(b.x, b.top)), at(to, v(b.x, b.top + b.h)));
            let r = Rect::from_min_max(top - vec2(5.0, 0.0), low + vec2(5.0, 0.0));
            p.rect(r.expand(3.0), 7.0, t.c.panel, Stroke::new(1.0, t.c.border_strong));
            p.rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - r.height() * b.pointer as f32), r.max), 4.0, t.c.accent.gamma_multiply(0.5));
            for m in &b.marks {
                let y = r.max.y - r.height() * *m as f32;
                p.line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(1.0, t.c.text_2));
            }
            let y = r.max.y - r.height() * b.pointer as f32;
            p.line_segment([pos2(r.min.x - 7.0, y), pos2(r.max.x + 7.0, y)], Stroke::new(2.0, t.c.accent));
            p.text(r.center_top() - vec2(0.0, 24.0), Align2::CENTER_BOTTOM, &b.title, t.small(), gray(190));
            p.text(r.center_top() - vec2(0.0, 7.0), Align2::CENTER_BOTTOM, &b.label, t.strong(), WHITE);
        }
        let menu = |m: &Menu| {
            self.frame(p, t, xywh(m.rect));
            let top = xywh(m.rect).min;
            p.text(top + vec2(12.0, 17.0), Align2::LEFT_CENTER, &m.title, t.small(), t.c.muted);
            for i in &m.items {
                let r = xywh(i.rect);
                let c = if i.enabled { t.c.text } else { t.c.faint };
                let x = r.min.x + 8.0 + i.level as f32 * 14.0;
                if i.header {
                    p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, &i.label, t.small(), t.c.muted);
                    continue;
                }
                if i.enabled && r.contains(mouse) {
                    p.rect_filled(r, 4.0, t.c.row_hover);
                }
                let k = Rect::from_min_size(pos2(x, r.center().y - 9.0), vec2(18.0, 18.0));
                p.rect(k, 4.0, t.c.raised, Stroke::new(1.0, t.c.border));
                p.text(k.center(), Align2::CENTER_CENTER, i.key.to_ascii_uppercase(), t.small(), c);
                p.text_in(pos2(k.max.x + 8.0, r.center().y), Align2::LEFT_CENTER, &i.label, t.font(), c, (r.max.x - k.max.x - 10.0).max(20.0));
                if r.contains(mouse) && !i.tip.is_empty() {
                    let (menu, back) = (xywh(m.rect), Back { fill: t.c.panel, line: t.c.border_strong, round: 7.0, pad: [8.0, 5.0] });
                    // At its left where there is no room for it at the right.
                    let left = menu.max.x + 290.0 > self.room.x;
                    let (x, side) = if left { (menu.min.x - 6.0, Align2::RIGHT_TOP) } else { (menu.max.x + 6.0, Align2::LEFT_TOP) };
                    p.note(pos2(x, r.min.y), side, i.tip.clone(), t.small(), t.c.text_2, 260.0, back);
                }
            }
        };
        match &self.ed.ui {
            Open::Align(m) => menu(m),
            Open::Context(c) => menu(&c.menu),
            _ => {}
        }
    }

    fn magnifier(&mut self, ui: &mut Ui, t: &Theme) {
        let m = self.ed.mag;
        let at = self.pos(self.ed.cursor);
        let d = (m.size as f32).min(self.room.y - 20.0).max(60.0);
        let mut r = Rect::from_min_size(at + vec2(24.0, 24.0), vec2(d, d));
        if r.max.x > self.room.x {
            r = r.translate(vec2(-d - 48.0, 0.0));
        }
        if r.max.y > self.room.y {
            r = r.translate(vec2(0.0, -d - 48.0));
        }
        let c = middle(r);
        let to = Place { at: self.ed.cursor, to: v(c.x as f64, c.y as f64), zoom: self.zoom * m.zoom };
        self.objects(ui, "larger", &to, Some(r));
        let p = canvas(ui);
        let q = p.with_clip_rect(r);
        if self.ed.capture.mag_widgets {
            self.marks(&q, &to);
        }
        for l in [[c - vec2(7.0, 0.0), c + vec2(7.0, 0.0)], [c - vec2(0.0, 7.0), c + vec2(0.0, 7.0)]] {
            q.line_segment(l, Stroke::new(1.0, Color::from_rgba(255, 255, 255, 150)));
        }
        p.rect_stroke(r.expand(1.5), 2.0, Stroke::new(1.5, t.c.border_strong));
    }
}
