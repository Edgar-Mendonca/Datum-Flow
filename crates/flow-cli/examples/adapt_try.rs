//! The measurement behind 0.1.13's decision: the cylinder benchmark's drag on adaptively refined
//! meshes against uniformly refined ones. `cargo run --release -p flow-cli --example adapt_try`.
fn main() {
    let r = 5.57953523384;
    let mut m = flow_core::examples::cylinder();
    m.mesh.size *= 3.0;
    for x in &mut m.mesh.refine { x.size *= 3.0; }
    m.mesh.adapt.monitor = "Drag on the cylinder".into();
    m.mesh.adapt.tol = 1e-7;
    m.mesh.adapt.cycles = 4;
    m.solver.tol = 1e-10;
    let o = flow_cli::adapt::run(&m, &mut |_| true).unwrap();
    for c in &o.cycles { println!("adaptive {:6} elements drag {:.7} err {:.2e} ({:.1}s)", c.elements, c.value * 500.0, (c.value * 500.0 - r).abs() / r, c.seconds); }
    for k in [2.0, 1.0, 1.0 / 1.35, 0.5] {
        let mut m = flow_core::examples::cylinder();
        m.mesh.size *= k;
        for x in &mut m.mesh.refine { x.size *= k; }
        m.solver.tol = 1e-10;
        let s = flow_verify::run::solve_model(&m).unwrap();
        let d = s.values().drag_lift(6)[0] * 500.0;
        println!("uniform  {:6} elements drag {:.7} err {:.2e}", s.mesh.tris.len(), d, (d - r).abs() / r);
    }
}
