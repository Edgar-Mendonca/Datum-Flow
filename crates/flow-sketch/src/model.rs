//! The sketch itself: points, curves (lines, arcs, circles) and constraints (geometric ones
//! and dimensions), with the edits that add and remove them. Coordinates are millimetres.
//!
//! The stored form (serde) is plain JSON: `{"points":[{"id","pos":[x,y],"fixed"}],
//! "curves":[{"id","type":"line","a","b"}…], "constraints":[{"id","type":"length","l","value"}…]}`,
//! the indices pointing into `points` and `curves`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A point or a vector in the sketch's plane (stored as `[x, y]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f64; 2]", into = "[f64; 2]")]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}
impl From<[f64; 2]> for Vec2 {
    fn from(a: [f64; 2]) -> Self { Vec2 { x: a[0], y: a[1] } }
}
impl From<Vec2> for [f64; 2] {
    fn from(v: Vec2) -> Self { [v.x, v.y] }
}
impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self { Vec2 { x, y } }
    pub fn dot(self, o: Vec2) -> f64 { self.x * o.x + self.y * o.y }
    pub fn cross(self, o: Vec2) -> f64 { self.x * o.y - self.y * o.x }
    pub fn len(self) -> f64 { self.x.hypot(self.y) }
    pub fn dist(self, o: Vec2) -> f64 { (self - o).len() }
    /// Turned a quarter turn anticlockwise.
    pub fn perp(self) -> Vec2 { Vec2::new(-self.y, self.x) }
    pub fn unit(self) -> Option<Vec2> {
        let l = self.len();
        (l > 0.0 && l.is_finite()).then(|| self * (1.0 / l))
    }
    pub fn angle(self) -> f64 { self.y.atan2(self.x) }
    pub fn from_angle(t: f64) -> Vec2 { Vec2::new(t.cos(), t.sin()) }
    pub fn is_finite(self) -> bool { self.x.is_finite() && self.y.is_finite() }
}
impl std::ops::Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 { Vec2::new(self.x + o.x, self.y + o.y) }
}
impl std::ops::Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 { Vec2::new(self.x - o.x, self.y - o.y) }
}
impl std::ops::Mul<f64> for Vec2 {
    type Output = Vec2;
    fn mul(self, k: f64) -> Vec2 { Vec2::new(self.x * k, self.y * k) }
}
impl std::ops::Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 { Vec2::new(-self.x, -self.y) }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SPoint {
    pub id: String,
    pub pos: Vec2,
    #[serde(default)]
    pub fixed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CurveKind {
    /// A segment between two points.
    Line { a: usize, b: usize },
    /// A full circle: its centre point and radius.
    Circle { c: usize, r: f64 },
    /// An arc anticlockwise around `c` from `a` to `b` (the radius is |a − c|; |b − c| is held
    /// equal to it).
    Arc { c: usize, a: usize, b: usize },
}
impl CurveKind {
    pub fn points(&self) -> Vec<usize> {
        match *self {
            CurveKind::Line { a, b } => vec![a, b],
            CurveKind::Circle { c, .. } => vec![c],
            CurveKind::Arc { c, a, b } => vec![c, a, b],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub id: String,
    #[serde(flatten)]
    pub kind: CurveKind,
    /// A construction curve guides the drawing and is left out of the region.
    #[serde(default)]
    pub construction: bool,
    /// An arc drawn clockwise (it is stored anticlockwise).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

/// What a constraint holds. `p`, `q` are points; `l`, `c`, `a`, `b` curves. Lengths in mm,
/// angles in radians.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConstraintKind {
    Coincident { p: usize, q: usize },
    PointOnCurve { p: usize, c: usize },
    Horizontal { l: usize },
    Vertical { l: usize },
    HorizontalPoints { p: usize, q: usize },
    VerticalPoints { p: usize, q: usize },
    Parallel { a: usize, b: usize },
    Perpendicular { a: usize, b: usize },
    Collinear { a: usize, b: usize },
    Tangent { a: usize, b: usize },
    Equal { a: usize, b: usize },
    Concentric { a: usize, b: usize },
    Midpoint { p: usize, l: usize },
    Symmetric { p: usize, q: usize, l: usize },
    Fix { p: usize },
    // Dimensions.
    Distance { p: usize, q: usize, value: f64 },
    DistanceX { p: usize, q: usize, value: f64 },
    DistanceY { p: usize, q: usize, value: f64 },
    PointLineDistance { p: usize, l: usize, value: f64 },
    Length { l: usize, value: f64 },
    LineAngle { l: usize, value: f64 },
    Radius { c: usize, value: f64 },
    Diameter { c: usize, value: f64 },
    Angle { a: usize, b: usize, value: f64, #[serde(default, skip_serializing_if = "std::ops::Not::not")] flip: bool },
}

impl ConstraintKind {
    /// A dimension's value; None for a geometric constraint.
    pub fn value(&self) -> Option<f64> {
        use ConstraintKind::*;
        match *self {
            Distance { value, .. } | DistanceX { value, .. } | DistanceY { value, .. } | PointLineDistance { value, .. } | Length { value, .. } | LineAngle { value, .. } | Radius { value, .. } | Diameter { value, .. } | Angle { value, .. } => Some(value),
            _ => None,
        }
    }
    pub fn set_value(&mut self, x: f64) -> bool {
        use ConstraintKind::*;
        match self {
            Distance { value, .. } | DistanceX { value, .. } | DistanceY { value, .. } | PointLineDistance { value, .. } | Length { value, .. } | LineAngle { value, .. } | Radius { value, .. } | Diameter { value, .. } | Angle { value, .. } => {
                *value = x;
                true
            }
            _ => false,
        }
    }
    pub fn is_angle(&self) -> bool { matches!(self, ConstraintKind::Angle { .. } | ConstraintKind::LineAngle { .. }) }

    /// The points and the curves it refers to.
    pub fn refs(&self) -> (Vec<usize>, Vec<usize>) {
        use ConstraintKind::*;
        match *self {
            Coincident { p, q } | HorizontalPoints { p, q } | VerticalPoints { p, q } | Distance { p, q, .. } | DistanceX { p, q, .. } | DistanceY { p, q, .. } => (vec![p, q], vec![]),
            PointOnCurve { p, c } => (vec![p], vec![c]),
            Horizontal { l } | Vertical { l } | Length { l, .. } | LineAngle { l, .. } => (vec![], vec![l]),
            Parallel { a, b } | Perpendicular { a, b } | Collinear { a, b } | Tangent { a, b } | Equal { a, b } | Concentric { a, b } | Angle { a, b, .. } => (vec![], vec![a, b]),
            Midpoint { p, l } | PointLineDistance { p, l, .. } => (vec![p], vec![l]),
            Symmetric { p, q, l } => (vec![p, q], vec![l]),
            Fix { p } => (vec![p], vec![]),
            Radius { c, .. } | Diameter { c, .. } => (vec![], vec![c]),
        }
    }

    /// Renumbered after removals: `pm`/`cm` give each old index its new one (None: removed).
    /// False when something it refers to was removed.
    fn remap(&mut self, pm: &[Option<usize>], cm: &[Option<usize>]) -> bool {
        use ConstraintKind::*;
        let p = |i: &mut usize| match pm.get(*i).copied().flatten() {
            Some(n) => {
                *i = n;
                true
            }
            None => false,
        };
        let c = |i: &mut usize| match cm.get(*i).copied().flatten() {
            Some(n) => {
                *i = n;
                true
            }
            None => false,
        };
        match self {
            Coincident { p: a, q: b } | HorizontalPoints { p: a, q: b } | VerticalPoints { p: a, q: b } | Distance { p: a, q: b, .. } | DistanceX { p: a, q: b, .. } | DistanceY { p: a, q: b, .. } => p(a) & p(b),
            PointOnCurve { p: a, c: k } | Midpoint { p: a, l: k } | PointLineDistance { p: a, l: k, .. } => p(a) & c(k),
            Horizontal { l } | Vertical { l } | Length { l, .. } | LineAngle { l, .. } | Radius { c: l, .. } | Diameter { c: l, .. } => c(l),
            Parallel { a, b } | Perpendicular { a, b } | Collinear { a, b } | Tangent { a, b } | Equal { a, b } | Concentric { a, b } | Angle { a, b, .. } => c(a) & c(b),
            Symmetric { p: a, q: b, l } => p(a) & p(b) & c(l),
            Fix { p: a } => p(a),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    pub id: String,
    #[serde(flatten)]
    pub kind: ConstraintKind,
    /// A driven dimension measures and does not constrain.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub driven: bool,
}

/// Each dimension's value by constraint id.
pub type DrivingValues = BTreeMap<String, f64>;

/// Largest sketch the solver takes (points; curves and constraints are bounded alike).
pub const MAX_ITEMS: usize = 2000;
/// Coordinates beyond this (mm) are refused.
pub const MAX_COORD: f64 = 1e9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub points: Vec<SPoint>,
    pub curves: Vec<Curve>,
    pub constraints: Vec<Constraint>,
    /// The last number used per id prefix (`l` → l1, l2…).
    #[serde(default)]
    counters: BTreeMap<String, u64>,
}

impl Default for Sketch {
    fn default() -> Self { Sketch::new() }
}

fn ok_pos(p: Vec2) -> Result<Vec2, String> {
    if p.is_finite() && p.x.abs() < MAX_COORD && p.y.abs() < MAX_COORD { Ok(p) } else { Err("A point is out of range.".into()) }
}
fn ok_radius(r: f64) -> Result<f64, String> {
    if r.is_finite() && r > 1e-9 && r < MAX_COORD { Ok(r) } else { Err("A radius must be above zero.".into()) }
}

impl Sketch {
    /// An empty sketch with its fixed origin (point 0).
    pub fn new() -> Self {
        Sketch { points: vec![SPoint { id: "origin".into(), pos: Vec2::new(0.0, 0.0), fixed: true }], curves: vec![], constraints: vec![], counters: BTreeMap::new() }
    }

    fn taken(&self, id: &str) -> bool { self.points.iter().any(|p| p.id == id) || self.curves.iter().any(|c| c.id == id) || self.constraints.iter().any(|c| c.id == id) }

    /// A new id with this prefix: l1, l2…
    pub fn fresh(&mut self, prefix: &str) -> String {
        loop {
            let n = self.counters.entry(prefix.to_string()).or_insert(0);
            *n += 1;
            let id = format!("{prefix}{n}");
            if !self.taken(&id) {
                return id;
            }
        }
    }

    pub fn point_index(&self, id: &str) -> Option<usize> { self.points.iter().position(|p| p.id == id) }
    pub fn curve_index(&self, id: &str) -> Option<usize> { self.curves.iter().position(|c| c.id == id) }
    pub fn pos(&self, i: usize) -> Vec2 { self.points[i].pos }

    fn too_big(&self) -> Result<(), String> {
        if self.points.len() >= MAX_ITEMS || self.curves.len() >= MAX_ITEMS || self.constraints.len() >= MAX_ITEMS { Err("The sketch is too large.".into()) } else { Ok(()) }
    }

    /// A point of its own for a curve: `<curve>.start`, `.end` or `.center`.
    fn own_point(&mut self, curve: &str, role: &str, p: Vec2) -> Result<usize, String> {
        let mut id = format!("{curve}.{role}");
        if self.taken(&id) {
            id = self.fresh("p");
        }
        self.points.push(SPoint { id, pos: ok_pos(p)?, fixed: false });
        Ok(self.points.len() - 1)
    }

    /// A line from `p0` to `p1`, using the points `a` and `b` where given.
    pub fn add_line(&mut self, p0: Vec2, p1: Vec2, a: Option<usize>, b: Option<usize>) -> Result<usize, String> {
        self.too_big()?;
        let id = self.fresh("l");
        let n = self.points.len();
        let a = match a.filter(|i| *i < n) {
            Some(i) => i,
            None => self.own_point(&id, "start", p0)?,
        };
        let b = match b.filter(|i| *i < n && *i != a) {
            Some(i) => i,
            None => self.own_point(&id, "end", p1)?,
        };
        self.curves.push(Curve { id, kind: CurveKind::Line { a, b }, construction: false, reversed: false });
        Ok(self.curves.len() - 1)
    }

    pub fn add_circle(&mut self, center: Vec2, r: f64, c: Option<usize>) -> Result<usize, String> {
        self.too_big()?;
        let r = ok_radius(r)?;
        let id = self.fresh("c");
        let c = match c.filter(|i| *i < self.points.len()) {
            Some(i) => i,
            None => self.own_point(&id, "center", center)?,
        };
        self.curves.push(Curve { id, kind: CurveKind::Circle { c, r }, construction: false, reversed: false });
        Ok(self.curves.len() - 1)
    }

    /// An anticlockwise arc around `center` from `p0` to `p1` (`p1` is moved onto the circle
    /// through `p0`), using the points given in `pts` (centre, start, end) where given.
    pub fn add_arc(&mut self, center: Vec2, p0: Vec2, p1: Vec2, pts: [Option<usize>; 3]) -> Result<usize, String> {
        self.too_big()?;
        let r = ok_radius(center.dist(p0))?;
        let p1 = center + (p1 - center).unit().ok_or("Those points do not make an arc.")? * r;
        let id = self.fresh("a");
        let n = self.points.len();
        let c = match pts[0].filter(|i| *i < n) {
            Some(i) => i,
            None => self.own_point(&id, "center", center)?,
        };
        let a = match pts[1].filter(|i| *i < n) {
            Some(i) => i,
            None => self.own_point(&id, "start", p0)?,
        };
        let b = match pts[2].filter(|i| *i < n && *i != a) {
            Some(i) => i,
            None => self.own_point(&id, "end", p1)?,
        };
        self.curves.push(Curve { id, kind: CurveKind::Arc { c, a, b }, construction: false, reversed: false });
        Ok(self.curves.len() - 1)
    }

    fn is_line(&self, c: usize) -> bool { matches!(self.curves.get(c).map(|c| &c.kind), Some(CurveKind::Line { .. })) }
    fn is_round(&self, c: usize) -> bool { matches!(self.curves.get(c).map(|c| &c.kind), Some(CurveKind::Circle { .. } | CurveKind::Arc { .. })) }

    /// Check a constraint makes sense here: its points and curves exist and are of the right kind.
    fn validate(&self, k: &ConstraintKind) -> Result<(), String> {
        use ConstraintKind::*;
        let (ps, cs) = k.refs();
        if ps.iter().any(|p| *p >= self.points.len()) || cs.iter().any(|c| *c >= self.curves.len()) {
            return Err("A constraint refers to something not in the sketch.".into());
        }
        let bad = |why: &str| Err(why.to_string());
        match *k {
            Coincident { p, q } | HorizontalPoints { p, q } | VerticalPoints { p, q } | Distance { p, q, .. } | DistanceX { p, q, .. } | DistanceY { p, q, .. } if p == q => bad("Pick two different points."),
            Horizontal { l } | Vertical { l } | Length { l, .. } | LineAngle { l, .. } | Midpoint { l, .. } | PointLineDistance { l, .. } | Symmetric { l, .. } if !self.is_line(l) => bad("That applies to a line."),
            Parallel { a, b } | Perpendicular { a, b } | Collinear { a, b } | Angle { a, b, .. } if !self.is_line(a) || !self.is_line(b) || a == b => bad("That applies to two different lines."),
            Concentric { a, b } if !self.is_round(a) || !self.is_round(b) || a == b => bad("Concentric applies to two circles or arcs."),
            Tangent { a, b } if a == b || !(self.is_round(a) || self.is_round(b)) => bad("Tangent applies to a circle or an arc and another curve."),
            Equal { a, b } if a == b || self.is_line(a) != self.is_line(b) => bad("Equal applies to two lines, or two circles or arcs."),
            Radius { c, .. } | Diameter { c, .. } if !self.is_round(c) => bad("A radius or a diameter is of a circle or an arc."),
            _ => {
                if let Some(v) = k.value() {
                    if !v.is_finite() || (!k.is_angle() && v <= 0.0) {
                        return bad("A size must be a number above zero.");
                    }
                }
                Ok(())
            }
        }
    }

    /// Add a constraint; a geometric one that is already there is not added twice. Its id.
    pub fn add_constraint(&mut self, kind: ConstraintKind) -> Result<String, String> {
        self.validate(&kind)?;
        if kind.value().is_none() {
            if let Some(same) = self.constraints.iter().find(|c| c.kind == kind) {
                return Ok(same.id.clone());
            }
        }
        self.too_big()?;
        let id = self.fresh("k");
        self.constraints.push(Constraint { id: id.clone(), kind, driven: false });
        Ok(id)
    }

    /// Keep only the points and curves marked; curves on removed points go too, and every
    /// constraint on something removed. The origin always stays.
    fn retain(&mut self, keep_p: &[bool], keep_c: &[bool]) {
        let mut pm = vec![None; self.points.len()];
        let mut n = 0;
        for (i, k) in keep_p.iter().enumerate() {
            if *k || i == 0 {
                pm[i] = Some(n);
                n += 1;
            }
        }
        let mut cm = vec![None; self.curves.len()];
        let mut m = 0;
        for (i, c) in self.curves.iter().enumerate() {
            if keep_c[i] && c.kind.points().iter().all(|p| pm[*p].is_some()) {
                cm[i] = Some(m);
                m += 1;
            }
        }
        let mut i = 0;
        self.points.retain(|_| {
            i += 1;
            pm[i - 1].is_some()
        });
        let mut j = 0;
        self.curves.retain(|_| {
            j += 1;
            cm[j - 1].is_some()
        });
        for c in &mut self.curves {
            match &mut c.kind {
                CurveKind::Line { a, b } => {
                    *a = pm[*a].unwrap_or(0);
                    *b = pm[*b].unwrap_or(0);
                }
                CurveKind::Circle { c, .. } => *c = pm[*c].unwrap_or(0),
                CurveKind::Arc { c, a, b } => {
                    *c = pm[*c].unwrap_or(0);
                    *a = pm[*a].unwrap_or(0);
                    *b = pm[*b].unwrap_or(0);
                }
            }
        }
        self.constraints.retain_mut(|c| c.kind.remap(&pm, &cm));
    }

    /// Remove curves (by index) with the points only they used.
    pub fn remove_curves(&mut self, which: &[usize]) {
        let keep_c: Vec<bool> = (0..self.curves.len()).map(|i| !which.contains(&i)).collect();
        let mut used_kept = vec![false; self.points.len()];
        let mut used_gone = vec![false; self.points.len()];
        for (i, c) in self.curves.iter().enumerate() {
            for p in c.kind.points() {
                if keep_c[i] { used_kept[p] = true } else { used_gone[p] = true }
            }
        }
        let keep_p: Vec<bool> = (0..self.points.len()).map(|p| used_kept[p] || !used_gone[p]).collect();
        self.retain(&keep_p, &keep_c);
    }

    /// Remove points (by index) with the curves on them; the origin stays.
    pub fn remove_points(&mut self, which: &[usize]) {
        let keep_p: Vec<bool> = (0..self.points.len()).map(|p| p == 0 || !which.contains(&p)).collect();
        let keep_c = vec![true; self.curves.len()];
        self.retain(&keep_p, &keep_c);
    }

    pub fn driving_values(&self) -> DrivingValues { self.constraints.iter().filter(|c| !c.driven).filter_map(|c| Some((c.id.clone(), c.kind.value()?))).collect() }

    /// The size of the sketch (mm): the diagonal of the box around its points.
    pub fn extent(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &self.points {
            lo = [lo[0].min(p.pos.x), lo[1].min(p.pos.y)];
            hi = [hi[0].max(p.pos.x), hi[1].max(p.pos.y)];
        }
        for c in &self.curves {
            if let CurveKind::Circle { c: k, r } = c.kind {
                let o = self.points[k].pos;
                lo = [lo[0].min(o.x - r), lo[1].min(o.y - r)];
                hi = [hi[0].max(o.x + r), hi[1].max(o.y + r)];
            }
        }
        if lo[0] > hi[0] { 0.0 } else { (hi[0] - lo[0]).hypot(hi[1] - lo[1]) }
    }

    /// Indices are in range and every curve sound: for a sketch read from a file.
    pub fn check(&self) -> Result<(), String> {
        let n = self.points.len();
        if n == 0 || n > MAX_ITEMS || self.curves.len() > MAX_ITEMS || self.constraints.len() > MAX_ITEMS {
            return Err("the sketch is empty or too large".into());
        }
        if self.points.iter().any(|p| ok_pos(p.pos).is_err()) {
            return Err("a point is out of range".into());
        }
        for c in &self.curves {
            if c.kind.points().iter().any(|p| *p >= n) {
                return Err(format!("curve {} refers to a missing point", c.id));
            }
            if let CurveKind::Circle { r, .. } = c.kind {
                ok_radius(r)?;
            }
        }
        for c in &self.constraints {
            self.validate(&c.kind).map_err(|e| format!("constraint {}: {e}", c.id))?;
        }
        Ok(())
    }
}
