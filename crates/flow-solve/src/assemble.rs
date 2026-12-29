//! Assembly: the residual of the discrete equations at a state, and its Jacobian (the full Newton
//! one, or the Picard one that leaves out how the convecting velocity changes).
//!
//! Unknowns: velocity u on all six nodes, pressure p on the corners, temperature T on all six.
//!   momentum    ρ (u·∇)u − μ ∇²u + ∇p + ρ β (T − T₀) g = F
//!   continuity  ∇·u = 0
//!   energy      ρ cp u·∇T − k ∇²T = S
//! in weak form, with test functions v, q, w:
//!   R_u = ∫ ρ (u·∇u)·v + μ ∇u:∇v − p ∇·v + γ (∇·u)(∇·v) + ρ β (T − T₀) g·v − F·v  +  ∫_out p_out n·v
//!   R_p = −∫ q ∇·u
//!   R_T = ∫ ρ cp (u·∇T) w + k ∇T·∇w − S w  −  ∫_flux q w
//! During a time step (`Setup::inertia`) R_u gains ∫ ρ ∂u/∂t·v and R_T gains ∫ ρ cp ∂T/∂t w,
//! with ∂x/∂t = a0 x + hist from the backward difference formula (a consistent mass matrix).
//! With `Setup::supg` (0.2.2), streamline-upwind/Petrov–Galerkin stabilisation (Brooks & Hughes
//! 1982) adds Σ_e ∫ τ (u·∇v)·r_u and Σ_e ∫ τ_T (u·∇w) r_T, where r_u and r_T are the
//! strong residuals of momentum and energy (so an exact solution is left unchanged) and
//!   τ = [ (2/Δt)² + (2|u|/h)² + (4ν/h²)² ]^(−1/2)   (Tezduyar 1992; ν → κ = k/(ρ cp) for τ_T),
//! h the element's length along the flow, halved for the quadratic elements. The Laplacian in the
//! strong residual is exact on straight elements and taken from the corners on curved ones; the
//! Jacobian leaves out how τ changes with the velocity.
//! With an eddy viscosity μ_t from a turbulence model (`Setup::eddy`, 0.2.15) the viscous term is
//! ∇·((μ + μ_t)(∇u + ∇uᵀ)) (μ in the Laplacian form, as before, μ_t in the symmetric form, which
//! keeps the discrete operator coercive), and at outlets the boundary term of μ_t ∇uᵀ is taken
//! back, so the outlet stays the natural "do nothing" condition (μ + μ_t) ∂u/∂n − p n = 0 that
//! fully developed flow meets:
//!   R_u gains ∫ μ_t (∇u + ∇uᵀ):∇v − ∫_out μ_t (∇uᵀ n)·v.
//! (Writing μ_t's part as the Laplacian plus (∇u)ᵀ∇μ_t as a volume term, using ∇·u = 0, was
//! tried first: on the turbulent channel it let a spurious cellular flow grow.) μ_t is
//! interpolated from its nodal values; the Jacobian holds it fixed (the turbulence model is solved
//! in turn, see `turb`).

use crate::fe::{edge_geo, geo, laplacians, G3, QP};
use crate::par::Plan;
use crate::setup::Setup;
use crate::sparse::{Csc, PressureOps};
use flow_mesh::Mesh;

/// Where each unknown lives in the solution vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dofs {
    pub nn: usize,
    pub nv: usize,
    pub heat: bool,
}
impl Dofs {
    pub fn of(mesh: &Mesh, heat: bool) -> Dofs { Dofs { nn: mesh.nodes.len(), nv: mesh.nv, heat } }
    pub fn n(&self) -> usize { 2 * self.nn + self.nv + if self.heat { self.nn } else { 0 } }
    #[inline] pub fn u(&self, node: usize, c: usize) -> usize { 2 * node + c }
    #[inline] pub fn p(&self, corner: usize) -> usize { 2 * self.nn + corner }
    #[inline] pub fn t(&self, node: usize) -> usize { 2 * self.nn + self.nv + node }
}

/// The free unknowns: `map[dof]` is its row in the reduced system, or usize::MAX when it is
/// fixed or follows others (a tie). A tied unknown's equation is added to its masters' rows
/// with the tie's weights, and its column to theirs (constraint elimination).
pub struct Free {
    pub map: Vec<usize>,
    pub n: usize,
    /// For each tie (as in `Setup::ties`): its free masters as (reduced row, weight).
    pub deps: Vec<Vec<(usize, f64)>>,
    /// For each unknown, the tie it follows (u32::MAX: none).
    pub tie_of: Vec<u32>,
    /// The block of each reduced row: 0 momentum, 1 continuity, 2 energy.
    pub block: Vec<u8>,
}

impl Free {
    /// The reduced rows an unknown's equation (or column) goes to, with weights.
    #[inline]
    pub fn spread(&self, dof: usize) -> ([(usize, f64); 3], usize) {
        let mut out = [(0, 0.0); 3];
        let m = self.map[dof];
        if m != usize::MAX {
            out[0] = (m, 1.0);
            return (out, 1);
        }
        let k = self.tie_of[dof];
        if k == u32::MAX {
            return (out, 0);
        }
        let deps = &self.deps[k as usize];
        let n = deps.len().min(3);
        out[..n].copy_from_slice(&deps[..n]);
        (out, n)
    }
    /// The residual of the reduced system: each free row with what its tied unknowns add.
    pub fn fold(&self, r: &[f64], s: &Setup) -> Vec<f64> {
        let mut out = vec![0.0; self.n];
        for (i, v) in r.iter().enumerate() {
            if self.map[i] != usize::MAX {
                out[self.map[i]] += v;
            }
        }
        for (k, tie) in s.ties.iter().enumerate() {
            for (row, c) in &self.deps[k] {
                out[*row] += c * r[tie.dof];
            }
        }
        out
    }
    /// Set every tied unknown of `x` from its masters, for a share `lam` of the driving.
    pub fn apply(&self, x: &mut [f64], s: &Setup, lam: f64) {
        for tie in &s.ties {
            x[tie.dof] = tie.masters.iter().map(|(m, c)| c * x[*m]).sum::<f64>() + tie.driven * lam + tie.constant;
        }
    }
}

pub fn free(d: Dofs, s: &Setup) -> Free {
    let mut map = vec![usize::MAX; d.n()];
    let mut tie_of = vec![u32::MAX; d.n()];
    for (k, tie) in s.ties.iter().enumerate() {
        tie_of[tie.dof] = k as u32;
    }
    let mut n = 0;
    let mut block = vec![];
    for (i, slot) in map.iter_mut().enumerate() {
        let fixed = if i < 2 * d.nn { s.vel[i].is_some() } else if i < 2 * d.nn + d.nv { s.pin == Some(i - 2 * d.nn) || s.pfix.get(i - 2 * d.nn).copied().unwrap_or(false) } else { s.temp[i - 2 * d.nn - d.nv].is_some() };
        if !fixed && tie_of[i] == u32::MAX {
            *slot = n;
            n += 1;
            block.push(if i < 2 * d.nn { 0 } else if i < 2 * d.nn + d.nv { 1 } else { 2 });
        }
    }
    // A fixed master gives its known value through the tie (see `apply`), not a column.
    let deps = s.ties.iter().map(|t| t.masters.iter().filter(|(m, _)| map[*m] != usize::MAX).map(|(m, c)| (map[*m], *c)).collect()).collect();
    Free { map, n, deps, tie_of, block }
}

/// The diagonal of the velocity mass matrix, ∫ Nₐ² (× r when round), on each free velocity row
/// (0 on pressure and temperature rows): the iterative solver's preconditioner scales by it (0.2.9).
pub fn mass_diagonal(mesh: &Mesh, s: &Setup, d: Dofs, f: &Free) -> Vec<f64> {
    let mut m = vec![0.0; f.n];
    for (ei, tri) in mesh.tris.iter().enumerate() {
        if s.solid.get(ei).copied().flatten().is_some() {
            continue;
        }
        let xy = tri.map(|n| mesh.nodes[n as usize]);
        for q in QP {
            let e = geo(&xy, q.0, q.1);
            let w = (e.det * q.2).abs() * if s.axi { e.x[1].max(1e-300) } else { 1.0 };
            for a in 0..6 {
                for c in 0..2 {
                    let (sp, k) = f.spread(d.u(tri[a] as usize, c));
                    for &(row, wt) in &sp[..k] {
                        m[row] += w * e.n[a] * e.n[a] * wt * wt;
                    }
                }
            }
        }
    }
    m
}

/// The pressure convection–diffusion operators of Kay, Loghin & Wathen (2002) on the free
/// pressure rows, in their order, with the convecting velocity of the state `x` (0.2.9):
///   A_p = ∫ ∇q·∇r,   F_p = ∫ μ ∇q·∇r + ρ (w·∇r) q + ρ a0 q r,   M_p = ∫ q (lumped),
/// linear on the corners, over the fluid elements (× r when round), with μ the fluid's base
/// viscosity, with natural (Neumann) conditions on every boundary.
pub fn pressure_operators(mesh: &Mesh, s: &Setup, d: Dofs, x: &[f64], f: &Free) -> PressureOps {
    let off = f.block.iter().position(|b| *b == 1).unwrap_or(f.n);
    let np = f.block.iter().filter(|b| **b == 1).count();
    let local = |dof: usize| -> ([(usize, f64); 3], usize) {
        let (sp, k) = f.spread(dof);
        let mut out = [(0, 0.0); 3];
        let mut m = 0;
        for &(r, w) in &sp[..k] {
            if r >= off && r < off + np {
                out[m] = (r - off, w);
                m += 1;
            }
        }
        (out, m)
    };
    let a0 = s.inertia.as_ref().map(|i| i.a0).unwrap_or(0.0);
    let mut cols: Vec<Vec<(usize, f64, f64)>> = vec![vec![]; np];
    let mut mp = vec![0.0; np];
    for (ei, tri) in mesh.tris.iter().enumerate() {
        if s.solid.get(ei).copied().flatten().is_some() {
            continue;
        }
        let xy = tri.map(|n| mesh.nodes[n as usize]);
        let mut ke = [[0.0f64; 3]; 3];
        let mut fe = [[0.0f64; 3]; 3];
        let mut me = [0.0f64; 3];
        for q in QP {
            let e = geo(&xy, q.0, q.1);
            let w = (e.det * q.2).abs() * if s.axi { e.x[1].max(1e-300) } else { 1.0 };
            let mut u = [0.0; 2];
            for a in 0..6 {
                let n = tri[a] as usize;
                u[0] += e.n[a] * x[d.u(n, 0)];
                u[1] += e.n[a] * x[d.u(n, 1)];
            }
            for i in 0..3 {
                me[i] += w * e.l[i];
                for j in 0..3 {
                    let lap = e.dl[i][0] * e.dl[j][0] + e.dl[i][1] * e.dl[j][1];
                    ke[i][j] += w * lap;
                    fe[i][j] += w * (s.mu * lap + s.rho * (u[0] * e.dl[j][0] + u[1] * e.dl[j][1]) * e.l[i] + s.rho * a0 * e.l[i] * e.l[j]);
                }
            }
        }
        for i in 0..3 {
            let (ri, ni) = local(d.p(tri[i] as usize));
            for &(r, wr) in &ri[..ni] {
                mp[r] += me[i] * wr;
            }
            for j in 0..3 {
                let (cj, nj) = local(d.p(tri[j] as usize));
                for &(r, wr) in &ri[..ni] {
                    for &(c, wc) in &cj[..nj] {
                        cols[c].push((r, ke[i][j] * wr * wc, fe[i][j] * wr * wc));
                    }
                }
            }
        }
    }
    // Natural (Neumann) conditions on every boundary: measured on the cylinder in a channel,
    // holding the outflow or inflow pressures needed more iterations (or did not converge).
    // Without a pinned pressure, one row is held so A_p has an inverse: a gauge for these
    // operators alone, which leaves the system itself unchanged.
    let mut held = vec![false; np];
    if s.pin.is_none() && !held.contains(&true) && np > 0 {
        held[0] = true;
    }
    let (mut ap, mut fp) = (vec![], vec![]);
    let mut pattern = Vec::with_capacity(np);
    for (c, col) in cols.iter_mut().enumerate() {
        col.sort_by_key(|e| e.0);
        let mut rows: Vec<usize> = vec![];
        for &(r, a, b) in col.iter() {
            // A held row keeps only its diagonal.
            if held[r] && r != c {
                continue;
            }
            if rows.last() == Some(&r) {
                *ap.last_mut().unwrap() += a;
                *fp.last_mut().unwrap() += b;
            } else {
                rows.push(r);
                ap.push(a);
                fp.push(b);
            }
        }
        pattern.push(rows);
    }
    let mut a = Csc::from_columns(pattern);
    let mut fm = a.clone();
    a.val = ap;
    fm.val = fp;
    PressureOps { ap: a, fp: fm, mp, gamma: s.grad_div }
}

/// The pattern of the reduced Jacobian: an unknown couples with the unknowns on every node that
/// shares an element with its own node (pressure with pressure, and pressure with temperature,
/// never couple).
pub fn pattern(mesh: &Mesh, d: Dofs, f: &Free) -> Csc {
    if !f.deps.is_empty() {
        return pattern_tied(mesh, d, f);
    }
    let mut adj: Vec<Vec<u32>> = vec![vec![]; d.nn];
    for t in &mesh.tris {
        for a in t {
            adj[*a as usize].extend_from_slice(t);
        }
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
        a.dedup();
    }
    let mut cols: Vec<Vec<usize>> = vec![vec![]; f.n];
    let push = |col: &mut Vec<usize>, dof: usize| {
        if f.map[dof] != usize::MAX { col.push(f.map[dof]); }
    };
    for node in 0..d.nn {
        let near = &adj[node];
        // Rows in the order of the unknowns: velocities, pressures, temperatures.
        let mut vel = vec![];
        let mut pre = vec![];
        let mut tem = vec![];
        for &m in near {
            let m = m as usize;
            push(&mut vel, d.u(m, 0));
            push(&mut vel, d.u(m, 1));
            if m < d.nv { push(&mut pre, d.p(m)); }
            if d.heat { push(&mut tem, d.t(m)); }
        }
        for c in 0..2 {
            let col = f.map[d.u(node, c)];
            if col != usize::MAX {
                cols[col] = vel.iter().chain(&pre).chain(&tem).copied().collect();
            }
        }
        if node < d.nv {
            let col = f.map[d.p(node)];
            if col != usize::MAX { cols[col] = vel.clone(); }
        }
        if d.heat {
            let col = f.map[d.t(node)];
            if col != usize::MAX { cols[col] = vel.iter().chain(&tem).copied().collect(); }
        }
    }
    Csc::from_columns(cols)
}

/// The pattern when some unknowns follow others: every pair of unknowns of an element, each
/// spread to the rows it goes to.
fn pattern_tied(mesh: &Mesh, d: Dofs, f: &Free) -> Csc {
    let mut cols: Vec<Vec<usize>> = vec![vec![]; f.n];
    let mut rows: Vec<usize> = Vec::with_capacity(64);
    for tri in &mesh.tris {
        rows.clear();
        for &n in tri {
            let n = n as usize;
            let mut dofs = vec![d.u(n, 0), d.u(n, 1)];
            if n < d.nv { dofs.push(d.p(n)); }
            if d.heat { dofs.push(d.t(n)); }
            for dof in dofs {
                let (s, k) = f.spread(dof);
                rows.extend(s[..k].iter().map(|x| x.0));
            }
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

/// How much of the driving (boundary speeds, outlet pressures, gravity, body forces) is applied:
/// 1 for the real problem, less during continuation.
#[derive(Clone, Copy, Debug)]
pub struct Load(pub f64);

/// The residual of every equation (fixed unknowns included: there it is the reaction), and, when
/// `jac` is given, the Jacobian on the free unknowns.
pub fn assemble(mesh: &Mesh, s: &Setup, d: Dofs, x: &[f64], load: Load, newton: bool, jac: Option<(&mut Csc, &Free)>) -> Vec<f64> {
    assemble_with(None, mesh, s, d, x, load, newton, jac)
}

/// `assemble`, on every core of the current thread pool when given the run's `Plan` (0.2.10).
/// The answer is the same to the last bit with or without a plan, and for any number of threads:
/// each part of the plan adds only to the entries it owns, in the serial order.
#[allow(clippy::too_many_arguments)]
pub fn assemble_with(plan: Option<&Plan>, mesh: &Mesh, s: &Setup, d: Dofs, x: &[f64], load: Load, newton: bool, mut jac: Option<(&mut Csc, &Free)>) -> Vec<f64> {
    let mut r = vec![0.0; d.n()];
    let lam = load.0;
    let c = Ctx::new(mesh, s, d, x, lam, newton, jac.is_some());
    match plan.filter(|p| p.fits(mesh, d, jac.as_ref().map(|(j, _)| &**j))) {
        Some(p) => p.run(&c, &mut r, jac.as_mut().map(|(j, f)| (&mut **j, *f))),
        None => {
            if let Some((j, _)) = jac.as_mut() {
                j.clear();
            }
            let mut ke = [0.0f64; 441];
            let mut re = [0.0f64; 21];
            let mut idx = [0usize; 21];
            for ei in 0..mesh.tris.len() {
                if let Some((lo, hi)) = element(&c, ei, &mut ke, &mut re, &mut idx) {
                    for a in lo..hi {
                        r[idx[a]] += re[a];
                    }
                    if let Some((j, f)) = jac.as_mut() {
                        scatter(j, f, &ke, &idx, lo, hi);
                    }
                }
            }
        }
    }
    boundary(&c, &mut r, jac);
    r
}

/// Add an element's Jacobian (local rows and columns lo..hi) to the matrix, each entry spread to
/// the rows and columns its unknowns go to, in the order every assembly keeps.
pub(crate) fn scatter(j: &mut Csc, f: &Free, ke: &[f64; 441], idx: &[usize; 21], lo: usize, hi: usize) {
    for a in lo..hi {
        let (ra, na) = f.spread(idx[a]);
        if na == 0 { continue; }
        for b in lo..hi {
            let v = ke[a * 21 + b];
            if v == 0.0 { continue; }
            let (cb, nb) = f.spread(idx[b]);
            for &(row, wa) in &ra[..na] {
                for &(col, wb) in &cb[..nb] {
                    j.add(row, col, v * wa * wb);
                }
            }
        }
    }
}

/// What every element needs besides itself: the problem, the state and the share of the driving.
#[derive(Clone, Copy)]
pub(crate) struct Ctx<'a> {
    pub(crate) mesh: &'a Mesh,
    s: &'a Setup,
    pub(crate) d: Dofs,
    x: &'a [f64],
    lam: f64,
    newton: bool,
    /// The Jacobian is wanted, not only the residual.
    pub(crate) want: bool,
    g: [f64; 2],
    buoy: f64,
    rcp: f64,
    a0: f64,
    hist: Option<&'a Vec<f64>>,
    eddy: Option<&'a Vec<f64>>,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(mesh: &'a Mesh, s: &'a Setup, d: Dofs, x: &'a [f64], lam: f64, newton: bool, want: bool) -> Ctx<'a> {
        Ctx {
            mesh,
            s,
            d,
            x,
            lam,
            newton,
            want,
            g: [s.g[0] * lam, s.g[1] * lam],
            buoy: if s.buoyancy { s.rho * s.beta } else { 0.0 },
            rcp: s.rho * s.cp,
            a0: s.inertia.as_ref().map(|i| i.a0).unwrap_or(0.0),
            hist: s.inertia.as_ref().map(|i| &i.hist),
            eddy: s.eddy.as_deref(),
        }
    }
}

/// One element: its residual `re`, its Jacobian `ke` (21 × 21, when wanted) and its unknowns
/// `idx` (velocities 0–11, pressures 12–14, temperatures 15–20). Returns the local rows in use
/// (all of them, or the temperatures alone in a solid part), or None when it adds nothing.
pub(crate) fn element(c: &Ctx, ei: usize, ke: &mut [f64; 441], re: &mut [f64; 21], idx: &mut [usize; 21]) -> Option<(usize, usize)> {
    let me: [f64; 6] = match c.eddy { Some(v) => c.mesh.tris[ei].map(|n| v[n as usize]), None => [0.0; 6] };
    element_with(c, ei, ke, re, idx, me)
}

/// `element` with the eddy viscosity at its six nodes given (the turbulence model's Jacobian,
/// by differences, 0.2.15).
pub(crate) fn element_with(c: &Ctx, ei: usize, ke: &mut [f64; 441], re: &mut [f64; 21], idx: &mut [usize; 21], me: [f64; 6]) -> Option<(usize, usize)> {
    let Ctx { mesh, s, d, x, lam, newton, want, g, buoy, rcp, a0, hist, eddy } = *c;
    let nl = if d.heat { 21 } else { 15 };
    let tri = &mesh.tris[ei];
    let mut xy = [[0.0; 2]; 6];
    let mut ue = [[0.0; 2]; 6];
    let mut pe = [0.0; 3];
    let mut te = [0.0; 6];
    // The history part of the time derivative at the nodes.
    let (mut hu, mut ht) = ([[0.0; 2]; 6], [0.0; 6]);
    for a in 0..6 {
        let n = tri[a] as usize;
        if let Some(h) = hist {
            hu[a] = [h[d.u(n, 0)], h[d.u(n, 1)]];
            if d.heat { ht[a] = h[d.t(n)]; }
        }
        xy[a] = mesh.nodes[n];
        ue[a] = [x[d.u(n, 0)], x[d.u(n, 1)]];
        idx[2 * a] = d.u(n, 0);
        idx[2 * a + 1] = d.u(n, 1);
        if d.heat {
            te[a] = x[d.t(n)];
            idx[15 + a] = d.t(n);
        }
    }
    for b in 0..3 {
        pe[b] = x[d.p(tri[b] as usize)];
        idx[12 + b] = d.p(tri[b] as usize);
    }
    *re = [0.0f64; 21];
    // A solid element (0.2.6): heat conduction only, ρ cp ∂T/∂t − k ∇²T = S in weak form.
    if let Some([ks, rhos, cps]) = s.solid.get(ei).copied().flatten() {
        if !d.heat { return None; }
        if want { ke.iter_mut().for_each(|v| *v = 0.0); }
        let rcs = rhos * cps;
        for q in QP {
            let e = geo(&xy, q.0, q.1);
            let w = e.det * q.2 * if s.axi { e.x[1].max(1e-300) } else { 1.0 };
            let (mut t, mut gt, mut th) = (0.0, [0.0; 2], 0.0);
            for a in 0..6 {
                t += e.n[a] * te[a];
                gt[0] += e.dn[a][0] * te[a];
                gt[1] += e.dn[a][1] * te[a];
                th += e.n[a] * ht[a];
            }
            let tt = a0 * t + th;
            let src = s.source.as_ref().map(|f| f(e.x)).unwrap_or(0.0);
            for a in 0..6 {
                re[15 + a] += w * (rcs * tt * e.n[a] + ks * (gt[0] * e.dn[a][0] + gt[1] * e.dn[a][1]) - src * e.n[a]);
                if want {
                    for b in 0..6 {
                        ke[(15 + a) * 21 + 15 + b] += w * (rcs * a0 * e.n[b] * e.n[a] + ks * (e.dn[a][0] * e.dn[b][0] + e.dn[a][1] * e.dn[b][1]));
                    }
                }
            }
        }
        return Some((15, 21));
    }
    // The shape functions' Laplacians and the corners' gradients, for the stabilisation.
    let (lapn, gl) = if s.supg { laplacians(&xy) } else { ([0.0; 6], [[0.0; 2]; 3]) };
    if want {
        ke.iter_mut().for_each(|v| *v = 0.0);
    }
    for q in QP {
        let e = geo(&xy, q.0, q.1);
        // Axisymmetric: every integral is weighted by the radius r = y.
        let rad = e.x[1].max(1e-300);
        let w = e.det * q.2 * if s.axi { rad } else { 1.0 };
        let (mut u, mut gu, mut p, mut t, mut gt) = ([0.0; 2], [[0.0; 2]; 2], 0.0, 0.0, [0.0; 2]);
        for a in 0..6 {
            for i in 0..2 {
                u[i] += e.n[a] * ue[a][i];
                gu[i][0] += e.dn[a][0] * ue[a][i];
                gu[i][1] += e.dn[a][1] * ue[a][i];
            }
            t += e.n[a] * te[a];
            gt[0] += e.dn[a][0] * te[a];
            gt[1] += e.dn[a][1] * te[a];
        }
        for b in 0..3 {
            p += e.l[b] * pe[b];
        }
        // ∂u/∂t and ∂T/∂t here (zero when steady).
        let (mut ut, mut tt) = ([a0 * u[0], a0 * u[1]], a0 * t);
        if hist.is_some() {
            for a in 0..6 {
                ut[0] += e.n[a] * hu[a][0];
                ut[1] += e.n[a] * hu[a][1];
                tt += e.n[a] * ht[a];
            }
        }
        // The hoop strain u_r / r of a round body (zero in plane flow).
        let hoop = if s.axi { u[1] / rad } else { 0.0 };
        let div = gu[0][0] + gu[1][1] + hoop;
        // The viscosity here: constant (the Laplacian form), or from the shear rate and the
        // temperature (the symmetric form, ∇·(μ (∇u + ∇uᵀ))).
        let sym = !s.visc.is_newtonian() || s.mu_t.is_some();
        // The eddy viscosity here and its gradient.
        let (mut mte, mut gmt) = (0.0, [0.0; 2]);
        if eddy.is_some() {
            for a in 0..6 {
                mte += e.n[a] * me[a];
                gmt[0] += e.dn[a][0] * me[a];
                gmt[1] += e.dn[a][1] * me[a];
            }
        }
        let (mut muq, mut dmu_g, mut dmu_t, mut ge) = (s.mu + mte, 0.0, 0.0, 1.0);
        let sr = [[2.0 * gu[0][0], gu[0][1] + gu[1][0]], [gu[0][1] + gu[1][0], 2.0 * gu[1][1]]];
        if sym {
            let g2 = 0.5 * (sr[0][0] * sr[0][0] + 2.0 * sr[0][1] * sr[0][1] + sr[1][1] * sr[1][1]) + 2.0 * hoop * hoop;
            ge = (g2 + s.gamma0 * s.gamma0).sqrt().max(1e-300);
            let (base, dbase) = match &s.mu_t { Some(tab) if d.heat => tab.at(t), _ => (s.mu, 0.0) };
            let (v, dv) = s.visc.at(base, ge);
            // The symmetric form takes the eddy viscosity whole.
            muq = v + mte;
            gmt = [0.0; 2];
            dmu_g = dv;
            dmu_t = if s.visc.is_newtonian() { dbase } else { 0.0 };
        }
        // (μ (∇u + ∇uᵀ))·∇N for every shape function, per component.
        let mut sa = [[0.0; 2]; 6];
        if sym {
            for a in 0..6 {
                for i in 0..2 {
                    sa[a][i] = sr[i][0] * e.dn[a][0] + sr[i][1] * e.dn[a][1];
                }
                // The hoop part of 2D:∇v for the radial component.
                if s.axi { sa[a][1] += 2.0 * hoop * e.n[a] / rad; }
            }
        }
        let conv = [u[0] * gu[0][0] + u[1] * gu[0][1], u[0] * gu[1][0] + u[1] * gu[1][1]];
        // (∇u)ᵀ∇μ_t, the part of the eddy viscosity's stress the Laplacian form leaves out.
        let corr = [gmt[0] * gu[0][0] + gmt[1] * gu[1][0], gmt[0] * gu[0][1] + gmt[1] * gu[1][1]];
        let body = match &s.force { Some(f) => { let v = f(e.x); [v[0] * lam, v[1] * lam] } None => [0.0; 2] };
        let dt = t - s.t_ref;
        // u·∇N for every shape function.
        let mut adv = [0.0; 6];
        for a in 0..6 {
            adv[a] = u[0] * e.dn[a][0] + u[1] * e.dn[a][1];
        }
        for a in 0..6 {
            for i in 0..2 {
                // ∇·v of a round body has v_r / r too.
                let dv = e.dn[a][i] + if s.axi && i == 1 { e.n[a] / rad } else { 0.0 };
                let mut visc = if sym { muq * sa[a][i] } else { muq * (gu[i][0] * e.dn[a][0] + gu[i][1] * e.dn[a][1]) + mte * (gu[0][i] * e.dn[a][0] + gu[1][i] * e.dn[a][1]) };
                if s.axi && i == 1 && !sym { visc += s.mu * hoop * e.n[a] / rad; }
                re[2 * a + i] += w * (s.rho * (conv[i] + ut[i]) * e.n[a] + visc - p * dv + s.grad_div * div * dv + (buoy * dt * g[i] - body[i]) * e.n[a]);
            }
        }
        for b in 0..3 {
            re[12 + b] -= w * e.l[b] * div;
        }
        // ∇·N for each shape function and component, with the hoop part for the radial one.
        let dvf = |a: usize, i: usize| e.dn[a][i] + if s.axi && i == 1 { e.n[a] / rad } else { 0.0 };
        if d.heat {
            let src = s.source.as_ref().map(|f| f(e.x)).unwrap_or(0.0);
            let ugt = u[0] * gt[0] + u[1] * gt[1];
            for a in 0..6 {
                re[15 + a] += w * (rcp * (ugt + tt) * e.n[a] + s.k * (gt[0] * e.dn[a][0] + gt[1] * e.dn[a][1]) - src * e.n[a]);
            }
        }
        // Streamline-upwind/Petrov–Galerkin terms.
        if s.supg {
            let speed = u[0].hypot(u[1]);
            // The element's length along the flow, from the corners' gradients; halved for P2.
            let along: f64 = (0..3).map(|k| (u[0] * gl[k][0] + u[1] * gl[k][1]).abs()).sum();
            let area = 0.5 * e.det.abs();
            let h = 0.5 * if along > 1e-300 * speed && speed > 0.0 { 2.0 * speed / along } else { (2.0 * area).sqrt() };
            let rate = (4.0 / 3.0) * a0;
            let tau_of = |diff: f64| if let Some(t) = s.tau_fixed { t } else { 1.0 / (rate * rate + (2.0 * speed / h).powi(2) + (4.0 * diff / (h * h)).powi(2)).sqrt() };
            let tau = tau_of(muq / s.rho);
            let mut lapu = [0.0; 2];
            let mut gp = [0.0; 2];
            for a in 0..6 {
                lapu[0] += lapn[a] * ue[a][0];
                lapu[1] += lapn[a] * ue[a][1];
            }
            for b in 0..3 {
                gp[0] += e.dl[b][0] * pe[b];
                gp[1] += e.dl[b][1] * pe[b];
            }
            let ru = [0, 1].map(|i| s.rho * (ut[i] + conv[i]) - muq * lapu[i] - (gmt[0] * gu[i][0] + gmt[1] * gu[i][1]) - corr[i] + gp[i] + buoy * dt * g[i] - body[i]);
            for a in 0..6 {
                for i in 0..2 {
                    re[2 * a + i] += w * tau * adv[a] * ru[i];
                }
            }
            let (tau_t, mut rt) = (if d.heat { tau_of(s.k / rcp) } else { 0.0 }, 0.0);
            if d.heat {
                let lapt: f64 = (0..6).map(|a| lapn[a] * te[a]).sum();
                let src = s.source.as_ref().map(|f| f(e.x)).unwrap_or(0.0);
                rt = rcp * (tt + u[0] * gt[0] + u[1] * gt[1]) - s.k * lapt - src;
                for a in 0..6 {
                    re[15 + a] += w * tau_t * adv[a] * rt;
                }
            }
            if want {
                for a in 0..6 {
                    let wa = w * tau * adv[a];
                    for b in 0..6 {
                        let lin = s.rho * (a0 * e.n[b] + adv[b]) - muq * lapn[b] - (gmt[0] * e.dn[b][0] + gmt[1] * e.dn[b][1]);
                        for i in 0..2 {
                            for j in 0..2 {
                                let mut v = if i == j { wa * lin } else { 0.0 };
                                v -= wa * gmt[j] * e.dn[b][i];
                                if newton {
                                    v += wa * s.rho * e.n[b] * gu[i][j];
                                    // The test function u·∇N_a changes with u too.
                                    v += w * tau * e.n[b] * e.dn[a][j] * ru[i];
                                }
                                ke[(2 * a + i) * 21 + 2 * b + j] += v;
                            }
                            if d.heat {
                                ke[(2 * a + i) * 21 + 15 + b] += wa * buoy * g[i] * e.n[b];
                            }
                        }
                        if d.heat {
                            let wt = w * tau_t * adv[a];
                            ke[(15 + a) * 21 + 15 + b] += wt * (rcp * (a0 * e.n[b] + adv[b]) - s.k * lapn[b]);
                            if newton {
                                for j in 0..2 {
                                    ke[(15 + a) * 21 + 2 * b + j] += wt * rcp * e.n[b] * gt[j] + w * tau_t * e.n[b] * e.dn[a][j] * rt;
                                }
                            }
                        }
                    }
                    for b in 0..3 {
                        for i in 0..2 {
                            ke[(2 * a + i) * 21 + 12 + b] += wa * e.dl[b][i];
                        }
                    }
                }
            }
        }
        if want {
            for a in 0..6 {
                for b in 0..6 {
                    let lap = e.dn[a][0] * e.dn[b][0] + e.dn[a][1] * e.dn[b][1];
                    let same = w * (s.rho * (adv[b] + a0 * e.n[b]) * e.n[a] + muq * lap);
                    for i in 0..2 {
                        for j in 0..2 {
                            let mut v = w * s.grad_div * dvf(a, i) * dvf(b, j);
                            if i == j { v += same; }
                            // The hoop term of the radial component: μ u_r v_r / r² (2μ in the symmetric form).
                            if s.axi && i == 1 && j == 1 { v += w * muq * if sym { 2.0 } else { 1.0 } * e.n[a] * e.n[b] / (rad * rad); }
                            if newton { v += w * s.rho * e.n[b] * gu[i][j] * e.n[a]; }
                            // The eddy viscosity's volume term, linear in u.
                            // The eddy viscosity's μ_t ∇uᵀ:∇v.
                            if !sym && eddy.is_some() { v += w * mte * e.dn[b][i] * e.dn[a][j]; }
                            if sym {
                                v += w * muq * e.dn[b][i] * e.dn[a][j];
                                // How the viscosity changes with the shear rate.
                                if newton && dmu_g != 0.0 { v += w * dmu_g / ge * sa[b][j] * sa[a][i]; }
                            }
                            ke[(2 * a + i) * 21 + 2 * b + j] += v;
                        }
                        if d.heat {
                            // Momentum against temperature (buoyancy), energy against velocity.
                            ke[(2 * a + i) * 21 + 15 + b] += w * buoy * g[i] * e.n[b] * e.n[a];
                            // How the viscosity changes with the temperature.
                            if newton && dmu_t != 0.0 { ke[(2 * a + i) * 21 + 15 + b] += w * dmu_t * e.n[b] * sa[a][i]; }
                            if newton { ke[(15 + a) * 21 + 2 * b + i] += w * rcp * e.n[b] * gt[i] * e.n[a]; }
                        }
                    }
                    if d.heat {
                        ke[(15 + a) * 21 + 15 + b] += w * (rcp * (adv[b] + a0 * e.n[b]) * e.n[a] + s.k * lap);
                    }
                }
                for b in 0..3 {
                    for i in 0..2 {
                        let v = -w * e.l[b] * dvf(a, i);
                        ke[(2 * a + i) * 21 + 12 + b] += v;
                        ke[(12 + b) * 21 + 2 * a + i] += v;
                    }
                }
            }
        }
    }
    Some((0, nl))
}

/// The boundary loads: the pressure at open edges, and heat fluxes and convection (serial: the
/// edges are few).
fn boundary(c: &Ctx, r: &mut [f64], mut jac: Option<(&mut Csc, &Free)>) {
    let Ctx { mesh, s, d, x, lam, .. } = *c;
    let edge = |i: usize| { let e = &mesh.edges[i]; (e.n, mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[1] as usize], mesh.nodes[e.n[2] as usize]) };
    for &(i, pressure) in s.outlets.iter().chain(&s.jumps) {
        if pressure == 0.0 { continue; }
        let (n, a, m, b) = edge(i);
        for (sp, wq) in G3 {
            let (at, t, sh) = edge_geo(a, m, b, sp);
            let wq = wq * if s.axi { at[1] } else { 1.0 };
            // The outward normal times the length element: the fluid is on the left of the edge.
            let nds = [t[1] * wq, -t[0] * wq];
            for k in 0..3 {
                r[d.u(n[k] as usize, 0)] += pressure * lam * nds[0] * sh[k];
                r[d.u(n[k] as usize, 1)] += pressure * lam * nds[1] * sh[k];
            }
        }
    }
    // The eddy viscosity at outlets: −∫ μ_t (∇uᵀ n)·v, so the natural condition there is
    // (μ + μ_t) ∂u/∂n − p n = 0 (0.2.15).
    if let Some(mt) = &s.eddy {
        for &(i, ei) in &s.eddy_out {
            let e = &mesh.edges[i];
            let tri = &mesh.tris[ei];
            let Some(j) = (0..3).find(|&j| { let (a, b) = (tri[j], tri[(j + 1) % 3]); (a == e.n[0] && b == e.n[2]) || (a == e.n[2] && b == e.n[0]) }) else { continue };
            let forward = tri[j] == e.n[0];
            let xy = tri.map(|n| mesh.nodes[n as usize]);
            let (a, m, b) = (mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[1] as usize], mesh.nodes[e.n[2] as usize]);
            for (sp, wq) in G3 {
                let (_, t, sh) = edge_geo(a, m, b, sp);
                let nds = [t[1] * wq, -t[0] * wq];
                let sg = if forward { sp } else { 1.0 - sp };
                let (xi, eta) = match j { 0 => (sg, 0.0), 1 => (1.0 - sg, sg), _ => (0.0, 1.0 - sg) };
                let g = geo(&xy, xi, eta);
                let mut gu = [[0.0; 2]; 2];
                let mut mq = 0.0;
                for k in 0..6 {
                    let n = tri[k] as usize;
                    mq += g.n[k] * mt[n];
                    for c in 0..2 {
                        gu[c][0] += g.dn[k][0] * x[d.u(n, c)];
                        gu[c][1] += g.dn[k][1] * x[d.u(n, c)];
                    }
                }
                for k in 0..3 {
                    for i in 0..2 {
                        r[d.u(e.n[k] as usize, i)] -= mq * (gu[0][i] * nds[0] + gu[1][i] * nds[1]) * sh[k];
                    }
                }
                if let Some((jm, f)) = jac.as_mut() {
                    for k in 0..3 {
                        for i in 0..2 {
                            let (ra, na) = f.spread(d.u(e.n[k] as usize, i));
                            for bb in 0..6 {
                                for c in 0..2 {
                                    let v = -mq * g.dn[bb][i] * nds[c] * sh[k];
                                    if v == 0.0 { continue; }
                                    let (cb, nb) = f.spread(d.u(tri[bb] as usize, c));
                                    for &(row, wa) in &ra[..na] {
                                        for &(col, wb) in &cb[..nb] {
                                            jm.add(row, col, v * wa * wb);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if d.heat {
        // Walls that pass heat to the surroundings: −k ∂T/∂n = h (T − T∞).
        for &(i, h, tinf) in &s.convect {
            let (n, a, m, b) = edge(i);
            for (sp, wq) in G3 {
                let (at, t, sh) = edge_geo(a, m, b, sp);
                let ds = t[0].hypot(t[1]) * wq * if s.axi { at[1] } else { 1.0 };
                let temp: f64 = (0..3).map(|k| sh[k] * x[d.t(n[k] as usize)]).sum();
                for k in 0..3 {
                    r[d.t(n[k] as usize)] += h * (temp - tinf) * sh[k] * ds;
                }
                if let Some((j, f)) = jac.as_mut() {
                    for k in 0..3 {
                        let (ra, na) = f.spread(d.t(n[k] as usize));
                        for l in 0..3 {
                            let (cb, nb) = f.spread(d.t(n[l] as usize));
                            for &(row, wa) in &ra[..na] {
                                for &(col, wb) in &cb[..nb] {
                                    j.add(row, col, h * sh[k] * sh[l] * ds * wa * wb);
                                }
                            }
                        }
                    }
                }
            }
        }
        // With a heating ramp in time, the fluxes rise with the driving.
        let qs = if s.heat_from.is_some() { lam } else { 1.0 };
        for &(i, q) in &s.fluxes {
            let (n, a, m, b) = edge(i);
            for (sp, wq) in G3 {
                let (at, t, sh) = edge_geo(a, m, b, sp);
                let ds = t[0].hypot(t[1]) * wq * if s.axi { at[1] } else { 1.0 };
                for k in 0..3 {
                    r[d.t(n[k] as usize)] -= qs * q * ds * sh[k];
                }
            }
        }
    }
}
