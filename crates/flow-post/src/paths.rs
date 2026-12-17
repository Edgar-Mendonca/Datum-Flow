//! Lines drawn anywhere in the fluid: the flow across one, and the paths particles take from a
//! seed line.
//!
//! The flow across a line is integrated piece by piece between the places the line crosses the
//! element sides, with three Gauss points on each piece: the velocity is a quadratic along a
//! straight line in a straight element, so the integral is exact there.
//!
//! Particles are moved with the classical fourth-order Runge–Kutta method, a step being a fifth
//! of the local element size; a step that would leave the fluid is halved until it does not.

use crate::locate::Locator;
use flow_core::model::{Line, Seed};
use flow_mesh::Mesh;
use flow_solve::fe::{geo, G3};
use flow_solve::State;
use serde::Serialize;

/// The velocity at a point and the size of the element holding it; None outside the fluid.
fn velocity(mesh: &Mesh, s: &State, loc: &Locator, p: [f64; 2]) -> Option<([f64; 2], f64, Option<f64>)> {
    let at = loc.find(mesh, p)?;
    let t = &mesh.tris[at.element];
    let xy = t.map(|n| mesh.nodes[n as usize]);
    let g = geo(&xy, at.xi, at.eta);
    let mut u = [0.0; 2];
    let mut temp = 0.0;
    for a in 0..6 {
        let n = t[a] as usize;
        u[0] += g.n[a] * s.u[n][0];
        u[1] += g.n[a] * s.u[n][1];
        if !s.t.is_empty() { temp += g.n[a] * s.t[n]; }
    }
    let (a, b, c) = (xy[0], xy[1], xy[2]);
    let area = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
    Some((u, (2.0 * area).sqrt(), (!s.t.is_empty()).then_some(temp)))
}

/// What crosses a line from its left to its right (walking from its start to its end, the
/// normal points to the right).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Across {
    /// Volume flow (m³/s; per metre depth times the depth, or the whole ring of a round body).
    pub flow: f64,
    /// Heat carried across by the flow relative to the reference temperature (W); NaN without heat.
    pub heat: f64,
    /// The flow-weighted ("mixing-cup") temperature (K); NaN without heat or flow.
    pub temperature: f64,
    /// Length of the line inside the fluid (m).
    pub wet: f64,
}

/// The parameters (0 to 1) where the segment a→b crosses the straight sides of the elements.
fn crossings(mesh: &Mesh, a: [f64; 2], b: [f64; 2]) -> Vec<f64> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (lo, hi) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
    let mut ts = vec![0.0, 1.0];
    for t in &mesh.tris {
        let c = [t[0], t[1], t[2]].map(|n| mesh.nodes[n as usize]);
        if c.iter().all(|p| p[0] < lo[0]) || c.iter().all(|p| p[0] > hi[0]) || c.iter().all(|p| p[1] < lo[1]) || c.iter().all(|p| p[1] > hi[1]) {
            continue;
        }
        for k in 0..3 {
            let (p, q) = (c[k], c[(k + 1) % 3]);
            let e = [q[0] - p[0], q[1] - p[1]];
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() < 1e-300 { continue; }
            let w = [p[0] - a[0], p[1] - a[1]];
            let (s, r) = ((w[0] * e[1] - w[1] * e[0]) / den, (w[0] * d[1] - w[1] * d[0]) / den);
            if (0.0..=1.0).contains(&s) && (-1e-12..=1.0 + 1e-12).contains(&r) {
                ts.push(s);
            }
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
    ts
}

/// The flow, heat and mixing-cup temperature across a line. `scale` is the depth (or 2π for a
/// round body, whose integrals are weighted by the radius y); `rho_cp` and `t_ref` for the heat.
#[allow(clippy::too_many_arguments)]
pub fn across(mesh: &Mesh, s: &State, loc: &Locator, l: &Line, axi: bool, scale: f64, rho_cp: f64, t_ref: f64) -> Across {
    let (a, b) = (l.a, l.b);
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    if len <= 0.0 {
        return Across { heat: f64::NAN, temperature: f64::NAN, ..Default::default() };
    }
    let n = [(b[1] - a[1]) / len, -(b[0] - a[0]) / len];
    let ts = crossings(mesh, a, b);
    let (mut q, mut qt, mut wet) = (0.0, 0.0, 0.0);
    let heat = !s.t.is_empty();
    for w in ts.windows(2) {
        let piece = (w[1] - w[0]) * len;
        for (sp, gw) in G3 {
            let t = w[0] + sp * (w[1] - w[0]);
            let p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            if let Some((u, _, temp)) = velocity(mesh, s, loc, p) {
                let r = if axi { p[1] } else { 1.0 };
                let un = (u[0] * n[0] + u[1] * n[1]) * r;
                q += gw * piece * un;
                qt += gw * piece * un * temp.unwrap_or(0.0);
                wet += gw * piece;
            }
        }
    }
    let temperature = if heat && q.abs() > 1e-300 { qt / q } else { f64::NAN };
    Across { flow: scale * q, heat: if heat { rho_cp * scale * (qt - t_ref * q) } else { f64::NAN }, temperature, wet }
}

/// One particle's path.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Path {
    /// The seed line it started from.
    pub seed: usize,
    /// x, y and the time since the start (s), about two points per element passed.
    pub points: Vec<[f64; 3]>,
    /// How it ended: "left" (it left through an open boundary), "wall" (it was carried onto a
    /// wall, which a particle in a still layer by a wall can be, between steps), "loop" (it came back to where it started),
    /// "stopped" (the flow there is still), "outside" (it started outside the fluid) or "limit"
    /// (it had not ended after the most steps).
    pub end: &'static str,
    /// Time from the start to the end (s).
    pub time: f64,
    /// Length travelled (m).
    pub length: f64,
}

/// Steps a particle may take.
pub const MAX_STEPS: usize = 6000;

/// The points a seed line starts its particles from: evenly along it, its ends included (one
/// particle starts from the middle).
pub fn seed_points(sd: &Seed) -> Vec<[f64; 2]> {
    let n = sd.n.max(1) as usize;
    (0..n).map(|k| {
        let t = if n == 1 { 0.5 } else { k as f64 / (n - 1) as f64 };
        [sd.a[0] + t * (sd.b[0] - sd.a[0]), sd.a[1] + t * (sd.b[1] - sd.a[1])]
    }).collect()
}

/// The path of a particle from `p0`. `umax` is the largest speed in the flow.
pub fn trace(mesh: &Mesh, s: &State, loc: &Locator, p0: [f64; 2], umax: f64) -> Path {
    let vel = |p: [f64; 2]| velocity(mesh, s, loc, p);
    let Some((mut u, mut h, _)) = vel(p0) else {
        return Path { points: vec![[p0[0], p0[1], 0.0]], end: "outside", ..Default::default() };
    };
    let mut p = p0;
    let (mut t, mut length) = (0.0, 0.0);
    let mut points = vec![[p[0], p[1], 0.0]];
    let mut since = 0.0;
    let still = 1e-6 * umax.max(1e-300);
    let mut end = "limit";
    'steps: for _ in 0..MAX_STEPS {
        let sp = u[0].hypot(u[1]);
        if sp < still {
            end = "stopped";
            break;
        }
        let mut dt = 0.2 * h / sp;
        let next = loop {
            let k1 = u;
            let st = |k: [f64; 2], f: f64| [p[0] + f * dt * k[0], p[1] + f * dt * k[1]];
            let rk = vel(st(k1, 0.5)).and_then(|k2| vel(st(k2.0, 0.5)).map(|k3| (k2.0, k3.0))).and_then(|(k2, k3)| vel(st(k3, 1.0)).map(|k4| (k2, k3, k4.0)));
            if let Some((k2, k3, k4)) = rk {
                let q = [p[0] + dt / 6.0 * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]), p[1] + dt / 6.0 * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1])];
                if let Some(at) = vel(q) {
                    break (q, at);
                }
            }
            dt *= 0.5;
            if dt * sp < 1e-4 * h {
                // At a boundary: the last straight bit up to it, found by halving.
                let full = 0.2 * h / sp;
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..40 {
                    let f = 0.5 * (lo + hi);
                    if vel([p[0] + f * full * u[0], p[1] + f * full * u[1]]).is_some() { lo = f } else { hi = f }
                }
                let q = [p[0] + lo * full * u[0], p[1] + lo * full * u[1]];
                length += (q[0] - p[0]).hypot(q[1] - p[1]);
                t += lo * full;
                p = q;
                end = "left";
                break 'steps;
            }
        };
        let (q, at) = next;
        let step = (q[0] - p[0]).hypot(q[1] - p[1]);
        // Back where it started: a closed path (a recirculation), ended at its closest point.
        if length > 10.0 * h {
            let d = [q[0] - p[0], q[1] - p[1]];
            let f = (((p0[0] - p[0]) * d[0] + (p0[1] - p[1]) * d[1]) / (step * step).max(1e-300)).clamp(0.0, 1.0);
            let c = [p[0] + f * d[0], p[1] + f * d[1]];
            if (c[0] - p0[0]).hypot(c[1] - p0[1]) < 0.25 * h {
                t += f * dt;
                length += f * step;
                points.push([p0[0], p0[1], t]);
                return Path { points, end: "loop", time: t, length, ..Default::default() };
            }
        }
        p = q;
        (u, h) = (at.0, at.1);
        t += dt;
        length += step;
        since += step;
        if since >= 0.4 * h {
            points.push([p[0], p[1], t]);
            since = 0.0;
        }
    }
    if points.last().is_some_and(|l| l[2] != t) {
        points.push([p[0], p[1], t]);
    }
    Path { points, end, time: t, length, ..Default::default() }
}

/// The boundary nearest a point (its id), measured to the straight chords of the boundary edges.
fn nearest_boundary(mesh: &Mesh, p: [f64; 2]) -> Option<u32> {
    mesh.edges.iter().map(|e| {
        let (a, b) = (mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[2] as usize]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let f = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-300)).clamp(0.0, 1.0);
        ((p[0] - a[0] - f * d[0]).hypot(p[1] - a[1] - f * d[1]), e.boundary)
    }).min_by(|x, y| x.0.total_cmp(&y.0)).map(|x| x.1)
}

/// Every particle path from the seed lines. `open` says whether a boundary lets the flow out
/// (an inlet or outlet): a particle that reaches any other ends "wall".
pub fn paths(mesh: &Mesh, s: &State, loc: &Locator, seeds: &[Seed], open: &dyn Fn(u32) -> bool) -> Vec<Path> {
    let umax = s.u.iter().map(|u| u[0].hypot(u[1])).fold(0.0, f64::max);
    seeds.iter().enumerate().flat_map(|(i, sd)| seed_points(sd).into_iter().map(move |p| {
        let mut path = Path { seed: i, ..trace(mesh, s, loc, p, umax) };
        if path.end == "left" {
            let q = path.points.last().map_or(p, |q| [q[0], q[1]]);
            if nearest_boundary(mesh, q).is_some_and(|b| !open(b)) { path.end = "wall"; }
        }
        path
    })).collect()
}
