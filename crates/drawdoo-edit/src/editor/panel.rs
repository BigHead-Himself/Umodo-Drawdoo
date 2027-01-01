//! What the panels of an app show of the selection, and do with it. The keys do the same at the pointer; a panel is for
//! those who would rather click, or see what there is.

use super::*;
use crate::model::PicMode;

/// A value of the selected points that has a slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// -1 pinched, 0 a sharp corner, 1 smooth.
    Curvature,
    /// 0 sharp, 1 rounded all the way.
    Roundness,
    Thickness,
    /// Times what it was when the change began.
    Size,
    /// Degrees from how it was when the change began.
    Turn,
    /// How many points the active object has fewer than when the change began.
    Simplify,
}

impl Part {
    fn word(self) -> &'static str {
        match self {
            Part::Curvature => "curvature",
            Part::Roundness => "roundness",
            Part::Thickness => "thickness",
            Part::Size => "size",
            Part::Turn => "turn",
            Part::Simplify => "simplified",
        }
    }
    fn key(self) -> u16 {
        match self {
            Part::Curvature => vk::K1,
            Part::Roundness => vk::K2,
            Part::Thickness => vk::K3,
            Part::Size => vk::E,
            _ => vk::R,
        }
    }
}

/// Which side of a point curvature and roundness are changed on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Both,
    Before,
    After,
}

/// What a change of size keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    #[default]
    Both,
    X,
    Y,
}

/// How a value is changed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Way {
    pub side: Side,
    pub axis: Axis,
    /// Around the active point, not around the middle.
    pub active: bool,
}

/// A change from a panel that is still under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Changing {
    Part(Part, f64),
    Color { fill: bool },
}

/// One of the two colors of the selected objects.
#[derive(Clone, Debug, PartialEq)]
pub struct Tint {
    pub fill: bool,
    /// It shifts the colors of a picture.
    pub picture: bool,
    pub hsva: [f64; 4],
    /// The largest that each of the four can be.
    pub most: [f64; 4],
    /// Which of them the selected objects don't agree on.
    pub mixed: [bool; 4],
}

/// Something that is on or off for an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Proportions,
    Place,
    Size,
    Turn,
    Sticky,
    Parent,
    Selectable,
}

impl Editor {
    /// What the active point has (else the first one that is selected), and whether others have something else.
    pub fn value(&self, part: Part) -> Option<(f64, bool)> {
        let first = self.active.filter(|a| self.sel_set.contains(a)).or(self.sel.first().copied())?;
        if let Some(Changing::Part(p, v)) = self.changing
            && p == part
            && matches!(p, Part::Size | Part::Turn | Part::Simplify)
        {
            return Some((v, false));
        }
        let of = |id: Id| match part {
            Part::Curvature => self.point(id).map(|p| p.curvature),
            Part::Roundness => Some(self.round_fraction(id)),
            Part::Thickness => self.point(id).map(|p| p.thickness),
            Part::Size => Some(1.0),
            _ => Some(0.0),
        };
        let now = of(first)?;
        Some((now, self.sel.iter().filter_map(|i| of(*i)).any(|v| (v - now).abs() > 1e-6)))
    }

    /// The corners that are selected are even: both sides alike.
    pub fn is_even(&self) -> bool {
        !self.sel.is_empty() && self.sel.iter().all(|i| self.point(*i).is_some_and(|p| p.even))
    }

    /// Sets a value of the selected points. It may be called many times while a slider is dragged: all of it is one step,
    /// which `settle` ends.
    pub fn put(&mut self, part: Part, to: f64, way: Way) {
        if self.busy() || self.sel.is_empty() {
            return;
        }
        let was = match self.changing {
            Some(Changing::Part(p, v)) if p == part => v,
            _ => {
                self.settle();
                let v = self.value(part).map_or(0.0, |v| v.0);
                self.begin_edit();
                v
            }
        };
        self.changing = Some(Changing::Part(part, to));
        let (now, ids) = (self.now, self.sel.clone());
        let step = to - was;
        match (part, way.side) {
            (Part::Curvature, Side::Both) => {
                for id in &ids {
                    if let Some(p) = self.point_mut(*id) {
                        p.set_curvature(to);
                    }
                }
            }
            (Part::Curvature, s) => {
                let notches = step / self.cfg.curvature_step;
                ids.iter().for_each(|id| self.curv_one_side(*id, if s == Side::Before { 0 } else { 1 }, notches));
            }
            (Part::Roundness, Side::Both) => ids.iter().for_each(|id| self.set_round_fraction(*id, to)),
            (Part::Roundness, s) => {
                let i = if s == Side::Before { 0 } else { 1 };
                for id in &ids {
                    let Some((oi, pi)) = self.doc.locate(*id) else { continue };
                    let o = &mut self.doc.objects[oi];
                    let r = geom::reach_of(&o.gpts(), o.is_closed_shape(), pi, to.clamp(0.0, 1.0));
                    let mut round = o.points[pi].round;
                    round[i] = r[i];
                    o.points[pi].even = false;
                    o.points[pi].set_round(round);
                }
            }
            (Part::Thickness, _) => {
                for id in &ids {
                    if let Some(p) = self.point_mut(*id) {
                        p.thickness = to.max(0.1);
                    }
                }
            }
            (Part::Size | Part::Turn, _) => {
                let Some(before) = self.snap.clone() else { return };
                let at: HashMap<Id, V> = before.iter().flat_map(|o| &o.points).map(|p| (p.id, p.p())).collect();
                let pts: Vec<V> = ids.iter().filter_map(|i| at.get(i).copied()).collect();
                let middle = pts.iter().fold(v(0.0, 0.0), |a, p| a + *p) * (1.0 / pts.len().max(1) as f64);
                let c = if way.active { self.active.and_then(|a| at.get(&a).copied()).unwrap_or(middle) } else { middle };
                let axis = match way.axis {
                    Axis::Both => None,
                    Axis::X => Some(0),
                    Axis::Y => Some(1),
                };
                for id in &ids {
                    let Some(p0) = at.get(id).copied() else { continue };
                    let q = if part == Part::Turn { (p0 - c).rotate(to.to_radians()) } else { axis_scaled(p0 - c, to, axis) };
                    if let Some(p) = self.point_mut(*id) {
                        p.set(c + q);
                    }
                }
            }
            (Part::Simplify, _) => {
                let Some(mut o) = self.active.and_then(|a| self.owner(a)).or(self.owner(ids[0])).and_then(|id| self.snap.as_ref()?.iter().find(|o| o.id == id).cloned()) else { return };
                let mut n = 0;
                while n < to.round() as usize {
                    let Some((_, out)) = model::least_useful(&o, now) else { break };
                    o = out;
                    n += 1;
                }
                if let Some(k) = self.doc.index(o.id) {
                    self.doc.objects[k] = o;
                }
            }
        }
        for id in &ids {
            if let Some(p) = self.point_mut(*id) {
                p.modified = now;
            }
        }
        self.redo_all(&ids);
    }

    /// How many points the active object could do without.
    pub fn spare_points(&self) -> usize {
        self.active.and_then(|a| self.owner(a)).and_then(|o| self.doc.get(o)).map_or(0, |o| o.points.len().saturating_sub(if o.is_closed_shape() { 3 } else { 2 }))
    }

    /// Everything that hangs on the points of these objects is worked out again.
    fn redo_all(&mut self, ids: &[Id]) {
        self.fix_pictures();
        self.follow_parents();
        self.scale_rounds();
        let mut objs = self.owners_of(ids);
        objs.extend(self.followers.iter().copied());
        let now = self.now;
        for id in objs {
            if let Some(o) = self.doc.get_mut(id) {
                o.modified = now;
            }
            self.touched(id);
        }
        self.base_changed();
        self.dirty = true;
    }

    /// A change that a panel made is done: it becomes a step.
    pub fn settle(&mut self) {
        let Some(c) = self.changing.take() else { return };
        let objs = self.selected_objects();
        let names = self.names(&objs);
        let (action, note) = match c {
            Changing::Part(p, _) => (p.word(), format!("changed the {} of {names}", if p == Part::Simplify { "number of points" } else { p.word() })),
            Changing::Color { fill } => ("colour", format!("{} {names}", if fill { "filled" } else { "coloured" })),
        };
        self.commit(action, note, Vec::new());
        self.fix_selection();
    }

    /// Whether a panel is changing something right now.
    pub fn is_changing(&self) -> bool {
        self.changing.is_some()
    }

    /// The colors of what is selected: the line, and the inside of what is closed; or the shift of a picture.
    pub fn tints(&self) -> Vec<Tint> {
        let first = self.active.and_then(|a| self.owner(a));
        let mut l: Vec<&Object> = self.selected_objects().iter().filter_map(|i| self.doc.get(*i)).collect();
        l.sort_by_key(|o| Some(o.id) != first);
        let one = |fill: bool, picture: bool, l: Vec<[f64; 4]>, most: [f64; 4]| {
            let c = *l.first()?;
            Some(Tint { fill, picture, hsva: c, most, mixed: std::array::from_fn(|i| l.iter().any(|x| (x[i] - c[i]).abs() > 1e-6)) })
        };
        if l.first().is_some_and(|o| o.picture.is_some()) {
            let p = l.iter().filter_map(|o| o.picture.as_ref()).map(|p| [p.hsv[0], p.hsv[1], p.hsv[2], p.opacity]).collect();
            return one(false, true, p, [1.0, 2.0, 2.0, 100.0]).into_iter().collect();
        }
        let plain: Vec<&&Object> = l.iter().filter(|o| o.picture.is_none()).collect();
        let line = one(false, false, plain.iter().map(|o| o.color).collect(), HSVA_MAX);
        let inside = one(true, false, plain.iter().filter(|o| o.is_closed_shape()).map(|o| o.fill.unwrap_or([o.color[0], o.color[1], o.color[2], 0.0])).collect(), HSVA_MAX);
        line.into_iter().chain(inside).collect()
    }

    /// Colors what is selected. What is `kept` stays in each object as it is there. `settle` ends it.
    pub fn put_color(&mut self, t: &Tint, c: [f64; 4], kept: [bool; 4]) {
        if self.busy() || self.sel.is_empty() {
            return;
        }
        let what = Changing::Color { fill: t.fill };
        if self.changing != Some(what) {
            self.settle();
            self.begin_edit();
            self.changing = Some(what);
        }
        let with = |was: [f64; 4]| std::array::from_fn(|i| if kept[i] { was[i] } else { c[i].clamp(0.0, t.most[i]) });
        let now = self.now;
        for id in self.selected_objects() {
            let Some(o) = self.doc.get_mut(id) else { continue };
            if let Some(p) = &mut o.picture {
                if !t.picture {
                    continue;
                }
                let n: [f64; 4] = with([p.hsv[0], p.hsv[1], p.hsv[2], p.opacity]);
                (p.hsv, p.opacity) = ([n[0], n[1], n[2]], n[3]);
            } else if t.fill {
                if !o.is_closed_shape() {
                    continue;
                }
                // From see-through, a color shows at once.
                let mut n = with(o.fill.unwrap_or([o.color[0], o.color[1], o.color[2], 0.0]));
                if o.fill.is_none() && n[3] == 0.0 && !kept[3] && c[3] == 0.0 && c[..3] != t.hsva[..3] {
                    n[3] = 100.0;
                }
                o.fill = (n[3] > 0.0).then_some(n);
            } else {
                o.color = with(o.color);
            }
            o.modified = now;
            self.touched(id);
        }
        self.base_changed();
        self.dirty = true;
    }

    /// The color that new objects of the same kind get, for what is selected.
    pub fn default_color(&mut self, fill: bool) {
        self.settle();
        self.edit(|e| {
            let objs = e.selected_objects();
            for id in &objs {
                let st = e.doc.get(*id).map(|o| e.defaults_of(Group::of(o)))?;
                let o = e.doc.get_mut(*id)?;
                if let Some(p) = &mut o.picture {
                    (p.hsv, p.opacity) = ([0.5, 1.0, 1.0], 100.0);
                } else if fill && o.is_closed_shape() {
                    o.fill = st.fill.filter(|f| f[3] > 0.0);
                } else if !fill {
                    o.color = st.color.unwrap_or(DEFAULT_COLOR);
                }
            }
            Some(("colour".into(), format!("gave {} the default color", e.names(&objs))))
        });
    }

    /// The object of the active point (else of the first one that is selected).
    pub fn active_object(&self) -> Option<&Object> {
        self.active.or(self.sel.first().copied()).and_then(|a| self.owner(a)).and_then(|o| self.doc.get(o))
    }

    pub fn flag(&self, f: Flag) -> Option<bool> {
        let o = self.active_object()?;
        let p = o.picture.as_ref();
        Some(match f {
            Flag::Proportions => p.map_or(o.lock_aspect, |p| p.lock_aspect),
            Flag::Sticky => o.sticky,
            Flag::Parent => p.map_or(o.parent_here, |p| p.parent_here),
            Flag::Place => p?.lock_position,
            Flag::Size => p?.lock_scale,
            Flag::Turn => p?.lock_rotation,
            Flag::Selectable => p?.selectable,
        })
    }

    pub fn set_flag(&mut self, f: Flag, on: bool) {
        let Some(id) = self.active_object().map(|o| o.id) else { return };
        self.edit(|e| {
            let now = e.now;
            let o = e.doc.get_mut(id)?;
            o.modified = now;
            let name = o.name.clone();
            match (f, &mut o.picture) {
                (Flag::Sticky, _) => o.sticky = on,
                (Flag::Proportions, Some(p)) => p.lock_aspect = on,
                (Flag::Proportions, None) => o.lock_aspect = on,
                (Flag::Parent, Some(p)) => p.parent_here = on,
                (Flag::Parent, None) => o.parent_here = on,
                (Flag::Place, Some(p)) => p.lock_position = on,
                (Flag::Size, Some(p)) => p.lock_scale = on,
                (Flag::Turn, Some(p)) => p.lock_rotation = on,
                (Flag::Selectable, Some(p)) => p.selectable = on,
                _ => return None,
            }
            Some(("object".into(), format!("changed a setting of {name}")))
        });
    }

    pub fn rename(&mut self, id: Id, name: &str) {
        let name = name.trim().to_string();
        self.edit(|e| {
            let o = e.doc.get_mut(id)?;
            if name.is_empty() || o.name == name {
                return None;
            }
            let was = std::mem::replace(&mut o.name, name.clone());
            o.renamed = true;
            Some(("renamed".into(), format!("renamed {was} {name}")))
        });
        self.draw_version += 1;
    }

    pub fn put_picture_mode(&mut self, m: PicMode) {
        if let Some(id) = self.active_object().filter(|o| o.picture.is_some()).map(|o| o.id) {
            self.set_pic_mode(id, m);
        }
    }

    /// All points of an object, and nothing else (`add`: too).
    pub fn choose(&mut self, id: Id, add: bool) {
        let Some(o) = self.doc.get(id) else { return };
        let pts: Vec<Id> = o.points.iter().map(|p| p.id).filter(|p| !self.hidden.contains(p)).collect();
        if add {
            let last = pts.last().copied();
            pts.iter().for_each(|p| self.select_add(*p, Some(*p) == last));
        } else {
            self.select_only(&pts, pts.last().copied());
        }
        self.dirty = true;
    }

    /// An object goes to another place in the stack (0: under all), and under another parent.
    pub fn restack(&mut self, id: Id, to: usize, parent: Option<Option<Id>>) {
        self.edit(|e| {
            let from = e.doc.index(id)?;
            let mut o = e.doc.objects.remove(from);
            if let Some(p) = parent
                && p != Some(id)
                && p.is_none_or(|p| !e.ancestors(p).contains(&id))
            {
                o.parent = p;
            }
            let name = o.name.clone();
            let to = to.min(e.doc.objects.len());
            e.doc.objects.insert(to, o);
            Some(("layer".into(), format!("moved {name} to another layer")))
        });
    }

    pub fn remove(&mut self, id: Id) {
        self.context_action('x', Some(id), None, self.cursor);
    }

    /// Takes away the points that are selected, whatever the pointer is on.
    fn take_away(&mut self, mode: DelMode) {
        if self.sel.is_empty() {
            return self.toast("Select points first", 1200);
        }
        self.begin_edit();
        let pts: HashSet<Id> = if mode == DelMode::Segments { HashSet::new() } else { self.sel.iter().copied().collect() };
        let mut edges = HashSet::new();
        if mode == DelMode::Segments {
            // The segments between points that are both selected.
            for o in &self.doc.objects {
                for e in 0..o.edge_count() {
                    let (a, b) = o.edge_ends(e);
                    if self.sel_set.contains(&o.points[a].id) && self.sel_set.contains(&o.points[b].id) {
                        edges.insert((o.id, e));
                    }
                }
            }
        }
        self.gesture = Gesture::Delete { main: Main::Key(vk::DELETE), mode, pts, edges, last: self.cursor };
        self.apply_delete();
        self.finish_gesture();
    }

    /// Whether the circle that acts on what it goes over is on, and its size.
    pub fn circle(&self) -> Option<f64> {
        self.batch.map(|r| r / self.scale)
    }

    pub fn set_circle(&mut self, r: Option<f64>) {
        self.batch = r.map(|r| r.clamp(4.0, 600.0) * self.scale);
        self.dirty = true;
    }

    /// How many corners the square or rectangle has that is being drawn.
    pub fn sides(&self) -> Option<usize> {
        if let Gesture::Rect { sides, .. } = &self.gesture { Some(*sides) } else { None }
    }

    pub fn set_sides(&mut self, n: usize) {
        if let Gesture::Rect { sides, .. } = &mut self.gesture {
            *sides = n.clamp(3, 12);
            let c = self.cursor;
            self.gesture_move(c);
            self.dirty = true;
        }
    }

    /// What the wheel changes while something is being drawn or dragged. None: what it does by itself.
    pub fn wheel_does(&self) -> Option<WheelMode> {
        self.wheel_mode
    }

    /// What is under way ends (`keep`), or is given up.
    pub fn end(&mut self, keep: bool) {
        if !self.busy() {
            return;
        }
        if keep { self.finish_gesture() } else { self.escape() }
        self.sync_relative();
    }

    /// Does what a button or a command of an app says. False: there is no such thing.
    pub fn act(&mut self, name: &str) -> bool {
        self.settle();
        let p = self.cursor;
        if self.busy() && !matches!(name, "points-shown") {
            // A button ends what is being drawn.
            self.end(true);
        }
        let on_points = |e: &mut Editor, key: char| {
            let pts = e.sel.clone();
            match (pts.first().copied(), e.active) {
                (Some(first), a) => e.points_action(key, pts, a.unwrap_or(first)),
                _ => e.toast("Select points first", 1200),
            }
        };
        match name {
            "select-all" => self.select_all(),
            "select-none" => self.deselect_all(),
            "select-one" => if let Some(a) = self.active { self.select_only(&[a], Some(a)) },
            "select-nearest" => self.select_nearest_object(p),
            "select-active" => self.deselect_other_objects(),
            "select-whole" => self.select_whole_objects(),
            "select-swap" => self.invert_selection(),
            "select-fewer" => self.shrink_selection(),
            "select-more" => self.grow_selection(),
            "hide-points" => self.hide_points(),
            "undo" => self.undo(),
            "redo" => self.redo(),
            "copy" => if self.copy() { self.effects.push(Effect::Copied) },
            "paste" => self.effects.push(Effect::Paste),
            "paste-here" => self.paste_at(true),
            "delete" => self.take_away(DelMode::Points),
            "delete-segment" => self.take_away(DelMode::Segments),
            "dissolve" => self.take_away(DelMode::Dissolve),
            "close" => self.close_or_join(false),
            "arrow" => self.toggle_arrow(),
            "layer-up" => self.layer(true),
            "layer-down" => self.layer(false),
            "parent" => self.parent_to_active(),
            "unparent" => self.cut_links(),
            "rename" => self.open_rename(false),
            "comment" => self.open_comment(),
            "handles" => {
                self.show_handles = !self.show_handles;
                self.handles_toggled();
            }
            "handles-align" => on_points(self, 'h'),
            "handles-auto" => on_points(self, 'u'),
            "sharp" => on_points(self, 'k'),
            "smooth" => on_points(self, 'm'),
            "no-roundness" => on_points(self, 'o'),
            "even" => on_points(self, if self.is_even() { 'r' } else { 'e' }),
            "as-two" => {
                let l: Vec<Id> = self.sel.iter().copied().filter(|i| self.point(*i).is_some_and(|q| q.round != [0.0, 0.0])).collect();
                if l.is_empty() {
                    self.toast("Only a rounded corner can become two points", 1400);
                }
                l.into_iter().for_each(|i| self.bake_under(i, None));
            }
            "copy-curvature" | "copy-roundness" | "copy-thickness" => self.copy_from_active(&name[5..]),
            "copy-color" => self.copy_from_active("colour"),
            "born-curvature" => self.reset_to_born(Part::Curvature.key()),
            "born-roundness" => self.reset_to_born(Part::Roundness.key()),
            "born-thickness" => self.reset_to_born(Part::Thickness.key()),
            "born-size" => self.reset_to_born(Part::Size.key()),
            "born-turn" => self.reset_to_born(Part::Turn.key()),
            "names" => self.toggle_names(),
            "comments" => self.toggle_comments(),
            "links" => {
                self.parent_lines = !self.parent_lines;
                self.edit_changed();
            }
            "points-shown" => self.toggle_draw_points(),
            "tips" => {
                self.tips = !self.tips;
                self.dirty = true;
            }
            "magnifier" => self.toggle_magnifier(),
            "circle" => {
                let on = self.batch.is_none();
                self.batch = on.then(|| self.sz(self.cfg.batch_radius));
                self.dirty = true;
            }
            "delete-comments" => if let Some(id) = self.active_object().map(|o| o.id) { self.context_action('y', Some(id), None, p) },
            "fit" => if let Some(id) = self.active_object().filter(|o| o.picture.is_some()).map(|o| o.id) { self.fit_picture(id) },
            "copy-image" => if let Some(id) = self.active_object().filter(|o| o.picture.is_some()).map(|o| o.id) { self.effects.push(Effect::CopyPicture(id)) },
            "default-kind" => self.set_default_from_active(false),
            "default-all" => self.set_default_from_active(true),
            "copy-pixel" => self.effects.push(Effect::CopyColor),
            _ => {
                // mirror-<x|y>-<middle|active|pointer>, mirror-…-copy; align-<0 to 9>
                if let Some(n) = name.strip_prefix("align-").and_then(|n| n.parse::<usize>().ok()).filter(|n| *n < 10) {
                    self.align(n);
                    return true;
                }
                let Some(m) = name.strip_prefix("mirror-") else { return false };
                let mut l = m.split('-');
                let (x, around) = (l.next() == Some("x"), l.next().unwrap_or("middle"));
                let was = std::mem::replace(&mut self.mirror_dup, l.next() == Some("copy"));
                let pts: Vec<V> = self.sel.iter().filter_map(|i| self.point(*i)).map(|p| p.p()).collect();
                let c = match around {
                    "active" => self.active.and_then(|a| self.point(a)).map_or(p, |a| a.p()),
                    "pointer" => p,
                    _ => {
                        let b = pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
                        v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
                    }
                };
                self.mirror(x, c);
                self.mirror_dup = was;
            }
        }
        true
    }

    /// A key is pressed and let go.
    pub fn tap(&mut self, held: &[u16], k: u16) {
        for h in held {
            self.input(Input::Key { vk: *h, down: true });
        }
        self.input(Input::Key { vk: k, down: true });
        self.input(Input::Key { vk: k, down: false });
        for h in held.iter().rev() {
            self.input(Input::Key { vk: *h, down: false });
        }
    }

    pub fn is_held(&self, k: u16) -> bool {
        self.held.contains(&k)
    }
}

impl Editor {
    /// Which kind of object a rule for new ones is about: that of the active one, else all.
    pub fn rule_for(&self) -> Option<Group> {
        self.active_object().map(Group::of).filter(|g| *g != Group::Point)
    }

    /// Whether new objects start as the one before of their kind.
    pub fn copies_kind(&self) -> bool {
        self.rule_for().map_or_else(|| Group::ALL.iter().all(|g| self.defaults.copies_kind(*g)), |g| self.defaults.copies_kind(g))
    }

    pub fn set_copies_kind(&mut self, on: bool) {
        match self.rule_for() {
            Some(g) => self.defaults.set_copies_kind(g, on),
            None => Group::ALL.iter().for_each(|g| self.defaults.set_copies_kind(*g, on)),
        }
    }

    /// The rules for new objects are as they came.
    pub fn first_defaults(&mut self) {
        let c = &self.cfg;
        self.defaults = Defaults { lmouse: self.defaults.lmouse, ..Defaults::factory(c.thickness, c.arrow_thickness, c.free_thickness, c.free_end_thickness, c.rect_curvature) };
        self.dirty = true;
    }

    /// The color that the next object of a kind gets.
    pub fn next_color(&self, g: Group) -> [f64; 4] {
        let id = self.doc.ids.next_object;
        self.new_color_of(&self.settings_for(g, id), id)
    }

    /// How long the curve is from the active point to the farthest one that is selected in the same object.
    pub fn length_now(&mut self) -> Option<f64> {
        self.selected_length()
    }
}

impl Editor {
    /// Asks for a new name of the drawdoo.
    pub fn rename_drawdoo(&mut self) {
        self.open_rename(true);
    }

    /// Asks for a new name of the space.
    pub fn rename_space(&mut self) {
        self.open_rename_idek();
    }

    /// The pointer is on a point.
    pub fn hovers(&self) -> bool {
        self.hover_pt.is_some()
    }
}
