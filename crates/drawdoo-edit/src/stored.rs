//! The settings new objects take (F4): for each kind of object, the settings
//! it stores, the defaults, and the rules that copy the settings of earlier
//! objects into new ones.
//!
//! A kind is what an object was created as (a line made an arrow later is
//! still a line). What each kind stores:
//! - rectangles (and ellipses), squares (and circles), pictures: the average
//!   thickness and curvature of all their points, their colour (and inside),
//!   their corners (even when at least half are);
//! - lines and free-hand lines: the average thickness of their ends and of
//!   their middle points, their colour;
//! - arrows: the thickness and curvature of their start, of their head and
//!   (averaged) of their middle points, their colour;
//! - points: nothing.
//!
//! Settings with the same name are compatible across kinds, and "of all
//! points" counts as "of the middle points": a rectangle's thickness is a
//! line's middle thickness. A setting an object does not store leaves the
//! one it would have replaced as it was.

use crate::geom;
use crate::model::{DEFAULT_COLOR, Id, Kind, Object, ObjectExt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What kind of object (as created) a new one is, for its settings (F4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Point,
    Line,
    Arrow,
    Rect,
    Square,
    Free,
    Picture,
}

impl Group {
    /// The kinds that store settings (points store none).
    pub const ALL: [Group; 6] = [Group::Line, Group::Arrow, Group::Rect, Group::Square, Group::Free, Group::Picture];

    /// What the object was created as (a line made an arrow later is still a line).
    pub fn of(o: &Object) -> Group {
        Group::of_kind(o.kind)
    }
    pub fn of_kind(k: Kind) -> Group {
        match k {
            Kind::Point => Group::Point,
            Kind::Line | Kind::Shape => Group::Line,
            Kind::Arrow => Group::Arrow,
            Kind::Rectangle | Kind::Ellipse | Kind::Triangle | Kind::Pentagon | Kind::Hexagon | Kind::Polygon => Group::Rect,
            Kind::Square | Kind::Circle => Group::Square,
            Kind::Free => Group::Free,
            Kind::Picture => Group::Picture,
        }
    }
    /// Its key in the settings file.
    pub fn word(self) -> &'static str {
        match self {
            Group::Point => "point",
            Group::Line => "line",
            Group::Arrow => "arrow",
            Group::Rect => "rectangle",
            Group::Square => "square",
            Group::Free => "free",
            Group::Picture => "picture",
        }
    }
    /// One of them, in words ("New rectangle copies settings of previous rectangle").
    pub fn one(self) -> &'static str {
        match self {
            Group::Point => "point",
            Group::Line => "line",
            Group::Arrow => "arrow",
            Group::Rect => "rectangle",
            Group::Square => "square",
            Group::Free => "free-hand line",
            Group::Picture => "picture",
        }
    }
    /// All of them, in words.
    pub fn words(self) -> &'static str {
        match self {
            Group::Point => "points",
            Group::Line => "lines",
            Group::Arrow => "arrows",
            Group::Rect => "rectangles and ellipses",
            Group::Square => "squares and circles",
            Group::Free => "free-hand lines",
            Group::Picture => "pictures",
        }
    }
    /// The short label under its swatch in the F4 panel.
    pub fn short(self) -> &'static str {
        match self {
            Group::Point => "Point",
            Group::Line => "Line",
            Group::Arrow => "Arrow",
            Group::Rect => "Rect.",
            Group::Square => "Square",
            Group::Free => "Free",
            Group::Picture => "Picture",
        }
    }
    /// The settings this kind stores.
    pub fn slots(self) -> Slots {
        let mut s = Slots::default();
        match self {
            Group::Point => {}
            Group::Line | Group::Free => {
                s.color = true;
                s.thick_ends = true;
                s.thick_mid = true;
            }
            Group::Arrow => {
                s.color = true;
                s.thick_start = true;
                s.thick_mid = true;
                s.thick_head = true;
                s.curv_start = true;
                s.curv_mid = true;
                s.curv_head = true;
            }
            Group::Rect | Group::Square => {
                s.color = true;
                s.fill = true;
                s.thick_mid = true;
                s.curv_mid = true;
                s.round = true;
                s.even = true;
            }
            Group::Picture => {
                s.color = true;
                s.thick_mid = true;
                s.curv_mid = true;
                s.round = true;
                s.even = true;
            }
        }
        s
    }
}

/// Which settings a kind stores.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slots {
    pub color: bool,
    pub fill: bool,
    pub thick_mid: bool,
    pub thick_ends: bool,
    pub thick_start: bool,
    pub thick_head: bool,
    pub curv_mid: bool,
    pub curv_start: bool,
    pub curv_head: bool,
    pub round: bool,
    pub even: bool,
}

/// Settings (None: not stored). Thicknesses in full-HD pixels (times the screen's scale when used).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    /// Hue 0-360, saturation, value, alpha 0-100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[f64; 4]>,
    /// The inside of a closed shape (alpha 0: nothing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<[f64; 4]>,
    /// Of the middle points (of all points, for closed shapes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thick_mid: Option<f64>,
    /// Of the two ends (lines, free-hand lines).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thick_ends: Option<f64>,
    /// An arrow's start (its tail) and head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thick_start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thick_head: Option<f64>,
    /// Of the middle points (of all points, for closed shapes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curv_mid: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curv_start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curv_head: Option<f64>,
    /// Roundness of the corners, as the bar's fraction (0 sharp, 1 a circle, a stadium or an ellipse).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<f64>,
    /// Even roundness (both sides of a corner alike).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub even: Option<bool>,
}

impl Stored {
    /// Only the settings a kind stores.
    pub fn only(&self, g: Group) -> Stored {
        let s = g.slots();
        Stored {
            color: self.color.filter(|_| s.color),
            fill: self.fill.filter(|_| s.fill),
            thick_mid: self.thick_mid.filter(|_| s.thick_mid),
            thick_ends: self.thick_ends.filter(|_| s.thick_ends),
            thick_start: self.thick_start.filter(|_| s.thick_start),
            thick_head: self.thick_head.filter(|_| s.thick_head),
            curv_mid: self.curv_mid.filter(|_| s.curv_mid),
            curv_start: self.curv_start.filter(|_| s.curv_start),
            curv_head: self.curv_head.filter(|_| s.curv_head),
            round: self.round.filter(|_| s.round),
            even: self.even.filter(|_| s.even),
        }
    }
    /// The settings `o` has replace these; those it lacks stay.
    pub fn overlay(&mut self, o: &Stored) {
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f; } )* };
        }
        take!(color, fill, thick_mid, thick_ends, thick_start, thick_head, curv_mid, curv_start, curv_head, round, even);
    }
    pub fn is_empty(&self) -> bool {
        *self == Stored::default()
    }
}

/// What an object stores, as its kind (what it was created as) does. `scale`: the screen's (its
/// thicknesses are kept in full-HD pixels).
pub fn stored_of(o: &Object, scale: f64) -> Stored {
    let g = Group::of(o);
    let n = o.points.len();
    let s = scale.max(0.1);
    let avg = |it: &mut dyn Iterator<Item = f64>| -> Option<f64> {
        let (sum, k) = it.fold((0.0, 0usize), |(a, k), x| (a + x, k + 1));
        (k > 0).then(|| sum / k as f64)
    };
    let mut out = Stored::default();
    if n == 0 {
        return out;
    }
    let mid = if n > 2 { &o.points[1..n - 1] } else { &o.points[0..0] };
    match g {
        Group::Point => {}
        Group::Line | Group::Free => {
            out.color = Some(o.color);
            out.thick_ends = Some((o.points[0].thickness + o.points[n - 1].thickness) / 2.0 / s);
            out.thick_mid = avg(&mut mid.iter().map(|p| p.thickness / s));
        }
        Group::Arrow => {
            out.color = Some(o.color);
            out.thick_start = Some(o.points[0].thickness / s);
            out.thick_head = Some(o.points[n - 1].thickness / s);
            out.thick_mid = avg(&mut mid.iter().map(|p| p.thickness / s));
            out.curv_start = Some(o.points[0].curvature);
            out.curv_head = Some(o.points[n - 1].curvature);
            out.curv_mid = avg(&mut mid.iter().map(|p| p.curvature));
        }
        Group::Rect | Group::Square | Group::Picture => {
            out.color = Some(o.color);
            if g != Group::Picture {
                out.fill = Some(o.fill.unwrap_or([0.0, 0.0, 100.0, 0.0]));
            }
            out.thick_mid = avg(&mut o.points.iter().map(|p| p.thickness / s));
            out.curv_mid = avg(&mut o.points.iter().map(|p| p.curvature)).map(|c| (c * 100.0).round() / 100.0);
            let g = o.gpts();
            let closed = o.is_closed_shape();
            out.round = avg(&mut (0..n).map(|i| (geom::fraction_of(&g, closed, i, 0) + geom::fraction_of(&g, closed, i, 1)) / 2.0)).map(|c| (c * 100.0).round() / 100.0);
            out.even = Some(2 * o.points.iter().filter(|p| p.even).count() >= n);
        }
    }
    out
}

/// The settings each kind of new object starts from, the copying rules, and how far each new colour
/// varies (F4). Kept between runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Defaults {
    /// Per kind (`Group::word`).
    pub kinds: BTreeMap<String, Stored>,
    /// F4's 3, per kind: a new object copies the settings of the last altered or created one of its kind.
    #[serde(default)]
    pub copy_kind: BTreeMap<String, bool>,
    /// F4's 4: a new object copies the settings of the last altered or created object of any kind that it
    /// stores too.
    #[serde(default = "yes")]
    pub copy_any: bool,
    /// 0 to 1 (the slider's 0 to 100 %): how far each new object's colour strays from its kind's last.
    #[serde(default)]
    pub vary: f64,
    /// F1 and Q, A, Z, S or D: what an Lmouse drag on the empty screen draws.
    #[serde(default)]
    pub lmouse: Make,
    /// F2 and S / F2 and D: S / D alone grow from a corner, and with Space from the centre (switched).
    #[serde(default)]
    pub s_flip: bool,
    #[serde(default)]
    pub d_flip: bool,
}

/// What an Lmouse drag on the empty screen draws (F1 and Q, A, Z, S or D).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Make {
    #[default]
    Line,
    Free,
    Arrow,
    Square,
    Rect,
}

impl Make {
    pub fn word(self) -> &'static str {
        match self {
            Make::Line => "a line",
            Make::Free => "a free-hand line",
            Make::Arrow => "an arrow",
            Make::Square => "a square",
            Make::Rect => "a rectangle",
        }
    }
}

fn yes() -> bool {
    true
}

/// As Drawdoo comes, for each kind: white; lines 2 px, free-hand lines 4 in the middle and 1 at the ends,
/// arrows 4 at the head, 3.2 in the middle, 1 at the tail, all smooth; rectangles and squares 2 px,
/// roundness 0.15, even; pictures a 1 px border, roundness 0.08, even.
pub fn factory(g: Group, thickness: f64, arrow: f64, free: f64, free_end: f64, rect_round: f64) -> Stored {
    let mut s = Stored::default();
    match g {
        Group::Point => {}
        Group::Line => {
            s.color = Some(DEFAULT_COLOR);
            s.thick_ends = Some(thickness);
            s.thick_mid = Some(thickness);
        }
        Group::Free => {
            s.color = Some(DEFAULT_COLOR);
            s.thick_ends = Some(free_end);
            s.thick_mid = Some(free);
        }
        Group::Arrow => {
            s.color = Some(DEFAULT_COLOR);
            s.thick_start = Some((0.05 * arrow).max(1.0));
            s.thick_mid = Some(0.8 * arrow);
            s.thick_head = Some(arrow);
            s.curv_start = Some(1.0);
            s.curv_mid = Some(1.0);
            s.curv_head = Some(1.0);
        }
        Group::Rect | Group::Square => {
            s.color = Some(DEFAULT_COLOR);
            s.fill = Some([0.0, 0.0, 100.0, 0.0]);
            s.thick_mid = Some(thickness);
            s.curv_mid = Some(0.0);
            s.round = Some(rect_round);
            s.even = Some(true);
        }
        Group::Picture => {
            s.color = Some(DEFAULT_COLOR);
            s.thick_mid = Some(1.0);
            s.curv_mid = Some(0.0);
            s.round = Some(0.08);
            s.even = Some(true);
        }
    }
    s
}

impl Defaults {
    /// Every kind as Drawdoo comes, copying on.
    pub fn factory(thickness: f64, arrow: f64, free: f64, free_end: f64, rect_curv: f64) -> Defaults {
        let mut kinds = BTreeMap::new();
        let mut copy_kind = BTreeMap::new();
        for g in Group::ALL {
            kinds.insert(g.word().to_string(), factory(g, thickness, arrow, free, free_end, rect_curv));
            copy_kind.insert(g.word().to_string(), true);
        }
        Defaults { kinds, copy_kind, copy_any: true, vary: 0.0, lmouse: Make::Line, s_flip: false, d_flip: false }
    }
    /// A kind's stored defaults (its factory ones filling what is missing).
    pub fn get(&self, g: Group, factory_of: &dyn Fn(Group) -> Stored) -> Stored {
        let mut s = factory_of(g);
        if let Some(k) = self.kinds.get(g.word()) {
            s.overlay(&k.only(g));
        }
        s
    }
    pub fn set(&mut self, g: Group, s: Stored) {
        self.kinds.insert(g.word().to_string(), s);
    }
    pub fn copies_kind(&self, g: Group) -> bool {
        self.copy_kind.get(g.word()).copied().unwrap_or(true)
    }
    pub fn set_copies_kind(&mut self, g: Group, on: bool) {
        self.copy_kind.insert(g.word().to_string(), on);
    }
}

/// The last altered or created object (by `modified`, then number) among those `keep` accepts.
pub fn last_object<'a>(objects: &'a [Object], keep: &dyn Fn(&Object) -> bool) -> Option<&'a Object> {
    objects.iter().filter(|o| keep(o)).max_by_key(|o| (o.modified, o.id))
}

/// The settings a new object of kind `g` (number `new_id`, not counted as an earlier object) gets: its
/// kind's defaults; then, if its kind copies, the last altered or created object of its kind's; then,
/// if copying from any kind is on, the last altered or created object's (any kind), as far as it
/// stores settings this kind has too. A picture that is not selectable counts as not there.
pub fn for_new(d: &Defaults, g: Group, objects: &[Object], new_id: Id, scale: f64, factory_of: &dyn Fn(Group) -> Stored) -> Stored {
    let mut s = d.get(g, factory_of);
    let counts = |o: &Object| o.id != new_id && o.picture.as_ref().is_none_or(|p| p.selectable);
    if d.copies_kind(g) {
        if let Some(prev) = last_object(objects, &|o| counts(o) && Group::of(o) == g) {
            s.overlay(&stored_of(prev, scale).only(g));
        }
    }
    if d.copy_any {
        if let Some(prev) = last_object(objects, &|o| counts(o)) {
            let mut other = stored_of(prev, scale).only(g);
            // A picture's border keeps its own thickness (1 px) unless copied from another picture.
            if g == Group::Picture && Group::of(prev) != Group::Picture {
                other.thick_mid = None;
            }
            s.overlay(&other);
        }
    }
    s
}

/// A new object's colour: `c` (its kind's last) varied by `amount` (0 to 1), differently for each
/// object (`n`, its number in the file): the hue up to `amount` x 180 degrees either way, saturation and
/// value up to `amount` x 100 either way, bounced back off 0 and 100 (so white gets tinted and stays
/// light). Spread evenly (a low-discrepancy sequence), not random: the same object number always gets the
/// same colour.
pub fn vary_color(c: [f64; 4], amount: f64, n: u64) -> [f64; 4] {
    let a = amount.clamp(0.0, 1.0);
    if a <= 0.0 {
        return c;
    }
    let r = |k: f64| 2.0 * (n as f64 * k).fract() - 1.0;
    let (s1, s2, s3) = (r(0.819_172_513_4), r(0.671_043_606_7), r(0.549_700_477_9));
    let bounce = |x: f64| {
        let x = if x < 0.0 { -x } else { x };
        (if x > 100.0 { 200.0 - x } else { x }).clamp(0.0, 100.0)
    };
    [(c[0] + 180.0 * a * s1).rem_euclid(360.0), bounce(c[1] + 100.0 * a * s2), bounce(c[2] + 100.0 * a * s3), c[3]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Point, PointExt};

    fn obj(id: Id, kind: Kind, closed: bool, pts: &[(f64, f64, f64)], modified: i64) -> Object {
        let mut o = Object::new(id, kind, 0);
        o.closed = closed;
        o.modified = modified;
        o.points = pts.iter().enumerate().map(|(i, &(t, c, _))| Point::at(id * 100 + i as u64, crate::geom::v(i as f64 * 10.0, 0.0), t, c, 0)).collect();
        o
    }
    fn fac(g: Group) -> Stored {
        factory(g, 2.0, 4.0, 4.0, 1.0, 0.15)
    }

    #[test]
    fn each_kind_stores_its_own_settings_and_all_points_count_as_middle_ones() {
        let arrow = obj(1, Kind::Arrow, false, &[(1.0, 0.2, 0.0), (3.0, 0.5, 0.0), (5.0, 0.9, 0.0)], 5);
        let s = stored_of(&arrow, 1.0);
        assert_eq!((s.thick_start, s.thick_mid, s.thick_head), (Some(1.0), Some(3.0), Some(5.0)));
        assert_eq!((s.curv_start, s.curv_mid, s.curv_head), (Some(0.2), Some(0.5), Some(0.9)));
        assert_eq!(s.thick_ends, None);
        let rect = obj(2, Kind::Rectangle, true, &[(6.0, 0.4, 0.0); 4], 6);
        let r = stored_of(&rect, 1.0);
        assert_eq!((r.thick_mid, r.curv_mid, r.even), (Some(6.0), Some(0.4), Some(false)));
        // A line takes a rectangle's thickness as its middle thickness; its ends stay.
        let line = r.only(Group::Line);
        assert_eq!((line.thick_mid, line.thick_ends, line.curv_mid), (Some(6.0), None, None));
        // A point stores nothing.
        assert!(stored_of(&obj(3, Kind::Point, false, &[(2.0, 1.0, 0.0)], 7), 1.0).is_empty());
    }

    #[test]
    fn new_objects_copy_the_last_of_their_kind_then_the_last_of_any() {
        let mut d = Defaults::factory(2.0, 4.0, 4.0, 1.0, 0.15);
        let mut r1 = obj(1, Kind::Rectangle, true, &[(6.0, 0.4, 0.0); 4], 10);
        r1.color = [10.0, 50.0, 50.0, 100.0];
        let mut l2 = obj(2, Kind::Line, false, &[(3.0, 0.0, 0.0), (3.0, 0.0, 0.0)], 20);
        l2.color = [200.0, 50.0, 50.0, 100.0];
        let objs = vec![r1, l2];
        // A rectangle: the last rectangle's curvature and corners, the line's colour (the line is the last
        // object, and colour is all it shares with a rectangle; its ends' thickness is not a rectangle's).
        let s = for_new(&d, Group::Rect, &objs, 99, 1.0, &fac);
        assert_eq!(s.curv_mid, Some(0.4));
        assert_eq!(s.thick_mid, Some(6.0));
        assert_eq!(s.color, Some([200.0, 50.0, 50.0, 100.0]));
        // Copying off: the defaults.
        d.set_copies_kind(Group::Rect, false);
        d.copy_any = false;
        let s = for_new(&d, Group::Rect, &objs, 99, 1.0, &fac);
        assert_eq!((s.curv_mid, s.round, s.thick_mid, s.color), (Some(0.0), Some(0.15), Some(2.0), Some(DEFAULT_COLOR)));
    }
}
