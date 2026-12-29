//! The verification cases. Each returns rows of the report; `run` gathers them. Reference values
//! are keyed in from the cited papers; `confirmed` says how each was checked.

use crate::gci::gci;
use crate::report::Check;
use crate::run::{refined, solve_model, Run};
use flow_core::examples;
use flow_core::model::*;
use flow_mesh::Mesh;
use flow_post::values::sample;
use flow_solve::fe::{geo, QP};
use flow_solve::{solve, Setup, SparseLu, State};
use std::f64::consts::PI;
use std::sync::Arc;

pub(crate) const SECONDARY: &str = "secondary sources";
/// Checked against the original paper (the source names the table or figure).
pub(crate) const ORIGINAL: &str = "original paper";

#[allow(clippy::too_many_arguments)]
pub(crate) fn row(tier: u8, case: &str, quantity: &str, reference: f64, result: f64, tolerance: f64, absolute: bool, source: &str, confirmed: &str, note: &str) -> Check {
    let error = if absolute { (result - reference).abs() } else { (result - reference).abs() / reference.abs().max(1e-300) };
    Check { tier, case: case.into(), quantity: quantity.into(), reference, result, error, tolerance, absolute, pass: error.is_finite() && error <= tolerance, source: source.into(), confirmed: confirmed.into(), note: note.into(), steps: vec![] }
}
pub(crate) fn failed(tier: u8, case: &str, why: String) -> Vec<Check> {
    vec![Check { tier, case: case.into(), quantity: "The case ran".into(), reference: 1.0, result: 0.0, error: 1.0, tolerance: 0.0, absolute: true, pass: false, source: String::new(), confirmed: String::new(), note: why, steps: vec![] }]
}
fn tight() -> SolverSettings {
    SolverSettings { tol: 1e-12, max_iter: 60, ..Default::default() }
}

/// L2 norms of the errors of velocity, pressure (after removing the difference of the means,
/// since a closed flow fixes pressure only up to a constant) and temperature.
pub(crate) fn l2_errors(mesh: &Mesh, s: &State, u: &dyn Fn([f64; 2]) -> [f64; 2], p: &dyn Fn([f64; 2]) -> f64, t: Option<&dyn Fn([f64; 2]) -> f64>) -> [f64; 3] {
    let (mut eu, mut et, mut area, mut dp_mean, mut pts) = (0.0, 0.0, 0.0, 0.0, vec![]);
    for tri in &mesh.tris {
        let xy = tri.map(|n| mesh.nodes[n as usize]);
        for q in QP {
            let g = geo(&xy, q.0, q.1);
            let w = g.det * q.2;
            let (mut uh, mut ph, mut th) = ([0.0; 2], 0.0, 0.0);
            for a in 0..6 {
                uh[0] += g.n[a] * s.u[tri[a] as usize][0];
                uh[1] += g.n[a] * s.u[tri[a] as usize][1];
                if !s.t.is_empty() { th += g.n[a] * s.t[tri[a] as usize]; }
            }
            for b in 0..3 { ph += g.l[b] * s.p[tri[b] as usize]; }
            let ue = u(g.x);
            eu += w * ((uh[0] - ue[0]).powi(2) + (uh[1] - ue[1]).powi(2));
            if let Some(t) = t { et += w * (th - t(g.x)).powi(2); }
            let d = ph - p(g.x);
            dp_mean += w * d;
            area += w;
            pts.push((w, d));
        }
    }
    let mean = dp_mean / area;
    let ep: f64 = pts.iter().map(|(w, d)| w * (d - mean).powi(2)).sum();
    [eu.sqrt(), ep.sqrt(), et.sqrt()]
}

// ------------------------------------------------------------------ tier 1: exact solutions

/// Couette flow: one plate slides over another; the velocity is a straight line. In the
/// element's space, so the answer is exact to round-off at any Reynolds number.
pub fn couette() -> Vec<Check> {
    let mesh = Mesh::grid(0.0, 0.0, 2.0, 1.0, 8, 4, [1, 2, 3, 4]);
    let mut s = Setup::new(&mesh, 1.0, 0.01);
    s.enclose(&mesh, |x| [x[1], 0.0]);
    let r = match solve(&mesh, &s, &tight(), None, &mut SparseLu::default(), &mut |_| true) {
        Ok(r) if r.converged => r,
        Ok(r) => return failed(1, "Couette flow", r.message),
        Err(e) => return failed(1, "Couette flow", e),
    };
    let err = mesh.nodes.iter().zip(&r.state.u).map(|(x, u)| (u[0] - x[1]).abs().max(u[1].abs())).fold(0.0, f64::max);
    let dp = r.state.p.iter().fold(0.0f64, |m, p| m.max(p.abs()));
    vec![
        row(1, "Couette flow", "Largest error of the velocity, over the plate speed", 0.0, err, 1e-8, true, "exact (u = U y / H)", "exact", "Re 100 on the gap; a regular mesh of 64 elements."),
        row(1, "Couette flow", "Largest pressure (it should be uniform), over ρU²", 0.0, dp, 1e-8, true, "exact (p = constant)", "exact", ""),
    ]
}

/// Plane Poiseuille flow through the Channel example: parabolic inlet, pressure outlet, automatic
/// mesh. The parabola and the linear pressure are in the element's space.
pub fn poiseuille() -> Vec<Check> {
    let mut m = examples::channel();
    m.solver = tight();
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, "Plane Poiseuille flow", e) };
    let (h, l, um) = (0.01, 0.1, 0.05);
    let err = r.mesh.nodes.iter().zip(&r.solved.state.u).map(|(x, u)| (u[0] - 6.0 * um * (x[1] / h) * (1.0 - x[1] / h)).abs().max(u[1].abs())).fold(0.0, f64::max) / um;
    let v = r.values();
    let dp = 12.0 * m.fluid.mu * um * l / (h * h);
    let (net, inflow) = v.balance();
    let src = "exact (u = 6 U (y/H)(1 − y/H), Δp = 12 μ U L / H²)";
    vec![
        row(1, "Plane Poiseuille flow", "Largest error of the velocity, over the mean speed", 0.0, err, 1e-8, true, src, "exact", "The Channel example: water, Re 500, automatic mesh, fully developed inlet, pressure outlet."),
        row(1, "Plane Poiseuille flow", "Pressure drop inlet to outlet (Pa)", dp, v.mean_pressure(2) - v.mean_pressure(3), 1e-8, false, src, "exact", ""),
        row(1, "Plane Poiseuille flow", "Friction force on the plates (N per metre depth)", dp * h, v.drag_lift(4)[0], 1e-8, false, "exact (it balances the pressure drop: Δp H)", "exact", "From the reactions at the wall nodes."),
        row(1, "Plane Poiseuille flow", "Net flow through all boundaries, over the flow in", 0.0, (net / inflow).abs(), 1e-10, true, "exact (mass is conserved)", "exact", ""),
    ]
}

/// A sweep (0.1.8): the Channel example with its inlet speed as a parameter U, run at five
/// speeds. Each point's model is built by the app's parameter code (`flow_core::params`); the
/// pressure drop must be 12 μ U L / H² at every point.
pub fn sweep() -> Vec<Check> {
    use flow_core::params::{with_value, Param, Use};
    let case = "Plane Poiseuille flow, swept";
    let mut m = examples::channel();
    m.solver = tight();
    m.params = vec![Param { name: "U".into(), value: 0.05, kind: "speed".into(), note: String::new() }];
    m.uses = vec![Use { target: "bc:2.speed".into(), expr: "U".into() }];
    let (h, l) = (0.01, 0.1);
    let speeds = [0.01, 0.02, 0.03, 0.04, 0.05];
    let mut worst = 0.0f64;
    for u in speeds {
        let mu = match with_value(&m, "U", u).and_then(|x| solve_model(&x)) { Ok(r) => r, Err(e) => return failed(1, case, format!("At U = {u} m/s: {e}")) };
        let v = mu.values();
        let dp = 12.0 * m.fluid.mu * u * l / (h * h);
        worst = worst.max(((v.mean_pressure(2) - v.mean_pressure(3)) - dp).abs() / dp);
    }
    vec![row(1, case, "Largest error of the pressure drop over the sweep (U = 0.01 to 0.05 m/s), relative", 0.0, worst, 1e-8, true, "exact (Δp = 12 μ U L / H² at every speed)", "exact", "Five points of a parameter sweep; each model built from the parameter U by the app's own parameter code.")]
}

/// Pure conduction between a warm and a cool wall, the fluid at rest: the temperature is a
/// straight line and the Nusselt number is exactly 1.
pub fn conduction() -> Vec<Check> {
    let mut m = examples::heated_cavity(1e4);
    m.physics.buoyancy = false;
    m.solver = tight();
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, "Conduction between two walls", e) };
    let t0 = m.physics.t_ref;
    let err = r.mesh.nodes.iter().zip(&r.solved.state.t).map(|(x, t)| (t - (t0 + 0.5 - x[0])).abs()).fold(0.0, f64::max);
    vec![
        row(1, "Conduction between two walls", "Largest error of the temperature, over the temperature difference", 0.0, err, 1e-8, true, "exact (T falls in a straight line)", "exact", "The Heated cavity example with buoyancy off."),
        row(1, "Conduction between two walls", "Nusselt number on the warm wall", 1.0, r.values().nusselt(2), 1e-8, false, "exact (Nu = 1 without flow)", "exact", "From the reactions of the energy equation."),
    ]
}

// ------------------------------------------------------------------ tier 2: order of accuracy

/// The observed order of accuracy from errors on meshes each half the size of the last: the
/// order between the two finest, with every mesh's error in the row's steps.
pub(crate) fn order_rows(case: &str, what: [&str; 3], errors: &[(f64, [f64; 3])], formal: [f64; 3], source: &str, note: &str) -> Vec<Check> {
    let n = errors.len();
    (0..3).filter(|k| errors[n - 1].1[*k] > 0.0).map(|k| {
        let order = (errors[n - 2].1[k] / errors[n - 1].1[k]).ln() / (errors[n - 2].0 / errors[n - 1].0).ln();
        let mut c = row(2, case, &format!("Observed order of accuracy: {}", what[k]), formal[k], order, 0.1, true, source, "exact", note);
        c.steps = errors.iter().map(|(h, e)| [*h, e[k]]).collect();
        c
    }).collect()
}

/// A manufactured solution (Salari & Knupp 2000) with flow, heat and buoyancy together:
/// u = π sin πx cos πy, v = −π cos πx sin πy, p = cos πx sin πy, T = T₀ + cos πx cos πy on the
/// unit square, with the body force and heat source that make it satisfy the equations.
pub fn manufactured(grids: &[usize]) -> Vec<Check> {
    let (rho, mu, k, cp, beta, g, t0) = (1.3, 0.05, 0.4, 2.0, 0.6, [0.3, -1.1], 300.0);
    let u = |x: [f64; 2]| [PI * (PI * x[0]).sin() * (PI * x[1]).cos(), -PI * (PI * x[0]).cos() * (PI * x[1]).sin()];
    let p = |x: [f64; 2]| (PI * x[0]).cos() * (PI * x[1]).sin();
    let t = move |x: [f64; 2]| t0 + (PI * x[0]).cos() * (PI * x[1]).cos();
    let force = move |x: [f64; 2]| {
        let (sx, cx, sy, cy) = ((PI * x[0]).sin(), (PI * x[0]).cos(), (PI * x[1]).sin(), (PI * x[1]).cos());
        let ue = [PI * sx * cy, -PI * cx * sy];
        let dt = cx * cy;
        // ρ (u·∇)u − μ ∇²u + ∇p + ρ β (T − T₀) g
        [rho * PI.powi(3) * sx * cx + 2.0 * PI * PI * mu * ue[0] - PI * sx * sy + rho * beta * dt * g[0],
         rho * PI.powi(3) * sy * cy + 2.0 * PI * PI * mu * ue[1] + PI * cx * cy + rho * beta * dt * g[1]]
    };
    let source = move |x: [f64; 2]| {
        let (sx, cx, sy, cy) = ((PI * x[0]).sin(), (PI * x[0]).cos(), (PI * x[1]).sin(), (PI * x[1]).cos());
        // ρ cp u·∇T − k ∇²T
        rho * cp * PI * PI * (cx * cx * sy * sy - sx * sx * cy * cy) + 2.0 * PI * PI * k * cx * cy
    };
    let mut errors = vec![];
    for &n in grids {
        let mesh = Mesh::grid(0.0, 0.0, 1.0, 1.0, n, n, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, rho, mu);
        (s.k, s.cp, s.beta, s.g, s.t_ref, s.heat, s.buoyancy) = (k, cp, beta, g, t0, true, true);
        s.enclose(&mesh, u);
        for e in &mesh.edges {
            for nd in e.n { s.temp[nd as usize] = Some(t(mesh.nodes[nd as usize])); }
        }
        s.force = Some(Arc::new(force));
        s.source = Some(Arc::new(source));
        match solve(&mesh, &s, &tight(), None, &mut SparseLu::default(), &mut |_| true) {
            Ok(r) if r.converged => errors.push((1.0 / n as f64, l2_errors(&mesh, &r.state, &u, &p, Some(&t)))),
            Ok(r) => return failed(2, "Manufactured solution", r.message),
            Err(e) => return failed(2, "Manufactured solution", e),
        }
    }
    order_rows("Manufactured solution: flow, heat and buoyancy", ["velocity (L2 norm)", "pressure (L2 norm)", "temperature (L2 norm)"], &errors, [3.0, 2.0, 3.0],
        "Method of manufactured solutions (Salari & Knupp 2000); formal orders 3, 2, 3", "Regular meshes of the unit square, each half the size of the last; the order is taken from the two finest.")
}

/// Kovasznay's exact solution of the Navier–Stokes equations (1948), the flow behind a row of
/// bars, at Re 40. It is exponential, so no element reproduces it: its error must fall at the
/// formal rate.
pub fn kovasznay(grids: &[usize]) -> Vec<Check> {
    let re = 40.0f64;
    let lam = re / 2.0 - (re * re / 4.0 + 4.0 * PI * PI).sqrt();
    let u = move |x: [f64; 2]| [1.0 - (lam * x[0]).exp() * (2.0 * PI * x[1]).cos(), lam / (2.0 * PI) * (lam * x[0]).exp() * (2.0 * PI * x[1]).sin()];
    let p = move |x: [f64; 2]| 0.5 * (1.0 - (2.0 * lam * x[0]).exp());
    let mut errors = vec![];
    for &n in grids {
        let mesh = Mesh::grid(-0.5, -0.5, 1.0, 1.5, 3 * n, 4 * n, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, 1.0, 1.0 / re);
        s.enclose(&mesh, u);
        match solve(&mesh, &s, &tight(), None, &mut SparseLu::default(), &mut |_| true) {
            Ok(r) if r.converged => errors.push((0.5 / n as f64, l2_errors(&mesh, &r.state, &u, &p, None))),
            Ok(r) => return failed(2, "Kovasznay flow", r.message),
            Err(e) => return failed(2, "Kovasznay flow", e),
        }
    }
    let mut rows = order_rows("Kovasznay flow, Re 40", ["velocity (L2 norm)", "pressure (L2 norm)", ""], &errors, [3.0, 2.0, 0.0], "Exact solution of Kovasznay (1948), eqs. (9b), (11b), (11c) and Fig. 2 (R = 40); formal orders 3 and 2",
        "An exact solution of the full equations. It is exponential, so it is checked by its rate of convergence rather than at round-off.");
    let fine = errors[errors.len() - 1].1[0];
    rows.push(row(1, "Kovasznay flow, Re 40", "Velocity error (L2 norm) on the finest mesh", 0.0, fine, 1e-4, true, "Exact solution of Kovasznay (1948), eqs. (9b), (11b), (11c)", ORIGINAL, "Exact, but not a polynomial: the error is small, not round-off. The velocity is the paper's; the paper eliminates the pressure, which is derived here from the momentum equations, as later papers do."));
    rows
}

// ------------------------------------------------------------------ tier 3: benchmarks

/// A quantity on three meshes, fine to coarse, as a benchmark row. The error must be within
/// twice the Grid Convergence Index of the fine mesh (Celik et al. 2008), or within the
/// reference's own stated accuracy when that is larger. When the three values do not fall
/// steadily the order cannot be established, and the band is three times the largest change
/// between meshes (the safety factor recommended when the order is unknown).
#[allow(clippy::too_many_arguments)]
fn benchmark(case: &str, quantity: &str, reference: f64, ref_accuracy: f64, formal: f64, h: [f64; 3], phi: [f64; 3], source: &str, confirmed: &str, extra: &str) -> Check {
    let g = gci(h, phi, formal);
    let band = if g.oscillating { 3.0 * (phi[1] - phi[0]).abs().max((phi[2] - phi[1]).abs()) / phi[0].abs().max(1e-300) } else { g.gci };
    let tol = (2.0 * band).max(ref_accuracy);
    let how = if g.oscillating {
        format!("The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: {:.2e}.", band)
    } else {
        format!("Grid Convergence Index of the fine mesh {:.2e} (apparent order {:.2}, extrapolated value {}).", band, g.order, flow_core::units::num(g.extrapolated, 7))
    };
    let which = if 2.0 * band >= ref_accuracy { "Tolerance: twice that band.".to_string() } else { format!("Tolerance: the reference's own accuracy ({:.1}%), which is wider than twice that band.", ref_accuracy * 100.0) };
    let mut c = row(3, case, quantity, reference, phi[0], tol, false, source, confirmed, &format!("{how} {which} {extra}"));
    c.steps = (0..3).rev().map(|i| [h[i], phi[i]]).collect();
    c
}

/// Solve a model on three meshes (sizes ÷ factors, coarse to fine given); returns fine to coarse.
fn three(m: &Model, factors: [f64; 3]) -> Result<[Run; 3], String> {
    let mut runs = vec![];
    for f in factors.iter().rev() {
        let mut mm = refined(m, *f);
        mm.solver.tol = 1e-10;
        runs.push(solve_model(&mm)?);
    }
    runs.try_into().map_err(|_| "three meshes".to_string())
}

/// Schäfer & Turek (1996), case 2D-1: steady flow past a cylinder at Re 20.
pub fn cylinder() -> Vec<Check> {
    let case = "Cylinder in a channel, Re 20";
    let runs = match three(&examples::cylinder(), [0.525, 0.7875, 1.18125]) { Ok(r) => r, Err(e) => return failed(3, case, e) };
    let h = [runs[0].h(), runs[1].h(), runs[2].h()];
    let get = |f: &dyn Fn(&Run) -> f64| [f(&runs[0]), f(&runs[1]), f(&runs[2])];
    let src = "Nabh (1998), p. 74, as quoted by John & Matthies (2001), §5.1 (case 2D-1 of Schäfer & Turek 1996); the lift is Nabh's, John & Matthies' own extrapolation being 0.010618937712";
    let (net, inflow) = runs[0].values().balance();
    // The end of the recirculation behind the cylinder: where the flow on the centre line turns forward again.
    let la = |r: &Run| {
        let l = r.locator();
        let u = |x: f64| sample(&r.mesh, &r.solved.state, &l, [x, 0.2]).u;
        let (mut prev, mut xr) = (u(0.2501), 0.25);
        for k in 1..=2000 {
            let (a, b) = (0.25 + 0.0001 + 0.2 * (k - 1) as f64 / 2000.0, 0.25 + 0.0001 + 0.2 * k as f64 / 2000.0);
            let ub = u(b);
            if prev < 0.0 && ub >= 0.0 { xr = a + (b - a) * (-prev) / (ub - prev); }
            prev = ub;
        }
        xr - 0.25
    };
    let (cd, cl) = (runs[0].values().drag_lift(6)[0] * 500.0, runs[0].values().drag_lift(6)[1] * 500.0);
    let dp = { let r = &runs[0]; let l = r.locator(); sample(&r.mesh, &r.solved.state, &l, [0.15, 0.2]).pressure - sample(&r.mesh, &r.solved.state, &l, [0.25, 0.2]).pressure };
    let paper = "Schäfer & Turek (1996), Table 3: the interval the authors estimated from all the groups' results";
    let within = |q: &str, lo: f64, hi: f64, v: f64| row(3, case, &format!("{q}, within the paper's interval"), 0.5 * (lo + hi), v, 0.5 * (hi - lo), true, paper, ORIGINAL, &format!("Interval {lo} to {hi}; on the fine mesh."));
    vec![
        within("Drag coefficient", 5.57, 5.59, cd),
        within("Lift coefficient", 0.0104, 0.0110, cl),
        within("Length of the recirculation behind the cylinder (m)", 0.0842, 0.0852, la(&runs[0])),
        within("Pressure difference, front to back (Pa)", 0.1172, 0.1176, dp),
        benchmark(case, "Drag coefficient", 5.57953523384, 0.0, 3.0, h, get(&|r| r.values().drag_lift(6)[0] * 500.0), src, SECONDARY, "Coefficient = 2 F / (ρ U² D) with the mean inlet speed. The case's definitions were checked against the original paper; this ten-digit value comes from the authors' later reference computation, published on the benchmark's results pages, and lies inside the paper's interval."),
        benchmark(case, "Lift coefficient", 0.010618948146, 0.0, 3.0, h, get(&|r| r.values().drag_lift(6)[1] * 500.0), src, SECONDARY, ""),
        benchmark(case, "Pressure difference, front to back of the cylinder (Pa)", 0.11752016697, 0.0, 2.0, h, get(&|r| { let l = r.locator(); sample(&r.mesh, &r.solved.state, &l, [0.15, 0.2]).pressure - sample(&r.mesh, &r.solved.state, &l, [0.25, 0.2]).pressure }), src, SECONDARY, ""),
        row(3, case, "Net flow through all boundaries, over the flow in", 0.0, (net / inflow).abs(), 1e-10, true, "exact (mass is conserved)", "exact", "On the fine mesh."),
    ]
}

/// Botella & Peyret (1998): the lid-driven cavity at Re 1000, by a spectral method.
pub fn cavity() -> Vec<Check> {
    let case = "Lid-driven cavity, Re 1000";
    let runs = match three(&examples::cavity(1000.0), [0.6, 0.9, 1.35]) { Ok(r) => r, Err(e) => return failed(3, case, e) };
    let h = [runs[0].h(), runs[1].h(), runs[2].h()];
    let psi: Vec<Vec<f64>> = match runs.iter().map(|r| flow_post::stream_function(&r.mesh, &r.solved.state, &mut SparseLu::default())).collect() { Ok(p) => p, Err(e) => return failed(3, case, e) };
    let ext: Vec<(f64, [f64; 2])> = (0..3).map(|i| flow_post::fields::extremum(&runs[i].mesh, &psi[i], true)).collect();
    let src = |t: u32| format!("Botella & Peyret (1998), spectral solution N = 160, Table {t}");
    let at = |x: f64, y: f64, c: usize| -> [f64; 3] { [0, 1, 2].map(|i| { let s = sample(&runs[i].mesh, &runs[i].solved.state, &runs[i].locator(), [x, y]); [s.u, s.v][c] }) };
    let lid = "Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign.";
    let mut rows = vec![
        benchmark(case, "Stream function at the centre of the main eddy", -0.1189366, 0.0, 3.0, h, [ext[0].0, ext[1].0, ext[2].0], &src(6), ORIGINAL, &format!("{lid} Their table gives +0.1189366 at x = 0.4692.")),
        row(3, case, "Main eddy centre, x", 0.5308, ext[0].1[0], 0.002, true, &src(6), ORIGINAL, "Their x = 0.4692, mirrored. Position on the fine mesh; tolerance 0.002 of the side (the reference gives four figures; the stream function is flat near its minimum)."),
        row(3, case, "Main eddy centre, y", 0.5652, ext[0].1[1], 0.002, true, &src(6), ORIGINAL, ""),
    ];
    // Velocity on the centre lines, from their Tables 9 and 10 (mirrored as above).
    for (y, u) in [(0.9531, 0.4723329), (0.5, -0.0620561), (0.1719, -0.3885691)] {
        rows.push(benchmark(case, &format!("u on the vertical centre line at y = {y}"), u, 0.0, 3.0, h, at(0.5, y, 0), &src(9), ORIGINAL, lid));
    }
    for (x, v) in [(0.9063, -0.5264392), (0.5, 0.0257995), (0.1563, 0.3769189)] {
        rows.push(benchmark(case, &format!("v on the horizontal centre line at x = {x}"), v, 0.0, 3.0, h, at(x, 0.5, 1), &src(10), ORIGINAL, &format!("{lid} Their x = {:.4}.", 1.0 - x)));
    }
    rows
}

/// The largest value of a velocity component along a line, and where: sampled finely, then refined
/// by a parabola through the best sample and its neighbours.
fn line_max(r: &Run, a: [f64; 2], b: [f64; 2], comp: usize) -> (f64, f64) {
    let loc = r.locator();
    let n = 2000;
    let val = |t: f64| { let s = sample(&r.mesh, &r.solved.state, &loc, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]); let v = [s.u, s.v][comp]; if v.is_finite() { v } else { f64::NEG_INFINITY } };
    let (k, _) = (1..n).map(|k| (k, val(k as f64 / n as f64))).fold((0, f64::NEG_INFINITY), |m, x| if x.1 > m.1 { x } else { m });
    let (t0, t1, t2) = ((k - 1) as f64 / n as f64, k as f64 / n as f64, (k + 1) as f64 / n as f64);
    let (y0, y1, y2) = (val(t0), val(t1), val(t2));
    let d = y0 - 2.0 * y1 + y2;
    let off = if d < 0.0 { 0.5 * (y0 - y2) / d } else { 0.0 };
    let t = t1 + off.clamp(-1.0, 1.0) / n as f64;
    (val(t).max(y1), t)
}

/// de Vahl Davis (1983): natural convection of air in a square cavity, Pr 0.71. `nu`, `umax`
/// (on the vertical mid-plane) and `wmax` (on the horizontal mid-plane) are his Table V; `err`
/// his estimated error, Table VII. Velocities are in units of α/L, which the benchmark fluid makes 1 m/s.
pub fn heated(ra: f64, nu: f64, umax: f64, wmax: f64, err: f64, factors: [f64; 3]) -> Vec<Check> {
    let case = format!("Heated cavity, Ra 1e{:.0}", ra.log10());
    let runs = match three(&examples::heated_cavity(ra), factors) { Ok(r) => r, Err(e) => return failed(3, &case, e) };
    let h = [runs[0].h(), runs[1].h(), runs[2].h()];
    let v = runs[0].values();
    let (hot, cold) = (v.nusselt(2), v.nusselt(3));
    let src = "de Vahl Davis (1983), bench mark solution, Table V";
    let acc = format!("His estimated error at this Rayleigh number is {}% (his Table VII).", err * 100.0);
    let u = [0, 1, 2].map(|i| line_max(&runs[i], [0.5, 0.0], [0.5, 1.0], 0).0);
    let w = [0, 1, 2].map(|i| line_max(&runs[i], [0.0, 0.5], [1.0, 0.5], 1).0);
    vec![
        benchmark(&case, "Average Nusselt number", nu, err, 3.0, h, [hot, runs[1].values().nusselt(2), runs[2].values().nusselt(2)], src, ORIGINAL,
            &format!("The reference is his average over the cavity; here it is the heat through the warm wall, which is the same number for a steady flow (his own wall value differs from his average by less than his error). {acc}")),
        benchmark(&case, "Largest horizontal velocity on the vertical mid-plane (α/L)", umax, err, 3.0, h, u, src, ORIGINAL, &acc),
        benchmark(&case, "Largest vertical velocity on the horizontal mid-plane (α/L)", wmax, err, 3.0, h, w, src, ORIGINAL, &acc),
        row(3, &case, "Heat out through the cool wall, over heat in through the warm wall", 1.0, cold / hot, 1e-4, false, "exact (energy is conserved)", "exact", "On the fine mesh."),
    ]
}

// ------------------------------------------------------------------ tier 4: validation

/// Where the flow reattaches behind the step, in step heights: the place on the floor where the
/// flow just above it turns from backwards to forwards.
pub fn reattachment(r: &Run) -> f64 {
    let s = 0.0049;
    let loc = r.locator();
    let u = |x: f64| sample(&r.mesh, &r.solved.state, &loc, [x, s * 0.01]).u;
    let n = 3000;
    // The last place the flow turns from backwards to forwards: a small corner eddy at the foot of
    // the step turns too, and must not be taken for the main reattachment.
    let mut last = 0.0;
    let mut prev = u(1e-6);
    for i in 1..=n {
        let (a, b) = (30.0 * s * (i - 1) as f64 / n as f64 + 1e-6, 30.0 * s * i as f64 / n as f64);
        let ub = u(b);
        if prev < 0.0 && ub >= 0.0 {
            last = a + (b - a) * (-prev) / (ub - prev);
        }
        prev = ub;
    }
    last / s
}

/// Backward-facing step against the measurements of Armaly et al. (1983): the reattachment length
/// of the primary eddy at the Reynolds numbers below 400, where they found the flow two-dimensional.
/// The measured lengths are read off their Figure 14 (calibrated against its tick marks; ±0.05 step
/// heights); the paper states no uncertainty for them.
pub fn step() -> Vec<Check> {
    let mut rows = vec![];
    for (re, measured) in [(100.0, 3.05), (150.0, 4.05), (300.0, 6.62), (389.0, 8.61)] {
        let case = format!("Backward-facing step, Re {re:.0}");
        let mut m = refined(&examples::step(re), 1.5);
        m.solver.tol = 1e-10;
        match solve_model(&m) {
            Ok(r) => rows.push(row(4, &case, "Reattachment length, in step heights", measured, reattachment(&r), 0.10, false,
                "Armaly, Durst, Pereira & Schönung (1983), measured, Figure 14", "original paper (read off the figure)",
                "Validation against an experiment. The paper gives no uncertainty for these lengths, so the 10% band is a judgement, set after the first comparison: it covers reading the figure (±0.05 step heights), and the small departures from two-dimensional flow the authors report as Re nears 400. At Re 389 their own 2D computation (Figure 14) gives about 8.05, beside 8.00 here.")),
            Err(e) => rows.extend(failed(4, &case, e)),
        }
    }
    rows
}

// ------------------------------------------------------------------ the suite

/// The cases quick enough for every `cargo test`: exact solutions, orders of accuracy, the cylinder.
pub fn quick() -> Vec<Check> {
    let mut c = vec![];
    c.extend(couette());
    c.extend(poiseuille());
    c.extend(sweep());
    c.extend(conduction());
    c.extend(periodic());
    c.extend(slip_slope());
    c.extend(convective());
    c.extend(flow_rate());
    c.extend(pressure_inlet());
    c.extend(cylinder_row());
    c.extend(power_law_channel(0.5));
    c.extend(power_law_channel(1.5));
    c.extend(viscosity_follows_temperature());
    c.extend(hagen_poiseuille());
    c.extend(layered_channel());
    c.extend(lines_and_paths());
    c.extend(crate::transient::couette_started());
    c.extend(crate::transient::channel_started());
    c.extend(crate::stabilised::convection_layer());
    c.extend(crate::transient::conduction_started());
    c.extend(crate::transient::convective_slab());
    c.extend(crate::solids::composite_wall());
    c.extend(crate::solids::fins());
    c.extend(kovasznay(&[4, 8, 16]));
    c.extend(manufactured(&[8, 16, 32]));
    c.extend(cylinder());
    c.extend(crate::linear::cavity_iterative(0.1));
    c.extend(crate::linear::heated_iterative());
    c.extend(crate::parallel::quick());
    c.extend(crate::meshing3::quick());
    c.extend(crate::flow3::quick());
    c.extend(crate::turbulence::quick());
    c
}

/// Every case (minutes).
pub fn full() -> Vec<Check> {
    let mut c = quick();
    c.extend(cavity());
    c.extend(heated(1e3, 1.118, 3.649, 3.697, 0.001, [0.6, 0.9, 1.35]));
    c.extend(heated(1e4, 2.243, 16.178, 19.617, 0.002, [0.6, 0.9, 1.35]));
    c.extend(heated(1e5, 4.519, 34.73, 68.59, 0.003, [0.6, 0.9, 1.35]));
    c.extend(heated(1e6, 8.800, 64.63, 219.36, 0.01, [0.6, 0.9, 1.35]));
    c.extend(step());
    c.extend(plates_h());
    c.extend(plates_t());
    c.extend(power_law_cavity());
    c.extend(pipe_heat_h());
    c.extend(pipe_heat_t());
    c.extend(layered_heated());
    c.extend(adaptive_cylinder());
    c.extend(crate::transient::taylor_green_decay());
    c.extend(crate::transient::cylinder_shedding());
    c.extend(crate::stabilised::stabilised_exact());
    c.extend(crate::transient::heating_box());
    c.extend(crate::transient::cylinder_unsteady_inflow());
    c.extend(crate::solids::kaminski_prakash());
    c.extend(crate::solids::counterflow_exchanger());
    c.extend(crate::linear::cavity_iterative(0.04));
    c.extend(crate::linear::cylinder_iterative());
    c.extend(crate::linear::iteration_table());
    c.extend(crate::parallel::scaling());
    c.extend(crate::parallel::million());
    c.extend(crate::flow3::full());
    c.extend(crate::turbulence::full());
    c.sort_by_key(|x| x.tier);
    c
}

// ---------------------------------------------------------------- 0.1.10: more boundaries

pub(crate) fn bnd(id: u32, name: &str, shape: u32, edges: &[u32], kind: BcKind, heat: HeatBc) -> Boundary {
    Boundary { id, name: name.into(), edges: edges.iter().map(|e| EdgeRef { shape, edge: *e }).collect(), kind, heat }
}
pub(crate) fn box_shape(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
    Shape { id: 1, name: "Box".into(), hole: false, geom: Geom::rect(x0, y0, x1, y1), edges: vec!["Bottom".into(), "Right".into(), "Top".into(), "Left".into()], solid: None }
}
/// The largest velocity error over the mesh nodes, against `exact`, over `scale`.
fn vel_error(r: &Run, exact: impl Fn([f64; 2]) -> [f64; 2], scale: f64) -> f64 {
    r.mesh.nodes.iter().zip(&r.solved.state.u).map(|(x, u)| { let e = exact(*x); (u[0] - e[0]).hypot(u[1] - e[1]) }).fold(0.0, f64::max) / scale
}

/// A repeating channel section driven by a pressure drop: the exact parabola u = Δp/(2 μ L) y (H − y).
pub fn periodic() -> Vec<Check> {
    let case = "Periodic channel";
    let (l, h, dp) = (0.1, 0.01, 0.5);
    let mut m = Model { name: case.into(), shapes: vec![box_shape(0.0, 0.0, l, h)], fluid: flow_core::fluid::preset("water", 293.15).expect("water"), solver: tight(), ..Default::default() };
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::Periodic { partner: 3, pressure_drop: -dp }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Periodic { partner: 2, pressure_drop: dp }, HeatBc::Insulated),
        bnd(4, "Plates", 1, &[0, 2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
    ];
    m.mesh.size = h / 6.0;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let mu = m.fluid.mu;
    let umax = dp / (2.0 * mu * l) * (h / 2.0) * (h / 2.0);
    let err = vel_error(&r, |x| [dp / (2.0 * mu * l) * x[1] * (h - x[1]), 0.0], umax);
    let src = "exact (u = Δp y (H − y) / (2 μ L))";
    vec![row(1, case, "Largest error of the velocity, over the largest speed", 0.0, err, 1e-8, true, src, "exact", "The flow leaving on the right comes back on the left, the pressure lower by Δp = 0.5 Pa; the two edges' meshes need not match.")]
}

/// A channel at 30° with slip walls on both long sides: the flow stays uniform along it.
pub fn slip_slope() -> Vec<Check> {
    let case = "Slip walls at a slope";
    let (l, h, u) = (0.1, 0.02, 0.01);
    let (c, s) = ((PI / 6.0).cos(), (PI / 6.0).sin());
    let rot = |x: f64, y: f64| [x * c - y * s, x * s + y * c];
    let pts = vec![rot(0.0, 0.0), rot(l, 0.0), rot(l, h), rot(0.0, h)];
    let shape = Shape { id: 1, name: "Channel".into(), hole: false, geom: Geom::poly(&pts), edges: vec!["Lower".into(), "Out".into(), "Upper".into(), "In".into()], solid: None };
    let mut m = Model { name: case.into(), shapes: vec![shape], fluid: flow_core::fluid::preset("water", 293.15).expect("water"), solver: tight(), ..Default::default() };
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::inlet(u, Profile::Uniform), HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
        bnd(4, "Slip", 1, &[0, 2], BcKind::Symmetry, HeatBc::Insulated),
    ];
    m.mesh.size = h / 5.0;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let err = vel_error(&r, |_| [u * c, u * s], u);
    vec![row(1, case, "Largest error of the velocity, over the inlet speed", 0.0, err, 1e-8, true, "exact (uniform flow along the channel)", "exact", "A channel at 30° to the axes; both long sides slip (no flow across, free to slide).")]
}

/// Conduction through still fluid from a wall at T₁ to a wall that loses heat to the outside
/// at T∞ through h: T is straight, and q = (T₁ − T∞) / (L/k + 1/h).
pub fn convective() -> Vec<Check> {
    let case = "Conduction to a convective wall";
    let (l, t1, tinf, hc) = (0.05, 350.0, 300.0, 40.0);
    let mut m = Model { name: case.into(), shapes: vec![box_shape(0.0, 0.0, l, l)], fluid: flow_core::fluid::preset("water", 293.15).expect("water"), solver: tight(), ..Default::default() };
    m.physics.heat = true;
    m.physics.t_ref = 300.0;
    m.boundaries = vec![
        bnd(2, "Hot", 1, &[3], BcKind::Wall { u: [0.0; 2] }, HeatBc::Temperature { t: t1 }),
        bnd(3, "Cooled", 1, &[1], BcKind::Wall { u: [0.0; 2] }, HeatBc::Convective { h: hc, t_inf: tinf }),
        bnd(4, "Insulated", 1, &[0, 2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
    ];
    m.mesh.size = l / 6.0;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let k = m.fluid.k;
    let q = (t1 - tinf) / (l / k + 1.0 / hc);
    let err = r.mesh.nodes.iter().zip(&r.solved.state.t).map(|(x, t)| (t - (t1 - q * x[0] / k)).abs()).fold(0.0, f64::max) / (t1 - tinf);
    let flow = r.values().heat_flow(3) / m.physics.depth;
    let src = "exact (T straight; q = (T₁ − T∞) / (L/k + 1/h))";
    vec![
        row(1, case, "Largest error of the temperature, over T₁ − T∞", 0.0, err, 1e-8, true, src, "exact", "Still water in a square, a wall at 350 K on the left, h = 40 W/m²K to 300 K on the right."),
        row(1, case, "Heat into the fluid through the convective wall (W per metre depth)", -q * l, flow, 1e-8, false, src, "exact", "Negative: the heat leaves through it."),
    ]
}

/// An inlet set by its flow rate: the flow that leaves equals it.
pub fn flow_rate() -> Vec<Check> {
    let case = "Inlet set by its flow rate";
    let mut m = examples::channel();
    m.solver = tight();
    let q = 3e-4;
    if let BcKind::Inlet { rate, .. } = &mut m.boundaries[0].kind { *rate = Some(q); }
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let out = r.values().flow_rate(3);
    vec![row(1, case, "Flow out of the outlet (m³/s per metre depth)", q, out, 1e-10, false, "exact (mass is conserved)", "exact", "The Channel example with its inlet given as 3e-4 m³/s instead of a speed.")]
}

/// One periodic section of a row of cylinders between slip lines: nothing but the cylinder can
/// hold the fluid back, so its drag balances the pressure drop over the section, Δp H.
pub fn cylinder_row() -> Vec<Check> {
    let case = "Row of cylinders, one periodic section";
    let mut m = examples::cylinder_row();
    m.solver = tight();
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let drag = r.values().force(6)[0];
    vec![row(1, case, "Drag on the cylinder (N per metre depth)", 0.02 * 0.02, drag, 1e-4, false, "exact (momentum balance: drag = Δp H)", "exact", "The Row of cylinders example: periodic ends 0.02 Pa apart, slip lines between rows, section height 0.02 m. The balance holds to the discretization, not to round-off: the elements conserve mass only weakly, so the convective term carries momentum to within a small error (3e-5 here).")]
}

/// A channel driven by pressures alone: a pressure inlet at Δp, the outlet at 0. The developed
/// flow carries Q = Δp H³ / (12 μ L) per metre depth.
pub fn pressure_inlet() -> Vec<Check> {
    let case = "Channel driven by a pressure inlet";
    let mut m = examples::channel();
    m.solver = tight();
    let dp = 0.3;
    m.boundaries[0].kind = BcKind::PressureInlet { pressure: dp };
    m.monitors.clear();
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let (h, l) = (0.01, 0.1);
    let q = dp * h * h * h / (12.0 * m.fluid.mu * l);
    vec![row(1, case, "Flow through the channel (m³/s per metre depth)", q, r.values().flow_rate(3), 1e-8, false, "exact (Q = Δp H³ / (12 μ L))", "exact", "The Channel example with its inlet held at 0.3 Pa instead of given a speed.")]
}

/// Shah & London (1978), Chapter VI: fully developed heat transfer between parallel plates.
/// The flow enters developed (parabolic) at a low Péclet number, where their Table 25 shows the
/// value no longer depends on it; the Nusselt number is read where the temperature is developed.
fn plates(flux: bool) -> Vec<Check> {
    let case = "Heat transfer between parallel plates";
    // At constant wall temperature the bulk temperature decays along the channel, and heat
    // conducted along it then adds about λα/U to the reading: Re 40 (Pe ≈ 280) keeps that under 0.05%.
    let (h, l, re) = if flux { (0.01, 0.25, 10.0) } else { (0.01, 0.5, 40.0) };
    let fluid = flow_core::fluid::preset("water", 293.15).expect("water");
    let dh = 2.0 * h;
    let um = re * fluid.mu / (fluid.rho * dh);
    let mut m = Model { name: case.into(), shapes: vec![box_shape(0.0, 0.0, l, h)], fluid, solver: tight(), ..Default::default() };
    m.physics.heat = true;
    m.physics.t_ref = 300.0;
    let wall = if flux { HeatBc::Flux { q: 200.0 } } else { HeatBc::Temperature { t: 300.0 } };
    m.boundaries = vec![
        bnd(2, "Inlet", 1, &[3], BcKind::inlet(um, Profile::Parabolic), HeatBc::Temperature { t: if flux { 300.0 } else { 310.0 } }),
        bnd(3, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
        bnd(4, "Plates", 1, &[0, 2], BcKind::Wall { u: [0.0; 2] }, wall),
    ];
    m.mesh.size = h / 14.0;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(3, case, e) };
    let loc = r.locator();
    let f = &m.fluid;
    // The mixed-mean temperature across the channel at x.
    let bulk = |x: f64| {
        let n = 400;
        let (mut ut, mut uu) = (0.0, 0.0);
        for i in 0..=n {
            let y = h * i as f64 / n as f64;
            let w = if i == 0 || i == n { 0.5 } else { 1.0 };
            let s = sample(&r.mesh, &r.solved.state, &loc, [x, y.clamp(1e-12, h - 1e-12)]);
            ut += w * s.u * s.temperature;
            uu += w * s.u;
        }
        ut / uu
    };
    let pe = um * dh * f.rho * f.cp / f.k;
    let note = format!("Water, Re {re:.0}, Pe {pe:.0}: the developed flow enters at 300 K; read at x = 18 channel heights from the inlet.");
    if flux {
        let x0 = 18.0 * h;
        let tw = sample(&r.mesh, &r.solved.state, &loc, [x0, 1e-12]).temperature;
        let nu = 200.0 * dh / (f.k * (tw - bulk(x0)));
        vec![row(3, case, "Nusselt number, both walls at one heat flux (H)", 140.0 / 17.0, nu, 0.002, false, "Shah & London (1978), Chapter VI, eq. 274: Nu = 140/17", ORIGINAL, &note)]
    } else {
        // In the developed region (T_b − T_w) falls as exp(−2 h x / (ρ cp U_m H)).
        let (x1, x2) = (25.0 * h, 40.0 * h);
        let (t1, t2) = (bulk(x1) - 300.0, bulk(x2) - 300.0);
        let hcoef = -(f.rho * f.cp * um * h / 2.0) * (t2 / t1).ln() / (x2 - x1);
        let nu = hcoef * dh / f.k;
        let note = note.replace("enters at 300 K", "enters at 310 K, the walls at 300 K").replace("read at x = 18 channel heights from the inlet", "read from the decay of the mixed-mean temperature between 25 and 40 channel heights");
        vec![row(3, case, "Nusselt number, both walls at one temperature (T)", 7.54070087, nu, 0.002, false, "Shah & London (1978), Chapter VI, eq. 269 and Table 25 (7.5408 for Pe ≥ 29)", ORIGINAL, &note)]
    }
}
pub fn plates_h() -> Vec<Check> { plates(true) }
pub fn plates_t() -> Vec<Check> { plates(false) }

// ---------------------------------------------------------------- 0.1.11: non-Newtonian fluids, viscosity that follows temperature

/// A repeating channel section of a power-law fluid driven by a pressure drop: the developed
/// flow rate is Q = 2 n/(2n+1) (G/K)^(1/n) h^((2n+1)/n) per metre depth (G = Δp/L, h the half width).
pub fn power_law_channel(n: f64) -> Vec<Check> {
    let case = format!("Power-law fluid in a channel, n = {n}");
    let (l, h, k): (f64, f64, f64) = (0.1, 0.01, 0.01);
    let half = h / 2.0;
    // A pressure drop that gives about 1 cm/s.
    let g = k * (1e-4 / (2.0 * n / (2.0 * n + 1.0) * half.powf((2.0 * n + 1.0) / n))).powf(n);
    let dp = g * l;
    let mut fluid = flow_core::fluid::custom("Power-law fluid", 1000.0, 0.01, 0.6, 4000.0, 0.0);
    fluid.viscosity = Viscosity::PowerLaw { k, n };
    let mut m = Model { name: case.clone(), shapes: vec![box_shape(0.0, 0.0, l, h)], fluid, solver: tight(), ..Default::default() };
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::Periodic { partner: 3, pressure_drop: -dp }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Periodic { partner: 2, pressure_drop: dp }, HeatBc::Insulated),
        bnd(4, "Plates", 1, &[0, 2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
    ];
    m.mesh.size = h / 16.0;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, &case, e) };
    let q = 2.0 * n / (2.0 * n + 1.0) * (g / k).powf(1.0 / n) * half.powf((2.0 * n + 1.0) / n);
    vec![row(1, &case, "Flow through the section (m³/s per metre depth)", q, r.values().flow_rate(3), 1e-4, false, "exact (Q = 2n/(2n+1) (G/K)^(1/n) h^((2n+1)/n))", "exact",
        "A periodic channel section, K = 0.01 Pa·sⁿ. The developed profile is a power of y, not a polynomial, so the elements carry it to the discretization (well under the band) rather than to round-off.")]
}

/// Couette flow between a still plate at 300 K and a plate moving at U at 350 K, water whose
/// viscosity follows the temperature. The temperature is straight across; the shear stress is the
/// same at every height, so u(y) = U ∫₀ʸ dy/μ ÷ ∫₀ᴴ dy/μ, integrated here from the water table.
pub fn viscosity_follows_temperature() -> Vec<Check> {
    let case = "Couette flow, viscosity following temperature";
    let (l, h, u, t0, t1) = (0.02, 0.01, 0.01, 300.0, 350.0);
    let mut fluid = flow_core::fluid::preset("water", 320.0).expect("water");
    fluid.mu_follows_t = true;
    let mut m = Model { name: case.into(), shapes: vec![box_shape(0.0, 0.0, l, h)], fluid, solver: tight(), ..Default::default() };
    m.physics.heat = true;
    m.physics.t_ref = 320.0;
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::Periodic { partner: 3, pressure_drop: 0.0 }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Periodic { partner: 2, pressure_drop: 0.0 }, HeatBc::Insulated),
        bnd(4, "Still", 1, &[0], BcKind::Wall { u: [0.0; 2] }, HeatBc::Temperature { t: t0 }),
        bnd(5, "Moving", 1, &[2], BcKind::Wall { u: [u, 0.0] }, HeatBc::Temperature { t: t1 }),
    ];
    m.mesh.size = h / 12.0;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let mu = |y: f64| flow_core::fluid::preset("water", t0 + (t1 - t0) * y / h).expect("water").mu;
    // Simpson's rule, finely.
    let int = |a: f64, b: f64| { let n = 2000; let dx = (b - a) / n as f64; (0..=n).map(|i| { let w = if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 }; w / mu(a + dx * i as f64) }).sum::<f64>() * dx / 3.0 };
    let exact = u * int(0.0, h / 2.0) / int(0.0, h);
    let s = sample(&r.mesh, &r.solved.state, &r.locator(), [l / 2.0, h / 2.0]);
    let newtonian = u / 2.0;
    vec![row(1, case, "Speed half way across, over the plate speed", exact / u, s.u / u, 1e-4, false, "exact (u = U ∫₀ʸ dy/μ ÷ ∫₀ᴴ dy/μ, from the water table)", "exact",
        &format!("Water between plates at 300 K and 350 K; the viscosity falls 2.3 times across, so the speed half way is {:.4} U, not the 0.5 U of a constant viscosity ({:.2e} m/s against {:.2e}).", exact / u, exact, newtonian))]
}

/// The smallest (or largest) value of a velocity component along a line, sampled finely.
fn line_extreme(r: &Run, a: [f64; 2], b: [f64; 2], comp: usize, lowest: bool) -> f64 {
    let loc = r.locator();
    let n = 4000;
    (0..=n).map(|k| { let t = k as f64 / n as f64; let s = sample(&r.mesh, &r.solved.state, &loc, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]); [s.u, s.v][comp] })
        .filter(|v| v.is_finite()).fold(if lowest { f64::INFINITY } else { f64::NEG_INFINITY }, |m, v| if lowest { m.min(v) } else { m.max(v) })
}

/// The lid-driven cavity filled with a power-law fluid, Re = ρ U²⁻ⁿ Lⁿ / K = 100.
pub fn power_law_cavity() -> Vec<Check> {
    let mut rows = vec![];
    for n in [1.5, 0.5] {
        let case = format!("Power-law lid-driven cavity, n = {n}, Re 100");
        let mut m = examples::cavity(100.0);
        m.fluid.viscosity = Viscosity::PowerLaw { k: 0.01, n };
        m.solver = tight();
        let m = refined(&m, 1.6);
        let r = match solve_model(&m) { Ok(r) => r, Err(e) => { rows.extend(failed(3, &case, e)); continue } };
        if n == 1.5 {
            let neo = "Neofytou (2005), Table 2: QUICK on the 200 × 200 grid (it changes by 0.04% from 120 × 120)";
            rows.push(row(3, &case, "Smallest u on the vertical centre line", -0.2393, line_extreme(&r, [0.5, 0.0], [0.5, 1.0], 0, true), 0.01, false, neo, ORIGINAL, "Band 1%."));
            rows.push(row(3, &case, "Largest v on the horizontal centre line", 0.2278, line_extreme(&r, [0.0, 0.5], [1.0, 0.5], 1, false), 0.01, false, neo, ORIGINAL, ""));
            rows.push(row(3, &case, "Smallest v on the horizontal centre line", -0.2683, line_extreme(&r, [0.0, 0.5], [1.0, 0.5], 1, true), 0.01, false, neo, ORIGINAL, ""));
        } else {
            let psi = match flow_post::stream_function(&r.mesh, &r.solved.state, &mut SparseLu::default()) { Ok(p) => p, Err(e) => { rows.extend(failed(3, &case, e)); continue } };
            let (v, at) = flow_post::fields::extremum(&r.mesh, &psi, true);
            let li = "Li, Hong, Shi & Chai (2014), Table 4 (lattice Boltzmann)";
            rows.push(row(3, &case, "Stream function at the centre of the main eddy", -0.0648, v, 0.02, false, li, ORIGINAL, "Band 2%: their table gives three figures, and their lattice Boltzmann values run about 1% weak (their Newtonian Re 100 value is −0.1023 against the classic −0.1034)."));
            rows.push(row(3, &case, "Main eddy centre, x", 0.7168, at[0], 0.01, true, li, ORIGINAL, "Neofytou (2005) finds 0.7166 (quoted in Li et al., Table 1); tolerance 0.01 of the side."));
            rows.push(row(3, &case, "Main eddy centre, y", 0.7826, at[1], 0.01, true, li, ORIGINAL, "Neofytou (2005) finds 0.7804."));
        }
    }
    rows
}

// ---------------------------------------------------------------- 0.1.12: axisymmetric flow (pipes)

/// A round pipe of radius R as an axisymmetric model: x along the axis, y the radius.
fn pipe_model(name: &str, l: f64, r: f64) -> Model {
    let mut m = Model { name: name.into(), shapes: vec![box_shape(0.0, 0.0, l, r)], fluid: flow_core::fluid::preset("water", 293.15).expect("water"), solver: tight(), ..Default::default() };
    m.physics.axisymmetric = true;
    m
}

/// Hagen–Poiseuille flow two ways: a periodic pipe section driven by Δp (u = Δp (R² − r²) / (4 μ L)),
/// and a pipe with the developed profile at its inlet (Δp = 8 μ U L / R²).
pub fn hagen_poiseuille() -> Vec<Check> {
    let case = "Hagen–Poiseuille flow in a round pipe";
    let (l, r, dp) = (0.05, 0.005, 0.05);
    let mut m = pipe_model(case, l, r);
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::Periodic { partner: 3, pressure_drop: -dp }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Periodic { partner: 2, pressure_drop: dp }, HeatBc::Insulated),
        bnd(4, "Wall", 1, &[2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
        bnd(5, "Axis", 1, &[0], BcKind::Symmetry, HeatBc::Insulated),
    ];
    m.mesh.size = r / 6.0;
    let rr = match solve_model(&m) { Ok(x) => x, Err(e) => return failed(1, case, e) };
    let mu = m.fluid.mu;
    let umax = dp * r * r / (4.0 * mu * l);
    let err = vel_error(&rr, |x| [dp * (r * r - x[1] * x[1]) / (4.0 * mu * l), 0.0], umax);
    let q = PI * r.powi(4) * dp / (8.0 * mu * l);
    let src = "exact (u = Δp (R² − r²) / (4 μ L), Q = π R⁴ Δp / (8 μ L))";
    let mut rows = vec![
        row(1, case, "Largest error of the velocity, over the speed on the axis (periodic section)", 0.0, err, 1e-8, true, src, "exact", "Axisymmetric: a pipe of radius 5 mm, the section 50 mm long repeating with Δp = 0.05 Pa."),
        row(1, case, "Flow through the pipe (m³/s)", q, rr.values().flow_rate(3), 1e-8, false, src, "exact", "Through the whole round section (2π ∫ u r dr)."),
    ];
    // The same pipe with the developed profile coming in and an outlet.
    let u = 0.01;
    let mut m = pipe_model(case, l, r);
    m.boundaries = vec![
        bnd(2, "Inlet", 1, &[3], BcKind::inlet(u, Profile::Parabolic), HeatBc::Insulated),
        bnd(3, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
        bnd(4, "Wall", 1, &[2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
        bnd(5, "Axis", 1, &[0], BcKind::Symmetry, HeatBc::Insulated),
    ];
    m.mesh.size = r / 6.0;
    match solve_model(&m) {
        Ok(rr) => {
            let v = rr.values();
            rows.push(row(1, case, "Pressure drop inlet to outlet (Pa), developed inlet", 8.0 * mu * u * l / (r * r), v.mean_pressure(2) - v.mean_pressure(3), 1e-8, false, "exact (Δp = 8 μ U L / R²)", "exact", "The developed profile 2U (1 − (r/R)²) at the inlet, U = 1 cm/s."));
        }
        Err(e) => rows.extend(failed(1, case, e)),
    }
    rows
}

/// Shah & London (1978), Chapter V: fully developed heat transfer in a round pipe.
fn pipe_heat(flux: bool) -> Vec<Check> {
    let case = "Heat transfer in a round pipe";
    let r = 0.005;
    let d = 2.0 * r;
    let (l, re) = if flux { (0.15, 10.0) } else { (0.4, 40.0) };
    let mut m = pipe_model(case, l, r);
    let f = m.fluid.clone();
    let um = re * f.mu / (f.rho * d);
    m.physics.heat = true;
    m.physics.t_ref = 300.0;
    let wall = if flux { HeatBc::Flux { q: 200.0 } } else { HeatBc::Temperature { t: 300.0 } };
    m.boundaries = vec![
        bnd(2, "Inlet", 1, &[3], BcKind::inlet(um, Profile::Parabolic), HeatBc::Temperature { t: if flux { 300.0 } else { 310.0 } }),
        bnd(3, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
        bnd(4, "Wall", 1, &[2], BcKind::Wall { u: [0.0; 2] }, wall),
        bnd(5, "Axis", 1, &[0], BcKind::Symmetry, HeatBc::Insulated),
    ];
    m.mesh.size = r / 14.0;
    let rr = match solve_model(&m) { Ok(x) => x, Err(e) => return failed(3, case, e) };
    let loc = rr.locator();
    // The mixed-mean temperature at x: ∫ u T r dr / ∫ u r dr.
    let bulk = |x: f64| {
        let n = 400;
        let (mut ut, mut uu) = (0.0, 0.0);
        for i in 0..=n {
            let y = r * i as f64 / n as f64;
            let w = if i == 0 || i == n { 0.5 } else { 1.0 };
            let s = sample(&rr.mesh, &rr.solved.state, &loc, [x, y.clamp(1e-12, r - 1e-12)]);
            ut += w * s.u * s.temperature * y;
            uu += w * s.u * y;
        }
        ut / uu
    };
    let pe = um * d * f.rho * f.cp / f.k;
    if flux {
        let x0 = 12.0 * d;
        let tw = sample(&rr.mesh, &rr.solved.state, &loc, [x0, r - 1e-12]).temperature;
        let nu = 200.0 * d / (f.k * (tw - bulk(x0)));
        vec![row(3, case, "Nusselt number, uniform wall heat flux (H)", 48.0 / 11.0, nu, 0.002, false, "Shah & London (1978), Chapter V, eq. 183: Nu = 48/11", ORIGINAL,
            &format!("Axisymmetric pipe, water, Re {re:.0} (on the diameter), Pe {pe:.0}; the developed flow enters at 300 K; read 12 diameters from the inlet."))]
    } else {
        // In the developed region T_b − T_w falls as exp(−4 h x / (ρ cp U_m D)).
        let (x1, x2) = (20.0 * d, 32.0 * d);
        let (t1, t2) = (bulk(x1) - 300.0, bulk(x2) - 300.0);
        let hcoef = -(f.rho * f.cp * um * r / 2.0) * (t2 / t1).ln() / (x2 - x1);
        vec![row(3, case, "Nusselt number, wall at one temperature (T)", 3.6567935, hcoef * d / f.k, 0.002, false, "Shah & London (1978), Chapter V, eq. 172: Nu = 3.6567935", ORIGINAL,
            &format!("Axisymmetric pipe, water, Re {re:.0}, Pe {pe:.0}: the developed flow enters at 310 K, the wall at 300 K; read from the decay of the mixed-mean temperature between 20 and 32 diameters."))]
    }
}
pub fn pipe_heat_h() -> Vec<Check> { pipe_heat(true) }
pub fn pipe_heat_t() -> Vec<Check> { pipe_heat(false) }

// ---------------------------------------------------------------- 0.1.13: boundary layers, adaptive refinement

/// Plane Poiseuille flow on a mesh with boundary layers: still exact, so the layer elements join
/// the rest soundly.
pub fn layered_channel() -> Vec<Check> {
    let case = "Plane Poiseuille flow, boundary layers";
    let mut m = examples::channel();
    m.solver = tight();
    m.mesh.layers = Layers { count: 6, first: 0.0, growth: 1.25 };
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let (h, um) = (0.01, 0.05);
    let err = r.mesh.nodes.iter().zip(&r.solved.state.u).map(|(x, u)| (u[0] - 6.0 * um * (x[1] / h) * (1.0 - x[1] / h)).abs().max(u[1].abs())).fold(0.0, f64::max) / um;
    let src = "exact (u = 6 U (y/H)(1 − y/H))";
    vec![row(1, case, "Largest error of the velocity, over the mean speed", 0.0, err, 1e-8, true, src, "exact", &format!("The Channel example with 6 boundary layers on each plate ({} of its {} elements are layer elements).", r.mesh.quality.stretched, r.mesh.tris.len()))]
}

/// The heated cavity at Ra 10⁶ on a mesh three times coarser than the example's, with 8
/// boundary layers on the walls.
pub fn layered_heated() -> Vec<Check> {
    let case = "Heated cavity, Ra 10⁶, boundary layers";
    let mut m = examples::heated_cavity(1e6);
    m.solver = tight();
    m.mesh.size *= 3.0;
    m.mesh.layers = Layers { count: 8, first: 0.002, growth: 1.3 };
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(3, case, e) };
    let hot = m.boundaries.iter().find(|b| matches!(b.heat, HeatBc::Temperature { t } if t > m.physics.t_ref)).map(|b| b.id).unwrap_or(0);
    let nu = r.values().nusselt(hot);
    vec![row(3, case, "Average Nusselt number on the hot wall", 8.800, nu, 0.01, false, "de Vahl Davis (1983), Table V; its error, Table VII: 1%", ORIGINAL,
        &format!("The heated cavity example meshed three times coarser, with 8 layers on the walls (first 0.002 of the side, growing 1.3 times): {} elements, {} of them in the layers. The quadratic elements resolve these laminar layers well without them too; the row checks the layered mesh.", r.mesh.tris.len(), r.mesh.quality.stretched))]
}

/// The cylinder benchmark meshed three times coarser, then refined adaptively: four cycles, each
/// refining the elements that hold half the estimated error (Kelly et al. 1983), as
/// `flow_cli::adapt` does.
pub fn adaptive_cylinder() -> Vec<Check> {
    let case = "Cylinder in a channel, Re 20, adaptive refinement";
    let mut m = examples::cylinder();
    m.solver = tight();
    m.mesh.size *= 3.0;
    for r in &mut m.mesh.refine { r.size *= 3.0; }
    let mut last = None;
    for _ in 0..4 {
        let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(3, case, e) };
        let s = &r.solved.state;
        let umax = s.u.iter().map(|u| u[0].hypot(u[1])).fold(0.0, f64::max);
        let eta = flow_post::fields::kelly(&r.mesh, s, umax, None);
        m.mesh.adapted = flow_post::fields::adapted_sizes(&r.mesh, &eta, 0.5);
        last = Some(r);
    }
    let r = last.expect("four cycles ran");
    let cd = r.values().drag_lift(6)[0] * 500.0;
    vec![row(3, case, "Drag coefficient after four cycles", 5.57953523384, cd, 1e-5, false, "Nabh (1998), p. 74, as quoted by John & Matthies (2001), §5.1", SECONDARY,
        &format!("Started from a mesh three times coarser than the example's ({} elements after the fourth cycle). Uniform refinement of the example's mesh stays near 1e-5 up to 24 000 elements; adaptive refinement goes well below.", r.mesh.tris.len()))]
}

// ---------------------------------------------------------------- 0.1.14: more results

/// Lines drawn anywhere and particle paths, where the answer is known: the flow across any line
/// spanning a channel or a pipe is the flow through it; a particle in plane Poiseuille flow moves
/// at u(y) along a straight line; a formula over the fields gives what it says.
pub fn lines_and_paths() -> Vec<Check> {
    use flow_post::paths::{across, trace};
    let case = "Flow across lines, particle paths, formulas";
    let mut m = examples::channel();
    m.solver = tight();
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let loc = r.locator();
    let (h, l, um) = (0.01, 0.1, 0.05);
    let q = |a: [f64; 2], b: [f64; 2], run: &Run, loc: &flow_post::Locator| {
        let v = run.values();
        across(&run.mesh, &run.solved.state, loc, &Line { name: String::new(), a, b, n: 2 }, run.m.physics.axisymmetric, v.scale(), 1.0, 0.0).flow
    };
    let src = "exact (mass is conserved: Q = U H)";
    let mut rows = vec![
        row(1, case, "Flow across a line straight across the channel (m³/s per metre depth)", um * h, q([0.043, 0.0], [0.043, h], &r, &loc), 1e-10, false, src, "exact", "The Channel example (plane Poiseuille flow); the line is drawn anywhere, not along element sides."),
        row(1, case, "Flow across a slanting line that sticks out of both plates", um * h, q([0.02, -0.004], [0.07, 0.013], &r, &loc), 1e-10, false, src, "exact", "Only the part inside the fluid counts."),
    ];
    // A particle a quarter of the way up: u = 6 U (1/4)(3/4) = 1.125 U; it covers L − 0.01 m.
    let y = h / 4.0;
    let u = 6.0 * um * 0.25 * 0.75;
    let p = trace(&r.mesh, &r.solved.state, &loc, [0.01, y], 1.5 * um);
    let drift = p.points.iter().map(|x| (x[1] - y).abs()).fold(0.0, f64::max);
    rows.push(row(1, case, "Time for a particle a quarter of the way up to reach the outlet (s)", (l - 0.01) / u, p.time, 1e-7, false, "exact (it moves at u(y) = 6 U (y/H)(1 − y/H))", "exact", &format!("Fourth-order Runge–Kutta steps of a fifth of an element (exact here, the velocity being constant along the path); the outlet is found by halving the last step, to about a billionth of a metre. It ended by \"{}\" and drifted {drift:.1e} m across the flow.", p.end)));
    let formula = flow_post::fields::formula(&r.mesh, &r.solved.state, &m.fluid, &[flow_core::params::Param { name: "U".into(), value: um, ..Default::default() }], "u - 6*U*(y/0.01)*(1 - y/0.01)");
    match formula {
        Ok(f) => rows.push(row(1, case, "Largest value of the formula u − 6U(y/H)(1 − y/H), over the mean speed", 0.0, f.iter().fold(0.0f64, |a, x| a.max(x.abs())) / um, 1e-8, true, "exact (the profile is exact)", "exact", "A formula over the fields with a parameter U, worked out at every node.")),
        Err(e) => rows.extend(failed(1, case, e)),
    }
    // Hagen–Poiseuille: a line across the round pipe carries π R⁴ Δp / (8 μ L).
    let (pl, pr, dp) = (0.05, 0.005, 0.05);
    let mut pm = pipe_model(case, pl, pr);
    pm.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::Periodic { partner: 3, pressure_drop: -dp }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Periodic { partner: 2, pressure_drop: dp }, HeatBc::Insulated),
        bnd(4, "Wall", 1, &[2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
        bnd(5, "Axis", 1, &[0], BcKind::Symmetry, HeatBc::Insulated),
    ];
    pm.mesh.size = pr / 6.0;
    match solve_model(&pm) {
        Ok(rr) => {
            let want = PI * pr.powi(4) * dp / (8.0 * pm.fluid.mu * pl);
            rows.push(row(1, case, "Flow across a slanting line in a round pipe (m³/s)", want, q([0.012, 0.0], [0.031, pr], &rr, &rr.locator()), 1e-8, false, "exact (Q = π R⁴ Δp / (8 μ L))", "exact", "Axisymmetric: the line sweeps a cone; the flow through it is 2π ∫ u·n r ds."));
        }
        Err(e) => rows.extend(failed(1, case, e)),
    }
    // Past the cylinder (Re 20): a line behind it carries the flow in, to the weak mass balance.
    let mut cm = examples::cylinder();
    cm.solver = tight();
    match solve_model(&cm) {
        Ok(rc) => {
            let (_, inflow) = rc.values().balance();
            rows.push(row(1, case, "Flow across a line behind the cylinder, over the flow in", 1.0, q([0.6, 0.0], [0.6, 0.41], &rc, &rc.locator()) / inflow, 1e-4, false, "exact (mass is conserved)", "exact", "The Cylinder example. Taylor–Hood elements conserve mass only weakly (on average against the pressure's shape functions), so across a line inside the fluid the flow matches to the discretization, not to round-off."));
        }
        Err(e) => rows.extend(failed(1, case, e)),
    }
    rows
}
