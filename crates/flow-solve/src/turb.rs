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
//! Coupling (`solve_rans`): one system. Momentum, continuity and ν̃ are solved together by
//! Newton's method: the flow's own Jacobian (eddy viscosity held), the model's against ν̃ and
//! against the velocity, and the flow's against ν̃ (through μ_t, by differences of each element's
//! residual), in one sparse LU. The model's rows carry pseudo-time steps (pseudo-transient
//! continuation, Kelley & Keyes 1998) whose CFL number follows the residual (switched evolution
//! relaxation, Mulder & van Leer 1985), and each node's change of ν̃ is limited to a share of its
//! value. Steps are accepted non-monotonely (below the largest of the last five residuals,
//! Grippo, Lampariello & Lucidi 1986) along a backtracking line; when none is, the CFL number
//! is cut and the velocity's rows get pseudo-time steps too, and the step is tried again; stuck
//! after that, the flow alone is solved again with the ν̃ reached and the steps start afresh.
//! First the flow alone is solved with a guessed ν̃ (raising the driving in steps if need be). (Solving the two in turn was tried
//! first: even with Aitken's relaxation it settled slowly on the channel and not at all on a
//! developing boundary layer.)

use crate::assemble::{assemble_with, Load};
use crate::fe::{geo, laplacians, QP};
use crate::par::with_threads;
use crate::setup::Setup;
use crate::solve::{describe, prepare, Row, Solved, State, Stats, Step};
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

    /// A first ν̃: the inflow's value, plus κ u* d e^(−d/δ) near walls (the log layer's ν̃ for a
    /// friction speed u* of 5% of the flow's speed, fading over a tenth δ of the region's size).
    pub fn guess(&self) -> Vec<f64> {
        let us = 0.05 * self.speed;
        let delta = 0.1 * self.length;
        self.wall.iter().zip(&self.fixed).map(|(d, f)| f.unwrap_or(self.inflow + KAPPA * us * d * (-d / delta).exp())).collect()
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
    /// The element with the velocity at its six nodes given.
    fn local(mesh: &Mesh, ei: usize, ue: &[[f64; 2]; 6], sa: &Sa) -> Elem {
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
                for i in 0..2 {
                    uq[i] += g.n[a] * ue[a][i];
                    gu[i][0] += g.dn[a][0] * ue[a][i];
                    gu[i][1] += g.dn[a][1] * ue[a][i];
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

    /// The residual's Jacobian (by differences) for ν̃.
    fn linear(&self, nu: f64, v: &[f64; 6], r0: &[f64; 6]) -> [[f64; 6]; 6] {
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
        k
    }
}

/// One element's share of the coupled system: the model's residual, its Jacobian against ν̃ and
/// against the six nodes' velocities (by differences), each node's pseudo-time rate and the size
/// of the terms (the scale of "converged").
struct Part {
    r: [f64; 6],
    kt: [[f64; 6]; 6],
    /// ∂R_a/∂u_(b, j) at column 2b + j.
    ku: [[f64; 12]; 6],
    rate: f64,
    size: [f64; 6],
}

/// The model's discrete problem on a mesh: its unknowns and what assembling it needs.
pub struct SaRun<'a> {
    mesh: &'a Mesh,
    pub sa: Sa,
    map: Map,
    /// ∫ N_a² over each node's elements (the diagonal of the mass matrix).
    mass: Vec<f64>,
    /// The CFL number of the model's pseudo-time steps.
    pub cfl: f64,
}

impl<'a> SaRun<'a> {
    pub fn new(mesh: &'a Mesh, sa: Sa) -> SaRun<'a> {
        let map = Map::new(&sa);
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
        SaRun { mesh, sa, map, mass, cfl: 1000.0 }
    }

    /// Hold the fixed and following nodes of ν̃ at their values.
    pub fn apply(&self, nt: &mut [f64]) {
        self.map.apply(&self.sa, nt);
    }

    /// Every element's part, on every core; with `jac` its Jacobians too.
    fn parts(&self, u: &[[f64; 2]], nt: &[f64], jac: bool) -> Vec<Part> {
        let (mesh, sa) = (self.mesh, &self.sa);
        (0..mesh.tris.len()).into_par_iter().map(|ei| {
            let t = &mesh.tris[ei];
            let ue = t.map(|n| u[n as usize]);
            let e = Elem::local(mesh, ei, &ue, sa);
            let v = t.map(|n| nt[n as usize]);
            // The element's rate: convection over its length along the flow, diffusion over its
            // mean size √(2 area) (not its height: the steps are implicit, and the thin cells at
            // walls would make them tiny everywhere the grid lines run).
            let p = [mesh.nodes[t[0] as usize], mesh.nodes[t[1] as usize], mesh.nodes[t[2] as usize]];
            let area = 0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs();
            let hh = (2.0 * area).sqrt().max(1e-300);
            let conv = (0..7).map(|k| e.u[k][0].hypot(e.u[k][1]) / e.h[k].max(1e-300)).fold(0.0, f64::max);
            let vm = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            let rate = conv + (sa.nu + vm) / (SIGMA * hh * hh);
            let (r, size) = e.weighed(sa.nu, &v);
            let (mut kt, mut ku) = ([[0.0; 6]; 6], [[0.0; 12]; 6]);
            if jac {
                kt = e.linear(sa.nu, &v, &r);
                let scale = ue.iter().fold(0.0f64, |m, x| m.max(x[0].abs()).max(x[1].abs())).max(1e-30);
                for b in 0..6 {
                    for j in 0..2 {
                        let h = 1e-7 * (ue[b][j].abs() + scale);
                        let mut up = ue;
                        up[b][j] += h;
                        let rp = Elem::local(mesh, ei, &up, sa).residual(sa.nu, &v);
                        for a in 0..6 {
                            ku[a][2 * b + j] = (rp[a] - r[a]) / h;
                        }
                    }
                }
            }
            Part { r, kt, ku, rate, size }
        }).collect()
    }

    /// The residual at every node (held nodes included), each node's rate, and the size of the
    /// terms on the free nodes.
    fn gather(&self, parts: &[Part]) -> (Vec<f64>, Vec<f64>, f64) {
        let nn = self.mesh.nodes.len();
        let (mut r, mut rate, mut size) = (vec![0.0; nn], vec![0.0f64; nn], vec![0.0f64; nn]);
        for (t, p) in self.mesh.tris.iter().zip(parts) {
            for a in 0..6 {
                let na = t[a] as usize;
                r[na] += p.r[a];
                size[na] += p.size[a];
                rate[na] = rate[na].max(p.rate);
            }
        }
        let scale = self.map.row.iter().zip(&size).filter(|(r, _)| **r != usize::MAX).map(|(_, v)| v * v).sum::<f64>().sqrt();
        (r, rate, scale)
    }

    /// The model's residual over the size of the terms it balances, and the folded residual.
    fn measure(&self, u: &[[f64; 2]], nt: &[f64]) -> (f64, Vec<f64>) {
        let (r, _, size) = self.gather(&self.parts(u, nt, false));
        let b = self.map.fold(&r);
        let n = b.iter().map(|v| v * v).sum::<f64>().sqrt();
        (if size > 0.0 { n / size } else { 0.0 }, b)
    }
}

/// Solve the steady turbulent flow: momentum, continuity and the Spalart–Allmaras model's ν̃ as
/// one system by Newton's method (the eddy viscosity's dependence on ν̃ and the model's on the
/// velocity included), with pseudo-time steps on the model's rows until it settles. `start`
/// continues from an earlier answer (with its ν̃ when it has one). The coupled system is solved
/// by the sparse direct LU.
pub fn solve_rans(mesh: &Mesh, s: &Setup, sa: &Sa, opt: &SolverSettings, start: Option<&State>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<Solved, String> {
    with_threads(opt.threads, || {
        let mut out = coupled(mesh, s, sa, opt, start, solver, on)?;
        out.message.push_str(&format!(" Solved on {} thread{}.", rayon::current_num_threads(), if rayon::current_num_threads() == 1 { "" } else { "s" }));
        out.stats.threads = rayon::current_num_threads() as u32;
        Ok(out)
    })
}

/// The flow alone with the eddy viscosity of `s` held, from `x`, raising the driving in steps if
/// need be; `x` takes its answer if it has one, and its rows join the run's history. True when
/// it was stopped.
fn flow_alone(mesh: &Mesh, s: &Setup, opt: &SolverSettings, x: &mut Vec<f64>, run: &mut crate::solve::Run, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<bool, String> {
    let st = State::from_vec(run.d, x);
    let alone = crate::solve::solve_levels(mesh, s, opt, Some(&st), solver, on)?;
    if alone.x.iter().all(|v| v.is_finite()) {
        *x = alone.x;
    }
    let base = run.iter;
    run.history.extend(alone.history.iter().map(|h| Row { iter: h.iter + base, ..*h }));
    run.iter += alone.history.last().map(|h| h.iter).unwrap_or(0);
    Ok(alone.stopped)
}

fn coupled(mesh: &Mesh, s: &Setup, sa: &Sa, opt: &SolverSettings, start: Option<&State>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<Solved, String> {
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
    let (nm, ntf) = (run.fr.n, tr.map.n);
    let mut stats = Stats { unknowns: nm + ntf, linear_solver: "sparse direct LU", ..Default::default() };
    let mut r = vec![];
    let velocity = |x: &[f64]| -> Vec<[f64; 2]> { (0..d.nn).map(|i| [x[d.u(i, 0)], x[d.u(i, 1)]]).collect() };
    // The flow alone with ν̃ held: Picard, then Newton, raising the driving in steps if that
    // fails (`solve::solve_levels`, as a laminar solve). Its answer, if it has one, is where the
    // coupled iterations start; its rows join the history.
    let first = SolverSettings { tol: opt.tol.max(1e-6), max_iter: opt.max_iter.min(30), ..opt.clone() };
    if start.is_none() && flow_alone(mesh, &with_eddy(&nt), &first, &mut x, &mut run, solver, on)? {
        let mut state = State::from_vec(d, &x);
        state.nut = tr.sa.nut(&nt);
        state.nt = nt;
        state.wall = tr.sa.wall.clone();
        stats.seconds = t0.elapsed().as_secs_f64();
        let residual = assemble_with(Some(&run.plan), mesh, &with_eddy(&state.nt), d, &x, Load(1.0), false, None);
        return Ok(Solved { state, x, residual, dofs: d, converged: false, stopped: true, history: run.history, message: "Stopped before it converged. Solve again to carry on from here.".into(), stats });
    }
    // The coupled system's pattern: the flow's, the model's, and both against each other.
    let fr = &run.fr;
    let mut cols: Vec<Vec<usize>> = (0..nm).map(|c| run.jac.row_idx[run.jac.col_ptr[c]..run.jac.col_ptr[c + 1]].to_vec()).collect();
    cols.extend((0..ntf).map(|_| vec![]));
    for t in &mesh.tris {
        let mut mrows = vec![];
        let mut trows = vec![];
        for &n in t {
            for c in 0..2 {
                let (sp, k) = fr.spread(d.u(n as usize, c));
                mrows.extend(sp[..k].iter().map(|x| x.0));
            }
            trows.extend(tr.map.spread(n as usize).map(|x| nm + x.0));
        }
        for &c in &mrows {
            cols[c].extend_from_slice(&trows);
        }
        for &c in &trows {
            cols[c].extend_from_slice(&mrows);
            cols[c].extend_from_slice(&trows);
        }
    }
    for c in &mut cols {
        c.sort_unstable();
        c.dedup();
    }
    let mut big = Csc::from_columns(cols);
    stats.nonzeros = big.nnz();
    let mut lu = SparseLu::default();
    let merit = |sc: [f64; 3], st: f64| (sc[0] * sc[0] + sc[1] * sc[1] + sc[2] * sc[2] + st * st).sqrt();
    let mut message = String::new();
    let (mut converged, mut stopped) = (false, false);
    let most = (opt.max_iter as usize * 5).clamp(40, 1000);
    let s_eddy = |nt: &[f64]| Arc::new(with_eddy(nt));
    run.s = s_eddy(&nt);
    r = assemble_with(Some(&run.plan), mesh, &run.s, d, &x, Load(1.0), false, None);
    let mut fails = 0;
    // The velocity rows' CFL number: infinite (no pseudo-time steps there) until a step fails.
    let mut mcfl = f64::INFINITY;
    let mut recent: Vec<f64> = vec![];
    let mut restarted = false;
    for it in 0..=most {
        let u = velocity(&x);
        let sc = run.scaled(&r, &x, true);
        let (st, _) = tr.measure(&u, &nt);
        let now = merit(sc, st);
        run.turb = st;
        let row = Row { iter: run.iter, kind: "Newton", load: 1.0, momentum: sc[0], continuity: sc[1], energy: sc[2], turbulence: st };
        run.history.push(row);
        if !now.is_finite() {
            message = "Did not converge: the numbers grew without limit.".into();
            break;
        }
        if !on(&Step { row, dofs: d, x: &x, residual: &r }) {
            stopped = true;
            message = "Stopped before it converged. Solve again to carry on from here.".into();
            break;
        }
        if sc[0].max(sc[1]).max(sc[2]) <= opt.tol && st <= opt.tol {
            converged = true;
            message = format!("Converged in {} iteration{} with the turbulence model.", run.iter, if run.iter == 1 { "" } else { "s" });
            break;
        }
        if it == most {
            break;
        }
        run.iter += 1;
        // The flow's Jacobian with the eddy viscosity held, then the couplings and the model's.
        assemble_with(Some(&run.plan), mesh, &run.s, d, &x, Load(1.0), true, Some((&mut run.jac, &run.fr)));
        let parts = tr.parts(&u, &nt, true);
        let (rt, rate, _) = tr.gather(&parts);
        {
            big.clear();
            let j = &run.jac;
            for c in 0..nm {
                for k in j.col_ptr[c]..j.col_ptr[c + 1] {
                    big.add(j.row_idx[k], c, j.val[k]);
                }
            }
            for (t, p) in mesh.tris.iter().zip(&parts) {
                for a in 0..6 {
                    for (ra, wa) in tr.map.spread(t[a] as usize).collect::<Vec<_>>() {
                        for b in 0..6 {
                            for (cb, wb) in tr.map.spread(t[b] as usize) {
                                big.add(nm + ra, nm + cb, p.kt[a][b] * wa * wb);
                            }
                            for jc in 0..2 {
                                let v = p.ku[a][2 * b + jc];
                                if v == 0.0 { continue; }
                                let (sp, k) = run.fr.spread(d.u(t[b] as usize, jc));
                                for &(cb, wb) in &sp[..k] {
                                    big.add(nm + ra, cb, v * wa * wb);
                                }
                            }
                        }
                    }
                }
            }
            // Momentum against ν̃, by differences of each element's momentum residual in its six
            // nodes' ν̃ (through μ_t = ρ ν̃ f_v1, in the viscous and the stabilisation terms).
            let ctx = crate::assemble::Ctx::new(mesh, &run.s, d, &x, 1.0, false, false);
            let mt = run.s.eddy.as_ref().expect("set above");
            let cols: Vec<Vec<(usize, [f64; 12])>> = (0..mesh.tris.len()).into_par_iter().map(|ei| {
                let t = &mesh.tris[ei];
                let (mut ke, mut re0, mut idx) = ([0.0f64; 441], [0.0f64; 21], [0usize; 21]);
                let me = t.map(|n| mt[n as usize]);
                if crate::assemble::element_with(&ctx, ei, &mut ke, &mut re0, &mut idx, me).is_none() {
                    return vec![];
                }
                let mut out = vec![];
                for b in 0..6 {
                    let v = nt[t[b] as usize];
                    let h = 1e-7 * (v.abs() + sa.nu);
                    let dm = sa.rho * (eddy(v + h, sa.nu) - eddy(v, sa.nu)) / h;
                    if dm == 0.0 { continue; }
                    let mut mp = me;
                    mp[b] += sa.rho * (eddy(v + h, sa.nu) - eddy(v, sa.nu));
                    let mut re = [0.0f64; 21];
                    crate::assemble::element_with(&ctx, ei, &mut ke, &mut re, &mut idx, mp);
                    let mut col = [0.0; 12];
                    for k in 0..12 {
                        col[k] = (re[k] - re0[k]) / h;
                    }
                    out.push((b, col));
                }
                out
            }).collect();
            for (t, cs) in mesh.tris.iter().zip(&cols) {
                for (b, col) in cs {
                    for (cb, wb) in tr.map.spread(t[*b] as usize).collect::<Vec<_>>() {
                        for a in 0..6 {
                            for i in 0..2 {
                                let v = col[2 * a + i];
                                if v == 0.0 { continue; }
                                let (sp, k) = run.fr.spread(d.u(t[a] as usize, i));
                                for &(ra, wa) in &sp[..k] {
                                    big.add(ra, nm + cb, v * wa * wb);
                                }
                            }
                        }
                    }
                }
            }
        }
        let base = big.val.clone();
        let mut b: Vec<f64> = run.fr.fold(&r, &run.s).into_iter().map(|v| -v).collect();
        b.extend(tr.map.fold(&rt).into_iter().map(|v| -v));
        let mut taken = false;
        // Non-monotone acceptance (Grippo, Lampariello & Lucidi 1986): a step must lower the
        // residual below the largest of the last five, so it may rise for a while (ν̃ moving,
        // the limited changes of ν̃ leaving Newton's direction) but cannot drift upwards.
        recent.push(now);
        if recent.len() > 5 {
            recent.remove(0);
        }
        let reference = recent.iter().fold(0.0f64, |m, v| m.max(*v));
        for attempt in 0..8 {
            // Pseudo-time steps on the model's rows (pseudo-transient continuation, Kelley &
            // Keyes 1998): each node's local step from the CFL number; as the CFL number grows
            // they fade and the step becomes Newton's. The velocity's rows get pseudo-time steps
            // only while a step has failed (`mcfl` finite), and lose them again as the residual
            // falls: kept on always they took 3 to 5 times the iterations on the channel.
            big.val.copy_from_slice(&base);
            for (i, row) in tr.map.row.iter().enumerate() {
                if *row != usize::MAX {
                    big.add(nm + row, nm + row, tr.mass[i] * rate[i] / tr.cfl);
                }
            }
            if mcfl.is_finite() {
                for i in 0..d.nn {
                    for c in 0..2 {
                        let row = run.fr.map[d.u(i, c)];
                        if row != usize::MAX {
                            big.add(row, row, sa.rho * tr.mass[i] * rate[i] / mcfl);
                        }
                    }
                }
            }
            let back_off = |tr: &mut SaRun, mcfl: &mut f64| {
                tr.cfl = (tr.cfl * 0.1).max(1e-3);
                if attempt >= 1 {
                    *mcfl = if mcfl.is_finite() { (*mcfl * 0.1).max(1e-3) } else { 10.0 };
                }
            };
            let Ok(dx) = lu.solve(&big, &b) else { back_off(&mut tr, &mut mcfl); continue };
            for a in [1.0, 0.5, 0.25, 0.125, 0.0625] {
                let mut xt: Vec<f64> = x.iter().enumerate().map(|(i, v)| if run.fr.map[i] != usize::MAX { v + a * dx[run.fr.map[i]] } else { *v }).collect();
                run.fr.apply(&mut xt, &run.s, 1.0);
                // Each node's change of ν̃ limited to a share of its value (at least a few times ν).
                let mut ntt = nt.clone();
                let nu3 = 3.0 * sa.nu;
                for (i, row) in tr.map.row.iter().enumerate() {
                    if *row != usize::MAX {
                        let m = nt[i].abs().max(nu3);
                        ntt[i] += (a * dx[nm + row]).clamp(-0.8 * m, 4.0 * m);
                    }
                }
                tr.apply(&mut ntt);
                let st2 = s_eddy(&ntt);
                let rt2 = assemble_with(Some(&run.plan), mesh, &st2, d, &xt, Load(1.0), false, None);
                let sc2 = run.scaled(&rt2, &xt, false);
                let (stt, _) = tr.measure(&velocity(&xt), &ntt);
                let m2 = merit(sc2, stt);
                // Far from the answer the residual may rise while ν̃ moves (a true transient, and
                // the limited changes of ν̃ leave Newton's direction): a full step that does not
                // blow up is kept, the CFL number cut; otherwise the step is shortened.
                if m2.is_finite() && m2 < (1.0 - 1e-4 * a) * reference {
                    let ratio = now / m2.max(1e-300);
                    // Switched evolution relaxation (Mulder & van Leer 1985): the CFL number follows
                    // the fall of the residual, at least half again when it fell, and down in
                    // proportion when it rose.
                    let grow = if ratio > 1.0 { ratio.clamp(1.5, 4.0) } else { ratio.max(0.5) };
                    tr.cfl = (tr.cfl * grow).clamp(1.0, 1e12);
                    if mcfl.is_finite() {
                        mcfl = (mcfl * grow * grow).max(1.0);
                        if mcfl > 1e6 {
                            mcfl = f64::INFINITY;
                        }
                    }
                    x = xt;
                    nt = ntt;
                    run.s = st2;
                    r = rt2;
                    taken = true;
                    break;
                }
            }
            if taken {
                break;
            }
            back_off(&mut tr, &mut mcfl);
        }
        // Only steps that fail one after another end the solve; each failure has made the
        // pseudo-time steps smaller, so the next try is a different, more cautious step.
        if taken {
            fails = 0;
        } else {
            fails += 1;
            if fails > 5 {
                // Stuck: once, solve the flow alone again with the ν̃ reached, and start the
                // coupled steps afresh from there.
                if restarted {
                    message = "Did not converge: Newton's steps stopped making progress.".into();
                    break;
                }
                restarted = true;
                if flow_alone(mesh, &with_eddy(&nt), &first, &mut x, &mut run, solver, on)? {
                    stopped = true;
                    message = "Stopped before it converged. Solve again to carry on from here.".into();
                    break;
                }
                run.s = s_eddy(&nt);
                r = assemble_with(Some(&run.plan), mesh, &run.s, d, &x, Load(1.0), false, None);
                (tr.cfl, mcfl, fails) = (10.0, f64::INFINITY, 0);
                recent.clear();
            }
        }
    }
    if message.is_empty() {
        message = format!("Did not converge: the residual had not reached the tolerance after {most} iterations.");
    }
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

    /// In the log layer (ν̃ = κ u_τ y, Ω = u_τ/(κ y), far above the viscous layer) production,
    /// destruction and diffusion balance exactly: c_w1 = c_b1/κ² + (1 + c_b2)/σ is built for it.
    #[test]
    fn the_log_layer_balances_production_destruction_and_diffusion() {
        let (ut, y, nu) = (0.05, 0.01, 1e-12);
        let nt = KAPPA * ut * y;
        let (p, d, kap) = sources(nt, ut / (KAPPA * y), y, nu);
        // ∇·((ν + ν̃)∇ν̃)/σ + c_b2 |∇ν̃|²/σ with ∇ν̃ = κ u_τ (ν negligible).
        let diffusion = (1.0 + CB2) / SIGMA * (KAPPA * ut).powi(2);
        let scale = p.abs().max(d.abs());
        assert!((p - d + diffusion).abs() < 1e-6 * scale, "{p} {d} {diffusion}");
        assert!((kap - (nu + nt) / SIGMA).abs() < 1e-18);
        // The eddy viscosity there is ν̃ itself (f_v1 → 1), and small near the wall (f_v1 ~ χ³).
        assert!((eddy(nt, nu) / nt - 1.0).abs() < 1e-12 && eddy(1e-3, 1.0) < 1e-11 && eddy(-1.0, 1.0) == 0.0);
    }

    /// The negative branch (Allmaras, Johnson & Spalart 2012) drives ν̃ back up to zero: its
    /// production and its (negative) destruction both add, and its diffusivity stays positive.
    #[test]
    fn negative_nu_tilde_is_driven_back_to_zero() {
        let nu = 1e-5;
        for nt in [-1e-7, -1e-5, -1e-3] {
            let (p, d, kap) = sources(nt, 30.0, 1e-3, nu);
            assert!(p > 0.0 && d < 0.0 && kap > 0.0, "{nt}: {p} {d} {kap}");
        }
        // Continuous through zero.
        let (a, b, _) = sources(-1e-14, 30.0, 1e-3, nu);
        let (c, e, _) = sources(1e-14, 30.0, 1e-3, nu);
        assert!((a - c).abs() < 1e-11 && (b - e).abs() < 1e-11);
    }
}
