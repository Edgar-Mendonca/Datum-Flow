//! The 3D problem a model poses on its 3D mesh (0.2.12). Every boundary face carries the
//! condition of where it came from: the faces swept from a 2D edge take that edge's boundary,
//! the end caps their own (`Three::start`, `Three::end`; a fixed wall by default), and the named
//! surfaces of an imported mesh the boundary of the same name. Where boundaries meet, as in 2D,
//! fixed walls win, then moving walls, then inlets, then symmetry.

use super::Setup3;
use flow_core::model::*;
use flow_mesh::three::elem::{self, cross, norm, P};
use flow_mesh::three::{Mesh3, Tag};
use std::collections::HashMap;

/// What a tag of the mesh is in the model: the id of its boundary, or 0 for an end cap that is a
/// fixed wall. An error says which faces have no boundary.
pub fn tag_boundary(m: &Model, t: &Tag) -> Result<u32, String> {
    let three = m.three.as_ref();
    match t {
        Tag::Edge { shape, edge } => {
            let e = EdgeRef { shape: *shape, edge: *edge };
            m.boundary_of(e).map(|b| b.id).ok_or_else(|| format!("The faces swept from the edge \"{}\" have no boundary.", m.edge_name(e)))
        }
        Tag::Start => Ok(three.map(|t| t.start).filter(|id| m.boundary(*id).is_some()).unwrap_or(0)),
        Tag::End => Ok(three.map(|t| t.end).filter(|id| m.boundary(*id).is_some()).unwrap_or(0)),
        Tag::Named { name } => m.boundaries.iter().find(|b| b.name.trim().eq_ignore_ascii_case(name.trim())).map(|b| b.id).ok_or_else(|| format!("The mesh's surface \"{name}\" has no boundary: give a boundary that name.")),
    }
}

/// The boundary of every face of the mesh (0: a fixed wall at an end cap).
pub fn face_boundaries(m: &Model, ms: &Mesh3) -> Result<Vec<u32>, String> {
    let tags: Vec<u32> = ms.tags.iter().map(|t| tag_boundary(m, t)).collect::<Result<_, _>>()?;
    Ok(ms.faces.iter().map(|f| tags[f.tag as usize]).collect())
}

/// The reference positions of a face's nodes, as `elem::face_shape` takes them.
fn face_refs(nf: usize) -> &'static [(f64, f64)] {
    if nf == 9 {
        &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, 0.0)]
    } else {
        &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 0.0), (0.5, 0.5), (0.0, 0.5)]
    }
}

/// The outward unit normal of a face at each of its nodes.
pub fn node_normals(xyz: &[P]) -> Vec<P> {
    face_refs(xyz.len())
        .iter()
        .map(|&(s, t)| {
            let (_, d) = elem::face_shape(xyz.len(), s, t);
            let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
            for (i, p) in xyz.iter().enumerate() {
                for c in 0..3 {
                    a[c] += d[i][0] * p[c];
                    b[c] += d[i][1] * p[c];
                }
            }
            let n = cross(a, b);
            n.map(|v| v / norm(n).max(1e-300))
        })
        .collect()
}

/// The area of every boundary's faces (m²), by boundary id.
pub fn areas(ms: &Mesh3, fb: &[u32]) -> HashMap<u32, f64> {
    let mut out: HashMap<u32, f64> = HashMap::new();
    for (f, b) in ms.faces.iter().zip(fb) {
        *out.entry(*b).or_default() += elem::face_points(&ms.face_xyz(f)).iter().map(|q| norm(q.1)).sum::<f64>();
    }
    out
}

/// +1 when the drawing lies on the side of a revolve's axis where y (or x) is above it, −1 below.
pub fn side(m: &Model) -> f64 {
    match (m.three.as_ref().map(|t| &t.sweep), m.bounds()) {
        (Some(Sweep3::Revolve { axis, at, .. }), Some(b)) => {
            let mid = match axis { Axis::X => (b[1] + b[3]) / 2.0, Axis::Y => (b[0] + b[2]) / 2.0 };
            if mid >= *at { 1.0 } else { -1.0 }
        }
        _ => 1.0,
    }
}

/// A 2D vector of the drawing (a wall's speed) at a point of the 3D shape: as it is for an
/// extrusion, turned with the point for a revolve.
pub fn turn(three: Option<&Three>, f: f64, u: [f64; 2]) -> P {
    match three.map(|t| &t.sweep) {
        Some(Sweep3::Revolve { axis, angle, .. }) => {
            let (c, s) = ((f * angle).cos(), (f * angle).sin());
            match axis { Axis::X => [u[0], u[1] * c, u[1] * s], Axis::Y => [u[0] * c, u[1], -u[0] * s] }
        }
        _ => [u[0], u[1], 0.0],
    }
}

impl Setup3 {
    /// The problem a model poses on its 3D mesh.
    pub fn from_model(m: &Model, ms: &Mesh3) -> Result<Setup3, String> {
        let mut s = Setup3::new(ms, m.fluid.rho, m.fluid.mu);
        s.grad_div = m.solver.grad_div;
        let fb = face_boundaries(m, ms)?;
        let three = m.three.as_ref();
        let sd = side(m);
        let area = areas(ms, &fb);
        let kind = |b: u32| -> BcKind { m.boundary(b).map(|x| x.kind.clone()).unwrap_or(BcKind::Wall { u: [0.0; 2] }) };
        let rank = |k: &BcKind| match k { BcKind::Symmetry | BcKind::Periodic { .. } => 9, BcKind::Inlet { .. } => 1, BcKind::Wall { u } if *u != [0.0, 0.0] => 2, BcKind::Wall { .. } => 3, BcKind::Outlet { .. } | BcKind::PressureInlet { .. } => 0 };
        // The outward normal summed at every node of each boundary's faces (inlets: across them).
        let mut normal: HashMap<(u32, u32), P> = HashMap::new();
        let mut slip: std::collections::BTreeMap<usize, Vec<P>> = Default::default();
        for (f, &b) in ms.faces.iter().zip(&fb) {
            let nodes = ms.face_nodes(f);
            for (q, n) in nodes.iter().zip(node_normals(&ms.face_xyz(f))) {
                let v = normal.entry((b, *q)).or_insert([0.0; 3]);
                for c in 0..3 {
                    v[c] += n[c];
                }
            }
        }
        for pass in 0..4 {
            for (fi, (f, &b)) in ms.faces.iter().zip(&fb).enumerate() {
                let k = kind(b);
                if rank(&k) != pass && !(pass == 0 && rank(&k) == 9) {
                    continue;
                }
                let name = m.boundary(b).map(|x| x.name.clone()).unwrap_or_else(|| "The end caps".into());
                let nodes = ms.face_nodes(f);
                match &k {
                    BcKind::Outlet { pressure } | BcKind::PressureInlet { pressure } => s.outlets.push((fi, *pressure)),
                    BcKind::Periodic { .. } => return Err(format!("{name} is periodic: periodic boundaries in 3D come in a later release.")),
                    BcKind::Symmetry => {
                        for (q, n) in nodes.iter().zip(node_normals(&ms.face_xyz(f))) {
                            let v = slip.entry(*q as usize).or_default();
                            if !v.iter().any(|w| (0..3).all(|c| (w[c] - n[c]).abs() < 1e-9)) {
                                v.push(n);
                            }
                        }
                    }
                    BcKind::Wall { u } => {
                        for &q in &nodes {
                            let f3 = three.map(|t| t.unplace(ms.nodes[q as usize], sd).1).unwrap_or(0.0);
                            let v = turn(three, f3, *u);
                            for c in 0..3 {
                                s.vel[3 * q as usize + c] = Some(v[c]);
                            }
                        }
                    }
                    BcKind::Inlet { speed, profile, rate, formula, table } => {
                        let mean = match rate { Some(q) => q / area.get(&b).copied().unwrap_or(0.0).max(1e-300), None => *speed };
                        let edge = match &ms.tags[f.tag as usize] { Tag::Edge { shape, edge } => m.shape(*shape).map(|sh| (sh.geom.edge_ends(*edge as usize), sh)), _ => None };
                        if edge.is_none() && *profile != Profile::Uniform {
                            return Err(format!("Inlet \"{name}\" is on an end cap or a surface of an imported mesh: give it a uniform speed (its other profiles run along a 2D edge)."));
                        }
                        for &q in &nodes {
                            let x = ms.nodes[q as usize];
                            let (p2, f3) = three.map(|t| t.unplace(x, sd)).unwrap_or(([x[0], x[1]], 0.0));
                            let at = edge.map(|((a, z), _)| {
                                let l2 = ((z[0] - a[0]).powi(2) + (z[1] - a[1]).powi(2)).max(1e-300);
                                (((p2[0] - a[0]) * (z[0] - a[0]) + (p2[1] - a[1]) * (z[1] - a[1])) / l2).clamp(0.0, 1.0)
                            });
                            // A revolved inlet from the axis to the wall: the round pipe's profile.
                            let pipe = match (three.map(|t| &t.sweep), edge) {
                                (Some(Sweep3::Revolve { axis, at: ax, .. }), Some(((a, z), _))) => {
                                    let r = |p: [f64; 2]| match axis { Axis::X => (p[1] - ax).abs(), Axis::Y => (p[0] - ax).abs() };
                                    let (ra, rz) = (r(a), r(z));
                                    (ra.min(rz) < 1e-9 * ra.max(rz).max(1e-300)).then(|| (r(p2), ra.max(rz)))
                                }
                                _ => None,
                            };
                            let full = three.is_some_and(|t| t.full_turn());
                            let v = match (profile, at) {
                                (Profile::Parabolic | Profile::Duct, Some(_)) if pipe.is_some() => {
                                    let (r, rr) = pipe.expect("checked");
                                    mean * 2.0 * (1.0 - (r / rr.max(1e-300)).powi(2)).max(0.0)
                                }
                                (Profile::Duct, Some(t)) if !full => mean * 36.0 * t * (1.0 - t) * f3 * (1.0 - f3),
                                (Profile::Parabolic | Profile::Duct, Some(t)) => mean * 6.0 * t * (1.0 - t),
                                (Profile::Formula, Some(t)) => flow_core::params::eval_at(formula, &m.params, t, p2, 0.0).map_err(|e| format!("The formula of {name} cannot be used: {e}"))?,
                                (Profile::Table, Some(t)) => crate::setup::table_at(table, t),
                                _ => mean,
                            };
                            let n = normal[&(b, q)];
                            let l = norm(n).max(1e-300);
                            for c in 0..3 {
                                s.vel[3 * q as usize + c] = Some(-v * n[c] / l);
                            }
                        }
                    }
                }
            }
        }
        // Slip: the velocity across each symmetry face is zero. Faces square to an axis hold that
        // component; others would need the components tied (not in 3D yet).
        for (q, nrms) in slip {
            if (0..3).any(|c| s.vel[3 * q + c].is_some()) {
                continue;
            }
            for n in nrms {
                let Some(c) = (0..3).find(|&c| n[c].abs() > 1.0 - 1e-6) else {
                    return Err("A symmetry (slip) face of the 3D shape is not square to x, y or z: in 3D, symmetry faces must be flat and face along an axis.".into());
                };
                s.vel[3 * q + c] = Some(0.0);
            }
        }
        if s.outlets.is_empty() {
            s.pin = Some(0);
        }
        Ok(s)
    }
}
