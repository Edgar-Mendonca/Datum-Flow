//! The iterative linear solver (0.2.9): the same models solved with GMRES and its block
//! preconditioner and with the sparse direct LU must give the same answers, and the iterations
//! it needs are recorded against the mesh size and the Reynolds number.
//!
//! Context only (not compared): Elman, Howle, Shadid, Shuttleworth & Tuminaro (2006), Tables
//! 5.3–5.4, report for the cavity at Re 100 27 iterations with pressure convection–diffusion on
//! 64 × 64 and 128 × 128 grids; their counts are for Q2–Q1 quadrilaterals, unrestarted GMRES to a
//! relative 10⁻⁶, exact solves of every block, at the last Picard step. Ours are P2–P1 triangles,
//! restarted GMRES to 10⁻⁸ (equilibrated), multigrid blocks, averaged over every Picard, Newton and
//! continuation system, so they are not comparable number for number.

use crate::cases::{failed, row};
use crate::report::Check;
use crate::run::Run;
use flow_core::examples;
use flow_core::model::{Linear, MeshSettings, Model};
use flow_post::values::sample;
use flow_solve::{solve, Auto, Setup, SparseLu};

const DIRECT: &str = "the direct solver (sparse LU), same mesh and tolerance";

/// Mesh and solve with the given linear solver.
pub fn solve_with(m: &Model, lin: Linear) -> Result<Run, String> {
    let mesh = flow_mesh::mesh(m)?;
    let setup = Setup::from_model(m, &mesh)?;
    let solved = solve(&mesh, &setup, &m.solver, None, &mut Auto::new(lin), &mut |_| true)?;
    if !solved.converged {
        return Err(solved.message);
    }
    Ok(Run { m: m.clone(), mesh, solved })
}

/// Both solves of a model.
fn pair(m: &Model) -> Result<(Run, Run), String> {
    Ok((solve_with(m, Linear::Direct)?, solve_with(m, Linear::Iterative)?))
}

/// A value read from a solved run.
type Value<'a> = (&'a str, &'a dyn Fn(&Run) -> f64);

/// Rows saying the iterative answer is the direct one: each value to 1e-8 relative, the largest
/// difference of any unknown, and that no system needed the direct solver after all.
fn same(case: &str, d: &Run, i: &Run, values: &[Value], note: &str) -> Vec<Check> {
    let mut rows: Vec<Check> = values.iter().map(|(q, f)| row(3, case, &format!("{q}, iterative against direct"), f(d), f(i), 1e-8, false, DIRECT, "exact", "")).collect();
    let scale = d.solved.x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let diff = d.solved.x.iter().zip(&i.solved.x).fold(0.0f64, |m, (p, q)| m.max((p - q).abs()));
    let st = &i.solved.stats;
    let each = st.linear_iterations as f64 / st.linear_solves.max(1) as f64;
    rows.push(row(3, case, "Largest difference of any unknown, over the largest unknown", 0.0, diff / scale, 1e-8, true, DIRECT, "exact", &format!("{note} {} unknowns; GMRES {} iterations over {} systems (about {each:.0} each).", st.unknowns, st.linear_iterations, st.linear_solves)));
    let fell = if i.solved.message.contains("direct solver solved") { 1.0 } else { 0.0 };
    rows.push(row(3, case, "Systems the iterative solver left to the direct one", 0.0, fell, 0.0, true, "every system solved by GMRES", "exact", &i.solved.message));
    rows
}

/// The lid-driven cavity at Re 100 (the cheap version for every test run: a coarse mesh).
pub fn cavity_iterative(size: f64) -> Vec<Check> {
    let case = format!("Lid-driven cavity, Re 100, iterative linear solver (mesh {size})");
    let mut m = examples::cavity(100.0);
    m.mesh.size = size;
    m.solver.tol = 1e-11;
    let (d, i) = match pair(&m) { Ok(p) => p, Err(e) => return failed(3, &case, e) };
    let psi = |r: &Run| flow_post::stream_function(&r.mesh, &r.solved.state, &mut SparseLu::default()).map(|p| flow_post::fields::extremum(&r.mesh, &p, true).0).unwrap_or(f64::NAN);
    let at = |x: f64, y: f64, c: usize| move |r: &Run| { let s = sample(&r.mesh, &r.solved.state, &r.locator(), [x, y]); [s.u, s.v][c] };
    let (u1, v1) = (at(0.5, 0.1719, 0), at(0.1563, 0.5, 1));
    same(&case, &d, &i, &[("Stream function at the centre of the main eddy", &psi), ("u on the vertical centre line at y = 0.1719", &u1), ("v on the horizontal centre line at x = 0.1563", &v1)], "Picard then Newton.")
}

/// The heated cavity at Ra 10⁴: the temperature block and buoyancy (coarse mesh).
pub fn heated_iterative() -> Vec<Check> {
    let case = "Heated cavity, Ra 1e4, iterative linear solver";
    let mut m = examples::heated_cavity(1e4);
    m.mesh.size = flow_mesh::mesh::global_size(&m) * 2.0;
    m.solver.tol = 1e-11;
    let (d, i) = match pair(&m) { Ok(p) => p, Err(e) => return failed(3, case, e) };
    same(case, &d, &i, &[("Average Nusselt number (warm wall)", &|r: &Run| r.values().nusselt(2))], "With heat: the temperature block of the preconditioner and the buoyancy coupling.")
}

/// Schäfer & Turek (1996), case 2D-1, on the example's mesh.
pub fn cylinder_iterative() -> Vec<Check> {
    let case = "Cylinder in a channel, Re 20, iterative linear solver";
    let mut m = examples::cylinder();
    m.solver.tol = 1e-11;
    let (d, i) = match pair(&m) { Ok(p) => p, Err(e) => return failed(3, case, e) };
    let dp = |r: &Run| { let l = r.locator(); sample(&r.mesh, &r.solved.state, &l, [0.15, 0.2]).pressure - sample(&r.mesh, &r.solved.state, &l, [0.25, 0.2]).pressure };
    same(case, &d, &i, &[("Drag coefficient", &|r: &Run| r.values().drag_lift(6)[0] * 500.0), ("Lift coefficient", &|r: &Run| r.values().drag_lift(6)[1] * 500.0), ("Pressure difference, front to back (Pa)", &dp)], "The benchmark's own rows check these values against Schäfer & Turek; here the iterative path must reproduce the direct one.")
}

/// GMRES iterations per system for the cavity as the mesh is halved, at Re 100 and 400: each row
/// compares the count on a finer mesh with the coarsest's, and passes while it has not doubled
/// (roughly flat). The averages cover every system of the solve (Picard, Newton).
pub fn iteration_table() -> Vec<Check> {
    let mut rows = vec![];
    for re in [100.0, 400.0] {
        let case = format!("Iterative linear solver: GMRES iterations against mesh size, cavity Re {re:.0}");
        let mut first = f64::NAN;
        for size in [0.04, 0.02, 0.01] {
            let mut m = examples::cavity(re);
            m.mesh = MeshSettings { size, wall: 1.0, corner: 1.0, ..Default::default() };
            let t = std::time::Instant::now();
            let r = match solve_with(&m, Linear::Iterative) { Ok(r) => r, Err(e) => { rows.extend(failed(3, &case, e)); break } };
            let st = &r.solved.stats;
            let each = st.linear_iterations as f64 / st.linear_solves.max(1) as f64;
            if first.is_nan() { first = each; }
            let fell = r.solved.message.contains("direct solver solved");
            let note = format!("Mesh size {size} ({} unknowns): {} systems, {:.1} s{}. Passes while the count stays under twice the coarsest mesh's.", st.unknowns, st.linear_solves, t.elapsed().as_secs_f64(), if fell { "; some systems fell back to the direct solver" } else { "" });
            let mut c = row(3, &case, &format!("Iterations per system, mesh size {size}"), first, each, 1.0, false, "the coarsest mesh's count (mesh size 0.04)", "exact", &note);
            c.pass &= !fell;
            rows.push(c);
        }
    }
    rows
}
