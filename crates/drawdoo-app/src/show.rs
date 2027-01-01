//! How the board looks: the drawdoo, and what the editor has to show on top of it.

use crate::board::Board;
use draw_core::paint::{self, Place, color, line};
use drawdoo_edit::editor::{Art, CHEAT_SHEET, CursorShape, Hint, Menu, PointState, Ui as Open};
use drawdoo_edit::geom::{V, v};
use drawdoo_edit::model::Object;
use drawdoo_edit::tips::{MouseKey, TipKey};
use drawdoo_edit::{glitch, scribble};
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Align2, Color32, CursorIcon, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use metalcore::theme::mix;
use metalcore::{Theme, icons, th};

/// It is dark under every theme, since what is drawn starts out white.
pub const BOARD: [u8; 3] = [32, 34, 38];
const PURPLE: Color32 = Color32::from_rgb(204, 184, 255);
const ORANGE: Color32 = Color32::from_rgb(255, 194, 128);
const DARK: Color32 = Color32::from_rgba_premultiplied(6, 6, 9, 160);

fn quad(m: &mut Mesh, at: Pos2, w: f32, h: f32, turn: f32, c: Color32) {
    let (x, y) = (egui::Vec2::angled(turn) * w / 2.0, egui::Vec2::angled(turn + std::f32::consts::FRAC_PI_2) * h / 2.0);
    let n = m.vertices.len() as u32;
    m.vertices.extend([at - x - y, at + x - y, at + x + y, at - x + y].map(|pos| Vertex { pos, uv: WHITE_UV, color: c }));
    m.add_triangle(n, n + 1, n + 2);
    m.add_triangle(n, n + 2, n + 3);
}

/// An object as the chosen look has it.
fn object(p: &Painter, to: &Place, o: &Object, g: &draw_core::shape::Geo, art: Art, tx: Option<&TextureHandle>) {
    let plain = art == Art::None || o.picture.is_some();
    if plain || !p.clip_rect().intersects(to.rect(g.bbox).expand(90.0 * to.zoom as f32)) {
        return paint::object(p, to, o, g, tx.map(|t| t.id()));
    }
    let mut m = Mesh::default();
    if let Some(f) = o.fill.filter(|f| f[3] > 0.0 && o.is_closed_shape()) {
        let poly: Vec<V> = g.samples.iter().map(|s| s.p).collect();
        paint::fill(&mut m, &poly, to, color(f));
    }
    if art == Art::Glitch {
        for x in glitch::pixels(o, g, 1.0) {
            quad(&mut m, to.pos(v(x.x, x.y)), (x.w * to.zoom) as f32, (x.h * to.zoom) as f32, x.angle as f32, color(x.color));
        }
    } else {
        for s in scribble::strokes(o, g, 1.0) {
            let l: Vec<(Pos2, f32)> = s.pts.iter().zip(&s.w).map(|(p, w)| (to.pos(*p), (w * to.zoom) as f32)).collect();
            line(&mut m, &l, false, color([o.color[0], o.color[1], o.color[2], o.color[3] * s.alpha]));
        }
    }
    p.add(Shape::mesh(m));
}

fn mark(p: &Painter, at: Pos2, d: f32, s: PointState, insert: bool, pinned: bool) {
    let r = d / 2.0;
    match s {
        PointState::Unselected => {
            p.circle(at, r, Color32::from_rgba_unmultiplied(204, 204, 210, 76), Stroke::new(2.6, DARK));
            p.circle_stroke(at, (r - 1.0).max(0.6), Stroke::new(1.3, Color32::from_rgba_unmultiplied(250, 250, 255, 210)));
        }
        _ => {
            let c = if s == PointState::Active { Color32::from_rgb(250, 235, 140) } else { Color32::from_gray(222) };
            p.circle(at, r, c, Stroke::new(1.6, Color32::from_gray(60)));
        }
    }
    if insert {
        p.circle_filled(at, 4.0, Color32::from_rgb(30, 36, 46));
        p.circle_filled(at, 2.8, Color32::from_rgb(158, 204, 255));
    }
    p.circle_stroke(at, r + 1.8, Stroke::new(1.6, if pinned { ORANGE } else { PURPLE }.gamma_multiply(0.85)));
}

impl Board {
    fn texture(&mut self, ui: &Ui, o: &Object) -> Option<TextureHandle> {
        let pic = o.picture.as_ref()?;
        let key = format!("{}|{:?}", pic.file, pic.hsv);
        let file = self.store.idek.join(&pic.file);
        let hsv = pic.hsv;
        if self.pictures.len() > 60 && !self.pictures.contains_key(&key) {
            // Many shifts of the same picture come up while a slider is dragged.
            self.pictures.clear();
        }
        self.pictures
            .entry(key.clone())
            .or_insert_with(|| {
                let i = image::ImageReader::open(&file).ok()?.with_guessed_format().ok()?.decode().ok()?;
                let i = if i.width().max(i.height()) > 4096 { i.thumbnail(4096, 4096) } else { i }.to_rgba8();
                let i = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
                Some(ui.ctx().load_texture(key, paint::shifted(i, hsv), egui::TextureOptions::LINEAR))
            })
            .clone()
    }

    fn objects(&mut self, ui: &Ui, p: &Painter, to: &Place) {
        self.ed.prepare();
        let objects = self.ed.doc.objects.clone();
        for o in &objects {
            let tx = if o.picture.is_some() { self.texture(ui, o) } else { None };
            if let Some(g) = self.ed.geo(o.id) {
                object(p, to, o, g, self.ed.art, tx.as_ref());
            }
        }
        if let Some((o, g)) = self.ed.preview() {
            object(p, to, &o, &g, self.ed.art, None);
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let t = th(ui);
        let p = ui.painter().with_clip_rect(self.room.intersect(ui.clip_rect()));
        let to = self.place();
        self.surface(&p, &to);
        self.objects(ui, &p, &to);
        self.marks(&p, &to);
        self.notes(&p, &t, &to);
        if self.ed.mag.on && self.over {
            self.magnifier(ui, &p, &t);
        }
        if matches!(self.ed.ui, Open::Text(_)) {
            let (ctx, font) = (ui.ctx().clone(), t.font());
            self.ed.wide = Some(std::sync::Arc::new(move |s| ctx.fonts_mut(|f| f.layout_no_wrap(s.into(), font.clone(), Color32::WHITE).size().x) as f64));
        }
        self.popups(ui, &p, &t, &to);
        if self.ed.cheat {
            self.cheats(ui, &p, &t);
        } else if self.ed.tips {
            self.tips(&p, &t);
        }
        let shape = match self.ed.cursor_shape() {
            CursorShape::Cross => CursorIcon::Crosshair,
            CursorShape::Point => CursorIcon::PointingHand,
            CursorShape::Arrow => CursorIcon::Default,
            CursorShape::Hidden => CursorIcon::None,
        };
        if ui.rect_contains_pointer(self.room) {
            ui.ctx().set_cursor_icon(if self.tools.nearest { CursorIcon::Grab } else { shape });
        }
    }

    fn surface(&self, p: &Painter, to: &Place) {
        let c = Color32::from_rgb(BOARD[0], BOARD[1], BOARD[2]);
        p.rect_filled(self.room, 0.0, c);
        let mut step = 24.0;
        while step * to.zoom < 15.0 {
            step *= 2.0;
        }
        while step * to.zoom > 60.0 {
            step /= 2.0;
        }
        let b = self.seen();
        let mut m = Mesh::default();
        let c = mix(c, Color32::WHITE, 0.11);
        let mut y = (b[1] / step).ceil() * step;
        while y < b[3] {
            let mut x = (b[0] / step).ceil() * step;
            while x < b[2] {
                m.add_colored_rect(Rect::from_center_size(to.pos(v(x, y)), vec2(1.6, 1.6)), c);
                x += step;
            }
            y += step;
        }
        p.add(Shape::mesh(m));
    }

    fn marks(&mut self, p: &Painter, to: &Place) {
        let z = to.zoom;
        for (_, a, _, b, on) in self.ed.parent_links() {
            p.extend(Shape::dashed_line(&[to.pos(a), to.pos(b)], Stroke::new(1.3, if on { Color32::from_rgb(250, 235, 140) } else { Color32::from_gray(170) }), 3.0, 4.0));
        }
        if !self.ed.points_hidden() {
            let g = self.ed.grips();
            for (from, tip, auto, sel, hot) in g.handles {
                let c = mix(if auto { PURPLE } else { ORANGE }, Color32::WHITE, if hot { 0.55 } else { 0.0 });
                let l = [to.pos(from), to.pos(tip)];
                p.line_segment(l, Stroke::new(2.8, DARK));
                p.line_segment(l, Stroke::new(1.3, c));
                p.circle(l[1], if hot { 6.2 } else if sel { 4.6 } else { 3.4 }, c, Stroke::new(1.2, DARK));
            }
            for (at, dir, even, sel, hot) in g.ticks {
                let c = mix(if even { PURPLE } else { ORANGE }, Color32::WHITE, if hot { 0.55 } else { 0.0 });
                let n = vec2(-dir.y as f32, dir.x as f32) * if hot { 12.0 } else if sel { 9.0 } else { 7.0 };
                let a = to.pos(at);
                p.line_segment([a - n, a + n], Stroke::new(if hot { 6.0 } else { 4.0 }, DARK));
                p.line_segment([a - n, a + n], Stroke::new(if hot { 3.8 } else if sel { 2.8 } else { 1.7 }, c));
            }
            let end = if let Some(Hint::Extremity(e)) = self.ed.hint { Some(e) } else { None };
            let is_end = |q: V| end.is_some_and(|e| e.dist(q) < 0.5);
            for (id, q, d) in self.ed.near_points().into_iter().filter(|_| self.over) {
                mark(p, to.pos(q), (d * z) as f32, PointState::Unselected, is_end(q), self.ed.pinned(id));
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
                            let at = v(q.x, q.y);
                            mark(p, to.pos(at), d as f32, s, is_end(at), q.handles.is_some());
                        }
                    }
                }
            }
            if let Some(Hint::Curve(q)) = self.ed.hint {
                p.circle(to.pos(q), 4.0, Color32::from_rgb(140, 226, 150), Stroke::new(1.6, DARK));
            }
        }
        if let Some((c, r, under)) = self.ed.batch_view() {
            p.circle(to.pos(c), (r * z) as f32, Color32::from_white_alpha(10), Stroke::new(1.4, Color32::from_white_alpha(190)));
            for q in under {
                p.circle_stroke(to.pos(q), 9.0, Stroke::new(1.6, Color32::from_rgb(250, 235, 140)));
            }
        }
    }

    /// Names above objects, comments below them.
    fn notes(&mut self, p: &Painter, t: &Theme, to: &Place) {
        for o in &self.ed.doc.objects {
            let Some(g) = self.ed.geo(o.id) else { continue };
            let r = to.rect(g.bbox);
            let c = mix(color([o.color[0], o.color[1].min(60.0), 90.0, 100.0]), Color32::WHITE, 0.3);
            if self.ed.names {
                p.text(r.center_top() - vec2(0.0, 6.0), Align2::CENTER_BOTTOM, &o.name, t.small(), c);
            }
            if self.ed.comments_shown(o) {
                let l = p.layout(o.comments.join("\n"), t.font(), t.c.text, 260.0);
                let at = Rect::from_min_size(r.center_bottom() + vec2(-l.size().x / 2.0 - 7.0, 8.0), l.size() + vec2(14.0, 8.0));
                p.rect(at, 5.0, t.c.raised, Stroke::new(1.0, c.gamma_multiply(0.6)), StrokeKind::Inside);
                p.galley(at.min + vec2(7.0, 4.0), l, t.c.text);
            }
        }
        if let Some((s, _)) = &self.ed.toast {
            let l = p.layout(s.clone(), t.font(), t.c.text, (self.room.width() - 60.0).max(80.0));
            let at = Rect::from_center_size(pos2(self.room.center().x, self.room.min.y + 14.0 + l.size().y / 2.0), l.size() + vec2(22.0, 10.0));
            p.rect(at, 6.0, t.c.raised.gamma_multiply(0.97), Stroke::new(1.0, t.c.border), StrokeKind::Inside);
            p.galley(at.min + vec2(11.0, 5.0), l, t.c.text);
        }
    }

    fn frame(&self, p: &Painter, t: &Theme, r: Rect) {
        p.rect(r, 7.0, t.c.panel, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
    }

    fn popups(&self, ui: &Ui, p: &Painter, t: &Theme, to: &Place) {
        let xywh = |r: [f64; 4]| to.rect([r[0], r[1], r[0] + r[2], r[1] + r[3]]);
        let at = to.pos(self.ed.cursor);
        if let Some(b) = self.ed.popup() {
            let (top, low) = (to.pos(v(b.x, b.top)), to.pos(v(b.x, b.top + b.h)));
            let r = Rect::from_min_max(top - vec2(5.0, 0.0), low + vec2(5.0, 0.0));
            p.rect(r.expand(3.0), 7.0, t.c.panel, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - r.height() * b.pointer as f32), r.max), 4.0, t.c.accent.gamma_multiply(0.5));
            for m in &b.marks {
                let y = r.max.y - r.height() * *m as f32;
                p.hline(r.x_range(), y, Stroke::new(1.0, t.c.text_2));
            }
            let y = r.max.y - r.height() * b.pointer as f32;
            p.hline(r.min.x - 7.0..=r.max.x + 7.0, y, Stroke::new(2.0, t.c.accent));
            p.text(r.center_top() - vec2(0.0, 24.0), Align2::CENTER_BOTTOM, &b.title, t.small(), Color32::from_gray(190));
            p.text(r.center_top() - vec2(0.0, 7.0), Align2::CENTER_BOTTOM, &b.label, t.strong(), Color32::WHITE);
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
                if i.enabled && r.contains(at) {
                    p.rect_filled(r, 4.0, t.c.row_hover);
                }
                let k = Rect::from_min_size(pos2(x, r.center().y - 9.0), vec2(18.0, 18.0));
                p.rect(k, 4.0, t.c.raised, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
                p.text(k.center(), Align2::CENTER_CENTER, i.key.to_ascii_uppercase(), t.small(), c);
                p.with_clip_rect(r.intersect(p.clip_rect())).text(pos2(k.max.x + 8.0, r.center().y), Align2::LEFT_CENTER, &i.label, t.font(), c);
                if r.contains(at) && !i.tip.is_empty() {
                    let l = p.layout(i.tip.clone(), t.small(), t.c.text_2, 260.0);
                    let mut b = Rect::from_min_size(pos2(xywh(m.rect).max.x + 6.0, r.min.y), l.size() + vec2(16.0, 10.0));
                    if b.max.x > self.room.max.x {
                        b = b.translate(vec2(xywh(m.rect).min.x - 6.0 - b.max.x, 0.0));
                    }
                    self.frame(p, t, b);
                    p.galley(b.min + vec2(8.0, 5.0), l, t.c.text_2);
                }
            }
        };
        match &self.ed.ui {
            Open::Align(m) => menu(m),
            Open::Context(c) => menu(&c.menu),
            Open::Text(f) => {
                let r = xywh(f.rect);
                self.frame(p, t, r);
                p.text(r.min + vec2(12.0, 17.0), Align2::LEFT_CENTER, &f.title, t.small(), t.c.muted);
                let n = f.line.text.split('\n').count() as f32;
                let b = Rect::from_min_size(r.min + vec2(10.0, 30.0), vec2(r.width() - 20.0, 30.0 + 20.0 * (n - 1.0)));
                p.rect(b, 4.0, t.c.inset, Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                let wide = |s: &str| p.layout_no_wrap(s.into(), t.font(), t.c.text).size().x;
                for (row, before, picked) in f.line.marked() {
                    p.rect_filled(Rect::from_min_size(b.min + vec2(7.0 + wide(&before), 5.0 + 20.0 * row as f32), vec2(wide(&picked) + 2.0, 20.0)), 2.0, t.c.accent.gamma_multiply(0.3));
                }
                for (k, l) in f.line.text.split('\n').enumerate() {
                    p.text(b.min + vec2(8.0, 15.0 + 20.0 * k as f32), Align2::LEFT_CENTER, l, t.font(), t.c.text);
                }
                let (row, last) = f.line.place();
                let row = row as f32;
                if ui.input(|i| i.time) % 1.0 < 0.6 {
                    let x = b.min.x + 8.5 + wide(&last);
                    p.vline(x, b.min.y + 6.0 + 20.0 * row..=b.min.y + 24.0 + 20.0 * row, Stroke::new(1.0, t.c.accent));
                }
                ui.ctx().request_repaint_after_secs(0.3);
            }
            _ => {}
        }
    }

    fn magnifier(&mut self, ui: &Ui, p: &Painter, t: &Theme) {
        let m = self.ed.mag;
        let at = self.place().pos(self.ed.cursor);
        let d = (m.size as f32).min(self.room.height() - 20.0).max(60.0);
        let mut r = Rect::from_min_size(at + vec2(24.0, 24.0), vec2(d, d));
        if r.max.x > self.room.max.x {
            r = r.translate(vec2(-d - 48.0, 0.0));
        }
        if r.max.y > self.room.max.y {
            r = r.translate(vec2(0.0, -d - 48.0));
        }
        let to = Place { at: self.ed.cursor, to: r.center(), zoom: self.zoom * m.zoom };
        let q = p.with_clip_rect(r.intersect(p.clip_rect()));
        q.rect_filled(r, 0.0, Color32::from_rgb(BOARD[0], BOARD[1], BOARD[2]));
        self.objects(ui, &q, &to);
        if self.ed.capture.mag_widgets {
            self.marks(&q, &to);
        }
        let c = r.center();
        for l in [[c - vec2(7.0, 0.0), c + vec2(7.0, 0.0)], [c - vec2(0.0, 7.0), c + vec2(0.0, 7.0)]] {
            q.line_segment(l, Stroke::new(1.0, Color32::from_white_alpha(150)));
        }
        p.rect_stroke(r, 2.0, Stroke::new(1.5, t.c.border_strong), StrokeKind::Outside);
    }

    fn tips(&self, p: &Painter, t: &Theme) {
        let r = Rect::from_min_max(pos2(self.room.min.x, self.room.max.y - 26.0), self.room.max);
        p.rect_filled(r, 0.0, t.c.panel.gamma_multiply(0.94));
        let mut x = r.min.x + 10.0;
        for tip in self.ed.tips_now() {
            let text = p.layout_no_wrap(tip.text.into(), t.small(), t.c.text_2);
            let keys: Vec<_> = tip.keys.iter().map(|k| match k {
                TipKey::Key(k) => (*k, ""),
                TipKey::Mouse(MouseKey::Wheel) => ("", "mouse"),
                TipKey::Mouse(MouseKey::Left) => ("Lm", ""),
                TipKey::Mouse(MouseKey::Middle) => ("Mm", ""),
                TipKey::Mouse(MouseKey::Right) => ("Rm", ""),
            }).collect();
            let boxes: Vec<_> = keys.iter().map(|k| p.layout_no_wrap(k.0.into(), t.small(), t.c.text)).collect();
            let wide = boxes.iter().map(|b| b.size().x.max(8.0) + 12.0).sum::<f32>() + text.size().x + 18.0;
            if x + wide > r.max.x {
                break;
            }
            for (k, g) in keys.iter().zip(boxes) {
                let b = Rect::from_min_size(pos2(x, r.center().y - 9.0), vec2(g.size().x.max(8.0) + 8.0, 18.0));
                p.rect(b, 4.0, t.c.raised, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
                if k.1.is_empty() { p.galley(b.center() - g.size() / 2.0, g, t.c.text) } else { icons::paint(p, b.center(), k.1, 12.0, t.c.text) }
                x = b.max.x + 4.0;
            }
            let y = r.center().y - text.size().y / 2.0;
            let w = text.size().x;
            p.galley(pos2(x + 2.0, y), text, t.c.text_2);
            x += w + 18.0;
        }
    }

    /// All keys, as the editor describes them.
    fn cheats(&mut self, ui: &Ui, p: &Painter, t: &Theme) {
        let r = Rect::from_center_size(self.room.center(), vec2((self.room.width() - 40.0).min(980.0), self.room.height() - 40.0));
        self.frame(p, t, r);
        let q = p.with_clip_rect(r.shrink(8.0).intersect(p.clip_rect()));
        let mut y = r.min.y + 14.0 - (self.ed.cheat_scroll * self.zoom) as f32;
        let from = y;
        for (k, s) in CHEAT_SHEET {
            if *k == "#" {
                q.text(pos2(r.min.x + 16.0, y + 14.0), Align2::LEFT_CENTER, *s, t.strong(), t.c.accent);
                y += 30.0;
                continue;
            }
            let a = q.layout((*k).into(), t.small(), t.c.text, 170.0);
            let b = q.layout((*s).into(), t.small(), t.c.text_2, (r.width() - 220.0).max(80.0));
            let h = a.size().y.max(b.size().y) + 6.0;
            q.galley(pos2(r.min.x + 16.0, y), a, t.c.text);
            q.galley(pos2(r.min.x + 196.0, y), b, t.c.text_2);
            y += h;
        }
        self.ed.cheat_max_scroll = ((y - from) - r.height() + 30.0).max(0.0) as f64 / self.zoom;
        let to = self.place();
        let (a, b) = (to.back(r.min), to.back(r.max));
        self.ed.cheat_rect = Some([a.x, a.y, b.x, b.y]);
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
}
