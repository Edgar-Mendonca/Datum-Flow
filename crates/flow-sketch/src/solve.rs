//! The sketch solver. Every constraint is written as one or two equations in the unknowns
//! (the coordinates of the points that may move, and the circles' radii); all of them are
//! solved together by damped Newton iterations (Levenberg–Marquardt: Levenberg 1944,
//! Marquardt 1963), starting from the sketch as drawn, so the geometry moves as little as it
//! must. Afterwards the rank of the equations' Jacobian gives the sizes still free, and its
//! null space which points and curves are fully defined.

// Dense matrix code reads best with indices.
#![allow(clippy::needless_range_loop)]

use crate::model::{ConstraintKind as K, CurveKind, Sketch, Vec2};
use std::f64::consts::PI;

#[derive(Clone, Debug, Default)]
pub struct SolveReport {
    pub solved: bool,
    /// Sizes still free (0: fully defined).
    pub dof: usize,
    /// Constraints not met after a failed solve.
    pub failing: Vec<String>,
    pub point_determined: Vec<bool>,
    pub curve_determined: Vec<bool>,
}
impl SolveReport {
    pub fn ok(&self) -> bool { self.solved }
}

/// Where each unknown lives: the variables of each point (x at the index, y after it) and of
/// each circle's radius.
struct Layout {
    pvar: Vec<Option<usize>>,
    rvar: Vec<Option<usize>>,
    n: usize,
}

fn layout(sk: &Sketch, hold: &[usize]) -> Layout {
    let mut fixed: Vec<bool> = sk.points.iter().map(|p| p.fixed).collect();
    fixed[0] = true;
    for c in &sk.constraints {
        if let K::Fix { p } = c.kind {
            fixed[p] = true;
        }
    }
    for h in hold {
        fixed[*h] = true;
    }
    let mut n = 0;
    let pvar = fixed
        .iter()
        .map(|f| {
            if *f {
                None
            } else {
                n += 2;
                Some(n - 2)
            }
        })
        .collect();
    let rvar = sk
        .curves
        .iter()
        .map(|c| {
            if matches!(c.kind, CurveKind::Circle { .. }) {
                n += 1;
                Some(n - 1)
            } else {
                None
            }
        })
        .collect();
    Layout { pvar, rvar, n }
}

/// The sketch at the unknowns `x`.
struct At<'a> {
    sk: &'a Sketch,
    lay: &'a Layout,
    x: &'a [f64],
}
impl At<'_> {
    fn p(&self, i: usize) -> Vec2 {
        match self.lay.pvar[i] {
            Some(v) => Vec2::new(self.x[v], self.x[v + 1]),
            None => self.sk.points[i].pos,
        }
    }
    /// A line's two ends.
    fn line(&self, l: usize) -> (Vec2, Vec2) {
        match self.sk.curves[l].kind {
            CurveKind::Line { a, b } => (self.p(a), self.p(b)),
            _ => (Vec2::default(), Vec2::default()),
        }
    }
    /// A circle's or an arc's centre and radius.
    fn round(&self, c: usize) -> (Vec2, f64) {
        match self.sk.curves[c].kind {
            CurveKind::Circle { c: k, r } => (self.p(k), self.lay.rvar[c].map(|v| self.x[v]).unwrap_or(r)),
            CurveKind::Arc { c: k, a, .. } => (self.p(k), self.p(k).dist(self.p(a))),
            _ => (Vec2::default(), 0.0),
        }
    }
    fn is_line(&self, c: usize) -> bool { matches!(self.sk.curves[c].kind, CurveKind::Line { .. }) }
}

/// Distance from `p` to the line through `a` and `b` (signed: positive to the left).
fn to_line(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let d = b - a;
    let l = d.len();
    if l < 1e-300 { p.dist(a) } else { d.cross(p - a) / l }
}
/// The angle from direction `u` to `v` (−π to π).
fn turn(u: Vec2, v: Vec2) -> f64 { u.cross(v).atan2(u.dot(v)) }

/// What a dimension measures at `x` (mm, radians).
fn measure(s: &At, k: &K) -> Option<f64> {
    Some(match *k {
        K::Distance { p, q, .. } => s.p(p).dist(s.p(q)),
        K::DistanceX { p, q, .. } => (s.p(q).x - s.p(p).x).abs(),
        K::DistanceY { p, q, .. } => (s.p(q).y - s.p(p).y).abs(),
        K::PointLineDistance { p, l, .. } => {
            let (a, b) = s.line(l);
            to_line(s.p(p), a, b).abs()
        }
        K::Length { l, .. } => {
            let (a, b) = s.line(l);
            a.dist(b)
        }
        K::LineAngle { l, .. } => {
            let (a, b) = s.line(l);
            (b - a).angle()
        }
        K::Radius { c, .. } => s.round(c).1,
        K::Diameter { c, .. } => 2.0 * s.round(c).1,
        K::Angle { a, b, flip, .. } => {
            let ((a0, a1), (b0, b1)) = (s.line(a), s.line(b));
            let t = turn(a1 - a0, b1 - b0).abs();
            if flip { PI - t } else { t }
        }
        _ => return None,
    })
}

/// The equations of one constraint at `x`, each zero when it holds. `scale` turns angles and
/// ratios into lengths, so every equation is in mm.
fn equations(s: &At, k: &K, scale: f64, out: &mut Vec<f64>) {
    let unit = |v: Vec2| v.unit().unwrap_or(Vec2::new(1.0, 0.0));
    match *k {
        K::Coincident { p, q } => {
            let d = s.p(p) - s.p(q);
            out.extend([d.x, d.y]);
        }
        K::PointOnCurve { p, c } => {
            if s.is_line(c) {
                let (a, b) = s.line(c);
                out.push(to_line(s.p(p), a, b));
            } else {
                let (o, r) = s.round(c);
                out.push(s.p(p).dist(o) - r);
            }
        }
        K::Horizontal { l } => {
            let (a, b) = s.line(l);
            out.push(b.y - a.y);
        }
        K::Vertical { l } => {
            let (a, b) = s.line(l);
            out.push(b.x - a.x);
        }
        K::HorizontalPoints { p, q } => out.push(s.p(q).y - s.p(p).y),
        K::VerticalPoints { p, q } => out.push(s.p(q).x - s.p(p).x),
        K::Parallel { a, b } | K::Perpendicular { a, b } => {
            let ((a0, a1), (b0, b1)) = (s.line(a), s.line(b));
            let (u, v) = (unit(a1 - a0), unit(b1 - b0));
            out.push(scale * if matches!(k, K::Parallel { .. }) { u.cross(v) } else { u.dot(v) });
        }
        K::Collinear { a, b } => {
            let ((a0, a1), (b0, b1)) = (s.line(a), s.line(b));
            out.extend([to_line(b0, a0, a1), to_line(b1, a0, a1)]);
        }
        K::Tangent { a, b } => {
            let (line, round) = if s.is_line(a) { (Some(a), b) } else if s.is_line(b) { (Some(b), a) } else { (None, a) };
            match line {
                Some(l) => {
                    let (p0, p1) = s.line(l);
                    let (o, r) = s.round(round);
                    out.push(to_line(o, p0, p1).abs() - r);
                }
                None => {
                    let ((o1, r1), (o2, r2)) = (s.round(a), s.round(b));
                    let d = o1.dist(o2);
                    // Touching outside or inside, whichever the drawing is nearer.
                    let (outer, inner) = (d - (r1 + r2), d - (r1 - r2).abs());
                    out.push(if outer.abs() <= inner.abs() { outer } else { inner });
                }
            }
        }
        K::Equal { a, b } => {
            if s.is_line(a) {
                let ((a0, a1), (b0, b1)) = (s.line(a), s.line(b));
                out.push(a0.dist(a1) - b0.dist(b1));
            } else {
                out.push(s.round(a).1 - s.round(b).1);
            }
        }
        K::Concentric { a, b } => {
            let d = s.round(a).0 - s.round(b).0;
            out.extend([d.x, d.y]);
        }
        K::Midpoint { p, l } => {
            let (a, b) = s.line(l);
            let d = s.p(p) - (a + b) * 0.5;
            out.extend([d.x, d.y]);
        }
        K::Symmetric { p, q, l } => {
            let (a, b) = s.line(l);
            let (pp, qq) = (s.p(p), s.p(q));
            out.extend([to_line((pp + qq) * 0.5, a, b), (qq - pp).dot(unit(b - a))]);
        }
        K::Fix { .. } => {}
        K::LineAngle { l, value } => {
            let (a, b) = s.line(l);
            out.push(scale * unit(b - a).cross(Vec2::from_angle(value)));
        }
        K::Angle { value, .. } => out.push(scale * (measure(s, k).unwrap_or(0.0) - value)),
        _ => {
            if let (Some(m), Some(v)) = (measure(s, k), k.value()) {
                out.push(m - v);
            }
        }
    }
}

/// Every equation at `x`, and which constraint each belongs to (None: an arc's own radius).
fn residuals(sk: &Sketch, lay: &Layout, x: &[f64], scale: f64, owners: Option<&mut Vec<Option<usize>>>) -> Vec<f64> {
    let s = At { sk, lay, x };
    let mut r = vec![];
    let mut own = vec![];
    for c in &sk.curves {
        if let CurveKind::Arc { c: k, a, b } = c.kind {
            r.push(s.p(k).dist(s.p(b)) - s.p(k).dist(s.p(a)));
            own.push(None);
        }
    }
    for (i, c) in sk.constraints.iter().enumerate() {
        if c.driven {
            continue;
        }
        let before = r.len();
        equations(&s, &c.kind, scale, &mut r);
        own.extend(std::iter::repeat_n(Some(i), r.len() - before));
    }
    if let Some(o) = owners {
        *o = own;
    }
    r
}

fn initial(sk: &Sketch, lay: &Layout) -> Vec<f64> {
    let mut x = vec![0.0; lay.n];
    for (i, p) in sk.points.iter().enumerate() {
        if let Some(v) = lay.pvar[i] {
            x[v] = p.pos.x;
            x[v + 1] = p.pos.y;
        }
    }
    for (i, c) in sk.curves.iter().enumerate() {
        if let (Some(v), CurveKind::Circle { r, .. }) = (lay.rvar[i], &c.kind) {
            x[v] = *r;
        }
    }
    x
}

fn store(sk: &mut Sketch, lay: &Layout, x: &[f64]) {
    for (i, p) in sk.points.iter_mut().enumerate() {
        if let Some(v) = lay.pvar[i] {
            p.pos = Vec2::new(x[v], x[v + 1]);
        }
    }
    for (i, c) in sk.curves.iter_mut().enumerate() {
        if let (Some(v), CurveKind::Circle { r, .. }) = (lay.rvar[i], &mut c.kind) {
            *r = x[v];
        }
    }
}

/// The Jacobian by central differences (sketches are small; the equations are cheap).
fn jacobian(sk: &Sketch, lay: &Layout, x: &[f64], scale: f64, m: usize) -> Vec<Vec<f64>> {
    let mut j = vec![vec![0.0; lay.n]; m];
    let mut xx = x.to_vec();
    for k in 0..lay.n {
        let h = 1e-6 * (1.0 + x[k].abs());
        xx[k] = x[k] + h;
        let rp = residuals(sk, lay, &xx, scale, None);
        xx[k] = x[k] - h;
        let rm = residuals(sk, lay, &xx, scale, None);
        xx[k] = x[k];
        for i in 0..m {
            j[i][k] = (rp[i] - rm[i]) / (2.0 * h);
        }
    }
    j
}

/// Solve `a z = b` by Gaussian elimination with partial pivoting; None when singular.
fn lin_solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n).max_by(|i, k| a[*i][c].abs().total_cmp(&a[*k][c].abs()))?;
        if a[p][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            if f != 0.0 {
                for k in c..n {
                    a[r][k] -= f * a[c][k];
                }
                b[r] -= f * b[c];
            }
        }
    }
    let mut z = vec![0.0; n];
    for c in (0..n).rev() {
        let s: f64 = (c + 1..n).map(|k| a[c][k] * z[k]).sum();
        z[c] = (b[c] - s) / a[c][c];
    }
    z.iter().all(|v| v.is_finite()).then_some(z)
}

fn norm(r: &[f64]) -> f64 { r.iter().map(|v| v * v).sum::<f64>() }
fn worst(r: &[f64]) -> f64 { r.iter().fold(0.0, |m, v| m.max(v.abs())) }

/// Rank and null-space basis of `j` (n columns), by reduced row echelon form.
fn null_space(mut j: Vec<Vec<f64>>, n: usize) -> (usize, Vec<Vec<f64>>) {
    let big = j.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-300);
    let tol = 1e-8 * big;
    let mut pivots = vec![];
    let mut row = 0;
    for c in 0..n {
        if row >= j.len() {
            break;
        }
        let p = (row..j.len()).max_by(|a, b| j[*a][c].abs().total_cmp(&j[*b][c].abs())).unwrap();
        if j[p][c].abs() <= tol {
            continue;
        }
        j.swap(row, p);
        let d = j[row][c];
        for k in 0..n {
            j[row][k] /= d;
        }
        for r in 0..j.len() {
            if r != row {
                let f = j[r][c];
                if f != 0.0 {
                    for k in 0..n {
                        j[r][k] -= f * j[row][k];
                    }
                }
            }
        }
        pivots.push(c);
        row += 1;
    }
    let free: Vec<usize> = (0..n).filter(|c| !pivots.contains(c)).collect();
    let basis = free
        .iter()
        .map(|&f| {
            let mut v = vec![0.0; n];
            v[f] = 1.0;
            for (r, &pc) in pivots.iter().enumerate() {
                v[pc] = -j[r][f];
            }
            v
        })
        .collect();
    (pivots.len(), basis)
}

/// Solve the sketch in place, with the points in `hold` kept where they are. On failure the
/// geometry is left as it was.
pub fn solve_holding(sk: &mut Sketch, hold: &[usize]) -> SolveReport {
    let lay = layout(sk, hold);
    let scale = sk.extent().max(1.0);
    let tol = 1e-9 * scale;
    let mut owners = vec![];
    let mut x = initial(sk, &lay);
    let mut r = residuals(sk, &lay, &x, scale, Some(&mut owners));
    let m = r.len();
    let mut lambda = 1e-3;
    let mut iters = 0;
    while worst(&r) > tol && iters < 200 && lay.n > 0 {
        iters += 1;
        let j = jacobian(sk, &lay, &x, scale, m);
        // Normal equations: (JᵀJ + λ(diag + I)) δ = −Jᵀr.
        let n = lay.n;
        let mut a = vec![vec![0.0; n]; n];
        let mut g = vec![0.0; n];
        for i in 0..m {
            for p in 0..n {
                let jp = j[i][p];
                if jp == 0.0 {
                    continue;
                }
                g[p] -= jp * r[i];
                for q in p..n {
                    a[p][q] += jp * j[i][q];
                }
            }
        }
        for p in 0..n {
            for q in 0..p {
                a[p][q] = a[q][p];
            }
        }
        let f0 = norm(&r);
        let mut stepped = false;
        while lambda < 1e12 {
            let mut d = a.clone();
            for p in 0..n {
                d[p][p] += lambda * (a[p][p] + 1e-6);
            }
            if let Some(dx) = lin_solve(d, g.clone()) {
                let xn: Vec<f64> = x.iter().zip(&dx).map(|(a, b)| a + b).collect();
                let rn = residuals(sk, &lay, &xn, scale, None);
                if rn.iter().all(|v| v.is_finite()) && norm(&rn) < f0 {
                    x = xn;
                    r = rn;
                    lambda = (lambda / 4.0).max(1e-12);
                    stepped = true;
                    break;
                }
            }
            lambda *= 5.0;
        }
        if !stepped {
            break;
        }
    }
    let solved = worst(&r) <= tol && !degenerate(sk, &lay, &x);
    let mut report = SolveReport { solved, ..Default::default() };
    if !solved {
        let mut f: Vec<String> = owners.iter().zip(&r).filter(|(_, v)| v.abs() > tol).filter_map(|(o, _)| o.map(|i| sk.constraints[i].id.clone())).collect();
        f.dedup();
        report.failing = f;
        report.point_determined = vec![false; sk.points.len()];
        report.curve_determined = vec![false; sk.curves.len()];
        return report;
    }
    store(sk, &lay, &x);
    // What is still free: the null space of the Jacobian at the answer.
    let (rank, basis) = if lay.n > 0 && m > 0 { null_space(jacobian(sk, &lay, &x, scale, m), lay.n) } else { (0, (0..lay.n).map(|k| (0..lay.n).map(|q| if q == k { 1.0 } else { 0.0 }).collect()).collect()) };
    report.dof = lay.n - rank;
    let pinned = |v: usize| basis.iter().all(|b: &Vec<f64>| b[v].abs() <= 1e-7 * b.iter().fold(0.0f64, |m, x| m.max(x.abs())).max(1e-300));
    report.point_determined = (0..sk.points.len()).map(|i| lay.pvar[i].is_none_or(|v| pinned(v) && pinned(v + 1))).collect();
    report.curve_determined = sk
        .curves
        .iter()
        .enumerate()
        .map(|(i, c)| c.kind.points().iter().all(|p| report.point_determined[*p]) && lay.rvar[i].is_none_or(pinned))
        .collect();
    report
}

/// A line shrunk to nothing or a circle to a point is no answer.
fn degenerate(sk: &Sketch, lay: &Layout, x: &[f64]) -> bool {
    let s = At { sk, lay, x };
    let tiny = 1e-6 * sk.extent().max(1.0);
    sk.curves.iter().enumerate().any(|(i, c)| match c.kind {
        CurveKind::Line { .. } => {
            let (a, b) = s.line(i);
            a.dist(b) < tiny
        }
        _ => s.round(i).1 < tiny,
    })
}

pub fn solve(sk: &mut Sketch) -> SolveReport { solve_holding(sk, &[]) }

/// Solve after dimensions changed from `old`: at once, or, if that fails, by stepping the
/// changed values from old to new so the shape follows instead of folding over.
pub fn solve_after_edit(sk: &mut Sketch, old: &crate::model::DrivingValues) -> SolveReport {
    let start = sk.clone();
    let r = solve(sk);
    if r.ok() {
        return r;
    }
    let target: Vec<Option<f64>> = sk.constraints.iter().map(|c| c.kind.value()).collect();
    let steps = 12;
    for s in 1..=steps {
        let t = s as f64 / steps as f64;
        for (c, v) in sk.constraints.iter_mut().zip(&target) {
            if let (Some(v), Some(o)) = (v, old.get(&c.id)) {
                c.kind.set_value(o + (v - o) * t);
            }
        }
        if !solve(sk).ok() {
            *sk = start;
            return r;
        }
    }
    solve(sk)
}

/// Move point `p` towards `to`, as far as the constraints let it go; whether it moved.
pub fn drag(sk: &mut Sketch, p: usize, to: Vec2) -> bool {
    let from = sk.points[p].pos;
    if p == 0 || sk.points[p].fixed || sk.constraints.iter().any(|c| matches!(c.kind, K::Fix { p: q } if q == p)) {
        return false;
    }
    let try_at = |sk: &mut Sketch, t: f64| -> bool {
        let keep = sk.clone();
        sk.points[p].pos = from + (to - from) * t;
        if solve_holding(sk, &[p]).ok() {
            true
        } else {
            *sk = keep;
            false
        }
    };
    if try_at(sk, 1.0) {
        return true;
    }
    // Not all the way: the point is put at the cursor and the constraints pull it (and what it
    // is tied to) back the least they must; it ends as near the cursor as they allow.
    let keep = sk.clone();
    sk.points[p].pos = to;
    if solve(sk).ok() && sk.points[p].pos.dist(from) > 1e-9 * sk.extent().max(1.0) {
        return true;
    }
    *sk = keep;
    // As far as it goes: halve the step until it holds.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..8 {
        let mid = (lo + hi) / 2.0;
        let mut trial = sk.clone();
        if try_at(&mut trial, mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo > 1e-3 && try_at(sk, lo)
}

/// What a dimension measures on the sketch as it stands (mm, radians).
pub fn measure_dimension(sk: &Sketch, k: &K) -> Option<f64> {
    let lay = Layout { pvar: vec![None; sk.points.len()], rvar: vec![None; sk.curves.len()], n: 0 };
    measure(&At { sk, lay: &lay, x: &[] }, k).filter(|v| v.is_finite())
}
