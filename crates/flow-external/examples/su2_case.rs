//! Exploration: write the SU2 case of an example into a folder, and with SU2 found (DATUM_SU2 or
//! the PATH), solve it there and print Datum Flow's own values beside SU2's.
//! `cargo run --release -p flow-external --example su2_case -- cylinder /tmp/case [scale]`
use flow_core::examples;
use flow_external::su2;
use flow_solve::{Setup, SparseLu};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = examples::example(a.get(1).map(String::as_str).unwrap_or("cylinder")).expect("an example id");
    let dir = std::path::PathBuf::from(a.get(2).cloned().unwrap_or_else(|| "su2-case".into()));
    if let Some(f) = a.get(3).and_then(|x| x.parse::<f64>().ok()) {
        m.mesh.size /= f;
        for r in &mut m.mesh.refine { r.size /= f; }
    }
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    println!("{} elements, {} nodes", mesh.tris.len(), mesh.nodes.len());
    let t = std::time::Instant::now();
    let own = flow_solve::solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    println!("Datum Flow: {:.2} s, {}", t.elapsed().as_secs_f64(), own.message);
    let Ok(prog) = su2::locate("") else {
        su2::write(&dir, &su2::case::case(&m, &mesh, &s).unwrap()).unwrap();
        println!("SU2 not found: case written to {}", dir.display());
        return;
    };
    let ans = su2::solve(&m, &mesh, &s, &prog, Some(&dir), &mut |_| true).unwrap();
    println!("SU2 {}: {:.2} s, {}", prog.version, ans.solved.stats.seconds, ans.solved.message);
    let va = flow_post::Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
    let vb = flow_post::Values::new(&m, &mesh, &ans.solved.state, &ans.solved.residual, ans.solved.dofs);
    for b in &m.boundaries {
        println!("{:>16}: force own {:?} su2 {:?} su2-own {:?}; flow own {:.6e} su2 {:.6e}; p own {:.6e} su2 {:.6e}", b.name, va.force(b.id), vb.force(b.id), ans.forces.iter().find(|f| f.0 == b.id).map(|f| f.1), va.flow_rate(b.id), vb.flow_rate(b.id), va.mean_pressure(b.id), vb.mean_pressure(b.id));
    }
    let loc = flow_post::Locator::new(&mesh);
    for (name, st) in [("own", &own.state), ("su2", &ans.solved.state)] {
        let psi = flow_post::stream_function(&mesh, st, &mut SparseLu::default()).unwrap();
        let (v, at) = flow_post::fields::extremum(&mesh, &psi, true);
        let u = |x: f64, y: f64| { let q = flow_post::values::sample(&mesh, st, &loc, [x, y]); [q.u, q.v] };
        println!("{name}: psi min {v:.7} at {at:?}; u(0.5,0.9531) {:.6} u(0.5,0.5) {:.6} u(0.5,0.1719) {:.6} v(0.9063,0.5) {:.6} v(0.1563,0.5) {:.6}", u(0.5, 0.9531)[0], u(0.5, 0.5)[0], u(0.5, 0.1719)[0], u(0.9063, 0.5)[1], u(0.1563, 0.5)[1]);
    }
    for p in &m.probes {
        let x = flow_post::values::sample(&mesh, &own.state, &loc, [p.x, p.y]);
        let y = flow_post::values::sample(&mesh, &ans.solved.state, &loc, [p.x, p.y]);
        println!("{:>16}: p own {:.6} su2 {:.6}", p.name, x.pressure, y.pressure);
    }
}
