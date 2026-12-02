//! A drawdoo file: objects in layer order (bottom first), each an ordered
//! list of points plus a "closed" flag. Splitting, joining and inserting are
//! list operations; the connections between points follow from the order.

use crate::geom::{self, GPt, Handles, V, v};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type Id = u64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    pub thickness: f64,
    pub curvature: f64,
    pub created: i64,
    pub modified: i64,
    /// Even roundness (key 2 tapped): both sides of the rounded corner reach alike (`geom::GPt::even`).
    /// Free when false: each side its own reach.
    #[serde(rename = "even_corners", default, skip_serializing_if = "is_false")]
    pub even: bool,
    /// Pinned handles, relative to the automatic ones (`geom::Handles`); None: automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handles: Option<Handles>,
    /// Roundness: how far the rounded corner reaches back along the incoming side and on along the
    /// outgoing one, in pixels; [0, 0]: not rounded.
    #[serde(default, skip_serializing_if = "no_round")]
    pub round: [f64; 2],
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn no_round(r: &[f64; 2]) -> bool {
    r[0] <= 0.0 && r[1] <= 0.0
}

impl Point {
    /// A new point, automatic and not rounded.
    pub fn at(id: Id, p: V, thickness: f64, curvature: f64, now: i64) -> Point {
        Point { id, x: p.x, y: p.y, thickness, curvature, created: now, modified: now, even: false, handles: None, round: [0.0; 2] }
    }
    /// The point's settings from the geometry's (`gp`): place, thickness, curvature, corners, handles, roundness.
    pub fn take(&mut self, gp: &GPt) {
        self.x = gp.p.x;
        self.y = gp.p.y;
        self.thickness = gp.thick;
        self.curvature = gp.curv;
        self.even = gp.even;
        self.handles = gp.handles;
        self.round = gp.round;
    }
    pub fn gpt(&self) -> GPt {
        GPt { p: self.p(), thick: self.thickness, curv: self.curvature, even: self.even, handles: self.handles, round: self.round }
    }
    pub fn p(&self) -> V {
        v(self.x, self.y)
    }
    pub fn set(&mut self, p: V) {
        self.x = p.x;
        self.y = p.y;
    }
    /// The curvature set by the user: a point is curved or rounded, never both, so its roundness goes, and
    /// its handles become automatic again (set by hand they would hide the change). See `snap_curvature`.
    pub fn set_curvature(&mut self, c: f64) {
        self.curvature = snap_curvature(c);
        self.round = [0.0; 2];
        self.handles = None;
    }
    /// The curvature moved by `d` (a wheel notch, a bar's step): it stops at 0 on its way across (see
    /// `step_curvature`), then as `set_curvature`.
    pub fn step_curvature(&mut self, d: f64) {
        let c = step_curvature(self.curvature, d);
        self.set_curvature(c);
    }
    /// The roundness set by the user (reaches back along the incoming side and on along the outgoing
    /// one): when it changes, the curvature goes to 0 (a corner rounds only when sharp) and the handles
    /// become automatic again.
    pub fn set_round(&mut self, r: [f64; 2]) {
        let r = [r[0].max(0.0), r[1].max(0.0)];
        if r != self.round {
            self.round = r;
            self.curvature = 0.0;
            self.handles = None;
        }
    }
}

/// A curvature as stored: within [-1, 1], with what is left of a wheel's many small steps near 0 made 0
/// (shown as 0.00, it must be a sharp corner, or a roundness would not show).
pub fn snap_curvature(c: f64) -> f64 {
    let c = c.clamp(-1.0, 1.0);
    if c.abs() < 0.005 { 0.0 } else { (c * 1e6).round() / 1e6 }
}

/// A curvature moved by `d`: crossing 0 (or landing near it) it stops at 0 first, so a sharp corner is
/// always one of the steps.
pub fn step_curvature(c: f64, d: f64) -> f64 {
    let n = c + d;
    if (c > 0.0 && n < 0.0) || (c < 0.0 && n > 0.0) {
        return 0.0;
    }
    snap_curvature(n)
}

/// What an object was when it was made: the first part of its automatic name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Point,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Square,
    Circle,
    Free,
    Shape,
    /// A picture (P, CapsLock+P): a rectangle filled with an image file of the idex.
    Picture,
    /// D or S with V and the wheel: 3, 5, 6 points, or more.
    Triangle,
    Pentagon,
    Hexagon,
    Polygon,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Point => "point",
            Kind::Line => "line",
            Kind::Arrow => "arrow",
            Kind::Rectangle => "rectangle",
            Kind::Ellipse => "ellipse",
            Kind::Square => "square",
            Kind::Circle => "circle",
            Kind::Free => "free",
            Kind::Shape => "shape",
            Kind::Picture => "picture",
            Kind::Triangle => "triangle",
            Kind::Pentagon => "pentagon",
            Kind::Hexagon => "hexagon",
            Kind::Polygon => "polygon",
        }
    }
}

/// The plan's DEFAULT colour: white, opaque (hue 0-360, saturation, value and
/// alpha 0-100).
pub const DEFAULT_COLOR: [f64; 4] = [0.0, 0.0, 100.0, 100.0];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: Id,
    pub name: String,
    /// Named by the user (n), not automatically.
    #[serde(default)]
    pub renamed: bool,
    pub kind: Kind,
    pub closed: bool,
    pub arrow: bool,
    /// Hue 0-360, saturation, value, alpha 0-100.
    pub color: [f64; 4],
    /// The colour inside a closed shape (HSVA, like `color`), drawn under its
    /// stroke; None: nothing (see-through). Set in the colour panel's second column.
    #[serde(default)]
    pub fill: Option<[f64; 4]>,
    pub created: i64,
    pub modified: i64,
    pub points: Vec<Point>,
    /// The object this one is parented to (T): it moves, turns and scales with it, centre to centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// A picture's image and its settings (pictures only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// As it was made (LAlt and a quick 1, 2, 3, 4, E or R put that setting back).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<Box<Born>>,
    /// Comments (Space+C), oldest first; shown below the object (Tab+C).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<String>,
}

/// An object as it was made: its colours and points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Born {
    pub color: [f64; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<[f64; 4]>,
    pub points: Vec<Point>,
}

fn yes() -> bool {
    true
}
fn neutral_hsv() -> [f64; 3] {
    [0.5, 1.0, 1.0]
}
fn hundred() -> f64 {
    100.0
}

/// A picture object's image and settings. Its four points are the corners of its rectangle, in order
/// from the image's top left, clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// The image file, relative to the idex's folder.
    pub file: String,
    /// The image's size in pixels.
    pub w: u32,
    pub h: u32,
    /// Padlocks (RButton menu): the aspect ratio, the size, the place and the turn cannot change.
    #[serde(default = "yes")]
    pub lock_aspect: bool,
    #[serde(default)]
    pub lock_scale: bool,
    #[serde(default)]
    pub lock_position: bool,
    #[serde(default = "yes")]
    pub lock_rotation: bool,
    /// New objects drawn are parented to it.
    #[serde(default)]
    pub parent_here: bool,
    /// Off: Drawdoo acts as if it were not there (clicks pass it; its points show only within their zone,
    /// where RButton brings its menu back).
    #[serde(default = "yes")]
    pub selectable: bool,
    /// As Blender's Hue/Saturation/Value node: hue 0 to 1 (0.5 unchanged), saturation and value 0 to 2
    /// (1 unchanged).
    #[serde(default = "neutral_hsv")]
    pub hsv: [f64; 3],
    /// 0 to 100.
    #[serde(default = "hundred")]
    pub opacity: f64,
    /// Where it came from: the file it was copied from, or the path or address a copied image came with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// How the image fills the object (RButton menu).
    #[serde(default)]
    pub mode: PicMode,
    /// Mirror and Edge: where the image lies (its top left, its width and its height vectors, on the
    /// screen); it stays there while the points move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<[[f64; 2]; 3]>,
    /// Clip: where each point is on the image (pixels): the image goes with the points (distorted when
    /// they move apart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tex: Vec<[f64; 2]>,
}

/// How a picture's image fills its object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PicMode {
    /// On the points: moving some of them distorts it, all of them moves or scales it (the default).
    #[default]
    Clip,
    /// In place, mirrored round itself: moving points shows more or less of the mirrored tiles.
    Mirror,
    /// In place, its edge pixels repeated round it.
    Edge,
}

impl Picture {
    pub fn new(file: String, w: u32, h: u32) -> Picture {
        Picture { file, w, h, lock_aspect: true, lock_scale: false, lock_position: false, lock_rotation: true, parent_here: false, selectable: true, hsv: neutral_hsv(), opacity: 100.0, source: None, mode: PicMode::Clip, frame: None, tex: Vec::new() }
    }
}

pub fn auto_name(kind: Kind, id: Id) -> String {
    format!("{}-{}", kind.word(), id)
}

impl Object {
    pub fn new(id: Id, kind: Kind, now: i64) -> Object {
        Object { id, name: auto_name(kind, id), renamed: false, kind, closed: false, arrow: kind == Kind::Arrow, color: DEFAULT_COLOR, fill: None, created: now, modified: now, points: Vec::new(), parent: None, picture: None, born: None, comments: Vec::new() }
    }

    /// Closed with at least 3 corners (fewer are drawn as an open object).
    pub fn is_closed_shape(&self) -> bool {
        self.closed && self.points.len() >= 3
    }

    pub fn gpts(&self) -> Vec<GPt> {
        self.points.iter().map(|p| p.gpt()).collect()
    }

    /// How many edges (curves between neighbouring points) it has.
    pub fn edge_count(&self) -> usize {
        let n = self.points.len();
        if self.is_closed_shape() { n } else { n.saturating_sub(1) }
    }

    /// The two points of edge e (by index).
    pub fn edge_ends(&self, e: usize) -> (usize, usize) {
        (e, (e + 1) % self.points.len().max(1))
    }

    /// Whether point i is one of the two ends of an open object (a lone point is both).
    pub fn is_extremity(&self, i: usize) -> bool {
        !self.is_closed_shape() && (i == 0 || i + 1 == self.points.len())
    }

    pub fn index_of(&self, pt: Id) -> Option<usize> {
        self.points.iter().position(|p| p.id == pt)
    }

    /// The neighbours of point i along the object.
    pub fn neighbours(&self, i: usize) -> Vec<usize> {
        let n = self.points.len();
        let mut out = Vec::new();
        if n < 2 {
            return out;
        }
        if self.is_closed_shape() {
            out.push((i + n - 1) % n);
            out.push((i + 1) % n);
        } else {
            if i > 0 {
                out.push(i - 1);
            }
            if i + 1 < n {
                out.push(i + 1);
            }
        }
        out.dedup();
        out
    }

    pub fn touch(&mut self, now: i64) {
        self.modified = now;
    }

    /// Left, top, right, bottom of its points.
    pub fn point_bounds(&self) -> [f64; 4] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in &self.points {
            b[0] = b[0].min(p.x);
            b[1] = b[1].min(p.y);
            b[2] = b[2].max(p.x);
            b[3] = b[3].max(p.y);
        }
        b
    }
}

/// The counters that give out ids: object ids are their order of creation in
/// the file (the number in "circle-4"), never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ids {
    pub next_object: Id,
    pub next_point: Id,
}

impl Default for Ids {
    fn default() -> Ids {
        Ids { next_object: 1, next_point: 1 }
    }
}

impl Ids {
    pub fn object(&mut self) -> Id {
        let id = self.next_object;
        self.next_object += 1;
        id
    }
    pub fn point(&mut self) -> Id {
        let id = self.next_point;
        self.next_point += 1;
        id
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Monitor {
    pub rect: [i32; 4],
    pub work: [i32; 4],
    pub scale: f64,
    pub primary: bool,
}

/// What the coordinates of a file mean. `screen`: physical pixels of the
/// whole desktop (Mindoo); later `image`, `video` (Curator) and `canvas`
/// (Ideator).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub kind: String,
    #[serde(default)]
    pub desktop: [i32; 4],
    #[serde(default)]
    pub monitors: Vec<Monitor>,
}

impl Default for Space {
    fn default() -> Space {
        Space { kind: "screen".into(), desktop: [0, 0, 0, 0], monitors: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub format: u32,
    /// drawdoo-##### : one more than the highest ever given.
    pub number: u64,
    pub name: String,
    pub created: i64,
    pub modified: i64,
    pub space: Space,
    pub ids: Ids,
    /// The sequence number of the last operation in its log.
    pub last_seq: u64,
    /// Bottom of the layer stack first.
    pub objects: Vec<Object>,
}

impl Doc {
    pub fn new(number: u64, name: String, now: i64, space: Space) -> Doc {
        Doc { format: 1, number, name, created: now, modified: now, space, ids: Ids::default(), last_seq: 0, objects: Vec::new() }
    }

    pub fn index(&self, id: Id) -> Option<usize> {
        self.objects.iter().position(|o| o.id == id)
    }
    pub fn get(&self, id: Id) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }
    pub fn get_mut(&mut self, id: Id) -> Option<&mut Object> {
        self.objects.iter_mut().find(|o| o.id == id)
    }
    pub fn order(&self) -> Vec<Id> {
        self.objects.iter().map(|o| o.id).collect()
    }

    /// Where a point is: the object's index and the point's index in it.
    pub fn locate(&self, pt: Id) -> Option<(usize, usize)> {
        for (oi, o) in self.objects.iter().enumerate() {
            if let Some(pi) = o.index_of(pt) {
                return Some((oi, pi));
            }
        }
        None
    }

    /// Puts objects back as they were (None: not there) and the layer order.
    pub fn apply(&mut self, objects: &[(Id, Option<Object>)], order: Option<&[Id]>) {
        for (id, o) in objects {
            match (self.index(*id), o) {
                (Some(i), Some(o)) => self.objects[i] = o.clone(),
                (Some(i), None) => {
                    self.objects.remove(i);
                }
                (None, Some(o)) => self.objects.push(o.clone()),
                (None, None) => {}
            }
        }
        if let Some(order) = order {
            let mut sorted = Vec::with_capacity(self.objects.len());
            for id in order {
                if let Some(i) = self.index(*id) {
                    sorted.push(self.objects.remove(i));
                }
            }
            sorted.append(&mut self.objects);
            self.objects = sorted;
        }
    }
}

/// What is left of an object once some of its points and edges are taken
/// away: the runs of edges still there become objects of their own (the
/// longest keeps the object's id and name), and a point left without an edge
/// stays as a lone point when `keep_lone(i)` says so. Every part keeps its
/// curve: its two ends keep the handles they had, and a rounded corner that
/// becomes an end is first made into its arc's two points (an end has no
/// corner to round).
pub fn cut(o: &Object, del_points: &HashSet<usize>, del_edges: &HashSet<usize>, keep_lone: &dyn Fn(usize) -> bool, ids: &mut Ids, now: i64) -> Vec<Object> {
    let n = o.points.len();
    if del_points.is_empty() && del_edges.is_empty() {
        return vec![o.clone()];
    }
    let closed = o.is_closed_shape();
    let edges = o.edge_count();
    let del_pts: HashSet<Id> = del_points.iter().filter_map(|&i| o.points.get(i).map(|p| p.id)).collect();
    let mut del_e: HashSet<(Id, Id)> = del_edges.iter().filter(|&&e| e < edges).map(|&e| (o.points[e].id, o.points[(e + 1) % n].id)).collect();
    // The points whose edges go (some of them): their rounded corners are made real first.
    let gone = |e: Option<usize>| e.is_some_and(|e| e < edges && (del_edges.contains(&e) || del_points.contains(&e) || del_points.contains(&((e + 1) % n))));
    let to_bake: Vec<Id> = (0..n)
        .filter(|&i| !del_points.contains(&i) && (o.points[i].round[0] > 0.0 || o.points[i].round[1] > 0.0))
        .filter(|&i| {
            let before = if closed { Some((i + n - 1) % n) } else { i.checked_sub(1) };
            let after = if closed || i + 1 < n { Some(i) } else { None };
            gone(before) || gone(after)
        })
        .map(|i| o.points[i].id)
        .collect();
    let mut g = o.gpts();
    let mut pid: Vec<Id> = o.points.iter().map(|p| p.id).collect();
    let mut born: HashMap<Id, i64> = o.points.iter().map(|p| (p.id, p.created)).collect();
    for id in to_bake {
        let Some(i) = pid.iter().position(|x| *x == id) else { continue };
        let m = pid.len();
        let (before, after) = (pid[(i + m - 1) % m], pid[(i + 1) % m]);
        if let Some((b, si)) = geom::bake(&g, closed, i) {
            g = b;
            let (s_id, e_id) = (ids.point(), ids.point());
            born.insert(s_id, now);
            born.insert(e_id, now);
            pid.remove(i);
            pid.insert(si, e_id);
            pid.insert(si, s_id);
            if del_e.remove(&(before, id)) {
                del_e.insert((before, s_id));
            }
            if del_e.remove(&(id, after)) {
                del_e.insert((e_id, after));
            }
        }
    }
    let n = pid.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    let dp: HashSet<usize> = (0..n).filter(|&i| del_pts.contains(&pid[i])).collect();
    let de: HashSet<usize> = (0..edges).filter(|&e| del_e.contains(&(pid[e], pid[(e + 1) % n]))).collect();
    let mut runs_idx: Vec<Vec<usize>> = Vec::new();
    let mut lone: Vec<usize> = Vec::new();
    let alive: Vec<bool> = (0..edges).map(|e| !de.contains(&e) && !dp.contains(&e) && !dp.contains(&((e + 1) % n))).collect();
    if closed {
        if alive.iter().all(|a| *a) {
            return vec![o.clone()];
        }
        let start = (0..n).find(|&e| !alive[e]).unwrap_or(0);
        let mut e = (start + 1) % n;
        let mut seen = 0;
        while seen < n {
            if alive[e] {
                let k = e;
                let mut m = e;
                while alive[(m + 1) % n] && (m + 1) % n != start {
                    m = (m + 1) % n;
                    seen += 1;
                }
                let mut idx = Vec::new();
                let mut i = k;
                loop {
                    idx.push(i);
                    if i == (m + 1) % n {
                        break;
                    }
                    i = (i + 1) % n;
                }
                runs_idx.push(idx);
                e = (m + 1) % n;
            } else {
                e = (e + 1) % n;
            }
            seen += 1;
        }
        for i in 0..n {
            if !dp.contains(&i) && !alive[(i + n - 1) % n] && !alive[i] && o_index(o, pid[i]).is_some_and(|oi| keep_lone(oi)) {
                lone.push(i);
            }
        }
    } else {
        let mut e = 0;
        while e < edges {
            if alive[e] {
                let k = e;
                while e + 1 < edges && alive[e + 1] {
                    e += 1;
                }
                runs_idx.push((k..=e + 1).collect());
            }
            e += 1;
        }
        for i in 0..n {
            let left = i > 0 && alive[i - 1];
            let right = i < edges && alive[i];
            if !dp.contains(&i) && !left && !right && o_index(o, pid[i]).is_some_and(|oi| keep_lone(oi)) {
                lone.push(i);
            }
        }
    }
    let to_points = |idx: &[usize], gs: &[GPt]| -> Vec<Point> {
        idx.iter()
            .zip(gs)
            .map(|(&i, gp)| {
                let mut p = Point::at(pid[i], gp.p, gp.thick, gp.curv, born.get(&pid[i]).copied().unwrap_or(now));
                p.take(gp);
                p.modified = now;
                p
            })
            .collect()
    };
    let parts: Vec<Vec<Point>> = runs_idx.iter().map(|idx| to_points(idx, &geom::run_keeping(&g, closed, idx))).collect();
    let mut out: Vec<Object> = Vec::new();
    // The longest part keeps the object's identity.
    let keep = parts.iter().enumerate().max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(&a.0))).map(|(i, _)| i);
    let mut all: Vec<(bool, Vec<Point>)> = parts.into_iter().enumerate().map(|(i, p)| (Some(i) == keep, p)).collect();
    all.extend(lone.into_iter().map(|i| {
        let mut gp = g[i];
        gp.handles = None;
        gp.round = [0.0; 2];
        (false, to_points(&[i], &[gp]))
    }));
    if keep.is_none() {
        if let Some(first) = all.first_mut() {
            first.0 = true;
        }
    }
    for (is_main, pts) in all {
        let mut part = o.clone();
        part.closed = false;
        part.points = pts;
        part.modified = now;
        if !is_main {
            part.id = ids.object();
            part.created = now;
            if part.renamed {
                part.name = format!("{} ({})", o.name, part.id);
            } else {
                part.name = auto_name(o.kind, part.id);
            }
        }
        // Only the part that still ends where the arrow's head was keeps the head.
        if part.arrow {
            let head = o.points.last().map(|p| p.id);
            part.arrow = part.points.len() >= 2 && part.points.last().map(|p| p.id) == head;
        }
        out.push(part);
    }
    out
}

/// Where point `id` is in `o` (its index).
fn o_index(o: &Object, id: Id) -> Option<usize> {
    o.index_of(id)
}

/// Two open objects made one: a's end `a_at_start` (its first point, or its
/// last) joined by a new edge to b's end `b_at_start`. The result keeps a's
/// identity; its points run from a's other end to b's other end.
pub fn join(a: &Object, a_at_start: bool, b: &Object, b_at_start: bool, now: i64) -> Object {
    let mut pa = a.points.clone();
    if a_at_start {
        pa.reverse();
    }
    let mut pb = b.points.clone();
    if !b_at_start {
        pb.reverse();
    }
    let mut out = a.clone();
    // The joined ends keep the handles they had (their old segments stay as they were); their new handles,
    // on the joining segment, in line with them.
    let (ha, hb) = (geom::handle_points(&a.gpts(), false), geom::handle_points(&b.gpts(), false));
    let a_old = if a_at_start { ha.first().map(|h| h.1) } else { ha.last().map(|h| h.0) };
    let b_old = if b_at_start { hb.first().map(|h| h.1) } else { hb.last().map(|h| h.0) };
    let ja = pa.len().saturating_sub(1);
    pa.extend(pb);
    let mut g: Vec<GPt> = pa.iter().map(|p| p.gpt()).collect();
    if let (Some(ah), Some(bh)) = (a_old, b_old) {
        if g.len() >= 4 && ja >= 1 {
            let (pa_end, pb_end) = (g[ja].p, g[ja + 1].p);
            let da = (pa_end - ah).norm();
            let db = (bh - pb_end).norm();
            let a_out = if da.len() > 0.0 { pa_end + da * geom::side_len(g[ja].curv.max(0.0), pb_end - pa_end, da) } else { pa_end };
            let b_in = if db.len() > 0.0 { pb_end - db * geom::side_len(g[ja + 1].curv.max(0.0), pb_end - pa_end, db) } else { pb_end };
            geom::pin_many(&mut g, false, &[(ja, Some(ah), Some(a_out)), (ja + 1, Some(b_in), Some(bh))], 0.1);
        }
    }
    for (p, gp) in pa.iter_mut().zip(&g) {
        p.handles = gp.handles;
    }
    out.points = pa;
    out.closed = false;
    out.arrow = a.arrow || b.arrow;
    out.modified = now;
    out
}

/// The runs of neighbouring indices in `del` (sorted, each as first..=last);
/// a closed object's run may wrap round past the last point.
fn runs(del: &HashSet<usize>, n: usize, closed: bool) -> Vec<(usize, usize)> {
    let mut idx: Vec<usize> = del.iter().copied().filter(|&i| i < n).collect();
    idx.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in idx {
        match out.last_mut() {
            Some((_, e)) if *e + 1 == i => *e = i,
            _ => out.push((i, i)),
        }
    }
    if closed && out.len() > 1 && out[0].0 == 0 && out[out.len() - 1].1 == n - 1 {
        let last = out.pop().unwrap();
        out[0].0 = last.0;
    }
    out
}

/// The object with the points at `del` (indices) dissolved: taken out, the
/// others still joined in order (LAlt+X). A closed object left with fewer
/// than 3 points becomes open, an arrow left with one point a point; None
/// when no point is left. `fit`: the curvature of the two points beside each
/// dissolved run is chosen again so the curve stays as close as it can to
/// what it was there.
pub fn dissolve(o: &Object, del: &HashSet<usize>, fit: bool, now: i64) -> Option<Object> {
    let n = o.points.len();
    let del: HashSet<usize> = del.iter().copied().filter(|&i| i < n).collect();
    if del.is_empty() {
        return Some(o.clone());
    }
    if del.len() >= n {
        return None;
    }
    let closed = o.is_closed_shape();
    let mut out = o.clone();
    let kept: Vec<usize> = (0..n).filter(|i| !del.contains(i)).collect();
    out.points = kept.iter().map(|&i| o.points[i].clone()).collect();
    out.modified = now;
    if out.closed && out.points.len() < 3 {
        out.closed = false;
    }
    if out.points.len() < 2 {
        out.arrow = false;
    }
    let m = out.points.len();
    let new_closed = out.is_closed_shape();
    if fit && m >= 2 && closed == new_closed {
        let old_g = o.gpts();
        let mut g = out.gpts();
        // Old index -> new index of the points that stay.
        let new_of = |old: usize| kept.iter().position(|&k| k == old);
        for (s, e) in runs(&del, n, closed) {
            let len = if e >= s { e - s + 1 } else { e + n - s + 1 };
            let before = if closed { Some((s + n - 1) % n) } else { s.checked_sub(1) };
            let after = if closed { Some((e + 1) % n) } else { (e + 1 < n).then_some(e + 1) };
            let mut free: Vec<usize> = [before, after].into_iter().flatten().filter_map(new_of).collect();
            // A free-hand line is meant to be smooth: its sharp corners (curvature 0) stay as they are,
            // and its other points stay rounded (0.5 to 1). Pinches (below 0) are tried only on an object
            // that has some already.
            let min_c = if o.kind == Kind::Free {
                free.retain(|&i| g[i].curv > 0.0);
                0.5
            } else if o.points.iter().any(|p| p.curvature < 0.0) {
                -1.0
            } else {
                0.0
            };
            if free.is_empty() {
                continue;
            }
            // Their handles go back to automatic, so their curvature shapes the merged edge.
            for &i in &free {
                g[i].handles = None;
            }
            // The old curve from the edge before the run's neighbour to the edge after it...
            let keep_old = geom::edge_window(s as isize - 2, len + 3, n, closed);
            let target = geom::points_on(&old_g, closed, &keep_old, 0.5);
            // ...against the new one round the merged edge.
            let a = before.and_then(new_of).map(|x| x as isize).unwrap_or(-1);
            let keep_new = geom::edge_window(a - 1, 3, m, new_closed);
            geom::refit_curvature(&target, &mut g, new_closed, &free, &keep_new, 0.5, min_c);
        }
        for (p, gp) in out.points.iter_mut().zip(&g) {
            if (p.curvature - gp.curv).abs() > 1e-12 || p.handles != gp.handles {
                p.curvature = gp.curv;
                p.handles = gp.handles;
                p.modified = now;
            }
        }
    }
    Some(out)
}

/// The point of `o` whose dissolving changes its curve least, and the object
/// without it (its neighbours' curvature chosen again): Shift+X. The
/// extremities of an open object stay; a closed one keeps 3 points at least.
pub fn least_useful(o: &Object, now: i64) -> Option<(usize, Object)> {
    let n = o.points.len();
    let closed = o.is_closed_shape();
    let candidates: Vec<usize> = if closed {
        if n < 4 {
            return None;
        }
        (0..n).collect()
    } else {
        if n < 3 {
            return None;
        }
        (1..n - 1).collect()
    };
    let old_g = o.gpts();
    let gap_without = |i: usize| -> f64 {
        let keep_old = geom::edge_window(i as isize - 2, 4, n, closed);
        let target = geom::points_on(&old_g, closed, &keep_old, 0.5);
        let mut g = old_g.clone();
        g.remove(i);
        let keep_new = geom::edge_window(i as isize - 2, 3, n - 1, closed);
        geom::gap_to(&target, &g, closed, &keep_new, 0.5)
    };
    // The few cheapest without fitting, then fitted for real.
    let mut ranked: Vec<(f64, usize)> = candidates.iter().map(|&i| (gap_without(i), i)).collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f64, usize, Object)> = None;
    for &(_, i) in ranked.iter().take(4) {
        let Some(out) = dissolve(o, &HashSet::from([i]), true, now) else { continue };
        let keep_old = geom::edge_window(i as isize - 2, 4, n, closed);
        let target = geom::points_on(&old_g, closed, &keep_old, 0.5);
        let keep_new = geom::edge_window(i as isize - 2, 3, n - 1, closed);
        let g = geom::gap_to(&target, &out.gpts(), out.is_closed_shape(), &keep_new, 0.5);
        if best.as_ref().is_none_or(|b| g < b.0) {
            best = Some((g, i, out));
        }
    }
    best.map(|(_, i, o)| (i, o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(closed: bool, pts: &[(f64, f64)]) -> Object {
        let mut o = Object::new(1, if closed { Kind::Rectangle } else { Kind::Line }, 0);
        o.closed = closed;
        o.points = pts.iter().enumerate().map(|(i, &(x, y))| Point::at(10 + i as u64, v(x, y), 2.0, 0.0, 0)).collect();
        o
    }

    #[test]
    fn deleting_a_middle_point_splits_an_open_object() {
        let o = obj(false, &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (30.0, 0.0), (40.0, 0.0)]);
        let mut ids = Ids { next_object: 2, next_point: 100 };
        let parts = cut(&o, &HashSet::from([2]), &HashSet::new(), &|_| true, &mut ids, 5);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].points.iter().map(|p| p.id).collect::<Vec<_>>(), vec![10, 11]);
        assert_eq!(parts[1].points.iter().map(|p| p.id).collect::<Vec<_>>(), vec![13, 14]);
        assert_eq!(parts[0].id, 1);
        assert_eq!(parts[1].name, "line-2");
    }

    #[test]
    fn deleting_an_edge_drops_points_left_alone_when_asked() {
        let o = obj(false, &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)]);
        let mut ids = Ids::default();
        let parts = cut(&o, &HashSet::new(), &HashSet::from([0]), &|_| false, &mut ids, 5);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].points.len(), 2);
        let parts = cut(&o, &HashSet::new(), &HashSet::from([0, 1]), &|_| false, &mut ids, 5);
        assert!(parts.is_empty());
        let parts = cut(&o, &HashSet::new(), &HashSet::from([0, 1]), &|i| i == 1, &mut ids, 5);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].points[0].id, 11);
    }

    #[test]
    fn a_closed_object_cut_at_one_edge_opens() {
        let o = obj(true, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        let mut ids = Ids { next_object: 2, next_point: 100 };
        let parts = cut(&o, &HashSet::new(), &HashSet::from([3]), &|_| false, &mut ids, 5);
        assert_eq!(parts.len(), 1);
        assert!(!parts[0].closed);
        // Sharp corners: the same points, from corner 0 round to corner 3.
        assert_eq!(parts[0].points.iter().map(|p| p.id).collect::<Vec<_>>(), vec![10, 11, 12, 13]);
        // A corner deleted: its two edges go, the other three corners stay as an L.
        let parts = cut(&o, &HashSet::from([0]), &HashSet::new(), &|_| true, &mut ids, 5);
        assert_eq!(parts[0].points.iter().map(|p| p.id).collect::<Vec<_>>(), vec![11, 12, 13]);
    }

    #[test]
    fn joining_two_lines_end_to_end() {
        let a = obj(false, &[(0.0, 0.0), (10.0, 0.0)]);
        let mut b = obj(false, &[(30.0, 0.0), (20.0, 0.0)]);
        b.id = 2;
        for p in &mut b.points {
            p.id += 10;
        }
        let j = join(&a, false, &b, false, 9);
        assert_eq!(j.points.iter().map(|p| p.x).collect::<Vec<_>>(), vec![0.0, 10.0, 20.0, 30.0]);
    }
}
