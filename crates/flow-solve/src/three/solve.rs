//! The 3D nonlinear solve (0.2.12), as in 2D (`crate::solve`): a few Picard iterations, then Newton
//! with a backtracking line search on the scaled residual; on failure, continuation from a tenth of
//! the driving up to all of it. The momentum and continuity residuals are each scaled by their
//! largest value so far (from the fluid at rest), continuity never by less than the largest speed
//! times ‖lumped corner volumes‖ / L.

use super::assemble::{assemble3, mass_diagonal3, pattern, Free3};
use super::par::Plan3;
use super::{Dofs3, Setup3, State3};
use crate::par::with_threads;
use crate::solve::{Row, Stats};
use crate::sparse::{Blocks, Csc, LinearSolver};
use flow_core::model::{Continuation, SolverSettings};
use flow_mesh::three::Mesh3;

/// What the caller sees after every iteration; return false from the callback to stop.
pub struct Step3<'a> {
    pub row: Row,
    pub dofs: Dofs3,
    pub x: &'a [f64],
    pub residual: &'a [f64],
}

#[derive(Clone, Debug)]
pub struct Solved3 {
    pub state: State3,
    pub x: Vec<f64>,
    /// The residual of every equation at the answer; at fixed unknowns it is the reaction.
    pub residual: Vec<f64>,
    pub dofs: Dofs3,
    pub converged: bool,
    pub stopped: bool,
    pub history: Vec<Row>,
    pub message: String,
    pub stats: Stats,
}

enum End {
    Converged,
    Stopped,
    Failed(String),
}

struct Run<'a> {
    m: &'a Mesh3,
    s: &'a Setup3,
    d: Dofs3,
    fr: Free3,
    jac: Csc,
    plan: Plan3,
    scale: [f64; 2],
    weight: f64,
    umax: f64,
    history: Vec<Row>,
    iter: u32,
}

impl Run<'_> {
    fn scaled(&mut self, r: &[f64], x: &[f64], grow: bool) -> [f64; 2] {
        let mut n = [0.0f64; 2];
        for (k, v) in self.fr.fold(r).iter().enumerate() {
            n[self.fr.block[k] as usize] += v * v;
        }
        let n = n.map(f64::sqrt);
        if grow {
            self.umax = x[..3 * self.d.nn].chunks(3).fold(self.umax, |m, u| m.max((u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt()));
            for b in 0..2 {
                self.scale[b] = self.scale[b].max(n[b]);
            }
            self.scale[1] = self.scale[1].max(self.umax * self.weight);
        }
        [0, 1].map(|b| if self.scale[b] > 0.0 { n[b] / self.scale[b] } else { 0.0 })
    }
    fn fix(&self, x: &mut [f64], lam: f64) {
        for (i, v) in self.s.vel.iter().enumerate() {
            if let Some(v) = v {
                x[i] = v * lam;
            }
        }
        if let Some(p) = self.s.pin {
            x[self.d.p(p)] = 0.0;
        }
    }
    fn res(&self, x: &[f64], lam: f64) -> Vec<f64> {
        assemble3(Some(&self.plan), self.m, self.s, self.d, x, lam, false, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn level(&mut self, x: &mut Vec<f64>, r: &mut Vec<f64>, lam: f64, tol: f64, max_iter: u32, picard: u32, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step3) -> bool) -> Result<End, String> {
        self.fix(x, lam);
        *r = self.res(x, lam);
        let (mut force_picard, mut stalls, mut first) = (0u32, 0u32, f64::NAN);
        for it in 0..=max_iter {
            let sc = self.scaled(r, x, true);
            let merit = sc[0].hypot(sc[1]);
            if !merit.is_finite() {
                return Ok(End::Failed("the numbers grew without limit".into()));
            }
            if first.is_nan() {
                first = merit;
            }
            let newton = it >= picard && force_picard == 0;
            let row = Row { iter: self.iter, kind: if it == 0 || !newton { "Picard" } else { "Newton" }, load: lam, momentum: sc[0], continuity: sc[1], energy: 0.0, turbulence: 0.0 };
            self.history.push(row);
            if !on(&Step3 { row, dofs: self.d, x, residual: r }) {
                return Ok(End::Stopped);
            }
            if row.worst() <= tol {
                return Ok(End::Converged);
            }
            if it == max_iter {
                break;
            }
            self.iter += 1;
            assemble3(Some(&self.plan), self.m, self.s, self.d, x, lam, newton, Some((&mut self.jac, &self.fr)));
            let b: Vec<f64> = self.fr.fold(r).into_iter().map(|v| -v).collect();
            // No pressure convection–diffusion operators in 3D: the iterative solver's Schur
            // complement is then the scaled least-squares commutator (measured: far fewer
            // iterations on the 3D duct, see `docs/MEMORY.md`).
            let dx = solver.solve(&self.jac, &b)?;
            let step = |map: &[usize], x: &[f64], a: f64| -> Vec<f64> { x.iter().enumerate().map(|(i, v)| if map[i] != usize::MAX { v + a * dx[map[i]] } else { *v }).collect() };
            if !newton {
                force_picard = force_picard.saturating_sub(1);
                *x = step(&self.fr.map, x, 1.0);
                *r = self.res(x, lam);
                continue;
            }
            let (mut taken, mut a) = (false, 1.0);
            for _ in 0..6 {
                let xt = step(&self.fr.map, x, a);
                let rt = self.res(&xt, lam);
                let st = self.scaled(&rt, &xt, false);
                let mt = st[0].hypot(st[1]);
                if mt.is_finite() && (mt < (1.0 - 1e-4 * a) * merit || (a == 1.0 && merit < 1e-11)) {
                    *x = xt;
                    *r = rt;
                    taken = true;
                    break;
                }
                a *= 0.5;
            }
            if !taken {
                stalls += 1;
                if stalls > 2 {
                    return Ok(End::Failed("Newton's steps stopped making progress".into()));
                }
                force_picard = 2;
            }
        }
        Ok(End::Failed(format!("the residual fell by {:.0e} in {max_iter} iterations but did not reach the tolerance", (self.history.last().map(|h| h.worst()).unwrap_or(1.0) / first.max(1e-300)).clamp(1e-99, 1e99))))
    }
}

/// Solve the 3D problem. `start` continues from an earlier answer; `on` hears every iteration and
/// stops the solve by returning false. Runs on `opt.threads` threads (every core when 0).
pub fn solve3(m: &Mesh3, s: &Setup3, opt: &SolverSettings, start: Option<&State3>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step3) -> bool) -> Result<Solved3, String> {
    with_threads(opt.threads, || {
        let mut out = levels(m, s, opt, start, solver, on)?;
        crate::solve::note_linear(&mut out.message, &mut out.stats, solver);
        Ok(out)
    })
}

fn levels(m: &Mesh3, s: &Setup3, opt: &SolverSettings, start: Option<&State3>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step3) -> bool) -> Result<Solved3, String> {
    let t0 = std::time::Instant::now();
    let d = Dofs3::of(m);
    if s.vel.len() != 3 * d.nn {
        return Err("The 3D mesh has changed since the boundaries were set up; mesh again.".into());
    }
    let fr = Free3::new(d, s);
    let jac = pattern(m, d, &fr);
    let plan = Plan3::new(m, d, &fr, &jac);
    // Lumped corner volumes: the continuity residual of a flow whose divergence is speed / L.
    let t = super::fe::table(m.per);
    let mut lumped = vec![0.0f64; d.nv];
    for e in 0..m.count() {
        let xyz = m.xyz(e);
        for q in &t.qp {
            let w = super::fe::geo(&xyz, q, t.per, t.nc).det * q.w;
            for b in 0..t.nc {
                lumped[m.el(e)[b] as usize] += w * q.l[b];
            }
        }
    }
    let len = lumped.iter().sum::<f64>().cbrt().max(1e-300);
    let weight = lumped.iter().map(|a| a * a).sum::<f64>().sqrt() / len;
    let mass = mass_diagonal3(m, d, &fr);
    solver.structure(&Blocks { block: &fr.block, mass: &mass, nnz: jac.nnz(), three: true });
    drop(mass);
    let mut stats = Stats { unknowns: fr.n, nonzeros: jac.nnz(), linear_solver: solver.name(), ..Default::default() };
    let mut run = Run { m, s, d, fr, jac, plan, scale: [0.0; 2], weight, umax: 0.0, history: vec![], iter: 0 };
    let mut cold = vec![0.0; d.n()];
    run.fix(&mut cold, 1.0);
    let rc = run.res(&cold, 1.0);
    run.scaled(&rc, &cold, true);
    if run.scale.iter().all(|v| *v == 0.0) {
        return Err("Nothing drives the flow: the fluid at rest already satisfies every equation.".into());
    }
    let mut x = match start {
        Some(st) if st.u.len() == d.nn && st.p.len() == d.nv => st.to_vec(d),
        _ => cold.clone(),
    };
    let mut r = vec![];
    let finish = |run: Run, x: Vec<f64>, r: Vec<f64>, converged: bool, stopped: bool, message: String, mut stats: Stats| {
        stats.seconds = t0.elapsed().as_secs_f64();
        Solved3 { state: State3::from_vec(d, &x), x, residual: r, dofs: d, converged, stopped, history: run.history, message, stats }
    };
    let mut why = String::new();
    if opt.continuation != Continuation::Always {
        match run.level(&mut x, &mut r, 1.0, opt.tol, opt.max_iter, opt.picard, solver, on) {
            Ok(End::Converged) => {
                let n = run.iter;
                return Ok(finish(run, x, r, true, false, format!("Converged in {n} iteration{}.", if n == 1 { "" } else { "s" }), stats));
            }
            Ok(End::Stopped) => return Ok(finish(run, x, r, false, true, "Stopped before it converged. Solve again to carry on from here.".into(), stats)),
            Ok(End::Failed(e)) | Err(e) => why = e,
        }
        if opt.continuation == Continuation::Off {
            return Ok(finish(run, x, r, false, false, format!("Did not converge: {why}."), stats));
        }
    }
    let mut good = cold;
    let (mut lam_good, mut lam, mut factor) = (0.0f64, 0.1f64, 2.0f64);
    for _ in 0..40 {
        stats.steps += 1;
        let mut xt = good.clone();
        let last = lam >= 1.0;
        let tol = if last { opt.tol } else { opt.tol.max(1e-5) };
        match run.level(&mut xt, &mut r, lam, tol, opt.max_iter, opt.picard.max(2), solver, on) {
            Ok(End::Converged) => {
                good = xt;
                lam_good = lam;
                if last {
                    let (n, steps) = (run.iter, stats.steps);
                    return Ok(finish(run, good, r, true, false, format!("Converged in {n} iterations, raising the flow in {steps} steps."), stats));
                }
                lam = (lam * factor).min(1.0);
                factor = (factor * 1.25).min(4.0);
            }
            Ok(End::Stopped) => return Ok(finish(run, xt, r, false, true, "Stopped before it converged. Solve again to carry on from here.".into(), stats)),
            Ok(End::Failed(e)) | Err(e) => {
                why = e;
                let next = if lam_good > 0.0 { (lam_good * lam).sqrt() } else { lam * 0.25 };
                factor = 1.0 + (factor - 1.0) * 0.5;
                if (lam_good > 0.0 && next / lam_good < 1.03) || next < 1e-4 {
                    break;
                }
                lam = next;
            }
        }
    }
    let mut x = good;
    run.fix(&mut x, lam_good.max(0.0));
    let r = run.res(&x, lam_good);
    let reached = if lam_good > 0.0 { format!(" The view shows the flow at {:.0}% of the speed asked for.", lam_good * 100.0) } else { String::new() };
    stats.seconds = 0.0;
    Ok(finish(run, x, r, false, false, format!("Did not converge: {why}.{reached}"), stats))
}
