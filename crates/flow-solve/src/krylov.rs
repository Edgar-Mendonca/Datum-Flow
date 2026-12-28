//! Iterative linear algebra (0.2.9): row-compressed blocks, incomplete LU, and flexible GMRES.
//! All written here from the published methods:
//! - ILU(0), the incomplete factorisation that keeps the matrix's own pattern (Saad 2003,
//!   *Iterative Methods for Sparse Linear Systems*, 2nd ed., Algorithm 10.4, the IKJ form);
//! - flexible GMRES with restarts, right-preconditioned, so the preconditioner may change from one
//!   iteration to the next (Saad 1993, "A flexible inner-outer preconditioned GMRES algorithm";
//!   Saad & Schultz 1986 for GMRES itself), with modified Gram–Schmidt and Givens rotations.

/// A sparse matrix compressed by rows, columns sorted within each row. Not necessarily square.
#[derive(Clone, Debug, Default)]
pub struct Csr {
    pub rows: usize,
    pub cols: usize,
    pub ptr: Vec<usize>,
    pub col: Vec<usize>,
    pub val: Vec<f64>,
}

impl Csr {
    /// From (row, col, value) entries already in row order with sorted columns.
    pub fn from_sorted(rows: usize, cols: usize, entries: &[(usize, usize, f64)]) -> Csr {
        let mut ptr = vec![0usize; rows + 1];
        for e in entries {
            ptr[e.0 + 1] += 1;
        }
        for i in 0..rows {
            ptr[i + 1] += ptr[i];
        }
        Csr { rows, cols, ptr, col: entries.iter().map(|e| e.1).collect(), val: entries.iter().map(|e| e.2).collect() }
    }
    pub fn nnz(&self) -> usize {
        self.col.len()
    }
    /// y = A x.
    pub fn mul_into(&self, x: &[f64], y: &mut [f64]) {
        for i in 0..self.rows {
            let mut s = 0.0;
            for k in self.ptr[i]..self.ptr[i + 1] {
                s += self.val[k] * x[self.col[k]];
            }
            y[i] = s;
        }
    }
    /// y −= A x.
    pub fn mul_sub(&self, x: &[f64], y: &mut [f64]) {
        for i in 0..self.rows {
            let mut s = 0.0;
            for k in self.ptr[i]..self.ptr[i + 1] {
                s += self.val[k] * x[self.col[k]];
            }
            y[i] -= s;
        }
    }
    /// y = Aᵀ x.
    pub fn mul_t_into(&self, x: &[f64], y: &mut [f64]) {
        y.iter_mut().for_each(|v| *v = 0.0);
        for i in 0..self.rows {
            let xi = x[i];
            if xi != 0.0 {
                for k in self.ptr[i]..self.ptr[i + 1] {
                    y[self.col[k]] += self.val[k] * xi;
                }
            }
        }
    }
    /// The position of the diagonal entry of each row (usize::MAX when absent).
    fn diagonal(&self) -> Vec<usize> {
        (0..self.rows).map(|i| self.col[self.ptr[i]..self.ptr[i + 1]].binary_search(&i).map(|k| self.ptr[i] + k).unwrap_or(usize::MAX)).collect()
    }
}

/// An incomplete LU factorisation with no fill (ILU(0)): L (unit diagonal) and U share the
/// pattern of the matrix. A pivot that comes out zero or tiny is replaced by a small multiple of
/// its row's size, so the factors always exist (they are only a preconditioner).
#[derive(Clone, Debug, Default)]
pub struct Ilu0 {
    lu: Csr,
    diag: Vec<usize>,
    /// Pivots that had to be replaced.
    pub replaced: usize,
}

impl Ilu0 {
    pub fn new(a: &Csr) -> Ilu0 {
        assert_eq!(a.rows, a.cols, "ILU needs a square matrix");
        let n = a.rows;
        let mut lu = a.clone();
        let diag = lu.diagonal();
        if diag.contains(&usize::MAX) {
            // A pattern without its diagonal (not one this is used on): the identity keeps it defined.
            let id: Vec<(usize, usize, f64)> = (0..n).map(|i| (i, i, 1.0)).collect();
            let lu = Csr::from_sorted(n, n, &id);
            let diag = lu.diagonal();
            return Ilu0 { lu, diag, replaced: n };
        }
        let mut replaced = 0;
        // The marker: where column j sits in the current row.
        let mut at = vec![usize::MAX; n];
        for i in 0..n {
            let (s, e) = (lu.ptr[i], lu.ptr[i + 1]);
            for k in s..e {
                at[lu.col[k]] = k;
            }
            let size = lu.val[s..e].iter().fold(0.0f64, |m, v| m.max(v.abs()));
            for k in s..e {
                let c = lu.col[k];
                if c >= i {
                    break;
                }
                // l_ic = a_ic / u_cc, then row i −= l_ic × (row c of U).
                let l = lu.val[k] / lu.val[diag[c]];
                lu.val[k] = l;
                for p in diag[c] + 1..lu.ptr[c + 1] {
                    let j = lu.col[p];
                    let q = at[j];
                    if q != usize::MAX {
                        lu.val[q] -= l * lu.val[p];
                    }
                }
            }
            let small = 1e-12 * size.max(1e-300);
            let d = diag[i];
            if lu.val[d].abs() < small || !lu.val[d].is_finite() {
                lu.val[d] = if lu.val[d] < 0.0 { -small } else { small };
                replaced += 1;
            }
            for k in s..e {
                at[lu.col[k]] = usize::MAX;
            }
        }
        Ilu0 { lu, diag, replaced }
    }
    /// x = (LU)⁻¹ b, in place.
    pub fn apply(&self, x: &mut [f64]) {
        let a = &self.lu;
        for i in 0..a.rows {
            let mut s = x[i];
            for k in a.ptr[i]..self.diag[i] {
                s -= a.val[k] * x[a.col[k]];
            }
            x[i] = s;
        }
        for i in (0..a.rows).rev() {
            let mut s = x[i];
            for k in self.diag[i] + 1..a.ptr[i + 1] {
                s -= a.val[k] * x[a.col[k]];
            }
            x[i] = s / a.val[self.diag[i]];
        }
    }
}

/// How a Krylov solve ended.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Krylov {
    pub iterations: usize,
    /// ‖b − A x‖ / ‖b‖ at the end (recomputed, not the recurrence's estimate).
    pub relative: f64,
    pub converged: bool,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// Flexible GMRES(m) with restarts for A x = b, right-preconditioned: `a(v, out)` is out = A v,
/// `m(v, out)` is out ≈ A⁻¹ v and may differ between calls. `x` holds the starting guess and
/// comes back with the answer. Stops when ‖b − A x‖ ≤ rtol ‖b‖ or after `max_iter` iterations.
pub fn fgmres(a: &mut dyn FnMut(&[f64], &mut [f64]), m: &mut dyn FnMut(&[f64], &mut [f64]), b: &[f64], x: &mut [f64], restart: usize, rtol: f64, max_iter: usize) -> Krylov {
    let n = b.len();
    let bn = norm(b);
    if bn == 0.0 {
        x.iter_mut().for_each(|v| *v = 0.0);
        return Krylov { iterations: 0, relative: 0.0, converged: true };
    }
    let restart = restart.max(1).min(n.max(1));
    let target = rtol * bn;
    let mut r = vec![0.0; n];
    let mut w = vec![0.0; n];
    let mut v: Vec<Vec<f64>> = Vec::with_capacity(restart + 1);
    let mut z: Vec<Vec<f64>> = Vec::with_capacity(restart);
    let mut h = vec![0.0; (restart + 1) * restart];
    let (mut cs, mut sn, mut g) = (vec![0.0; restart], vec![0.0; restart], vec![0.0; restart + 1]);
    let mut total = 0;
    let residual = |a: &mut dyn FnMut(&[f64], &mut [f64]), x: &[f64], r: &mut [f64]| {
        a(x, r);
        for i in 0..n {
            r[i] = b[i] - r[i];
        }
        norm(r)
    };
    let mut rn = residual(a, x, &mut r);
    loop {
        if rn <= target {
            return Krylov { iterations: total, relative: rn / bn, converged: true };
        }
        if total >= max_iter || !rn.is_finite() {
            return Krylov { iterations: total, relative: rn / bn, converged: false };
        }
        v.clear();
        z.clear();
        v.push(r.iter().map(|x| x / rn).collect());
        g.iter_mut().for_each(|x| *x = 0.0);
        g[0] = rn;
        let mut k = 0;
        while k < restart && total < max_iter {
            let mut zk = vec![0.0; n];
            m(&v[k], &mut zk);
            a(&zk, &mut w);
            z.push(zk);
            // Modified Gram–Schmidt against the basis so far.
            for i in 0..=k {
                let hik = dot(&w, &v[i]);
                h[i * restart + k] = hik;
                for (wj, vj) in w.iter_mut().zip(&v[i]) {
                    *wj -= hik * vj;
                }
            }
            let hn = norm(&w);
            h[(k + 1) * restart + k] = hn;
            // The rotations so far, then a new one to zero the subdiagonal.
            for i in 0..k {
                let (p, q) = (h[i * restart + k], h[(i + 1) * restart + k]);
                h[i * restart + k] = cs[i] * p + sn[i] * q;
                h[(i + 1) * restart + k] = -sn[i] * p + cs[i] * q;
            }
            let (p, q) = (h[k * restart + k], h[(k + 1) * restart + k]);
            let den = p.hypot(q);
            if den == 0.0 || !den.is_finite() {
                break;
            }
            cs[k] = p / den;
            sn[k] = q / den;
            h[k * restart + k] = den;
            h[(k + 1) * restart + k] = 0.0;
            g[k + 1] = -sn[k] * g[k];
            g[k] *= cs[k];
            total += 1;
            k += 1;
            let est = g[k].abs();
            if hn == 0.0 || est <= target {
                break;
            }
            v.push(w.iter().map(|x| x / hn).collect());
        }
        // x += Z y, with H y = g solved by back substitution.
        let mut y = vec![0.0; k];
        for i in (0..k).rev() {
            let mut s = g[i];
            for j in i + 1..k {
                s -= h[i * restart + j] * y[j];
            }
            y[i] = s / h[i * restart + i];
        }
        for (j, yj) in y.iter().enumerate() {
            if yj.is_finite() {
                for (xi, zi) in x.iter_mut().zip(&z[j]) {
                    *xi += yj * zi;
                }
            }
        }
        let before = rn;
        rn = residual(a, x, &mut r);
        // A cycle that made no progress at all will not make any on the next.
        let progressed = rn < before * (1.0 - 1e-12);
        if k == 0 || (!progressed && rn > target) {
            return Krylov { iterations: total, relative: rn / bn, converged: rn <= target };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csr(n: usize, f: impl Fn(usize, usize) -> f64) -> Csr {
        let mut e = vec![];
        for i in 0..n {
            for j in 0..n {
                let v = f(i, j);
                if v != 0.0 {
                    e.push((i, j, v));
                }
            }
        }
        Csr::from_sorted(n, n, &e)
    }

    #[test]
    fn ilu0_is_exact_on_tridiagonal_and_triangular_matrices() {
        // No fill appears in the LU of a tridiagonal or a triangular matrix, so ILU(0) is the LU.
        let tri = csr(30, |i, j| if i == j { 2.5 + i as f64 * 0.01 } else if i.abs_diff(j) == 1 { -1.0 + 0.1 * (i as f64 - j as f64) } else { 0.0 });
        let low = csr(20, |i, j| if i == j { 1.0 + j as f64 } else if j < i && (i + j) % 3 == 0 { 0.5 } else { 0.0 });
        for a in [tri, low] {
            let want: Vec<f64> = (0..a.rows).map(|i| (i as f64 * 0.37).sin() + 0.2).collect();
            let mut b = vec![0.0; a.rows];
            a.mul_into(&want, &mut b);
            let f = Ilu0::new(&a);
            f.apply(&mut b);
            let err = b.iter().zip(&want).fold(0.0f64, |m, (p, q)| m.max((p - q).abs()));
            assert!(err < 1e-13 && f.replaced == 0, "{err:e}");
        }
    }

    #[test]
    fn gmres_solves_small_known_systems() {
        // A nonsymmetric convection–diffusion matrix (1D, upwinded), the identity as preconditioner:
        // full GMRES (no restart) converges in at most n steps.
        let n = 40;
        let a = csr(n, |i, j| if i == j { 2.0 + 0.3 } else if j + 1 == i { -1.0 - 0.3 } else if j == i + 1 { -1.0 } else { 0.0 });
        let want: Vec<f64> = (0..n).map(|i| 1.0 + (i % 7) as f64).collect();
        let mut b = vec![0.0; n];
        a.mul_into(&want, &mut b);
        let mut x = vec![0.0; n];
        let k = fgmres(&mut |v, o| a.mul_into(v, o), &mut |v, o| o.copy_from_slice(v), &b, &mut x, n, 1e-12, 1000);
        assert!(k.converged && k.iterations <= n, "{k:?}");
        assert!(x.iter().zip(&want).all(|(p, q)| (p - q).abs() < 1e-9), "{x:?}");
        // Restarted, with ILU(0): far fewer iterations (it is exact here) and the same answer.
        let f = Ilu0::new(&a);
        let mut x = vec![0.0; n];
        let k = fgmres(&mut |v, o| a.mul_into(v, o), &mut |v, o| { o.copy_from_slice(v); f.apply(o) }, &b, &mut x, 5, 1e-12, 1000);
        assert!(k.converged && k.iterations <= 2, "{k:?}");
        assert!(x.iter().zip(&want).all(|(p, q)| (p - q).abs() < 1e-9));
        // A 2D Laplacian (5-point, 12 × 12) with restarts of 10: ILU(0) needs fewer iterations
        // than none, and both reach the answer.
        let m = 12;
        let lap = csr(m * m, |i, j| {
            let (a, b) = ((i / m, i % m), (j / m, j % m));
            if i == j { 4.0 } else if (a.0 == b.0 && a.1.abs_diff(b.1) == 1) || (a.1 == b.1 && a.0.abs_diff(b.0) == 1) { -1.0 } else { 0.0 }
        });
        let want: Vec<f64> = (0..m * m).map(|i| ((i * 31 % 17) as f64) / 17.0).collect();
        let mut b = vec![0.0; m * m];
        lap.mul_into(&want, &mut b);
        let f = Ilu0::new(&lap);
        let mut its = [0; 2];
        for (t, pre) in [false, true].into_iter().enumerate() {
            let mut x = vec![0.0; m * m];
            let k = fgmres(&mut |v, o| lap.mul_into(v, o), &mut |v, o| { o.copy_from_slice(v); if pre { f.apply(o) } }, &b, &mut x, 10, 1e-10, 2000);
            assert!(k.converged && k.relative <= 1e-10, "{k:?}");
            assert!(x.iter().zip(&want).all(|(p, q)| (p - q).abs() < 1e-8));
            its[t] = k.iterations;
        }
        assert!(its[1] * 2 < its[0], "{its:?}");
        // A zero right-hand side gives zero at once.
        let mut x = vec![1.0; n];
        let k = fgmres(&mut |v, o| a.mul_into(v, o), &mut |v, o| o.copy_from_slice(v), &vec![0.0; n], &mut x, 5, 1e-10, 10);
        assert!(k.converged && k.iterations == 0 && x.iter().all(|v| *v == 0.0));
    }
}
