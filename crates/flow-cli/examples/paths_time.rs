//! How long particle paths take: 200 particles from a diagonal seed line in several examples,
//! with how they ended. `cargo run --release -p flow-cli --example paths_time`.
use flow_cli::engine::Engine;
use flow_core::model::Seed;
fn main() {
    for id in ["cavity-1000", "cavity-100", "heated-1e6", "cylinder", "step"] {
        let Some(mut m) = flow_core::examples::example(id) else { continue };
        let b = m.bounds().unwrap();
        m.seeds = vec![Seed { name: String::new(), a: [b[0] + 0.01 * (b[2] - b[0]), b[1] + 0.01 * (b[3] - b[1])], b: [b[0] + 0.99 * (b[2] - b[0]), b[1] + 0.99 * (b[3] - b[1])], n: 200 }];
        let mut e = Engine::default();
        e.solve_now(&m, 1, &mut |_| true).unwrap();
        let t = std::time::Instant::now();
        let p = e.paths(&m).unwrap();
        let pts: usize = p.iter().map(|p| p.points.len()).sum();
        let mut ends = std::collections::BTreeMap::new();
        for x in &p { *ends.entry(x.end).or_insert(0) += 1; }
        println!("{id}: {:.2}s, {pts} points, {ends:?}", t.elapsed().as_secs_f64());
    }
}
