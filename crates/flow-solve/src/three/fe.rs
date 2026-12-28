//! The 3D elements' integration tables (0.2.12): at every integration point, the quadratic
//! velocity shape functions (27-node brick Q2, 10-node tetrahedron P2) and the linear pressure
//! ones on the corners (trilinear Q1 on the brick's 8 corners, P1 on the tetrahedron's 4), with
//! their derivatives in the element's own coordinates. Worked out once per kind of element.
//! Rules: 3 × 3 × 3 Gauss on bricks (degree 5 each way), the 14-point rule of degree 5 on
//! tetrahedra (both from `flow_mesh::three::elem`).

use flow_mesh::three::elem::{self, P, HEX_CORNER};
use std::sync::OnceLock;

/// Most nodes and corners of an element: the 27-node brick's.
pub const NMAX: usize = 27;
pub const CMAX: usize = 8;

/// One integration point of the reference element.
pub struct Qp {
    pub w: f64,
    pub n: [f64; NMAX],
    pub dn: [P; NMAX],
    pub l: [f64; CMAX],
    pub dl: [P; CMAX],
}

/// A kind of element: nodes, corners and its integration points.
pub struct Table {
    pub per: usize,
    pub nc: usize,
    pub qp: Vec<Qp>,
}

/// The linear (pressure) functions on the corners at `x` and their derivatives.
pub fn linear(per: usize, x: P) -> ([f64; CMAX], [P; CMAX]) {
    let (mut l, mut d) = ([0.0; CMAX], [[0.0; 3]; CMAX]);
    if per == 27 {
        for (b, c) in HEX_CORNER.iter().enumerate() {
            let f = [0, 1, 2].map(|k| 0.5 * (1.0 + c[k] * x[k]));
            l[b] = f[0] * f[1] * f[2];
            d[b] = [0.5 * c[0] * f[1] * f[2], 0.5 * c[1] * f[0] * f[2], 0.5 * c[2] * f[0] * f[1]];
        }
    } else {
        l[..4].copy_from_slice(&[1.0 - x[0] - x[1] - x[2], x[0], x[1], x[2]]);
        d[..4].copy_from_slice(&[[-1.0, -1.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    }
    (l, d)
}

/// The shape functions at any point `x` of the reference element (weight 0).
pub fn qp_at(per: usize, x: P) -> Qp {
    let (nv, dv) = if per == 27 { elem::hex_shape(x) } else { elem::tet_shape(x) };
    let (mut n, mut dn) = ([0.0; NMAX], [[0.0; 3]; NMAX]);
    n[..per].copy_from_slice(&nv);
    dn[..per].copy_from_slice(&dv);
    let (l, dl) = linear(per, x);
    Qp { w: 0.0, n, dn, l, dl }
}

fn build(per: usize) -> Table {
    let rule = if per == 27 { elem::hex_rule() } else { elem::tet_rule() };
    let qp = rule
        .into_iter()
        .map(|(x, w)| {
            let (nv, dv) = if per == 27 { elem::hex_shape(x) } else { elem::tet_shape(x) };
            let (mut n, mut dn) = ([0.0; NMAX], [[0.0; 3]; NMAX]);
            n[..per].copy_from_slice(&nv);
            dn[..per].copy_from_slice(&dv);
            let (l, dl) = linear(per, x);
            Qp { w, n, dn, l, dl }
        })
        .collect();
    Table { per, nc: elem::corners(per), qp }
}

/// The table of bricks (27 nodes) or tetrahedra (10).
pub fn table(per: usize) -> &'static Table {
    static HEX: OnceLock<Table> = OnceLock::new();
    static TET: OnceLock<Table> = OnceLock::new();
    if per == 27 { HEX.get_or_init(|| build(27)) } else { TET.get_or_init(|| build(10)) }
}

/// The element at one integration point: shape-function gradients in x, y, z, det J, the point.
pub struct Geo {
    pub g: [P; NMAX],
    pub gl: [P; CMAX],
    pub det: f64,
    pub x: P,
}

/// Map the reference gradients through the element's Jacobian (nodes `xyz`, `per` of them).
pub fn geo(xyz: &[P], q: &Qp, per: usize, nc: usize) -> Geo {
    let mut j = [[0.0; 3]; 3];
    let mut x = [0.0; 3];
    for a in 0..per {
        let (p, d) = (xyz[a], q.dn[a]);
        for r in 0..3 {
            x[r] += q.n[a] * p[r];
            for c in 0..3 {
                j[r][c] += p[r] * d[c];
            }
        }
    }
    let det = j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1]) - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0]) + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0]);
    let id = 1.0 / det;
    // (J⁻¹)ᵀ: ∂N/∂x_c = Σ_k ∂N/∂ξ_k (J⁻¹)_kc, with J⁻¹ the adjugate over det.
    let inv = [
        [(j[1][1] * j[2][2] - j[1][2] * j[2][1]) * id, (j[0][2] * j[2][1] - j[0][1] * j[2][2]) * id, (j[0][1] * j[1][2] - j[0][2] * j[1][1]) * id],
        [(j[1][2] * j[2][0] - j[1][0] * j[2][2]) * id, (j[0][0] * j[2][2] - j[0][2] * j[2][0]) * id, (j[0][2] * j[1][0] - j[0][0] * j[1][2]) * id],
        [(j[1][0] * j[2][1] - j[1][1] * j[2][0]) * id, (j[0][1] * j[2][0] - j[0][0] * j[2][1]) * id, (j[0][0] * j[1][1] - j[0][1] * j[1][0]) * id],
    ];
    let phys = |d: P| [0, 1, 2].map(|c| d[0] * inv[0][c] + d[1] * inv[1][c] + d[2] * inv[2][c]);
    let mut g = [[0.0; 3]; NMAX];
    for a in 0..per {
        g[a] = phys(q.dn[a]);
    }
    let mut gl = [[0.0; 3]; CMAX];
    for b in 0..nc {
        gl[b] = phys(q.dl[b]);
    }
    Geo { g, gl, det, x }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_integrate_polynomials_exactly_and_the_gradients_are_right() {
        // On a sheared, stretched brick and tetrahedron (affine maps), ∫ of a polynomial of the
        // element's own degree in x, y, z is exact, and ∇ of a quadratic is reproduced at every point.
        let map = |p: P| [2.0 * p[0] + 0.3 * p[1] + 0.1, 0.2 * p[0] + 1.5 * p[1] - 0.4 * p[2], 0.1 * p[1] + 0.7 * p[2] + 2.0];
        let f = |x: P| x[0] * x[0] + 2.0 * x[1] * x[2] - x[2] + 0.5;
        let grad = |x: P| [2.0 * x[0], 2.0 * x[2], 2.0 * x[1] - 1.0];
        for per in [27usize, 10] {
            let refs = if per == 27 { elem::hex_ref() } else { elem::tet_ref() };
            let xyz: Vec<P> = refs.iter().map(|&r| map(r)).collect();
            let t = table(per);
            let (mut vol, mut lin) = (0.0, [0.0; CMAX]);
            for q in &t.qp {
                let e = geo(&xyz, q, per, t.nc);
                let (mut v, mut gv) = (0.0, [0.0; 3]);
                for a in 0..per {
                    let fa = f(xyz[a]);
                    v += q.n[a] * fa;
                    for c in 0..3 {
                        gv[c] += e.g[a][c] * fa;
                    }
                }
                assert!((v - f(e.x)).abs() < 1e-12, "{per}: value");
                for c in 0..3 {
                    assert!((gv[c] - grad(e.x)[c]).abs() < 1e-11, "{per}: gradient {c}");
                }
                vol += q.w * e.det;
                for b in 0..t.nc {
                    lin[b] += q.w * e.det * q.l[b];
                }
                // The corner functions sum to one, their gradients to zero.
                assert!((q.l[..t.nc].iter().sum::<f64>() - 1.0).abs() < 1e-14);
                assert!((0..3).all(|c| e.gl[..t.nc].iter().map(|g| g[c]).sum::<f64>().abs() < 1e-12));
            }
            assert!((vol - elem::volume(&xyz)).abs() < 1e-13);
            // Each corner function carries 1/8 (brick) or 1/4 (tetrahedron) of an affine element.
            for b in 0..t.nc {
                assert!((lin[b] - vol / t.nc as f64).abs() < 1e-13, "{per}: corner {b}");
            }
        }
    }
}
