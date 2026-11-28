//! The closed regions of a sketch. The drawn curves (construction left out) are cut where they
//! cross or touch, loose ends are trimmed away, and the faces of the resulting plane graph are
//! traced with the interior on the left. Anticlockwise faces are regions; each connected
//! group's clockwise outer loop that lies inside a region of another group is a hole of it.

use crate::model::{CurveKind, Sketch, Vec2};
use std::f64::consts::TAU;

/// One piece of a loop, in the loop's direction.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Line { a: Vec2, b: Vec2 },
    /// Around `c` with radius `r`, from angle `start` through the signed angle `sweep`.
    Arc { c: Vec2, r: f64, start: f64, sweep: f64 },
}
impl Seg {
    pub fn start(&self) -> Vec2 {
        match *self {
            Seg::Line { a, .. } => a,
            Seg::Arc { c, r, start, .. } => c + Vec2::from_angle(start) * r,
        }
    }
    pub fn end(&self) -> Vec2 {
        match *self {
            Seg::Line { b, .. } => b,
            Seg::Arc { c, r, start, sweep } => c + Vec2::from_angle(start + sweep) * r,
        }
    }
    fn reversed(&self) -> Seg {
        match *self {
            Seg::Line { a, b } => Seg::Line { a: b, b: a },
            Seg::Arc { c, r, start, sweep } => Seg::Arc { c, r, start: start + sweep, sweep: -sweep },
        }
    }
    /// Direction of travel at the start.
    fn tangent(&self) -> Vec2 {
        match *self {
            Seg::Line { a, b } => (b - a).unit().unwrap_or_default(),
            Seg::Arc { start, sweep, .. } => Vec2::from_angle(start).perp() * sweep.signum(),
        }
    }
    /// Points along it, start included, end left out.
    fn sample(&self, out: &mut Vec<Vec2>) {
        match *self {
            Seg::Line { a, .. } => out.push(a),
            Seg::Arc { c, r, start, sweep } => {
                let n = ((sweep.abs() / 0.05).ceil() as usize).clamp(2, 400);
                out.extend((0..n).map(|i| c + Vec2::from_angle(start + sweep * i as f64 / n as f64) * r));
            }
        }
    }
}

/// A closed loop: its pieces in order and the curve each lies on.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub segs: Vec<(Seg, String)>,
}
impl Loop {
    pub fn polygon(&self) -> Vec<Vec2> {
        let mut p = vec![];
        for (s, _) in &self.segs {
            s.sample(&mut p);
        }
        p
    }
    fn reversed(&self) -> Loop { Loop { segs: self.segs.iter().rev().map(|(s, n)| (s.reversed(), n.clone())).collect() } }
}

fn area(p: &[Vec2]) -> f64 { (0..p.len()).map(|i| p[i].cross(p[(i + 1) % p.len()])).sum::<f64>() / 2.0 }
fn inside(poly: &[Vec2], q: Vec2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
    }
    c
}

/// A region: its anticlockwise outline and its holes (also anticlockwise).
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub outer: Loop,
    pub holes: Vec<Loop>,
}

/// A drawn curve as geometry: a segment, or a circle or arc (anticlockwise from `t0` by `sw`).
enum Prim {
    Line(Vec2, Vec2),
    Round(Vec2, f64, f64, f64, bool),
}

fn norm_angle(t: f64) -> f64 { t.rem_euclid(TAU) }

/// Where two primitives meet (points).
fn meet(a: &Prim, b: &Prim, tol: f64) -> Vec<Vec2> {
    let on_round = |p: Vec2, c: Vec2, t0: f64, sw: f64, full: bool| full || norm_angle((p - c).angle() - t0) <= sw + tol / (p.dist(c).max(tol)) || norm_angle((p - c).angle() - t0) >= TAU - tol / p.dist(c).max(tol);
    let on_seg = |p: Vec2, s: Vec2, e: Vec2| {
        let d = e - s;
        let t = (p - s).dot(d) / d.dot(d);
        (-1e-9..=1.0 + 1e-9).contains(&t)
    };
    match (a, b) {
        (Prim::Line(p, q), Prim::Line(r, s)) => {
            let (d1, d2) = (*q - *p, *s - *r);
            let den = d1.cross(d2);
            if den.abs() < 1e-14 * d1.len() * d2.len() {
                // Parallel: overlapping ends count where they lie on the other segment.
                return [*r, *s].into_iter().filter(|x| to_seg(*x, *p, *q) < tol).chain([*p, *q].into_iter().filter(|x| to_seg(*x, *r, *s) < tol)).collect();
            }
            let t = (*r - *p).cross(d2) / den;
            let u = (*r - *p).cross(d1) / den;
            let e1 = tol / d1.len();
            let e2 = tol / d2.len();
            if t >= -e1 && t <= 1.0 + e1 && u >= -e2 && u <= 1.0 + e2 { vec![*p + d1 * t] } else { vec![] }
        }
        (Prim::Line(p, q), Prim::Round(c, r, t0, sw, full)) | (Prim::Round(c, r, t0, sw, full), Prim::Line(p, q)) => {
            let d = *q - *p;
            let f = *p - *c;
            let (aa, bb, cc) = (d.dot(d), 2.0 * f.dot(d), f.dot(f) - r * r);
            let disc = bb * bb - 4.0 * aa * cc;
            let mut out = vec![];
            // A line that just touches counts once.
            let touch = (to_line_abs(*c, *p, *q) - r).abs() < tol;
            let ts: Vec<f64> = if touch {
                vec![-bb / (2.0 * aa)]
            } else if disc < 0.0 {
                vec![]
            } else {
                let s = disc.sqrt();
                vec![(-bb - s) / (2.0 * aa), (-bb + s) / (2.0 * aa)]
            };
            for t in ts {
                let x = *p + d * t;
                if on_seg(x, *p, *q) && on_round(x, *c, *t0, *sw, *full) {
                    out.push(x);
                }
            }
            out
        }
        (Prim::Round(c1, r1, a0, aw, af), Prim::Round(c2, r2, b0, bw, bf)) => {
            let d = c1.dist(*c2);
            if d < tol {
                return vec![];
            }
            let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let h2 = r1 * r1 - a * a;
            let u = (*c2 - *c1) * (1.0 / d);
            let base = *c1 + u * a;
            let pts = if h2.abs() <= tol * r1.max(*r2) {
                vec![base]
            } else if h2 < 0.0 {
                vec![]
            } else {
                let h = h2.sqrt();
                vec![base + u.perp() * h, base - u.perp() * h]
            };
            pts.into_iter().filter(|x| on_round(*x, *c1, *a0, *aw, *af) && on_round(*x, *c2, *b0, *bw, *bf)).collect()
        }
    }
}
fn to_seg(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0);
    p.dist(a + d * t)
}
fn to_line_abs(p: Vec2, a: Vec2, b: Vec2) -> f64 { (b - a).cross(p - a).abs() / (b - a).len() }

/// The regions of the sketch.
pub fn regions(sk: &Sketch) -> Vec<Region> {
    let scale = sk.extent().max(1.0);
    let tol = 1e-7 * scale;
    // The drawn curves.
    let mut prims: Vec<(Prim, String)> = vec![];
    for c in sk.curves.iter().filter(|c| !c.construction) {
        let p = |i: usize| sk.points[i].pos;
        match c.kind {
            CurveKind::Line { a, b } => {
                if p(a).dist(p(b)) > tol {
                    prims.push((Prim::Line(p(a), p(b)), c.id.clone()));
                }
            }
            CurveKind::Circle { c: k, r } => prims.push((Prim::Round(p(k), r, 0.0, TAU, true), c.id.clone())),
            CurveKind::Arc { c: k, a, b } => {
                let (o, s, e) = (p(k), p(a), p(b));
                let t0 = (s - o).angle();
                let mut sw = norm_angle((e - o).angle() - t0);
                if sw < 1e-12 {
                    sw = TAU;
                }
                prims.push((Prim::Round(o, o.dist(s), t0, sw, false), c.id.clone()));
            }
        }
    }
    // Cut each curve at every point where another meets it.
    let mut pieces: Vec<(Seg, String)> = vec![];
    let mut loose: Vec<(Seg, String)> = vec![];
    for (i, (pr, id)) in prims.iter().enumerate() {
        let mut cuts: Vec<Vec2> = vec![];
        for (k, (other, _)) in prims.iter().enumerate() {
            if k != i {
                cuts.extend(meet(pr, other, tol));
            }
        }
        match *pr {
            Prim::Line(a, b) => {
                let d = b - a;
                let mut ts: Vec<f64> = cuts.iter().map(|x| ((*x - a).dot(d) / d.dot(d)).clamp(0.0, 1.0)).chain([0.0, 1.0]).collect();
                ts.sort_by(f64::total_cmp);
                ts.dedup_by(|x, y| (*x - *y) * d.len() < tol);
                for w in ts.windows(2) {
                    pieces.push((Seg::Line { a: a + d * w[0], b: a + d * w[1] }, id.clone()));
                }
            }
            Prim::Round(c, r, t0, sw, full) => {
                let mut ts: Vec<f64> = cuts.iter().map(|x| norm_angle((*x - c).angle() - t0)).map(|t| if t > sw { if TAU - t < t - sw { 0.0 } else { sw } } else { t }).collect();
                if !full {
                    ts.extend([0.0, sw]);
                }
                ts.sort_by(f64::total_cmp);
                ts.dedup_by(|x, y| (*x - *y) * r < tol);
                if full {
                    if ts.len() < 2 {
                        // A circle meeting nothing (or touching once) is a loop by itself.
                        let start = ts.first().map(|t| t0 + t).unwrap_or(0.0);
                        loose.push((Seg::Arc { c, r, start, sweep: TAU }, id.clone()));
                        continue;
                    }
                    let first = ts[0];
                    ts.push(first + TAU);
                }
                for w in ts.windows(2) {
                    if (w[1] - w[0]) * r > tol {
                        pieces.push((Seg::Arc { c, r, start: t0 + w[0], sweep: w[1] - w[0] }, id.clone()));
                    }
                }
            }
        }
    }
    // Vertices: piece ends merged within the tolerance.
    let mut verts: Vec<Vec2> = vec![];
    let mut vid = |p: Vec2| match verts.iter().position(|v| v.dist(p) < tol * 10.0) {
        Some(i) => i,
        None => {
            verts.push(p);
            verts.len() - 1
        }
    };
    let edges: Vec<(usize, usize)> = pieces.iter().map(|(s, _)| (vid(s.start()), vid(s.end()))).collect();
    let nv = verts.len();
    // Trim loose ends: drop pieces with an end that nothing else reaches.
    let mut alive: Vec<bool> = vec![true; edges.len()];
    loop {
        let mut deg = vec![0; nv];
        for (e, (u, v)) in edges.iter().enumerate() {
            if alive[e] {
                deg[*u] += 1;
                deg[*v] += 1;
            }
        }
        let mut changed = false;
        for (e, (u, v)) in edges.iter().enumerate() {
            if alive[e] && (deg[*u] < 2 || deg[*v] < 2) {
                alive[e] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Half-edges, and at each vertex the ones leaving it sorted by angle.
    let mut half: Vec<(usize, bool)> = vec![];
    for (e, a) in alive.iter().enumerate() {
        if *a {
            half.push((e, true));
            half.push((e, false));
        }
    }
    let seg_of = |h: (usize, bool)| if h.1 { pieces[h.0].0.clone() } else { pieces[h.0].0.reversed() };
    let from = |h: (usize, bool)| if h.1 { edges[h.0].0 } else { edges[h.0].1 };
    let to = |h: (usize, bool)| if h.1 { edges[h.0].1 } else { edges[h.0].0 };
    let mut around: Vec<Vec<(f64, usize)>> = vec![vec![]; nv];
    for (i, h) in half.iter().enumerate() {
        around[from(*h)].push((seg_of(*h).tangent().angle(), i));
    }
    for a in &mut around {
        a.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    let twin = |i: usize| i ^ 1;
    // Next along a face: at the far end, the edge just clockwise of the way back.
    let next = |i: usize| -> usize {
        let v = to(half[i]);
        let back = twin(i);
        let list = &around[v];
        let k = list.iter().position(|(_, h)| *h == back).unwrap_or(0);
        list[(k + list.len() - 1) % list.len()].1
    };
    // Groups of connected curves (union-find over the vertices).
    let mut group: Vec<usize> = (0..nv).collect();
    fn root(g: &mut [usize], x: usize) -> usize {
        let mut r = x;
        while g[r] != r {
            r = g[r];
        }
        g[x] = r;
        r
    }
    for (e, (u, v)) in edges.iter().enumerate() {
        if alive[e] {
            let (a, b) = (root(&mut group, *u), root(&mut group, *v));
            group[a] = b;
        }
    }
    let mut seen = vec![false; half.len()];
    // Each face with its group.
    let mut faces: Vec<(Loop, usize)> = vec![];
    for s in 0..half.len() {
        if seen[s] {
            continue;
        }
        let mut lp = Loop { segs: vec![] };
        let mut i = s;
        while !seen[i] && lp.segs.len() <= half.len() {
            seen[i] = true;
            lp.segs.push((seg_of(half[i]), pieces[half[i].0].1.clone()));
            i = next(i);
        }
        let g = root(&mut group, from(half[s]));
        faces.push((lp, g));
    }
    // A lone circle is a group of its own, with its two faces.
    for (k, (s, id)) in loose.into_iter().enumerate() {
        let lp = Loop { segs: vec![(s, id)] };
        faces.push((lp.reversed(), nv + k));
        faces.push((lp, nv + k));
    }
    let gid: Vec<usize> = faces.iter().map(|f| f.1).collect();
    let polys: Vec<Vec<Vec2>> = faces.iter().map(|(l, _)| l.polygon()).collect();
    let areas: Vec<f64> = polys.iter().map(|p| area(p)).collect();
    let tiny = tol * scale;
    let bounded: Vec<usize> = (0..faces.len()).filter(|f| areas[*f] > tiny).collect();
    let outers: Vec<usize> = (0..faces.len()).filter(|f| areas[*f] < -tiny).collect();
    // Each group's outer loop: inside which bounded face of another group (the smallest)?
    let parent = |o: usize| -> Option<usize> {
        let q = polys[o][0];
        bounded.iter().copied().filter(|f| gid[*f] != gid[o] && inside(&polys[*f], q)).min_by(|a, b| areas[*a].total_cmp(&areas[*b]))
    };
    let parents: Vec<(usize, Option<usize>)> = outers.iter().map(|o| (*o, parent(*o))).collect();
    let depth = |g: usize| -> usize {
        let mut d = 0;
        let mut cur = g;
        for _ in 0..64 {
            match parents.iter().find(|(o, _)| gid[*o] == cur).and_then(|(_, p)| *p) {
                Some(f) => {
                    d += 1;
                    cur = gid[f];
                }
                None => break,
            }
        }
        d
    };
    let mut out = vec![];
    for f in bounded {
        // Regions inside a body are left out: the flow is around the body.
        if depth(gid[f]) % 2 == 1 {
            continue;
        }
        let holes = parents.iter().filter(|(_, p)| *p == Some(f)).map(|(o, _)| faces[*o].0.reversed()).collect();
        out.push(Region { outer: faces[f].0.clone(), holes });
    }
    out
}
