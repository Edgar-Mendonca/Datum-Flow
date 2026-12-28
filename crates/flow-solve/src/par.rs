//! Work on every core (0.2.10): the assembly plan, and the deterministic parallel kernels of the
//! iterative solver.
//!
//! **Assembly by owners.** The elements are put in a space-filling (Morton) order of their centres
//! and cut into parts. Every node belongs to the first part that holds one of its elements, and
//! with it every unknown on the node and its column of the Jacobian. A part then assembles, in the
//! original element order, every element that touches what it owns, and adds only to its own
//! residual entries and columns. So each entry is summed by one thread in exactly the serial
//! order: the residual and the Jacobian come out the same to the last bit for any number of
//! threads, and equal to the serial assembly. The price is the elements on the edges of the parts,
//! assembled by each part they touch (a few per cent with parts of about 1 500 elements).
//!
//! The plan also keeps where each element's entries sit in the Jacobian (the element-to-entry
//! map, an offset within the column, two bytes per entry), so no search is needed when adding;
//! without tied unknowns only, since a tie spreads an entry over several.
//!
//! **Kernels.** Products with a row-compressed matrix run by rows; dot products sum fixed chunks of
//! 4 096 terms and then the chunks in order. Neither depends on the number of threads.
//!
//! Each part writes only what it owns, so the parts share the output through raw pointers
//! (`Out`); that ownership is the whole of the safety argument.

use crate::assemble::{element, Ctx, Dofs, Free};
use crate::krylov::Csr;
use crate::sparse::Csc;
use flow_mesh::Mesh;
use rayon::prelude::*;

/// Elements per part, about.
const PART: usize = 1500;
/// Terms per chunk of a dot product.
const CHUNK: usize = 4096;
/// Rows per task of a matrix product.
const ROWS: usize = 2048;

/// How many threads to use: `threads`, or every core when 0.
pub fn threads_for(threads: u32) -> usize {
    if threads > 0 { threads as usize } else { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) }
}

/// Run `f` on a pool of `threads` threads (0 = every core, the shared pool), faer's
/// factorisations included.
pub fn with_threads<R>(threads: u32, f: impl FnOnce() -> R) -> R {
    let n = threads_for(threads);
    if threads == 0 || n == rayon::current_num_threads() {
        return f();
    }
    match rayon::ThreadPoolBuilder::new().num_threads(n).build() {
        Ok(pool) => {
            let job = Alone(f);
            pool.install(move || {
                // The whole wrapper moves in (not just its field).
                let job = job;
                Alone((job.0)())
            })
            .0
        }
        Err(_) => f(),
    }
}

/// A job, or its result, carried to a pool thread and back while the calling thread waits in
/// `ThreadPool::install`: whatever it holds is used by one thread at a time. (The solver's
/// callbacks hold the caller's cells and references; they are not used anywhere else meanwhile.)
struct Alone<T>(T);
// SAFETY: see above: `install` blocks the calling thread until the job is done, so the job's
// contents are never used by two threads at once. The callbacks use no thread-local state.
unsafe impl<T> Send for Alone<T> {}

/// A raw pointer that the parts of the assembly share; each writes only the entries it owns.
#[derive(Clone, Copy)]
struct Out(*mut f64);
unsafe impl Send for Out {}
unsafe impl Sync for Out {}
impl Out {
    /// # Safety
    /// `i` is in bounds and owned by the calling task alone.
    #[inline]
    unsafe fn add(self, i: usize, v: f64) {
        *self.0.add(i) += v;
    }
}

/// How the assembly is shared out over a mesh and its free unknowns.
pub struct Plan {
    /// The elements each part assembles, in ascending (serial) order.
    parts: Vec<Vec<u32>>,
    /// The part that owns each unknown (its residual entry).
    dof_owner: Vec<u32>,
    /// The part that owns each column of the Jacobian.
    col_owner: Vec<u32>,
    /// Per element, `nl × nl` offsets of entry (a, b) within the column of b (u16::MAX: none);
    /// empty when the system has ties or a column is too long.
    offsets: Vec<u16>,
    nl: usize,
    /// What the plan was made for.
    elems: usize,
    dofs: Dofs,
    n: usize,
    nnz: usize,
}

impl Plan {
    /// The plan for this mesh, its free unknowns and the Jacobian's pattern `jac`, with parts
    /// sized for the current thread pool (one part when it has one thread).
    pub fn new(mesh: &Mesh, d: Dofs, f: &Free, jac: &Csc) -> Plan {
        let ne = mesh.tris.len();
        let threads = rayon::current_num_threads();
        let np = if threads <= 1 { 1 } else { (ne / PART).clamp(1, 64 * threads) };
        // Elements in Morton order of their centres.
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &mesh.nodes {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let span = [(hi[0] - lo[0]).max(1e-300), (hi[1] - lo[1]).max(1e-300)];
        let mut order: Vec<(u64, u32)> = mesh
            .tris
            .iter()
            .enumerate()
            .map(|(e, t)| {
                let c = |k: usize| (0..3).map(|i| mesh.nodes[t[i] as usize][k]).sum::<f64>() / 3.0;
                let q = |k: usize| (((c(k) - lo[k]) / span[k]).clamp(0.0, 1.0) * 65535.0) as u32;
                (morton(q(0), q(1)), e as u32)
            })
            .collect();
        order.sort_unstable();
        // Nodes to the first part that holds them.
        let none = u32::MAX;
        let mut node_owner = vec![none; mesh.nodes.len()];
        for (k, (_, e)) in order.iter().enumerate() {
            let part = (k * np / ne.max(1)) as u32;
            for &n in &mesh.tris[*e as usize] {
                if node_owner[n as usize] == none {
                    node_owner[n as usize] = part;
                }
            }
        }
        let mut dof_owner = vec![0u32; d.n()];
        for (n, &o) in node_owner.iter().enumerate() {
            let o = if o == none { 0 } else { o };
            dof_owner[d.u(n, 0)] = o;
            dof_owner[d.u(n, 1)] = o;
            if n < d.nv { dof_owner[d.p(n)] = o; }
            if d.heat { dof_owner[d.t(n)] = o; }
        }
        let mut col_owner = vec![0u32; f.n];
        for (dof, &m) in f.map.iter().enumerate() {
            if m != usize::MAX {
                col_owner[m] = dof_owner[dof];
            }
        }
        // Each element to every part that owns one of its unknowns or of the columns they go to.
        let tied = !f.deps.is_empty();
        let mut parts: Vec<Vec<u32>> = vec![vec![]; np];
        let mut mine: Vec<u32> = Vec::with_capacity(16);
        for (e, tri) in mesh.tris.iter().enumerate() {
            mine.clear();
            for &n in tri {
                mine.push(node_owner[n as usize].min(np as u32 - 1));
                if tied {
                    for dof in local_dofs(d, n as usize) {
                        let (sp, k) = f.spread(dof);
                        mine.extend(sp[..k].iter().map(|(c, _)| col_owner[*c]));
                    }
                }
            }
            mine.sort_unstable();
            mine.dedup();
            for &p in &mine {
                parts[p as usize].push(e as u32);
            }
        }
        let nl = if d.heat { 21 } else { 15 };
        let longest = (0..jac.n).map(|c| jac.col_ptr[c + 1] - jac.col_ptr[c]).max().unwrap_or(0);
        let mut offsets = vec![];
        if !tied && longest < u16::MAX as usize {
            offsets = vec![u16::MAX; ne * nl * nl];
            offsets.par_chunks_mut(nl * nl).enumerate().for_each(|(e, off)| {
                let idx = element_dofs(mesh, d, e);
                for b in 0..nl {
                    let col = f.map[idx[b]];
                    if col == usize::MAX { continue; }
                    let (s, t) = (jac.col_ptr[col], jac.col_ptr[col + 1]);
                    for a in 0..nl {
                        let row = f.map[idx[a]];
                        if row == usize::MAX { continue; }
                        if let Ok(k) = jac.row_idx[s..t].binary_search(&row) {
                            off[a * nl + b] = k as u16;
                        }
                    }
                }
            });
        }
        Plan { parts, dof_owner, col_owner, offsets, nl, elems: ne, dofs: d, n: jac.n, nnz: jac.nnz() }
    }

    /// Whether the plan was made for this mesh and Jacobian.
    pub(crate) fn fits(&self, mesh: &Mesh, d: Dofs, jac: Option<&Csc>) -> bool {
        self.elems == mesh.tris.len() && self.dofs == d && jac.map(|j| j.n == self.n && j.nnz() == self.nnz).unwrap_or(true)
    }

    /// Parts, and element assemblies over all parts against the elements (≥ 1: the shared edges).
    pub fn sharing(&self) -> (usize, f64) {
        let done: usize = self.parts.iter().map(|p| p.len()).sum();
        (self.parts.len(), done as f64 / self.elems.max(1) as f64)
    }

    /// Bytes the plan keeps.
    pub fn bytes(&self) -> usize {
        self.parts.iter().map(|p| p.len() * 4).sum::<usize>() + 4 * (self.dof_owner.len() + self.col_owner.len()) + 2 * self.offsets.len()
    }

    /// The element loop of `assemble_with`: residual into `r` (zeroed by the caller), and the
    /// Jacobian when given.
    pub(crate) fn run(&self, c: &Ctx, r: &mut [f64], jac: Option<(&mut Csc, &Free)>) {
        let rp = Out(r.as_mut_ptr());
        let nl = self.nl;
        match jac {
            None => self.parts.par_iter().enumerate().for_each(|(p, elems)| {
                let (mut ke, mut re, mut idx) = ([0.0f64; 441], [0.0f64; 21], [0usize; 21]);
                for &e in elems {
                    if let Some((lo, hi)) = element(c, e as usize, &mut ke, &mut re, &mut idx) {
                        for a in lo..hi {
                            // SAFETY: residual entry idx[a] is owned by part p alone.
                            if self.dof_owner[idx[a]] == p as u32 { unsafe { rp.add(idx[a], re[a]) } }
                        }
                    }
                }
            }),
            Some((j, f)) => {
                j.val.par_chunks_mut(1 << 16).for_each(|v| v.fill(0.0));
                let Csc { col_ptr, row_idx, val, .. } = j;
                let (col_ptr, row_idx) = (&*col_ptr, &*row_idx);
                let vp = Out(val.as_mut_ptr());
                let fast = !self.offsets.is_empty();
                self.parts.par_iter().enumerate().for_each(|(p, elems)| {
                    let p = p as u32;
                    let (mut ke, mut re, mut idx) = ([0.0f64; 441], [0.0f64; 21], [0usize; 21]);
                    for &e in elems {
                        let Some((lo, hi)) = element(c, e as usize, &mut ke, &mut re, &mut idx) else { continue };
                        for a in lo..hi {
                            // SAFETY: as above.
                            if self.dof_owner[idx[a]] == p { unsafe { rp.add(idx[a], re[a]) } }
                        }
                        if fast {
                            // Without ties every entry of the element is its own: the order of
                            // the loops does not change any sum.
                            let off = &self.offsets[e as usize * nl * nl..(e as usize + 1) * nl * nl];
                            for b in lo..hi {
                                let col = f.map[idx[b]];
                                if col == usize::MAX || self.col_owner[col] != p { continue; }
                                let base = col_ptr[col];
                                for a in lo..hi {
                                    let v = ke[a * 21 + b];
                                    let o = off[a * nl + b];
                                    if v == 0.0 || o == u16::MAX { continue; }
                                    // SAFETY: the entry is in column col, owned by part p alone.
                                    unsafe { vp.add(base + o as usize, v) }
                                }
                            }
                        } else {
                            // With ties, the serial order of `assemble::scatter`, owned columns only.
                            for a in lo..hi {
                                let (ra, na) = f.spread(idx[a]);
                                if na == 0 { continue; }
                                for b in lo..hi {
                                    let v = ke[a * 21 + b];
                                    if v == 0.0 { continue; }
                                    let (cb, nb) = f.spread(idx[b]);
                                    for &(row, wa) in &ra[..na] {
                                        for &(col, wb) in &cb[..nb] {
                                            if self.col_owner[col] != p { continue; }
                                            let (s, t) = (col_ptr[col], col_ptr[col + 1]);
                                            if let Ok(k) = row_idx[s..t].binary_search(&row) {
                                                // SAFETY: as above.
                                                unsafe { vp.add(s + k, v * wa * wb) }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                });
            }
        }
    }
}

/// The unknowns on a node: its velocities, its pressure (corners) and its temperature.
fn local_dofs(d: Dofs, n: usize) -> impl Iterator<Item = usize> {
    [Some(d.u(n, 0)), Some(d.u(n, 1)), (n < d.nv).then(|| d.p(n)), d.heat.then(|| d.t(n))].into_iter().flatten()
}

/// An element's unknowns in the local order of `assemble::element`.
fn element_dofs(mesh: &Mesh, d: Dofs, e: usize) -> [usize; 21] {
    let tri = &mesh.tris[e];
    let mut idx = [0usize; 21];
    for a in 0..6 {
        let n = tri[a] as usize;
        idx[2 * a] = d.u(n, 0);
        idx[2 * a + 1] = d.u(n, 1);
        if d.heat { idx[15 + a] = d.t(n); }
    }
    for b in 0..3 {
        idx[12 + b] = d.p(tri[b] as usize);
    }
    idx
}

/// The Morton (Z-order) key of a cell: the bits of x and y interleaved.
fn morton(x: u32, y: u32) -> u64 {
    fn spread(v: u32) -> u64 {
        let mut v = v as u64 & 0xffff_ffff;
        v = (v | (v << 16)) & 0x0000_ffff_0000_ffff;
        v = (v | (v << 8)) & 0x00ff_00ff_00ff_00ff;
        v = (v | (v << 4)) & 0x0f0f_0f0f_0f0f_0f0f;
        v = (v | (v << 2)) & 0x3333_3333_3333_3333;
        v = (v | (v << 1)) & 0x5555_5555_5555_5555;
        v
    }
    spread(x) | (spread(y) << 1)
}

/// a · b: fixed chunks summed in order, the same for any number of threads.
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    if a.len() <= CHUNK {
        return a.iter().zip(b).map(|(x, y)| x * y).sum();
    }
    let parts: Vec<f64> = a.par_chunks(CHUNK).zip(b.par_chunks(CHUNK)).map(|(x, y)| x.iter().zip(y).map(|(p, q)| p * q).sum()).collect();
    parts.iter().sum()
}

pub fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// y += s x.
pub fn axpy(s: f64, x: &[f64], y: &mut [f64]) {
    y.par_chunks_mut(CHUNK).zip(x.par_chunks(CHUNK)).for_each(|(y, x)| {
        for (a, b) in y.iter_mut().zip(x) {
            *a += s * b;
        }
    });
}

/// y = A x by rows; `sub`: y −= A x.
pub fn csr_mul(a: &Csr, x: &[f64], y: &mut [f64], sub: bool) {
    let row = |i: usize| {
        let mut s = 0.0;
        for k in a.ptr[i]..a.ptr[i + 1] {
            s += a.val[k] * x[a.col[k] as usize];
        }
        s
    };
    if a.nnz() < 50_000 {
        for (i, yi) in y.iter_mut().enumerate().take(a.rows) {
            if sub { *yi -= row(i) } else { *yi = row(i) }
        }
        return;
    }
    y[..a.rows].par_chunks_mut(ROWS).enumerate().for_each(|(c, ys)| {
        for (k, yi) in ys.iter_mut().enumerate() {
            let s = row(c * ROWS + k);
            if sub { *yi -= s } else { *yi = s }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morton_keys_interleave_the_bits() {
        assert_eq!(morton(0, 0), 0);
        assert_eq!(morton(1, 0), 1);
        assert_eq!(morton(0, 1), 2);
        assert_eq!(morton(3, 3), 15);
        assert_eq!(morton(0xffff, 0), 0x5555_5555);
    }

    #[test]
    fn products_and_dots_are_the_same_on_any_number_of_threads() {
        let n: usize = 30_001;
        let mut e = vec![];
        for i in 0..n {
            for j in [i.saturating_sub(7), i, (i + 3).min(n - 1), (i * 13) % n] {
                e.push((i, j, ((i * 31 + j * 7) % 19) as f64 / 7.0 - 1.1));
            }
        }
        e.sort_by_key(|x| (x.0, x.1));
        e.dedup_by_key(|x| (x.0, x.1));
        let a = Csr::from_sorted(n, n, &e);
        let x: Vec<f64> = (0..n).map(|i| ((i * 17 % 23) as f64).sin()).collect();
        let mut want = vec![0.0; n];
        a.mul_into(&x, &mut want);
        let run = |t: u32| {
            with_threads(t, || {
                let mut y = vec![0.0; n];
                csr_mul(&a, &x, &mut y, false);
                let mut z = y.clone();
                csr_mul(&a, &x, &mut z, true);
                let mut w = y.clone();
                axpy(0.3, &x, &mut w);
                (y, z, w, dot(&x, &want))
            })
        };
        let one = run(1);
        // The serial product, bit for bit: each row is summed in its own order.
        assert_eq!(one.0, want);
        assert!(one.1.iter().all(|v| *v == 0.0));
        for t in [2, 3, 4] {
            let k = run(t);
            assert!(k.0 == one.0 && k.1 == one.1 && k.2 == one.2 && k.3.to_bits() == one.3.to_bits(), "{t} threads");
        }
        let plain: f64 = x.iter().zip(&want).map(|(p, q)| p * q).sum();
        assert!((one.3 - plain).abs() <= 1e-12 * plain.abs().max(1.0));
    }
}

