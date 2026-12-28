//! The discrete inf–sup constant of a 3D mesh (0.2.12), the diagnostic the research proposes from
//! the inf–sup condition (Boffi, Brezzi & Fortin 2008, eq. 20): the generalized eigenvalues of
//! B K⁻¹ Bᵀ q = λ M_p q, with K the vector Laplacian on the velocities (zero on the boundary),
//! B = −∫ q ∇·v and M_p the pressure mass matrix. One zero eigenvalue belongs to the constant
//! pressure (its level is not set by a closed box); any other zero is a spurious pressure mode.
//! β = √(the smallest positive λ) should not fall as the mesh is refined. Dense: small meshes only.

use super::assemble::{assemble3, pattern, Free3};
use super::fe::{geo, table};
use super::{Dofs3, Setup3};
use crate::sparse::{Csc, SparseLu};
use faer::{Mat, Side};
use flow_mesh::three::Mesh3;

#[derive(Clone, Debug)]
pub struct InfSup {
    pub pressures: usize,
    /// Eigenvalues below 10⁻⁹ of the largest.
    pub zero_modes: usize,
    /// √(the smallest eigenvalue above them).
    pub beta: f64,
    pub largest: f64,
}

/// The inf–sup diagnostic of a mesh (at most a few thousand pressures).
pub fn infsup(m: &Mesh3) -> Result<InfSup, String> {
    let d = Dofs3::of(m);
    let mut s = Setup3::new(m, 0.0, 1.0);
    s.enclose(m, |_| [0.0; 3]);
    s.pin = None;
    let fr = Free3::new(d, &s);
    let mut jac = pattern(m, d, &fr);
    let x = vec![0.0; d.n()];
    assemble3(None, m, &s, d, &x, 1.0, false, Some((&mut jac, &fr)));
    let nu = fr.block.iter().filter(|b| **b == 0).count();
    let np = fr.n - nu;
    if np > 4000 {
        return Err("The mesh is too large for the dense inf–sup diagnostic.".into());
    }
    // K (velocity rows and columns) and B (pressure rows, velocity columns).
    let mut kcols: Vec<Vec<usize>> = vec![vec![]; nu];
    let mut kval: Vec<Vec<f64>> = vec![vec![]; nu];
    let mut b = vec![vec![0.0; nu]; np];
    for c in 0..nu {
        for k in jac.col_ptr[c]..jac.col_ptr[c + 1] {
            let r = jac.row_idx[k];
            if r < nu {
                kcols[c].push(r);
                kval[c].push(jac.val[k]);
            } else {
                b[r - nu][c] = jac.val[k];
            }
        }
    }
    let mut kk = Csc::from_columns(kcols);
    kk.val = kval.into_iter().flatten().collect();
    let mut lu = SparseLu::default();
    lu.factor(&kk)?;
    // S = B K⁻¹ Bᵀ, column by column.
    let mut sm = Mat::<f64>::zeros(np, np);
    for j in 0..np {
        let y = lu.with_factors(&b[j]).ok_or("The velocity Laplacian could not be solved.")?;
        for i in 0..np {
            sm[(i, j)] = b[i].iter().zip(&y).map(|(p, q)| p * q).sum();
        }
    }
    // The consistent pressure mass matrix on the corners.
    let t = table(m.per);
    let mut mp = Mat::<f64>::zeros(np, np);
    let row = |corner: usize| fr.map[d.p(corner)] - nu;
    for e in 0..m.count() {
        let xyz = m.xyz(e);
        let el = m.el(e);
        for q in &t.qp {
            let w = geo(&xyz, q, t.per, t.nc).det * q.w;
            for i in 0..t.nc {
                for j in 0..t.nc {
                    mp[(row(el[i] as usize), row(el[j] as usize))] += w * q.l[i] * q.l[j];
                }
            }
        }
    }
    // M_p = L Lᵀ (Cholesky), then the eigenvalues of L⁻¹ S L⁻ᵀ.
    let mut l = Mat::<f64>::zeros(np, np);
    for j in 0..np {
        let mut v = mp[(j, j)];
        for k in 0..j {
            v -= l[(j, k)] * l[(j, k)];
        }
        if v <= 0.0 {
            return Err("The pressure mass matrix is not positive.".into());
        }
        l[(j, j)] = v.sqrt();
        for i in j + 1..np {
            let mut v = mp[(i, j)];
            for k in 0..j {
                v -= l[(i, k)] * l[(j, k)];
            }
            l[(i, j)] = v / l[(j, j)];
        }
    }
    // W = L⁻¹ S (forward substitution on each column), then C = L⁻¹ Wᵀ (S is symmetric).
    let fwd = |a: &Mat<f64>| {
        let mut w = Mat::<f64>::zeros(np, np);
        for c in 0..np {
            for i in 0..np {
                let mut v = a[(i, c)];
                for k in 0..i {
                    v -= l[(i, k)] * w[(k, c)];
                }
                w[(i, c)] = v / l[(i, i)];
            }
        }
        w
    };
    let w = fwd(&sm);
    let wt = w.transpose().to_owned();
    let mut c = fwd(&wt);
    for i in 0..np {
        for j in 0..i {
            let a = 0.5 * (c[(i, j)] + c[(j, i)]);
            c[(i, j)] = a;
            c[(j, i)] = a;
        }
    }
    let ev = c.self_adjoint_eigenvalues(Side::Lower).map_err(|_| "The eigenvalues could not be found.".to_string())?;
    let largest = ev.iter().cloned().fold(0.0f64, f64::max);
    let zero = ev.iter().filter(|v| **v < 1e-9 * largest).count();
    let beta = ev.iter().cloned().filter(|v| *v >= 1e-9 * largest).fold(f64::INFINITY, f64::min).sqrt();
    Ok(InfSup { pressures: np, zero_modes: zero, beta, largest })
}
