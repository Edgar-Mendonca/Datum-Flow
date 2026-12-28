//! Tetrahedra from the drawing (0.2.11, after Datum Mesh's assemblies): the region's six-node
//! triangles (Flow's own 2D mesher, mid-side nodes on the true arcs) are swept into layers of
//! prisms along the extrusion or round the revolve, and each prism is cut into three tetrahedra
//! by the rule of Dompierre et al. (*How to subdivide pyramids, prisms and hexahedra into
//! tetrahedra*, 1999): every quadrilateral face is cut along the diagonal through its
//! lowest-numbered corner, so neighbouring prisms always agree and the mesh is conforming.
//! Prisms pinched on a revolve's axis become pyramids (two tetrahedra) or one tetrahedron.
//!
//! Every edge of a tetrahedron is a triangle side at one level, a link between two levels, or a
//! diagonal of a swept triangle side; its mid-node is the 2D mid-side node (or corner) carried to
//! the middle level, so mid-nodes lie on the swept true geometry (on the circle for a revolve).
//! Boundary faces are tagged by the 2D edge they were swept from, or as the start and end caps.
//! Then every tetrahedron with all four corners on the boundary is split at its centre (`mesh3`).

use super::mesh3::{split_boundary_tets, Mesh3, Tag};
use crate::mesh::Mesh;
use flow_core::model::Three;
use std::collections::HashMap;

/// The tetrahedra of a prism with corners `v` (bottom 0, 1, 2; top 3, 4, 5 above them), cut so
/// each quadrilateral face's diagonal passes through its lowest corner (from Datum Mesh).
/// Corners that coincide (a revolve's axis) give a pyramid or a single tetrahedron.
pub fn prism(v: [u32; 6]) -> Vec<[usize; 4]> {
    let pinched: Vec<usize> = (0..3).filter(|&i| v[i] == v[i + 3]).collect();
    match pinched.len() {
        0 => {
            // Turn the prism so its lowest corner is corner 0 (Dompierre's table).
            const P: [[usize; 6]; 6] = [[0, 1, 2, 3, 4, 5], [1, 2, 0, 4, 5, 3], [2, 0, 1, 5, 3, 4], [3, 5, 4, 0, 2, 1], [4, 3, 5, 1, 0, 2], [5, 4, 3, 2, 1, 0]];
            let lo = (0..6).min_by_key(|&i| v[i]).unwrap_or(0);
            let p = P[lo];
            if v[p[1]].min(v[p[5]]) < v[p[2]].min(v[p[4]]) {
                vec![[p[0], p[1], p[2], p[5]], [p[0], p[1], p[5], p[4]], [p[0], p[4], p[5], p[3]]]
            } else {
                vec![[p[0], p[1], p[2], p[4]], [p[0], p[4], p[2], p[5]], [p[0], p[4], p[5], p[3]]]
            }
        }
        1 => {
            let a = pinched[0];
            let (j, k) = ((a + 1) % 3, (a + 2) % 3);
            let q = [j, k, k + 3, j + 3];
            let lo = (0..4).min_by_key(|&i| v[q[i]]).unwrap_or(0);
            let (b0, b1, b2, b3) = (q[lo], q[(lo + 1) % 4], q[(lo + 2) % 4], q[(lo + 3) % 4]);
            vec![[a, b0, b1, b2], [a, b0, b2, b3]]
        }
        2 => {
            let k = (0..3).find(|i| !pinched.contains(i)).unwrap_or(0);
            vec![[pinched[0], pinched[1], k, k + 3]]
        }
        _ => vec![],
    }
}

/// The two triangles of a quadrilateral face a-b-c-d, cut through its lowest corner (as `prism`
/// cuts it), leaving out triangles pinched on an axis (from Datum Mesh).
pub fn quad(a: u32, b: u32, c: u32, d: u32) -> Vec<[u32; 3]> {
    let q = [a, b, c, d];
    let lo = (0..4).min_by_key(|&i| q[i]).unwrap_or(0);
    let t = if lo % 2 == 0 { [[a, b, c], [a, c, d]] } else { [[b, c, d], [b, d, a]] };
    t.into_iter().filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect()
}

/// Sweep the 2D mesh `g` of the region `layers` times along `three`.
pub fn sweep(g: &Mesh, three: &Three, layers: usize) -> Result<Mesh3, String> {
    let layers = layers.max(1);
    let full = three.full_turn();
    let revolve = !matches!(three.sweep, flow_core::model::Sweep3::Extrude { .. });
    let nv = g.nv;
    let span = g.nodes.iter().fold(0.0f64, |a, p| a.max(p[0].abs()).max(p[1].abs())).max(1e-300);
    let tol = 1e-9 * span;
    // On the axis: the point does not move as it turns.
    let on_axis = |p: [f64; 2]| revolve && {
        let q = three.place(p, 0.5);
        let r = three.place(p, 0.0);
        (q[0] - r[0]).hypot(q[1] - r[1]).hypot(q[2] - r[2]) < tol
    };
    let axis: Vec<bool> = g.nodes[..nv].iter().map(|&p| on_axis(p)).collect();
    let mut nodes: Vec<[f64; 3]> = vec![];
    let mut map = vec![0u32; nv * (layers + 1)];
    for lv in 0..=layers {
        for i in 0..nv {
            let same = if lv > 0 && (axis[i] || (full && lv == layers)) { Some(map[i]) } else { None };
            map[lv * nv + i] = match same {
                Some(n) => n,
                None => {
                    nodes.push(three.place(g.nodes[i], lv as f64 / layers as f64));
                    (nodes.len() - 1) as u32
                }
            };
        }
    }
    let at = |i: usize, lv: usize| map[lv * nv + i];
    // The 2D mid-side node of each triangle side.
    let mut mid2: HashMap<(u32, u32), u32> = HashMap::new();
    for t in &g.tris {
        for (k, (a, b)) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].into_iter().enumerate() {
            mid2.insert((a.min(b), a.max(b)), t[3 + k]);
        }
    }
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    let mut els: Vec<u32> = Vec::with_capacity(g.tris.len() * layers * 30);
    let mut solid = vec![];
    for (ti, tri) in g.tris.iter().enumerate() {
        let c = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        for l in 0..layers {
            let par = [(c[0], l), (c[1], l), (c[2], l), (c[0], l + 1), (c[1], l + 1), (c[2], l + 1)];
            let v = par.map(|(i, lv)| at(i, lv));
            for t in prism(v) {
                els.extend(t.iter().map(|&k| v[k]));
                for (a, b) in super::elem::TET_EDGES {
                    let ((ia, la), (ib, lb)) = (par[t[a]], par[t[b]]);
                    let (ga, gb) = (v[t[a]], v[t[b]]);
                    let id = *mids.entry((ga.min(gb), ga.max(gb))).or_insert_with(|| {
                        let p2 = if ia == ib { g.nodes[ia] } else { g.nodes[mid2[&((ia as u32).min(ib as u32), (ia as u32).max(ib as u32))] as usize] };
                        // A corner on the axis has no level of its own: take the other end's.
                        let f = match (axis[ia], axis[ib]) {
                            (true, false) => lb as f64,
                            (false, true) => la as f64,
                            _ => (la + lb) as f64 / 2.0,
                        };
                        nodes.push(three.place(p2, f / layers as f64));
                        (nodes.len() - 1) as u32
                    });
                    els.push(id);
                }
                solid.push(g.solid.get(ti).copied().unwrap_or(0));
            }
        }
    }
    // Tags: each swept 2D boundary edge, then the caps.
    let key = |t: [u32; 3]| {
        let mut k = t;
        k.sort_unstable();
        k
    };
    let mut tag_of: HashMap<[u32; 3], Tag> = HashMap::new();
    for e in &g.edges {
        let (a, b) = (e.n[0] as usize, e.n[2] as usize);
        for l in 0..layers {
            for t in quad(at(a, l), at(b, l), at(b, l + 1), at(a, l + 1)) {
                tag_of.insert(key(t), Tag::Edge { shape: e.shape, edge: e.edge });
            }
        }
    }
    if !full {
        for (lv, tag) in [(0, Tag::Start), (layers, Tag::End)] {
            for t in &g.tris {
                let k = [at(t[0] as usize, lv), at(t[1] as usize, lv), at(t[2] as usize, lv)];
                if k[0] != k[1] && k[1] != k[2] && k[0] != k[2] {
                    tag_of.insert(key(k), tag.clone());
                }
            }
        }
    }
    let mut m = Mesh3::assemble(nodes, 10, els, solid, &|c| tag_of.get(&[c[0], c[1], c[2]]).cloned())?;
    let split = split_boundary_tets(&mut m);
    m.method = format!(
        "10-node tetrahedra: the drawing's {} triangles {} in {layers} layers, each prism cut into three{}",
        g.tris.len(),
        if revolve { "turned round the axis" } else { "swept through the depth" },
        if split > 0 { format!("; {split} tetrahedra with no corner inside the region were split at their centre") } else { String::new() }
    );
    Ok(m)
}
