//! Exploration (0.2.9): the cavity solved with the direct and the iterative linear solver; times,
//! GMRES iterations and agreement. `cargo run --release -p flow-solve --example gmres -- <Re> <size> [direct|iterative|both] [cavity|cylinder] [threads]`
//! (0.2.10: threads, 0 = every core).
use flow_core::examples;
use flow_core::model::{Linear, MeshSettings};
use flow_solve::{solve, Auto, Setup};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let re: f64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(100.0);
    let size: f64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.04);
    let which = a.get(3).cloned().unwrap_or("both".into());
    let model = a.get(4).cloned().unwrap_or("cavity".into());
    let mut m = if model == "cylinder" { examples::cylinder() } else { examples::cavity(re) };
    if model == "cylinder" {
        // size = refinement factor of every mesh size
        let g = flow_mesh::mesh::global_size(&m);
        m.mesh.size = g / size;
        for r in &mut m.mesh.refine { r.size /= size; }
    } else {
        m.mesh = MeshSettings { size, wall: 1.0, corner: 1.0, ..Default::default() };
    }
    m.solver.tol = 1e-10;
    m.solver.threads = a.get(5).and_then(|x| x.parse().ok()).unwrap_or(0);
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let mut out = vec![];
    for (name, ch) in [("direct", Linear::Direct), ("iterative", Linear::Iterative)] {
        if which != "both" && which != name { continue; }
        let t = std::time::Instant::now();
        let mut lin = Auto::new(ch);
        let r = solve(&mesh, &s, &m.solver, None, &mut lin, &mut |st| { eprintln!("  {} {:.2e} at {:.1} s", st.row.kind, st.row.worst(), t.elapsed().as_secs_f64()); true }).unwrap();
        println!("{name}: {} unknowns, {} iterations, {:.2} s, converged {}: {}", r.stats.unknowns, r.history.len(), t.elapsed().as_secs_f64(), r.converged, r.message);
        out.push(r.x);
    }
    let hwm = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmHWM")).unwrap_or("").to_string();
    println!("peak memory: {hwm}");
    if out.len() == 2 {
        let scale = out[0].iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let diff = out[0].iter().zip(&out[1]).fold(0.0f64, |m, (p, q)| m.max((p - q).abs()));
        println!("largest difference {:.2e} of {scale:.2e}", diff);
    }
}
