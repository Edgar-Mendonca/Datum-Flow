//! Tests of the 3D meshes made from models (0.2.11).

use super::build::{bricks, geom_volume, mesh3, tets};
use super::mesh3::{closure, no_inner_vertex, topology, Mesh3, Tag};
use flow_core::examples;
use flow_core::model::*;
use std::f64::consts::{PI, TAU};

fn with(mut m: Model, sweep: Sweep3, elements: Elements3, size: f64) -> Model {
    m.three = Some(Three { sweep, elements, size, ..Default::default() });
    m
}

/// Closed, outward, every face tagged, positive Jacobians, the divergence theorem.
fn sound(ms: &Mesh3, what: &str) {
    let c = closure(ms);
    assert_eq!((c.untagged, c.overlaps, c.open_edges, c.inward), (0, 0, 0, 0), "{what}: {c:?}");
    assert!(c.normal_sum < 1e-12, "{what}: ∮n dA = {}", c.normal_sum);
    assert!((c.flux_volume / c.volume - 1.0).abs() < 1e-11, "{what}: ∮x·n dA / 3V − 1 = {}", c.flux_volume / c.volume - 1.0);
    for e in 0..ms.count() {
        assert!(super::elem::det_range(&ms.xyz(e)).0 > 0.0, "{what}: element {e}");
    }
    assert!(no_inner_vertex(ms).is_empty(), "{what}");
    // Shared numbering: P2 nodes = vertices + edges; Q2 nodes = vertices + edges + faces + cells.
    let (v, e, f, cc, chi) = topology(ms);
    assert_eq!(ms.nodes.len(), if ms.hex() { v + e + f + cc } else { v + e }, "{what}");
    assert_eq!(ms.nv, v, "{what}: corners first");
    eprintln!("{what}: {} {}, {} nodes, χ = {chi}, {}", ms.count(), ms.kind(), ms.nodes.len(), ms.method);
}

#[test]
fn an_extruded_channel_is_bricks_with_every_side_tagged_and_the_exact_volume() {
    let m = with(examples::channel(), Sweep3::Extrude { depth: 0.01 }, Elements3::Auto, 0.0025);
    let ms = mesh3(&m).unwrap();
    assert!(ms.hex() && ms.choice.is_empty(), "{}", ms.choice);
    sound(&ms, "channel");
    // 40 × 4 × 4 bricks of 27 nodes: 81 × 9 × 9 nodes.
    assert_eq!((ms.count(), ms.nodes.len()), (40 * 4 * 4, 81 * 9 * 9));
    assert!((ms.volume() - 1e-5).abs() < 1e-18);
    assert_eq!(ms.geom_volume, Some(0.1 * 0.01 * 0.01));
    // Four sides by their 2D edges, and the two caps.
    let mut tags = ms.tags.clone();
    tags.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(tags.len(), 6);
    assert!(ms.tags.contains(&Tag::Start) && ms.tags.contains(&Tag::End) && (0..4).all(|e| ms.tags.contains(&Tag::Edge { shape: 1, edge: e })));
    // The inlet face is the left side: x = 0 at every node.
    let inlet = ms.tags.iter().position(|t| *t == Tag::Edge { shape: 1, edge: 3 }).unwrap() as u32;
    assert!(ms.faces.iter().filter(|f| f.tag == inlet).all(|f| ms.face_xyz(f).iter().all(|p| p[0] == 0.0)));
}

#[test]
fn the_cylinder_duct_is_mapped_round_its_hole_and_the_volume_converges() {
    let m = examples::duct_3d();
    let exact = geom_volume(&m, m.three.as_ref().unwrap()).unwrap();
    assert!((exact - (2.5 * 0.41 - PI * 0.0025) * 0.41).abs() < 1e-15);
    let ms = mesh3(&m).unwrap();
    assert!(ms.hex() && ms.method.contains("strip cut across into 3 blocks"), "{} {}", ms.choice, ms.method);
    sound(&ms, "duct");
    // Cut into blocks, the bricks are well shaped (Datum Mesh's patches alone stretched to an
    // inverted corner in this long strip).
    let sj = (0..ms.count()).map(|e| super::quality::element(&ms, e)[0]).fold(f64::INFINITY, f64::min);
    assert!(sj > 0.6, "{sj}");
    // Within the curved elements' error round the cylinder (4 × 10⁻⁵ at the automatic size).
    assert!((ms.volume() / exact - 1.0).abs() < 1e-4, "{}", ms.volume() / exact - 1.0);
    // The cylinder's face: every node on the circle.
    let cyl = ms.tags.iter().position(|t| *t == Tag::Edge { shape: 2, edge: 0 }).unwrap() as u32;
    for f in ms.faces.iter().filter(|f| f.tag == cyl) {
        for p in ms.face_xyz(f) {
            assert!(((p[0] - 0.5).hypot(p[1] - 0.2) - 0.05).abs() < 1e-12);
        }
    }
}

#[test]
fn a_revolved_ring_is_turned_bricks_and_its_volume_error_falls_at_fourth_order() {
    // A rectangle 1 × 0.5 from y = 1 to 1.5, turned a quarter about the x axis: V = A ȳ θ.
    let mut m = examples::cavity(100.0);
    m.shapes[0].geom = Geom::rect(0.0, 1.0, 1.0, 1.5);
    let exact = 0.5 * 1.25 * PI / 2.0;
    let mut errs = vec![];
    for n in [2u32, 4, 8] {
        let mut mm = with(m.clone(), Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: PI / 2.0 }, Elements3::Bricks, 0.25);
        mm.three.as_mut().unwrap().layers = n;
        let ms = mesh3(&mm).unwrap();
        sound(&ms, "ring");
        errs.push((ms.volume() / exact - 1.0).abs());
    }
    let order = (errs[1] / errs[2]).log2();
    eprintln!("revolved bricks: errors {errs:?}, order {order:.2}");
    assert!(order > 3.5, "{errs:?}");
    // The same, a full turn: no caps, the ring closed on itself (a solid torus: χ = 0).
    let mm = with(m, Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: TAU }, Elements3::Bricks, 0.25);
    let ms = mesh3(&mm).unwrap();
    sound(&ms, "full ring");
    assert!(!ms.tags.contains(&Tag::Start) && topology(&ms).4 == 0);
}

#[test]
fn a_pipe_touching_its_axis_falls_back_to_tetrahedra_and_says_why() {
    let m = examples::pipe_expansion();
    let mut m = with(m, Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: TAU }, Elements3::Auto, 0.004);
    m.three.as_mut().unwrap().layers = 12;
    let ms = mesh3(&m).unwrap();
    assert!(!ms.hex() && ms.choice.contains("touches the axis"), "{}", ms.choice);
    sound(&ms, "pipe");
    let exact = geom_volume(&m, m.three.as_ref().unwrap()).unwrap();
    // π r² L for the two pipes.
    assert!((exact - PI * (0.005f64.powi(2) * 0.03 + 0.01f64.powi(2) * 0.12)).abs() < 1e-15);
    assert!((ms.volume() / exact - 1.0).abs() < 2e-3, "{}", ms.volume() / exact - 1.0);
    // Bricks asked for are refused, saying why.
    m.three.as_mut().unwrap().elements = Elements3::Bricks;
    assert!(bricks(&m).unwrap_err().contains("axis"));
}

#[test]
fn swept_tetrahedra_have_an_inner_vertex_each_and_tagged_faces() {
    // One layer: every tetrahedron touches both caps; all are split.
    let mut m = with(examples::cavity(100.0), Sweep3::Extrude { depth: 0.2 }, Elements3::Tets, 0.25);
    m.three.as_mut().unwrap().layers = 1;
    let ms = tets(&m).unwrap();
    assert!(ms.split > 0 && ms.method.contains("split"), "{}", ms.method);
    sound(&ms, "one layer");
    assert!((ms.volume() - 0.2).abs() < 1e-13);
    // A cylinder hole in a channel, in tetrahedra: the hole's face on the circle at its corners.
    let m = with(examples::cylinder(), Sweep3::Extrude { depth: 0.1 }, Elements3::Tets, 0.08);
    let ms = tets(&m).unwrap();
    sound(&ms, "cylinder tets");
    let cyl = ms.tags.iter().position(|t| *t == Tag::Edge { shape: 2, edge: 0 }).unwrap() as u32;
    for f in ms.faces.iter().filter(|f| f.tag == cyl) {
        for p in ms.face_xyz(f) {
            assert!(((p[0] - 0.2).hypot(p[1] - 0.2) - 0.05).abs() < 1e-9);
        }
    }
}

#[test]
fn a_revolved_tet_mesh_converges_in_volume_at_fourth_order_round_the_turn() {
    // An annulus section revolved half a turn: the only volume error is the curved elements'.
    let mut m = examples::cavity(100.0);
    m.shapes[0].geom = Geom::rect(0.0, 1.0, 0.5, 1.5);
    let exact = 0.25 * 1.25 * PI;
    let mut errs = vec![];
    for n in [4u32, 8, 16] {
        let mut mm = with(m.clone(), Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: PI }, Elements3::Tets, 0.25);
        mm.three.as_mut().unwrap().layers = n;
        let ms = tets(&mm).unwrap();
        sound(&ms, "revolved tets");
        errs.push((ms.volume() / exact - 1.0).abs());
    }
    let order = (errs[1] / errs[2]).log2();
    eprintln!("revolved tets: errors {errs:?}, order {order:.2}");
    assert!(order > 3.5, "{errs:?}");
}

#[test]
fn a_mesh_written_as_msh_reads_back_the_same() {
    for (m, what) in [(with(examples::channel(), Sweep3::Extrude { depth: 0.01 }, Elements3::Bricks, 0.005), "bricks"), (with(examples::cylinder(), Sweep3::Extrude { depth: 0.1 }, Elements3::Tets, 0.1), "tets")] {
        let ms = mesh3(&m).unwrap();
        let text = super::msh::write_msh(&ms, &|t| format!("{t:?}"));
        let back = super::msh::read("round.msh", &text, 1.0).unwrap();
        assert_eq!((back.count(), back.nodes.len(), back.per, back.faces.len(), back.tags.len()), (ms.count(), ms.nodes.len(), ms.per, ms.faces.len(), ms.tags.len()), "{what}");
        let mut a: Vec<[u64; 3]> = ms.nodes.iter().map(|p| p.map(f64::to_bits)).collect();
        let mut b: Vec<[u64; 3]> = back.nodes.iter().map(|p| p.map(f64::to_bits)).collect();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "{what}: the nodes, bit for bit");
        assert!((back.volume() - ms.volume()).abs() < 1e-15 * ms.volume().max(1.0), "{what}");
        // Every face keeps its tag's name, with the same area.
        for (k, t) in ms.tags.iter().enumerate() {
            let name = format!("{t:?}");
            let j = back.tags.iter().position(|x| *x == Tag::Named { name: name.clone() }).unwrap_or_else(|| panic!("{what}: {name}"));
            assert!((ms.tag_areas()[k] - back.tag_areas()[j]).abs() < 1e-14, "{what}: {name}");
        }
        sound(&back, what);
    }
}

#[test]
fn gmsh_tags_found_by_place_match_the_swept_ones() {
    // The geometric tagging used for Gmsh's meshes gives every face of a swept mesh its own tag.
    for (m, what) in [(with(examples::cylinder(), Sweep3::Extrude { depth: 0.1 }, Elements3::Tets, 0.1), "extrude"), (with(examples::pipe_expansion(), Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: PI / 2.0 }, Elements3::Tets, 0.006), "revolve")] {
        let ms = tets(&m).unwrap();
        let t = m.three.as_ref().unwrap();
        for f in &ms.faces {
            let x = ms.face_xyz(f);
            assert_eq!(super::gmsh::classify(&m, t, &x[..3]).as_ref(), Some(&ms.tags[f.tag as usize]), "{what}");
        }
    }
}

#[test]
fn gmsh_writes_a_script_and_is_looked_for_plainly() {
    let m = examples::duct_3d();
    let s = super::gmsh::script(&m, m.three.as_ref().unwrap(), 0.05, "out.msh").unwrap();
    assert!(s.contains("Disk(2)") && s.contains("BooleanDifference") && s.contains("Extrude {0, 0, 4.1e-1}") && s.contains("Mesh.ElementOrder = 2") && s.contains("Save \"out.msh\""), "{s}");
    let e = super::gmsh::find("/no/such/gmsh").unwrap_err();
    assert!(e.contains("not found at /no/such/gmsh"), "{e}");
}

/// With Gmsh installed (on the PATH or in `DATUM_GMSH`), the duct meshed by it: closed, tagged,
/// an inner vertex in every tetrahedron. Skipped, saying so, when Gmsh is not there.
#[test]
fn gmsh_meshes_the_duct_when_it_is_installed() {
    let mut m = examples::duct_3d();
    m.three.as_mut().unwrap().mesher = Mesher3::Gmsh;
    m.three.as_mut().unwrap().size = 0.08;
    match super::gmsh::find("") {
        Err(e) => eprintln!("Gmsh is not installed here, so its mesh was not tried: {e}"),
        Ok(_) => {
            let ms = super::gmsh::mesh(&m, "").unwrap();
            sound(&ms, "gmsh duct");
            assert!(ms.tags.iter().all(|t| !matches!(t, Tag::Named { .. })), "{:?}", ms.tags);
            let exact = geom_volume(&m, m.three.as_ref().unwrap()).unwrap();
            assert!((ms.volume() / exact - 1.0).abs() < 1e-3, "{}", ms.volume() / exact - 1.0);
        }
    }
}

#[test]
fn files_of_other_element_kinds_are_read_and_made_quadratic() {
    // One 8-node brick of 2 × 3 × 5 mm in Gmsh's 2.2 format with a named face: made 27-node.
    let msh = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$PhysicalNames\n1\n2 1 \"Base\"\n$EndPhysicalNames\n$Nodes\n8\n1 0 0 0\n2 2 0 0\n3 2 3 0\n4 0 3 0\n5 0 0 5\n6 2 0 5\n7 2 3 5\n8 0 3 5\n$EndNodes\n$Elements\n2\n1 3 2 1 1 1 2 3 4\n2 5 2 2 2 1 2 3 4 5 6 7 8\n$EndElements\n";
    let m = super::msh::read("brick.msh", msh, 1e-3).unwrap();
    assert!(m.hex() && m.count() == 1 && m.nodes.len() == 27 && m.method.contains("8-node"), "{}", m.method);
    assert!((m.volume() - 30e-9).abs() < 1e-21);
    assert!(m.tags.contains(&Tag::Named { name: "Base".into() }));
    sound(&m, "one brick");
    // A 4-node tetrahedron in an .inp file: made 10-node, then split (all its corners are on the boundary).
    let inp = "*NODE\n1, 0, 0, 0\n2, 1, 0, 0\n3, 0, 1, 0\n4, 0, 0, 1\n*ELEMENT, TYPE=C3D4, ELSET=E\n1, 1, 2, 3, 4\n*SURFACE, NAME=Slope\nE, S3\n";
    let t = super::msh::read("t.inp", inp, 1.0).unwrap();
    assert!(!t.hex() && t.count() == 4 && t.split == 1, "{}", t.method);
    assert!((t.volume() - 1.0 / 6.0).abs() < 1e-15);
    assert!(t.tags.contains(&Tag::Named { name: "Slope".into() }), "{:?}", t.tags);
    sound(&t, "one tetrahedron");
    // What cannot be read says why.
    assert!(super::msh::read("x.msh", "$MeshFormat\n4.1 1 8\n$EndMeshFormat\n", 1.0).unwrap_err().contains("binary"));
    assert!(super::msh::read("x.stl", "solid", 1.0).unwrap_err().contains(".msh"));
}
