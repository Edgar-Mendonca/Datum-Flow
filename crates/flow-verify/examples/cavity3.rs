//! Exploration (0.2.12): the 1 × 1 × 2 cavity at Re 1000 against Guermond & Minev (2012), Table II.
//! `cargo run --release -p flow-verify --example cavity3 -- n grade [nz]`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(6);
    let g: f64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.8);
    let nz: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(2 * n);
    let t = std::time::Instant::now();
    match flow_verify::flow3::cavity3(n, nz, g) {
        Ok((v, u, r, ms)) => {
            use flow_verify::flow3::*;
            println!("n {n} nz {nz} grade {g}: {} bricks, {} unknowns, {:.1} s, {}", ms.count(), r.stats.unknowns, t.elapsed().as_secs_f64(), r.message);
            let (mut ev, mut eu) = (0.0f64, 0.0f64);
            for k in 1..16 {
                ev = ev.max((v[k] - GM12_V[k]).abs());
                eu = eu.max((u[k] + GM12_U[k]).abs());
                println!("x {:.4} v {:+.5} ref {:+.5}   y {:.4} u {:+.5} ref(−) {:+.5}", GM12_X[k], v[k], GM12_V[k], GM12_Y[k], u[k], -GM12_U[k]);
            }
            println!("max err v {ev:.4} u {eu:.4}  {}", std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.to_string())).unwrap_or_default());
        }
        Err(e) => println!("failed: {e}"),
    }
}
