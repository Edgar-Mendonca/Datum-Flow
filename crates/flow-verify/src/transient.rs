//! Verification of time-dependent flow (0.2.0): flows started from rest whose history is known
//! exactly, and a decaying vortex that solves the full Navier–Stokes equations, for the order of
//! accuracy in time.

use crate::cases::{bnd, box_shape, failed, l2_errors, order_rows, row, SECONDARY};
use crate::report::Check;
use crate::run::solve_model;
use flow_core::model::*;
use flow_mesh::Mesh;
use flow_solve::{march, Hooks, Setup, SparseLu, State};
use std::f64::consts::PI;

fn timed(end: f64, step: f64, adaptive: bool, accuracy: f64) -> SolverSettings {
    SolverSettings { tol: 1e-11, max_iter: 30, time: TimeSettings { on: true, end, step, adaptive, accuracy, ..Default::default() }, ..Default::default() }
}

/// Couette flow started from rest: between plates a distance h apart, the lower plate starts
/// at speed U at t = 0. Exact (the heat equation's series):
/// u(y, t) = U (1 − y/h) − Σ (2U/(nπ)) sin(nπ y/h) exp(−n² π² ν t / h²).
/// Open ends at pressure 0 keep the flow parallel. Returns the largest velocity error over U at
/// `end` and the steps taken.
fn couette_start(ny: usize, end: f64, opt: &SolverSettings) -> Result<(f64, usize), String> {
    let mesh = Mesh::grid(0.0, 0.0, 0.25, 1.0, 1, ny, [1, 2, 3, 4]);
    let mut s = Setup::new(&mesh, 1.0, 1.0);
    for (i, e) in mesh.edges.iter().enumerate() {
        match e.edge {
            0 | 2 => for n in e.n {
                s.vel[2 * n as usize] = Some(if e.edge == 0 { 1.0 } else { 0.0 });
                s.vel[2 * n as usize + 1] = Some(0.0);
            },
            _ => s.outlets.push((i, 0.0)),
        }
    }
    let m = march(&mesh, &s, opt, None, &mut SparseLu::default(), Hooks { iter: &mut |_| true, step: &mut |_| true, bc: None })?;
    if !m.solved.converged {
        return Err(m.solved.message);
    }
    let exact = |y: f64| 1.0 - y - (1..2000).map(|n| { let k = n as f64 * PI; 2.0 / k * (k * y).sin() * (-k * k * end).exp() }).sum::<f64>();
    let err = mesh.nodes.iter().zip(&m.solved.state.u).map(|(x, u)| (u[0] - exact(x[1])).abs().max(u[1].abs())).fold(0.0, f64::max);
    Ok((err, m.times.len()))
}

pub fn couette_started() -> Vec<Check> {
    let case = "Couette flow started from rest";
    let src = "exact (Fourier series of the heat equation)";
    let end = 0.1;
    let mut errors = vec![];
    for dt in [0.01, 0.005, 0.0025] {
        match couette_start(32, end, &timed(end, dt, false, 1e-3)) {
            Ok((e, _)) => errors.push((dt, [e, 0.0, 0.0])),
            Err(e) => return failed(2, case, e),
        }
    }
    let mut rows = order_rows(case, ["velocity, in time (fixed steps)", "", ""], &errors, [2.0, 0.0, 0.0], src,
        "The lower plate starts at once; 32 elements across the gap; steps of 0.01, 0.005 and 0.0025 h²/ν to t = 0.1 h²/ν. BDF2 is second order.");
    let finest = errors[2].1[0];
    rows.push(row(1, case, "Largest error of the velocity at t = 0.1 h²/ν, over the plate speed (fixed steps of 0.0025 h²/ν)", 0.0, finest, 2e-4, true, src, "exact", ""));
    match couette_start(32, end, &timed(end, 0.0, true, 1e-4)) {
        Ok((e, n)) => rows.push(row(1, case, "Largest error of the velocity at t = 0.1 h²/ν with steps chosen for an accuracy of 10⁻⁴, over the plate speed", 0.0, e, 1e-3, true, src, "exact",
            &format!("{n} steps, from 10⁻⁵ h²/ν at the start (the plate starts at once) growing as the flow settles. The accuracy is per step; the errors of the steps add up, so the error at the end is a few times larger."))),
        Err(e) => rows.extend(failed(1, case, e)),
    }
    rows
}

/// A channel started from rest by a pressure difference across it, through the app's own model
/// (a pressure inlet, an outlet and two walls). Exact, with G = Δp/L:
/// u(y, t) = (G/2μ) y (H − y) − Σ_{n odd} (4 G H²/(μ n³ π³)) sin(nπ y/H) exp(−n² π² ν t / H²),
/// the flow rate Q(t) = G H³/(12 μ) − Σ_{n odd} (8 G H³/(μ n⁴ π⁴)) exp(−n² π² ν t / H²),
/// and the friction on both walls 2 L μ ∂u/∂y(0) = G H L − Σ_{n odd} (8 G H L/(n² π²)) exp(…).
pub fn channel_started() -> Vec<Check> {
    let case = "Channel flow started from rest";
    let src = "exact (Fourier series of the diffusion equation)";
    let (h, l, dp) = (0.01, 0.02, 0.002);
    let fluid = flow_core::fluid::preset("water", 293.15).expect("water");
    let (mu, nu) = (fluid.mu, fluid.mu / fluid.rho);
    let tau = h * h / nu;
    let end = 0.05 * tau;
    let mut m = Model { name: case.into(), shapes: vec![box_shape(0.0, 0.0, l, h)], fluid, solver: timed(end, 0.0, true, 1e-5), ..Default::default() };
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::PressureInlet { pressure: dp }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
        bnd(4, "Walls", 1, &[0, 2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
    ];
    m.mesh.size = h / 12.0;
    let g = dp / l;
    let series = |t: f64, f: &dyn Fn(f64) -> f64| (0..4000).map(|k| { let n = (2 * k + 1) as f64; f(n) * (-n * n * PI * PI * nu * t / (h * h)).exp() }).sum::<f64>();
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let ue = (g / (2.0 * mu)) * (h / 2.0) * (h / 2.0) - series(end, &|n| 4.0 * g * h * h / (mu * n.powi(3) * PI.powi(3)) * (n * PI / 2.0).sin());
    let at = flow_post::values::sample(&r.mesh, &r.solved.state, &r.locator(), [l / 2.0, h / 2.0]).u;
    let q = g * h.powi(3) / (12.0 * mu) - series(end, &|n| 8.0 * g * h.powi(3) / (mu * n.powi(4) * PI.powi(4)));
    let fw = g * h * l - series(end, &|n| 8.0 * g * h * l / (n * n * PI * PI));
    let v = r.values();
    let note = format!("Water, H = 1 cm, Δp = 2 mPa over 2 cm; read at t = 0.05 H²/ν = {:.1} s, while the flow is still rising (steady speed reached about 0.4 H²/ν). Steps chosen for an accuracy of 10⁻⁵.", end);
    vec![
        row(1, case, "Speed on the centre line at t = 0.05 H²/ν (m/s)", ue, at, 2e-4, false, src, "exact", &note),
        row(1, case, "Flow through the channel at t = 0.05 H²/ν (m³/s per metre depth)", q, v.flow_rate(3), 2e-4, false, src, "exact", ""),
        row(1, case, "Friction on the walls at t = 0.05 H²/ν (N per metre depth)", fw, v.drag_lift(4)[0], 1e-3, false, src, "exact", "From the reactions at the wall nodes, which include the fluid's inertia in a time step."),
    ]
}

/// The Taylor–Green vortex decaying in a square: u = −cos x sin y F, v = sin x cos y F,
/// p = −(ρ/4)(cos 2x + cos 2y) F², F = exp(−2νt). An exact solution of the full Navier–Stokes
/// equations (convection included); its boundary values are set at every step.
fn taylor_green(n: usize, dt: f64, end: f64) -> Result<(f64, State), String> {
    let (rho, mu) = (1.0, 0.1);
    let nu = mu / rho;
    let mesh = Mesh::grid(0.0, 0.0, PI, PI, n, n, [1, 2, 3, 4]);
    let f = |t: f64| (-2.0 * nu * t).exp();
    let u = move |x: [f64; 2], t: f64| [-(x[0]).cos() * (x[1]).sin() * f(t), (x[0]).sin() * (x[1]).cos() * f(t)];
    let p = move |x: [f64; 2], t: f64| -(rho / 4.0) * ((2.0 * x[0]).cos() + (2.0 * x[1]).cos()) * f(t) * f(t);
    let mut s = Setup::new(&mesh, rho, mu);
    s.enclose(&mesh, |x| u(x, 0.0));
    let bnodes: Vec<usize> = { let mut v: Vec<usize> = mesh.edges.iter().flat_map(|e| e.n.map(|k| k as usize)).collect(); v.sort_unstable(); v.dedup(); v };
    let start = State { u: mesh.nodes.iter().map(|x| u(*x, 0.0)).collect(), p: mesh.nodes[..mesh.nv].iter().map(|x| p(*x, 0.0)).collect(), t: vec![], ..Default::default() };
    let mut bc = |t: f64, s: &mut Setup| {
        for &k in &bnodes {
            let v = u(mesh.nodes[k], t);
            s.vel[2 * k] = Some(v[0]);
            s.vel[2 * k + 1] = Some(v[1]);
        }
    };
    let opt = timed(end, dt, false, 1e-3);
    let m = march(&mesh, &s, &opt, Some((&start, 0.0)), &mut SparseLu::default(), Hooks { iter: &mut |_| true, step: &mut |_| true, bc: Some(&mut bc) })?;
    if !m.solved.converged {
        return Err(m.solved.message);
    }
    let e = l2_errors(&mesh, &m.solved.state, &|x| u(x, end), &|x| p(x, end), None);
    // Over the L2 norm of the exact velocity (π/√2 · F on the square).
    Ok((e[0] / (PI / 2f64.sqrt() * f(end)), m.solved.state))
}

pub fn taylor_green_decay() -> Vec<Check> {
    let case = "Taylor–Green vortex decaying";
    let src = "exact (Taylor & Green 1937)";
    let end = 1.0;
    // The order in time is measured against a solve with steps eight times smaller on the same
    // mesh, so the mesh's own (spatial) error, the same in every run, drops out.
    let reference = match taylor_green(24, 0.0015625, end) { Ok(r) => r.1, Err(e) => return failed(2, case, e) };
    let mut errors = vec![];
    let mut exact = f64::NAN;
    for dt in [0.05, 0.025, 0.0125] {
        match taylor_green(24, dt, end) {
            Ok((e, st)) => {
                let diff = (st.u.iter().zip(&reference.u).map(|(a, b)| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sum::<f64>() / st.u.len() as f64).sqrt();
                errors.push((dt, [diff, 0.0, 0.0]));
                exact = e;
            }
            Err(e) => return failed(2, case, e),
        }
    }
    let mut rows = order_rows(case, ["velocity, in time (fixed steps)", "", ""], &errors, [2.0, 0.0, 0.0], src,
        "On the square 0 to π, ν = 0.1 (Re about 30 on the side), 24 × 24 squares; steps of 0.05, 0.025 and 0.0125 to t = 1, each compared with steps of 0.0015625 on the same mesh (larger steps show an order above 2 that falls towards 2: not yet the asymptotic range). Convection is in this flow, so the Newton steps are tested too.");
    rows.push(row(1, case, "L2 error of the velocity at t = 1, over its L2 norm (steps of 0.0125)", 0.0, exact, 1e-4, true, src, "exact", "Mostly the mesh's error: the same with smaller steps."));
    rows
}

/// Schäfer & Turek's case 2D-2: the cylinder in a channel at Re 100, followed in time from rest
/// until the vortex street is fully developed. The largest drag and lift coefficients and the
/// Strouhal number over the last full period of the lift, against the paper's intervals.
pub fn cylinder_shedding() -> Vec<Check> {
    let case = "Cylinder in a channel, Re 100 (vortex shedding)";
    let mut m = flow_core::examples::cylinder_shedding();
    let (size, cyl, step) = SHEDDING;
    m.mesh.size = size;
    m.mesh.refine[0].size = cyl;
    m.solver.time.max_step = step;
    m.solver.time.end = 7.0;
    // Started at once, as measured (the example raises its inlet over half a second).
    m.solver.time.ramp = 0.0;
    let mesh = match flow_mesh::mesh(&m) { Ok(g) => g, Err(e) => return failed(3, case, e) };
    let setup = match Setup::from_model(&m, &mesh) { Ok(s) => s, Err(e) => return failed(3, case, e) };
    let (mut t, mut cd, mut cl, mut dp) = (vec![], vec![], vec![], vec![]);
    let mut balance = (0.0, 1.0);
    let loc = flow_post::Locator::new(&mesh);
    let marched = march(&mesh, &setup, &m.solver, None, &mut SparseLu::default(), Hooks {
        iter: &mut |_| true,
        step: &mut |s| {
            let st = State::from_vec(s.dofs, s.x);
            let v = flow_post::Values::new(&m, &mesh, &st, s.residual, s.dofs);
            let f = v.drag_lift(6);
            // Coefficients 2 F / (ρ U² D), U = 1 m/s, D = 0.1 m.
            t.push(s.row.t);
            cd.push(20.0 * f[0]);
            cl.push(20.0 * f[1]);
            let p = |x: [f64; 2]| flow_post::values::sample(&mesh, &st, &loc, x).pressure;
            dp.push(p([0.15, 0.2]) - p([0.25, 0.2]));
            balance = v.balance();
            true
        },
        bc: None,
    });
    let marched = match marched { Ok(r) if r.solved.converged => r, Ok(r) => return failed(3, case, r.solved.message), Err(e) => return failed(3, case, e) };
    let (Some(lift), Some(drag)) = (flow_post::series::oscillation(&t, &cl, 1e-6), flow_post::series::oscillation(&t, &cd, 1e-6)) else {
        return failed(3, case, "the flow did not settle into shedding by t = 7 s".into());
    };
    let paper = "Schäfer & Turek (1996), case 2D-2, Table 4: the interval the authors estimated from all the groups' results";
    let feat = "FEATFLOW benchmark results for 2D-2 (TU Dortmund), 2014 reference data (level 6, k = 1/1600 s), file bdforces_q2_lv6_dt4";
    let research = "Keyed in from a research summary of the sources (2026-12-26); not yet checked against them here.";
    // The pressure difference half a period after the lift's largest value (the paper's t₀ + 1/(2f)):
    // the last largest lift that has half a period after it.
    let half = 0.5 * lift.period;
    let t_end = *t.last().unwrap_or(&0.0);
    let mut t0 = f64::NAN;
    for i in 1..t.len().saturating_sub(1) {
        if cl[i] >= cl[i - 1] && cl[i] >= cl[i + 1] && cl[i] > lift.mean && t[i] + half <= t_end - 1e-9 {
            t0 = peak(&t[i - 1..=i + 1], &cl[i - 1..=i + 1]).1;
        }
    }
    let at = t0 + half;
    let k = t.partition_point(|x| *x < at).clamp(1, t.len() - 1);
    let dp_half = dp[k - 1] + (dp[k] - dp[k - 1]) * (at - t[k - 1]) / (t[k] - t[k - 1]);
    let note = format!("From rest to t = 7 s; {} elements, {} m at the cylinder; steps chosen for an accuracy of 10⁻³ and at most {step} s ({} steps). Read over the last full period of the lift (period {:.5} s; the period before differed by {:.1e}). {research}",
        mesh.tris.len(), cyl, marched.times.len(), lift.period, lift.spread);
    let within = |q: &str, lo: f64, hi: f64, v: f64, n: &str| row(3, case, &format!("{q}, within the paper's interval"), 0.5 * (lo + hi), v, 0.5 * (hi - lo), true, paper, SECONDARY, n);
    // Against the 2014 data: within 0.5 %, the spread of the group's own published drag maxima
    // (3.2122, 3.2200 and 3.2274 from three of their computations).
    let band = "Within 0.5 %: the group's own published largest drag coefficients (3.2122, 3.2200, 3.2274) differ by that much.";
    let featrow = |q: &str, reference: f64, v: f64, n: &str| row(3, case, &format!("{q}, against the benchmark's 2014 data"), reference, v, 5e-3, false, feat, SECONDARY, n);
    let (net, inflow) = balance;
    vec![
        within("Strouhal number f D / U, from the lift", 0.295, 0.305, 0.1 / lift.period, &note),
        within("Largest drag coefficient", 3.22, 3.24, drag.max, "Over the last full period of the lift."),
        within("Pressure difference front to back, half a period after the largest lift (Pa)", 2.46, 2.50, dp_half, "P(0.15, 0.2) − P(0.25, 0.2) at t₀ + 1/(2f), t₀ the time of the largest lift (the paper's phase)."),
        featrow("Strouhal number", 16.0 / 53.0, 0.1 / lift.period, &format!("{band} The reference period, 0.33125 s, is from successive lift minima in the data file (St = 16/53); the group's printed level-6 value is 0.30188.")),
        featrow("Largest drag coefficient", 3.2273923346, drag.max, "Sampled extremum of the data file, not an extrapolated constant."),
        featrow("Largest lift coefficient", 0.98656549629, lift.max, &format!("The paper's interval, 0.99 to 1.01, lies above this and above the group's own later values (0.9860, 0.9859, 0.98657), so it is not used for the lift. Datum Flow: {:.4}.", lift.max)),
        featrow("Lowest lift coefficient", -1.0212876662, lift.min, ""),
        row(3, case, "Net flow through all boundaries at t = 7 s, over the flow in", 0.0, (net / inflow).abs(), 1e-8, true, "exact (mass is conserved)", "exact", ""),
    ]
}

/// The mesh of the 2D-2 case: element size, size at the cylinder, longest step (s).
const SHEDDING: (f64, f64, f64) = (0.02, 0.0025, 0.005);

// ---------------------------------------------------------------- 0.2.4: heating and cooling in time

/// Conduction through a still fluid between two walls, the lower one raised from 0 to 1 at t = 0
/// (the upper held at 0): θ(y, t) = 1 − y/h − Σ (2/(nπ)) sin(nπ y/h) exp(−n² π² α t / h²), and the
/// heat into the fluid through the lower wall, per width, q = k/h (1 + 2 Σ exp(−n² π² α t / h²)).
/// Returns the largest temperature error and the heat through the lower wall (from the
/// reactions) against its exact value, both at `end`.
fn conduction_start(ny: usize, end: f64, opt: &SolverSettings) -> Result<(f64, f64, f64), String> {
    let (w, k) = (0.25, 1.0);
    let mesh = Mesh::grid(0.0, 0.0, w, 1.0, 1, ny, [1, 2, 3, 4]);
    let mut s = Setup::new(&mesh, 1.0, 1.0);
    s.heat = true;
    s.k = k;
    s.cp = 1.0;
    // The fluid held still: every boundary velocity zero, the pressure pinned.
    s.enclose(&mesh, |_| [0.0, 0.0]);
    let mut bottom = vec![];
    for e in &mesh.edges {
        for n in e.n {
            match e.edge {
                0 => { s.temp[n as usize] = Some(1.0); bottom.push(n as usize); }
                2 => s.temp[n as usize] = Some(0.0),
                _ => {}
            }
        }
    }
    bottom.sort_unstable();
    bottom.dedup();
    let m = march(&mesh, &s, opt, None, &mut SparseLu::default(), Hooks { iter: &mut |_| true, step: &mut |_| true, bc: None })?;
    if !m.solved.converged {
        return Err(m.solved.message);
    }
    let decay = |n: f64| (-n * n * PI * PI * end).exp();
    let exact = |y: f64| 1.0 - y - (1..2000).map(|n| { let kk = n as f64 * PI; 2.0 / kk * (kk * y).sin() * decay(n as f64) }).sum::<f64>();
    let err = mesh.nodes.iter().zip(&m.solved.state.t).map(|(x, t)| (t - exact(x[1])).abs()).fold(0.0, f64::max);
    // The reaction at the fixed lower-wall temperatures is the heat entering the fluid there.
    let d = m.solved.dofs;
    let q = bottom.iter().map(|&n| m.solved.residual[d.t(n)]).sum::<f64>();
    let q_exact = w * k * (1.0 + 2.0 * (1..2000).map(|n| decay(n as f64)).sum::<f64>());
    Ok((err, q, q_exact))
}

pub fn conduction_started() -> Vec<Check> {
    let case = "Conduction from a wall heated at once";
    let src = "exact (Fourier series of the heat equation)";
    let end = 0.1;
    let mut errors = vec![];
    let mut last = (0.0, 0.0, 0.0);
    for dt in [0.01, 0.005, 0.0025] {
        match conduction_start(32, end, &timed(end, dt, false, 1e-3)) {
            Ok(r) => { errors.push((dt, [r.0, 0.0, 0.0])); last = r; }
            Err(e) => return failed(2, case, e),
        }
    }
    let mut rows = order_rows(case, ["temperature, in time (fixed steps)", "", ""], &errors, [2.0, 0.0, 0.0], src,
        "A still fluid between two walls h apart; the lower wall goes from 0 to 1 at t = 0. 32 elements across; steps of 0.01, 0.005 and 0.0025 h²/α to t = 0.1 h²/α.");
    rows.push(row(1, case, "Largest error of the temperature at t = 0.1 h²/α, over the step in wall temperature (steps of 0.0025 h²/α)", 0.0, last.0, 2e-4, true, src, "exact", ""));
    rows.push(row(1, case, "Heat into the fluid through the heated wall at t = 0.1 h²/α (W per metre depth)", last.2, last.1, 1e-3, false, src, "exact", "From the reactions at the wall's nodes, which include the heat the fluid stores in a time step."));
    match conduction_start(32, end, &timed(end, 0.0, true, 1e-4)) {
        Ok((e, _, _)) => rows.push(row(1, case, "Largest error of the temperature at t = 0.1 h²/α with steps chosen for an accuracy of 10⁻⁴", 0.0, e, 1e-3, true, src, "exact", "The accuracy is per step; the errors of the steps add up.")),
        Err(e) => rows.extend(failed(1, case, e)),
    }
    rows
}

/// The heated cavity at Ra 10⁴ warming from the cool wall's temperature: every bit of heat that
/// enters through the walls must be stored in the fluid (the box is closed). The heat stored at
/// the end against the heat that came in (the walls' heat flows over time, by the trapezoid rule),
/// and the balance at the end against the rate the fluid stores heat.
pub fn heating_box() -> Vec<Check> {
    let case = "Heated cavity warming up, Ra 10⁴";
    let mut m = flow_core::examples::heated_cavity(1e4);
    m.solver.time = TimeSettings { on: true, end: 0.3, accuracy: 1e-4, start_temperature: 293.15 - 0.5, ..Default::default() };
    let mesh = match flow_mesh::mesh(&m) { Ok(g) => g, Err(e) => return failed(2, case, e) };
    let setup = match Setup::from_model(&m, &mesh) { Ok(s) => s, Err(e) => return failed(2, case, e) };
    let (mut t, mut q, mut e) = (vec![0.0], vec![], vec![]);
    let start = { let st = State { u: vec![[0.0; 2]; mesh.nodes.len()], p: vec![0.0; mesh.nv], t: vec![293.15 - 0.5; mesh.nodes.len()], ..Default::default() }; flow_post::Values::new(&m, &mesh, &st, &[], flow_solve::Dofs::of(&mesh, true)).heat_stored() };
    e.push(start);
    let marched = march(&mesh, &setup, &m.solver, None, &mut SparseLu::default(), Hooks {
        iter: &mut |_| true,
        step: &mut |s| {
            let st = State::from_vec(s.dofs, s.x);
            let v = flow_post::Values::new(&m, &mesh, &st, s.residual, s.dofs);
            t.push(s.row.t);
            q.push(v.heat_balance().0);
            e.push(v.heat_stored());
            true
        },
        bc: None,
    });
    let marched = match marched { Ok(r) if r.solved.converged => r, Ok(r) => return failed(2, case, r.solved.message), Err(er) => return failed(2, case, er) };
    // The heat that came in: the trapezoid rule over the steps (the first step's starting flow is
    // taken as its first value: the walls switch on at once).
    let mut came = 0.0;
    let mut total = 0.0;
    for i in 0..q.len() {
        let (qa, qb) = (if i == 0 { q[0] } else { q[i - 1] }, q[i]);
        came += 0.5 * (qa + qb) * (t[i + 1] - t[i]);
        total += 0.5 * (qa.abs() + qb.abs()) * (t[i + 1] - t[i]);
    }
    let gained = e[e.len() - 1] - e[0];
    let rate = flow_post::series::rate(&t[1..], &e[1..], *t.last().unwrap()).unwrap_or(f64::NAN);
    let note = format!("From rest at the cool wall's temperature to t = 0.3 L²/α in {} steps chosen for an accuracy of 10⁻⁴; heat came in through both walls (the box warms by half the temperature difference).", marched.times.len());
    vec![
        row(2, case, "Heat stored in the fluid against the heat that came in through the walls, over the heat that crossed them", 0.0, (gained - came).abs() / total, 2e-3, true, "exact (energy is conserved)", "exact", &note),
        row(2, case, "At the end: heat conducted in against the rate the fluid stores it, over the heat conducted in", 0.0, (q.last().unwrap() - rate).abs() / q.last().unwrap().abs().max(1e-300), 1e-2, true, "exact (energy is conserved)", "exact", "The rate from the heat stored at the last three steps (second order)."),
    ]
}

// ---------------------------------------------------------------- 0.2.5: inflow that changes in time

/// The largest value of a sampled series and when it happens, from the parabola through the
/// largest sample and its neighbours.
fn peak(t: &[f64], y: &[f64]) -> (f64, f64) {
    let i = (1..y.len().saturating_sub(1)).max_by(|a, b| y[*a].total_cmp(&y[*b])).unwrap_or(0);
    if i == 0 { return (y.first().copied().unwrap_or(f64::NAN), t.first().copied().unwrap_or(f64::NAN)); }
    let (a, b) = (t[i - 1] - t[i], t[i + 1] - t[i]);
    let (fa, fb) = (y[i - 1] - y[i], y[i + 1] - y[i]);
    let den = a * b * (a - b);
    let c2 = (fa * b - fb * a) / den;
    let c1 = (fb * a * a - fa * b * b) / den;
    let s = if c2 < 0.0 { (-c1 / (2.0 * c2)).clamp(a, b) } else { 0.0 };
    (y[i] + c1 * s + c2 * s * s, t[i] + s)
}

/// John (2004), the time-dependent cylinder 2D-3: the channel and cylinder of 2D-1 and 2D-2 with
/// u(t; 0, y) = u(t; 2.2, y) = sin(π t / 8) · 6 y (0.41 − y) / 0.41² (m/s) at both ends, from rest,
/// 0 ≤ t ≤ 8 s. Coefficients use the constant speed 1 m/s: c = 2 F / (ρ · 1² · 0.1).
pub fn cylinder_unsteady_inflow() -> Vec<Check> {
    let case = "Cylinder with an inflow that rises and falls (John 2004, case 2D-3)";
    let src = "John (2004), Int. J. Numer. Meth. Fluids 44, 777–788, eqs. (8)–(10)";
    let profile = "sin(pi*t/8)*6*y*(0.41-y)/0.41^2";
    let mut m = flow_core::examples::cylinder();
    m.boundaries[0].kind = BcKind::Inlet { speed: 0.0, profile: Profile::Formula, rate: None, formula: profile.into(), table: vec![] };
    // The same profile leaves through the right end (the inlet speed is along the inward normal).
    m.boundaries[1].kind = BcKind::Inlet { speed: 0.0, profile: Profile::Formula, rate: None, formula: format!("-({profile})"), table: vec![] };
    // The lift peak needs shorter steps than the shedding of 2D-2: 0.4654 at 0.005 s, 0.4705 at 0.0025 s.
    let (size, cyl, step) = (SHEDDING.0, SHEDDING.1, 0.0025);
    m.mesh.size = size;
    m.mesh.refine[0].size = cyl;
    m.solver.time = TimeSettings { on: true, end: 8.0, max_step: step, ..Default::default() };
    let mesh = match flow_mesh::mesh(&m) { Ok(g) => g, Err(e) => return failed(3, case, e) };
    // The scale of "converged" from the strongest inflow (t = 4 s).
    let setup = match Setup::from_model_at(&m, &mesh, 4.0) { Ok(s) => s, Err(e) => return failed(3, case, e) };
    let loc = flow_post::Locator::new(&mesh);
    let (mut t, mut cd, mut cl, mut dp) = (vec![], vec![], vec![], vec![]);
    let mut bc = |time: f64, s: &mut Setup| {
        if let Ok(n) = Setup::from_model_at(&m, &mesh, time) { s.vel = n.vel; }
    };
    let marched = march(&mesh, &setup, &m.solver, None, &mut SparseLu::default(), Hooks {
        iter: &mut |_| true,
        step: &mut |s| {
            let st = State::from_vec(s.dofs, s.x);
            let v = flow_post::Values::new(&m, &mesh, &st, s.residual, s.dofs);
            let f = v.drag_lift(6);
            t.push(s.row.t);
            cd.push(20.0 * f[0]);
            cl.push(20.0 * f[1]);
            let p = |x: [f64; 2]| flow_post::values::sample(&mesh, &st, &loc, x).pressure;
            dp.push(p([0.15, 0.2]) - p([0.25, 0.2]));
            true
        },
        bc: Some(&mut bc),
    });
    let marched = match marched { Ok(r) if r.solved.converged => r, Ok(r) => return failed(3, case, r.solved.message), Err(e) => return failed(3, case, e) };
    let (dmax, dt_at) = peak(&t, &cd);
    let (lmax, lt_at) = peak(&t, &cl);
    let note = format!("{} elements, {} at the cylinder, steps chosen for an accuracy of 10⁻³ and at most {step} s ({} steps). The reference values were keyed in from a research summary of the paper; not yet checked against the paper here.", mesh.tris.len(), cyl, marched.times.len());
    let r = |q: &str, reference: f64, v: f64, tol: f64, abs: bool, n: &str| row(3, case, q, reference, v, tol, abs, src, crate::cases::SECONDARY, n);
    vec![
        r("Largest drag coefficient", 2.950921575, dmax, 5e-3, false, &note),
        r("Time of the largest drag (s)", 3.93625, dt_at, 0.02, true, ""),
        r("Largest lift coefficient", 0.47795, lmax, 0.03, false, "The lift is small and changes fast, and its peak converges slowly with the step: 0.4654 with steps of at most 0.005 s, 0.4705 with 0.0025 s, approaching the reference. The reference is the centre of an interval extrapolated from the finest computations."),
        r("Time of the largest lift (s)", 5.693125, lt_at, 0.02, true, ""),
        r("Pressure difference front to back at t = 8 s (Pa)", -0.1116, *dp.last().unwrap_or(&f64::NAN), 0.01, true, "P(0.15, 0.2) − P(0.25, 0.2)."),
    ]
}

/// A still fluid layer 0 ≤ y ≤ L at temperature Tᵢ, insulated at y = 0 and losing heat at y = L to
/// surroundings at T∞ through h: θ = (T − T∞)/(Tᵢ − T∞) = Σ Cₙ cos(λₙ y/L) exp(−λₙ² Fo),
/// Cₙ = 2 sin λₙ / (λₙ + sin λₙ cos λₙ), λₙ tan λₙ = Bi = h L / k, Fo = α t / L².
pub fn convective_slab() -> Vec<Check> {
    let case = "A layer cooled through a surface (Biot number 2)";
    let src = "exact (series; Lienhard & Lienhard, A Heat Transfer Textbook, 6th ed., eqs. (5.34)–(5.36))";
    let (bi, end) = (2.0, 0.2);
    // The roots of λ tan λ = Bi, one in each ((n − 1)π, (n − 1)π + π/2), by bisection.
    let roots: Vec<f64> = (0..200).map(|n| {
        let (mut a, mut b) = (n as f64 * PI + 1e-12, n as f64 * PI + PI / 2.0 - 1e-12);
        for _ in 0..200 { let c = 0.5 * (a + b); if c * c.tan() < bi { a = c } else { b = c } }
        0.5 * (a + b)
    }).collect();
    let exact = |y: f64| roots.iter().map(|l| 2.0 * l.sin() / (l + l.sin() * l.cos()) * (l * y).cos() * (-l * l * end).exp()).sum::<f64>();
    let run = |dt: f64| -> Result<f64, String> {
        let mesh = Mesh::grid(0.0, 0.0, 0.25, 1.0, 1, 32, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, 1.0, 1.0);
        s.heat = true;
        s.k = 1.0;
        s.cp = 1.0;
        s.enclose(&mesh, |_| [0.0, 0.0]);
        for (i, e) in mesh.edges.iter().enumerate() {
            if e.edge == 2 { s.convect.push((i, bi, 0.0)); }
        }
        let mut opt = timed(end, dt, false, 1e-3);
        opt.time.start_temperature = 1.0;
        let m = march(&mesh, &s, &opt, None, &mut SparseLu::default(), Hooks { iter: &mut |_| true, step: &mut |_| true, bc: None })?;
        if !m.solved.converged { return Err(m.solved.message); }
        Ok(mesh.nodes.iter().zip(&m.solved.state.t).map(|(x, t)| (t - exact(x[1])).abs()).fold(0.0, f64::max))
    };
    let mut errors = vec![];
    for dt in [0.01, 0.005, 0.0025] {
        match run(dt) { Ok(e) => errors.push((dt, [e, 0.0, 0.0])), Err(e) => return failed(2, case, e) }
    }
    let mut rows = order_rows(case, ["temperature, in time (fixed steps)", "", ""], &errors, [2.0, 0.0, 0.0], src,
        "A still fluid layer at 1, insulated below, losing heat above to surroundings at 0 (h L / k = 2); 32 elements across; steps of 0.01, 0.005 and 0.0025 L²/α to t = 0.2 L²/α. The reference was keyed in from a research summary of the book; the series itself is standard.");
    rows.push(row(1, case, "Largest error of the temperature at t = 0.2 L²/α, over the starting difference (steps of 0.0025 L²/α)", 0.0, errors[2].1[0], 2e-4, true, src, crate::cases::SECONDARY, "Checks walls that pass heat to their surroundings, in time."));
    rows
}
