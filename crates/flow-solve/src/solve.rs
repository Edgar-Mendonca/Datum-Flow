//! The nonlinear solve: a few Picard iterations (robust, slow), then Newton with a line search
//! (fast near the answer). If that fails, or when asked, the driving is raised in steps from a
//! gentle flow (continuation in the Reynolds or Rayleigh number), each step starting from the last.

use crate::assemble::{assemble_with, free, mass_diagonal, pattern, pressure_operators, Dofs, Free, Load};
use crate::setup::Setup;
use crate::par::{with_threads, Plan};
use crate::sparse::{Blocks, Csc, LinearSolver};
use flow_core::model::{Continuation, SolverSettings};
use flow_mesh::Mesh;
use serde::Serialize;

/// The solution as fields: velocity per node, pressure per corner node, temperature per node
/// (empty without heat).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    pub u: Vec<[f64; 2]>,
    pub p: Vec<f64>,
    pub t: Vec<f64>,
    /// With the Spalart–Allmaras model (0.2.15): its variable ν̃, the eddy viscosity ν_t (both
    /// m²/s) and the distance to the nearest wall (m) at every node; empty when laminar.
    pub nt: Vec<f64>,
    pub nut: Vec<f64>,
    pub wall: Vec<f64>,
}

impl State {
    pub fn from_vec(d: Dofs, x: &[f64]) -> State {
        State {
            u: (0..d.nn).map(|i| [x[d.u(i, 0)], x[d.u(i, 1)]]).collect(),
            p: (0..d.nv).map(|i| x[d.p(i)]).collect(),
            t: if d.heat { (0..d.nn).map(|i| x[d.t(i)]).collect() } else { vec![] },
            ..Default::default()
        }
    }
    pub fn to_vec(&self, d: Dofs) -> Vec<f64> {
        let mut x = vec![0.0; d.n()];
        for i in 0..d.nn.min(self.u.len()) {
            x[d.u(i, 0)] = self.u[i][0];
            x[d.u(i, 1)] = self.u[i][1];
        }
        for i in 0..d.nv.min(self.p.len()) {
            x[d.p(i)] = self.p[i];
        }
        if d.heat {
            for i in 0..d.nn.min(self.t.len()) {
                x[d.t(i)] = self.t[i];
            }
        }
        x
    }
}

/// One line of the convergence history: residuals scaled by their largest value so far.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Row {
    pub iter: u32,
    /// "Picard" or "Newton".
    pub kind: &'static str,
    /// Share of the full driving applied (1 unless continuation is stepping up).
    pub load: f64,
    pub momentum: f64,
    pub continuity: f64,
    pub energy: f64,
    /// The turbulence model's residual, scaled by its largest so far (0.2.15; 0 when laminar).
    pub turbulence: f64,
}
impl Row {
    pub fn worst(&self) -> f64 { self.momentum.max(self.continuity).max(self.energy) }
}

/// What the caller sees after every iteration; return false from the callback to stop.
pub struct Step<'a> {
    pub row: Row,
    pub dofs: Dofs,
    /// The current solution vector and the residual of every equation (reactions at fixed unknowns).
    pub x: &'a [f64],
    pub residual: &'a [f64],
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub unknowns: usize,
    pub nonzeros: usize,
    pub seconds: f64,
    pub linear_solver: &'static str,
    /// Continuation steps taken (0 = solved directly).
    pub steps: u32,
    /// Iterations of the iterative linear solver over the whole solve, and the systems it solved
    /// (both 0 with the direct solver) (0.2.9).
    pub linear_iterations: u64,
    pub linear_solves: u32,
    /// Threads the assembly and the linear solves used (0.2.10).
    pub threads: u32,
}

#[derive(Clone, Debug)]
pub struct Solved {
    pub state: State,
    pub x: Vec<f64>,
    /// The residual of every equation at the answer; at fixed unknowns it is the reaction.
    pub residual: Vec<f64>,
    pub dofs: Dofs,
    pub converged: bool,
    /// The user stopped it.
    pub stopped: bool,
    pub history: Vec<Row>,
    /// Why it ended as it did, in plain words.
    pub message: String,
    pub stats: Stats,
}

pub(crate) enum End {
    Converged,
    Stopped,
    /// Ran out of iterations or stalled; the text says which.
    Failed(String),
}

pub(crate) struct Run<'a> {
    pub(crate) mesh: &'a Mesh,
    /// The problem; a time step swaps in its own copy (with the step's inertia).
    pub(crate) s: std::sync::Arc<Setup>,
    pub(crate) d: Dofs,
    pub(crate) fr: Free,
    pub(crate) jac: Csc,
    /// How the assembly is shared over the threads (0.2.10).
    pub(crate) plan: Plan,
    /// Largest norm of each block of the residual seen so far: the scale of "converged".
    pub(crate) scale: [f64; 3],
    /// ‖lumped corner areas‖ / L: times a speed, the continuity residual of a flow whose
    /// divergence is as large as speed / L (L = √area). The continuity scale never falls below it.
    weight: f64,
    len: f64,
    /// Largest speed seen so far.
    pub(crate) umax: f64,
    pub(crate) history: Vec<Row>,
    pub(crate) iter: u32,
    /// Keep the scale of "converged" as it is (time steps: their large early inertia must not
    /// loosen the tolerance of later steps).
    pub(crate) freeze: bool,
    /// The turbulence model's last scaled residual, for the rows (0.2.15).
    pub(crate) turb: f64,
}

impl Run<'_> {
    fn norms(&self, r: &[f64]) -> [f64; 3] {
        let mut n = [0.0f64; 3];
        for (k, v) in self.fr.fold(r, &self.s).iter().enumerate() {
            n[self.fr.block[k] as usize] += v * v;
        }
        n.map(f64::sqrt)
    }
    pub(crate) fn scaled(&mut self, r: &[f64], x: &[f64], grow: bool) -> [f64; 3] {
        let d = self.d;
        let mut n = self.norms(r);
        if grow {
            self.umax = x[..2 * d.nn].chunks(2).fold(self.umax, |m, u| m.max(u[0].hypot(u[1])));
            if !self.freeze {
                for b in 0..3 {
                    self.scale[b] = self.scale[b].max(n[b]);
                }
            }
            // A fluid starting at rest has no continuity residual at all: measure it against the
            // speeds that then appear, not against round-off.
            self.scale[1] = self.scale[1].max(self.umax * self.weight);
        }
        if d.heat {
            // An energy residual at the level of round-off of the absolute temperatures is zero.
            let tmax = x[2 * d.nn + d.nv..].iter().fold(0.0f64, |m, t| m.max(t.abs()));
            if n[2] <= 1e-12 * (self.s.k + self.s.rho * self.s.cp * self.umax * self.len) * tmax * (d.nn as f64).sqrt() {
                n[2] = 0.0;
            }
        }
        [0, 1, 2].map(|b| if self.scale[b] > 0.0 { n[b] / self.scale[b] } else { 0.0 })
    }
    /// Set the fixed unknowns of `x` for a share `lam` of the driving.
    pub(crate) fn fix(&self, x: &mut [f64], lam: f64) {
        let d = self.d;
        for (i, v) in self.s.vel.iter().enumerate() {
            if let Some(v) = v { x[i] = v * lam; }
        }
        if let Some(p) = self.s.pin { x[d.p(p)] = 0.0; }
        if d.heat {
            for (i, t) in self.s.temp.iter().enumerate() {
                if let Some(t) = t { x[d.t(i)] = match self.s.heat_from { Some(t0) => t0 + lam * (t - t0), None => *t }; }
            }
        }
        self.fr.apply(x, &self.s, lam);
    }

    /// Iterate at one load level until the scaled residual is under `tol`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn level(&mut self, x: &mut Vec<f64>, r: &mut Vec<f64>, lam: f64, tol: f64, max_iter: u32, picard: u32, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<End, String> {
        let (mesh, d) = (self.mesh, self.d);
        let s0 = self.s.clone();
        let s = &*s0;
        self.fix(x, lam);
        *r = assemble_with(Some(&self.plan), mesh, s, d, x, Load(lam), false, None);
        let mut force_picard = 0u32;
        let mut stalls = 0u32;
        let mut first = f64::NAN;
        for it in 0..=max_iter {
            let sc = self.scaled(r, x, true);
            let merit = (sc[0] * sc[0] + sc[1] * sc[1] + sc[2] * sc[2]).sqrt();
            if !merit.is_finite() {
                return Ok(End::Failed("the numbers grew without limit".into()));
            }
            if first.is_nan() { first = merit; }
            let newton = it >= picard && force_picard == 0;
            let row = Row { iter: self.iter, kind: if it == 0 || !newton { "Picard" } else { "Newton" }, load: lam, momentum: sc[0], continuity: sc[1], energy: sc[2], turbulence: self.turb };
            self.history.push(row);
            if !on(&Step { row, dofs: d, x, residual: r }) {
                return Ok(End::Stopped);
            }
            if row.worst() <= tol {
                return Ok(End::Converged);
            }
            if it == max_iter {
                break;
            }
            self.iter += 1;
            assemble_with(Some(&self.plan), mesh, s, d, x, Load(lam), newton, Some((&mut self.jac, &self.fr)));
            let b: Vec<f64> = self.fr.fold(r, s).into_iter().map(|v| -v).collect();
            if solver.wants_pressure() {
                solver.pressure(pressure_operators(mesh, s, d, x, &self.fr));
            }
            let dx = solver.solve(&self.jac, &b)?;
            let step = |x: &[f64], a: f64, fr: &Free| -> Vec<f64> {
                let mut y: Vec<f64> = x.iter().enumerate().map(|(i, v)| if fr.map[i] != usize::MAX { v + a * dx[fr.map[i]] } else { *v }).collect();
                fr.apply(&mut y, s, lam);
                y
            };
            if !newton {
                force_picard = force_picard.saturating_sub(1);
                *x = step(x, 1.0, &self.fr);
                *r = assemble_with(Some(&self.plan), mesh, s, d, x, Load(lam), false, None);
                continue;
            }
            // Newton with a backtracking line search on the scaled residual.
            let mut taken = false;
            let mut a = 1.0;
            for _ in 0..6 {
                let xt = step(x, a, &self.fr);
                let rt = assemble_with(Some(&self.plan), mesh, s, d, &xt, Load(lam), false, None);
                let st = self.scaled(&rt, &xt, false);
                let mt = (st[0] * st[0] + st[1] * st[1] + st[2] * st[2]).sqrt();
                // Near round-off the residual cannot fall further: a full step is as good as it gets.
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

/// The parts every solve starts from: the free unknowns, the Jacobian's pattern, and the scale
/// of "converged" set by the cold start (fluid at rest at the reference temperature, full
/// driving). Returns the run and the cold start.
pub(crate) fn prepare<'a>(mesh: &'a Mesh, s: &Setup) -> Result<(Run<'a>, Vec<f64>), String> {
    prepare_with(mesh, s, false)
}

/// `prepare`, optionally accepting a cold start that nothing drives (in time, the starting state
/// may drive the flow: a hot body cooling).
pub(crate) fn prepare_with<'a>(mesh: &'a Mesh, s: &Setup, idle: bool) -> Result<(Run<'a>, Vec<f64>), String> {
    let d = Dofs::of(mesh, s.heat);
    if s.vel.len() != 2 * d.nn || s.temp.len() != d.nn {
        return Err("The mesh has changed since the boundaries were set up; mesh again.".into());
    }
    let fr = free(d, s);
    let jac = pattern(mesh, d, &fr);
    let plan = Plan::new(mesh, d, &fr, &jac);
    let mut lumped = vec![0.0f64; d.nv];
    for t in &mesh.tris {
        let p = [mesh.nodes[t[0] as usize], mesh.nodes[t[1] as usize], mesh.nodes[t[2] as usize]];
        let a = 0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs();
        for k in 0..3 { lumped[t[k] as usize] += a / 3.0; }
    }
    let len = lumped.iter().sum::<f64>().sqrt().max(1e-300);
    let weight = lumped.iter().map(|a| a * a).sum::<f64>().sqrt() / len;
    let mut run = Run { mesh, s: std::sync::Arc::new(s.clone()), d, fr, jac, plan, scale: [0.0; 3], weight, len, umax: 0.0, history: vec![], iter: 0, freeze: false, turb: 0.0 };
    // The cold start: fluid at rest at the reference temperature. Its residual at full driving
    // sets the scale every later residual is measured against.
    let mut cold = vec![0.0; d.n()];
    if d.heat {
        for i in 0..d.nn { cold[d.t(i)] = s.t_ref; }
    }
    run.fix(&mut cold, 1.0);
    let r_cold = assemble_with(Some(&run.plan), mesh, s, d, &cold, Load(1.0), false, None);
    run.scaled(&r_cold, &cold, true);
    if !idle && run.scale.iter().all(|v| *v == 0.0) {
        return Err("Nothing drives the flow: the fluid at rest already satisfies every equation.".into());
    }
    Ok((run, cold))
}

/// Tell the linear solver which unknown each row of the run's systems is.
pub(crate) fn describe(run: &Run, solver: &mut dyn LinearSolver) {
    let mass = mass_diagonal(run.mesh, &run.s, run.d, &run.fr);
    solver.structure(&Blocks { block: &run.fr.block, mass: &mass, nnz: run.jac.nnz(), three: false });
}

/// Say in the stats and the message which linear solver was used and what it took.
pub(crate) fn linear_note(out: &mut Solved, solver: &dyn LinearSolver) {
    note_linear(&mut out.message, &mut out.stats, solver);
}

/// The same for any solve's message and stats (2D or 3D).
pub(crate) fn note_linear(message: &mut String, stats: &mut Stats, solver: &dyn LinearSolver) {
    let r = solver.report();
    let threads = rayon::current_num_threads();
    stats.threads = threads as u32;
    stats.linear_solver = solver.name();
    stats.linear_iterations = r.iterations;
    stats.linear_solves = r.solves;
    if r.solves > 0 {
        let each = r.iterations as f64 / r.solves as f64;
        message.push_str(&format!(" Linear solver: GMRES, {} iteration{} over {} system{} (about {:.0} each).", r.iterations, if r.iterations == 1 { "" } else { "s" }, r.solves, if r.solves == 1 { "" } else { "s" }, each));
    }
    if r.fallbacks > 0 {
        message.push_str(&format!(" GMRES did not converge for {} system{}; the direct solver solved {} instead.", r.fallbacks, if r.fallbacks == 1 { "" } else { "s" }, if r.fallbacks == 1 { "it" } else { "them" }));
    }
    message.push_str(&format!(" Solved on {threads} thread{}.", if threads == 1 { "" } else { "s" }));
}

/// Solve the problem on the mesh. `start` continues from an earlier answer (resume, or a nearby
/// case). `on` is called after every iteration and stops the solve by returning false.
/// It runs on `opt.threads` threads (every core when 0), and says how many in its message.
pub fn solve(mesh: &Mesh, s: &Setup, opt: &SolverSettings, start: Option<&State>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<Solved, String> {
    with_threads(opt.threads, || {
        let mut out = solve_levels(mesh, s, opt, start, solver, on)?;
        linear_note(&mut out, solver);
        Ok(out)
    })
}

pub(crate) fn solve_levels(mesh: &Mesh, s: &Setup, opt: &SolverSettings, start: Option<&State>, solver: &mut dyn LinearSolver, on: &mut dyn FnMut(&Step) -> bool) -> Result<Solved, String> {
    let t0 = std::time::Instant::now();
    let d = Dofs::of(mesh, s.heat);
    let (mut run, cold) = prepare(mesh, s)?;
    describe(&run, solver);
    let mut stats = Stats { unknowns: run.fr.n, nonzeros: run.jac.nnz(), linear_solver: solver.name(), ..Default::default() };
    let mut x = match start {
        Some(st) if st.u.len() == d.nn && st.p.len() == d.nv && (!d.heat || st.t.len() == d.nn) => st.to_vec(d),
        _ => cold.clone(),
    };
    let mut r = vec![];
    let finish = |run: Run, x: Vec<f64>, r: Vec<f64>, converged: bool, stopped: bool, message: String, mut stats: Stats| {
        stats.seconds = t0.elapsed().as_secs_f64();
        Solved { state: State::from_vec(d, &x), x, residual: r, dofs: d, converged, stopped, history: run.history, message, stats }
    };
    let mut why = String::new();
    if opt.continuation != Continuation::Always {
        match run.level(&mut x, &mut r, 1.0, opt.tol, opt.max_iter, opt.picard, solver, on) {
            Ok(End::Converged) => { let n = run.iter; return Ok(finish(run, x, r, true, false, format!("Converged in {n} iteration{}.", if n == 1 { "" } else { "s" }), stats)); }
            Ok(End::Stopped) => return Ok(finish(run, x, r, false, true, "Stopped before it converged. Solve again to carry on from here.".into(), stats)),
            Ok(End::Failed(e)) | Err(e) => why = e,
        }
        if opt.continuation == Continuation::Off {
            return Ok(finish(run, x, r, false, false, format!("Did not converge: {why}."), stats));
        }
    }
    // Continuation: from a tenth of the driving up to all of it, each level starting from the last.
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
                    let n = run.iter;
                    let steps = stats.steps;
                    return Ok(finish(run, good, r, true, false, format!("Converged in {n} iterations, raising the flow in {steps} steps."), stats));
                }
                lam = (lam * factor).min(1.0);
                factor = (factor * 1.25).min(4.0);
            }
            Ok(End::Stopped) => return Ok(finish(run, xt, r, false, true, "Stopped before it converged. Solve again to carry on from here.".into(), stats)),
            Ok(End::Failed(e)) | Err(e) => {
                why = e;
                // Half the step (in ratio), from the last level that worked.
                let next = if lam_good > 0.0 { (lam_good * lam).sqrt() } else { lam * 0.25 };
                factor = 1.0 + (factor - 1.0) * 0.5;
                if (lam_good > 0.0 && next / lam_good < 1.03) || next < 1e-4 {
                    break;
                }
                lam = next;
            }
        }
    }
    // Leave the best answer found (a gentler flow) so the user can see where it struggles.
    let mut x = good;
    run.fix(&mut x, lam_good.max(0.0));
    let r = assemble_with(Some(&run.plan), mesh, s, d, &x, Load(lam_good), false, None);
    let reached = if lam_good > 0.0 { format!(" The view shows the flow at {:.0}% of the speed or heating asked for.", lam_good * 100.0) } else { String::new() };
    Ok(finish(run, x, r, false, false, format!("Did not converge: {why}.{reached}"), stats))
}
