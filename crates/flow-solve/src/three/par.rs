//! The 3D assembly on every core (0.2.12): the plan of 2D (`crate::par`) for 3D elements. The
//! elements are put in a Morton order of their centres and cut into parts; every node belongs to
//! the first part that holds one of its elements, with its unknowns and their Jacobian columns;
//! a part assembles every element that touches what it owns, in the serial order, and adds only
//! to its own entries. So the residual and the Jacobian are the serial ones to the last bit, on
//! any number of threads. An element-to-entry map (the entry's offset in its column, 2 bytes)
//! saves the search when it fits in `MAP_BYTES`.

use super::assemble::{element, element_dofs, Ctx3, Free3, NL};
use super::Dofs3;
use crate::sparse::Csc;
use flow_mesh::three::Mesh3;
use rayon::prelude::*;

/// Elements per part, about (3D elements are several times the work of a triangle).
const PART: usize = 400;
/// The most memory the element-to-entry map may take.
const MAP_BYTES: usize = 600 << 20;

#[derive(Clone, Copy)]
struct Out(*mut f64);
unsafe impl Send for Out {}
unsafe impl Sync for Out {}
impl Out {
    /// # Safety
    /// `i` is in bounds and owned by the calling part alone.
    #[inline]
    unsafe fn add(self, i: usize, v: f64) {
        *self.0.add(i) += v;
    }
}

pub struct Plan3 {
    parts: Vec<Vec<u32>>,
    dof_owner: Vec<u32>,
    col_owner: Vec<u32>,
    offsets: Vec<u16>,
    nl: usize,
    elems: usize,
    n: usize,
    nnz: usize,
}

/// The Morton key of a cell: the bits of x, y and z interleaved (21 bits each).
fn morton3(p: [u32; 3]) -> u64 {
    fn spread(v: u32) -> u64 {
        let mut v = v as u64 & 0x1f_ffff;
        v = (v | (v << 32)) & 0x1f_0000_0000_ffff;
        v = (v | (v << 16)) & 0x1f_0000_ff00_00ff;
        v = (v | (v << 8)) & 0x100f_00f0_0f00_f00f;
        v = (v | (v << 4)) & 0x10c3_0c30_c30c_30c3;
        v = (v | (v << 2)) & 0x1249_2492_4924_9249;
        v
    }
    spread(p[0]) | (spread(p[1]) << 1) | (spread(p[2]) << 2)
}

impl Plan3 {
    pub fn new(m: &Mesh3, d: Dofs3, f: &Free3, jac: &Csc) -> Plan3 {
        let ne = m.count();
        let threads = rayon::current_num_threads();
        let part = if m.hex() { PART } else { 5 * PART };
        let np = if threads <= 1 { 1 } else { (ne / part).clamp(1, 64 * threads) };
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &m.nodes {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let mut order: Vec<(u64, u32)> = (0..ne)
            .map(|e| {
                let c = m.centre(e);
                let q = [0, 1, 2].map(|k| (((c[k] - lo[k]) / (hi[k] - lo[k]).max(1e-300)).clamp(0.0, 1.0) * 2_097_151.0) as u32);
                (morton3(q), e as u32)
            })
            .collect();
        order.sort_unstable();
        let none = u32::MAX;
        let mut node_owner = vec![none; m.nodes.len()];
        for (k, (_, e)) in order.iter().enumerate() {
            let part = (k * np / ne.max(1)) as u32;
            for &n in m.el(*e as usize) {
                if node_owner[n as usize] == none {
                    node_owner[n as usize] = part;
                }
            }
        }
        let mut dof_owner = vec![0u32; d.n()];
        for (n, &o) in node_owner.iter().enumerate() {
            let o = if o == none { 0 } else { o };
            for c in 0..3 {
                dof_owner[d.u(n, c)] = o;
            }
            if n < d.nv {
                dof_owner[d.p(n)] = o;
            }
        }
        let mut col_owner = vec![0u32; f.n];
        for (dof, &r) in f.map.iter().enumerate() {
            if r != usize::MAX {
                col_owner[r] = dof_owner[dof];
            }
        }
        let mut parts: Vec<Vec<u32>> = vec![vec![]; np];
        let mut mine: Vec<u32> = Vec::with_capacity(32);
        for e in 0..ne {
            mine.clear();
            mine.extend(m.el(e).iter().map(|&n| node_owner[n as usize].min(np as u32 - 1)));
            mine.sort_unstable();
            mine.dedup();
            for &p in &mine {
                parts[p as usize].push(e as u32);
            }
        }
        let nl = 3 * m.per + flow_mesh::three::elem::corners(m.per);
        let longest = (0..jac.n).map(|c| jac.col_ptr[c + 1] - jac.col_ptr[c]).max().unwrap_or(0);
        let mut offsets = vec![];
        if longest < u16::MAX as usize && ne * nl * nl * 2 <= MAP_BYTES {
            offsets = vec![u16::MAX; ne * nl * nl];
            offsets.par_chunks_mut(nl * nl).enumerate().for_each(|(e, off)| {
                let mut idx = [0usize; NL];
                element_dofs(m, d, e, &mut idx);
                for b in 0..nl {
                    let col = f.map[idx[b]];
                    if col == usize::MAX {
                        continue;
                    }
                    let (s, t) = (jac.col_ptr[col], jac.col_ptr[col + 1]);
                    for a in 0..nl {
                        let row = f.map[idx[a]];
                        if row == usize::MAX {
                            continue;
                        }
                        if let Ok(k) = jac.row_idx[s..t].binary_search(&row) {
                            off[a * nl + b] = k as u16;
                        }
                    }
                }
            });
        }
        Plan3 { parts, dof_owner, col_owner, offsets, nl, elems: ne, n: jac.n, nnz: jac.nnz() }
    }

    pub(crate) fn fits(&self, m: &Mesh3, jac: Option<&Csc>) -> bool {
        self.elems == m.count() && jac.map(|j| j.n == self.n && j.nnz() == self.nnz).unwrap_or(true)
    }

    /// Parts, and element assemblies over all parts against the elements.
    pub fn sharing(&self) -> (usize, f64) {
        (self.parts.len(), self.parts.iter().map(|p| p.len()).sum::<usize>() as f64 / self.elems.max(1) as f64)
    }

    /// Bytes the plan keeps.
    pub fn bytes(&self) -> usize {
        self.parts.iter().map(|p| p.len() * 4).sum::<usize>() + 4 * (self.dof_owner.len() + self.col_owner.len()) + 2 * self.offsets.len()
    }

    pub(crate) fn run(&self, c: &Ctx3, r: &mut [f64], jac: Option<(&mut Csc, &Free3)>) {
        let rp = Out(r.as_mut_ptr());
        let nl = self.nl;
        let (jp, f) = match jac {
            Some((j, f)) => {
                j.val.par_chunks_mut(1 << 16).for_each(|v| v.fill(0.0));
                (Some((&j.col_ptr, &j.row_idx, Out(j.val.as_mut_ptr()))), Some(f))
            }
            None => (None, None),
        };
        let fast = !self.offsets.is_empty();
        self.parts.par_iter().enumerate().for_each(|(p, elems)| {
            let p = p as u32;
            let (mut ke, mut re, mut idx) = (vec![0.0f64; if c.want { NL * NL } else { 0 }], [0.0f64; NL], [0usize; NL]);
            for &e in elems {
                element(c, e as usize, &mut ke, &mut re, &mut idx);
                for a in 0..nl {
                    // SAFETY: residual entry idx[a] is owned by part p alone.
                    if self.dof_owner[idx[a]] == p {
                        unsafe { rp.add(idx[a], re[a]) }
                    }
                }
                let (Some((col_ptr, row_idx, vp)), Some(f)) = (jp, f) else { continue };
                for b in 0..nl {
                    let col = f.map[idx[b]];
                    if col == usize::MAX || self.col_owner[col] != p {
                        continue;
                    }
                    let (s, t) = (col_ptr[col], col_ptr[col + 1]);
                    for a in 0..nl {
                        let v = ke[a * nl + b];
                        if v == 0.0 {
                            continue;
                        }
                        let k = if fast {
                            let o = self.offsets[e as usize * nl * nl + a * nl + b];
                            if o == u16::MAX { continue; }
                            o as usize
                        } else {
                            let row = f.map[idx[a]];
                            if row == usize::MAX { continue; }
                            match row_idx[s..t].binary_search(&row) { Ok(k) => k, Err(_) => continue }
                        };
                        // SAFETY: the entry is in column col, owned by part p alone.
                        unsafe { vp.add(s + k, v) }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn morton_keys_interleave_three_coordinates() {
        assert_eq!(super::morton3([1, 0, 0]), 1);
        assert_eq!(super::morton3([0, 1, 0]), 2);
        assert_eq!(super::morton3([0, 0, 1]), 4);
        assert_eq!(super::morton3([3, 3, 3]), 63);
    }
}
