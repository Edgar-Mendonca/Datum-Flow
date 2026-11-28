//! How a dimension is drawn: its extension and dimension lines, arrows and where its value
//! goes, for `px` mm per screen pixel. A linear dimension stands off the side away from the
//! sketch's middle; radii and diameters point out at 45°; angles are an arc between the lines.

use crate::model::{ConstraintKind as K, CurveKind, Sketch, Vec2};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub lines: Vec<Vec<Vec2>>,
    /// Arrowheads: the tip and the direction the arrow points.
    pub arrows: Vec<(Vec2, Vec2)>,
    /// The middle of the value.
    pub text: Vec2,
}

fn line(sk: &Sketch, l: usize) -> Option<(Vec2, Vec2)> {
    match sk.curves.get(l)?.kind {
        CurveKind::Line { a, b } => Some((sk.pos(a), sk.pos(b))),
        _ => None,
    }
}
fn round(sk: &Sketch, c: usize) -> Option<(Vec2, f64)> {
    match sk.curves.get(c)?.kind {
        CurveKind::Circle { c: k, r } => Some((sk.pos(k), r)),
        CurveKind::Arc { c: k, a, .. } => Some((sk.pos(k), sk.pos(k).dist(sk.pos(a)))),
        _ => None,
    }
}

/// A linear dimension between `p0` and `p1` measured along `dir`.
fn linear(p0: Vec2, p1: Vec2, dir: Vec2, centre: Vec2, px: f64) -> Layout {
    let m = (p0 + p1) * 0.5;
    let mut n = dir.perp();
    if (m - centre).dot(n) < -1e-9 {
        n = -n;
    }
    let level = (p0 - m).dot(n).max((p1 - m).dot(n)) + 22.0 * px;
    let q0 = p0 + n * (level - (p0 - m).dot(n));
    let q1 = p1 + n * (level - (p1 - m).dot(n));
    let along = (q1 - q0).unit().unwrap_or(dir);
    Layout { lines: vec![vec![p0, q0 + n * (4.0 * px)], vec![p1, q1 + n * (4.0 * px)], vec![q0, q1]], arrows: vec![(q0, -along), (q1, along)], text: (q0 + q1) * 0.5 }
}

/// The layout of dimension `k`; None for a geometric constraint or one that cannot be drawn.
pub fn layout(sk: &Sketch, k: &K, centre: Vec2, px: f64) -> Option<Layout> {
    let p = |i: usize| sk.points.get(i).map(|x| x.pos);
    Some(match *k {
        K::Length { l, .. } => {
            let (a, b) = line(sk, l)?;
            linear(a, b, (b - a).unit()?, centre, px)
        }
        K::Distance { p: i, q: j, .. } => {
            let (a, b) = (p(i)?, p(j)?);
            linear(a, b, (b - a).unit()?, centre, px)
        }
        K::DistanceX { p: i, q: j, .. } => linear(p(i)?, p(j)?, Vec2::new(1.0, 0.0), centre, px),
        K::DistanceY { p: i, q: j, .. } => linear(p(i)?, p(j)?, Vec2::new(0.0, 1.0), centre, px),
        K::PointLineDistance { p: i, l, .. } => {
            let (a, b) = line(sk, l)?;
            let q = p(i)?;
            let d = (b - a).unit()?;
            let foot = a + d * (q - a).dot(d);
            linear(foot, q, (q - foot).unit()?, centre, px)
        }
        K::Radius { c, .. } | K::Diameter { c, .. } => {
            let (o, r) = round(sk, c)?;
            let u = Vec2::new(1.0, 1.0) * std::f64::consts::FRAC_1_SQRT_2;
            let (edge, text) = (o + u * r, o + u * (r + 18.0 * px));
            if matches!(k, K::Radius { .. }) {
                Layout { lines: vec![vec![o, text]], arrows: vec![(edge, u)], text }
            } else {
                let back = o - u * r;
                Layout { lines: vec![vec![back, text]], arrows: vec![(edge, u), (back, -u)], text }
            }
        }
        K::Angle { a, b, flip, .. } => {
            let ((a0, a1), (b0, b1)) = (line(sk, a)?, line(sk, b)?);
            let (da, db) = (a1 - a0, b1 - b0);
            let den = da.cross(db);
            if den.abs() < 1e-12 * da.len() * db.len() {
                return None;
            }
            // Where the two lines meet, and each line's direction away from there.
            let v = a0 + da * ((b0 - a0).cross(db) / den);
            let away = |s: Vec2, e: Vec2| if s.dist(v) > e.dist(v) { (s - v).unit() } else { (e - v).unit() };
            let (u0, mut u1) = (away(a0, a1)?, away(b0, b1)?);
            if flip {
                u1 = -u1;
            }
            let t0 = u0.angle();
            let sweep = u0.cross(u1).atan2(u0.dot(u1));
            let r = 48.0 * px;
            let n = 24;
            let arc: Vec<Vec2> = (0..=n).map(|i| v + Vec2::from_angle(t0 + sweep * i as f64 / n as f64) * r).collect();
            let (e0, e1) = (arc[0], arc[n]);
            let s = sweep.signum();
            Layout {
                lines: vec![arc, vec![v, e0], vec![v, e1]],
                arrows: vec![(e0, -(Vec2::from_angle(t0).perp() * s)), (e1, Vec2::from_angle(t0 + sweep).perp() * s)],
                text: v + Vec2::from_angle(t0 + sweep / 2.0) * (r + 12.0 * px),
            }
        }
        _ => return None,
    })
}
