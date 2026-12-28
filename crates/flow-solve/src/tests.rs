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
    for supg in [false, true] {
        let mesh = Mesh::grid(0.0, 0.0, 1.0, 0.7, 2, 2, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, 1.3, 0.02);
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
        assert!(err < 1e-6 * scale, "supg {supg}: {err:e} of {scale:e}");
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
