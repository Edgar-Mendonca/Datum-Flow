//! First checks of the 3D solver; the verification rows are in flow-verify (`flow3`).

use super::assemble::{assemble3, pattern, Free3};
use super::par::Plan3;
use super::*;
use crate::par::with_threads;
use crate::sparse::SparseLu;
use flow_core::model::*;
use flow_mesh::three::mesh3::cube;
use flow_mesh::three::Mesh3;

/// A unit cube of 10-node tetrahedra: a square's triangles swept through the depth.
pub(crate) fn tet_cube(n: usize) -> Mesh3 {
    let mut m = flow_core::examples::cavity(100.0);
    m.mesh.size = 1.0 / n as f64;
    m.three = Some(Three { sweep: Sweep3::Extrude { depth: 1.0 }, elements: Elements3::Tets, size: 1.0 / n as f64, layers: n as u32, ..Default::default() });
    flow_mesh::three::build::mesh3(&m).expect("a tetrahedral cube")
}

/// u = (y², z², x²), p = x + 2y − z: divergence-free, quadratic and linear, so in both element
/// pairs' spaces; the force makes it solve Navier–Stokes.
fn exact(rho: f64, mu: f64) -> (impl Fn(P) -> P, impl Fn(P) -> f64, VecFn3) {
    let u = |x: P| [x[1] * x[1], x[2] * x[2], x[0] * x[0]];
    let p = |x: P| x[0] + 2.0 * x[1] - x[2];
    let f: VecFn3 = std::sync::Arc::new(move |x: P| [rho * 2.0 * x[1] * x[2] * x[2] - 2.0 * mu + 1.0, rho * 2.0 * x[2] * x[0] * x[0] - 2.0 * mu + 2.0, rho * 2.0 * x[0] * x[1] * x[1] - 2.0 * mu - 1.0]);
    (u, p, f)
}

#[test]
fn a_quadratic_navier_stokes_flow_is_exact_on_bricks_and_tetrahedra() {
    for m in [cube(2), tet_cube(2)] {
        let (u, p, f) = exact(1.0, 0.1);
        let mut s = Setup3::new(&m, 1.0, 0.1);
        s.enclose(&m, &u);
        s.force = Some(f);
        let r = solve3(&m, &s, &SolverSettings { tol: 1e-12, ..Default::default() }, None, &mut SparseLu::default(), &mut |_| true).unwrap();
        assert!(r.converged, "{} {}", m.kind(), r.message);
        let p0 = p(m.nodes[0]);
        for (i, x) in m.nodes.iter().enumerate() {
            let w = u(*x);
            assert!((0..3).all(|c| (r.state.u[i][c] - w[c]).abs() < 1e-10), "{}: u at {x:?}: {:?}", m.kind(), r.state.u[i]);
            if i < m.nv {
                assert!((r.state.p[i] - (p(*x) - p0)).abs() < 1e-9, "{}: p at {x:?}: {}", m.kind(), r.state.p[i]);
            }
        }
        // Newton: quadratic convergence, a handful of iterations.
        assert!(r.history.len() <= 8, "{:?}", r.history);
    }
}

#[test]
fn the_newton_jacobian_is_the_derivative_of_the_residual() {
    for m in [cube(1), tet_cube(1)] {
        let d = Dofs3::of(&m);
        let mut s = Setup3::new(&m, 1.3, 0.07);
        s.grad_div = 0.2;
        s.pin = Some(0);
        let fr = Free3::new(d, &s);
        let mut jac = pattern(&m, d, &fr);
        let x: Vec<f64> = (0..d.n()).map(|i| ((i * 37 % 23) as f64 / 23.0 - 0.4) * 0.8).collect();
        let r0 = assemble3(None, &m, &s, d, &x, 1.0, true, Some((&mut jac, &fr)));
        let h = 1e-6;
        let mut worst = 0.0f64;
        for (dof, &col) in fr.map.iter().enumerate().step_by(5) {
            if col == usize::MAX { continue; }
            let mut xp = x.clone();
            xp[dof] += h;
            let r1 = assemble3(None, &m, &s, d, &xp, 1.0, false, None);
            for k in jac.col_ptr[col]..jac.col_ptr[col + 1] {
                let row = jac.row_idx[k];
                let i = fr.map.iter().position(|&r| r == row).unwrap();
                let fd = (r1[i] - r0[i]) / h;
                worst = worst.max((fd - jac.val[k]).abs() / (1.0 + jac.val[k].abs()));
            }
        }
        assert!(worst < 1e-5, "{}: {worst}", m.kind());
    }
}

#[test]
fn the_parallel_assembly_is_the_serial_one_to_the_last_bit() {
    for m in [cube(10), tet_cube(7)] {
        let d = Dofs3::of(&m);
        let mut s = Setup3::new(&m, 1.0, 0.01);
        s.enclose(&m, |x| [x[1], 0.0, -x[0]]);
        let fr = Free3::new(d, &s);
        let x: Vec<f64> = (0..d.n()).map(|i| ((i * 131 % 97) as f64 / 97.0).sin()).collect();
        let mut serial = pattern(&m, d, &fr);
        let r_serial = assemble3(None, &m, &s, d, &x, 1.0, true, Some((&mut serial, &fr)));
        for t in [1, 2, 4] {
            let (r, j, parts) = with_threads(t, || {
                let mut j = pattern(&m, d, &fr);
                let plan = Plan3::new(&m, d, &fr, &j);
                let r = assemble3(Some(&plan), &m, &s, d, &x, 1.0, true, Some((&mut j, &fr)));
                (r, j, plan.sharing().0)
            });
            assert!(r.iter().zip(&r_serial).all(|(a, b)| a.to_bits() == b.to_bits()), "{} residual on {t} threads", m.kind());
            assert!(j.val.iter().zip(&serial.val).all(|(a, b)| a.to_bits() == b.to_bits()), "{} Jacobian on {t} threads", m.kind());
            assert!(t == 1 || parts > 1, "{} elements in {parts} part", m.count());
        }
    }
}

#[test]
fn the_inf_sup_diagnostic_finds_only_the_constant_pressure() {
    for m in [cube(2), tet_cube(2)] {
        let r = infsup::infsup(&m).unwrap();
        assert_eq!(r.zero_modes, 1, "{}: {r:?}", m.kind());
        assert!(r.beta > 0.05 && r.beta < 2.0, "{}: {r:?}", m.kind());
    }
}
