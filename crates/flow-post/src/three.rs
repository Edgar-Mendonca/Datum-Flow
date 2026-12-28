//! What is read off a 3D solution (0.2.12): flow rates, mean pressures and forces on boundaries,
//! the mass balance, values at points, nodal fields, and the window's pictures (the boundary's
//! colours and a plane cut through the flow). Forces come from the reactions, as in 2D: the
//! residual of the momentum equations at a fixed node is the force the wall puts on the fluid
//! there; at nodes shared with another boundary (where the reaction mixes both) the traction is
//! integrated over the boundary's own faces instead.

use flow_core::model::{BcKind, Model};
use flow_mesh::three::elem::{self, cross, dot, norm, P};
use flow_mesh::three::Mesh3;
use flow_solve::three::fe::{geo, linear, qp_at};
use flow_solve::three::setup::face_boundaries;
use flow_solve::three::{Dofs3, State3};
use serde::Serialize;
use std::collections::HashSet;

/// The pressure at every node: the corners' own, the others from the element's linear (Q1 or P1)
/// pressure at the node.
pub fn pressure_nodes(ms: &Mesh3, p: &[f64]) -> Vec<f64> {
    let mut out = vec![f64::NAN; ms.nodes.len()];
    out[..ms.nv].copy_from_slice(&p[..ms.nv]);
    let refs = if ms.hex() { elem::hex_ref() } else { elem::tet_ref() };
    let nc = elem::corners(ms.per);
    for e in 0..ms.count() {
        let el = ms.el(e);
        for (k, &n) in el.iter().enumerate().skip(nc) {
            if out[n as usize].is_nan() {
                let (l, _) = linear(ms.per, refs[k]);
                out[n as usize] = (0..nc).map(|b| l[b] * p[el[b] as usize]).sum();
            }
        }
    }
    out
}

/// A field at every node: "speed", "pressure", "u", "v" or "w".
pub fn nodal3(ms: &Mesh3, st: &State3, id: &str) -> Option<Vec<f64>> {
    Some(match id {
        "speed" => st.u.iter().map(|u| norm(*u)).collect(),
        "pressure" => pressure_nodes(ms, &st.p),
        "u" => st.u.iter().map(|u| u[0]).collect(),
        "v" => st.u.iter().map(|u| u[1]).collect(),
        "w" => st.u.iter().map(|u| u[2]).collect(),
        _ => return None,
    })
}

/// The 3D fields: id, name, kind of unit.
pub const FIELDS3: [(&str, &str, &str); 5] = [("speed", "Speed", "speed"), ("pressure", "Pressure", "pressure"), ("u", "Velocity x", "speed"), ("v", "Velocity y", "speed"), ("w", "Velocity z", "speed")];

/// Where a point is: its element and natural coordinates (Newton on the element's map).
pub fn locate3(ms: &Mesh3, x: P) -> Option<(usize, P)> {
    let tol = 1e-9 * ms.span();
    for e in 0..ms.count() {
        let xyz = ms.xyz(e);
        if (0..3).any(|c| x[c] < xyz.iter().map(|p| p[c]).fold(f64::INFINITY, f64::min) - tol || x[c] > xyz.iter().map(|p| p[c]).fold(f64::NEG_INFINITY, f64::max) + tol) {
            continue;
        }
        let mut xi = if ms.hex() { [0.0; 3] } else { [0.25; 3] };
        for _ in 0..30 {
            let q = qp_at(ms.per, xi);
            let mut j = [[0.0; 3]; 3];
            let mut at = [0.0; 3];
            for (a, p) in xyz.iter().enumerate() {
                for r in 0..3 {
                    at[r] += q.n[a] * p[r];
                    for c in 0..3 {
                        j[r][c] += p[r] * q.dn[a][c];
                    }
                }
            }
            let rr = [x[0] - at[0], x[1] - at[1], x[2] - at[2]];
            // Solve J d = r by Cramer's rule.
            let det = dot(j.map(|r| r[0]), cross(j.map(|r| r[1]), j.map(|r| r[2])));
            if det.abs() < 1e-300 {
                break;
            }
            let col = |k: usize| j.map(|r| r[k]);
            let d = [dot(rr, cross(col(1), col(2))) / det, dot(col(0), cross(rr, col(2))) / det, dot(col(0), cross(col(1), rr)) / det];
            for c in 0..3 {
                xi[c] += d[c];
            }
            if norm(d) < 1e-12 {
                break;
            }
        }
        let e_in = 1e-7;
        let inside = if ms.hex() { xi.iter().all(|v| v.abs() <= 1.0 + e_in) } else { xi.iter().all(|v| *v >= -e_in) && xi.iter().sum::<f64>() <= 1.0 + e_in };
        if inside {
            return Some((e, xi));
        }
    }
    None
}

/// The values at a point of a 3D solution.
#[derive(Clone, Debug, Serialize)]
pub struct Sample3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub u: f64,
    pub v: f64,
    pub w: f64,
    pub speed: f64,
    pub pressure: f64,
    pub inside: bool,
}

pub fn sample3(ms: &Mesh3, st: &State3, x: P) -> Sample3 {
    match locate3(ms, x) {
        Some((e, xi)) => {
            let q = qp_at(ms.per, xi);
            let el = ms.el(e);
            let mut u = [0.0; 3];
            for (a, &n) in el.iter().enumerate() {
                for c in 0..3 {
                    u[c] += q.n[a] * st.u[n as usize][c];
                }
            }
            let p: f64 = (0..elem::corners(ms.per)).map(|b| q.l[b] * st.p[el[b] as usize]).sum();
            Sample3 { x: x[0], y: x[1], z: x[2], u: u[0], v: u[1], w: u[2], speed: norm(u), pressure: p, inside: true }
        }
        None => Sample3 { x: x[0], y: x[1], z: x[2], u: f64::NAN, v: f64::NAN, w: f64::NAN, speed: f64::NAN, pressure: f64::NAN, inside: false },
    }
}

pub struct Values3<'a> {
    pub m: &'a Model,
    pub ms: &'a Mesh3,
    pub st: &'a State3,
    pub residual: &'a [f64],
    pub d: Dofs3,
    /// The boundary of every face (0: an end cap that is a fixed wall).
    pub fb: Vec<u32>,
    pn: Vec<f64>,
}

impl<'a> Values3<'a> {
    pub fn new(m: &'a Model, ms: &'a Mesh3, st: &'a State3, residual: &'a [f64], d: Dofs3) -> Result<Values3<'a>, String> {
        Ok(Values3 { m, ms, st, residual, d, fb: face_boundaries(m, ms)?, pn: pressure_nodes(ms, &st.p) })
    }
    /// The boundaries on the mesh, by id (0: the end caps as fixed walls), in order.
    pub fn ids(&self) -> Vec<u32> {
        let mut v = self.fb.clone();
        v.sort_unstable();
        v.dedup();
        v
    }
    /// ∫ f over a boundary's faces; f gets each point's face shape functions, the face's nodes
    /// and the outward normal times the area element.
    fn integrate(&self, b: u32, mut f: impl FnMut(&[f64], &[u32], P) -> f64) -> f64 {
        let mut sum = 0.0;
        for (face, _) in self.ms.faces.iter().zip(&self.fb).filter(|x| *x.1 == b) {
            let nodes = self.ms.face_nodes(face);
            let xyz: Vec<P> = nodes.iter().map(|&n| self.ms.nodes[n as usize]).collect();
            for ((s, t, _), (_, na)) in elem::face_rule(xyz.len()).into_iter().zip(elem::face_points(&xyz)) {
                let (sh, _) = elem::face_shape(xyz.len(), s, t);
                sum += f(&sh, &nodes, na);
            }
        }
        sum
    }
    pub fn area(&self, b: u32) -> f64 {
        self.integrate(b, |_, _, na| norm(na))
    }
    /// The volume flow out through a boundary (m³/s).
    pub fn flow_rate(&self, b: u32) -> f64 {
        let u = &self.st.u;
        self.integrate(b, |sh, n, na| (0..n.len()).map(|k| sh[k] * dot(u[n[k] as usize], na)).sum())
    }
    pub fn mean_pressure(&self, b: u32) -> f64 {
        let p = &self.pn;
        self.integrate(b, |sh, n, na| norm(na) * (0..n.len()).map(|k| sh[k] * p[n[k] as usize]).sum::<f64>()) / self.area(b).max(1e-300)
    }
    /// Net flow through all boundaries and the flow in (m³/s): mass conservation.
    pub fn balance(&self) -> (f64, f64) {
        let flows: Vec<f64> = self.ids().iter().map(|b| self.flow_rate(*b)).collect();
        (flows.iter().sum(), flows.iter().filter(|f| **f < 0.0).map(|f| -f).sum())
    }
    /// The force of the fluid on a boundary (N: x, y, z), pressure and friction together.
    pub fn force(&self, b: u32) -> P {
        let (ms, d) = (self.ms, self.d);
        let mut mine: Vec<u32> = vec![];
        let mut others: HashSet<u32> = HashSet::new();
        for (face, &fb) in ms.faces.iter().zip(&self.fb) {
            let n = ms.face_nodes(face);
            if fb == b { mine.extend(n) } else { others.extend(n) }
        }
        mine.sort_unstable();
        mine.dedup();
        let mut f = [0.0; 3];
        for &n in mine.iter().filter(|n| !others.contains(n)) {
            for c in 0..3 {
                f[c] -= self.residual[d.u(n as usize, c)];
            }
        }
        // Shared nodes: ∫ (μ ∇u·n − p n) N over this boundary's own faces.
        let mu = self.m.fluid.mu;
        let refs = if ms.hex() { elem::hex_ref() } else { elem::tet_ref() };
        for (face, _) in ms.faces.iter().zip(&self.fb).filter(|x| *x.1 == b) {
            let nodes = ms.face_nodes(face);
            if !nodes.iter().any(|n| others.contains(n)) {
                continue;
            }
            let local = elem::face_nodes(ms.per, face.face as usize);
            let xyz: Vec<P> = nodes.iter().map(|&n| ms.nodes[n as usize]).collect();
            let exyz = ms.xyz(face.el as usize);
            let el = ms.el(face.el as usize);
            for ((s, t, _), (_, na)) in elem::face_rule(xyz.len()).into_iter().zip(elem::face_points(&xyz)) {
                let (sh, _) = elem::face_shape(xyz.len(), s, t);
                let weight: f64 = (0..nodes.len()).filter(|k| others.contains(&nodes[*k])).map(|k| sh[k]).sum();
                if weight == 0.0 {
                    continue;
                }
                // The point in the element's own coordinates (faces are flat in them).
                let mut xi = [0.0; 3];
                for (k, &l) in local.iter().enumerate() {
                    for c in 0..3 {
                        xi[c] += sh[k] * refs[l][c];
                    }
                }
                let q = qp_at(ms.per, xi);
                let g = geo(&exyz, &q, ms.per, elem::corners(ms.per));
                let (mut gu, mut p) = ([[0.0; 3]; 3], 0.0);
                for (a, &n) in el.iter().enumerate() {
                    for i in 0..3 {
                        for j in 0..3 {
                            gu[i][j] += g.g[a][j] * self.st.u[n as usize][i];
                        }
                    }
                }
                for k in 0..elem::corners(ms.per) {
                    p += q.l[k] * self.st.p[el[k] as usize];
                }
                for i in 0..3 {
                    // The traction the fluid puts on the wall is −(μ ∇u·n − p n) with n out of the fluid.
                    f[i] -= weight * (mu * dot(gu[i], na) - p * na[i]);
                }
            }
        }
        f
    }
    /// The direction of the oncoming flow: the mean direction fluid enters through the inlets, or +x.
    pub fn flow_dir(&self) -> P {
        let mut v = [0.0; 3];
        for b in self.ids().into_iter().filter(|b| matches!(self.m.boundary(*b).map(|x| &x.kind), Some(BcKind::Inlet { .. }))) {
            for c in 0..3 {
                v[c] += self.integrate(b, |sh, n, na| norm(na) * (0..n.len()).map(|k| sh[k] * self.st.u[n[k] as usize][c]).sum::<f64>());
            }
        }
        let l = norm(v);
        if l > 0.0 { v.map(|x| x / l) } else { [1.0, 0.0, 0.0] }
    }
    /// Drag (along the oncoming flow), lift (across it in the drawing's plane, to its left) and
    /// the side force (out of the drawing's plane), N.
    pub fn drag_lift(&self, b: u32) -> P {
        let (f, d) = (self.force(b), self.flow_dir());
        let mut l = cross([0.0, 0.0, 1.0], d);
        if norm(l) < 1e-9 {
            l = [0.0, 1.0, 0.0];
        }
        let l = l.map(|x| x / norm(l));
        let s = cross(d, l);
        [dot(f, d), dot(f, l), dot(f, s)]
    }
    pub fn sample(&self, x: P) -> Sample3 {
        sample3(self.ms, self.st, x)
    }
}

/// The nodes of a brick by their place (i, j, k) in {0, 1, 2}³ on its 3 × 3 × 3 grid.
fn hex_grid() -> [[[usize; 3]; 3]; 3] {
    let mut g = [[[0usize; 3]; 3]; 3];
    for (n, r) in elem::hex_ref().iter().enumerate() {
        let i = r.map(|v| (v.round() + 1.0) as usize);
        g[i[0]][i[1]][i[2]] = n;
    }
    g
}

/// An element cut into linear tetrahedra through its nodes (local node numbers): a 10-node
/// tetrahedron into 8, a 27-node brick into 8 small bricks of 6 each.
pub fn sub_tets(per: usize) -> Vec<[usize; 4]> {
    if per == 10 {
        return vec![[0, 4, 6, 7], [4, 1, 5, 8], [6, 5, 2, 9], [7, 8, 9, 3], [4, 9, 5, 6], [4, 9, 6, 7], [4, 9, 7, 8], [4, 9, 8, 5]];
    }
    let g = hex_grid();
    let mut out = vec![];
    for i in 0..2 {
        for j in 0..2 {
            for k in 0..2 {
                let c = [g[i][j][k], g[i + 1][j][k], g[i + 1][j + 1][k], g[i][j + 1][k], g[i][j][k + 1], g[i + 1][j][k + 1], g[i + 1][j + 1][k + 1], g[i][j + 1][k + 1]];
                for t in [[0, 1, 2, 6], [0, 2, 3, 6], [0, 3, 7, 6], [0, 7, 4, 6], [0, 4, 5, 6], [0, 5, 1, 6]] {
                    out.push(t.map(|a| c[a]));
                }
            }
        }
    }
    out
}

/// A plane cut through the flow: triangles (three points each, x y z as f32) and the field at
/// their corners, on the plane `axis` (0 x, 1 y, 2 z) = `at`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Slice {
    pub points: Vec<f32>,
    pub values: Vec<f32>,
}

pub fn slice(ms: &Mesh3, values: &[f64], axis: usize, at: f64) -> Slice {
    let subs = sub_tets(ms.per);
    let mut out = Slice::default();
    for e in 0..ms.count() {
        let el = ms.el(e);
        let (lo, hi) = el.iter().map(|&n| ms.nodes[n as usize][axis]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        if at < lo || at > hi {
            continue;
        }
        for t in &subs {
            let n = t.map(|a| el[a] as usize);
            let s = n.map(|q| ms.nodes[q][axis] - at);
            let above: Vec<usize> = (0..4).filter(|&k| s[k] > 0.0).collect();
            let below: Vec<usize> = (0..4).filter(|&k| s[k] <= 0.0).collect();
            if above.is_empty() || below.is_empty() {
                continue;
            }
            let cut = |a: usize, b: usize| {
                let f = s[a] / (s[a] - s[b]);
                let (pa, pb) = (ms.nodes[n[a]], ms.nodes[n[b]]);
                ([0, 1, 2].map(|c| pa[c] + f * (pb[c] - pa[c])), values[n[a]] + f * (values[n[b]] - values[n[a]]))
            };
            let pts: Vec<(P, f64)> = if above.len() == 1 || below.len() == 1 {
                let (one, rest) = if above.len() == 1 { (above[0], &below) } else { (below[0], &above) };
                rest.iter().map(|&r| cut(one, r)).collect()
            } else {
                let (a, b, c, d) = (above[0], above[1], below[0], below[1]);
                vec![cut(a, c), cut(a, d), cut(b, d), cut(b, c)]
            };
            let tri = |out: &mut Slice, i: usize, j: usize, k: usize| {
                for &q in &[i, j, k] {
                    out.points.extend(pts[q].0.map(|v| v as f32));
                    out.values.push(pts[q].1 as f32);
                }
            };
            tri(&mut out, 0, 1, 2);
            if pts.len() == 4 {
                tri(&mut out, 0, 2, 3);
            }
        }
    }
    out
}

/// A monitor's value on a 3D solution and its kind of unit (NaN for what 3D does not have yet:
/// temperatures and heat; a point monitor reads the middle of the depth).
pub fn monitor3(v: &Values3, kind: &flow_core::model::MonitorKind) -> (f64, &'static str) {
    use flow_core::model::MonitorKind::*;
    let mid = || {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &v.ms.nodes {
            lo = lo.min(p[2]);
            hi = hi.max(p[2]);
        }
        (lo + hi) / 2.0
    };
    match kind {
        Drag { boundary } => (v.drag_lift(*boundary)[0], "force"),
        Lift { boundary } => (v.drag_lift(*boundary)[1], "force"),
        FlowRate { boundary } => (v.flow_rate(*boundary), "flow"),
        PressureDrop { from, to } => (v.mean_pressure(*from) - v.mean_pressure(*to), "pressure"),
        Speed { x, y } => (v.sample([*x, *y, mid()]).speed, "speed"),
        MeanTemperature { .. } | Temperature { .. } => (f64::NAN, "temp"),
        HeatFlow { .. } => (f64::NAN, "power"),
        Nusselt { .. } => (f64::NAN, "ratio"),
        HeatStored => (f64::NAN, "energy"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_mesh::three::mesh3::cube;

    #[test]
    fn a_cut_through_a_cube_covers_its_section_and_carries_a_linear_field_exactly() {
        for ms in [cube(2)] {
            let f: Vec<f64> = ms.nodes.iter().map(|p| 2.0 * p[0] - p[1] + 0.5).collect();
            let s = slice(&ms, &f, 2, 0.37);
            let mut area = 0.0;
            for t in s.points.chunks(9) {
                let p = |k: usize| [t[3 * k] as f64, t[3 * k + 1] as f64, t[3 * k + 2] as f64];
                area += 0.5 * norm(cross(elem::sub(p(1), p(0)), elem::sub(p(2), p(0))));
            }
            assert!((area - 1.0).abs() < 1e-6, "{area}");
            for (k, v) in s.values.iter().enumerate() {
                let p = &s.points[3 * k..3 * k + 3];
                assert!((*v as f64 - (2.0 * p[0] as f64 - p[1] as f64 + 0.5)).abs() < 1e-5);
                assert!((p[2] as f64 - 0.37).abs() < 1e-6);
            }
            // A point inside, found and read.
            let st = State3 { u: ms.nodes.iter().map(|p| [p[1], 0.0, 0.0]).collect(), p: ms.nodes[..ms.nv].iter().map(|p| p[0]).collect() };
            let x = sample3(&ms, &st, [0.3, 0.7, 0.55]);
            assert!(x.inside && (x.u - 0.7).abs() < 1e-12 && (x.pressure - 0.3).abs() < 1e-12, "{x:?}");
            assert!(!sample3(&ms, &st, [1.3, 0.7, 0.55]).inside);
        }
    }
}
