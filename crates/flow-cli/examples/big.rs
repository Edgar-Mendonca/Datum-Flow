//! Exploration (0.2.10): a model of about a million unknowns through the whole engine, as the
//! window uses it: mesh, solve, values, the file (size, write and read times), and what the window
//! would be sent (the mesh and one field, as JSON). `cargo run --release -p flow-cli --example big -- [size] [threads] [file.dflow]`
use flow_cli::Engine;
use flow_core::examples;
use flow_core::file;
use flow_core::model::MeshSettings;
use std::time::Instant;

fn peak() -> String {
    std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmHWM")).unwrap_or("").to_string()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let size: f64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(0.0035);
    let mut m = examples::cavity(100.0);
    m.mesh = MeshSettings { size, wall: 1.0, corner: 1.0, ..Default::default() };
    m.solver.threads = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
    let mut e = Engine::default();
    let t = Instant::now();
    let view = e.mesh(&m, 1).unwrap();
    println!("mesh: {} elements, {} unknowns, {:.2} s", view.quality.elements, view.quality.unknowns, t.elapsed().as_secs_f64());
    let t = Instant::now();
    let json = serde_json::to_string(&view).unwrap();
    println!("mesh for the window: {:.1} MB of JSON in {:.2} s", json.len() as f64 / 1e6, t.elapsed().as_secs_f64());
    let t = Instant::now();
    let s = e.solve_now(&m, 1, &mut |_| true).unwrap();
    println!("solve: {:.1} s; {} ({})", t.elapsed().as_secs_f64(), s.message, peak());
    let t = Instant::now();
    let v = e.values(&m).unwrap();
    println!("values: {} rows in {:.2} s", v.len(), t.elapsed().as_secs_f64());
    for id in ["speed", "pressure", "stream"] {
        let t = Instant::now();
        let f = e.field(&m, id, 26).unwrap();
        let json = serde_json::to_string(&f).unwrap();
        println!("field {id}: {:.2} s to make, {:.1} MB of JSON", t.elapsed().as_secs_f64(), json.len() as f64 / 1e6);
    }
    let t = Instant::now();
    let text = file::write_with(&m, e.to_file(&m, 1).as_ref());
    println!("file: {:.1} MB written in {:.2} s", text.len() as f64 / 1e6, t.elapsed().as_secs_f64());
    if let Some(path) = a.get(3) {
        std::fs::write(path, &text).unwrap();
    }
    let t = Instant::now();
    let (m2, _, r) = file::read_all(&text).unwrap();
    let mut e2 = Engine::default();
    e2.from_file(&m2, r.as_ref().unwrap(), 1).unwrap();
    println!("file read and results restored in {:.2} s; {}", t.elapsed().as_secs_f64(), peak());
}
