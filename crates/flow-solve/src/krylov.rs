//! Iterative linear algebra (0.2.9): row-compressed blocks, incomplete LU, and flexible GMRES.
//! All written here from the published methods:
//! - ILU(0), the incomplete factorisation that keeps the matrix's own pattern (Saad 2003,
//!   *Iterative Methods for Sparse Linear Systems*, 2nd ed., Algorithm 10.4, the IKJ form);
//! - flexible GMRES with restarts, right-preconditioned, so the preconditioner may change from one
//!   iteration to the next (Saad 1993, "A flexible inner-outer preconditioned GMRES algorithm";
//!   Saad & Schultz 1986 for GMRES itself), with modified Gram–Schmidt and Givens rotations.
//!
//! From 0.2.10 the products, dot products and both triangular solves of ILU(0) run on every core
//! (`par`): products by rows, ILU(0) in parts of consecutive rows (block Jacobi), dot products
//! in fixed chunks. The answers do not depend on the number of threads.

use crate::par::{axpy, csr_mul, dot, norm};
use crate::sparse::Csc;
use rayon::prelude::*;

/// A sparse matrix compressed by rows, columns sorted within each row. Not necessarily square.
#[derive(Clone, Debug, Default)]
pub struct Csr {
    pub rows: usize,
    pub cols: usize,
    pub ptr: Vec<usize>,
    /// Column of each entry (u32: a quarter less memory traffic than usize, 0.2.10).
    pub col: Vec<u32>,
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
        Csr { rows, cols, ptr, col: entries.iter().map(|e| e.1 as u32).collect(), val: entries.iter().map(|e| e.2).collect() }
    }
    pub fn nnz(&self) -> usize {
        self.col.len()
    }
    /// y = A x (by rows, on every core).
    pub fn mul_into(&self, x: &[f64], y: &mut [f64]) {
        csr_mul(self, x, y, false)
    }
    /// y −= A x.
    pub fn mul_sub(&self, x: &[f64], y: &mut [f64]) {
        csr_mul(self, x, y, true)
    }
    /// The same matrix compressed by columns (as the direct solver takes it).
    pub fn from_csc(a: &Csc) -> Csr {
        let n = a.n;
        let mut ptr = vec![0usize; n + 1];
        for &r in &a.row_idx {
            ptr[r + 1] += 1;
        }
        for i in 0..n {
            ptr[i + 1] += ptr[i];
        }
        let mut next = ptr.clone();
        let mut col = vec![0u32; a.nnz()];
        let mut val = vec![0.0; a.nnz()];
        for c in 0..n {
            for k in a.col_ptr[c]..a.col_ptr[c + 1] {
                let r = a.row_idx[k];
                col[next[r]] = c as u32;
                val[next[r]] = a.val[k];
                next[r] += 1;
            }
        }
        Csr { rows: n, cols: n, ptr, col, val }
    }
    /// y = Aᵀ x.
    pub fn mul_t_into(&self, x: &[f64], y: &mut [f64]) {
        y.iter_mut().for_each(|v| *v = 0.0);
        for i in 0..self.rows {
            let xi = x[i];
            if xi != 0.0 {
                for k in self.ptr[i]..self.ptr[i + 1] {
                    y[self.col[k] as usize] += self.val[k] * xi;
                }
            }
        }
    }
    /// The position of the diagonal entry of each row (usize::MAX when absent).
    fn diagonal(&self) -> Vec<usize> {
        (0..self.rows).map(|i| self.col[self.ptr[i]..self.ptr[i + 1]].binary_search(&(i as u32)).map(|k| self.ptr[i] + k).unwrap_or(usize::MAX)).collect()
    }
}

/// An incomplete LU factorisation with no fill (ILU(0)): L (unit diagonal) and U share the
/// pattern of the matrix. A pivot that comes out zero or tiny is replaced by a small multiple of
/// its row's size, so the factors always exist (they are only a preconditioner).
///
/// From 0.2.10 a large matrix is cut into parts of consecutive rows (`PART_ROWS` each, so the cut
/// depends on the size alone, never on the threads) and each part factorised on its own, the
/// entries that couple it to other parts left out: block-Jacobi ILU(0), every part on its own
/// thread, the same answer on any number of threads. One part is the plain ILU(0).
#[derive(Clone, Debug, Default)]
pub struct Ilu0 {
    lu: Csr,
    diag: Vec<usize>,
    /// Per row, the range of its entries inside its own part.
    lo: Vec<usize>,
    hi: Vec<usize>,
    /// The first row of each part, and the end.
    cut: Vec<usize>,
    /// Pivots that had to be replaced.
    pub replaced: usize,
}

/// Rows per part of the block-Jacobi ILU(0).
pub const PART_ROWS: usize = 8192;

impl Ilu0 {
    /// ILU(0) of the whole matrix.
    pub fn new(a: &Csr) -> Ilu0 {
        Ilu0::in_parts(a, 1)
    }
    /// Block-Jacobi ILU(0) in parts of about `PART_ROWS` rows.
    pub fn parted(a: &Csr) -> Ilu0 {
        Ilu0::in_parts(a, a.rows.div_ceil(PART_ROWS).max(1))
    }
    fn in_parts(a: &Csr, parts: usize) -> Ilu0 {
        assert_eq!(a.rows, a.cols, "ILU needs a square matrix");
        let n = a.rows;
        let mut lu = a.clone();
        let diag = lu.diagonal();
        let cut: Vec<usize> = (0..=parts).map(|p| p * n / parts).collect();
        if diag.contains(&usize::MAX) {
            // A pattern without its diagonal (not one this is used on): the identity keeps it defined.
            let id: Vec<(usize, usize, f64)> = (0..n).map(|i| (i, i, 1.0)).collect();
            let lu = Csr::from_sorted(n, n, &id);
            let diag = lu.diagonal();
            let (lo, hi) = ((0..n).collect(), (1..=n).collect());
            return Ilu0 { lu, diag, lo, hi, cut: vec![0, n], replaced: n };
        }
        let (mut lo, mut hi) = (vec![0usize; n], vec![0usize; n]);
        for p in 0..parts {
            let (r0, r1) = (cut[p], cut[p + 1]);
            for i in r0..r1 {
                let row = &lu.col[lu.ptr[i]..lu.ptr[i + 1]];
                lo[i] = lu.ptr[i] + row.partition_point(|c| (*c as usize) < r0);
                hi[i] = lu.ptr[i] + row.partition_point(|c| (*c as usize) < r1);
            }
        }
        // The parts' values are consecutive in the matrix: each part factorises its own slice.
        let mut slices = vec![];
        let mut rest = &mut lu.val[..];
        for p in 0..parts {
            let len = a.ptr[cut[p + 1]] - a.ptr[cut[p]];
            let (head, tail) = rest.split_at_mut(len);
            slices.push((p, head));
            rest = tail;
        }
        let (ptr, col, diag_r, lo_r, hi_r, cut_r) = (&a.ptr, &a.col, &diag, &lo, &hi, &cut);
        let replaced: usize = slices
            .into_par_iter()
            .map(|(p, val)| {
                let base = ptr[cut_r[p]];
                let mut replaced = 0;
                for i in cut_r[p]..cut_r[p + 1] {
                    let (s, e) = (lo_r[i], hi_r[i]);
                    let size = (s..e).fold(0.0f64, |m, k| m.max(val[k - base].abs()));
                    for k in s..e {
                        let c = col[k] as usize;
                        if c >= i {
                            break;
                        }
                        // l_ic = a_ic / u_cc, then row i −= l_ic × (row c of U), entries that exist.
                        let l = val[k - base] / val[diag_r[c] - base];
                        val[k - base] = l;
                        let mut q = k + 1;
                        for t in diag_r[c] + 1..hi_r[c] {
                            let j = col[t];
                            while q < e && col[q] < j {
                                q += 1;
                            }
                            if q < e && col[q] == j {
                                val[q - base] -= l * val[t - base];
                            }
                        }
                    }
                    let small = 1e-12 * size.max(1e-300);
                    let d = val[diag_r[i] - base];
                    if d.abs() < small || !d.is_finite() {
                        val[diag_r[i] - base] = if d < 0.0 { -small } else { small };
                        replaced += 1;
                    }
                }
                replaced
            })
            .sum();
        let _ = ptr;
        Ilu0 { lu, diag, lo, hi, cut, replaced }
    }
    /// x = (LU)⁻¹ b, in place, each part on its own.
    pub fn apply(&self, x: &mut [f64]) {
        let a = &self.lu;
        let solve = |r0: usize, x: &mut [f64]| {
            let r1 = r0 + x.len();
            for i in r0..r1 {
                let mut s = x[i - r0];
                for k in self.lo[i]..self.diag[i] {
                    s -= a.val[k] * x[a.col[k] as usize - r0];
                }
                x[i - r0] = s;
            }
            for i in (r0..r1).rev() {
                let mut s = x[i - r0];
                for k in self.diag[i] + 1..self.hi[i] {
                    s -= a.val[k] * x[a.col[k] as usize - r0];
                }
                x[i - r0] = s / a.val[self.diag[i]];
            }
        };
        if self.cut.len() <= 2 {
            return solve(0, x);
        }
        let mut slices = vec![];
        let mut rest = &mut x[..];
        for p in 0..self.cut.len() - 1 {
            let (head, tail) = rest.split_at_mut(self.cut[p + 1] - self.cut[p]);
            slices.push((self.cut[p], head));
            rest = tail;
        }
        slices.into_par_iter().for_each(|(r0, x)| solve(r0, x));
    }
    /// The parts it was cut into.
    pub fn parts(&self) -> usize {
        self.cut.len() - 1
    }
}

/// The reverse Cuthill–McKee order of a matrix's graph (Cuthill & McKee 1969; George 1971):
/// `order[new] = old`. Each connected part starts from a pseudo-peripheral row (a few sweeps of
/// breadth-first search from a row of least degree) and visits neighbours by increasing degree.
pub fn rcm(a: &Csr) -> Vec<usize> {
    let n = a.rows;
    let deg: Vec<usize> = (0..n).map(|i| a.ptr[i + 1] - a.ptr[i]).collect();
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut mark = vec![usize::MAX; n];
    // The rows of a breadth-first search from `s` (within unvisited rows), as levels.
    let bfs = |s: usize, mark: &mut Vec<usize>, tag: usize, seen: &[bool]| -> Vec<usize> {
        let mut out = vec![s];
        mark[s] = tag;
        let mut head = 0;
        while head < out.len() {
            let i = out[head];
            head += 1;
            for k in a.ptr[i]..a.ptr[i + 1] {
                let j = a.col[k] as usize;
                if j < n && !seen[j] && mark[j] != tag {
                    mark[j] = tag;
                    out.push(j);
                }
            }
        }
        out
    };
    let mut by_degree: Vec<usize> = (0..n).collect();
    by_degree.sort_by_key(|i| (deg[*i], *i));
    let mut tag = 0;
    let mut nb = vec![];
    for &start in &by_degree {
        if seen[start] {
            continue;
        }
        // A pseudo-peripheral row: the last row reached, of least degree among the last level's.
        let mut root = start;
        for _ in 0..3 {
            tag += 1;
            let reach = bfs(root, &mut mark, tag, &seen);
            let far = *reach.last().expect("the root itself");
            if far == root {
                break;
            }
            root = far;
        }
        // Cuthill–McKee from the root.
        let from = order.len();
        order.push(root);
        seen[root] = true;
        let mut head = from;
        while head < order.len() {
            let i = order[head];
            head += 1;
            nb.clear();
            for k in a.ptr[i]..a.ptr[i + 1] {
                let j = a.col[k] as usize;
                if j < n && !seen[j] {
                    seen[j] = true;
                    nb.push(j);
                }
            }
            nb.sort_by_key(|j| (deg[*j], *j));
            order.extend_from_slice(&nb);
        }
    }
    order.reverse();
    order
}

/// How a Krylov solve ended.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Krylov {
    pub iterations: usize,
    /// ‖b − A x‖ / ‖b‖ at the end (recomputed, not the recurrence's estimate).
    pub relative: f64,
    pub converged: bool,
}

/// Flexible GMRES(m) with restarts for A x = b, right-preconditioned: `a(v, out)` is out = A v,
/// `m(v, out)` is out ≈ A⁻¹ v and may differ between calls. `x` holds the starting guess and
/// comes back with the answer. Stops when ‖b − A x‖ ≤ rtol ‖b‖ or after `max_iter` iterations.
pub fn fgmres(a: &mut dyn FnMut(&[f64], &mut [f64]), m: &mut dyn FnMut(&[f64], &mut [f64]), b: &[f64], x: &mut [f64], restart: usize, rtol: f64, max_iter: usize) -> Krylov {
    gmres_with(a, m, b, x, restart, rtol, max_iter, true)
}

/// GMRES(m) right-preconditioned by a fixed linear `m` (0.2.10): as `fgmres`, but the
/// preconditioned vectors are not kept; the correction of each cycle is M⁻¹ (V y), one more
/// application per cycle for half the memory of the bases (Saad 2003, Algorithm 9.5 against 9.6).
pub fn gmres(a: &mut dyn FnMut(&[f64], &mut [f64]), m: &mut dyn FnMut(&[f64], &mut [f64]), b: &[f64], x: &mut [f64], restart: usize, rtol: f64, max_iter: usize) -> Krylov {
    gmres_with(a, m, b, x, restart, rtol, max_iter, false)
}

/// Elementwise work shared over the threads in pieces of at least this many entries.
const PIECE: usize = 4096;

#[allow(clippy::too_many_arguments)]
fn gmres_with(a: &mut dyn FnMut(&[f64], &mut [f64]), m: &mut dyn FnMut(&[f64], &mut [f64]), b: &[f64], x: &mut [f64], restart: usize, rtol: f64, max_iter: usize, flexible: bool) -> Krylov {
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
    let mut zk = vec![0.0; n];
    let mut v: Vec<Vec<f64>> = Vec::with_capacity(restart + 1);
    let mut z: Vec<Vec<f64>> = Vec::with_capacity(if flexible { restart } else { 0 });
    let mut h = vec![0.0; (restart + 1) * restart];
    let (mut cs, mut sn, mut g) = (vec![0.0; restart], vec![0.0; restart], vec![0.0; restart + 1]);
    let mut total = 0;
    let residual = |a: &mut dyn FnMut(&[f64], &mut [f64]), x: &[f64], r: &mut [f64]| {
        a(x, r);
        r.par_iter_mut().zip(b.par_iter()).with_min_len(PIECE).for_each(|(r, b)| *r = b - *r);
        norm(r)
    };
    let scaled = |u: &[f64], s: f64| -> Vec<f64> { u.par_iter().with_min_len(PIECE).map(|x| x / s).collect() };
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
        v.push(scaled(&r, rn));
        g.iter_mut().for_each(|x| *x = 0.0);
        g[0] = rn;
        let mut k = 0;
        while k < restart && total < max_iter {
            m(&v[k], &mut zk);
            a(&zk, &mut w);
            if flexible {
                z.push(zk.clone());
            }
            // Modified Gram–Schmidt against the basis so far.
            for i in 0..=k {
                let hik = dot(&w, &v[i]);
                h[i * restart + k] = hik;
                axpy(-hik, &v[i], &mut w);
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
            v.push(scaled(&w, hn));
        }
        // x += Z y (flexible) or M⁻¹ V y, with H y = g solved by back substitution.
        let mut y = vec![0.0; k];
        for i in (0..k).rev() {
            let mut s = g[i];
            for j in i + 1..k {
                s -= h[i * restart + j] * y[j];
            }
            y[i] = s / h[i * restart + i];
        }
        let y: Vec<(usize, f64)> = y.into_iter().enumerate().filter(|(_, yj)| yj.is_finite()).collect();
        let basis = if flexible { &z } else { &v };
        // Σ y_j b_j entry by entry, the terms in order j = 0, 1, ….
        let combine = |out: &mut [f64], add: bool| {
            out.par_iter_mut().enumerate().with_min_len(PIECE).for_each(|(i, o)| {
                let mut s = if add { *o } else { 0.0 };
                for &(j, yj) in &y {
                    s += yj * basis[j][i];
                }
                *o = s;
            })
        };
        if flexible {
            combine(x, true);
        } else if !y.is_empty() {
            combine(&mut w, false);
            m(&w, &mut zk);
            axpy(1.0, &zk, x);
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

