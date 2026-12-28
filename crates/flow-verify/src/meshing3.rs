//! 3D meshing (0.2.11): the meshes made from extruded and revolved drawings are checked against
//! what they must be. Their volume against the exact volume (area × depth, or Pappus for a
//! revolve, curved elements converging at their order); every element's Jacobian above zero;
//! the boundary closed (every face once, outward), with the divergence theorem ∮ n dA = 0 and
//! ∮ x·n dA = 3V; node counts as the element kinds' formulas say; every tetrahedron with a corner
//! inside the region; and a mesh written as `.msh` read back the same.

use crate::cases::{failed, row};
use crate::report::Check;
use flow_core::examples;
use flow_core::model::*;
use flow_mesh::three::build::{geom_volume, mesh3};
use flow_mesh::three::mesh3::{closure, no_inner_vertex, topology, Mesh3, Tag};
use flow_mesh::three::{elem, msh};
use std::f64::consts::PI;

const EXACT: &str = "exact";

fn with(mut m: Model, sweep: Sweep3, elements: Elements3, size: f64, layers: u32) -> Model {
    m.three = Some(Three { sweep, elements, size, layers, ..Default::default() });
    m
}

/// The rows every mesh must pass, and its volume against `exact` within `vol_tol`.
fn rows(case: &str, ms: &Mesh3, exact: f64, vol_tol: f64, vol_note: &str) -> Vec<Check> {
    let c = closure(ms);
    let folded = (0..ms.count()).filter(|&e| elem::det_range(&ms.xyz(e)).0.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)).count();
    let (v, e, f, cells, chi) = topology(ms);
    let formula = if ms.hex() { v + e + f + cells } else { v + e };
    let what = format!("{} {}, {} nodes; {}", ms.count(), ms.kind(), ms.nodes.len(), ms.method);
    let mut out = vec![
        row(1, case, "Volume of the mesh (m³)", exact, c.volume, vol_tol, false, if vol_tol < 1e-10 { EXACT } else { "exact geometry; curved quadratic elements" }, EXACT, &format!("{vol_note} {what}.")),
        row(1, case, "Elements whose Jacobian is not above zero at every integration point and node", 0.0, folded as f64, 0.0, true, EXACT, EXACT, "det J of the curved element at its integration points (27 or 14) and at its nodes."),
        row(1, case, "Boundary faces not closed, pointing in, untagged, or element faces shared by three", 0.0, (c.open_edges + c.inward + c.untagged + c.overlaps) as f64, 0.0, true, EXACT, EXACT, &format!("{} boundary faces in {} tags; each boundary edge met once each way round; each face's normal points away from its element.", c.faces, ms.tags.len())),
        row(1, case, "|∮ n dA| over the boundary's area", 0.0, c.normal_sum, 1e-12, true, "divergence theorem (exact for a closed surface)", EXACT, "Integrated on the curved faces with their own rules (exact for these polynomials)."),
        row(1, case, "∮ x·n dA / (3 × volume of the elements) − 1", 0.0, c.flux_volume / c.volume - 1.0, 1e-12, true, "divergence theorem: ∮ x·n dA = 3V", EXACT, "The surface integral and the volume integral agree only if the boundary is the elements' whole outer surface, outward."),
        row(1, case, if ms.hex() { "Nodes − (vertices + edges + faces + elements), 27-node bricks" } else { "Nodes − (vertices + edges), 10-node tetrahedra" }, 0.0, ms.nodes.len() as f64 - formula as f64, 0.0, true, EXACT, EXACT, &format!("V = {v}, E = {e}, F = {f}, C = {cells}; Euler characteristic V − E + F − C = {chi}. Shared numbering: every node belongs to every element that touches it.")),
    ];
    if !ms.hex() {
        out.push(row(1, case, "Tetrahedra with all four corners on the boundary (none inside the region)", 0.0, no_inner_vertex(ms).len() as f64, 0.0, true, "Boffi, Brezzi & Fortin (2008), Theorem 8.2: P2–P1 is stable when every tetrahedron has an inner vertex", "secondary sources", &format!("{} such tetrahedra were split at their centre. The condition is sufficient, not necessary (Remark 8.3). The theorem was read in the original chapter by the user's research (2026-12-28), not here.", ms.split)));
    }
    out
}

/// The quick rows.
pub fn quick() -> Vec<Check> {
    let mut out = vec![];
    // Straight sides: the volume exactly.
    for (elements, what) in [(Elements3::Bricks, "27-node bricks"), (Elements3::Tets, "10-node tetrahedra")] {
        let case = format!("Extruded channel 100 × 10 × 10 mm, {what}");
        let m = with(examples::channel(), Sweep3::Extrude { depth: 0.01 }, elements, 0.0025, 0);
        match mesh3(&m) {
            Ok(ms) => {
                out.extend(rows(&case, &ms, 1e-5, 1e-12, "Area × depth."));
                if ms.hex() {
                    // A structured block: (2a + 1)(2b + 1)(2c + 1) nodes for a × b × c bricks.
                    out.push(row(1, &case, "Nodes of 40 × 4 × 4 27-node bricks", 81.0 * 9.0 * 9.0, ms.nodes.len() as f64, 0.0, true, EXACT, EXACT, "(2a + 1)(2b + 1)(2c + 1)."));
                }
            }
            Err(e) => out.extend(failed(1, &case, e)),
        }
    }
    // The 3D cylinder benchmark's duct: mapped round the hole.
    let m = examples::duct_3d();
    let case = "Cylinder in a square duct (the shape of 3D-1Z), 27-node bricks";
    match (mesh3(&m), geom_volume(&m, m.three.as_ref().expect("3D"))) {
        (Ok(ms), Some(v)) => out.extend(rows(case, &ms, v, 1e-4, "(2.5 × 0.41 − π 0.05²) × 0.41; the cylinder's circle by quadratic elements (the error falls at fourth order, below).")),
        (Err(e), _) => out.extend(failed(1, case, e)),
        (_, None) => out.extend(failed(1, case, "no exact volume".into())),
    }
    // A pipe touching its axis, turned a full circle: tetrahedra (bricks there would be wedges).
    let mut m = with(examples::pipe_expansion(), Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: 2.0 * PI }, Elements3::Auto, 0.004, 16);
    m.name = "pipe".into();
    let case = "Pipe with a sudden expansion revolved a full turn, 10-node tetrahedra";
    match (mesh3(&m), geom_volume(&m, m.three.as_ref().expect("3D"))) {
        (Ok(ms), Some(v)) => out.extend(rows(case, &ms, v, 2e-4, "π r² L for the two pipes; 16 layers round the turn (22.5° each), the circle by quadratic elements.")),
        (Err(e), _) => out.extend(failed(1, case, e)),
        (_, None) => out.extend(failed(1, case, "no exact volume".into())),
    }
    // One layer through the depth: every tetrahedron touches both ends and is split.
    let m = with(examples::cavity(100.0), Sweep3::Extrude { depth: 0.2 }, Elements3::Tets, 0.25, 1);
    let case = "Square extruded one layer deep, 10-node tetrahedra (every one split)";
    match mesh3(&m) {
        Ok(ms) => out.extend(rows(case, &ms, 0.2, 1e-12, "Area × depth.")),
        Err(e) => out.extend(failed(1, case, e)),
    }
    out.extend(revolve_order());
    out.extend(round_trip());
    out
}

/// A rectangle revolved a quarter turn in 2, 4 and 8 layers: the volume converges at the order of
/// quadratic curves (4: the curve's error is O(Δθ³) along it, its area O(Δθ⁴)).
fn revolve_order() -> Vec<Check> {
    let mut out = vec![];
    let mut m = examples::cavity(100.0);
    m.shapes[0].geom = Geom::rect(0.0, 1.0, 1.0, 1.5);
    let exact = 0.5 * 1.25 * PI / 2.0;
    for (elements, what) in [(Elements3::Bricks, "27-node bricks"), (Elements3::Tets, "10-node tetrahedra")] {
        let case = format!("Rectangle 1 × 0.5 m at radius 1 to 1.5 m revolved 90°, {what}");
        let mut steps = vec![];
        let mut last = None;
        for n in [2u32, 4, 8] {
            match mesh3(&with(m.clone(), Sweep3::Revolve { axis: Axis::X, at: 0.0, angle: PI / 2.0 }, elements, 0.25, n)) {
                Ok(ms) => {
                    steps.push([PI / 2.0 / n as f64, ms.volume()]);
                    last = Some(ms);
                }
                Err(e) => return failed(2, &case, e),
            }
        }
        let err: Vec<f64> = steps.iter().map(|s| (s[1] / exact - 1.0).abs()).collect();
        let order = (err[1] / err[2]).log2();
        let mut r = row(2, &case, "Order of the volume error round the turn (layers 2, 4, 8)", 4.0, order, 0.2, true, "quadratic interpolation of a circle: error O(Δθ⁴) in area", EXACT, &format!("Volume errors {:.3e}, {:.3e}, {:.3e} against Pappus, A ȳ θ = {exact:.6} m³; the drawing's sides are straight, so the turn is the only error.", err[0], err[1], err[2]));
        r.steps = steps.clone();
        out.push(r);
        if let Some(ms) = last {
            out.extend(rows(&format!("{case}, 8 layers"), &ms, exact, 1e-5, "Pappus: area × the path of its centroid."));
        }
    }
    out
}

/// A mesh written as `.msh` 4.1 and read back: the same nodes, elements and tagged faces.
fn round_trip() -> Vec<Check> {
    let mut out = vec![];
    for (m, case) in [(with(examples::cylinder(), Sweep3::Extrude { depth: 0.1 }, Elements3::Bricks, 0.05, 0), "Cylinder channel extruded, 27-node bricks, written as .msh and read back"), (with(examples::cylinder(), Sweep3::Extrude { depth: 0.1 }, Elements3::Tets, 0.1, 0), "Cylinder channel extruded, 10-node tetrahedra, written as .msh and read back")] {
        let ms = match mesh3(&m) { Ok(x) => x, Err(e) => { out.extend(failed(1, case, e)); continue } };
        let text = msh::write_msh(&ms, &|t: &Tag| format!("{t:?}"));
        let back = match msh::read("round.msh", &text, 1.0) { Ok(x) => x, Err(e) => { out.extend(failed(1, case, e)); continue } };
        let mut a: Vec<[u64; 3]> = ms.nodes.iter().map(|p| p.map(f64::to_bits)).collect();
        let mut b: Vec<[u64; 3]> = back.nodes.iter().map(|p| p.map(f64::to_bits)).collect();
        a.sort_unstable();
        b.sort_unstable();
        let differ = a.iter().zip(&b).filter(|(x, y)| x != y).count() + a.len().abs_diff(b.len()) + ms.count().abs_diff(back.count()) + ms.faces.len().abs_diff(back.faces.len()) + ms.tags.len().abs_diff(back.tags.len());
        let areas = (ms.tag_areas(), back.tag_areas());
        let area_err = ms.tags.iter().enumerate().map(|(k, t)| back.tags.iter().position(|x| *x == Tag::Named { name: format!("{t:?}") }).map(|j| (areas.0[k] - areas.1[j]).abs() / areas.0[k]).unwrap_or(1.0)).fold(0.0, f64::max);
        out.push(row(1, case, "Nodes (bit for bit), elements, boundary faces and tags that differ after the round trip", 0.0, differ as f64, 0.0, true, EXACT, EXACT, &format!("Gmsh's format 4.1 (ASCII), {} {} and {} faces in {} physical surfaces.", ms.count(), ms.kind(), ms.faces.len(), ms.tags.len())));
        out.push(row(1, case, "Largest change of a tag's area after the round trip (relative)", 0.0, area_err, 1e-14, true, EXACT, EXACT, "Each physical surface read back as the tag it was written from."));
    }
    out
}
