//! 3D assembly (0.2.12): the residual of steady incompressible Navier–Stokes on 27-node bricks
//! (Q2–Q1) or 10-node tetrahedra (P2–P1), and its Picard or Newton Jacobian. The equations are
//! those of 2D (`crate::assemble`), in three components:
//!   R_u = ∫ ρ (u·∇u)·v + μ ∇u:∇v − p ∇·v + γ (∇·u)(∇·v) − F·v  +  ∫_out p_out n·v
//!   R_p = −∫ q ∇·u
//! (the Laplace form of the viscous term, so a pressure outlet is the plain "do nothing" condition).
//! Unknowns: three velocities on every node (node by node), then a pressure on every corner node.

use super::fe::{geo, table, Table, CMAX, NMAX};
use super::{Dofs3, Setup3};
use crate::sparse::Csc;
use flow_mesh::three::elem::{self, P};
use flow_mesh::three::Mesh3;

/// Most unknowns of one element: 27 × 3 velocities and 8 pressures.
pub const NL: usize = 3 * NMAX + CMAX;

/// The free unknowns: `map[dof]` is its row in the reduced system, or usize::MAX when fixed.
pub struct Free3 {
    pub map: Vec<usize>,
    pub n: usize,
    /// The block of each reduced row: 0 momentum, 1 continuity.
    pub block: Vec<u8>,
}

impl Free3 {
    pub fn new(d: Dofs3, s: &Setup3) -> Free3 {
        let mut map = vec![usize::MAX; d.n()];
        let mut block = vec![];
        let mut n = 0;
        for (i, slot) in map.iter_mut().enumerate() {
            let fixed = if i < 3 * d.nn { s.vel[i].is_some() } else { s.pin == Some(i - 3 * d.nn) };
            if !fixed {
                *slot = n;
                n += 1;
                block.push(u8::from(i >= 3 * d.nn));
            }
        }
        Free3 { map, n, block }
    }
    /// The residual of the reduced system.
    pub fn fold(&self, r: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.n];
        for (i, v) in r.iter().enumerate() {
            if self.map[i] != usize::MAX {
                out[self.map[i]] = *v;
            }
        }
        out
    }
}

/// Every node's neighbours: the nodes of every element it belongs to (itself included), sorted.
pub fn neighbours(m: &Mesh3) -> Vec<Vec<u32>> {
    let mut adj: Vec<Vec<u32>> = vec![vec![]; m.nodes.len()];
    for e in 0..m.count() {
        let el = m.el(e);
        for &a in el {
            adj[a as usize].extend_from_slice(el);
        }
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
        a.dedup();
        a.shrink_to_fit();
    }
    adj
}

/// The pattern of the reduced Jacobian: an unknown couples with the unknowns of every node that
/// shares an element with its own (pressures never with pressures).
pub fn pattern(m: &Mesh3, d: Dofs3, f: &Free3) -> Csc {
    let adj = neighbours(m);
    let mut cols: Vec<Vec<usize>> = vec![vec![]; f.n];
    let push = |col: &mut Vec<usize>, dof: usize| {
        if f.map[dof] != usize::MAX {
            col.push(f.map[dof]);
        }
    };
    for (node, near) in adj.iter().enumerate() {
        let (mut vel, mut pre) = (vec![], vec![]);
        for &q in near {
            let q = q as usize;
            for c in 0..3 {
                push(&mut vel, d.u(q, c));
            }
            if q < d.nv {
                push(&mut pre, d.p(q));
            }
        }
        for c in 0..3 {
            let col = f.map[d.u(node, c)];
            if col != usize::MAX {
                cols[col] = vel.iter().chain(&pre).copied().collect();
            }
        }
        if node < d.nv {
            let col = f.map[d.p(node)];
            if col != usize::MAX {
                cols[col] = vel;
            }
        }
    }
    Csc::from_columns(cols)
}

/// What every element needs besides itself.
#[derive(Clone, Copy)]
pub(crate) struct Ctx3<'a> {
    pub(crate) m: &'a Mesh3,
    s: &'a Setup3,
    pub(crate) d: Dofs3,
    x: &'a [f64],
    lam: f64,
    newton: bool,
    pub(crate) want: bool,
    t: &'static Table,
}

impl<'a> Ctx3<'a> {
    pub(crate) fn new(m: &'a Mesh3, s: &'a Setup3, d: Dofs3, x: &'a [f64], lam: f64, newton: bool, want: bool) -> Ctx3<'a> {
        Ctx3 { m, s, d, x, lam, newton, want, t: table(m.per) }
    }
}

/// An element's unknowns in local order: velocities node by node, then the corner pressures.
pub(crate) fn element_dofs(m: &Mesh3, d: Dofs3, e: usize, idx: &mut [usize]) -> usize {
    let el = m.el(e);
    let per = m.per;
    for (a, &n) in el.iter().enumerate() {
        for i in 0..3 {
            idx[3 * a + i] = d.u(n as usize, i);
        }
    }
    let nc = elem::corners(per);
    for b in 0..nc {
        idx[3 * per + b] = d.p(el[b] as usize);
    }
    3 * per + nc
}

/// One element: residual `re`, Jacobian `ke` (nl × nl, row-major, when wanted) and unknowns `idx`.
/// Returns nl.
pub(crate) fn element(c: &Ctx3, e: usize, ke: &mut [f64], re: &mut [f64], idx: &mut [usize]) -> usize {
    let Ctx3 { m, s, d, x, lam, newton, want, t } = *c;
    let (per, nc) = (t.per, t.nc);
    let nl = element_dofs(m, d, e, idx);
    let el = m.el(e);
    let mut xyz = [[0.0; 3]; NMAX];
    let mut ue = [[0.0; 3]; NMAX];
    for (a, &n) in el.iter().enumerate() {
        xyz[a] = m.nodes[n as usize];
        ue[a] = [x[d.u(n as usize, 0)], x[d.u(n as usize, 1)], x[d.u(n as usize, 2)]];
    }
    let mut pe = [0.0; CMAX];
    for b in 0..nc {
        pe[b] = x[idx[3 * per + b]];
    }
    re[..nl].fill(0.0);
    if want {
        ke[..nl * nl].fill(0.0);
    }
    let (rho, mu, gd) = (s.rho, s.mu, s.grad_div);
    for q in &t.qp {
        let g = geo(&xyz[..per], q, per, nc);
        let w = g.det * q.w;
        let (mut u, mut gu, mut p) = ([0.0; 3], [[0.0; 3]; 3], 0.0);
        for a in 0..per {
            for i in 0..3 {
                u[i] += q.n[a] * ue[a][i];
                for j in 0..3 {
                    gu[i][j] += g.g[a][j] * ue[a][i];
                }
            }
        }
        for b in 0..nc {
            p += q.l[b] * pe[b];
        }
        let div = gu[0][0] + gu[1][1] + gu[2][2];
        let conv = [0, 1, 2].map(|i| u[0] * gu[i][0] + u[1] * gu[i][1] + u[2] * gu[i][2]);
        let body = match &s.force { Some(f) => f(g.x).map(|v| v * lam), None => [0.0; 3] };
        for a in 0..per {
            let (na, ga) = (q.n[a], g.g[a]);
            for i in 0..3 {
                let visc = mu * (gu[i][0] * ga[0] + gu[i][1] * ga[1] + gu[i][2] * ga[2]);
                re[3 * a + i] += w * ((rho * conv[i] - body[i]) * na + visc - p * ga[i] + gd * div * ga[i]);
            }
        }
        for b in 0..nc {
            re[3 * per + b] -= w * q.l[b] * div;
        }
        if !want {
            continue;
        }
        let mut adv = [0.0; NMAX];
        for b in 0..per {
            adv[b] = u[0] * g.g[b][0] + u[1] * g.g[b][1] + u[2] * g.g[b][2];
        }
        for a in 0..per {
            let (na, ga) = (q.n[a], g.g[a]);
            for b in 0..per {
                let gb = g.g[b];
                let same = w * (rho * adv[b] * na + mu * (ga[0] * gb[0] + ga[1] * gb[1] + ga[2] * gb[2]));
                let nn = w * rho * q.n[b] * na;
                for i in 0..3 {
                    let row = &mut ke[(3 * a + i) * nl + 3 * b..(3 * a + i) * nl + 3 * b + 3];
                    row[i] += same;
                    if newton {
                        for j in 0..3 {
                            row[j] += nn * gu[i][j];
                        }
                    }
                    if gd != 0.0 {
                        for j in 0..3 {
                            row[j] += w * gd * ga[i] * gb[j];
                        }
                    }
                }
            }
            for b in 0..nc {
                let lb = w * q.l[b];
                for i in 0..3 {
                    let v = -lb * ga[i];
                    ke[(3 * a + i) * nl + 3 * per + b] += v;
                    ke[(3 * per + b) * nl + 3 * a + i] += v;
                }
            }
        }
    }
    nl
}

/// The outlet loads ∫ p_out n·v over each open face (serial: faces are few). The face's points
/// and outward normals come from its own curved geometry.
fn boundary(c: &Ctx3, r: &mut [f64]) {
    let (m, s, d) = (c.m, c.s, c.d);
    for &(fi, pressure) in &s.outlets {
        if pressure == 0.0 {
            continue;
        }
        let f = &m.faces[fi];
        let nodes = m.face_nodes(f);
        let xyz: Vec<P> = nodes.iter().map(|&n| m.nodes[n as usize]).collect();
        for ((sx, tx, _), (_, na)) in elem::face_rule(xyz.len()).into_iter().zip(elem::face_points(&xyz)) {
            let (sh, _) = elem::face_shape(xyz.len(), sx, tx);
            for (k, &n) in nodes.iter().enumerate() {
                for i in 0..3 {
                    r[d.u(n as usize, i)] += pressure * c.lam * na[i] * sh[k];
                }
            }
        }
    }
}

/// The residual of every equation (at fixed unknowns: the reaction) and, when `jac` is given, the
/// Jacobian on the free unknowns. With `plan`, on every core of the pool, the same to the last bit.
#[allow(clippy::too_many_arguments)]
pub fn assemble3(plan: Option<&super::par::Plan3>, m: &Mesh3, s: &Setup3, d: Dofs3, x: &[f64], lam: f64, newton: bool, jac: Option<(&mut Csc, &Free3)>) -> Vec<f64> {
    let mut r = vec![0.0; d.n()];
    let c = Ctx3::new(m, s, d, x, lam, newton, jac.is_some());
    match plan.filter(|p| p.fits(m, jac.as_ref().map(|(j, _)| &**j))) {
        Some(p) => p.run(&c, &mut r, jac),
        None => {
            let mut jac = jac;
            if let Some((j, _)) = jac.as_mut() {
                j.clear();
            }
            let (mut ke, mut re, mut idx) = (vec![0.0; NL * NL], [0.0; NL], [0usize; NL]);
            for e in 0..m.count() {
                let nl = element(&c, e, &mut ke, &mut re, &mut idx);
                for a in 0..nl {
                    r[idx[a]] += re[a];
                }
                if let Some((j, f)) = jac.as_mut() {
                    for a in 0..nl {
                        let row = f.map[idx[a]];
                        if row == usize::MAX { continue; }
                        for b in 0..nl {
                            let v = ke[a * nl + b];
                            let col = f.map[idx[b]];
                            if v != 0.0 && col != usize::MAX {
                                j.add(row, col, v);
                            }
                        }
                    }
                }
            }
        }
    }
    boundary(&c, &mut r);
    r
}

/// The diagonal of the velocity mass matrix ∫ Nₐ² on each free velocity row (0 on pressure rows),
/// for the iterative solver's preconditioner.
pub fn mass_diagonal3(m: &Mesh3, d: Dofs3, f: &Free3) -> Vec<f64> {
    let t = table(m.per);
    let mut out = vec![0.0; f.n];
    for e in 0..m.count() {
        let xyz = m.xyz(e);
        for q in &t.qp {
            let w = geo(&xyz, q, t.per, t.nc).det * q.w;
            for (a, &n) in m.el(e).iter().enumerate() {
                for i in 0..3 {
                    let row = f.map[d.u(n as usize, i)];
                    if row != usize::MAX {
                        out[row] += w * q.n[a] * q.n[a];
                    }
                }
            }
        }
    }
    out
}
