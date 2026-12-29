//! The Spalart–Allmaras turbulence model (0.2.15): one transport equation for ν̃, from which the
//! eddy viscosity ν_t = ν̃ f_v1 enters momentum (`Setup::eddy`).
//!
//! The model (Spalart & Allmaras 1992, 1994), in the form without the trip term (f_t2 = 0, the
//! "SA-noft2" of the NASA Turbulence Modeling Resource), with the negative-ν̃ branch and the
//! modified vorticity S̃ of Allmaras, Johnson & Spalart (2012), steady:
//!   u·∇ν̃ = P − D + (1/σ)[∇·((ν + ν̃ f_n)∇ν̃) + c_b2 |∇ν̃|²]
//! where, for ν̃ ≥ 0 (χ = ν̃/ν):
//!   P = c_b1 S̃ ν̃,  D = c_w1 f_w (ν̃/d)²,  f_n = 1,
//!   f_v1 = χ³/(χ³ + c_v1³),  f_v2 = 1 − χ/(1 + χ f_v1),  S̄ = ν̃ f_v2/(κ² d²),
//!   S̃ = Ω + S̄ when S̄ ≥ −c_v2 Ω, else Ω + Ω (c_v2² Ω + c_v3 S̄)/((c_v3 − 2 c_v2) Ω − S̄),
//!   r = min(ν̃/(S̃ κ² d²), 10),  g = r + c_w2 (r⁶ − r),  f_w = g [(1 + c_w3⁶)/(g⁶ + c_w3⁶)]^(1/6);
//! and for ν̃ < 0:
//!   P = c_b1 (1 − c_t3) Ω ν̃,  D = −c_w1 (ν̃/d)²,  f_n = (c_n1 + χ³)/(c_n1 − χ³),  ν_t = 0.
//! Ω = |∂v/∂x − ∂u/∂y|, d the distance to the nearest wall (`wall`). Walls hold ν̃ = 0, inlets
//! ν̃ = (ratio) ν, outlets and symmetry lines are natural ((ν + ν̃)∂ν̃/∂n = 0).
//!
//! Discretisation: ν̃ on the six nodes of each element (as the velocity), Galerkin plus SUPG
//! (Brooks & Hughes 1982) with the strong residual and τ = [(2|u|/h)² + (4κ/h²)²]^(−1/2),
//! κ = (ν + ν̃ f_n)/σ, h as for momentum (`assemble`). Always stabilised: the equation is
//! convection-dominated away from walls. Each element's Jacobian is found by differences of its
//! own residual (six extra evaluations), so it is exact up to their round-off whatever the branch.
//!
//! Coupling (`solve_rans`): segregated. Momentum and continuity are solved by Newton with μ_t held
//! (`solve::Run::level`), then ν̃ takes pseudo-time Newton steps with the velocity held (local
//! steps from a CFL number that grows as the residual falls, to plain Newton), and round again,
//! until both residuals are below the tolerance at the start of a round.

use crate::assemble::{assemble_with, Load};
use crate::fe::{geo, laplacians, QP};
use crate::par::with_threads;
use crate::setup::Setup;
use crate::solve::{describe, linear_note, prepare, End, Solved, State, Stats, Step};
use crate::sparse::{Csc, LinearSolver, SparseLu};
use crate::wall::Walls;
use flow_core::model::{BcKind, Model, SolverSettings};
use flow_mesh::Mesh;
use rayon::prelude::*;
use std::sync::Arc;

pub const CB1: f64 = 0.1355;
pub const SIGMA: f64 = 2.0 / 3.0;
pub const CB2: f64 = 0.622;
pub const KAPPA: f64 = 0.41;
pub const CW2: f64 = 0.3;
pub const CW3: f64 = 2.0;
pub const CV1: f64 = 7.1;
pub const CT3: f64 = 1.2;
pub const CV2: f64 = 0.7;
pub const CV3: f64 = 0.9;
pub const CN1: f64 = 16.0;
/// c_w1 = c_b1/κ² + (1 + c_b2)/σ.
pub const CW1: f64 = CB1 / (KAPPA * KAPPA) + (1.0 + CB2) / SIGMA;

/// f_v1 at χ = ν̃/ν (0 for χ ≤ 0).
pub fn fv1(chi: f64) -> f64 {
    if chi <= 0.0 { 0.0 } else { let c3 = chi * chi * chi; c3 / (c3 + CV1 * CV1 * CV1) }
}

/// The eddy viscosity ν_t = ν̃ f_v1 (m²/s; zero where ν̃ < 0).
pub fn eddy(nt: f64, nu: f64) -> f64 {
    if nt > 0.0 { nt * fv1(nt / nu) } else { 0.0 }
}

/// The model's source terms and diffusivity at a point: (P, D, κ = (ν + ν̃ f_n)/σ).
pub fn sources(nt: f64, omega: f64, d: f64, nu: f64) -> (f64, f64, f64) {
    let chi = nt / nu;
    if nt >= 0.0 {
        let f1 = fv1(chi);
        let fv2 = 1.0 - chi / (1.0 + chi * f1);
        let kd2 = KAPPA * KAPPA * d * d;
        let sbar = nt * fv2 / kd2;
        let st = if sbar >= -CV2 * omega { omega + sbar } else { omega + omega * (CV2 * CV2 * omega + CV3 * sbar) / ((CV3 - 2.0 * CV2) * omega - sbar) };
        let r = if st > 0.0 { (nt / (st * kd2)).min(10.0) } else { 10.0 };
        let g = r + CW2 * (r.powi(6) - r);
        let c6 = CW3.powi(6);
        let fw = g * ((1.0 + c6) / (g.powi(6) + c6)).powf(1.0 / 6.0);
        (CB1 * st * nt, CW1 * fw * (nt / d) * (nt / d), (nu + nt) / SIGMA)
    } else {
        let c3 = chi * chi * chi;
        let fnn = (CN1 + c3) / (CN1 - c3);
        (CB1 * (1.0 - CT3) * omega * nt, -CW1 * (nt / d) * (nt / d), (nu + nt * fnn) / SIGMA)
    }
}

/// The model's problem on a mesh: the fluid, which nodes hold ν̃ and at what, the periodic nodes,
/// and the wall distance at the nodes and at every element's quadrature points.
#[derive(Clone)]
pub struct Sa {
    pub rho: f64,
    pub nu: f64,
    /// ν̃ held at a node (walls 0, inlets the inflow's value).
    pub fixed: Vec<Option<f64>>,
    /// Nodes that follow others (periodic pairs): (node, [(node, weight)]).
    pub repeats: Vec<(usize, Vec<(usize, f64)>)>,
    /// Distance to the nearest wall at every node, and at every quadrature point (`fe::QP`).
    pub wall: Vec<f64>,
    pub wall_q: Vec<[f64; 7]>,
    /// ν̃ coming in at inlets.
    pub inflow: f64,
    /// A speed and a length for the first guess of ν̃ (the flow's own, else from its pressures).
    pub speed: f64,
    pub length: f64,
}

impl Sa {
    /// The model on a mesh with walls on `walls` (mesh edge numbers) and ν̃ = `inflow` held on the
    /// nodes of `inlets` (walls win where they meet), following `s` for periodic pairs.
    pub fn new(mesh: &Mesh, s: &Setup, walls: &[usize], inlets: &[usize], inflow: f64, speed: f64, length: f64) -> Result<Sa, String> {
        if walls.is_empty() {
            return Err("The turbulence model needs a wall: without one there is no turbulence for it to make.".into());
        }
        let nn = mesh.nodes.len();
        let mut fixed = vec![None; nn];
        for &i in inlets {
            for n in mesh.edges[i].n {
                fixed[n as usize] = Some(inflow);
            }
        }
        for &i in walls {
            for n in mesh.edges[i].n {
                fixed[n as usize] = Some(0.0);
            }
        }
        let geo_walls = Walls::new(walls.iter().map(|&i| mesh.edges[i].n.map(|n| mesh.nodes[n as usize])).collect());
        let wall = geo_walls.distances(&mesh.nodes);
        let wall_q: Vec<[f64; 7]> = mesh.tris.par_iter().map(|t| {
            let xy = t.map(|n| mesh.nodes[n as usize]);
            let mut out = [0.0; 7];
            for (k, q) in QP.iter().enumerate() {
                out[k] = geo_walls.distance(geo(&xy, q.0, q.1).x);
            }
            out
        }).collect();
        let repeats = s.repeats.iter().filter(|(n, _)| fixed[*n].is_none()).cloned().collect();
        Ok(Sa { rho: s.rho, nu: s.mu / s.rho, fixed, repeats, wall, wall_q, inflow, speed, length })
    }

    /// The model a model asks for, on its mesh and with its flow problem.
    pub fn from_model(m: &Model, mesh: &Mesh, s: &Setup) -> Result<Sa, String> {
        let (mut walls, mut inlets) = (vec![], vec![]);
        for (i, e) in mesh.edges.iter().enumerate() {
            match m.boundary(e.boundary).map(|b| &b.kind) {
                Some(BcKind::Wall { .. }) => walls.push(i),
                Some(BcKind::Inlet { .. } | BcKind::PressureInlet { .. }) => inlets.push(i),
                _ => {}
            }
        }
        let n = flow_core::numbers::numbers(m);
        let nu = m.fluid.nu();
        // Flows driven by pressure alone: a speed from the largest pressure difference.
        let dp = m.boundaries.iter().filter_map(|b| match b.kind { BcKind::Outlet { pressure } | BcKind::PressureInlet { pressure } => Some(pressure.abs()), BcKind::Periodic { pressure_drop, .. } => Some(pressure_drop.abs()), _ => None }).fold(0.0, f64::max);
        let speed = if n.speed > 0.0 { n.speed } else { (dp / m.fluid.rho).sqrt() };
        Sa::new(mesh, s, &walls, &inlets, m.physics.turbulence.inlet_ratio * nu, speed, n.length.max(1e-300))
    }

    /// The eddy viscosity ν_t at every node.
    pub fn nut(&self, nt: &[f64]) -> Vec<f64> {
        nt.iter().map(|v| eddy(*v, self.nu)).collect()
    }

    /// A first ν̃: the inflow's value, plus κ u* d near walls (the log layer's ν̃ for a friction
    /// speed u* of 5% of the flow's speed), no more than for a tenth of the region's size away.
    pub fn guess(&self) -> Vec<f64> {
        let us = 0.05 * self.speed;
        let cap = 0.1 * self.length;
        self.wall.iter().zip(&self.fixed).map(|(d, f)| f.unwrap_or(self.inflow + KAPPA * us * d.min(cap))).collect()
    }
}

/// Every node in terms of nodes that follow nothing (themselves, or a periodic node's partners).
struct Map {
    /// Free row of each node (usize::MAX: held or following).
    row: Vec<usize>,
    n: usize,
    /// For each node, the nodes it is made of with their weights.
    rep: Vec<Vec<(usize, f64)>>,
}

impl Map {
    fn new(sa: &Sa) -> Map {
        let nn = sa.fixed.len();
        let mut rep: Vec<Vec<(usize, f64)>> = (0..nn).map(|i| vec![(i, 1.0)]).collect();
        let follows: std::collections::HashMap<usize, &Vec<(usize, f64)>> = sa.repeats.iter().map(|(n, m)| (*n, m)).collect();
        // A partner node may itself follow another (at a corner): resolve a few levels.
        for (&n, masters) in &follows {
            let mut out: Vec<(usize, f64)> = masters.to_vec();
            for _ in 0..4 {
                if !out.iter().any(|(m, _)| follows.contains_key(m)) {
                    break;
                }
                out = out.iter().flat_map(|&(m, w)| match follows.get(&m) { Some(ms) => ms.iter().map(|&(k, v)| (k, v * w)).collect::<Vec<_>>(), None => vec![(m, w)] }).collect();
            }
            rep[n] = out;
        }
        let mut row = vec![usize::MAX; nn];
        let mut n = 0;
        for i in 0..nn {
            if sa.fixed[i].is_none() && !follows.contains_key(&i) {
                row[i] = n;
                n += 1;
            }
        }
        Map { row, n, rep }
    }
    /// The free rows a node's equation goes to, with weights.
    fn spread(&self, node: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.rep[node].iter().filter(|(m, _)| self.row[*m] != usize::MAX).map(|&(m, w)| (self.row[m], w))
    }
    /// Set the held and following nodes of ν̃.
    fn apply(&self, sa: &Sa, nt: &mut [f64]) {
        for (i, f) in sa.fixed.iter().enumerate() {
            if let Some(v) = f { nt[i] = *v; }
        }
        for (i, r) in self.rep.iter().enumerate() {
            if !(r.len() == 1 && r[0].0 == i) {
                nt[i] = r.iter().map(|(m, w)| w * nt[*m]).sum();
            }
        }
    }
    fn fold(&self, r: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.n];
        for (i, v) in r.iter().enumerate() {
            for (row, w) in self.spread(i) {
                out[row] += w * v;
            }
        }
        out
    }
    fn pattern(&self, mesh: &Mesh) -> Csc {
        let mut cols: Vec<Vec<usize>> = vec![vec![]; self.n];
        let mut rows = Vec::with_capacity(16);
        for t in &mesh.tris {
            rows.clear();
            for &k in t {
                rows.extend(self.spread(k as usize).map(|x| x.0));
            }
            for &c in &rows {
                cols[c].extend_from_slice(&rows);
            }
        }
        for c in &mut cols {
            c.sort_unstable();
            c.dedup();
        }
        Csc::from_columns(cols)
    }
}

/// What one element needs, worked out once per assembly: its quadrature points' weights, shape
/// functions, velocity, vorticity, wall distance and SUPG test functions.
struct Elem {
    w: [f64; 7],
    n: [[f64; 6]; 7],
    dn: [[[f64; 2]; 6]; 7],
    u: [[f64; 2]; 7],
    omega: [f64; 7],
    d: [f64; 7],
    lap: [f64; 6],
    /// u·∇N for each shape function, and the element length along the flow (halved for P2).
    adv: [[f64; 6]; 7],
    h: [f64; 7],
}

impl Elem {
    fn new(mesh: &Mesh, ei: usize, u: &[[f64; 2]], sa: &Sa) -> Elem {
        let tri = &mesh.tris[ei];
        let xy = tri.map(|n| mesh.nodes[n as usize]);
        let (lap, gl) = laplacians(&xy);
        let mut e = Elem { w: [0.0; 7], n: [[0.0; 6]; 7], dn: [[[0.0; 2]; 6]; 7], u: [[0.0; 2]; 7], omega: [0.0; 7], d: [0.0; 7], lap, adv: [[0.0; 6]; 7], h: [0.0; 7] };
        for (k, q) in QP.iter().enumerate() {
            let g = geo(&xy, q.0, q.1);
            e.w[k] = g.det * q.2;
            e.n[k] = g.n;
            e.dn[k] = g.dn;
            let (mut uq, mut gu) = ([0.0; 2], [[0.0; 2]; 2]);
            for a in 0..6 {
                let ua = u[tri[a] as usize];
                for i in 0..2 {
                    uq[i] += g.n[a] * ua[i];
                    gu[i][0] += g.dn[a][0] * ua[i];
                    gu[i][1] += g.dn[a][1] * ua[i];
                }
            }
            e.u[k] = uq;
            e.omega[k] = (gu[1][0] - gu[0][1]).abs();
            e.d[k] = sa.wall_q[ei][k].max(1e-300);
            for a in 0..6 {
                e.adv[k][a] = uq[0] * g.dn[a][0] + uq[1] * g.dn[a][1];
            }
            let speed = uq[0].hypot(uq[1]);
            let along: f64 = (0..3).map(|j| (uq[0] * gl[j][0] + uq[1] * gl[j][1]).abs()).sum();
            e.h[k] = 0.5 * if along > 1e-300 * speed && speed > 0.0 { 2.0 * speed / along } else { g.det.abs().sqrt() };
        }
        e
    }

    /// The element's residual for its six values of ν̃.
    fn residual(&self, nu: f64, v: &[f64; 6]) -> [f64; 6] {
        self.weighed(nu, v).0
    }

    /// The residual, and the size of the terms it balances at each node (Σ ∫ (|u·∇ν̃| + |P| + |D|
    /// + c_b2/σ |∇ν̃|²) |N_a| + |κ ∇ν̃·∇N_a|): the scale of "converged".
    fn weighed(&self, nu: f64, v: &[f64; 6]) -> ([f64; 6], [f64; 6]) {
        let mut re = [0.0; 6];
        let mut size = [0.0; 6];
        let lapv: f64 = (0..6).map(|a| self.lap[a] * v[a]).sum();
        for k in 0..7 {
            let (n, dn) = (&self.n[k], &self.dn[k]);
            let (mut t, mut g) = (0.0, [0.0; 2]);
            for a in 0..6 {
                t += n[a] * v[a];
                g[0] += dn[a][0] * v[a];
                g[1] += dn[a][1] * v[a];
            }
            let (p, dst, kap) = sources(t, self.omega[k], self.d[k], nu);
            let ugt = self.u[k][0] * g[0] + self.u[k][1] * g[1];
            let g2 = g[0] * g[0] + g[1] * g[1];
            let local = ugt - p + dst - CB2 / SIGMA * g2;
            // The strong residual (the diffusion from the corners' Laplacian).
            let strong = local - g2 / SIGMA - kap * lapv;
            let speed = self.u[k][0].hypot(self.u[k][1]);
            let h = self.h[k];
            let tau = 1.0 / ((2.0 * speed / h).powi(2) + (4.0 * kap.abs() / (h * h)).powi(2)).sqrt().max(1e-300);
            let w = self.w[k];
            let terms = ugt.abs() + p.abs() + dst.abs() + CB2 / SIGMA * g2;
            for a in 0..6 {
                let flux = kap * (g[0] * dn[a][0] + g[1] * dn[a][1]);
                re[a] += w * (local * n[a] + flux + tau * self.adv[k][a] * strong);
                size[a] += w.abs() * (terms * n[a].abs() + flux.abs());
            }
        }
        (re, size)
    }

    /// The residual and its Jacobian (by differences) for ν̃.
    fn linear(&self, nu: f64, v: &[f64; 6]) -> ([f64; 6], [[f64; 6]; 6]) {
        let r0 = self.residual(nu, v);
        let mut k = [[0.0; 6]; 6];
        for b in 0..6 {
            let h = 1e-7 * (v[b].abs() + nu);
            let mut vp = *v;
            vp[b] += h;
            let rp = self.residual(nu, &vp);
            for a in 0..6 {
                k[a][b] = (rp[a] - r0[a]) / h;
            }
        }
        (r0, k)
    }
}

/// The model's discrete problem on a mesh, ready to assemble and step.
pub struct SaRun<'a> {
    mesh: &'a Mesh,
    pub sa: Sa,
    map: Map,
    jac: Csc,
    lu: SparseLu,
    /// ∫ N_a² over each node's elements (the diagonal of the mass matrix).
    mass: Vec<f64>,
    /// The CFL number of the next pseudo-time step.
    pub cfl: f64,
    /// Steps taken.
    pub steps: u32,
}

impl<'a> SaRun<'a> {
    pub fn new(mesh: &'a Mesh, sa: Sa) -> SaRun<'a> {
        let map = Map::new(&sa);
        let jac = map.pattern(mesh);
        let mut mass = vec![0.0; mesh.nodes.len()];
        for t in &mesh.tris {
            let xy = t.map(|n| mesh.nodes[n as usize]);
            for q in QP {
                let g = geo(&xy, q.0, q.1);
                for a in 0..6 {
                    mass[t[a] as usize] += (g.det * q.2).abs() * g.n[a] * g.n[a];
                }
            }
        }
        SaRun { mesh, sa, map, jac, lu: SparseLu::default(), mass, cfl: 10.0, steps: 0 }
    }

    /// Hold the fixed and following nodes of ν̃ at their values.
    pub fn apply(&self, nt: &mut [f64]) {
        self.map.apply(&self.sa, nt);
    }

    /// The residual at every node (held nodes included), and, when asked, the Jacobian on the
    /// free nodes with each node's pseudo-time rate (|u|/h + κ/h², h the element's height).
    fn assemble(&mut self, u: &[[f64; 2]], nt: &[f64], jac: bool) -> (Vec<f64>, Vec<f64>, f64) {
        let (mesh, sa) = (self.mesh, &self.sa);
        let parts: Vec<([f64; 6], [[f64; 6]; 6], f64, [f64; 6])> = (0..mesh.tris.len()).into_par_iter().map(|ei| {
            let t = &mesh.tris[ei];
            let e = Elem::new(mesh, ei, u, sa);
            let v = t.map(|n| nt[n as usize]);
            // The element's height (twice its area over its longest side) and its rate.
            let p = [mesh.nodes[t[0] as usize], mesh.nodes[t[1] as usize], mesh.nodes[t[2] as usize]];
            let area = 0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs();
            let long = (0..3).map(|i| (p[(i + 1) % 3][0] - p[i][0]).hypot(p[(i + 1) % 3][1] - p[i][1])).fold(0.0, f64::max);
            let hh = (2.0 * area / long.max(1e-300)).max(1e-300);
            let um = e.u.iter().map(|x| x[0].hypot(x[1])).fold(0.0, f64::max);
            let vm = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            let rate = um / hh + (sa.nu + vm) / (SIGMA * hh * hh);
            let (_, size) = e.weighed(sa.nu, &v);
            if jac { let (r, k) = e.linear(sa.nu, &v); (r, k, rate, size) } else { (e.residual(sa.nu, &v), [[0.0; 6]; 6], rate, size) }
        }).collect();
        let mut r = vec![0.0; mesh.nodes.len()];
        let mut rate = vec![0.0f64; mesh.nodes.len()];
        let mut size = vec![0.0f64; mesh.nodes.len()];
        if jac { self.jac.clear(); }
        for (t, (re, ke, ra, sz)) in mesh.tris.iter().zip(&parts) {
            for a in 0..6 {
                let na = t[a] as usize;
                r[na] += re[a];
                size[na] += sz[a];
                rate[na] = rate[na].max(*ra);
            }
            if jac {
                for a in 0..6 {
                    for (ra, wa) in self.map.spread(t[a] as usize).collect::<Vec<_>>() {
                        for b in 0..6 {
                            let v = ke[a][b];
                            if v == 0.0 { continue; }
                            for (cb, wb) in self.map.spread(t[b] as usize) {
                                self.jac.add(ra, cb, v * wa * wb);
                            }
                        }
                    }
                }
            }
        }
        // The size of the terms on the free nodes.
        let scale = self.map.row.iter().zip(&size).filter(|(r, _)| **r != usize::MAX).map(|(_, v)| v * v).sum::<f64>().sqrt();
        (r, rate, scale)
    }

    /// The norm of the residual on the free nodes over the size of the terms it balances, and the residual.
    pub fn measure(&mut self, u: &[[f64; 2]], nt: &[f64]) -> (f64, Vec<f64>) {
        let (r, _, size) = self.assemble(u, nt, false);
        let n = self.map.fold(&r).iter().map(|v| v * v).sum::<f64>().sqrt();
        (if size > 0.0 { n / size } else { 0.0 }, r)
    }

    /// One pseudo-time Newton step of ν̃ with the velocity held: (M/Δτ + J) δ = −R, Δτ from the
    /// CFL number at each node. The CFL number grows as the residual falls (switched evolution
    /// relaxation, Mulder & van Leer 1985), and is cut when a step fails. Returns the residual
    /// before the step over the size of the terms it balances.
    pub fn step(&mut self, u: &[[f64; 2]], nt: &mut Vec<f64>) -> Result<f64, String> {
        self.apply(nt);
        let (r, rate, size) = self.assemble(u, nt, true);
        let b = self.map.fold(&r);
        let norm = b.iter().map(|v| v * v).sum::<f64>().sqrt();
        let before = if size > 0.0 { norm / size } else { 0.0 };
        if norm == 0.0 {
            return Ok(0.0);
        }
        if !norm.is_finite() {
            return Err("The turbulence model's numbers grew without limit.".into());
        }
        for _ in 0..8 {
            let mut a = self.jac.clone();
            for (i, row) in self.map.row.iter().enumerate() {
                if *row != usize::MAX {
                    a.add(*row, *row, self.mass[i] * rate[i] / self.cfl);
                }
            }
            let dx = self.lu.solve(&a, &b.iter().map(|v| -v).collect::<Vec<f64>>());
            if let Ok(dx) = dx {
                let mut trial = nt.clone();
                for (i, row) in self.map.row.iter().enumerate() {
                    if *row != usize::MAX { trial[i] += dx[*row]; }
                }
                self.apply(&mut trial);
                let (r2, _, _) = self.assemble(u, &trial, false);
                let n2 = self.map.fold(&r2).iter().map(|v| v * v).sum::<f64>().sqrt();
                if n2.is_finite() && n2 < 10.0 * norm {
                    *nt = trial;
                    self.steps += 1;
                    self.cfl = (self.cfl * (norm / n2.max(1e-300)).clamp(0.5, 4.0)).clamp(1e-2, 1e12);
                    return Ok(before);
                }
            }
            self.cfl = (self.cfl * 0.1).max(1e-4);
        }
        Err("The turbulence model's steps stopped making progress.".into())
    }
}

/// Solve the steady turbulent flow: momentum and continuity with the eddy viscosity of the
/// Spalart–Allmaras model, the model's ν̃ with the velocity, in turn until both settle.
/// `start` continues from an earlier answer (with its ν̃ when it has one).
pub fn solve_rans(mesh: &Mesh, s: &Setup, sa: &Sa, opt: &SolverSettings, start: Option<&State>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<Solved, String> {
    with_threads(opt.threads, || {
        let mut out = rans_rounds(mesh, s, sa, opt, start, solver, on)?;
        linear_note(&mut out, solver);
        Ok(out)
    })
}

fn rans_rounds(mesh: &Mesh, s: &Setup, sa: &Sa, opt: &SolverSettings, start: Option<&State>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<Solved, String> {
    let t0 = std::time::Instant::now();
    let mut tr = SaRun::new(mesh, sa.clone());
    let mut nt = match start {
        Some(st) if st.nt.len() == mesh.nodes.len() => st.nt.clone(),
        _ => sa.guess(),
    };
    tr.apply(&mut nt);
    let outlets = crate::setup::outlet_elements(mesh, s);
    let with_eddy = |nt: &[f64]| -> Setup {
        let mut x = s.clone();
        x.eddy = Some(Arc::new(nt.iter().map(|v| sa.rho * eddy(*v, sa.nu)).collect()));
        x.eddy_out = outlets.clone();
        x
    };
    let (mut run, cold) = prepare(mesh, &with_eddy(&nt))?;
    // "Converged" is measured against the cold start's residual (the driving), not against the
    // largest residual seen: changing the eddy viscosity can make a far larger one.
    run.freeze = true;
    describe(&run, solver);
    let d = run.d;
    let mut x = match start {
        Some(st) if st.u.len() == d.nn && st.p.len() == d.nv && (!d.heat || st.t.len() == d.nn) => st.to_vec(d),
        _ => cold,
    };
    let mut stats = Stats { unknowns: run.fr.n + tr.map.n, nonzeros: run.jac.nnz() + tr.jac.nnz(), linear_solver: solver.name(), ..Default::default() };
    let mut r = vec![];
    // Rounds: momentum (up to three Newton iterations with μ_t held), then ν̃ (up to four
    // pseudo-time steps with the velocity held), its change relaxed.
    let rounds = (opt.max_iter as usize * 10).clamp(50, 2000);
    let mut message = String::new();
    let mut converged = false;
    let mut stopped = false;
    let velocity = |x: &[f64]| -> Vec<[f64; 2]> { (0..d.nn).map(|i| [x[d.u(i, 0)], x[d.u(i, 1)]]).collect() };
    let mut omega = 0.5;
    let mut prev_r: Option<Vec<f64>> = None;
    for round in 0..rounds {
        run.s = Arc::new(with_eddy(&nt));
        let before = run.iter;
        let end = run.level(&mut x, &mut r, 1.0, opt.tol, 3, if round == 0 { opt.picard } else { 0 }, solver, on);
        let quiet = matches!(end, Ok(End::Converged)) && run.iter == before;
        match end {
            Ok(End::Stopped) => { stopped = true; message = "Stopped before it converged. Solve again to carry on from here.".into(); break; }
            Ok(End::Failed(e)) if e.contains("grew without limit") => { message = format!("Did not converge: {e}."); break; }
            Err(e) => { message = format!("Did not converge: {e}."); break; }
            _ => {}
        }
        let u = velocity(&x);
        let mut res = 0.0;
        let old = nt.clone();
        for k in 0..4 {
            match tr.step(&u, &mut nt) {
                Ok(v) => {
                    if k == 0 { res = v; }
                    if v <= opt.tol { break; }
                }
                Err(e) => { message = format!("Did not converge: {e}"); break; }
            }
        }
        if !message.is_empty() {
            break;
        }
        // The round's change of ν̃ relaxed by Aitken's factor (Irons & Tuck 1969, as used for
        // coupled problems by Küttler & Wall 2008): ω_k = −ω_(k−1) r_(k−1)·(r_k − r_(k−1)) / |r_k − r_(k−1)|².
        // Without it the two halves overshoot each other and settle into an oscillation.
        let rk: Vec<f64> = nt.iter().zip(&old).map(|(n, o)| n - o).collect();
        if let Some(rp) = &prev_r {
            let (mut num, mut den) = (0.0, 0.0);
            for (a, b) in rp.iter().zip(&rk) {
                num += a * (b - a);
                den += (b - a) * (b - a);
            }
            if den > 0.0 {
                omega = (-omega * num / den).clamp(0.05, 1.0);
            }
        }
        for (n, (o, r)) in nt.iter_mut().zip(old.iter().zip(&rk)) {
            *n = o + omega * r;
        }
        prev_r = Some(rk);
        run.turb = res;
        if quiet && res <= opt.tol {
            converged = true;
            message = format!("Converged in {} iteration{} and {} rounds with the turbulence model ({} of its steps).", run.iter, if run.iter == 1 { "" } else { "s" }, round + 1, tr.steps);
            break;
        }
    }
    if message.is_empty() {
        message = format!("Did not converge: the flow and the turbulence model had not settled after {rounds} rounds.");
    }
    // The answer's residual with the eddy viscosity it was solved with (its reactions are the forces).
    run.s = Arc::new(with_eddy(&nt));
    run.fix(&mut x, 1.0);
    let r = assemble_with(Some(&run.plan), mesh, &run.s, d, &x, Load(1.0), false, None);
    stats.seconds = t0.elapsed().as_secs_f64();
    let mut state = State::from_vec(d, &x);
    state.nut = tr.sa.nut(&nt);
    state.nt = nt;
    state.wall = tr.sa.wall.clone();
    Ok(Solved { state, x, residual: r, dofs: d, converged, stopped, history: run.history, message, stats })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::model::*;

    /// Cell edges from 0 to `top`, the first `first` thick at both ends, growing by `g` towards the middle.
    pub(crate) fn two_sided(top: f64, first: f64, g: f64) -> Vec<f64> {
        let half = top / 2.0;
        let mut ys = vec![0.0];
        let mut h = first;
        while ys.last().unwrap() + h < half * 0.999 {
            let y = ys.last().unwrap() + h;
            ys.push(y);
            h *= g;
        }
        // Stretch to end exactly at the middle.
        let k = half / ys.last().unwrap();
        let mut lower: Vec<f64> = ys.iter().map(|y| y * k).collect();
        let upper: Vec<f64> = lower.iter().rev().skip(1).map(|y| top - y).collect();
        lower.extend(upper);
        lower
    }

    /// The periodic channel between walls 2h apart, at Re_τ = u_τ h / ν, in units where h = u_τ = ρ = 1.
    pub(crate) fn channel(re_tau: f64, first_plus: f64, nx: usize) -> (Model, Mesh) {
        let (l, h) = (0.5, 1.0);
        let mut m = Model::default();
        m.shapes = vec![Shape { id: 1, name: "Channel".into(), hole: false, geom: Geom::rect(0.0, 0.0, l, 2.0 * h), edges: vec!["Bottom".into(), "Right".into(), "Top".into(), "Left".into()], solid: None }];
        m.fluid.rho = 1.0;
        m.fluid.mu = 1.0 / re_tau;
        m.fluid.viscosity = Viscosity::Newtonian;
        m.physics.turbulence.model = TurbModel::SpalartAllmaras;
        // τ_w 2L = Δp 2h.
        let dp = l / h;
        let b = |id: u32, name: &str, edges: &[u32], kind: BcKind| Boundary { id, name: name.into(), edges: edges.iter().map(|e| EdgeRef { shape: 1, edge: *e }).collect(), kind, heat: HeatBc::Insulated };
        m.boundaries = vec![b(2, "In", &[3], BcKind::Periodic { partner: 3, pressure_drop: -dp }), b(3, "Out", &[1], BcKind::Periodic { partner: 2, pressure_drop: dp }), b(4, "Walls", &[0, 2], BcKind::Wall { u: [0.0; 2] })];
        let xs: Vec<f64> = (0..=nx).map(|i| l * i as f64 / nx as f64).collect();
        let ys = two_sided(2.0 * h, first_plus / re_tau, 1.12);
        let mesh = Mesh::tensor(&xs, &ys, [4, 3, 4, 2]).unwrap();
        (m, mesh)
    }

    #[test]
    #[ignore]
    fn explore_channel() {
        let re_tau: f64 = std::env::var("RETAU").ok().and_then(|v| v.parse().ok()).unwrap_or(1000.0);
        let nx: usize = std::env::var("NX").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        let (m, mesh) = channel(re_tau, 1.0, nx);
        let s = Setup::from_model(&m, &mesh).unwrap();
        let sa = Sa::from_model(&m, &mesh, &s).unwrap();
        let t = std::time::Instant::now();
        let out = solve_rans(&mesh, &s, &sa, &m.solver, None, &mut SparseLu::default(), &mut |st| { eprintln!("{} {} m {:.2e} c {:.2e} t {:.2e}", st.row.iter, st.row.kind, st.row.momentum, st.row.continuity, st.row.turbulence); true }).unwrap();
        eprintln!("{} {:.2}s", out.message, t.elapsed().as_secs_f64());
        // Bulk velocity and the profile in wall units.
        let mut q = 0.0;
        for t in &mesh.tris {
            let xy = t.map(|n| mesh.nodes[n as usize]);
            for qp in QP { let g = geo(&xy, qp.0, qp.1); q += g.det * qp.2 * (0..6).map(|a| g.n[a] * out.state.u[t[a] as usize][0]).sum::<f64>(); }
        }
        let ub = q / (0.5 * 2.0);
        // The force on the walls from the reactions (x), against Δp 2h.
        let fx: f64 = mesh.edges.iter().filter(|e| e.boundary == 4).flat_map(|e| e.n).collect::<std::collections::BTreeSet<_>>().iter().map(|n| out.residual[2 * *n as usize]).sum();
        eprintln!("wall force {fx:.6} against {:.6}", 0.5 * 2.0);
        let yy = mesh.nodes.iter().map(|x| x[1]).filter(|y| *y > 0.002).fold(1.0, f64::min);
        let mut row: Vec<(f64, f64, f64, f64)> = mesh.nodes.iter().enumerate().filter(|(_, x)| (x[1] - yy).abs() < 1e-12).map(|(i, x)| (x[0], out.state.u[i][0], out.state.u[i][1], out.state.nt[i])).collect();
        row.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        eprintln!("row at y {yy}: {row:?}");
        for xc in [0.0, 0.125, 0.25] {
            let mut c: Vec<(f64, f64, f64, f64)> = mesh.nodes.iter().enumerate().filter(|(_, x)| (x[0] - xc).abs() < 1e-12 && x[1] < 0.02).map(|(i, x)| (x[1], out.state.u[i][0], out.state.u[i][1], out.state.nut[i])).collect();
            c.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            eprintln!("x {xc}: {:?}", c.iter().take(6).map(|v| (v.0 * re_tau, v.1, v.3 * re_tau)).collect::<Vec<_>>());
        }
        let re_m = ub * 2.0 * re_tau;
        let cf = 2.0 / (ub * ub);
        eprintln!("Ub {ub:.4} Re_m {re_m:.0} cf {cf:.5} Dean {:.5}", 0.073 * re_m.powf(-0.25));
        let mut col: Vec<(f64, f64, f64)> = mesh.nodes.iter().enumerate().filter(|(_, x)| x[0].abs() < 1e-12 && x[1] <= 1.0).map(|(i, x)| (x[1], out.state.u[i][0], out.state.nt[i])).collect();
        col.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (y, u, nut) in col.iter().step_by(4) {
            let yp = y * re_tau;
            let reich = (1.0 + KAPPA * yp).ln() / KAPPA + 7.8 * (1.0 - (-yp / 11.0).exp() - yp / 11.0 * (-yp / 3.0).exp());
            eprintln!("y+ {yp:10.3} u+ {u:8.4} Reichardt {reich:8.4} nt/(k y) {:.4}", nut / (KAPPA * y.max(1e-30)));
        }
    }
}
#[cfg(test)]
mod debug {
    use super::*;
    #[test]
    #[ignore]
    fn momentum_with_fixed_eddy() {
        let (m, mesh) = super::tests::channel(1000.0, 1.0, 2);
        let s = Setup::from_model(&m, &mesh).unwrap();
        let sa = Sa::from_model(&m, &mesh, &s).unwrap();
        let mut s2 = s.clone();
        s2.eddy = Some(Arc::new(sa.guess().iter().map(|v| eddy(*v, sa.nu)).collect()));
        let mut opt = m.solver.clone();
        opt.max_iter = 20;
        let out = crate::solve::solve(&mesh, &s2, &opt, None, &mut SparseLu::default(), &mut |st| { eprintln!("{} {} m {:.2e} c {:.2e}", st.row.iter, st.row.kind, st.row.momentum, st.row.continuity); true }).unwrap();
        eprintln!("{}", out.message);
        let worst = mesh.nodes.iter().zip(&sa.wall).map(|(x, d)| (d - x[1].min(2.0 - x[1])).abs()).fold(0.0, f64::max);
        eprintln!("wall distance error {worst:e}");
        let mut tr = SaRun::new(&mesh, sa.clone());
        let mut nt = sa.guess();
        let u = out.state.u.clone();
        for k in 0..12 {
            let r = tr.step(&u, &mut nt).unwrap();
            let (mx, mn) = nt.iter().fold((f64::MIN, f64::MAX), |a, v| (a.0.max(*v), a.1.min(*v)));
            let im = nt.iter().position(|v| *v == mx).unwrap();
            eprintln!("sa {k} {r:.3e} cfl {:.2e} max {mx:.3e} at {:?} min {mn:.3e}", tr.cfl, mesh.nodes[im]);
        }
        let mut col: Vec<(f64, f64, f64, f64)> = mesh.nodes.iter().enumerate().filter(|(_, x)| (x[0] - 0.125).abs() < 1e-12).map(|(i, x)| (x[1], nt[i], u[i][0], u[i][1])).collect();
        col.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let n = col.len();
        for k in (0..n / 2).step_by(3) { eprintln!("{:.5} {:.4e} {:.4} {:.2e} | {:.5} {:.4e} {:.4} {:.2e}", col[k].0, col[k].1, col[k].2, col[k].3, 2.0 - col[n - 1 - k].0, col[n - 1 - k].1, col[n - 1 - k].2, col[n-1-k].3); }
    }
}
