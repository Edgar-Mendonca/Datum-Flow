//! Time-dependent flow (0.2.0): the flow followed from a starting state (rest, unless given) to
//! an end time, in steps of the second-order backward difference formula (BDF2), the first step
//! of the first-order one. Each step is a nonlinear solve by Newton's method from a predicted
//! state, with the same assembly as the steady solve plus the time derivative.
//!
//! Variable-step BDF2, with ω = Δt_n / Δt_{n−1}:
//!   ((1 + 2ω)/(1 + ω)) x_{n+1} − (1 + ω) x_n + (ω²/(1 + ω)) x_{n−1} = Δt_n f(x_{n+1}).
//! Step size: the predictor is the quadratic through the last three states; the difference
//! between the corrector (the solved step) and the predictor, times a factor worked out from the
//! two methods' error constants for the steps taken (Milne's device), estimates the error the
//! step made. A step whose error exceeds the accuracy asked for is taken again, shorter; the next
//! step is sized for the accuracy, Δt ← Δt · 0.9 (accuracy / error)^(1/3), at most doubling.
//! References: Hairer, Nørsett & Wanner (1993), Solving Ordinary Differential Equations I, §III.5
//! (variable-step BDF) and §II.4 (step-size control); Gresho, Griffiths & Silvester (2008),
//! SIAM J. Sci. Comput. 30, for adaptive steps in incompressible flow.

use crate::assemble::{assemble_with, pressure_operators, Dofs, Load};
use crate::par::with_threads;
use crate::setup::{Inertia, Setup};
use crate::solve::{describe, linear_note, prepare_with, End, Row, Run, Solved, State, Stats, Step};
use crate::sparse::LinearSolver;
use flow_core::model::SolverSettings;
use flow_mesh::Mesh;
use serde::Serialize;
use std::sync::Arc;

/// One accepted time step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct TimeRow {
    pub step: u32,
    /// The time reached (s) and the step taken to reach it.
    pub t: f64,
    pub dt: f64,
    /// Newton iterations of the step.
    pub iters: u32,
    /// The estimated error of the step, over the accuracy's scale (0 where it is not estimated).
    pub error: f64,
    /// Tries of this step that were thrown away (too large an error, or no convergence).
    pub rejected: u32,
}

/// What the caller hears after every accepted step; return false from it to stop.
pub struct TimeStep<'a> {
    pub row: TimeRow,
    pub dofs: Dofs,
    pub x: &'a [f64],
    pub residual: &'a [f64],
}

/// The end of a march: the state at the last time reached and every accepted step.
pub struct Marched {
    /// `converged`: the end time was reached.
    pub solved: Solved,
    pub times: Vec<TimeRow>,
    pub t: f64,
}

/// Boundary values that change with time: called with the time of a step before it is solved.
pub type BoundaryHook<'a> = &'a mut dyn FnMut(f64, &mut Setup);

/// What a march listens to and may change.
pub struct Hooks<'a> {
    /// Every Newton iteration (return false to stop).
    pub iter: &'a mut dyn FnMut(&Step) -> bool,
    /// Every accepted step (return false to stop).
    pub step: &'a mut dyn FnMut(&TimeStep) -> bool,
    /// Boundary values that change with time: called with the time of each step before it is
    /// solved (the verification cases; models keep their boundary values and use the ramp).
    pub bc: Option<BoundaryHook<'a>>,
}

/// How much of the driving acts at time t: rising smoothly from zero over `ramp`, then all of it.
pub fn ramp(t: f64, ramp: f64) -> f64 {
    if ramp <= 0.0 || t >= ramp { 1.0 } else { 0.5 * (1.0 - (std::f64::consts::PI * t / ramp).cos()) }
}

/// The share of (corrector − predictor) that is the corrector's own error, for a BDF2 step `h`
/// after steps `h1` and `h2` (Milne's device: both errors are multiples of the third derivative).
pub fn milne(h: f64, h1: f64, h2: f64) -> f64 {
    let w = h / h1;
    let (a0, a1, a2) = ((1.0 + 2.0 * w) / (1.0 + w), -(1.0 + w), w * w / (1.0 + w));
    // The defect of the formula on x = t³/6 about the new time (x and x' are zero there).
    let c = |s: f64| s.powi(3) / 6.0;
    let defect = (a1 * c(-h) + a2 * c(-h - h1)) / h;
    let corrector = -defect * h / a0;
    let predictor = h * (h + h1) * (h + h1 + h2) / 6.0;
    corrector / (corrector + predictor)
}

/// March the flow from `start` (a state and its time; rest at t = 0 when None) to the end time of
/// `opt.time`.
/// It runs on `opt.threads` threads (every core when 0).
pub fn march(mesh: &Mesh, s: &Setup, opt: &SolverSettings, start: Option<(&State, f64)>, solver: &mut dyn LinearSolver, hooks: Hooks) -> Result<Marched, String> {
    with_threads(opt.threads, || march_on(mesh, s, opt, start, solver, hooks))
}

fn march_on(mesh: &Mesh, s: &Setup, opt: &SolverSettings, start: Option<(&State, f64)>, solver: &mut dyn LinearSolver, hooks: Hooks) -> Result<Marched, String> {
    let clock = std::time::Instant::now();
    let ts = &opt.time;
    if let Some(e) = ts.problem() {
        return Err(e.into());
    }
    let Hooks { iter: on_iter, step: on_step, mut bc } = hooks;
    let (mut run, cold) = prepare_with(mesh, s, true)?;
    describe(&run, solver);
    let d = run.d;
    let mut stats = Stats { unknowns: run.fr.n, nonzeros: run.jac.nnz(), linear_solver: solver.name(), ..Default::default() };
    let (mut x, t0) = match start {
        Some((st, t)) if st.u.len() == d.nn && st.p.len() == d.nv && (!d.heat || st.t.len() == d.nn) => (st.to_vec(d), t),
        _ => {
            // Rest at the starting temperature (the reference one unless set), with no driving yet.
            let mut x = cold;
            for v in x[..2 * d.nn].iter_mut() { *v = 0.0; }
            if d.heat && ts.start_temperature > 0.0 {
                for i in 0..d.nn { x[d.t(i)] = ts.start_temperature; }
            }
            (x, 0.0)
        }
    };
    // A heating ramp: fixed temperatures and fluxes rise from the starting temperature.
    if d.heat && ts.ramp > 0.0 {
        Arc::make_mut(&mut run.s).heat_from = Some(if ts.start_temperature > 0.0 { ts.start_temperature } else { s.t_ref });
        // From rest, the boundaries start where the ramp starts.
        if start.is_none() || t0 == 0.0 {
            run.fix(&mut x, ramp(t0, ts.ramp));
        }
    }
    // Nothing drives the cold start (a hot body cooling): the starting state sets the scale.
    if run.scale.iter().all(|v| *v == 0.0) {
        let r0 = assemble_with(Some(&run.plan), mesh, &run.s, d, &x, Load(1.0), false, None);
        run.scaled(&r0, &x, true);
        if run.scale.iter().all(|v| *v == 0.0) {
            return Err("Nothing drives the flow: the fluid at rest already satisfies every equation, and the starting state too.".into());
        }
    }
    run.freeze = true;
    let end = ts.end;
    if t0 >= end * (1.0 - 1e-12) {
        return Err("The flow has already reached the end time: set a later end time to carry on.".into());
    }
    let span = end - t0;
    let mut dt = if ts.step > 0.0 { ts.step } else if ts.adaptive { span * 1e-4 } else { span / 200.0 };
    let dt_min = span * 1e-12;
    let dt_max = if ts.max_step > 0.0 { ts.max_step } else { span / 100.0 };
    if ts.adaptive { dt = dt.min(dt_max); }
    // The accepted states, newest first: (time, unknowns), at most three.
    let mut past: Vec<(f64, Vec<f64>)> = vec![(t0, x.clone())];
    let mut times: Vec<TimeRow> = vec![];
    let mut r = assemble_with(Some(&run.plan), mesh, &run.s, d, &x, Load(ramp(t0, ts.ramp)), false, None);
    // The residual at the last accepted state: at fixed unknowns, the reactions (forces, heat flows).
    let mut r_ok = r.clone();
    let mut t = t0;
    let mut rejected = 0u32;
    // The largest temperature difference seen, for the error of the temperature.
    let mut dtemp = 0.0f64;
    let mut message = String::new();
    let mut stopped = false;
    // Each step's equations are solved well past the error the step itself makes: to a
    // thousandth of the accuracy asked for (steps chosen for accuracy), or to the solver's
    // tolerance (fixed steps).
    let tol = if ts.adaptive { opt.tol.max(1e-3 * ts.accuracy) } else { opt.tol };
    let max_iter = opt.max_iter.min(25);
    // Factors of an earlier Jacobian are at hand for chord steps.
    let mut have = false;
    while t < end - dt_min {
        if times.len() as u32 >= ts.max_steps {
            message = format!("Stopped at the most steps allowed ({}), at t = {}.", ts.max_steps, short(t));
            break;
        }
        // Land on the end time without a sliver of a last step.
        if t + dt > end || end - (t + dt) < 0.2 * dt {
            dt = end - t;
        }
        let tn = t + dt;
        // The backward difference formula: first order at the first step, second after.
        let (a0, hist) = match past.get(1) {
            Some((t1, x1)) => {
                let w = dt / (past[0].0 - t1);
                let a0 = (1.0 + 2.0 * w) / ((1.0 + w) * dt);
                let (c0, c1) = (-(1.0 + w) / dt, w * w / ((1.0 + w) * dt));
                (a0, past[0].1.iter().zip(x1).map(|(p, q)| c0 * p + c1 * q).collect::<Vec<f64>>())
            }
            None => (1.0 / dt, past[0].1.iter().map(|p| -p / dt).collect()),
        };
        // The predictor: the polynomial through the accepted states, at the new time.
        let pred: Vec<f64> = match past.len() {
            1 => past[0].1.clone(),
            2 => { let (ta, tb) = (past[0].0, past[1].0); let f = (tn - ta) / (ta - tb); past[0].1.iter().zip(&past[1].1).map(|(a, b)| a + f * (a - b)).collect() }
            _ => {
                let (ta, tb, tc) = (past[0].0, past[1].0, past[2].0);
                let la = (tn - tb) * (tn - tc) / ((ta - tb) * (ta - tc));
                let lb = (tn - ta) * (tn - tc) / ((tb - ta) * (tb - tc));
                let lc = (tn - ta) * (tn - tb) / ((tc - ta) * (tc - tb));
                (0..x.len()).map(|i| la * past[0].1[i] + lb * past[1].1[i] + lc * past[2].1[i]).collect()
            }
        };
        {
            let s = Arc::make_mut(&mut run.s);
            s.inertia = Some(Inertia { a0, hist });
            if let Some(f) = bc.as_mut() { f(tn, s); }
        }
        let iter0 = run.iter;
        let mut xt = pred.clone();
        let lam = ramp(tn, ts.ramp);
        let out = step_solve(&mut run, &mut xt, &mut r, lam, tol, max_iter, solver, &mut have, on_iter)?;
        match out {
            End::Stopped => { stopped = true; break; }
            End::Failed(why) => {
                rejected += 1;
                have = false;
                dt *= 0.25;
                if dt < dt_min || rejected > 40 {
                    message = format!("Stopped at t = {}: a step would not converge ({why}).", short(t));
                    break;
                }
                continue;
            }
            End::Converged => {}
        }
        // The error of the step, from the predictor (once three states are known).
        let mut error = 0.0;
        if past.len() >= 3 && ts.adaptive {
            let k = milne(dt, past[0].0 - past[1].0, past[1].0 - past[2].0);
            let (mut eu, mut et, mut count) = (0.0, 0.0, 0usize);
            for n in 0..d.nn {
                for c in 0..2 {
                    let i = d.u(n, c);
                    if run.fr.map[i] != usize::MAX { eu += (k * (xt[i] - pred[i])).powi(2); }
                }
                if d.heat {
                    let i = d.t(n);
                    if run.fr.map[i] != usize::MAX { et += (k * (xt[i] - pred[i])).powi(2); }
                    dtemp = dtemp.max((xt[i] - s.t_ref).abs());
                }
                count += 1;
            }
            let count = count.max(1) as f64;
            let ue = if run.umax > 0.0 { (eu / count).sqrt() / run.umax } else { 0.0 };
            let te = if dtemp > 0.0 { (et / count).sqrt() / dtemp } else { 0.0 };
            error = ue.max(te) / ts.accuracy;
            if error > 1.0 && dt > dt_min * 10.0 {
                rejected += 1;
                dt *= (0.9 * error.powf(-1.0 / 3.0)).clamp(0.2, 0.9);
                continue;
            }
        }
        t = tn;
        x = xt;
        let row = TimeRow { step: times.len() as u32 + 1, t, dt, iters: run.iter - iter0, error, rejected };
        rejected = 0;
        r_ok = r.clone();
        times.push(row);
        past.insert(0, (t, x.clone()));
        past.truncate(3);
        if !on_step(&TimeStep { row, dofs: d, x: &x, residual: &r }) {
            stopped = true;
            break;
        }
        if ts.adaptive && past.len() >= 3 {
            let f = if error > 0.0 { 0.9 * error.powf(-1.0 / 3.0) } else { 2.0 };
            dt = (dt * f.clamp(0.2, 2.0)).min(dt_max);
        }
    }
    let reached = t >= end - dt_min;
    if message.is_empty() {
        message = if stopped {
            format!("Stopped at t = {} after {} steps. Solve again to carry on from here.", short(t), times.len())
        } else {
            format!("Reached t = {} in {} steps.", short(t), times.len())
        };
    }
    stats.steps = times.len() as u32;
    stats.seconds = clock.elapsed().as_secs_f64();
    let mut solved = Solved { state: State::from_vec(d, &x), x, residual: r_ok, dofs: d, converged: reached, stopped, history: std::mem::take(&mut run.history), message, stats };
    linear_note(&mut solved, solver);
    Ok(Marched { solved, times, t })
}

/// One step's nonlinear solve: Newton's method from the predicted state, reusing the factors of
/// an earlier Jacobian (a chord step) while they keep the residual falling fast, and factoring
/// afresh when they do not. Over a short step the Jacobian changes little, so most iterations
/// need no new factorisation, by far the dearest part of a step.
#[allow(clippy::too_many_arguments)]
fn step_solve(run: &mut Run, x: &mut Vec<f64>, r: &mut Vec<f64>, lam: f64, tol: f64, max_iter: u32, solver: &mut dyn LinearSolver, have: &mut bool, on: &mut dyn FnMut(&Step) -> bool) -> Result<End, String> {
    let (mesh, d) = (run.mesh, run.d);
    let s = run.s.clone();
    run.fix(x, lam);
    *r = assemble_with(Some(&run.plan), mesh, &s, d, x, Load(lam), false, None);
    let mut fresh_next = !*have;
    let merit_of = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    for it in 0..=max_iter {
        let sc = run.scaled(r, x, true);
        let merit = merit_of(sc);
        if !merit.is_finite() {
            return Ok(End::Failed("the numbers grew without limit".into()));
        }
        let row = Row { iter: run.iter, kind: if it == 0 { "Picard" } else { "Newton" }, load: lam, momentum: sc[0], continuity: sc[1], energy: sc[2], turbulence: run.turb };
        run.history.push(row);
        if !on(&Step { row, dofs: d, x, residual: r }) {
            return Ok(End::Stopped);
        }
        if row.worst() <= tol {
            return Ok(End::Converged);
        }
        if it == max_iter {
            break;
        }
        run.iter += 1;
        let b: Vec<f64> = run.fr.fold(r, &s).into_iter().map(|v| -v).collect();
        let mut fresh = fresh_next;
        let mut dx = if fresh { None } else { solver.again(&b) };
        if dx.is_none() {
            assemble_with(Some(&run.plan), mesh, &s, d, x, Load(lam), true, Some((&mut run.jac, &run.fr)));
            if solver.wants_pressure() {
                solver.pressure(pressure_operators(mesh, &s, d, x, &run.fr));
            }
            dx = Some(solver.solve(&run.jac, &b)?);
            fresh = true;
            *have = true;
        }
        let dx = dx.expect("set above");
        let step = |a: f64, run: &Run| -> Vec<f64> {
            let fr = &run.fr;
            let mut y: Vec<f64> = x.iter().enumerate().map(|(i, v)| if fr.map[i] != usize::MAX { v + a * dx[fr.map[i]] } else { *v }).collect();
            fr.apply(&mut y, &s, lam);
            y
        };
        // A full step; with fresh factors, halved until the residual falls.
        let mut a = 1.0;
        let mut taken = false;
        for _ in 0..(if fresh { 6 } else { 1 }) {
            let xt = step(a, run);
            let rt = assemble_with(Some(&run.plan), mesh, &s, d, &xt, Load(lam), false, None);
            let mt = merit_of(run.scaled(&rt, &xt, false));
            if mt.is_finite() && (mt < merit || merit < 1e-11) {
                // Slow progress with old factors: factor afresh next time.
                fresh_next = !fresh && mt > 0.25 * merit;
                *x = xt;
                *r = rt;
                taken = true;
                break;
            }
            a *= 0.5;
        }
        if !taken {
            if fresh {
                return Ok(End::Failed("Newton's steps stopped making progress".into()));
            }
            fresh_next = true;
        }
    }
    Ok(End::Failed(format!("the step did not converge in {max_iter} iterations")))
}

/// A time in seconds, short.
fn short(t: f64) -> String {
    if t != 0.0 && t.abs() < 1e-3 { return format!("{t:.3e} s"); }
    let s = format!("{:.4}", t);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} s")
}
