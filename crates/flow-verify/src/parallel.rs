//! Work on every core (0.2.10): the assembly shared over threads must give the serial residual
//! and Jacobian to the last bit; a solve must give the same answer on any number of threads; and
//! a model of about a million unknowns must solve, with the iterative solver, to the benchmark's
//! values. The time on 1, 2 and 4 threads is recorded in the notes (informational: timings are
//! not pass/fail).

use crate::cases::{failed, row, SECONDARY};
use crate::linear::solve_with;
use crate::report::Check;
use crate::run::{refined, Run};
use flow_core::examples;
use flow_core::model::{Linear, MeshSettings, Model};
use flow_post::values::sample;
use flow_solve::assemble::{assemble, assemble_with, free, pattern, Dofs, Load};
use flow_solve::par::{threads_for, with_threads, Plan};
use flow_solve::Setup;

/// Entries of the residual and the Jacobian, assembled on 4 threads at a made-up state, that differ
/// in any bit from the serial assembly, for one model.
fn assembly_row(case: &str, m: &Model) -> Vec<Check> {
    let mesh = match flow_mesh::mesh(m) { Ok(g) => g, Err(e) => return failed(1, case, e) };
    let s = match Setup::from_model(m, &mesh) { Ok(s) => s, Err(e) => return failed(1, case, e) };
    let d = Dofs::of(&mesh, s.heat);
    let fr = free(d, &s);
    let mut j = pattern(&mesh, d, &fr);
    let x: Vec<f64> = (0..d.n()).map(|i| ((i * 13 % 17) as f64 / 17.0 - 0.4) * if s.heat && i >= 2 * d.nn + d.nv { 10.0 } else { 0.3 }).collect();
    let mut x = x;
    if s.heat {
        for i in 0..d.nn { x[d.t(i)] += s.t_ref; }
    }
    let r0 = assemble(&mesh, &s, d, &x, Load(1.0), true, Some((&mut j, &fr)));
    let v0 = j.val.clone();
    let (r, v, parts) = with_threads(4, || {
        let plan = Plan::new(&mesh, d, &fr, &j);
        let r = assemble_with(Some(&plan), &mesh, &s, d, &x, Load(1.0), true, Some((&mut j, &fr)));
        (r, j.val.clone(), plan.sharing())
    });
    let differ = r.iter().zip(&r0).filter(|(a, b)| a.to_bits() != b.to_bits()).count() + v.iter().zip(&v0).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
    vec![row(1, case, "Entries of the residual and Newton Jacobian on 4 threads that differ from the serial assembly in any bit", 0.0, differ as f64, 0.0, true, "exact (each entry summed by one thread in the serial order)", "exact",
        &format!("{} residual entries, {} Jacobian entries, {} elements in {} parts ({:.1}% of the elements assembled twice, on the parts' edges).", r0.len(), v0.len(), mesh.tris.len(), parts.0, (parts.1 - 1.0) * 100.0))]
}

/// The quick rows: the assembly on the cylinder and the heated cavity, and a solve on 1 and 4 threads.
pub fn quick() -> Vec<Check> {
    let mut rows = assembly_row("Parallel assembly, cylinder in a channel (2D-1 mesh)", &examples::cylinder());
    rows.extend(assembly_row("Parallel assembly, heated cavity Ra 1e4 (with heat)", &examples::heated_cavity(1e4)));
    rows.extend(same_on_threads(0.05));
    rows
}

/// The cavity at Re 100 solved on 1 and on 4 threads, directly and iteratively.
fn same_on_threads(size: f64) -> Vec<Check> {
    let mut rows = vec![];
    for lin in [Linear::Iterative, Linear::Direct] {
        let case = format!("Cavity Re 100 on 1 and 4 threads, {} solver (mesh {size})", if lin == Linear::Direct { "direct" } else { "iterative" });
        let run = |t: u32| { let mut m = examples::cavity(100.0); m.mesh.size = size; m.solver.tol = 1e-11; m.solver.threads = t; solve_with(&m, lin) };
        let (a, b) = match (run(1), run(4)) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => { rows.extend(failed(1, &case, e)); continue } };
        let scale = a.solved.x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let diff = a.solved.x.iter().zip(&b.solved.x).fold(0.0f64, |m, (p, q)| m.max((p - q).abs())) / scale;
        rows.push(if lin == Linear::Iterative {
            row(1, &case, "Largest difference of any unknown, over the largest unknown", 0.0, diff, 0.0, true, "exact (every sum in the same order on any number of threads)", "exact", &format!("{} unknowns; GMRES {} and {} iterations.", a.solved.stats.unknowns, a.solved.stats.linear_iterations, b.solved.stats.linear_iterations))
        } else {
            row(1, &case, "Largest difference of any unknown, over the largest unknown", 0.0, diff, 1e-12, true, "round-off (the direct factorisation shares its own work)", "exact", &format!("{} unknowns. The assembly is the same to the last bit; the sparse LU's own parallel work orders its sums differently.", a.solved.stats.unknowns))
        });
    }
    rows
}

/// Peak resident memory of this process so far (Linux; NaN elsewhere), GB.
fn peak_gb() -> f64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())).map(|kb| kb / 1e6).unwrap_or(f64::NAN)
}

/// Schäfer & Turek's case 2D-1 on a mesh of about a million unknowns, with the iterative solver on
/// every core: drag, lift and pressure difference against the high-precision values, and mass.
pub fn million() -> Vec<Check> {
    let case = "Cylinder in a channel, Re 20, about a million unknowns (iterative solver)";
    let mut m = refined(&examples::cylinder(), 6.6);
    m.solver.tol = 1e-10;
    let t = std::time::Instant::now();
    let r = match solve_with(&m, Linear::Iterative) { Ok(r) => r, Err(e) => return failed(3, case, e) };
    let secs = t.elapsed().as_secs_f64();
    let st = &r.solved.stats;
    let note = format!("{} unknowns, {} elements; {} Newton and Picard steps, GMRES {} iterations over {} systems; {:.0} s on {} threads (peak memory of the test process so far {:.1} GB). Tolerances set after the runs at 0.67 and 0.97 million unknowns (a judgement, not a convergence band: one mesh): drag error 5.1e-7 then 2.7e-7; lift 3.1e-5 then 3.2e-5, not falling with the mesh (the cause is not known; John & Matthies' own lift differs from Nabh's by 1e-6); pressure difference 4.1e-5 then 7.1e-5 (point values of the linear pressure on the cylinder's surface).",
        st.unknowns, r.mesh.tris.len(), r.solved.history.len().saturating_sub(1), st.linear_iterations, st.linear_solves, secs, st.threads, peak_gb());
    let src = "Nabh (1998), p. 74, as quoted by John & Matthies (2001), §5.1 (case 2D-1 of Schäfer & Turek 1996)";
    let dp = |r: &Run| { let l = r.locator(); sample(&r.mesh, &r.solved.state, &l, [0.15, 0.2]).pressure - sample(&r.mesh, &r.solved.state, &l, [0.25, 0.2]).pressure };
    let v = r.values();
    let (net, inflow) = v.balance();
    let mut rows = vec![
        row(3, case, "Drag coefficient", 5.57953523384, v.drag_lift(6)[0] * 500.0, 1e-5, false, src, SECONDARY, &note),
        row(3, case, "Lift coefficient", 0.010618948146, v.drag_lift(6)[1] * 500.0, 1e-4, false, src, SECONDARY, ""),
        row(3, case, "Pressure difference, front to back of the cylinder (Pa)", 0.11752016697, dp(&r), 2e-4, false, src, SECONDARY, ""),
        row(3, case, "Net flow through all boundaries, over the flow in", 0.0, (net / inflow).abs(), 1e-10, true, "exact (mass is conserved)", "exact", ""),
    ];
    let fell = r.solved.message.contains("direct solver solved");
    rows.push(row(3, case, "Systems the iterative solver left to the direct one", 0.0, fell as u8 as f64, 0.0, true, "every system solved by GMRES", "exact", &r.solved.message));
    rows
}

/// The cavity at Re 100 (about 120 000 unknowns), iterative, on 1, 2 and 4 threads: the answers
/// must be the same to the last bit; the times are in the notes.
pub fn scaling() -> Vec<Check> {
    let case = "Iterative solve on 1, 2 and 4 threads, cavity Re 100 (mesh size 0.01)";
    let mut runs = vec![];
    for t in [1u32, 2, 4] {
        let mut m = examples::cavity(100.0);
        m.mesh = MeshSettings { size: 0.01, wall: 1.0, corner: 1.0, ..Default::default() };
        m.solver.threads = t;
        let clock = std::time::Instant::now();
        match solve_with(&m, Linear::Iterative) {
            Ok(r) => runs.push((t, clock.elapsed().as_secs_f64(), r)),
            Err(e) => return failed(3, case, e),
        }
    }
    let base = &runs[0].2.solved.x;
    let scale = base.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let times = runs.iter().map(|(t, s, _)| format!("{t} thread{}: {s:.1} s", if *t == 1 { "" } else { "s" })).collect::<Vec<_>>().join(", ");
    let cores = threads_for(0);
    runs[1..].iter().map(|(t, _, r)| {
        let diff = r.solved.x.iter().zip(base).fold(0.0f64, |m, (p, q)| m.max((p - q).abs())) / scale;
        row(1, case, &format!("Largest difference on {t} threads from 1 thread, over the largest unknown"), 0.0, diff, 0.0, true, "exact (every sum in the same order on any number of threads)", "exact",
            &if *t == 2 { format!("{} unknowns. Times (informational, this machine has {cores} cores): {times}.", r.solved.stats.unknowns) } else { String::new() })
    }).collect()
}
