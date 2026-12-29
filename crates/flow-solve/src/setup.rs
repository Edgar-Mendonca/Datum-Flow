//! The problem the solver is given: fluid properties, which unknowns are fixed and at what value,
//! and the loads on the boundary. Built from a model and its mesh, or by hand (the verification
//! cases set exact solutions on the boundary and add body forces).

use crate::fe::edge_geo;
use flow_core::model::*;
use flow_mesh::Mesh;
use std::sync::Arc;

pub type VecFn = Arc<dyn Fn([f64; 2]) -> [f64; 2] + Send + Sync>;
pub type ScalarFn = Arc<dyn Fn([f64; 2]) -> f64 + Send + Sync>;

/// An unknown that follows others: `x[dof] = Σ c·x[master] + driven·(share of the driving) + constant`.
/// The masters are free unknowns.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    pub dof: usize,
    pub masters: Vec<(usize, f64)>,
    pub driven: f64,
    pub constant: f64,
}

/// The viscosity of a built-in fluid against temperature, sampled evenly from `t0` in steps of
/// `dt` (straight between samples).
#[derive(Clone, Debug, PartialEq)]
pub struct MuTable {
    pub t0: f64,
    pub dt: f64,
    pub mu: Vec<f64>,
}
impl MuTable {
    /// μ(T) and dμ/dT; held at the end values beyond the table.
    pub fn at(&self, t: f64) -> (f64, f64) {
        let n = self.mu.len();
        let x = ((t - self.t0) / self.dt).clamp(0.0, (n - 1) as f64);
        let i = (x.floor() as usize).min(n - 2);
        let f = x - i as f64;
        let inside = t > self.t0 && t < self.t0 + self.dt * (n - 1) as f64;
        (self.mu[i] + (self.mu[i + 1] - self.mu[i]) * f, if inside { (self.mu[i + 1] - self.mu[i]) / self.dt } else { 0.0 })
    }
}

#[derive(Clone)]
pub struct Setup {
    pub rho: f64,
    pub mu: f64,
    /// How the viscosity depends on the shear rate.
    pub visc: Viscosity,
    /// A small shear rate (1/s) added in quadrature, so a power law's viscosity stays finite where the fluid does not shear.
    pub gamma0: f64,
    /// The viscosity against temperature, when it follows the temperature.
    pub mu_t: Option<MuTable>,
    /// Axisymmetric: y is the radius; every integral is weighted by it and the hoop terms added.
    pub axi: bool,
    pub k: f64,
    pub cp: f64,
    pub beta: f64,
    pub g: [f64; 2],
    pub t_ref: f64,
    /// Solve the temperature too.
    pub heat: bool,
    /// The temperature pushes the flow (Boussinesq).
    pub buoyancy: bool,
    pub grad_div: f64,
    /// Fixed velocity components, two per node (x then y); None = free.
    pub vel: Vec<Option<f64>>,
    /// Fixed temperatures, one per node.
    pub temp: Vec<Option<f64>>,
    /// A corner node whose pressure is held at zero (closed regions, where pressure has no level).
    pub pin: Option<usize>,
    /// Boundary edges (index into the mesh's edges) open to a pressure.
    pub outlets: Vec<(usize, f64)>,
    /// Boundary edges with a heat flux into the fluid (W/m²).
    pub fluxes: Vec<(usize, f64)>,
    /// Boundary edges that pass heat to surroundings: (edge, h in W/m²·K, outside temperature K).
    pub convect: Vec<(usize, f64, f64)>,
    /// Unknowns that follow others (slip at a slope, periodic edges).
    pub ties: Vec<Tie>,
    /// Edges of a periodic pair that follow the other, with the pressure jump: the forces on the
    /// two edges then differ by the jump times the normal (a load like an outlet's).
    pub jumps: Vec<(usize, f64)>,
    /// Body force per volume (N/m³), for manufactured solutions.
    pub force: Option<VecFn>,
    /// Heat source per volume (W/m³), for manufactured solutions.
    pub source: Option<ScalarFn>,
    /// Streamline-upwind/Petrov–Galerkin stabilisation of momentum and heat (plane models only).
    pub supg: bool,
    /// In time with a ramp (0.2.4): fixed temperatures rise from this temperature with the driving,
    /// and heat fluxes with it. None: they are applied in full.
    pub heat_from: Option<f64>,
    /// Solid parts (0.2.6): for every element, its material's conductivity, density and specific
    /// heat when it is solid (empty: every element is fluid). Solid elements carry heat only.
    pub solid: Vec<Option<[f64; 3]>>,
    /// Corner pressures that are not unknowns (corners inside solid parts: no fluid there).
    pub pfix: Vec<bool>,
    /// The stabilisation parameter τ held at this value (tests of the Jacobian); None: worked out.
    pub tau_fixed: Option<f64>,
    /// A time step under way: the time derivative of every velocity and temperature unknown is
    /// `a0 · x + hist` (see `time`). None: steady.
    pub inertia: Option<Inertia>,
    /// The eddy viscosity μ_t (Pa·s) at every node, from a turbulence model (0.2.15; see `turb`):
    /// momentum then has the viscosity μ + μ_t. None: laminar.
    pub eddy: Option<Arc<Vec<f64>>>,
    /// With an eddy viscosity: each outlet edge (as in `outlets`) and the element it bounds, where
    /// the boundary term of μ_t ∇uᵀ is taken back (see `assemble`).
    pub eddy_out: Vec<(usize, usize)>,
    /// Periodic pairs (0.2.15): every node of a following edge and the nodes of its partner's edge
    /// it follows, with their weights (whatever is fixed there), for fields other than the flow's
    /// own unknowns (the turbulence model's variable).
    pub repeats: Vec<(usize, Vec<(usize, f64)>)>,
}

/// The time derivative a backward difference formula gives: ∂x/∂t ≈ a0 x + hist, with `hist`
/// built from the earlier steps (one value per unknown; only velocities and temperatures are used).
#[derive(Clone, Debug, PartialEq)]
pub struct Inertia {
    pub a0: f64,
    pub hist: Vec<f64>,
}

impl Setup {
    /// A bare problem on a mesh: nothing fixed, no loads.
    pub fn new(mesh: &Mesh, rho: f64, mu: f64) -> Setup {
        Setup { rho, mu, visc: Viscosity::Newtonian, gamma0: 0.0, mu_t: None, axi: false, k: 1.0, cp: 1.0, beta: 0.0, g: [0.0; 2], t_ref: 0.0, heat: false, buoyancy: false, grad_div: 0.0, vel: vec![None; 2 * mesh.nodes.len()], temp: vec![None; mesh.nodes.len()], pin: None, outlets: vec![], fluxes: vec![], convect: vec![], ties: vec![], jumps: vec![], force: None, source: None, inertia: None, supg: false, tau_fixed: None, heat_from: None, solid: vec![], pfix: vec![], eddy: None, eddy_out: vec![], repeats: vec![] }
    }

    /// Fix the velocity on every boundary node to `u(x)` and pin the pressure (an enclosed
    /// problem with a known solution).
    pub fn enclose(&mut self, mesh: &Mesh, u: impl Fn([f64; 2]) -> [f64; 2]) {
        for e in &mesh.edges {
            for n in e.n {
                let v = u(mesh.nodes[n as usize]);
                self.vel[2 * n as usize] = Some(v[0]);
                self.vel[2 * n as usize + 1] = Some(v[1]);
            }
        }
        self.pin = Some(0);
    }

    /// The problem a model poses on its mesh.
    pub fn from_model(m: &Model, mesh: &Mesh) -> Result<Setup, String> {
        Self::from_model_at(m, mesh, 0.0)
    }

    /// The problem a model poses at time `time` (s): inlet formulas in t are worked out then.
    pub fn from_model_at(m: &Model, mesh: &Mesh, time: f64) -> Result<Setup, String> {
        let nn = mesh.nodes.len();
        let f = &m.fluid;
        let mut s = Setup {
            rho: f.rho, mu: f.mu, visc: f.viscosity.clone(), gamma0: 0.0, mu_t: None, axi: m.physics.axisymmetric, k: f.k, cp: f.cp, beta: f.beta, g: m.physics.gravity, t_ref: m.physics.t_ref, heat: m.physics.heat, buoyancy: m.physics.heat && m.physics.buoyancy,
            grad_div: m.solver.grad_div, vel: vec![None; 2 * nn], temp: vec![None; nn], pin: None, outlets: vec![], fluxes: vec![], convect: vec![], ties: vec![], jumps: vec![], force: None, source: None, inertia: None, supg: m.solver.supg && !m.physics.axisymmetric && !m.physics.turbulence.on(), tau_fixed: None, heat_from: None, solid: vec![], pfix: vec![], eddy: None, eddy_out: vec![], repeats: vec![],
        };
        // A shear rate far below the flow's own (speed over size), so where nothing shears a power
        // law's viscosity stays finite; it changes the answer only where the rate is that small.
        let n = flow_core::numbers::numbers(m);
        let rate = if n.speed > 0.0 && n.length > 0.0 { n.speed / n.length } else { 1.0 };
        s.gamma0 = 1e-4 * rate;
        if f.mu_follows_t && s.heat {
            if let Some((lo, hi)) = flow_core::fluid::range(&f.preset) {
                let dt = 0.25;
                let count = ((hi - lo) / dt).round() as usize + 1;
                s.mu_t = Some(MuTable { t0: lo, dt, mu: (0..count).map(|i| flow_core::fluid::preset(&f.preset, lo + dt * i as f64).map(|x| x.mu).unwrap_or(f.mu)).collect() });
            }
        }
        if mesh.edges.iter().any(|e| e.boundary == 0 || m.boundary(e.boundary).is_none()) {
            return Err("An edge of the flow region has no boundary. Say what every edge is before solving.".into());
        }
        // The inward normal at every node of each boundary (averaged where edges meet).
        let mut normal: std::collections::HashMap<(u32, u32), [f64; 2]> = std::collections::HashMap::new();
        for e in &mesh.edges {
            let (a, mid, b) = (mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[1] as usize], mesh.nodes[e.n[2] as usize]);
            for (k, sp) in [0.0, 0.5, 1.0].into_iter().enumerate() {
                let (_, t, _) = edge_geo(a, mid, b, sp);
                // The fluid is on the left of the edge.
                let n = normal.entry((e.boundary, e.n[k])).or_insert([0.0; 2]);
                n[0] -= t[1];
                n[1] += t[0];
            }
        }
        // Later passes win where boundaries meet: inlets, then moving walls, then fixed walls.
        // Symmetry and periodic edges take what is left.
        let rank = |b: &Boundary| match b.kind { BcKind::Symmetry | BcKind::Periodic { .. } => 9, BcKind::Inlet { .. } => 1, BcKind::Wall { u } if u != [0.0, 0.0] => 2, BcKind::Wall { .. } => 3, BcKind::Outlet { .. } | BcKind::PressureInlet { .. } => 0 };
        // The inlet speed asked for by a flow rate: the rate over the boundary's length and the depth.
        // The area the flow crosses: length × depth, or for a round body 2π ∫ r ds (exact for straight edges).
        let axi = m.physics.axisymmetric;
        let area = |b: &Boundary| b.edges.iter().filter_map(|r| m.shape(r.shape).map(|sh| {
            let l = flow_core::numbers::edge_length(&sh.geom, r.edge as usize);
            if axi { let (p, q) = sh.geom.edge_ends(r.edge as usize); 2.0 * std::f64::consts::PI * l * (p[1] + q[1]) / 2.0 } else { l * m.physics.depth }
        })).sum::<f64>();
        let mut slip: std::collections::BTreeMap<usize, Vec<[f64; 2]>> = Default::default();
        for pass in 0..4 {
            for (i, e) in mesh.edges.iter().enumerate() {
                let b = m.boundary(e.boundary).expect("checked above");
                if rank(b) != pass && !(pass == 0 && rank(b) == 9) {
                    continue;
                }
                match &b.kind {
                    BcKind::Outlet { pressure } | BcKind::PressureInlet { pressure } => s.outlets.push((i, *pressure)),
                    BcKind::Symmetry => {
                        // No flow across: the velocity along the inward normal is zero (worked out below).
                        for n in e.n {
                            let nrm = normal[&(e.boundary, n)];
                            let len = nrm[0].hypot(nrm[1]);
                            if len > 0.0 {
                                let v = slip.entry(n as usize).or_default();
                                let u = [nrm[0] / len, nrm[1] / len];
                                if !v.iter().any(|w| (w[0] - u[0]).abs() + (w[1] - u[1]).abs() < 1e-12) {
                                    v.push(u);
                                }
                            }
                        }
                    }
                    BcKind::Periodic { .. } => {}
                    BcKind::Inlet { speed, profile, rate, formula, table } => {
                        let ends = m.shape(e.shape).map(|sh| sh.geom.edge_ends(e.edge as usize));
                        let mean = match rate {
                            Some(q) => q / area(b).max(1e-300),
                            None => *speed,
                        };
                        for n in e.n {
                            let x = mesh.nodes[n as usize];
                            let nrm = normal[&(e.boundary, n)];
                            let len = nrm[0].hypot(nrm[1]).max(1e-300);
                            // Where the node is along its edge, 0 to 1.
                            let at = ends.map(|(p, q)| {
                                let l2 = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).max(1e-300);
                                (((x[0] - p[0]) * (q[0] - p[0]) + (x[1] - p[1]) * (q[1] - p[1])) / l2).clamp(0.0, 1.0)
                            });
                            // In a round pipe, an inlet from the axis to the wall: u = 2U (1 − (r/R)²).
                            let pipe = axi && ends.is_some_and(|(p, q)| p[1].abs() < 1e-12 * (1.0 + q[1].abs()) || q[1].abs() < 1e-12 * (1.0 + p[1].abs()));
                            let v = match (profile, at) {
                                (Profile::Parabolic | Profile::Duct, Some(_)) if pipe => {
                                    let rr = ends.map(|(p, q)| p[1].abs().max(q[1].abs())).unwrap_or(1.0).max(1e-300);
                                    mean * 2.0 * (1.0 - (x[1] / rr).powi(2)).max(0.0)
                                }
                                (Profile::Parabolic | Profile::Duct, Some(t)) => mean * 6.0 * t * (1.0 - t),
                                (Profile::Formula, Some(t)) => flow_core::params::eval_at(formula, &m.params, t, x, time).map_err(|e| format!("The formula of {} cannot be used: {e}", b.name))?,
                                (Profile::Table, Some(t)) => table_at(table, t),
                                _ => mean,
                            };
                            s.vel[2 * n as usize] = Some(v * nrm[0] / len);
                            s.vel[2 * n as usize + 1] = Some(v * nrm[1] / len);
                        }
                    }
                    BcKind::Wall { u } => {
                        for n in e.n {
                            s.vel[2 * n as usize] = Some(u[0]);
                            s.vel[2 * n as usize + 1] = Some(u[1]);
                        }
                    }
                }
            }
        }
        // Slip: one component follows the other so the normal one is zero; where two edges at an
        // angle meet, both are zero.
        for (n, nrms) in slip {
            if s.vel[2 * n].is_some() || s.vel[2 * n + 1].is_some() {
                continue;
            }
            let u = nrms[0];
            if nrms.iter().any(|w| (u[0] * w[1] - u[1] * w[0]).abs() > 0.05) {
                s.vel[2 * n] = Some(0.0);
                s.vel[2 * n + 1] = Some(0.0);
            } else if u[0].abs() < 1e-9 {
                s.vel[2 * n + 1] = Some(0.0);
            } else if u[1].abs() < 1e-9 {
                s.vel[2 * n] = Some(0.0);
            } else if u[0].abs() >= u[1].abs() {
                s.ties.push(Tie { dof: 2 * n, masters: vec![(2 * n + 1, -u[1] / u[0])], driven: 0.0, constant: 0.0 });
            } else {
                s.ties.push(Tie { dof: 2 * n + 1, masters: vec![(2 * n, -u[0] / u[1])], driven: 0.0, constant: 0.0 });
            }
        }
        if s.heat {
            for (i, e) in mesh.edges.iter().enumerate() {
                match m.boundary(e.boundary).expect("checked above").heat {
                    HeatBc::Flux { q } => if q != 0.0 { s.fluxes.push((i, q)) },
                    HeatBc::Temperature { t } => for n in e.n { s.temp[n as usize] = Some(t) },
                    HeatBc::Insulated | HeatBc::Convective { .. } => {}
                }
            }
            let convective = mesh.edges.iter().any(|e| matches!(m.boundary(e.boundary).map(|b| &b.heat), Some(HeatBc::Convective { .. })));
            if s.temp.iter().all(|t| t.is_none()) && !convective {
                return Err("Heat is on but no boundary has a temperature, so the temperature level is not set.".into());
            }
        }
        if s.heat {
            for (i, e) in mesh.edges.iter().enumerate() {
                if let HeatBc::Convective { h, t_inf } = m.boundary(e.boundary).expect("checked above").heat {
                    s.convect.push((i, h, t_inf));
                }
            }
        }
        periodic(m, mesh, &mut s)?;
        solids(m, mesh, &mut s);
        if s.outlets.is_empty() {
            // A closed region: the pressure has no level of its own. Hold it at a corner node
            // that follows nothing else (and lies in the fluid).
            let nn = mesh.nodes.len();
            let tied: std::collections::HashSet<usize> = s.ties.iter().map(|t| t.dof).collect();
            s.pin = (0..mesh.nv).find(|c| !tied.contains(&(2 * nn + c)) && !s.pfix.get(*c).copied().unwrap_or(false));
        }
        Ok(s)
    }
}

/// Each outlet edge of `s` and the element it bounds (for the eddy viscosity's outlet term).
pub fn outlet_elements(mesh: &Mesh, s: &Setup) -> Vec<(usize, usize)> {
    let mut owner: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
    for (k, t) in mesh.tris.iter().enumerate() {
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            owner.insert((a.min(b), a.max(b)), k);
        }
    }
    s.outlets.iter().filter_map(|&(i, _)| {
        let e = &mesh.edges[i];
        owner.get(&(e.n[0].min(e.n[2]), e.n[0].max(e.n[2]))).map(|k| (i, *k))
    }).collect()
}

/// Solid parts: their elements' materials; every node of a solid element held still; the corner
/// pressures no fluid element reaches taken out of the unknowns.
pub fn solids(m: &Model, mesh: &Mesh, s: &mut Setup) {
    if !mesh.has_solid() {
        return;
    }
    s.solid = mesh.solid.iter().map(|id| if *id == 0 { None } else { m.shape(*id).and_then(|sh| sh.solid.as_ref()).map(|x| [x.k, x.rho, x.cp]) }).collect();
    let mut wet = vec![false; mesh.nv];
    for (t, part) in mesh.tris.iter().zip(&s.solid) {
        match part {
            None => for k in 0..3 { wet[t[k] as usize] = true; },
            Some(_) => for n in t {
                s.vel[2 * *n as usize] = Some(0.0);
                s.vel[2 * *n as usize + 1] = Some(0.0);
            },
        }
    }
    // Ties do not apply to nodes held still.
    s.ties.retain(|t| t.dof >= 2 * mesh.nodes.len() || s.vel[t.dof].is_none());
    s.pfix = wet.iter().map(|w| !w).collect();
}

/// A speed from an inlet's table at `t` (0 to 1 along the edge), straight between its rows.
pub(crate) fn table_at(table: &[[f64; 2]], t: f64) -> f64 {
    match table.iter().position(|r| r[0] >= t) {
        None => table.last().map(|r| r[1]).unwrap_or(0.0),
        Some(0) => table[0][1],
        Some(k) => {
            let (a, b) = (table[k - 1], table[k]);
            a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]).max(1e-300)
        }
    }
}

/// Periodic pairs: every node of the edge that repeats follows the matching place on its
/// partner, through the partner element's own shape functions, so the meshes of the two edges
/// need not match. The velocity and temperature are the same there; the pressure is lower by
/// the pressure drop.
fn periodic(m: &Model, mesh: &Mesh, s: &mut Setup) -> Result<(), String> {
    let nn = mesh.nodes.len();
    let nv = mesh.nv;
    let edges_of = |b: u32| -> Vec<usize> { mesh.edges.iter().enumerate().filter(|(_, e)| e.boundary == b).map(|(i, _)| i).collect() };
    // Centre of a boundary's edges (length-weighted) and its length.
    let centre = |es: &[usize]| -> ([f64; 2], f64) {
        let (mut c, mut l) = ([0.0; 2], 0.0);
        for &i in es {
            let e = &mesh.edges[i];
            let (a, b) = (mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[2] as usize]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            c[0] += (a[0] + b[0]) / 2.0 * len;
            c[1] += (a[1] + b[1]) / 2.0 * len;
            l += len;
        }
        ([c[0] / l.max(1e-300), c[1] / l.max(1e-300)], l)
    };
    let mut tied: std::collections::HashSet<usize> = s.ties.iter().map(|t| t.dof).collect();
    let (vel, temp, heat) = (s.vel.clone(), s.temp.clone(), s.heat);
    let mut new: Vec<Tie> = vec![];
    for b in &m.boundaries {
        let BcKind::Periodic { partner, pressure_drop } = b.kind else { continue };
        let Some(pb) = m.boundary(partner) else { return Err(format!("{} repeats a boundary that no longer exists.", b.name)) };
        if !matches!(pb.kind, BcKind::Periodic { partner: back, .. } if back == b.id) {
            return Err(format!("{} and {} must both be periodic, each naming the other.", b.name, pb.name));
        }
        // The boundary with the larger id follows the other.
        if b.id < partner {
            continue;
        }
        let (mine, theirs) = (edges_of(b.id), edges_of(partner));
        if mine.is_empty() || theirs.is_empty() {
            continue;
        }
        let ((c1, l1), (c0, l0)) = (centre(&mine), centre(&theirs));
        if (l1 - l0).abs() > 1e-6 * l0.max(l1) {
            return Err(format!("{} and {} must be the same length to repeat each other.", b.name, pb.name));
        }
        let shift = [c0[0] - c1[0], c0[1] - c1[1]];
        if pressure_drop != 0.0 {
            s.jumps.extend(mine.iter().map(|&i| (i, -pressure_drop)));
        }
        let tol = 1e-6 * l0;
        let mut done = std::collections::HashSet::new();
        for &i in &mine {
            for n in mesh.edges[i].n {
                let n = n as usize;
                if !done.insert(n) {
                    continue;
                }
                let x = mesh.nodes[n];
                let y = [x[0] + shift[0], x[1] + shift[1]];
                // The partner's edge through y, and where along it.
                let found = theirs.iter().find_map(|&k| {
                    let e = &mesh.edges[k];
                    let (a, z) = (mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[2] as usize]);
                    let d = [z[0] - a[0], z[1] - a[1]];
                    let l2 = d[0] * d[0] + d[1] * d[1];
                    let t = ((y[0] - a[0]) * d[0] + (y[1] - a[1]) * d[1]) / l2;
                    let off = ((y[0] - a[0]) * d[1] - (y[1] - a[1]) * d[0]).abs() / l2.sqrt();
                    ((-1e-9..=1.0 + 1e-9).contains(&t) && off < tol).then_some((e.n, t.clamp(0.0, 1.0)))
                });
                let Some((en, t)) = found else {
                    return Err(format!("{} and {} must be straight and parallel, one a shifted copy of the other, to repeat each other.", b.name, pb.name));
                };
                if en.contains(&(n as u32)) {
                    continue;
                }
                // The quadratic edge's shape functions at t (ends, then middle: nodes 0, 1, 2).
                let quad = [(1.0 - t) * (1.0 - 2.0 * t), 4.0 * t * (1.0 - t), t * (2.0 * t - 1.0)];
                s.repeats.push((n, en.iter().zip(quad).filter(|(_, w)| w.abs() > 1e-14).map(|(m, w)| (*m as usize, w)).collect()));
                let mut add = |dof: usize, masters: Vec<(usize, f64)>, fixed: &dyn Fn(usize) -> Option<f64>, scaled: bool, extra: f64| -> Result<(), String> {
                    if tied.contains(&dof) {
                        return Ok(());
                    }
                    let mut tie = Tie { dof, masters: vec![], driven: extra, constant: 0.0 };
                    for (md, c) in masters {
                        if tied.contains(&md) {
                            return Err(format!("{} meets another repeating or slip edge at a corner where the two cannot both hold; make the corner a wall.", b.name));
                        }
                        match fixed(md) {
                            Some(v) if scaled => tie.driven += c * v,
                            Some(v) => tie.constant += c * v,
                            None => tie.masters.push((md, c)),
                        }
                    }
                    tied.insert(dof);
                    new.push(tie);
                    Ok(())
                };
                for c in 0..2 {
                    if vel[2 * n + c].is_some() {
                        continue;
                    }
                    add(2 * n + c, en.iter().zip(quad).map(|(m, w)| (2 * *m as usize + c, w)).collect(), &|d| vel[d], true, 0.0)?;
                }
                if n < nv {
                    let (a, z) = (en[0] as usize, en[2] as usize);
                    add(2 * nn + n, vec![(2 * nn + a, 1.0 - t), (2 * nn + z, t)], &|_| None, true, -pressure_drop)?;
                }
                if heat && temp[n].is_none() {
                    add(2 * nn + nv + n, en.iter().zip(quad).map(|(m, w)| (2 * nn + nv + *m as usize, w)).collect(), &|d| temp[d - 2 * nn - nv], false, 0.0)?;
                }
            }
        }
    }
    s.ties.extend(new);
    Ok(())
}
