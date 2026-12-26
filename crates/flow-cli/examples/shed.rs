//! Exploring the Re 100 cylinder (Schäfer & Turek 2D-2) in time: prints the drag and lift
//! coefficients against time. Run: cargo run --release -p flow-cli --example shed -- <end> <accuracy> <size> <cyl>
use flow_core::examples;
use flow_core::model::*;
use flow_cli::Engine;

fn main() {
    let a: Vec<f64> = std::env::args().skip(1).filter_map(|x| x.parse().ok()).collect();
    let (end, acc, size, cyl) = (a.first().copied().unwrap_or(8.0), a.get(1).copied().unwrap_or(1e-3), a.get(2).copied().unwrap_or(0.03), a.get(3).copied().unwrap_or(0.004));
    let mut m = examples::cylinder();
    m.boundaries[0].kind = BcKind::inlet(1.0, Profile::Parabolic);
    m.mesh.size = size;
    m.mesh.refine[0].size = cyl;
    if let Some(w) = a.get(5) { m.mesh.wake = *w; }
    m.solver.time = TimeSettings { on: true, end, accuracy: acc, max_step: a.get(4).copied().unwrap_or(0.0), ..Default::default() };
    let t0 = std::time::Instant::now();
    let mut e = Engine::default();
    let mut last = 0.0;
    let (mut ts, mut cd, mut cl) = (vec![], vec![], vec![]);
    let s = e.solve_now(&m, 1, &mut |p| {
        if p.inner && std::env::var("SHOW_INNER").is_ok() && ts.len() > 60 && ts.len() < 64 {
            println!("    {} {:.2e} {:.2e}", p.row.kind, p.row.momentum, p.row.continuity);
        }
        if let Some(t) = &p.time {
            ts.push(t.t);
            cd.push(20.0 * p.monitors[0]);
            cl.push(20.0 * p.monitors[1]);
            if t.t - last > 0.05 || t.t >= end - 1e-9 {
                last = t.t;
                println!("t {:8.4} dt {:.2e} it {} cD {:9.5} cL {:9.5}  ({:.0} s)", t.t, t.dt, t.iters, 20.0 * p.monitors[0], 20.0 * p.monitors[1], t0.elapsed().as_secs_f64());
            }
        }
        true
    }).unwrap();
    let d = flow_post::series::oscillation(&ts, &cd, 1e-6);
    let l = flow_post::series::oscillation(&ts, &cl, 1e-6);
    println!("drag {d:?}\nlift {l:?}");
    if let Some(l) = l { println!("St {:.5}  cD max {:.5}  cL max {:.5}", 0.1 / l.period, d.map(|d| d.max).unwrap_or(f64::NAN), l.max); }
    println!("{} unknowns {} steps {} s {:.1}", s.message, s.stats.unknowns, s.times.len(), s.stats.seconds);
}
