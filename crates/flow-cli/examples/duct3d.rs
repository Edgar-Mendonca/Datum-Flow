//! Exploration (0.2.12): the 3D cylinder benchmark 3D-1Z through the engine's parts: the duct
//! meshed in bricks (size and layers from the arguments), solved, drag, lift and the pressure
//! difference, times, unknowns, iterations and peak memory.
//! `cargo run --release -p flow-cli --example duct3d -- [size] [layers] [direct|iterative|auto] [tets]`;
//! `FAMILY=k` uses the benchmark's structured mesh family instead (`flow_verify::flow3::benchmark_duct`).

use flow_core::examples;
use flow_core::model::*;
use flow_post::three::Values3;
use flow_solve::three::{solve3, Setup3};
use flow_solve::Auto;

fn peak() -> String {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.to_string())).unwrap_or_default()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let size: f64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let layers: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let linear = match a.get(3).map(|s| s.as_str()) { Some("direct") => Linear::Direct, Some("iterative") => Linear::Iterative, _ => Linear::Auto };
    let mut m = examples::duct_3d();
    let t = m.three.as_mut().unwrap();
    t.size = size;
    t.layers = layers;
    if a.get(4).map(|s| s == "tets").unwrap_or(false) { t.elements = Elements3::Tets; }
    let t0 = std::time::Instant::now();
    let kk: usize = std::env::var("FAMILY").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let ms = if kk > 0 { flow_verify::flow3::benchmark_duct(kk).unwrap() } else { flow_mesh::three::build::mesh3(&m).unwrap() };
    println!("mesh: {} {}, {} nodes, {:.1} s; {}", ms.count(), ms.kind(), ms.nodes.len(), t0.elapsed().as_secs_f64(), ms.method);
    if std::env::var("MESHONLY").is_ok() { return; }
    let s = Setup3::from_model(&m, &ms).unwrap();
    let mut solver = Auto::new(linear);
    let r = solve3(&ms, &s, &m.solver, None, &mut solver, &mut |st| { eprintln!("{} {} {:.2e} {:.2e} {}", st.row.iter, st.row.kind, st.row.momentum, st.row.continuity, peak()); true }).unwrap();
    println!("{} unknowns, {} nonzeros, {:.1} s: {}", r.stats.unknowns, r.stats.nonzeros, r.stats.seconds, r.message);
    let v = Values3::new(&m, &ms, &r.state, &r.residual, r.dofs).unwrap();
    let dl = v.drag_lift(6);
    let k = 2.0 / (1.0 * 0.2 * 0.2 * 0.1 * 0.41);
    let p1 = v.sample([0.45, 0.2, 0.205]).pressure;
    let p2 = v.sample([0.55, 0.2, 0.205]).pressure;
    let (net, inflow) = v.balance();
    // Every cylinder node's reaction, the shared ones too (their reaction mixes in the end walls').
    let mut nodes: Vec<u32> = ms.faces.iter().zip(&v.fb).filter(|x| *x.1 == 6).flat_map(|x| ms.face_nodes(x.0)).collect();
    nodes.sort_unstable(); nodes.dedup();
    let fall: f64 = -nodes.iter().map(|&n| r.residual[3 * n as usize]).sum::<f64>();
    println!("cD from every cylinder node's reaction {:.6}", fall * k);
    println!("cD {:.6} cL {:.7} side {:.2e} dp {:.6}  net/in {:.2e}  {}", dl[0] * k, dl[1] * k, dl[2] * k, p1 - p2, net / inflow, peak());
}
