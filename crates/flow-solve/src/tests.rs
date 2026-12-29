//! First checks of the solver against exact answers (the full set is in flow-verify).

use crate::*;
use crate::setup::Inertia;
use flow_core::examples;
use flow_core::model::SolverSettings;
use flow_mesh::Mesh;

fn quiet() -> impl FnMut(&Step) -> bool { |_| true }

#[test]
fn stokes_poiseuille_is_exact() {
    // Between plates at y = 0 and 1, u = 4 y (1 − y), p = 8 μ (L − x): quadratic velocity and
    // linear pressure are in the element's space, so the answer is exact to round-off.
    let mesh = Mesh::grid(0.0, 0.0, 2.0, 1.0, 6, 4, [1, 2, 3, 4]);
    let mu = 0.5;
    let mut s = Setup::new(&mesh, 1.0, mu);
    for e in &mesh.edges {
        if e.edge == 1 {
            s.outlets.push((mesh.edges.iter().position(|x| std::ptr::eq(x, e)).unwrap(), 0.0));
            continue;
        }
        for n in e.n {
            let y = mesh.nodes[n as usize][1];
            s.vel[2 * n as usize] = Some(4.0 * y * (1.0 - y));
            s.vel[2 * n as usize + 1] = Some(0.0);
        }
    }
    let r = solve(&mesh, &s, &SolverSettings::default(), None, &mut SparseLu::default(), &mut quiet()).unwrap();
    assert!(r.converged, "{}", r.message);
    for (i, p) in mesh.nodes.iter().enumerate() {
        assert!((r.state.u[i][0] - 4.0 * p[1] * (1.0 - p[1])).abs() < 1e-11 && r.state.u[i][1].abs() < 1e-11, "u at {p:?}: {:?}", r.state.u[i]);
        if i < mesh.nv {
            assert!((r.state.p[i] - 8.0 * mu * (2.0 - p[0])).abs() < 1e-10, "p at {p:?}: {}", r.state.p[i]);
        }
    }
    assert!(r.history.len() <= 6 && r.stats.unknowns > 0, "{:?}", r.history);
}

#[test]
fn the_cavity_example_converges_with_newton_in_a_few_steps() {
    let m = examples::cavity(100.0);
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let mut rows = vec![];
    let r = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |st: &Step| { rows.push(st.row); true }).unwrap();
    assert!(r.converged && rows.len() == r.history.len(), "{}", r.message);
    // Three Picard steps, then Newton converges quadratically: a handful of steps in all.
    let newton = r.history.iter().filter(|h| h.kind == "Newton").count();
    assert!(newton <= 6 && r.history.len() <= 10, "{:?}", r.history);
    assert!(r.history.last().unwrap().worst() < 1e-8);
    // The main eddy turns with the lid: flow to the left along the bottom half of the centre line.
    let near = |x: f64, y: f64| (0..mesh.nodes.len()).min_by(|a, b| (mesh.nodes[*a][0] - x).hypot(mesh.nodes[*a][1] - y).total_cmp(&(mesh.nodes[*b][0] - x).hypot(mesh.nodes[*b][1] - y))).unwrap();
    assert!(r.state.u[near(0.5, 0.3)][0] < -0.1 && r.state.u[near(0.5, 0.95)][0] > 0.4);
    // Resuming from the answer converges at once.
    let again = solve(&mesh, &s, &m.solver, Some(&r.state), &mut SparseLu::default(), &mut quiet()).unwrap();
    assert!(again.converged && again.history.len() == 1, "{:?}", again.history);
    // Stopping at the second iteration leaves a usable state and says so.
    let mut n = 0;
    let stopped = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| { n += 1; n < 2 }).unwrap();
    assert!(stopped.stopped && !stopped.converged && stopped.message.contains("Stopped") && stopped.state.u.len() == mesh.nodes.len());
}

/// Couette flow started from rest, the lower plate at speed 1 from t = 0 (the full check is in
/// flow-verify): fixed steps converge at second order, and adaptive steps track the solution.
#[test]
fn couette_started_from_rest_is_second_order_in_time() {
    let run = |step: f64, adaptive: bool| {
        let mesh = Mesh::grid(0.0, 0.0, 0.25, 1.0, 1, 16, [1, 2, 3, 4]);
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
        let mut opt = SolverSettings { tol: 1e-10, ..Default::default() };
        opt.time = flow_core::model::TimeSettings { on: true, end: 0.1, step, adaptive, accuracy: 1e-4, ..Default::default() };
        let m = march(&mesh, &s, &opt, None, &mut SparseLu::default(), Hooks { iter: &mut |_| true, step: &mut |_| true, bc: None }).unwrap();
        assert!(m.solved.converged, "{}", m.solved.message);
        let exact = |y: f64| 1.0 - y - (1..400).map(|n| { let k = n as f64 * std::f64::consts::PI; 2.0 / k * (k * y).sin() * (-k * k * 0.1).exp() }).sum::<f64>();
        (mesh.nodes.iter().zip(&m.solved.state.u).map(|(x, u)| (u[0] - exact(x[1])).abs().max(u[1].abs())).fold(0.0, f64::max), m.times.len())
    };
    let (e1, n1) = run(0.01, false);
    let (e2, _) = run(0.005, false);
    assert_eq!(n1, 10);
    assert!((e1 / e2).log2() > 1.9, "{e1:e} {e2:e}");
    let (ea, na) = run(0.0, true);
    assert!(ea < 1e-3 && na < 200, "{ea:e} in {na} steps");
}

/// The Newton Jacobian against central differences of the residual, with heat, buoyancy, a time
/// step and streamline stabilisation. τ is held fixed, since the Jacobian leaves out how it
/// changes with the velocity.
#[test]
fn the_newton_jacobian_matches_differences_of_the_residual() {
    use crate::assemble::{assemble, free, pattern, Dofs, Load};
    for (supg, eddy) in [(false, false), (true, false), (false, true), (true, true)] {
        let mesh = Mesh::grid(0.0, 0.0, 1.0, 0.7, 2, 2, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, 1.3, 0.02);
        // An eddy viscosity that varies over the region (0.2.15).
        if eddy {
            s.eddy = Some(std::sync::Arc::new(mesh.nodes.iter().map(|x| 0.01 + 0.03 * x[0] * x[1] + 0.02 * x[1] * x[1]).collect()));
            // An outlet on the right, with the eddy viscosity's outlet term.
            s.outlets = mesh.edges.iter().enumerate().filter(|(_, e)| e.boundary == 2).map(|(i, _)| (i, 0.3)).collect();
            s.eddy_out = crate::setup::outlet_elements(&mesh, &s);
            assert_eq!(s.eddy_out.len(), 2);
        }
        s.heat = true;
        s.buoyancy = true;
        s.beta = 0.3;
        s.g = [0.2, -1.0];
        s.k = 0.05;
        s.cp = 1.7;
        s.supg = supg;
        s.tau_fixed = Some(0.08);
        let d = Dofs::of(&mesh, true);
        s.inertia = Some(Inertia { a0: 3.0, hist: (0..d.n()).map(|i| ((i * 7 % 11) as f64 - 5.0) * 0.1).collect() });
        let fr = free(d, &s);
        let mut j = pattern(&mesh, d, &fr);
        let x: Vec<f64> = (0..d.n()).map(|i| ((i * 13 % 17) as f64 / 17.0 - 0.4) * if i >= 2 * d.nn + d.nv { 3.0 } else { 1.0 }).collect();
        assemble(&mesh, &s, d, &x, Load(1.0), true, Some((&mut j, &fr)));
        let v: Vec<f64> = (0..fr.n).map(|i| ((i * 5 % 9) as f64 - 4.0) / 4.0).collect();
        let jv = j.mul(&v);
        let eps = 1e-6;
        let shifted = |sgn: f64| {
            let y: Vec<f64> = x.iter().enumerate().map(|(i, xi)| if fr.map[i] != usize::MAX { xi + sgn * eps * v[fr.map[i]] } else { *xi }).collect();
            fr.fold(&assemble(&mesh, &s, d, &y, Load(1.0), false, None), &s)
        };
        let (rp, rm) = (shifted(1.0), shifted(-1.0));
        let fd: Vec<f64> = rp.iter().zip(&rm).map(|(a, b)| (a - b) / (2.0 * eps)).collect();
        let scale = fd.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let err = jv.iter().zip(&fd).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        assert!(err < 1e-6 * scale, "supg {supg}, eddy {eddy}: {err:e} of {scale:e}");
    }
}

/// The cavity solved with the iterative linear solver (0.2.9): the same answer as the direct
/// solver, the solver named in the stats and its iterations in the message; and the same in time.
#[test]
fn the_iterative_solver_gives_the_direct_solvers_answer() {
    use flow_core::model::Linear;
    let mut m = examples::cavity(100.0);
    m.mesh.size = 0.1;
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let opt = SolverSettings { tol: 1e-11, ..m.solver.clone() };
    let direct = solve(&mesh, &s, &opt, None, &mut Auto::new(Linear::Auto), &mut quiet()).unwrap();
    assert!(direct.converged && direct.stats.linear_solver == "sparse direct LU" && direct.stats.linear_iterations == 0 && !direct.message.contains("GMRES"));
    let it = solve(&mesh, &s, &opt, None, &mut Auto::new(Linear::Iterative), &mut quiet()).unwrap();
    assert!(it.converged, "{}", it.message);
    assert!(it.stats.linear_solver.contains("GMRES") && it.stats.linear_iterations > 0 && it.stats.linear_solves > 0 && it.message.contains("Linear solver: GMRES"), "{:?} {}", it.stats, it.message);
    assert!(!it.message.contains("direct solver solved"), "{}", it.message);
    let scale = direct.x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let diff = direct.x.iter().zip(&it.x).fold(0.0f64, |a, (p, q)| a.max((p - q).abs()));
    assert!(diff < 1e-9 * scale, "{diff:e} of {scale:e}");
    // Ten steps in time from rest, with chord steps reusing the preconditioner.
    let mut opt = opt;
    opt.time = flow_core::model::TimeSettings { on: true, end: 0.5, step: 0.05, adaptive: false, ..Default::default() };
    let run = |lin: Linear| march(&mesh, &s, &opt, None, &mut Auto::new(lin), Hooks { iter: &mut |_| true, step: &mut |_| true, bc: None }).unwrap().solved;
    let (a, b) = (run(Linear::Direct), run(Linear::Iterative));
    assert!(a.converged && b.converged && b.stats.linear_solves > 0 && !b.message.contains("direct solver solved"), "{} / {}", a.message, b.message);
    let diff = a.x.iter().zip(&b.x).fold(0.0f64, |m, (p, q)| m.max((p - q).abs()));
    assert!(diff < 1e-8, "{diff:e}");
}

/// 0.2.10: the assembly shared over 2, 3 and 4 threads (`par::Plan`) gives the serial residual
/// and Jacobian to the last bit: Stokes, Picard and Newton, heat with buoyancy, solid parts,
/// streamline stabilisation, a round body, a time step, a shear-thinning fluid, and tied unknowns.
#[test]
fn the_parallel_assembly_is_the_serial_assembly_to_the_last_bit() {
    use crate::assemble::{assemble, assemble_with, free, pattern, Dofs, Load};
    use crate::par::{with_threads, Plan};
    use flow_core::model::Viscosity;
    // 5 120 triangles: several parts of the plan.
    let mesh = Mesh::grid(0.0, 0.1, 2.0, 1.1, 64, 40, [1, 2, 3, 4]);
    let cases = ["stokes", "picard", "newton", "heat", "solid", "supg", "round", "time", "thinning", "ties"];
    for case in cases {
        let mut s = Setup::new(&mesh, 1.2, 0.01);
        s.enclose(&mesh, |x| if x[1] > 1.1 - 1e-9 { [1.0, 0.0] } else { [0.0, 0.0] });
        let heat = matches!(case, "heat" | "solid" | "time");
        if heat {
            s.heat = true;
            s.buoyancy = true;
            s.beta = 0.4;
            s.g = [0.1, -1.0];
            s.k = 0.03;
            s.cp = 2.0;
            for (i, p) in mesh.nodes.iter().enumerate() {
                if p[0] < 1e-9 { s.temp[i] = Some(1.0); }
            }
        }
        if case == "solid" {
            s.solid = vec![None; mesh.tris.len()];
            for (e, t) in mesh.tris.iter().enumerate() {
                if mesh.nodes[t[0] as usize][0] > 1.5 { s.solid[e] = Some([2.0, 3.0, 0.5]); }
            }
        }
        s.supg = case == "supg";
        s.axi = case == "round";
        if case == "thinning" { s.visc = Viscosity::PowerLaw { k: 0.02, n: 0.7 }; s.gamma0 = 1e-3; }
        let d = Dofs::of(&mesh, heat);
        if case == "time" {
            s.inertia = Some(Inertia { a0: 20.0, hist: (0..d.n()).map(|i| ((i * 7 % 11) as f64 - 5.0) * 0.1).collect() });
        }
        if case == "ties" {
            // The right side's inner nodes follow the left side's (a periodic pair).
            let side = |x: f64| -> Vec<usize> { let mut v: Vec<usize> = (0..mesh.nodes.len()).filter(|&i| (mesh.nodes[i][0] - x).abs() < 1e-9 && mesh.nodes[i][1] > 0.1 + 1e-9 && mesh.nodes[i][1] < 1.1 - 1e-9).collect(); v.sort_by(|a, b| mesh.nodes[*a][1].total_cmp(&mesh.nodes[*b][1])); v };
            for (l, r) in side(0.0).into_iter().zip(side(2.0)) {
                for c in 0..2 {
                    s.vel[2 * l + c] = None;
                    s.vel[2 * r + c] = None;
                    s.ties.push(crate::setup::Tie { dof: 2 * r + c, masters: vec![(2 * l + c, 1.0)], driven: 0.0, constant: 0.0 });
                }
            }
        }
        let fr = free(d, &s);
        let mut j = pattern(&mesh, d, &fr);
        let x: Vec<f64> = if case == "stokes" { vec![0.0; d.n()] } else { (0..d.n()).map(|i| ((i * 13 % 17) as f64 / 17.0 - 0.4) * if heat && i >= 2 * d.nn + d.nv { 3.0 } else { 1.0 }).collect() };
        let newton = !matches!(case, "stokes" | "picard");
        let r0 = assemble(&mesh, &s, d, &x, Load(0.8), newton, Some((&mut j, &fr)));
        let (v0, res0) = (j.val.clone(), assemble(&mesh, &s, d, &x, Load(0.8), false, None));
        assert!(v0.iter().any(|v| *v != 0.0));
        let bits = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.to_bits() == q.to_bits());
        for t in [2, 3, 4] {
            with_threads(t, || {
                let plan = Plan::new(&mesh, d, &fr, &j);
                assert!(plan.sharing().0 >= 3, "{case}: {:?}", plan.sharing());
                let r = assemble_with(Some(&plan), &mesh, &s, d, &x, Load(0.8), newton, Some((&mut j, &fr)));
                assert!(bits(&r, &r0) && bits(&j.val, &v0), "{case} on {t} threads: the Jacobian or residual differs");
                let r = assemble_with(Some(&plan), &mesh, &s, d, &x, Load(0.8), false, None);
                assert!(bits(&r, &res0), "{case} on {t} threads: the residual differs");
            });
        }
    }
}

/// 0.2.10: a whole solve gives the same answer to the last bit on one thread and on four, and
/// says how many it used.
#[test]
fn a_solve_on_four_threads_is_the_solve_on_one() {
    let mut m = examples::cavity(100.0);
    m.mesh.size = 0.05;
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let run = |threads: u32, lin: flow_core::model::Linear| {
        let opt = SolverSettings { threads, linear: lin, ..m.solver.clone() };
        solve(&mesh, &s, &opt, None, &mut Auto::new(lin), &mut quiet()).unwrap()
    };
    for lin in [flow_core::model::Linear::Direct, flow_core::model::Linear::Iterative] {
        let (a, b) = (run(1, lin), run(4, lin));
        assert!(a.converged && b.converged, "{}", a.message);
        assert!(a.message.contains("Solved on 1 thread.") && b.message.contains("Solved on 4 threads.") && b.stats.threads == 4, "{} / {}", a.message, b.message);
        assert_eq!(a.history.len(), b.history.len());
        if lin == flow_core::model::Linear::Iterative {
            assert_eq!(a.stats.linear_iterations, b.stats.linear_iterations);
        }
        if lin == flow_core::model::Linear::Iterative {
            // Every product, sum and smoothing pass is done in the same order on any number of threads.
            assert!(a.x.iter().zip(&b.x).all(|(p, q)| p.to_bits() == q.to_bits()), "{lin:?}");
        } else {
            // The direct factorisation shares its work in its own way: the same to round-off.
            let scale = a.x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let diff = a.x.iter().zip(&b.x).fold(0.0f64, |m, (p, q)| m.max((p - q).abs()));
            assert!(diff < 1e-12 * scale, "{diff:e}");
        }
    }
}
