//! A drawdoo file: objects in layer order (bottom first), each an ordered
//! list of points plus a "closed" flag. Splitting, joining and inserting are
//! list operations; the connections between points follow from the order.

use crate::geom::{self, GPt, V, v};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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
}

impl Point {
    pub fn p(&self) -> V {
        v(self.x, self.y)
    }
    pub fn set(&mut self, p: V) {
        self.x = p.x;
        self.y = p.y;
    }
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
    /// Reserved for Curator's masks: none for now.
    #[serde(default)]
    pub fill: Option<[f64; 4]>,
    pub created: i64,
    pub modified: i64,
    pub points: Vec<Point>,
}

pub fn auto_name(kind: Kind, id: Id) -> String {
    format!("{}-{}", kind.word(), id)
}

impl Object {
    pub fn new(id: Id, kind: Kind, now: i64) -> Object {
        Object { id, name: auto_name(kind, id), renamed: false, kind, closed: false, arrow: kind == Kind::Arrow, color: DEFAULT_COLOR, fill: None, created: now, modified: now, points: Vec::new() }
    }

    /// Closed with at least 3 corners (fewer are drawn as an open object).
    pub fn is_closed_shape(&self) -> bool {
        self.closed && self.points.len() >= 3
    }

    pub fn gpts(&self) -> Vec<GPt> {
        self.points.iter().map(|p| GPt { p: p.p(), thick: p.thickness, curv: p.curvature }).collect()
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
/// stays as a lone point when `keep_lone(i)` says so. A closed object cut open
/// turns into an open one whose points lie on the curve where it was
/// (`geom::closed_run_to_open`).
pub fn cut(o: &Object, del_points: &HashSet<usize>, del_edges: &HashSet<usize>, keep_lone: &dyn Fn(usize) -> bool, ids: &mut Ids, now: i64) -> Vec<Object> {
    let n = o.points.len();
    if del_points.is_empty() && del_edges.is_empty() {
        return vec![o.clone()];
    }
    let mut parts: Vec<Vec<Point>> = Vec::new();
    let mut lone: Vec<Point> = Vec::new();
    if o.is_closed_shape() {
        let mut alive = vec![true; n];
        for &e in del_edges {
            if e < n {
                alive[e] = false;
            }
        }
        for &p in del_points {
            if p < n {
                alive[(p + n - 1) % n] = false;
                alive[p] = false;
            }
        }
        if alive.iter().all(|a| *a) {
            return vec![o.clone()];
        }
        let g = o.gpts();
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
                let pts = geom::closed_run_to_open(&g, k, (m + 1) % n)
                    .into_iter()
                    .map(|(gp, src)| {
                        let from = src.map(|i| &o.points[i]);
                        Point {
                            id: from.map(|p| p.id).unwrap_or_else(|| ids.point()),
                            x: gp.p.x,
                            y: gp.p.y,
                            thickness: gp.thick,
                            curvature: gp.curv,
                            created: from.map(|p| p.created).unwrap_or(now),
                            modified: now,
                        }
                    })
                    .collect();
                parts.push(pts);
                e = (m + 1) % n;
            } else {
                e = (e + 1) % n;
            }
            seen += 1;
        }
        for i in 0..n {
            if !del_points.contains(&i) && !alive[(i + n - 1) % n] && !alive[i] && keep_lone(i) {
                lone.push(o.points[i].clone());
            }
        }
    } else {
        let edges = n.saturating_sub(1);
        let alive: Vec<bool> = (0..edges).map(|e| !del_edges.contains(&e) && !del_points.contains(&e) && !del_points.contains(&(e + 1))).collect();
        let mut e = 0;
        while e < edges {
            if alive[e] {
                let k = e;
                while e + 1 < edges && alive[e + 1] {
                    e += 1;
                }
                parts.push(o.points[k..=e + 1].to_vec());
            }
            e += 1;
        }
        for i in 0..n {
            let left = i > 0 && alive[i - 1];
            let right = i < edges && alive[i];
            if !del_points.contains(&i) && !left && !right && keep_lone(i) {
                lone.push(o.points[i].clone());
            }
        }
    }
    let mut out: Vec<Object> = Vec::new();
    // The longest part keeps the object's identity.
    let keep = parts.iter().enumerate().max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(&a.0))).map(|(i, _)| i);
    let mut all: Vec<(bool, Vec<Point>)> = parts.into_iter().enumerate().map(|(i, p)| (Some(i) == keep, p)).collect();
    all.extend(lone.into_iter().map(|p| (false, vec![p])));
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
    pa.extend(pb);
    out.points = pa;
    out.closed = false;
    out.arrow = a.arrow || b.arrow;
    out.modified = now;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(closed: bool, pts: &[(f64, f64)]) -> Object {
        let mut o = Object::new(1, if closed { Kind::Rectangle } else { Kind::Line }, 0);
        o.closed = closed;
        o.points = pts.iter().enumerate().map(|(i, &(x, y))| Point { id: 10 + i as u64, x, y, thickness: 2.0, curvature: 0.0, created: 0, modified: 0 }).collect();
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
