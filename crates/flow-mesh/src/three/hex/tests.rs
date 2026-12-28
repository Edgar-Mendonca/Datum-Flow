// From Datum Mesh's tests of its hex mesher, changed for Flow's 27-node bricks and `Mesh3`.
use super::corpus::{self, circle, extrude, poly};
use super::*;
use crate::three::mesh3::{closure, Mesh3, Tag};

fn square() -> Topo {
    extrude("Cube", &[poly(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])], 1.0)
}

/// The bricks as a `Mesh3`, each boundary face tagged by the solid's face it lies on.
fn as_mesh(m: &Meshed) -> Mesh3 {
    let mut by: HashMap<Vec<u32>, String> = HashMap::new();
    for (n, qs) in &m.named {
        for q in qs {
            let mut k = q.clone();
            k.sort_unstable();
            by.insert(k, n.clone());
        }
    }
    Mesh3::assemble(m.nodes.clone(), 27, m.els.clone(), vec![], &|c| {
        let mut k = c.to_vec();
        k.sort_unstable();
        by.get(&k).map(|n| Tag::Named { name: n.clone() })
    })
    .unwrap()
}

#[test]
fn a_unit_cube_of_2_by_3_by_4_intervals_is_24_bricks_of_a_24th() {
    // Edges 0–3 go round the bottom (x, y, x, y), 8–11 up.
    let t = square();
    let ask = Ask { size: 0.5, seeds: vec![(0, Seed::Count(2)), (1, Seed::Count(3)), (8, Seed::Count(4))] };
    let m = mesh(&t, &ask).unwrap();
    // 27-node bricks: (2·2 + 1)(2·3 + 1)(2·4 + 1) nodes.
    assert_eq!((m.els.len() / 27, m.nodes.len()), (24, 5 * 7 * 9), "{}", m.method);
    for el in m.els.chunks(27) {
        let xyz: Vec<P> = el.iter().map(|&n| m.nodes[n as usize]).collect();
        assert!((elem::volume(&xyz) - 1.0 / 24.0).abs() < 1e-14);
    }
    assert!(m.method.contains("mapped as a block"), "{}", m.method);
    assert_eq!(m.counts, vec![2, 3, 2, 3, 2, 3, 2, 3, 4, 4, 4, 4]);
    let ms = as_mesh(&m);
    assert_eq!(ms.tags.len(), 6);
    let c = closure(&ms);
    assert_eq!((c.untagged, c.overlaps, c.open_edges, c.inward), (0, 0, 0, 0));
    assert!((c.volume - 1.0).abs() < 1e-14 && (c.flux_volume - 1.0).abs() < 1e-13);
}

#[test]
fn locked_counts_of_3_and_4_on_opposite_edges_are_refused_naming_both() {
    let t = square();
    let ask = Ask { size: 0.5, seeds: vec![(0, Seed::Count(3)), (2, Seed::Count(4))] };
    let e = mesh(&t, &ask).unwrap_err();
    assert!(e.contains("Cube/e0 at 3") && e.contains("Cube/e2 at 4"), "{e}");
}

#[test]
fn the_bricks_put_their_edge_and_face_nodes_on_the_true_circle() {
    // A cylinder of radius 10 mm: every surface node of its round side on the circle.
    let t = extrude("Cyl", &[circle([0.0, 0.0], 0.01)], 0.03);
    let m = mesh(&t, &Ask { size: 0.004, seeds: vec![] }).unwrap();
    let ms = as_mesh(&m);
    let side = ms.tags.iter().position(|g| *g == Tag::Named { name: "Cyl/side0".into() }).unwrap() as u32;
    let mut n = 0;
    for f in ms.faces.iter().filter(|f| f.tag == side) {
        for p in ms.face_xyz(f) {
            assert!(((p[0] * p[0] + p[1] * p[1]).sqrt() - 0.01).abs() < 1e-12);
            n += 1;
        }
    }
    assert!(n > 0);
    // The volume of the true cylinder, within the error of curved quadratic sides.
    let v = std::f64::consts::PI * 1e-4 * 0.03;
    assert!((ms.volume() / v - 1.0).abs() < 1e-4, "{}", ms.volume() / v - 1.0);
}

#[test]
fn every_solid_of_the_corpus_meshes_or_is_refused_as_it_should_and_twice_the_same() {
    for c in corpus::corpus() {
        let ask = Ask { size: c.size, seeds: vec![] };
        let r = mesh(&c.solid, &ask);
        match (&r, c.meshes) {
            (Ok(m), true) => {
                let ms = as_mesh(m);
                let q = closure(&ms);
                assert_eq!((q.untagged, q.overlaps, q.open_edges, q.inward), (0, 0, 0, 0), "{}", c.id);
                let err = ms.volume() / c.solid.volume.unwrap() - 1.0;
                assert!(err.abs() < 1e-4, "{}: volume off by {err:e} ({})", c.id, m.method);
                assert_eq!(ms.tags.len(), c.solid.faces.len(), "{}", c.id);
                let again = mesh(&c.solid, &ask).unwrap();
                assert!(again.nodes == m.nodes && again.els == m.els, "{}: not the same twice", c.id);
            }
            (Err(e), false) => assert!(e.contains("tetrahedra"), "{}: {e}", c.id),
            (Ok(m), false) => panic!("{} should be refused, but was meshed: {}", c.id, m.method),
            (Err(e), true) => panic!("{} should mesh: {e}", c.id),
        }
    }
}
