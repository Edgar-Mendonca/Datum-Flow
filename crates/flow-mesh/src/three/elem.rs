//! The 3D elements (0.2.11): 10-node tetrahedra (P2) and 27-node bricks (Q2), isoparametric, with
//! their faces (6-node triangles, 9-node quadrilaterals) and integration rules. These are the
//! velocity elements of Taylor–Hood in 3D: P2–P1 on tetrahedra and Q2–Q1 on bricks (Boffi,
//! Brezzi and Fortin 2008, §8); the pressure will live on the corners.
//!
//! Tetrahedra (from Datum Mesh): corners 0–3 in volume coordinates L = (1 − ξ − η − ζ, ξ, η, ζ),
//! then the mid-edge nodes of (0,1), (1,2), (2,0), (0,3), (1,3), (2,3). Bricks: the reference cube
//! [−1, 1]³, corners round the bottom (ζ = −1) then the top, then the mid-edge nodes of (0,1),
//! (1,2), (2,3), (3,0), (4,5), (5,6), (6,7), (7,4), (0,4), (1,5), (2,6), (3,7) (Datum Mesh's
//! order), then the centres of the six faces in `HEX_FACES` order, then the centre.
//! The 27 shape functions are products of the 1D quadratic Lagrange functions on {−1, 0, 1}.

pub type P = [f64; 3];

/// The tetrahedron's six edges, by corner, in mid-node order.
pub const TET_EDGES: [(usize, usize); 6] = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)];
/// The face opposite each corner, by its corners, turned so the right-hand rule points out.
pub const TET_FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
/// The corners of the reference cube.
pub const HEX_CORNER: [[f64; 3]; 8] = [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]];
/// The brick's twelve edges, by corner, in mid-node order.
pub const HEX_EDGES: [(usize, usize); 12] = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
/// The brick's six faces by their corners, each turned so the right-hand rule points out:
/// ζ = −1, ζ = +1, η = −1, ξ = +1, η = +1, ξ = −1.
pub const HEX_FACES: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: P) -> f64 {
    dot(a, a).sqrt()
}

/// The brick's edge between corners `a` and `b`.
pub fn hex_edge(a: usize, b: usize) -> Option<usize> {
    HEX_EDGES.iter().position(|&(p, q)| (p, q) == (a, b) || (p, q) == (b, a))
}
/// The tetrahedron's edge between corners `a` and `b`.
pub fn tet_edge(a: usize, b: usize) -> usize {
    TET_EDGES.iter().position(|&(p, q)| (p, q) == (a, b) || (p, q) == (b, a)).unwrap_or(0)
}

/// The natural coordinates of a 27-node brick's nodes, in element order.
pub fn hex_ref() -> Vec<P> {
    let mut v = HEX_CORNER.to_vec();
    for (a, b) in HEX_EDGES {
        v.push([0, 1, 2].map(|k| (HEX_CORNER[a][k] + HEX_CORNER[b][k]) / 2.0));
    }
    for f in HEX_FACES {
        v.push([0, 1, 2].map(|k| f.iter().map(|&c| HEX_CORNER[c][k]).sum::<f64>() / 4.0));
    }
    v.push([0.0; 3]);
    v
}
/// The natural coordinates of a 10-node tetrahedron's nodes, in element order.
pub fn tet_ref() -> Vec<P> {
    let c = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut v = c.to_vec();
    for (a, b) in TET_EDGES {
        v.push([0, 1, 2].map(|k| (c[a][k] + c[b][k]) / 2.0));
    }
    v
}

/// 1D quadratic Lagrange functions on {−1, 0, 1} at t, and their derivatives, by node −1, 0, 1.
fn lag(t: f64) -> ([f64; 3], [f64; 3]) {
    ([0.5 * t * (t - 1.0), 1.0 - t * t, 0.5 * t * (t + 1.0)], [t - 0.5, -2.0 * t, t + 0.5])
}

/// Shape functions of the 27-node brick and their derivatives in (ξ, η, ζ).
pub fn hex_shape(x: P) -> (Vec<f64>, Vec<P>) {
    let l = [lag(x[0]), lag(x[1]), lag(x[2])];
    let idx = |v: f64| (v.round() as i64 + 1) as usize;
    let mut n = Vec::with_capacity(27);
    let mut d = Vec::with_capacity(27);
    for r in hex_ref() {
        let (i, j, k) = (idx(r[0]), idx(r[1]), idx(r[2]));
        n.push(l[0].0[i] * l[1].0[j] * l[2].0[k]);
        d.push([l[0].1[i] * l[1].0[j] * l[2].0[k], l[0].0[i] * l[1].1[j] * l[2].0[k], l[0].0[i] * l[1].0[j] * l[2].1[k]]);
    }
    (n, d)
}

/// Shape functions of the 10-node tetrahedron and their derivatives in (ξ, η, ζ) (from Datum Mesh).
pub fn tet_shape(x: P) -> (Vec<f64>, Vec<P>) {
    let l = [1.0 - x[0] - x[1] - x[2], x[0], x[1], x[2]];
    let dl: [P; 4] = [[-1.0, -1.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut n = Vec::with_capacity(10);
    let mut d = Vec::with_capacity(10);
    for i in 0..4 {
        n.push(l[i] * (2.0 * l[i] - 1.0));
        d.push(dl[i].map(|v| v * (4.0 * l[i] - 1.0)));
    }
    for (a, b) in TET_EDGES {
        n.push(4.0 * l[a] * l[b]);
        d.push([0, 1, 2].map(|c| 4.0 * (dl[a][c] * l[b] + l[a] * dl[b][c])));
    }
    (n, d)
}

/// Gauss–Legendre points in the cube, 3 per direction (exact to degree 5 in each; weights sum to 8).
pub fn hex_rule() -> Vec<(P, f64)> {
    let a = 0.6f64.sqrt();
    let g = [(-a, 5.0 / 9.0), (0.0, 8.0 / 9.0), (a, 5.0 / 9.0)];
    let mut out = vec![];
    for &(z, wz) in &g {
        for &(y, wy) in &g {
            for &(x, wx) in &g {
                out.push(([x, y, z], wx * wy * wz));
            }
        }
    }
    out
}

/// 14 points in the tetrahedron, exact to degree 5 (weights sum to 1/6; from Datum Mesh).
pub fn tet_rule() -> Vec<(P, f64)> {
    let mut out = vec![];
    for (a, w) in [(0.092_735_250_310_891_2, 0.073_493_043_116_361_96), (0.310_885_919_263_300_6, 0.112_687_925_718_015_85)] {
        let b = 1.0 - 3.0 * a;
        for p in [[a, a, a], [b, a, a], [a, b, a], [a, a, b]] {
            out.push((p, w / 6.0));
        }
    }
    let (b, c) = (0.045_503_704_125_649_7, 0.5 - 0.045_503_704_125_649_7);
    for p in [[b, b, c], [b, c, b], [c, b, b], [c, c, b], [c, b, c], [b, c, c]] {
        out.push((p, 0.042_546_020_777_081_47 / 6.0));
    }
    out
}

/// The Jacobian ∂x/∂ξ (rows x, columns ξ) of nodes `xyz` with shape derivatives `d`, and its determinant.
pub fn jac(xyz: &[P], d: &[P]) -> ([[f64; 3]; 3], f64) {
    let mut j = [[0.0; 3]; 3];
    for (p, dn) in xyz.iter().zip(d) {
        for r in 0..3 {
            for c in 0..3 {
                j[r][c] += p[r] * dn[c];
            }
        }
    }
    let det = j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1]) - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0]) + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0]);
    (j, det)
}

/// Whether an element of `per` nodes (10 or 27) is a brick.
pub fn is_hex(per: usize) -> bool {
    per == 27
}

/// det J at a point of an element.
pub fn det_at(xyz: &[P], x: P) -> f64 {
    let (_, d) = if is_hex(xyz.len()) { hex_shape(x) } else { tet_shape(x) };
    jac(xyz, &d).1
}

/// The points where an element's Jacobian is checked: its integration points and its nodes.
pub fn check_points(per: usize) -> Vec<P> {
    if is_hex(per) { hex_rule().into_iter().map(|p| p.0).chain(hex_ref()).collect() } else { tet_rule().into_iter().map(|p| p.0).chain(tet_ref()).collect() }
}

/// det J over the check points: (smallest, largest).
pub fn det_range(xyz: &[P]) -> (f64, f64) {
    check_points(xyz.len()).into_iter().map(|x| det_at(xyz, x)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

/// The element's volume (m³) by its rule (exact for these maps: det J is of degree ≤ 5 per
/// direction on bricks, ≤ 3 on tetrahedra).
pub fn volume(xyz: &[P]) -> f64 {
    let rule = if is_hex(xyz.len()) { hex_rule() } else { tet_rule() };
    rule.into_iter().map(|(x, w)| w * det_at(xyz, x)).sum()
}

/// The element's local faces as node positions within the element: corners, then mid-edge nodes
/// (and the centre on a brick), ordered as a 6-node triangle or a 9-node quadrilateral.
pub fn face_nodes(per: usize, k: usize) -> Vec<usize> {
    if is_hex(per) {
        let c = HEX_FACES[k];
        let mut out = c.to_vec();
        for r in 0..4 {
            out.push(8 + hex_edge(c[r], c[(r + 1) % 4]).unwrap_or(0));
        }
        out.push(20 + k);
        out
    } else {
        let c = TET_FACES[k];
        let mut out = c.to_vec();
        for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
            out.push(4 + tet_edge(a, b));
        }
        out
    }
}
/// Faces per element: 4 or 6.
pub fn faces_per(per: usize) -> usize {
    if is_hex(per) { 6 } else { 4 }
}
/// Corners per element: 4 or 8.
pub fn corners(per: usize) -> usize {
    if is_hex(per) { 8 } else { 4 }
}

/// Shape functions on a face (6-node triangle in (s, t) with L = (1 − s − t, s, t), or 9-node
/// quadrilateral on [−1, 1]²) and their derivatives.
pub fn face_shape(nf: usize, s: f64, t: f64) -> (Vec<f64>, Vec<[f64; 2]>) {
    if nf == 9 {
        let (a, b) = (lag(s), lag(t));
        // Corners (−,−), (+,−), (+,+), (−,+); mid-edges of 0–1, 1–2, 2–3, 3–0; centre.
        let at: [(usize, usize); 9] = [(0, 0), (2, 0), (2, 2), (0, 2), (1, 0), (2, 1), (1, 2), (0, 1), (1, 1)];
        let n = at.iter().map(|&(i, j)| a.0[i] * b.0[j]).collect();
        let d = at.iter().map(|&(i, j)| [a.1[i] * b.0[j], a.0[i] * b.1[j]]).collect();
        return (n, d);
    }
    let l = [1.0 - s - t, s, t];
    let dl = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
    let mut n = vec![];
    let mut d = vec![];
    for i in 0..3 {
        n.push(l[i] * (2.0 * l[i] - 1.0));
        d.push(dl[i].map(|v| v * (4.0 * l[i] - 1.0)));
    }
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        n.push(4.0 * l[a] * l[b]);
        d.push([0, 1].map(|c| 4.0 * (dl[a][c] * l[b] + l[a] * dl[b][c])));
    }
    (n, d)
}

/// Integration points on a face: (s, t, weight); 3 × 3 Gauss on quadrilaterals (degree 5 each
/// way), the 7-point rule of degree 5 on triangles (Dunavant 1985; weights sum to 1/2).
pub fn face_rule(nf: usize) -> Vec<(f64, f64, f64)> {
    if nf == 9 {
        let a = 0.6f64.sqrt();
        let g = [(-a, 5.0 / 9.0), (0.0, 8.0 / 9.0), (a, 5.0 / 9.0)];
        return g.iter().flat_map(|&(t, wt)| g.iter().map(move |&(s, ws)| (s, t, ws * wt))).collect();
    }
    let (a1, b1, w1) = (0.059_715_871_789_769_82, 0.470_142_064_105_115_1, 0.132_394_152_788_506_2);
    let (a2, b2, w2) = (0.797_426_985_353_087_3, 0.101_286_507_323_456_3, 0.125_939_180_544_827_2);
    let mut out = vec![(1.0 / 3.0, 1.0 / 3.0, 0.225 / 2.0)];
    for (a, b, w) in [(a1, b1, w1), (a2, b2, w2)] {
        for (s, t) in [(b, b), (a, b), (b, a)] {
            out.push((s, t, w / 2.0));
        }
    }
    out
}

/// A face's integration points: the point and its outward normal times the area element.
pub fn face_points(xyz: &[P]) -> Vec<(P, P)> {
    face_rule(xyz.len())
        .into_iter()
        .map(|(s, t, w)| {
            let (n, d) = face_shape(xyz.len(), s, t);
            let (mut p, mut a, mut b) = ([0.0; 3], [0.0; 3], [0.0; 3]);
            for (i, x) in xyz.iter().enumerate() {
                for c in 0..3 {
                    p[c] += n[i] * x[c];
                    a[c] += d[i][0] * x[c];
                    b[c] += d[i][1] * x[c];
                }
            }
            (p, cross(a, b).map(|v| v * w))
        })
        .collect()
}

/// A point of an element at natural coordinates `x`.
pub fn at(xyz: &[P], x: P) -> P {
    let (n, _) = if is_hex(xyz.len()) { hex_shape(x) } else { tet_shape(x) };
    let mut p = [0.0; 3];
    for (q, w) in xyz.iter().zip(&n) {
        for c in 0..3 {
            p[c] += w * q[c];
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_functions_are_one_at_their_node_and_sum_to_one_and_rules_integrate_exactly() {
        for (refs, f) in [(hex_ref(), hex_shape as fn(P) -> (Vec<f64>, Vec<P>)), (tet_ref(), tet_shape)] {
            for (i, r) in refs.iter().enumerate() {
                let (n, d) = f(*r);
                for (j, v) in n.iter().enumerate() {
                    assert!((v - if i == j { 1.0 } else { 0.0 }).abs() < 1e-14, "node {i} function {j}: {v}");
                }
                for c in 0..3 {
                    assert!(d.iter().map(|g| g[c]).sum::<f64>().abs() < 1e-13);
                }
            }
        }
        // ∫ ξ⁴ η² over the cube = (2/5)(2/3)(2) and ∫ ξ² η ζ over the tetrahedron = 2!·1!·1!/7! = 4/5040 ... (Dirichlet integral)
        let s: f64 = hex_rule().iter().map(|(x, w)| w * x[0].powi(4) * x[1].powi(2)).sum();
        assert!((s - 0.4 * (2.0 / 3.0) * 2.0).abs() < 1e-14);
        let s: f64 = tet_rule().iter().map(|(x, w)| w * x[0].powi(2) * x[1] * x[2]).sum();
        assert!((s - 2.0 / 5040.0).abs() < 1e-15, "{s}");
        let s: f64 = tet_rule().iter().map(|(x, w)| w * x[0].powi(5)).sum();
        assert!((s - 120.0 / 40320.0).abs() < 1e-15, "{s}");
        let s: f64 = face_rule(6).iter().map(|&(a, b, w)| w * a.powi(3) * b.powi(2)).sum();
        assert!((s - 12.0 / 5040.0).abs() < 1e-15, "{s}");
        // The unit cube's volume and the reference tetrahedron's.
        let cube: Vec<P> = hex_ref().iter().map(|r| r.map(|v| (v + 1.0) / 2.0)).collect();
        assert!((volume(&cube) - 1.0).abs() < 1e-14);
        assert!((volume(&tet_ref()) - 1.0 / 6.0).abs() < 1e-15);
    }
}
