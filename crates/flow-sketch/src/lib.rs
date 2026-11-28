//! The sketcher of Datum Flow: the flow region drawn as lines, arcs and circles held by
//! constraints and dimensions, and its closed regions turned into Flow's shapes.
//!
//! The solving is SolidCraft's sketch solver (copied in `vendor/solidcraft`, the same one Datum
//! Mesh draws with). This crate is Flow's own thin layer over it: the commands the window sends,
//! undo, the picture the window draws, and the conversion to [`flow_core::model::Shape`]s whose
//! edges are named after the sketch curve they lie on, so boundaries follow their edges by name
//! when a dimension changes.
//!
//! Sketch coordinates are millimetres (as the solver is tuned for); Flow's model is metres.

use flow_core::model::{arc, Boundary, EdgeRef, Geom, Shape};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use solidcore_record::Vec2;
use solidcraft_sketch::{self as sc, ConstraintKind as K, CurveKind, Hold, Sketch, SolveReport};

/// Millimetres per metre.
const MM: f64 = 1e3;
/// Two points closer than this (mm) are one point.
const MERGE: f64 = 1e-6;
/// Undo steps kept.
const UNDO: usize = 200;

/// Metres to the nanometre, so the solver's round-off does not become coordinates.
fn nm(x: f64) -> f64 { (x * 1e9).round() / 1e9 }
fn v(p: [f64; 2]) -> Vec2 { Vec2::new(p[0], p[1]) }
fn a(p: Vec2) -> [f64; 2] { [p.x, p.y] }
fn dist(p: Vec2, q: Vec2) -> f64 { (p.x - q.x).hypot(p.y - q.y) }

/// One edit from the window. Positions and lengths are in mm, angles in radians.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Cmd {
    /// Lines joined end to end; a last point on the first closes the chain.
    Line { pts: Vec<[f64; 2]> },
    /// A rectangle from two opposite corners, kept square to the axes.
    Rect { a: [f64; 2], b: [f64; 2] },
    Circle { c: [f64; 2], r: f64 },
    /// An arc from `a` to `b` through `through`.
    Arc { a: [f64; 2], b: [f64; 2], through: [f64; 2] },
    /// A geometric constraint on the named points and curves: coincident, point_on, horizontal,
    /// vertical, parallel, perpendicular, collinear, tangent, equal, concentric, midpoint, fix.
    Constrain { kind: String, ids: Vec<String> },
    /// A dimension: length (a line, or two points), distance_x, distance_y, point_line, radius,
    /// diameter, angle. With no value it takes the size as drawn.
    Dimension { kind: String, ids: Vec<String>, value: Option<f64> },
    /// A dimension's new value.
    SetValue { id: String, value: f64 },
    /// A dimension made a measurement only (driven) or driving again.
    SetDriven { id: String, driven: bool },
    /// A point dragged towards `to`, as far as the constraints let it go.
    Drag { id: String, to: [f64; 2] },
    /// Curves, points or constraints removed (with what depends on them).
    Delete { ids: Vec<String> },
    /// Curves made construction lines (left out of the region) or drawn again.
    Construction { ids: Vec<String>, on: bool },
    Undo,
    Redo,
}

/// An open sketch with its undo history.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub sk: Sketch,
    undo: Vec<Sketch>,
    redo: Vec<Sketch>,
    report: Option<SolveReport>,
}

impl Session {
    pub fn new() -> Self { Self::from_sketch(Sketch::new()) }

    pub fn from_sketch(sk: Sketch) -> Self {
        let mut s = Session { sk, ..Default::default() };
        s.solve();
        s
    }

    /// The sketch as stored in the `.dflow` file.
    pub fn to_value(&self) -> Value { serde_json::to_value(&self.sk).unwrap_or(Value::Null) }

    pub fn from_value(v: &Value) -> Result<Self, String> {
        let sk: Sketch = serde_json::from_value(v.clone()).map_err(|e| format!("the stored sketch could not be read: {e}"))?;
        Ok(Self::from_sketch(sk))
    }

    fn solve(&mut self) -> bool {
        let r = sc::solve(&mut self.sk);
        let ok = r.ok();
        self.report = Some(r);
        ok
    }

    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }

    /// Apply one edit. On an error the sketch is as it was.
    pub fn apply(&mut self, cmd: Cmd) -> Result<(), String> {
        match cmd {
            Cmd::Undo => {
                let prev = self.undo.pop().ok_or("Nothing to undo in the sketch.")?;
                self.redo.push(std::mem::replace(&mut self.sk, prev));
                self.solve();
                return Ok(());
            }
            Cmd::Redo => {
                let next = self.redo.pop().ok_or("Nothing to redo in the sketch.")?;
                self.undo.push(std::mem::replace(&mut self.sk, next));
                self.solve();
                return Ok(());
            }
            _ => {}
        }
        let before = self.sk.clone();
        let old = self.sk.driving_values();
        let drag = matches!(cmd, Cmd::Drag { .. });
        let value = matches!(cmd, Cmd::SetValue { .. });
        let res = self.run(cmd, &old);
        let res = res.and_then(|_| {
            if drag {
                return Ok(());
            }
            let r = if value { sc::solve_after_edit(&mut self.sk, &old, None) } else { sc::solve(&mut self.sk) };
            let ok = r.ok() && r.folded.is_empty();
            let failing = r.failing.clone();
            self.report = Some(r);
            if ok {
                Ok(())
            } else {
                Err(format!("The sketch cannot meet that: it conflicts with {}.", self.names(&failing)))
            }
        });
        match res {
            Ok(()) => {
                self.undo.push(before);
                if self.undo.len() > UNDO {
                    self.undo.remove(0);
                }
                self.redo.clear();
                Ok(())
            }
            Err(e) => {
                self.sk = before;
                self.solve();
                Err(e)
            }
        }
    }

    /// Constraint ids in words, for messages.
    fn names(&self, ids: &[String]) -> String {
        let words: Vec<String> = ids.iter().take(4).map(|id| self.sk.constraints.iter().find(|c| &c.id == id).map(|c| format!("{} ({id})", kind_name(&c.kind))).unwrap_or(id.clone())).collect();
        if words.is_empty() { "other constraints".into() } else { words.join(", ") }
    }

    /// Give curve `old` the name `new` (an edge's name in the model). False when the name cannot
    /// be used: empty, too long, with a dot, or already the name of something else.
    pub fn rename_curve(&mut self, old: &str, new: &str) -> bool {
        let new = new.trim();
        if old == new {
            return true;
        }
        let taken = self.sk.points.iter().any(|p| p.id == new) || self.sk.curves.iter().any(|c| c.id == new) || self.sk.constraints.iter().any(|c| c.id == new);
        if new.is_empty() || new.chars().count() > 60 || new.contains('.') || taken {
            return false;
        }
        match self.sk.curves.iter_mut().find(|c| c.id == old) {
            Some(c) => {
                c.id = new.to_string();
                true
            }
            None => false,
        }
    }

    /// An existing point at `p` (mm), if any.
    fn point_at(&self, p: [f64; 2]) -> Option<usize> {
        self.sk.points.iter().position(|q| (q.pos.x - p[0]).hypot(q.pos.y - p[1]) < MERGE)
    }

    fn line(&mut self, p: [f64; 2], q: [f64; 2]) -> Result<usize, String> {
        if (p[0] - q[0]).hypot(p[1] - q[1]) < MERGE {
            return Err("A line needs two different ends.".into());
        }
        let (ia, ib) = (self.point_at(p), self.point_at(q));
        let l = self.sk.add_line(v(p), v(q), ia, ib, None).map_err(|e| e.to_string())?;
        // Drawn square to the axes: kept so.
        let tol = 1e-9 * (1.0 + p[0].abs().max(p[1].abs()).max(q[0].abs()).max(q[1].abs()));
        if (p[1] - q[1]).abs() <= tol {
            self.sk.add_constraint(K::Horizontal { l }, None).map_err(|e| e.to_string())?;
        } else if (p[0] - q[0]).abs() <= tol {
            self.sk.add_constraint(K::Vertical { l }, None).map_err(|e| e.to_string())?;
        }
        Ok(l)
    }

    fn point(&self, id: &str) -> Result<usize, String> { self.sk.point_index(id).ok_or_else(|| format!("There is no point {id} in the sketch.")) }
    fn curve(&self, id: &str) -> Result<usize, String> { self.sk.curve_index(id).ok_or_else(|| format!("There is no curve {id} in the sketch.")) }
    fn is_line(&self, c: usize) -> bool { matches!(self.sk.curves[c].kind, CurveKind::Line { .. }) }
    fn is_round(&self, c: usize) -> bool { matches!(self.sk.curves[c].kind, CurveKind::Circle { .. } | CurveKind::Arc { .. }) }

    fn run(&mut self, cmd: Cmd, old: &sc::DrivingValues) -> Result<(), String> {
        let err = |e: sc::SketchError| e.to_string();
        match cmd {
            Cmd::Line { pts } => {
                if pts.len() < 2 {
                    return Err("A line needs two points.".into());
                }
                for w in pts.windows(2) {
                    self.line(w[0], w[1])?;
                }
            }
            Cmd::Rect { a: p, b: q } => {
                if (p[0] - q[0]).abs() < MERGE || (p[1] - q[1]).abs() < MERGE {
                    return Err("A rectangle needs a width and a height.".into());
                }
                let c = [p, [q[0], p[1]], q, [p[0], q[1]]];
                for i in 0..4 {
                    self.line(c[i], c[(i + 1) % 4])?;
                }
            }
            Cmd::Circle { c, r } => {
                let ic = self.point_at(c);
                self.sk.add_circle(v(c), r, ic, None).map_err(err)?;
            }
            Cmd::Arc { a: p, b: q, through: t } => {
                let bulge = flow_core::model::bulge_through(p, q, t).filter(|b| *b != 0.0).ok_or("Those three points do not make an arc.")?;
                let (c, _, _, th) = arc(p, q, bulge);
                // The solver's arcs run counter-clockwise.
                let (s, e) = if th > 0.0 { (p, q) } else { (q, p) };
                let (is, ie) = (self.point_at(s), self.point_at(e));
                let i = self.sk.add_arc(v(c), v(s), v(e), [None, is, ie], None).map_err(err)?;
                self.sk.curves[i].reversed = th < 0.0;
            }
            Cmd::Constrain { kind, ids } => {
                let k = self.geometric(&kind, &ids)?;
                self.sk.add_constraint(k, None).map_err(err)?;
            }
            Cmd::Dimension { kind, ids, value } => {
                let k = self.dimension(&kind, &ids, value)?;
                self.sk.add_constraint(k, None).map_err(err)?;
            }
            Cmd::SetValue { id, value } => {
                let c = self.sk.constraints.iter_mut().find(|c| c.id == id).ok_or_else(|| format!("There is no dimension {id}."))?;
                if c.driven {
                    return Err(format!("{id} only measures; make it driving to change it."));
                }
                if !(value.is_finite() && value > 0.0 || matches!(c.kind, K::Angle { .. } | K::LineAngle { .. }) && value.is_finite()) {
                    return Err("A size must be a number above zero.".into());
                }
                set_value(&mut c.kind, value).ok_or_else(|| format!("{id} is not a dimension."))?;
            }
            Cmd::SetDriven { id, driven } => {
                let i = self.sk.constraints.iter().position(|c| c.id == id).ok_or_else(|| format!("There is no dimension {id}."))?;
                if self.sk.constraints[i].kind.value().is_none() {
                    return Err(format!("{id} is not a dimension."));
                }
                self.sk.constraints[i].driven = driven;
                if !driven {
                    // Driving again at the size it measures now.
                    if let Some(m) = sc::measure_dimension(&self.sk, &self.sk.constraints[i].kind.clone()) {
                        set_value(&mut self.sk.constraints[i].kind, m);
                    }
                }
            }
            Cmd::Drag { id, to } => {
                let p = self.point(&id)?;
                let span = self.extent().max(1.0);
                let moved = sc::move_point_towards(&mut self.sk, p, v(to), span, None, |_, _| true);
                let r = sc::solve_holding(&mut self.sk, &Hold { points: vec![p], radii: vec![] });
                let ok = r.ok();
                self.report = Some(r);
                if !moved && !ok {
                    return Err("That point is held by its constraints.".into());
                }
                let _ = old;
            }
            Cmd::Delete { ids } => {
                let cons: Vec<&String> = ids.iter().filter(|id| self.sk.constraints.iter().any(|c| &c.id == *id)).collect();
                let gone: std::collections::BTreeSet<String> = cons.into_iter().cloned().collect();
                self.sk.constraints.retain(|c| !gone.contains(&c.id));
                let curves: Vec<usize> = ids.iter().filter_map(|id| self.sk.curve_index(id)).collect();
                let points: Vec<usize> = ids.iter().filter_map(|id| self.sk.point_index(id)).filter(|p| *p != 0).collect();
                if gone.is_empty() && curves.is_empty() && points.is_empty() {
                    return Err("Nothing to delete: pick curves, points or constraints.".into());
                }
                // Points first by id, since removing curves renumbers them.
                let pids: Vec<String> = points.iter().map(|p| self.sk.points[*p].id.clone()).collect();
                self.sk.remove_curves(&curves);
                let points: Vec<usize> = pids.iter().filter_map(|id| self.sk.point_index(id)).collect();
                self.sk.remove_points(&points);
            }
            Cmd::Construction { ids, on } => {
                for id in &ids {
                    let c = self.curve(id)?;
                    self.sk.curves[c].construction = on;
                }
            }
            Cmd::Undo | Cmd::Redo => unreachable!(),
        }
        Ok(())
    }

    fn geometric(&self, kind: &str, ids: &[String]) -> Result<K, String> {
        let need = |n: usize| if ids.len() == n { Ok(()) } else { Err(format!("{} needs {n} items picked.", word(kind))) };
        let two_curves = |s: &Self| -> Result<(usize, usize), String> {
            need(2)?;
            Ok((s.curve(&ids[0])?, s.curve(&ids[1])?))
        };
        Ok(match kind {
            "coincident" => {
                need(2)?;
                K::Coincident { p: self.point(&ids[0])?, q: self.point(&ids[1])? }
            }
            "point_on" => {
                need(2)?;
                K::PointOnCurve { p: self.point(&ids[0])?, c: self.curve(&ids[1])? }
            }
            "horizontal" | "vertical" => {
                let h = kind == "horizontal";
                match ids.len() {
                    1 => {
                        let l = self.curve(&ids[0])?;
                        if !self.is_line(l) {
                            return Err(format!("{} applies to a line.", word(kind)));
                        }
                        if h { K::Horizontal { l } } else { K::Vertical { l } }
                    }
                    _ => {
                        need(2)?;
                        let (p, q) = (self.point(&ids[0])?, self.point(&ids[1])?);
                        if h { K::HorizontalPoints { p, q } } else { K::VerticalPoints { p, q } }
                    }
                }
            }
            "parallel" | "perpendicular" | "collinear" => {
                let (a, b) = two_curves(self)?;
                if !self.is_line(a) || !self.is_line(b) {
                    return Err(format!("{} applies to two lines.", word(kind)));
                }
                match kind {
                    "parallel" => K::Parallel { a, b },
                    "perpendicular" => K::Perpendicular { a, b },
                    _ => K::Collinear { a, b },
                }
            }
            "tangent" => {
                let (a, b) = two_curves(self)?;
                K::Tangent { a, b }
            }
            "equal" => {
                let (a, b) = two_curves(self)?;
                K::Equal { a, b }
            }
            "concentric" => {
                let (a, b) = two_curves(self)?;
                if !self.is_round(a) || !self.is_round(b) {
                    return Err("Concentric applies to two circles or arcs.".into());
                }
                K::Concentric { a, b }
            }
            "midpoint" => {
                need(2)?;
                K::Midpoint { p: self.point(&ids[0])?, l: self.curve(&ids[1])? }
            }
            "fix" => {
                need(1)?;
                K::Fix { p: self.point(&ids[0])? }
            }
            _ => return Err(format!("There is no constraint called {kind}.")),
        })
    }

    fn dimension(&self, kind: &str, ids: &[String], value: Option<f64>) -> Result<K, String> {
        let need = |n: usize| if ids.len() == n { Ok(()) } else { Err(format!("{} needs {n} items picked.", word(kind))) };
        let k = match kind {
            "length" if ids.len() == 1 => {
                let l = self.curve(&ids[0])?;
                if !self.is_line(l) {
                    return Err("A length is of a line; use a radius for a circle or an arc.".into());
                }
                K::Length { l, value: 1.0 }
            }
            "length" | "distance_x" | "distance_y" => {
                need(2)?;
                let (p, q) = (self.point(&ids[0])?, self.point(&ids[1])?);
                match kind {
                    "length" => K::Distance { p, q, value: 1.0 },
                    "distance_x" => K::DistanceX { p, q, value: 1.0 },
                    _ => K::DistanceY { p, q, value: 1.0 },
                }
            }
            "point_line" => {
                need(2)?;
                K::PointLineDistance { p: self.point(&ids[0])?, l: self.curve(&ids[1])?, value: 1.0 }
            }
            "radius" | "diameter" => {
                need(1)?;
                let c = self.curve(&ids[0])?;
                if !self.is_round(c) {
                    return Err(format!("A {kind} is of a circle or an arc."));
                }
                if kind == "radius" { K::Radius { c, value: 1.0 } } else { K::Diameter { c, value: 1.0 } }
            }
            "angle" => {
                need(2)?;
                let (a, b) = (self.curve(&ids[0])?, self.curve(&ids[1])?);
                if !self.is_line(a) || !self.is_line(b) {
                    return Err("An angle is between two lines.".into());
                }
                K::Angle { a, b, value: 1.0, flip: false }
            }
            _ => return Err(format!("There is no dimension called {kind}.")),
        };
        let mut k = k;
        let drawn = sc::measure_dimension(&self.sk, &k).ok_or("That size cannot be measured as drawn.")?;
        set_value(&mut k, value.unwrap_or(drawn));
        Ok(k)
    }

    /// The sketch's size (mm), for drag steps.
    fn extent(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &self.sk.points {
            lo = [lo[0].min(p.pos.x), lo[1].min(p.pos.y)];
            hi = [hi[0].max(p.pos.x), hi[1].max(p.pos.y)];
        }
        if lo[0] > hi[0] { 0.0 } else { (hi[0] - lo[0]).hypot(hi[1] - lo[1]) }
    }

    /// What the window draws: points, curves as polylines, constraints, dimensions laid out
    /// for `px` mm per screen pixel, and the solve's state.
    pub fn view(&self, px: f64) -> Value {
        let sk = &self.sk;
        let r = self.report.as_ref();
        let det_p = |i: usize| r.and_then(|r| r.point_determined.get(i).copied()).unwrap_or(false);
        let det_c = |i: usize| r.and_then(|r| r.curve_determined.get(i).copied()).unwrap_or(false);
        let points: Vec<Value> = sk.points.iter().enumerate().map(|(i, p)| json!({ "id": p.id, "at": a(p.pos), "fixed": p.fixed || i == 0, "done": det_p(i) })).collect();
        let curves: Vec<Value> = sk
            .curves
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (kind, pts, ends): (&str, Vec<[f64; 2]>, Vec<&str>) = match c.kind {
                    CurveKind::Line { a: p, b: q } => ("line", vec![a(sk.points[p].pos), a(sk.points[q].pos)], vec![&sk.points[p].id, &sk.points[q].id]),
                    CurveKind::Circle { c: cc, r } => {
                        let o = sk.points[cc].pos;
                        ("circle", (0..=64).map(|k| { let t = k as f64 / 64.0 * std::f64::consts::TAU; [o.x + r * t.cos(), o.y + r * t.sin()] }).collect(), vec![&sk.points[cc].id])
                    }
                    CurveKind::Arc { c: cc, a: p, b: q } => {
                        let (o, s, e) = (sk.points[cc].pos, sk.points[p].pos, sk.points[q].pos);
                        let rr = dist(o, s);
                        let t0 = (s.y - o.y).atan2(s.x - o.x);
                        let mut sw = (e.y - o.y).atan2(e.x - o.x) - t0;
                        if sw <= 0.0 {
                            sw += std::f64::consts::TAU;
                        }
                        ("arc", (0..=32).map(|k| { let t = t0 + sw * k as f64 / 32.0; [o.x + rr * t.cos(), o.y + rr * t.sin()] }).collect(), vec![&sk.points[cc].id, &sk.points[p].id, &sk.points[q].id])
                    }
                    _ => ("other", vec![], vec![]),
                };
                json!({ "id": c.id, "kind": kind, "pts": pts, "points": ends, "construction": c.construction, "done": det_c(i) })
            })
            .collect();
        let centre = {
            let n = sk.points.len().max(1) as f64;
            sk.points.iter().fold(Vec2::new(0.0, 0.0), |a, p| a + p.pos) * (1.0 / n)
        };
        let half = |s: &str| Vec2::new(px * (3.6 * s.chars().count() as f64 + 4.0), px * 8.0);
        let cons: Vec<Value> = sk
            .constraints
            .iter()
            .map(|c| {
                let value = c.kind.value();
                let mut o = json!({ "id": c.id, "kind": kind_name(&c.kind), "driven": c.driven, "value": value, "on": self.anchor(&c.kind) });
                if value.is_some() {
                    let text = dim_text(&c.kind, value.unwrap_or(0.0));
                    if let Some(f) = sc::dim_frame(sk, &c.kind) {
                        // Placed by itself, a linear dimension goes on the side away from the middle.
                        let place = c.text.or_else(|| sc::default_text(&f, centre, px));
                        let lay = sc::dim_layout(&f, place, px, half(&text));
                        o["lines"] = json!(lay.lines.iter().map(|l| l.iter().map(|p| a(*p)).collect::<Vec<_>>()).collect::<Vec<_>>());
                        o["arrows"] = json!(lay.arrows.iter().map(|(t, d)| [a(*t), a(*d)]).collect::<Vec<_>>());
                        o["text"] = json!(a(lay.text));
                    }
                    o["label"] = json!(text);
                }
                o
            })
            .collect();
        let (status, dof, failing) = match r {
            Some(r) if r.ok() => (if r.dof == 0 { "fully defined" } else { "solved" }, r.dof, vec![]),
            Some(r) => ("conflict", r.dof, r.failing.clone()),
            None => ("not solved", 0, vec![]),
        };
        let regions = sc::find_profiles(sk).len();
        json!({
            "points": points, "curves": curves, "constraints": cons,
            "status": status, "dof": dof, "failing": failing, "regions": regions,
            "undo": self.can_undo(), "redo": self.can_redo(),
        })
    }

    /// Where a constraint's mark goes (mm): the middle of what it holds.
    fn anchor(&self, k: &K) -> Option<[f64; 2]> {
        let sk = &self.sk;
        let mid = |c: usize| -> Option<Vec2> {
            Some(match sk.curves.get(c)?.kind {
                CurveKind::Line { a: p, b: q } => (sk.points[p].pos + sk.points[q].pos) * 0.5,
                CurveKind::Circle { c, r } => sk.points[c].pos + Vec2::new(r, 0.0),
                CurveKind::Arc { a: p, .. } => sk.points[p].pos,
                _ => return None,
            })
        };
        let pt = |p: usize| sk.points.get(p).map(|p| p.pos);
        let at = match *k {
            K::Horizontal { l } | K::Vertical { l } => mid(l),
            K::Coincident { p, .. } | K::Fix { p } | K::PointOnCurve { p, .. } | K::Midpoint { p, .. } => pt(p),
            K::HorizontalPoints { p, q } | K::VerticalPoints { p, q } => Some((pt(p)? + pt(q)?) * 0.5),
            K::Parallel { a: c, .. } | K::Perpendicular { a: c, .. } | K::Collinear { a: c, .. } | K::Tangent { a: c, .. } | K::Equal { a: c, .. } | K::Concentric { a: c, .. } => mid(c),
            _ => None,
        };
        at.map(a)
    }

    /// The closed regions as Flow shapes (metres): an outline per region, its holes as holes.
    /// Each edge is named after the sketch curve it lies on.
    pub fn outline(&self) -> Result<Vec<Shape>, String> {
        let search = sc::find_profiles_checked(&self.sk);
        if search.incomplete {
            return Err("The sketch is too large to find all its regions; split it or remove curves.".into());
        }
        if search.profiles.is_empty() {
            return Err("The sketch has no closed region yet: join the curves into a loop.".into());
        }
        let mut out: Vec<Shape> = vec![];
        for pr in &search.profiles {
            let rg = serde_json::to_value(&pr.region).map_err(|e| e.to_string())?;
            if let Some(s) = rg.get("outer").and_then(|l| self.shape_of(l, false)) {
                out.push(s);
            }
            for h in rg.get("holes").and_then(Value::as_array).into_iter().flatten() {
                if let Some(s) = self.shape_of(h, true) {
                    out.push(s);
                }
            }
        }
        // A loop that is a hole of one region and the outline of another (a ring with a disc in
        // its hole) is kept once: as the hole, since the flow is around it.
        let holes: Vec<Geom> = out.iter().filter(|s| s.hole).map(|s| s.geom.clone()).collect();
        out.retain(|s| s.hole || !holes.contains(&s.geom));
        for (i, s) in out.iter_mut().enumerate() {
            s.id = i as u32 + 1;
            s.name = if s.hole { format!("Body {}", i + 1) } else { format!("Region {}", i + 1) };
        }
        Ok(out)
    }

    /// One loop of a region (its JSON form) as a shape.
    fn shape_of(&self, lp: &Value, hole: bool) -> Option<Shape> {
        let segs = lp.get("segs")?.as_array()?;
        let k = 1.0 / MM;
        let p2 = |v: &Value| -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) };
        let m = |p: [f64; 2]| [nm(p[0] * k), nm(p[1] * k)];
        if segs.len() == 1 && segs[0].get("type")?.as_str()? == "arc" && (segs[0].get("sweep")?.as_f64()?.abs() - std::f64::consts::TAU).abs() < 1e-9 {
            let c = p2(segs[0].get("center")?)?;
            let r = segs[0].get("radius")?.as_f64()?;
            let name = self.curve_at([c[0] + r, c[1]]).unwrap_or_default();
            return Some(Shape { id: 0, name: String::new(), hole, geom: Geom::Circle { c: m(c), r: nm(r * k) }, edges: vec![name] });
        }
        let (mut pts, mut bulge, mut edges) = (vec![], vec![], vec![]);
        for sg in segs {
            match sg.get("type")?.as_str()? {
                "line" => {
                    let (p, q) = (p2(sg.get("a")?)?, p2(sg.get("b")?)?);
                    pts.push(m(p));
                    bulge.push(0.0);
                    edges.push(self.curve_at([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]).unwrap_or_default());
                }
                "arc" => {
                    let (c, r, a0, sw) = (p2(sg.get("center")?)?, sg.get("radius")?.as_f64()?, sg.get("start")?.as_f64()?, sg.get("sweep")?.as_f64()?);
                    let tm = a0 + sw / 2.0;
                    let name = self.curve_at([c[0] + r * tm.cos(), c[1] + r * tm.sin()]).unwrap_or_default();
                    // An arc past a half turn is split in two, so each bulge stays below 1.
                    let n = if sw.abs() > std::f64::consts::PI * 0.99 { 2 } else { 1 };
                    for i in 0..n {
                        let t = a0 + sw * i as f64 / n as f64;
                        pts.push(m([c[0] + r * t.cos(), c[1] + r * t.sin()]));
                        bulge.push((sw / n as f64 / 4.0).tan());
                        edges.push(name.clone());
                    }
                }
                _ => return None,
            }
        }
        (pts.len() >= 3).then_some(Shape { id: 0, name: String::new(), hole, geom: Geom::Poly { pts, bulge }, edges })
    }

    /// The id of the drawn curve through `p` (mm).
    fn curve_at(&self, p: [f64; 2]) -> Option<String> {
        let sk = &self.sk;
        let p = v(p);
        let tol = 1e-6 * (1.0 + self.extent());
        let mut best: Option<(f64, &str)> = None;
        for c in sk.curves.iter().filter(|c| !c.construction && !c.centerline) {
            let d = match c.kind {
                CurveKind::Line { a: i, b: j } => {
                    let (s, e) = (sk.points[i].pos, sk.points[j].pos);
                    let d = e - s;
                    let t = (((p - s).x * d.x + (p - s).y * d.y) / (d.x * d.x + d.y * d.y)).clamp(0.0, 1.0);
                    dist(p, s + d * t)
                }
                CurveKind::Circle { c, r } => (dist(p, sk.points[c].pos) - r).abs(),
                CurveKind::Arc { c, a: i, .. } => {
                    let o = sk.points[c].pos;
                    (dist(p, o) - dist(o, sk.points[i].pos)).abs()
                }
                _ => continue,
            };
            if d < tol && best.is_none_or(|b| d < b.0) {
                best = Some((d, &c.id));
            }
        }
        best.map(|b| b.1.to_string())
    }

    /// A sketch drawn from existing shapes (metres): their sides as lines and arcs, circles as
    /// circles, joined where they meet. Each shape's edge names become the curve names, so
    /// boundaries keep their edges (see [`follow`]): returned is the shapes renamed to match.
    pub fn seed(shapes: &[Shape]) -> Result<(Self, Vec<Shape>), String> {
        let mut s = Session::new();
        if shapes.is_empty() {
            return Ok((s, vec![]));
        }
        let mut renamed = shapes.to_vec();
        let mm = |p: [f64; 2]| [p[0] * MM, p[1] * MM];
        for (si, sh) in shapes.iter().enumerate() {
            let mut names = vec![];
            match &sh.geom {
                Geom::Circle { c, r } => {
                    let ic = s.point_at(mm(*c));
                    let i = s.sk.add_circle(v(mm(*c)), r * MM, ic, None).map_err(|e| e.to_string())?;
                    names.push(s.sk.curves[i].id.clone());
                }
                Geom::Poly { pts, bulge } => {
                    let n = pts.len();
                    for i in 0..n {
                        let (p, q) = (mm(pts[i]), mm(pts[(i + 1) % n]));
                        let b = bulge.get(i).copied().unwrap_or(0.0);
                        let c = if b.abs() < 1e-12 {
                            s.line(p, q)?
                        } else {
                            let t = flow_core::model::arc_mid(pts[i], pts[(i + 1) % n], b);
                            s.run(Cmd::Arc { a: p, b: q, through: mm(t) }, &Default::default())?;
                            s.sk.curves.len() - 1
                        };
                        names.push(s.sk.curves[c].id.clone());
                    }
                }
            }
            // The edges keep their names where the sketch can use them as curve names.
            for (k, n) in names.iter_mut().enumerate() {
                if let Some(want) = sh.edges.get(k) {
                    if s.rename_curve(n, want) {
                        *n = want.trim().to_string();
                    }
                }
            }
            renamed[si].edges = names;
        }
        if !s.solve() {
            return Err("The shapes could not be drawn as a sketch.".into());
        }
        // Drawn from shapes, the history starts here.
        s.undo.clear();
        Ok((s, renamed))
    }
}

/// The sketcher open on a model: the session and the model's shapes as the sketch names their
/// edges, so boundaries can follow them when the sketch is finished.
#[derive(Clone, Debug)]
pub struct SketchMode {
    pub session: Session,
    base: Vec<Shape>,
}

impl SketchMode {
    /// Open the sketcher: the stored sketch when its region is still the model's shapes, else a
    /// new sketch drawn from the shapes (an empty one for an empty model).
    pub fn open(m: &flow_core::model::Model) -> Result<Self, String> {
        if let Some(v) = &m.sketch {
            if let Ok(mut s) = Session::from_value(v) {
                if let Ok(o) = s.outline() {
                    if same_shapes(&o, &m.shapes) {
                        // Edges renamed in the model since: their curves take the new names.
                        let mut base = m.shapes.clone();
                        for (sh, b) in o.iter().zip(base.iter_mut()) {
                            for (k, curve) in sh.edges.iter().enumerate() {
                                if let Some(want) = b.edges.get_mut(k) {
                                    if !s.rename_curve(curve, want) {
                                        *want = curve.clone();
                                    }
                                }
                            }
                        }
                        return Ok(SketchMode { session: s, base });
                    }
                }
            }
        }
        let (session, base) = Session::seed(&m.shapes)?;
        Ok(SketchMode { session, base })
    }

    /// Finish: the edit that puts the sketch's region in the model, and the boundaries that lost
    /// all their edges (kept, with none, to be repaired).
    pub fn finish(&self, m: &flow_core::model::Model) -> Result<(flow_core::doc::Op, Vec<String>), String> {
        let mut shapes = self.session.outline()?;
        // Shapes and boundaries share one counter of ids.
        let first = m.boundaries.iter().map(|b| b.id).max().unwrap_or(0);
        for (i, s) in shapes.iter_mut().enumerate() {
            s.id = first + 1 + i as u32;
        }
        let (boundaries, lost) = follow(&self.base, &m.boundaries, &shapes);
        Ok((flow_core::doc::Op::SetSketch { sketch: Some(self.session.to_value()), shapes, boundaries }, lost))
    }
}

/// The same region: the same outlines and holes, in order, to a nanometre.
fn same_shapes(a: &[Shape], b: &[Shape]) -> bool {
    let close = |x: &[f64], y: &[f64]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| (p - q).abs() <= 1e-9);
    let flat = |g: &Geom| -> Vec<f64> {
        match g {
            Geom::Circle { c, r } => vec![c[0], c[1], *r],
            Geom::Poly { pts, bulge } => pts.iter().flat_map(|p| [p[0], p[1]]).chain(bulge.iter().copied()).collect(),
        }
    };
    a.len() == b.len() && a.iter().zip(b).all(|(s, t)| s.hole == t.hole && matches!((&s.geom, &t.geom), (Geom::Circle { .. }, Geom::Circle { .. }) | (Geom::Poly { .. }, Geom::Poly { .. })) && close(&flat(&s.geom), &flat(&t.geom)))
}

/// The sketch dimensions parameters can drive (`dim:<id>`), in SI (metres, radians).
pub fn dim_targets(m: &flow_core::model::Model) -> Vec<flow_core::params::Target> {
    let Some(sk) = m.sketch.as_ref().and_then(|v| serde_json::from_value::<Sketch>(v.clone()).ok()) else { return vec![] };
    let curve = |i: usize| sk.curves.get(i).map(|c| c.id.clone()).unwrap_or_default();
    let point = |i: usize| sk.points.get(i).map(|p| p.id.clone()).unwrap_or_default();
    sk.constraints
        .iter()
        .filter(|c| !c.driven)
        .filter_map(|c| {
            let v = c.kind.value()?;
            let (what, on, angle) = match c.kind {
                K::Length { l, .. } => ("length", curve(l), false),
                K::Distance { p, q, .. } => ("distance", format!("{} to {}", point(p), point(q)), false),
                K::DistanceX { p, q, .. } => ("distance along x", format!("{} to {}", point(p), point(q)), false),
                K::DistanceY { p, q, .. } => ("distance along y", format!("{} to {}", point(p), point(q)), false),
                K::PointLineDistance { p, l, .. } => ("distance", format!("{} to {}", point(p), curve(l)), false),
                K::Radius { c, .. } => ("radius", curve(c), false),
                K::Diameter { c, .. } => ("diameter", curve(c), false),
                K::Angle { a, b, .. } => ("angle", format!("{} and {}", curve(a), curve(b)), true),
                _ => return None,
            };
            Some(flow_core::params::Target {
                id: format!("dim:{}", c.id),
                label: format!("Sketch: {what} of {on} ({})", c.id),
                kind: if angle { "angle".into() } else { "len".into() },
                value: if angle { v } else { v / MM },
            })
        })
        .collect()
}

/// The model with every use of its parameters worked out, sketch dimensions included: the
/// sketch is solved for the new sizes and its region becomes the shapes, boundaries kept on
/// their edges.
pub fn with_params(m: &flow_core::model::Model) -> Result<flow_core::model::Model, String> {
    let mut m = m.clone();
    flow_core::params::apply(&mut m, true)?;
    let dims: Vec<(String, f64)> = m
        .uses
        .iter()
        .filter_map(|u| u.target.strip_prefix("dim:").map(|id| (id.to_string(), u.expr.clone())))
        .map(|(id, e)| flow_core::params::eval(&e, &m.params).map(|x| (id, x)))
        .collect::<Result<_, _>>()?;
    if dims.is_empty() {
        return Ok(m);
    }
    if m.sketch.is_none() {
        return Err("Parameters drive sketch dimensions, but the model has no sketch.".into());
    }
    let mut sm = SketchMode::open(&m)?;
    let old = sm.session.sk.driving_values();
    let mut changed = false;
    for (id, x) in &dims {
        let c = sm.session.sk.constraints.iter_mut().find(|c| &c.id == id).ok_or_else(|| format!("The sketch no longer has the dimension {id}."))?;
        let angle = matches!(c.kind, K::Angle { .. } | K::LineAngle { .. });
        let v = if angle { *x } else { x * MM };
        if !(v.is_finite() && (angle || v > 0.0)) {
            return Err(format!("The sketch dimension {id} would be {x}: it must be above zero."));
        }
        if c.kind.value() != Some(v) {
            set_value(&mut c.kind, v);
            changed = true;
        }
    }
    if !changed {
        return Ok(m);
    }
    let r = sc::solve_after_edit(&mut sm.session.sk, &old, None);
    if !r.ok() || !r.folded.is_empty() {
        return Err(format!("The sketch cannot take those sizes: it conflicts with {}.", sm.session.names(&r.failing)));
    }
    sm.session.report = Some(r);
    let (op, _) = sm.finish(&m)?;
    let mut d = flow_core::doc::Doc::new(m);
    d.apply(op)?;
    Ok(d.m)
}

/// Boundaries moved onto new shapes by edge name: each boundary takes every new edge with the
/// name of one of its old edges. A boundary none of whose edges remain is kept with no edges
/// and listed, so the setup check can say it needs repair.
pub fn follow(old: &[Shape], boundaries: &[Boundary], new: &[Shape]) -> (Vec<Boundary>, Vec<String>) {
    let name_of = |r: &EdgeRef| old.iter().find(|s| s.id == r.shape).and_then(|s| s.edges.get(r.edge as usize)).cloned();
    let mut lost = vec![];
    let out = boundaries
        .iter()
        .map(|b| {
            let names: Vec<String> = b.edges.iter().filter_map(name_of).filter(|n| !n.is_empty()).collect();
            let mut edges: Vec<EdgeRef> = vec![];
            for s in new {
                for (i, n) in s.edges.iter().enumerate() {
                    if names.contains(n) {
                        edges.push(EdgeRef { shape: s.id, edge: i as u32 });
                    }
                }
            }
            if edges.is_empty() && !b.edges.is_empty() {
                lost.push(b.name.clone());
            }
            Boundary { edges, ..b.clone() }
        })
        .collect();
    (out, lost)
}

fn word(kind: &str) -> String {
    let w = kind.replace('_', " ");
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn kind_name(k: &K) -> &'static str {
    match k {
        K::Coincident { .. } => "coincident",
        K::PointOnCurve { .. } => "point_on",
        K::Horizontal { .. } | K::HorizontalPoints { .. } => "horizontal",
        K::Vertical { .. } | K::VerticalPoints { .. } => "vertical",
        K::Parallel { .. } => "parallel",
        K::Perpendicular { .. } => "perpendicular",
        K::Collinear { .. } => "collinear",
        K::Tangent { .. } => "tangent",
        K::Equal { .. } => "equal",
        K::Concentric { .. } => "concentric",
        K::Midpoint { .. } => "midpoint",
        K::Symmetric { .. } => "symmetric",
        K::Fix { .. } => "fix",
        K::Distance { .. } | K::Length { .. } => "length",
        K::DistanceX { .. } => "distance_x",
        K::DistanceY { .. } => "distance_y",
        K::PointLineDistance { .. } => "point_line",
        K::Radius { .. } => "radius",
        K::Diameter { .. } => "diameter",
        K::Angle { .. } | K::LineAngle { .. } => "angle",
        _ => "other",
    }
}

/// A dimension's text: mm to two decimals, angles in degrees.
fn dim_text(k: &K, value: f64) -> String {
    let t = |x: f64| { let s = format!("{x:.2}"); s.trim_end_matches('0').trim_end_matches('.').to_string() };
    match k {
        K::Angle { .. } | K::LineAngle { .. } => format!("{}°", t(value.to_degrees())),
        K::Radius { .. } => format!("R{}", t(value)),
        K::Diameter { .. } => format!("⌀{}", t(value)),
        _ => t(value),
    }
}

fn set_value(k: &mut K, x: f64) -> Option<()> {
    match k {
        K::Distance { value, .. } | K::DistanceX { value, .. } | K::DistanceY { value, .. } | K::PointLineDistance { value, .. } | K::Length { value, .. } | K::Radius { value, .. } | K::Diameter { value, .. } | K::Angle { value, .. } | K::LineAngle { value, .. } => {
            *value = x;
            Some(())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
