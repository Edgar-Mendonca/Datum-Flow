//! Exploration (0.2.12): the 2D cylinder benchmark 2D-1 extruded one layer deep with slip end
//! caps: the 3D solve must give the plane flow's drag and lift. `-- size [layers] [tets]`
use flow_core::examples;
use flow_core::model::*;
use flow_post::three::Values3;
use flow_solve::three::{solve3, Setup3};
use flow_solve::Auto;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let size: f64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.03);
    let layers: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut m = examples::cylinder();
    m.boundaries.push(Boundary { id: 9, name: "Sides".into(), edges: vec![], kind: BcKind::Symmetry, heat: HeatBc::Insulated });
    let depth = 0.05;
    m.three = Some(Three { sweep: Sweep3::Extrude { depth }, size, layers, start: 9, end: 9, elements: if a.get(3).is_some() { Elements3::Tets } else { Elements3::Bricks }, ..Default::default() });
    let ms = flow_mesh::three::build::mesh3(&m).unwrap();
    println!("{} {} {}", ms.count(), ms.kind(), ms.method);
    let s = Setup3::from_model(&m, &ms).unwrap();
    let r = solve3(&ms, &s, &m.solver, None, &mut Auto::new(Linear::Auto), &mut |_| true).unwrap();
    let v = Values3::new(&m, &ms, &r.state, &r.residual, r.dofs).unwrap();
    let dl = v.drag_lift(6);
    let k = 2.0 / (0.2 * 0.2 * 0.1 * depth);
    let p1 = v.sample([0.15, 0.2, depth / 2.0]).pressure;
    let p2 = v.sample([0.25, 0.2, depth / 2.0]).pressure;
    println!("{} unknowns: cD {:.6} cL {:.6} dp {:.6} (2D-1: 5.57954, 0.010619, 0.11752) {}", r.stats.unknowns, dl[0] * k, dl[1] * k, p1 - p2, r.message);
}
