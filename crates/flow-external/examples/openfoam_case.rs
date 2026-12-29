//! Exploration: write the OpenFOAM case of an example into a folder, and with OpenFOAM found
//! (DATUM_OPENFOAM, the PATH or the usual folders), solve it there and print Datum Flow's own
//! values beside OpenFOAM's.
//! `cargo run --release -p flow-external --example openfoam_case -- cylinder /tmp/case [scale] [residual]`
//! It also prints what the fit at the nodes costs on Datum Flow's own answer (sampled at the cell centres).
use flow_core::examples;
use flow_external::openfoam;
use flow_solve::{Setup, SparseLu};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = examples::example(a.get(1).map(String::as_str).unwrap_or("cylinder")).expect("an example id");
    let dir = std::path::PathBuf::from(a.get(2).cloned().unwrap_or_else(|| "openfoam-case".into()));
    if let Some(f) = a.get(3).and_then(|x| x.parse::<f64>().ok()) {
        m.mesh.size /= f;
        for r in &mut m.mesh.refine { r.size /= f; }
    }
    if let Some(r) = a.get(4).and_then(|x| x.parse::<f64>().ok()) {
        m.solver.openfoam.residual = r;
    }
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    println!("{} elements, {} nodes", mesh.tris.len(), mesh.nodes.len());
    let t = std::time::Instant::now();
    let own = flow_solve::solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    println!("Datum Flow: {:.2} s, {}", t.elapsed().as_secs_f64(), own.message);
    fit_error(&m, &mesh, &s, &own);
    let prog = match openfoam::locate("") {
        Ok(p) => p,
        Err(e) => {
            openfoam::write(&dir, &openfoam::case::case(&m, &mesh, &s).unwrap()).unwrap();
            println!("OpenFOAM not found ({e}): case written to {}", dir.display());
            return;
        }
    };
    println!("OpenFOAM {} ({}) at {}", prog.version, prog.solver, prog.place());
    let ans = openfoam::solve(&m, &mesh, &s, &prog, Some(&dir), &mut |_| true).unwrap();
    println!("OpenFOAM {}: {:.2} s, {}", prog.version, ans.solved.stats.seconds, ans.solved.message);
    let va = flow_post::Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
    let vb = flow_post::Values::new(&m, &mesh, &ans.solved.state, &ans.solved.residual, ans.solved.dofs);
    for b in &m.boundaries {
        println!("{:>16}: force own {:?} of {:?} of-own {:?}; flow own {:.6e} of {:.6e}; p own {:.6e} of {:.6e}", b.name, va.force(b.id), vb.force(b.id), ans.forces.iter().find(|f| f.0 == b.id).map(|f| f.1), va.flow_rate(b.id), vb.flow_rate(b.id), va.mean_pressure(b.id), vb.mean_pressure(b.id));
    }
    let (net, inflow) = vb.balance();
    println!("net/inflow {:.3e}", net / inflow);
    let loc = flow_post::Locator::new(&mesh);
    for (name, st) in [("own", &own.state), ("of", &ans.solved.state)] {
        let psi = flow_post::stream_function(&mesh, st, &mut SparseLu::default()).unwrap();
        let (v, at) = flow_post::fields::extremum(&mesh, &psi, true);
        let u = |x: f64, y: f64| { let q = flow_post::values::sample(&mesh, st, &loc, [x, y]); [q.u, q.v] };
        let pr = |x: f64, y: f64| flow_post::values::sample(&mesh, st, &loc, [x, y]).pressure;
        println!("{name}: psi min {v:.7} at {at:?}; u(0.5,0.9531) {:.6} u(0.5,0.1719) {:.6} v(0.9063,0.5) {:.6} v(0.1563,0.5) {:.6}; dp(cyl) {:.6}", u(0.5, 0.9531)[0], u(0.5, 0.1719)[0], u(0.9063, 0.5)[1], u(0.1563, 0.5)[1], pr(0.15, 0.2) - pr(0.25, 0.2));
        println!("   p along: {:.6} {:.6} {:.6} {:.6} {:.6}", pr(0.0, 0.005), pr(0.001, 0.005), pr(0.025, 0.005), pr(0.075, 0.005), pr(0.1, 0.005));
    }
    let c = |f: f64| f * 500.0;
    println!("cylinder cD own {:.6} of {:.6}; cL own {:.6} of {:.6}", c(va.drag_lift(6)[0]), c(vb.drag_lift(6)[0]), c(va.drag_lift(6)[1]), c(vb.drag_lift(6)[1]));
    if let Some(f) = ans.forces.iter().find(|f| f.0 == 6) { println!("cylinder OpenFOAM's own: cD {:.6} cL {:.6}", c(f.1[0]), c(f.1[1])); }
}

/// Diagnostics: the fit at the nodes applied to Datum Flow's own answer sampled at the cell centres.
#[allow(dead_code)]
pub fn fit_error(m: &flow_core::model::Model, mesh: &flow_mesh::Mesh, s: &Setup, own: &flow_solve::Solved) {
    let c = openfoam::case::case(m, mesh, s).unwrap();
    let loc = flow_post::Locator::new(mesh);
    let n = c.poly.cells.len();
    let mut u = vec![[0.0; 2]; n];
    let mut p = vec![0.0; n];
    for k in 0..n {
        let q = flow_post::values::sample(mesh, &own.state, &loc, c.poly.centre(k));
        u[k] = [q.u, q.v];
        p[k] = q.pressure;
    }
    let (fu, fp) = openfoam::fixed_faces(m, mesh, s, &c);
    let f = openfoam::to_nodes(mesh, &c.poly, &u, &p, &fu, &fp);
    let pn = flow_post::fields::pressure(mesh, &own.state);
    let um = own.state.u.iter().map(|v| v[0].hypot(v[1])).fold(0.0, f64::max);
    let eu = f.u.iter().zip(&own.state.u).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).fold(0.0, f64::max);
    let pm = pn.iter().map(|x| x.abs()).fold(0.0, f64::max);
    let ep = f.p.iter().zip(&pn).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    let (st, _, res, d) = flow_external::onto(mesh, s, &f);
    let vb = flow_post::Values::new(m, mesh, &st, &res, d);
    let (net, inflow) = vb.balance();
    println!("fit of own answer: max |du|/umax {:.3e}, max |dp|/pmax {:.3e}; net/inflow {:.3e}", eu / um, ep / pm, net / inflow);
    for b in &m.boundaries { println!("   fit {:>16}: force {:?} flow {:.6e}", b.name, vb.force(b.id), vb.flow_rate(b.id)); }
}
