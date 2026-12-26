//! Verification of streamline-upwind/Petrov–Galerkin stabilisation (0.2.2): a temperature
//! carried by a uniform flow against conduction, with an exact answer and a thin layer at the
//! outflow, on meshes too coarse for the plain Galerkin method; and exact solutions that the
//! stabilisation must leave exact.

use crate::cases::{failed, l2_errors, order_rows, row};
use std::f64::consts::PI;
use crate::report::Check;
use flow_core::model::*;
use flow_mesh::Mesh;
use flow_core::examples;
use flow_solve::{solve, Setup, SparseLu};

/// Heat carried at speed 1 along a strip 0 ≤ x ≤ 1 with conduction 1/Pe: T(0) = 0, T(1) = 1, the
/// sides insulated. Exact: T = (e^{Pe (x − 1)} − e^{−Pe}) / (1 − e^{−Pe}). Returns the nodes'
/// x and T.
pub(crate) fn carried(pe: f64, nx: usize, supg: bool) -> Result<Vec<(f64, f64)>, String> {
    carried_in(pe, nx, supg, 1.0, 1.0)
}

/// The same with density `rho` and heat capacity `cp` (the conduction scaled to keep Pe).
fn carried_in(pe: f64, nx: usize, supg: bool, rho: f64, cp: f64) -> Result<Vec<(f64, f64)>, String> {
    let mesh = Mesh::grid(0.0, 0.0, 1.0, 0.1, nx, 1, [1, 2, 3, 4]);
    let mut s = Setup::new(&mesh, rho, rho);
    s.heat = true;
    s.cp = cp;
    s.k = rho * cp / pe;
    s.supg = supg;
    s.enclose(&mesh, |_| [1.0, 0.0]);
    for e in &mesh.edges {
        if e.edge == 3 || e.edge == 1 {
            for n in e.n {
                s.temp[n as usize] = Some(if e.edge == 1 { 1.0 } else { 0.0 });
            }
        }
    }
    let opt = SolverSettings { tol: 1e-12, ..Default::default() };
    let r = solve(&mesh, &s, &opt, None, &mut SparseLu::default(), &mut |_| true)?;
    if !r.converged { return Err(r.message); }
    Ok(mesh.nodes.iter().zip(&r.state.t).map(|(x, t)| (x[0], *t)).collect())
}

pub(crate) fn exact(pe: f64, x: f64) -> f64 {
    ((pe * (x - 1.0)).exp() - (-pe).exp()) / (1.0 - (-pe).exp())
}

pub fn convection_layer() -> Vec<Check> {
    let case = "Heat carried by a flow, Péclet 1000";
    let src = "exact (T = (e^{Pe (x − 1)} − e^{−Pe}) / (1 − e^{−Pe}))";
    let (pe, nx) = (1000.0, 20);
    let (plain, stab) = match (carried(pe, nx, false), carried(pe, nx, true)) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => return failed(2, case, e) };
    let swing = |v: &[(f64, f64)]| v.iter().fold(0.0f64, |m, (_, t)| m.max(-t).max(t - 1.0));
    let water = match carried_in(pe, nx, true, 998.0, 4182.0) { Ok(a) => a, Err(e) => return failed(2, case, e) };
    let same = water.iter().zip(&stab).fold(0.0f64, |m, (a, b)| m.max((a.1 - b.1).abs()));
    let away = |v: &[(f64, f64)]| v.iter().filter(|(x, _)| *x <= 0.75 + 1e-9).fold(0.0f64, |m, (x, t)| m.max((t - exact(pe, *x)).abs()));
    vec![
        row(2, case, "With stabilisation: largest overshoot (below 0 or above 1)", 0.0, swing(&stab), 0.05, true, src, "exact", &format!("Twenty elements along the flow, each fifty times longer than the conduction layer at the outlet is thick. Without stabilisation the temperature swings by {:.2} instead, all along the strip.", swing(&plain))),
        row(2, case, "With stabilisation: the same answer with water's density and heat capacity (Péclet number unchanged)", 0.0, same, 1e-9, true, "exact (the answer depends on the Péclet number alone)", "exact", "A guard on the stabilisation's units: it must scale with the equations."),
        row(2, case, "With stabilisation: largest error five elements or more upstream of the outlet layer (x ≤ 0.75)", 0.0, away(&stab), 2e-3, true, src, "exact", &format!("Without stabilisation: {:.2}. With it, small swings remain in the last few elements before the layer and die away upstream, by about three times per element: quadratic elements are not exact at the nodes under this stabilisation, as linear ones are in one dimension.", away(&plain))),
    ]
}

/// Exact solutions stay exact with the stabilisation on: its terms vanish where the equations hold.
pub fn stabilised_exact() -> Vec<Check> {
    let case = "Exact solutions with stabilisation";
    let mut rows = vec![];
    // Plane Poiseuille flow through the Channel example (Re 500).
    let mut m = examples::channel();
    m.solver = SolverSettings { tol: 1e-12, supg: true, ..Default::default() };
    match crate::run::solve_model(&m) {
        Ok(r) => {
            let (h, um) = (0.01, 0.05);
            let err = r.mesh.nodes.iter().zip(&r.solved.state.u).map(|(x, u)| (u[0] - 6.0 * um * (x[1] / h) * (1.0 - x[1] / h)).abs().max(u[1].abs())).fold(0.0, f64::max) / um;
            rows.push(row(1, case, "Plane Poiseuille flow: largest error of the velocity, over the mean speed", 0.0, err, 1e-8, true, "exact (u = 6 U (y/H)(1 − y/H))", "exact", "The Channel example (Re 500) with stabilisation on: the strong residual is zero for the exact parabola and linear pressure, so the added terms vanish."));
        }
        Err(e) => rows.extend(failed(1, case, e)),
    }
    // Kovasznay flow (Re 40): the order of accuracy is kept.
    let re = 40.0f64;
    let lam = re / 2.0 - (re * re / 4.0 + 4.0 * PI * PI).sqrt();
    let u = move |x: [f64; 2]| [1.0 - (lam * x[0]).exp() * (2.0 * PI * x[1]).cos(), lam / (2.0 * PI) * (lam * x[0]).exp() * (2.0 * PI * x[1]).sin()];
    let p = move |x: [f64; 2]| 0.5 * (1.0 - (2.0 * lam * x[0]).exp());
    let mut errors = vec![];
    for n in [8usize, 16, 32] {
        let mesh = Mesh::grid(-0.5, -0.5, 1.0, 1.5, 3 * n, 4 * n, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, 1.0, 1.0 / re);
        s.supg = true;
        s.enclose(&mesh, u);
        match solve(&mesh, &s, &SolverSettings { tol: 1e-12, max_iter: 60, ..Default::default() }, None, &mut SparseLu::default(), &mut |_| true) {
            Ok(r) if r.converged => errors.push((0.5 / n as f64, l2_errors(&mesh, &r.state, &u, &p, None))),
            Ok(r) => return failed(2, case, r.message),
            Err(e) => return failed(2, case, e),
        }
    }
    rows.extend(order_rows("Kovasznay flow, Re 40, with stabilisation", ["velocity (L2 norm)", "pressure (L2 norm)", ""], &errors, [3.0, 2.0, 0.0], "Exact solution of Kovasznay (1948), eqs. (9b), (11b), (11c); formal orders 3 and 2", "The stabilisation is consistent: it keeps the formal orders of the quadratic and linear elements."));
    rows
}
