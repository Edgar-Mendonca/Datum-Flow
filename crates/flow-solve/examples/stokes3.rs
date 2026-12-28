//! Exploration (0.2.12): GMRES iterations of the block preconditioner on a 3D Stokes or Oseen
//! problem in a cube (a lid-driven box), direct against iterative. `-- n [rho]`
use flow_core::model::{Linear, SolverSettings};
use flow_mesh::three::mesh3::cube;
use flow_solve::three::{solve3, Setup3};
use flow_solve::Auto;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(4);
    let rho: f64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let ms = cube(n);
    let mut s = Setup3::new(&ms, rho, 0.01);
    s.enclose(&ms, |x| if x[2] > 1.0 - 1e-12 { [1.0, 0.0, 0.0] } else { [0.0; 3] });
    let t = std::time::Instant::now();
    let r = solve3(&ms, &s, &SolverSettings { tol: 1e-8, ..Default::default() }, None, &mut Auto::new(Linear::Iterative), &mut |_| true).unwrap();
    println!("{} unknowns: {} ({:.1} s)", r.stats.unknowns, r.message, t.elapsed().as_secs_f64());
}
