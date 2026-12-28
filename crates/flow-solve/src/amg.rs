//! Algebraic multigrid by smoothed aggregation (0.2.9), the approximate inverse of the velocity
//! and temperature blocks in the iterative solver's preconditioner. Written from Vaněk, Mandel &
//! Brezina (1996), "Algebraic multigrid by smoothed aggregation for second and fourth order
//! elliptic problems", Computing 56:
//! - strength of connection |a_ij| ≥ θ √|a_ii a_jj| (θ = 0.08, symmetrised for convection);
//! - aggregates grown greedily round a root and its strong neighbours, the rest joined to a
//!   neighbouring aggregate;
//! - the tentative prolongator is piecewise constant on the aggregates (the near null space of a
//!   diffusion operator), smoothed by one damped Jacobi step P = (I − ω D⁻¹A) P₀, ω = 4 / (3 ρ),
//!   ρ the spectral radius of D⁻¹A estimated by power iteration;
//! - Galerkin coarse matrices A_c = Pᵀ A P down to a few thousand unknowns, solved there by the
//!   sparse direct LU;
//! - V-cycles smoothed by ILU(0) of each level (one application before the coarse correction and
//!   one after), applied `CYCLES` times as a fixed linear operator. From 0.2.10 the ILU(0) of a
//!   large level is block Jacobi, in parts of consecutive rows, one part per task (`krylov::Ilu0`),
//!   and the products run on every core; the answer does not depend on the number of threads.
//!
//! The matrices here (convection–diffusion with inertia, from Picard or Newton) are not symmetric
//! and the quadratic elements' matrices are not M-matrices, so strength uses |a_ij|. Pᵀ as the
//! restriction is the plain choice. Measured on the cylinder in a channel (2D-1), Gauss–Seidel
//! smoothing left the cycle divergent on the graded mesh; ILU(0) smoothing made it converge, and
//! two cycles per application kept GMRES's iterations nearly flat as the cavity's mesh was halved.
//! It is a preconditioner only: GMRES makes the answer exact.

use crate::krylov::{Csr, Ilu0};
use crate::sparse::{Csc, SparseLu};
use rayon::prelude::*;

/// Unknowns at or below which the coarsest level is solved directly.
const COARSEST: usize = 2000;
const THETA: f64 = 0.08;
/// V-cycles per application.
pub const CYCLES: usize = 2;

struct Level {
    a: Csr,
    /// To the next coarser level, and back.
    p: Csr,
    r: Csr,
    /// ILU(0) of this level: the smoother.
    ilu: Ilu0,
}

/// A smoothed-aggregation hierarchy for one matrix.
pub struct Amg {
    levels: Vec<Level>,
    coarse: SparseLu,
    coarse_n: usize,
    /// Nonzeros on every level over those on the finest: the operator complexity.
    pub complexity: f64,
}

/// Gustavson's row-by-row product A B, rows shared over the threads in fixed blocks.
pub fn spgemm(a: &Csr, b: &Csr) -> Csr {
    const BLOCK: usize = 1024;
    let blocks: Vec<(Vec<usize>, Vec<u32>, Vec<f64>)> = (0..a.rows.div_ceil(BLOCK))
        .into_par_iter()
        .map_init(
            || (vec![0.0; b.cols], vec![usize::MAX; b.cols], vec![]),
            |(acc, seen, list), blk| {
            let (r0, r1) = (blk * BLOCK, ((blk + 1) * BLOCK).min(a.rows));
            let (mut len, mut col, mut val) = (Vec::with_capacity(r1 - r0), vec![], vec![]);
            for i in r0..r1 {
                list.clear();
                for k in a.ptr[i]..a.ptr[i + 1] {
                    let (j, aij) = (a.col[k] as usize, a.val[k]);
                    for q in b.ptr[j]..b.ptr[j + 1] {
                        let c = b.col[q] as usize;
                        if seen[c] != i {
                            seen[c] = i;
                            acc[c] = 0.0;
                            list.push(c);
                        }
                        acc[c] += aij * b.val[q];
                    }
                }
                list.sort_unstable();
                for &c in list.iter() {
                    col.push(c as u32);
                    val.push(acc[c]);
                }
                len.push(list.len());
            }
            (len, col, val)
        })
        .collect();
    let nnz = blocks.iter().map(|b| b.1.len()).sum();
    let mut ptr = Vec::with_capacity(a.rows + 1);
    let (mut col, mut val) = (Vec::with_capacity(nnz), Vec::with_capacity(nnz));
    ptr.push(0);
    for (len, c, v) in blocks {
        for l in len {
            ptr.push(ptr.last().unwrap() + l);
        }
        col.extend(c);
        val.extend(v);
    }
    Csr { rows: a.rows, cols: b.cols, ptr, col, val }
}

/// Aᵀ.
pub fn transpose(a: &Csr) -> Csr {
    let mut cnt = vec![0usize; a.cols + 1];
    for &c in &a.col {
        cnt[c as usize + 1] += 1;
    }
    for i in 0..a.cols {
        cnt[i + 1] += cnt[i];
    }
    let mut next = cnt.clone();
    let mut col = vec![0; a.nnz()];
    let mut val = vec![0.0; a.nnz()];
    for i in 0..a.rows {
        for k in a.ptr[i]..a.ptr[i + 1] {
            let c = a.col[k] as usize;
            col[next[c]] = i as u32;
            val[next[c]] = a.val[k];
            next[c] += 1;
        }
    }
    Csr { rows: a.cols, cols: a.rows, ptr: cnt, col, val }
}

fn diagonal(a: &Csr) -> Vec<usize> {
    (0..a.rows).map(|i| a.col[a.ptr[i]..a.ptr[i + 1]].binary_search(&(i as u32)).map(|k| a.ptr[i] + k).unwrap_or(usize::MAX)).collect()
}

/// The aggregate of each unknown, and how many aggregates.
fn aggregate(a: &Csr, diag: &[usize], theta: f64) -> (Vec<usize>, usize) {
    let n = a.rows;
    let d: Vec<f64> = (0..n).map(|i| if diag[i] == usize::MAX { 0.0 } else { a.val[diag[i]].abs() }).collect();
    // Strong neighbours (symmetrised: j is strong for i if either entry is large).
    let at = transpose(a);
    let mut strong: Vec<Vec<usize>> = vec![vec![]; n];
    for i in 0..n {
        for (m, k0, k1) in [(a, a.ptr[i], a.ptr[i + 1]), (&at, at.ptr[i], at.ptr[i + 1])] {
            for k in k0..k1 {
                let j = m.col[k] as usize;
                if j != i && m.val[k].abs() >= theta * (d[i] * d[j]).sqrt() {
                    strong[i].push(j);
                }
            }
        }
        strong[i].sort_unstable();
        strong[i].dedup();
    }
    let none = usize::MAX;
    let mut agg = vec![none; n];
    let mut count = 0;
    // Pass 1: a root whose strong neighbours are all free takes them all.
    for i in 0..n {
        if agg[i] != none || strong[i].is_empty() || strong[i].iter().any(|j| agg[*j] != none) {
            continue;
        }
        agg[i] = count;
        for &j in &strong[i] {
            agg[j] = count;
        }
        count += 1;
    }
    // Pass 2: the rest join the aggregate of a strong neighbour (the strongest).
    let first: Vec<usize> = agg.clone();
    for i in 0..n {
        if agg[i] != none {
            continue;
        }
        let mut best = (0.0, none);
        for k in a.ptr[i]..a.ptr[i + 1] {
            let j = a.col[k] as usize;
            if j != i && first[j] != none && strong[i].binary_search(&j).is_ok() && a.val[k].abs() > best.0 {
                best = (a.val[k].abs(), first[j]);
            }
        }
        agg[i] = best.1;
    }
    // Pass 3: whatever is left (no strong neighbour in an aggregate) forms its own.
    for i in 0..n {
        if agg[i] == none {
            agg[i] = count;
            for &j in &strong[i] {
                if agg[j] == none {
                    agg[j] = count;
                }
            }
            count += 1;
        }
    }
    (agg, count)
}

/// ρ(D⁻¹A) by power iteration.
fn spectral_radius(a: &Csr, diag: &[usize]) -> f64 {
    let n = a.rows;
    let mut x: Vec<f64> = (0..n).map(|i| 1.0 + ((i * 7919) % 13) as f64 / 13.0).collect();
    let mut y = vec![0.0; n];
    let mut rho = 1.0;
    for _ in 0..12 {
        a.mul_into(&x, &mut y);
        for i in 0..n {
            let d = if diag[i] == usize::MAX { 1.0 } else { a.val[diag[i]] };
            y[i] /= if d != 0.0 { d } else { 1.0 };
        }
        let ny = y.iter().map(|v| v * v).sum::<f64>().sqrt();
        let nx = x.iter().map(|v| v * v).sum::<f64>().sqrt();
        if ny == 0.0 || !ny.is_finite() {
            break;
        }
        rho = ny / nx;
        for i in 0..n {
            x[i] = y[i] / ny;
        }
    }
    rho.max(1e-12)
}

/// x += e, on every core.
fn add(x: &mut [f64], e: &[f64]) {
    x.par_iter_mut().zip(e.par_iter()).with_min_len(4096).for_each(|(x, e)| *x += e);
}

fn to_csc(a: &Csr) -> Csc {
    let t = transpose(a);
    let cols: Vec<Vec<usize>> = (0..t.rows).map(|i| t.col[t.ptr[i]..t.ptr[i + 1]].iter().map(|c| *c as usize).collect()).collect();
    let mut c = Csc::from_columns(cols);
    c.val = t.val;
    c
}

impl Amg {
    pub fn new(a: &Csr) -> Result<Amg, String> {
        let mut levels = vec![];
        let mut cur = a.clone();
        let nnz0 = a.nnz().max(1) as f64;
        let mut total = a.nnz() as f64;
        while cur.rows > COARSEST && levels.len() < 25 {
            let diag = diagonal(&cur);
            if diag.contains(&usize::MAX) {
                break;
            }
            let (mut agg, mut na) = aggregate(&cur, &diag, THETA);
            // 0.2.12: the 27-node bricks' diffusion matrix has many couplings below the threshold
            // (64 125 rows of the 3D duct made 31 212 aggregates, and a coarse level seven times
            // denser than the fine one): when fewer than four rows join each aggregate, try again
            // with a threshold an eighth as high. Plane meshes coarsen far faster and never do.
            if 4 * na > cur.rows {
                (agg, na) = aggregate(&cur, &diag, THETA / 8.0);
            }
            // Coarsening has stalled: stop here and solve this level directly.
            if na as f64 > 0.8 * cur.rows as f64 {
                break;
            }
            let mut size = vec![0usize; na];
            for &g in &agg {
                size[g] += 1;
            }
            let p0 = Csr::from_sorted(cur.rows, na, &(0..cur.rows).map(|i| (i, agg[i], 1.0 / (size[agg[i]] as f64).sqrt())).collect::<Vec<_>>());
            // P = (I − ω D⁻¹ A) P₀.
            let omega = 4.0 / (3.0 * spectral_radius(&cur, &diag));
            let mut sa = cur.clone();
            for i in 0..sa.rows {
                let d = cur.val[diag[i]];
                for k in sa.ptr[i]..sa.ptr[i + 1] {
                    sa.val[k] = -omega * sa.val[k] / d + if sa.col[k] as usize == i { 1.0 } else { 0.0 };
                }
            }
            let p = spgemm(&sa, &p0);
            let r = transpose(&p);
            let coarse = spgemm(&r, &spgemm(&cur, &p));
            total += coarse.nnz() as f64;
            let ilu = Ilu0::parted(&cur);
            levels.push(Level { a: std::mem::replace(&mut cur, coarse), p, r, ilu });
        }
        let mut lu = SparseLu::default();
        lu.factor(&to_csc(&cur))?;
        Ok(Amg { coarse_n: cur.rows, levels, coarse: lu, complexity: total / nnz0 })
    }
    pub fn depth(&self) -> usize {
        self.levels.len() + 1
    }

    /// x ≈ A⁻¹ b by `CYCLES` V-cycles from zero.
    pub fn apply(&self, b: &[f64]) -> Vec<f64> {
        let mut x = self.cycle(0, b);
        if let Some(a) = self.levels.first().map(|l| &l.a) {
            let mut r = vec![0.0; b.len()];
            for _ in 1..CYCLES {
                r.copy_from_slice(b);
                a.mul_sub(&x, &mut r);
                let e = self.cycle(0, &r);
                add(&mut x, &e);
            }
        }
        x
    }

    fn cycle(&self, l: usize, b: &[f64]) -> Vec<f64> {
        if l == self.levels.len() {
            debug_assert_eq!(b.len(), self.coarse_n);
            return self.coarse.with_factors(b).unwrap_or_else(|| vec![0.0; b.len()]);
        }
        let lv = &self.levels[l];
        let a = &lv.a;
        let n = a.rows;
        let f = &lv.ilu;
        let mut x = b.to_vec();
        f.apply(&mut x);
        let mut r = b.to_vec();
        a.mul_sub(&x, &mut r);
        let mut rc = vec![0.0; lv.r.rows];
        lv.r.mul_into(&r, &mut rc);
        let ec = self.cycle(l + 1, &rc);
        let mut e = vec![0.0; n];
        lv.p.mul_into(&ec, &mut e);
        add(&mut x, &e);
        r.copy_from_slice(b);
        a.mul_sub(&x, &mut r);
        f.apply(&mut r);
        add(&mut x, &r);
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::krylov::fgmres;

    /// The 5-point Laplacian on an m × m grid.
    fn laplacian(m: usize) -> Csr {
        let mut e = vec![];
        for i in 0..m * m {
            let (r, c) = (i / m, i % m);
            for (dr, dc, v) in [(-1i64, 0i64, -1.0), (0, -1, -1.0), (0, 0, 4.0), (0, 1, -1.0), (1, 0, -1.0)] {
                let (rr, cc) = (r as i64 + dr, c as i64 + dc);
                if rr >= 0 && cc >= 0 && rr < m as i64 && cc < m as i64 {
                    e.push((i, rr as usize * m + cc as usize, v));
                }
            }
        }
        Csr::from_sorted(m * m, m * m, &e)
    }

    #[test]
    fn products_and_transposes_are_right() {
        let a = Csr::from_sorted(2, 3, &[(0, 0, 1.0), (0, 2, 2.0), (1, 1, 3.0)]);
        let t = transpose(&a);
        assert_eq!((t.rows, t.cols, t.col.clone(), t.val.clone()), (3, 2, vec![0, 1, 0], vec![1.0, 3.0, 2.0]));
        let p = spgemm(&a, &t);
        assert_eq!((p.col.clone(), p.val.clone()), (vec![0, 1], vec![5.0, 9.0]));
    }

    #[test]
    fn multigrid_iterations_stay_flat_as_the_grid_is_refined() {
        // The Laplacian on 64², 128² and 256² grids: GMRES with one V-cycle converges in about
        // the same number of iterations on each.
        let mut its = vec![];
        for m in [64, 128, 256] {
            let a = laplacian(m);
            let amg = Amg::new(&a).unwrap();
            assert!(amg.depth() >= 2 && amg.complexity < 2.0, "{} levels, complexity {}", amg.depth(), amg.complexity);
            let want: Vec<f64> = (0..m * m).map(|i| ((i * 31 % 17) as f64) / 17.0).collect();
            let mut b = vec![0.0; m * m];
            a.mul_into(&want, &mut b);
            let mut x = vec![0.0; m * m];
            let k = fgmres(&mut |v, o| a.mul_into(v, o), &mut |v, o| o.copy_from_slice(&amg.apply(v)), &b, &mut x, 30, 1e-10, 500);
            assert!(k.converged, "{k:?}");
            assert!(x.iter().zip(&want).all(|(p, q)| (p - q).abs() < 1e-6));
            its.push(k.iterations);
        }
        assert!(its[2] <= its[0] + 8 && its[2] < 40, "{its:?}");
    }
}
