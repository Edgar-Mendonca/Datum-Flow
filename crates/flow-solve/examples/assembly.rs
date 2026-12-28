//! Exploration (0.2.10): the cavity's residual and Newton Jacobian assembled serially and with
//! the plan on 1, 2 and 4 threads; times, and whether every bit agrees.
//! `cargo run --release -p flow-solve --example assembly -- <element size>`
use flow_core::examples;
use flow_core::model::MeshSettings;
use flow_solve::assemble::{assemble, assemble_with, free, pattern, Dofs, Load};
use flow_solve::par::{with_threads, Plan};
use flow_solve::Setup;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let size: f64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(0.01);
    let mut m = examples::cavity(100.0);
    m.mesh = MeshSettings { size, wall: 1.0, corner: 1.0, ..Default::default() };
    let t = std::time::Instant::now();
    let mesh = flow_mesh::mesh(&m).unwrap();
    println!("mesh {:.2}s, {} nodes {} tris", t.elapsed().as_secs_f64(), mesh.nodes.len(), mesh.tris.len());
    let s = Setup::from_model(&m, &mesh).unwrap();
    let d = Dofs::of(&mesh, s.heat);
    let fr = free(d, &s);
    let t = std::time::Instant::now();
    let mut j = pattern(&mesh, d, &fr);
    println!("pattern {:.2}s n {} nnz {}", t.elapsed().as_secs_f64(), fr.n, j.nnz());
    let x: Vec<f64> = (0..d.n()).map(|i| (i * 13 % 17) as f64 / 17.0 - 0.4).collect();
    let t = std::time::Instant::now();
    let r0 = assemble(&mesh, &s, d, &x, Load(1.0), false, None);
    println!("serial residual {:.3}s", t.elapsed().as_secs_f64());
    let t = std::time::Instant::now();
    let _ = assemble(&mesh, &s, d, &x, Load(1.0), true, Some((&mut j, &fr)));
    println!("serial jacobian {:.3}s", t.elapsed().as_secs_f64());
    let v0 = j.val.clone();
    for th in [1u32, 2, 4] {
        with_threads(th, || {
            let t = std::time::Instant::now();
            let plan = Plan::new(&mesh, d, &fr, &j);
            println!("{th} threads: plan {:.3}s {:?} {} MB", t.elapsed().as_secs_f64(), plan.sharing(), plan.bytes() / 1_000_000);
            for _ in 0..2 {
                let t = std::time::Instant::now();
                let r = assemble_with(Some(&plan), &mesh, &s, d, &x, Load(1.0), false, None);
                let tr = t.elapsed().as_secs_f64();
                let t = std::time::Instant::now();
                let r2 = assemble_with(Some(&plan), &mesh, &s, d, &x, Load(1.0), true, Some((&mut j, &fr)));
                println!("  residual {:.3}s jacobian {:.3}s same {}", tr, t.elapsed().as_secs_f64(), r == r0 && r2 == r0 && j.val.iter().zip(&v0).all(|(a, b)| a.to_bits() == b.to_bits()));
            }
        });
    }
}
