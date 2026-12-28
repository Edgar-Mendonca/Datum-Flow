//! The iterative linear solver (0.2.9): flexible GMRES on the coupled system, right-preconditioned
//! by a block upper-triangular preconditioner for the Navier–Stokes saddle point, with temperature
//! as its own block.
//!
//! The Jacobian, unknowns ordered velocity u, pressure p, temperature T, is
//!
//!   [ F   G   C ]        F  momentum against velocity (convection–diffusion, inertia, and with
//!   [ B   0   0 ]           Newton the (δu·∇)u coupling, kept whole in the outer operator)
//!   [ E   0   K ]        G  momentum against pressure (Bᵀ, plus streamline-stabilisation terms)
//!                        C  momentum against temperature (buoyancy); E energy against velocity
//!                           (Newton only); K energy against temperature
//!
//! with B = −∫ q ∇·v in both places. The preconditioner is P = [F̃ G C; 0 −S̃ 0; 0 0 K̃], applied
//! by back substitution as in Elman, Howle, Shadid, Shuttleworth & Tuminaro (2006, eq. 2.6):
//! z_T = K̃⁻¹ v_T, z_p = −S̃⁻¹ v_p, z_u = F̃⁻¹ (v_u − G z_p − C z_T). It drops only E, so with
//! Picard's Jacobian (E = 0) the temperature coupling is exact.
//!
//! - S̃⁻¹: pressure convection–diffusion (Kay, Loghin & Wathen 2002), S̃⁻¹ = M_p⁻¹ F_p A_p⁻¹ in the
//!   original order, with the operators of `assemble::pressure_operators` (natural conditions on
//!   every boundary, chosen by measurement) and γ M_p⁻¹ added for grad-div. A_p, a ninth of the
//!   unknowns with a small stencil, is factorised once per Jacobian by the sparse direct LU. Given
//!   no pressure operators, the scaled least-squares commutator (Elman et al. 2006, §3.2) is used:
//!   S̃⁻¹ = K₀⁻¹ (B D⁻¹ F D⁻¹ Bᵀ) K₀⁻¹, K₀ = B D⁻¹ Bᵀ, D the diagonal of the consistent velocity
//!   mass matrix (not row sums, which vanish at the corners of quadratic elements).
//! - F̃⁻¹ and K̃⁻¹: smoothed-aggregation multigrid (`amg`), two V-cycles.
//! - Fixed (Dirichlet) unknowns are not in the system: they are eliminated before assembly. A
//!   closed region's pressure is pinned at one corner by the setup, which fixes its constant.
//!
//! - From 0.2.10 the velocity and temperature blocks are put in reverse Cuthill–McKee order
//!   before they are taken apart (`krylov::rcm`), so the multigrid's smoother works on compact
//!   parts; GMRES keeps no preconditioned vectors (the preconditioner is fixed and linear).
//!
//! The rows are equilibrated (each divided by its largest entry) before GMRES; its stopping test
//! is on the true equilibrated residual, ‖D (b − A x)‖ ≤ rtol ‖D b‖, recomputed at every restart
//! and at the end, so momentum, continuity and energy (in different units) weigh alike.

use crate::amg::{transpose, Amg};
use crate::krylov::{gmres, rcm, Csr, Krylov};
use crate::sparse::{Blocks, Csc, LinearReport, LinearSolver, PressureOps, SparseLu};
use flow_core::model::Linear as Choice;

/// The settings of the iterative solve.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Vectors kept before GMRES restarts.
    pub restart: usize,
    /// Stop when the equilibrated residual has fallen by this factor.
    pub rtol: f64,
    /// Most iterations of one solve.
    pub max_iter: usize,
    /// If GMRES fails, solve directly when the system has at most this many unknowns.
    pub fallback_max: usize,
}
impl Default for Options {
    fn default() -> Self {
        Options { restart: 100, rtol: 1e-8, max_iter: 2000, fallback_max: DIRECT_MAX }
    }
}

/// Unknowns above which Auto chooses the iterative solver.
pub const AUTO_THRESHOLD: usize = 300_000;
/// The same in 3D (0.2.12): measured on the 3D duct, the iterative solver was slower at 23 579
/// unknowns (29 s against 15 s) but faster at 34 463 (47 s against 68 s, and 0.58 GB against 4.9).
pub const AUTO_THRESHOLD3: usize = 30_000;
/// Unknowns up to which a system the iterative solver could not solve is solved directly instead,
/// when the direct factors' estimated memory also fits (`direct_fits`).
pub const DIRECT_MAX: usize = 600_000;
/// The share of the memory available that the direct solver may be expected to take.
pub const DIRECT_SHARE: f64 = 0.6;

/// The direct solver's estimated peak memory (bytes) for a matrix with `nnz` nonzeros (0.2.10):
/// 2.16 GB at 3.53 million nonzeros, growing as nnz^1.3, the fit to the lid-driven cavity at
/// Re 100 measured at 3.5 and 7.4 million nonzeros (123 380 and 258 821 unknowns: 2.16 and
/// 5.70 GB peak). The factors' fill grows faster than the matrix (George 1973 for the regular
/// grid), so no fixed number of bytes per unknown holds.
pub fn direct_bytes(nnz: usize) -> f64 {
    2.16e9 * (nnz as f64 / 3.53e6).powf(1.3)
}

/// The same for a 3D system (0.2.12), whose factors fill far faster: 1.37 GB measured at 3.86
/// million nonzeros (the 3D duct, 23 579 unknowns), and more than 11.5 GB at 12.1 million (68 094
/// unknowns: the factorisation could not allocate under that limit), so at least as nnz^1.86;
/// taken as nnz², which says 13.5 GB there.
pub fn direct_bytes3(nnz: usize) -> f64 {
    1.37e9 * (nnz as f64 / 3.86e6).powi(2)
}

/// The memory this process may still take (bytes): the operating system's available memory, and
/// on Linux the control group's limit when it is lower; None when it cannot be read.
pub fn available_bytes() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb = meminfo.lines().find(|l| l.starts_with("MemAvailable:"))?.split_whitespace().nth(1)?.parse::<f64>().ok()?;
        let mut avail = kb * 1024.0;
        let read = |p: &str| std::fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<f64>().ok());
        if let (Some(max), Some(cur)) = (read("/sys/fs/cgroup/memory.max"), read("/sys/fs/cgroup/memory.current")) {
            avail = avail.min((max - cur).max(0.0));
        }
        Some(avail)
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatusEx { length: u32, load: u32, total_phys: u64, avail_phys: u64, total_page: u64, avail_page: u64, total_virtual: u64, avail_virtual: u64, avail_extended: u64 }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        }
        let mut st = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, load: 0, total_phys: 0, avail_phys: 0, total_page: 0, avail_page: 0, total_virtual: 0, avail_virtual: 0, avail_extended: 0 };
        // SAFETY: the structure is the documented MEMORYSTATUSEX with its length set, as the call requires.
        let ok = unsafe { GlobalMemoryStatusEx(&mut st) } != 0;
        ok.then_some(st.avail_phys as f64)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// Whether the direct solver's factors of a matrix with `nnz` nonzeros should fit: their
/// estimate within `DIRECT_SHARE` of the memory available (true when that cannot be read).
pub fn direct_fits(nnz: usize) -> bool {
    fits(nnz, available_bytes(), false)
}
fn fits(nnz: usize, available: Option<f64>, three: bool) -> bool {
    let need = if three { direct_bytes3(nnz) } else { direct_bytes(nnz) };
    available.map(|a| need <= DIRECT_SHARE * a).unwrap_or(true)
}

/// The approximation of the Schur complement's inverse.
enum Schur {
    /// Pressure convection–diffusion: S⁻¹ ≈ M_p⁻¹ F_p A_p⁻¹ (+ γ M_p⁻¹ with grad-div).
    Pcd { ap: SparseLu, fp: Csr, mp: Vec<f64>, gamma: f64 },
    /// Least-squares commutator: S⁻¹ ≈ Ap⁻¹ (B M⁻¹ F M⁻¹ Bᵀ) Ap⁻¹, Ap = B M⁻¹ Bᵀ.
    Lsc { ap: SparseLu, minv: Vec<f64> },
}

/// The block preconditioner of one Jacobian.
struct Saddle {
    /// The rows of the system in each block (velocity, pressure, temperature).
    idx: [Vec<usize>; 3],
    f: Csr,
    g: Csr,
    b: Csr,
    c: Csr,
    /// Multigrid for the velocity and temperature blocks.
    f_amg: Amg,
    k_amg: Option<Amg>,
    schur: Schur,
}

enum Pre {
    Saddle(Box<Saddle>),
    /// No pressure unknowns (heat alone): multigrid on the whole matrix.
    Whole(Box<Amg>),
}

/// The CSR copy of `a` restricted to rows in block `rb` and columns in block `cb`.
fn block_of(a: &Csc, group: &[u8], local: &[usize], sizes: [usize; 3], rb: u8, cb: u8) -> Csr {
    let keep = |r: usize, c: usize, v: f64| group[r] == rb && group[c] == cb && v != 0.0;
    let rows = sizes[rb as usize];
    let mut ptr = vec![0usize; rows + 1];
    for c in 0..a.n {
        for k in a.col_ptr[c]..a.col_ptr[c + 1] {
            if keep(a.row_idx[k], c, a.val[k]) {
                ptr[local[a.row_idx[k]] + 1] += 1;
            }
        }
    }
    for i in 0..rows {
        ptr[i + 1] += ptr[i];
    }
    // Taken column by column, then each row sorted (the local order may differ from the global).
    let mut next = ptr.clone();
    let mut col = vec![0u32; ptr[rows]];
    let mut val = vec![0.0; ptr[rows]];
    for c in 0..a.n {
        for k in a.col_ptr[c]..a.col_ptr[c + 1] {
            let r = a.row_idx[k];
            if keep(r, c, a.val[k]) {
                let at = &mut next[local[r]];
                col[*at] = local[c] as u32;
                val[*at] = a.val[k];
                *at += 1;
            }
        }
    }
    let mut pairs: Vec<(u32, f64)> = vec![];
    for i in 0..rows {
        let (s, e) = (ptr[i], ptr[i + 1]);
        if col[s..e].windows(2).any(|w| w[0] > w[1]) {
            pairs.clear();
            pairs.extend(col[s..e].iter().copied().zip(val[s..e].iter().copied()));
            pairs.sort_unstable_by_key(|p| p.0);
            for (k, (c, v)) in pairs.iter().enumerate() {
                col[s + k] = *c;
                val[s + k] = *v;
            }
        }
    }
    Csr { rows, cols: sizes[cb as usize], ptr, col, val }
}

/// The matrix without its stored zeros.
fn drop_zeros(a: Csr) -> Csr {
    let mut e = Vec::with_capacity(a.nnz());
    for i in 0..a.rows {
        for k in a.ptr[i]..a.ptr[i + 1] {
            if a.val[k] != 0.0 {
                e.push((i, a.col[k] as usize, a.val[k]));
            }
        }
    }
    Csr::from_sorted(a.rows, a.cols, &e)
}

/// B W Bᵀ (W diagonal), factorised.
fn pressure_matrix(b: &Csr, bt: &Csr, w: &[f64]) -> Result<SparseLu, String> {
    let np = b.rows;
    let mut acc = vec![0.0; np];
    let mut seen = vec![false; np];
    let mut cols = Vec::with_capacity(np);
    let mut vals = vec![];
    let mut list = vec![];
    for i in 0..np {
        list.clear();
        for q in b.ptr[i]..b.ptr[i + 1] {
            let (kk, bik) = (b.col[q] as usize, b.val[q]);
            for r in bt.ptr[kk]..bt.ptr[kk + 1] {
                let j = bt.col[r] as usize;
                if !seen[j] {
                    seen[j] = true;
                    list.push(j);
                }
                acc[j] += bik * bt.val[r] * w[kk];
            }
        }
        list.sort_unstable();
        let mut col = Vec::with_capacity(list.len());
        for &j in &list {
            col.push(j);
            vals.push(acc[j]);
            acc[j] = 0.0;
            seen[j] = false;
        }
        cols.push(col);
    }
    let mut apm = Csc::from_columns(cols);
    apm.val = vals;
    let mut ap = SparseLu::default();
    ap.factor(&apm)?;
    Ok(ap)
}

impl Saddle {
    fn new(a: &Csc, group: &[u8], mass: &[f64], ops: Option<&PressureOps>) -> Result<Saddle, String> {
        let mut sizes = [0usize; 3];
        let mut local = vec![0usize; a.n];
        let mut idx: [Vec<usize>; 3] = [vec![], vec![], vec![]];
        for (i, g) in group.iter().enumerate() {
            local[i] = sizes[*g as usize];
            sizes[*g as usize] += 1;
            idx[*g as usize].push(i);
        }
        // The velocity and temperature rows in reverse Cuthill–McKee order (0.2.10): neighbours
        // near each other, so the parts of the multigrid's smoother are compact and its work
        // stays in the cache. The pressure rows keep their order (that of the pressure operators).
        for b in [0u8, 2] {
            if sizes[b as usize] > 0 {
                let order = rcm(&block_of(a, group, &local, sizes, b, b));
                idx[b as usize] = order.iter().map(|o| idx[b as usize][*o]).collect();
                for (j, i) in idx[b as usize].iter().enumerate() {
                    local[*i] = j;
                }
            }
        }
        let blk = |r: u8, c: u8| block_of(a, group, &local, sizes, r, c);
        let (f, g, b, c, k) = (blk(0, 0), blk(0, 1), blk(1, 0), blk(0, 2), blk(2, 2));
        let f_amg = Amg::new(&f)?;
        let k_amg = if sizes[2] > 0 { Some(Amg::new(&k)?) } else { None };
        let schur = match ops {
            Some(o) if o.mp.len() == sizes[1] && o.ap.n == sizes[1] && o.mp.iter().all(|m| *m > 0.0) => {
                let mut ap = SparseLu::default();
                ap.factor(&o.ap)?;
                Schur::Pcd { ap, fp: Csr::from_csc(&o.fp), mp: o.mp.clone(), gamma: o.gamma }
            }
            _ => {
                // M: the velocity mass diagonal when known, else the diagonal of F.
                let have_mass = mass.len() == a.n && idx[0].iter().all(|i| mass[*i] > 0.0);
                let minv: Vec<f64> = (0..sizes[0])
                    .map(|i| {
                        let m = if have_mass { mass[idx[0][i]] } else { (f.ptr[i]..f.ptr[i + 1]).find(|q| f.col[*q] as usize == i).map(|q| f.val[q].abs()).unwrap_or(0.0) };
                        if m > 0.0 { 1.0 / m } else { 0.0 }
                    })
                    .collect();
                let ap = pressure_matrix(&b, &transpose(&b), &minv)?;
                Schur::Lsc { ap, minv }
            }
        };
        Ok(Saddle { idx, f, g, b, c, f_amg, k_amg, schur })
    }

    /// z ≈ A⁻¹ v.
    fn apply(&self, v: &[f64], z: &mut [f64]) {
        let gather = |b: usize| -> Vec<f64> { self.idx[b].iter().map(|i| v[*i]).collect() };
        let (mut vu, vp) = (gather(0), gather(1));
        // Temperature first: z_T = K⁻¹ v_T.
        let mut zt = gather(2);
        if let Some(m) = &self.k_amg {
            zt = m.apply(&zt);
        }
        // z_p = −S⁻¹ v_p.
        let np = vp.len();
        let mut zp = match &self.schur {
            _ if np == 0 => vec![],
            Schur::Pcd { ap, fp, mp, gamma } => {
                let y = ap.with_factors(&vp).unwrap_or_else(|| vec![0.0; np]);
                let mut z = vec![0.0; np];
                fp.mul_into(&y, &mut z);
                for i in 0..np {
                    z[i] = (z[i] + gamma * vp[i]) / mp[i];
                }
                z
            }
            Schur::Lsc { ap, minv } => {
                let s1 = ap.with_factors(&vp).unwrap_or_else(|| vec![0.0; np]);
                let mut t = vec![0.0; self.f.rows];
                self.b.mul_t_into(&s1, &mut t);
                for (ti, m) in t.iter_mut().zip(minv) {
                    *ti *= m;
                }
                let mut ft = vec![0.0; self.f.rows];
                self.f.mul_into(&t, &mut ft);
                for (ti, m) in ft.iter_mut().zip(minv) {
                    *ti *= m;
                }
                let mut s2 = vec![0.0; np];
                self.b.mul_into(&ft, &mut s2);
                ap.with_factors(&s2).unwrap_or_else(|| vec![0.0; np])
            }
        };
        zp.iter_mut().for_each(|x| *x = -*x);
        // z_u = F⁻¹ (v_u − G z_p − C z_T).
        if !zp.is_empty() {
            self.g.mul_sub(&zp, &mut vu);
        }
        if !zt.is_empty() {
            self.c.mul_sub(&zt, &mut vu);
        }
        let zu = self.f_amg.apply(&vu);
        for (b, part) in [(0, &zu), (1, &zp), (2, &zt)] {
            for (j, i) in self.idx[b].iter().enumerate() {
                z[*i] = part[j];
            }
        }
    }
}

/// GMRES with the block preconditioner, behind the `LinearSolver` interface. Keeps the last
/// matrix and preconditioner, so a chord step (`again`) costs one Krylov solve.
#[derive(Default)]
pub struct Iterative {
    pub opt: Options,
    block: Vec<u8>,
    mass: Vec<f64>,
    /// The pressure operators for the next matrix.
    ops: Option<PressureOps>,
    /// The last matrix (equilibrated, by rows), its row scales, and its preconditioner.
    mat: Option<(Csr, Vec<f64>, Pre)>,
    report: LinearReport,
    direct: Option<SparseLu>,
    /// The systems are of a 3D model (their direct factors' memory is estimated as such).
    three: bool,
    /// How the last solve ended.
    pub last: Krylov,
}

impl Iterative {
    pub fn new(opt: Options) -> Iterative {
        Iterative { opt, ..Default::default() }
    }
    fn build(&mut self, a: &Csc) -> Result<(), String> {
        if !a.val.iter().all(|v| v.is_finite()) {
            return Err("The equations contain values that are not numbers; the last step went too far.".into());
        }
        // The last matrix and preconditioner go first: at a million unknowns they are gigabytes.
        self.mat = None;
        // Row equilibration: D = 1 / (largest entry of each row).
        let mut big = vec![0.0f64; a.n];
        for c in 0..a.n {
            for k in a.col_ptr[c]..a.col_ptr[c + 1] {
                big[a.row_idx[k]] = big[a.row_idx[k]].max(a.val[k].abs());
            }
        }
        let d: Vec<f64> = big.iter().map(|m| if *m > 0.0 { 1.0 / m } else { 1.0 }).collect();
        let mut m = Csr::from_csc(a);
        for i in 0..m.rows {
            for k in m.ptr[i]..m.ptr[i + 1] {
                m.val[k] *= d[i];
            }
        }
        // Without block information, every unknown is in one block.
        let group: Vec<u8> = if self.block.len() == a.n { self.block.clone() } else { vec![0; a.n] };
        let pre = if group.contains(&1) && group.contains(&0) {
            // Built from the matrix as assembled; applied to D⁻¹ v (the preconditioner of D A is P⁻¹ D⁻¹).
            Pre::Saddle(Box::new(Saddle::new(a, &group, &self.mass, self.ops.as_ref())?))
        } else {
            Pre::Whole(Box::new(Amg::new(&drop_zeros(m.clone()))?))
        };
        self.mat = Some((m, d, pre));
        Ok(())
    }
    /// GMRES with the stored matrix and preconditioner.
    fn krylov(&mut self, b: &[f64]) -> Option<(Vec<f64>, Krylov)> {
        let (m, d, pre) = self.mat.as_ref()?;
        if m.rows != b.len() {
            return None;
        }
        let db: Vec<f64> = b.iter().zip(d).map(|(x, s)| x * s).collect();
        let mut x = vec![0.0; m.rows];
        let mut op = |v: &[f64], o: &mut [f64]| m.mul_into(v, o);
        let mut tmp = vec![0.0; m.rows];
        let mut pc = |v: &[f64], o: &mut [f64]| match pre {
            Pre::Saddle(sp) => {
                for ((t, x), sc) in tmp.iter_mut().zip(v).zip(d) {
                    *t = x / sc;
                }
                sp.apply(&tmp, o)
            }
            Pre::Whole(amg) => o.copy_from_slice(&amg.apply(v)),
        };
        // The preconditioner is a fixed linear operator: GMRES need not keep its vectors.
        let k = gmres(&mut op, &mut pc, &db, &mut x, self.opt.restart, self.opt.rtol, self.opt.max_iter);
        self.last = k;
        self.report.iterations += k.iterations as u64;
        self.report.solves += 1;
        Some((x, k))
    }
}

impl Iterative {
    /// The name the stats carry.
    pub fn name_static(&self) -> &'static str {
        "GMRES, block preconditioner"
    }
}

impl LinearSolver for Iterative {
    fn name(&self) -> &'static str {
        self.name_static()
    }
    fn structure(&mut self, b: &Blocks) {
        self.block = b.block.to_vec();
        self.mass = b.mass.to_vec();
        self.three = b.three;
    }
    fn wants_pressure(&self) -> bool {
        true
    }
    fn pressure(&mut self, ops: PressureOps) {
        self.ops = Some(ops);
    }
    fn solve(&mut self, a: &Csc, b: &[f64]) -> Result<Vec<f64>, String> {
        if a.n == 0 {
            return Ok(vec![]);
        }
        if !b.iter().all(|v| v.is_finite()) {
            return Err("The equations contain values that are not numbers; the last step went too far.".into());
        }
        let built = self.build(a);
        if let Ok(()) = built {
            if let Some((x, k)) = self.krylov(b) {
                if k.converged && x.iter().all(|v| v.is_finite()) {
                    return Ok(x);
                }
            }
        }
        // GMRES did not converge (or its preconditioner could not be built): solve directly if
        // the system is small enough for the direct factors to fit.
        self.report.failed += 1;
        let why = match built { Err(e) => e, Ok(()) => format!("GMRES reached {:.1e} of the right-hand side in {} iterations", self.last.relative, self.last.iterations) };
        if a.n <= self.opt.fallback_max && fits(a.nnz(), available_bytes(), self.three) {
            self.report.fallbacks += 1;
            let lu = self.direct.get_or_insert_with(SparseLu::default);
            let x = lu.solve(a, b)?;
            // Chord steps with these factors are direct too.
            self.mat = None;
            return Ok(x);
        }
        Err(format!("the iterative linear solver did not converge ({why}), and with {} unknowns the model is too large to solve directly instead (its factors would need about {:.1} GB)", a.n, if self.three { direct_bytes3(a.nnz()) } else { direct_bytes(a.nnz()) } / 1e9))
    }
    fn again(&mut self, b: &[f64]) -> Option<Vec<f64>> {
        if self.mat.is_none() {
            return self.direct.as_mut()?.again(b);
        }
        let (x, k) = self.krylov(b)?;
        (k.converged && x.iter().all(|v| v.is_finite())).then_some(x)
    }
    fn report(&self) -> LinearReport {
        self.report
    }
}

/// The linear solver a model asks for (`SolverSettings::linear`): direct, iterative, or, by
/// default, direct up to `threshold` unknowns when its factors should fit in memory
/// (`direct_fits`), and iterative otherwise (0.2.10; 0.2.9 went by the count alone).
pub struct Auto {
    pub choice: Choice,
    pub threshold: usize,
    direct: SparseLu,
    iterative: Iterative,
    /// The iterative solver was used for the last system.
    using: bool,
    /// The choice for the systems of this run, made from the first (n, nnz).
    chosen: Option<(usize, usize, bool)>,
    /// The memory available (bytes), when not the system's (tests).
    pub available: Option<f64>,
    /// The systems are of a 3D model (0.2.12).
    three: bool,
}

impl Auto {
    pub fn new(choice: Choice) -> Auto {
        Auto { choice, threshold: AUTO_THRESHOLD, direct: SparseLu::default(), iterative: Iterative::default(), using: false, chosen: None, available: None, three: false }
    }
    /// Whether a system of `n` unknowns and `nnz` nonzeros goes to the iterative solver.
    pub fn wants_iterative(&mut self, n: usize, nnz: usize) -> bool {
        match self.choice {
            Choice::Direct => false,
            Choice::Iterative => true,
            Choice::Auto => {
                if let Some((m, z, it)) = self.chosen {
                    if m == n && z == nnz {
                        return it;
                    }
                }
                // nnz = 0: not known yet (told only the rows); about 29 nonzeros per unknown.
                let nz = if nnz > 0 { nnz } else { 29 * n };
                let threshold = if self.three { self.threshold.min(AUTO_THRESHOLD3) } else { self.threshold };
                let it = n > threshold || !fits(nz, self.available.or_else(available_bytes), self.three);
                if nnz > 0 {
                    self.chosen = Some((n, nnz, it));
                }
                it
            }
        }
    }
}

impl LinearSolver for Auto {
    fn name(&self) -> &'static str {
        if self.using { self.iterative.name() } else { self.direct.name() }
    }
    fn structure(&mut self, b: &Blocks) {
        self.three = b.three;
        self.using = self.wants_iterative(b.block.len(), b.nnz);
        self.iterative.structure(b);
    }
    fn wants_pressure(&self) -> bool {
        self.using
    }
    fn pressure(&mut self, ops: PressureOps) {
        self.iterative.pressure(ops);
    }
    fn solve(&mut self, a: &Csc, b: &[f64]) -> Result<Vec<f64>, String> {
        self.using = self.wants_iterative(a.n, a.nnz());
        if self.using { self.iterative.solve(a, b) } else { self.direct.solve(a, b) }
    }
    fn again(&mut self, b: &[f64]) -> Option<Vec<f64>> {
        if self.using { self.iterative.again(b) } else { self.direct.again(b) }
    }
    fn report(&self) -> LinearReport {
        self.iterative.report()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::{assemble, free, mass_diagonal, pattern, pressure_operators, Dofs, Load};
    use crate::setup::{Inertia, Setup};
    use flow_mesh::Mesh;

    /// A heated, buoyant cavity's Jacobian at a made-up state, its right-hand side and what the
    /// iterative solver is told about it.
    struct System {
        a: Csc,
        b: Vec<f64>,
        block: Vec<u8>,
        mass: Vec<f64>,
        ops: PressureOps,
    }
    fn system(heat: bool, newton: bool, supg: bool, timed: bool, axi: bool) -> System {
        system_on(6, heat, newton, supg, timed, axi)
    }
    fn system_on(cells: usize, heat: bool, newton: bool, supg: bool, timed: bool, axi: bool) -> System {
        let mesh = Mesh::grid(0.0, 0.2, 1.0, 1.2, cells, cells, [1, 2, 3, 4]);
        let mut s = Setup::new(&mesh, 1.0, 0.02);
        s.enclose(&mesh, |x| if x[1] > 1.2 - 1e-9 { [1.0, 0.0] } else { [0.0, 0.0] });
        s.axi = axi;
        if heat {
            s.heat = true;
            s.buoyancy = true;
            s.beta = 0.5;
            s.g = [0.0, -1.0];
            s.k = 0.03;
            for (i, p) in mesh.nodes.iter().enumerate() {
                if p[0] < 1e-9 || p[0] > 1.0 - 1e-9 {
                    s.temp[i] = Some(if p[0] < 0.5 { 1.0 } else { 0.0 });
                }
            }
        }
        s.supg = supg;
        let d = Dofs::of(&mesh, heat);
        if timed {
            s.inertia = Some(Inertia { a0: 20.0, hist: vec![0.0; d.n()] });
        }
        let fr = free(d, &s);
        let mut j = pattern(&mesh, d, &fr);
        // A swirling state, so convection and the Newton terms are not zero.
        let mut x = vec![0.0; d.n()];
        for (i, p) in mesh.nodes.iter().enumerate() {
            let (u, v) = ((p[1] - 0.7) * 0.8, -(p[0] - 0.5) * 0.8);
            if fr.map[d.u(i, 0)] != usize::MAX { x[d.u(i, 0)] = u; x[d.u(i, 1)] = v; }
            if heat { x[d.t(i)] = s.temp[i].unwrap_or(1.0 - p[0]); }
        }
        let r = assemble(&mesh, &s, d, &x, Load(1.0), newton, Some((&mut j, &fr)));
        let b: Vec<f64> = fr.fold(&r, &s).into_iter().map(|v| -v).collect();
        let mass = mass_diagonal(&mesh, &s, d, &fr);
        let ops = pressure_operators(&mesh, &s, d, &x, &fr);
        System { a: j, b, block: fr.block.clone(), mass, ops }
    }

    fn agree(x: &[f64], y: &[f64]) -> f64 {
        let scale = y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        x.iter().zip(y).fold(0.0f64, |m, (p, q)| m.max((p - q).abs())) / scale
    }

    #[test]
    fn the_block_preconditioned_solve_equals_the_direct_solve() {
        // Stokes-like (first Picard step), Picard and Newton, with heat and buoyancy, streamline
        // stabilisation, a time step, a round body; pressure convection–diffusion and the
        // least-squares commutator.
        let cases = [(false, false, false, false, false), (false, true, false, false, false), (true, false, false, false, false), (true, true, false, false, false), (true, true, true, false, false), (true, true, false, true, false), (false, true, false, false, true)];
        for (heat, newton, supg, timed, axi) in cases {
            let sys = system(heat, newton, supg, timed, axi);
            let want = SparseLu::default().solve(&sys.a, &sys.b).unwrap();
            for pcd in [true, false] {
                let mut it = Iterative::new(Options { rtol: 1e-12, ..Default::default() });
                it.structure(&Blocks { block: &sys.block, mass: &sys.mass, nnz: sys.a.nnz(), three: false });
                if pcd {
                    it.pressure(sys.ops.clone());
                }
                let x = it.solve(&sys.a, &sys.b).unwrap();
                let rep = it.report();
                assert!(rep.fallbacks == 0 && rep.solves == 1 && it.last.converged, "{heat} {newton} {supg} {timed} {axi} {pcd}: {:?}", it.last);
                let e = agree(&x, &want);
                assert!(e < 1e-9, "heat {heat} newton {newton} supg {supg} timed {timed} axi {axi} pcd {pcd}: {e:e} after {:?}", it.last);
                // A chord step reuses the preconditioner and gives the same answer again.
                let y = it.again(&sys.b).unwrap();
                assert!(agree(&y, &want) < 1e-9 && it.report().solves == 2);
            }
        }
    }

    #[test]
    fn with_several_multigrid_levels_too() {
        // 24 × 24 cells: the velocity block has several multigrid levels.
        for newton in [false, true] {
            let sys = system_on(24, true, newton, false, false, false);
            let want = SparseLu::default().solve(&sys.a, &sys.b).unwrap();
            let mut it = Iterative::new(Options { rtol: 1e-12, ..Default::default() });
            it.structure(&Blocks { block: &sys.block, mass: &sys.mass, nnz: sys.a.nnz(), three: false });
            it.pressure(sys.ops.clone());
            let x = it.solve(&sys.a, &sys.b).unwrap();
            let Some((_, _, Pre::Saddle(sp))) = &it.mat else { panic!() };
            assert!(sp.f_amg.depth() >= 2 && it.report().fallbacks == 0, "{} levels, {:?}", sp.f_amg.depth(), it.last);
            assert!(agree(&x, &want) < 1e-9, "{:e}", agree(&x, &want));
        }
    }

    #[test]
    fn the_preconditioner_acts_with_the_right_signs() {
        // On a system this small the multigrid is the direct solve of each block, so the
        // back substitution must reproduce the momentum and energy rows exactly, and the
        // pressure part must be −S̃⁻¹ v_p with S̃ positive: v_p · z_p < 0.
        let sys = system(true, false, false, false, false);
        let mut it = Iterative::new(Options::default());
        it.structure(&Blocks { block: &sys.block, mass: &sys.mass, nnz: sys.a.nnz(), three: false });
        it.pressure(sys.ops.clone());
        it.build(&sys.a).unwrap();
        let Some((_, _, Pre::Saddle(sp))) = &it.mat else { panic!("a saddle-point preconditioner") };
        assert!(sp.f.rows <= 2000 && sp.f_amg.depth() == 1);
        let n = sys.a.n;
        let v: Vec<f64> = (0..n).map(|i| ((i * 37 % 23) as f64 / 23.0) - 0.4).collect();
        let mut z = vec![0.0; n];
        sp.apply(&v, &mut z);
        // In the preconditioner's own order of each block.
        let pick = |b: u8, w: &[f64]| -> Vec<f64> { sp.idx[b as usize].iter().map(|i| w[*i]).collect() };
        let (zu, zp, zt, vu, vp, vt) = (pick(0, &z), pick(1, &z), pick(2, &z), pick(0, &v), pick(1, &v), pick(2, &v));
        // F z_u + G z_p + C z_T = v_u.
        let mut lhs = vec![0.0; zu.len()];
        sp.f.mul_into(&zu, &mut lhs);
        let mut gz = vec![0.0; zu.len()];
        sp.g.mul_into(&zp, &mut gz);
        let mut cz = vec![0.0; zu.len()];
        sp.c.mul_into(&zt, &mut cz);
        let e = (0..zu.len()).fold(0.0f64, |m, i| m.max((lhs[i] + gz[i] + cz[i] - vu[i]).abs()));
        assert!(e < 1e-10 * vu.iter().fold(0.0f64, |m, x| m.max(x.abs())), "{e:e}");
        assert!(vp.iter().zip(&zp).map(|(a, b)| a * b).sum::<f64>() < 0.0);
        // K z_T = v_T.
        let mut local = vec![0usize; n];
        for part in &sp.idx {
            for (j, i) in part.iter().enumerate() {
                local[*i] = j;
            }
        }
        let k = super::block_of(&sys.a, &sys.block, &local, [zu.len(), zp.len(), zt.len()], 2, 2);
        let mut kz = vec![0.0; zt.len()];
        k.mul_into(&zt, &mut kz);
        assert!(kz.iter().zip(&vt).all(|(a, b)| (a - b).abs() < 1e-10));
    }

    #[test]
    fn auto_stays_direct_for_small_models_and_falls_back_when_gmres_fails() {
        let sys = system(false, true, false, false, false);
        let mut auto = Auto::new(Choice::Auto);
        auto.structure(&Blocks { block: &sys.block, mass: &sys.mass, nnz: sys.a.nnz(), three: false });
        assert!(!auto.wants_pressure() && auto.name() == "sparse direct LU");
        let want = auto.solve(&sys.a, &sys.b).unwrap();
        assert_eq!(auto.report(), LinearReport::default());
        // Iterative, with too few iterations allowed: the direct solver steps in, and says so.
        let mut it = Iterative::new(Options { max_iter: 2, ..Default::default() });
        it.structure(&Blocks { block: &sys.block, mass: &sys.mass, nnz: sys.a.nnz(), three: false });
        let x = it.solve(&sys.a, &sys.b).unwrap();
        assert!(agree(&x, &want) < 1e-12 && it.report().fallbacks == 1 && it.report().failed == 1);
        // Too large to fall back: an error in words.
        let mut it = Iterative::new(Options { max_iter: 2, fallback_max: 10, ..Default::default() });
        it.structure(&Blocks { block: &sys.block, mass: &sys.mass, nnz: sys.a.nnz(), three: false });
        let e = it.solve(&sys.a, &sys.b).unwrap_err();
        assert!(e.contains("did not converge") && e.contains("too large"), "{e}");
    }

    #[test]
    fn auto_goes_by_the_direct_solvers_memory_as_well_as_the_count() {
        // The estimate: the measured cavity points, rising faster than the nonzeros.
        assert!((direct_bytes(3_530_000) - 2.16e9).abs() < 1e7);
        assert!((direct_bytes(7_430_000) / 5.7e9 - 1.0).abs() < 0.03);
        let mut auto = Auto::new(Choice::Auto);
        auto.available = Some(16e9);
        assert!(!auto.wants_iterative(120_000, 3_500_000) && auto.wants_iterative(300_001, 8_700_000));
        // On a computer with 2 GB free, a model of 120 000 unknowns goes iterative; a small one stays direct.
        let mut auto = Auto::new(Choice::Auto);
        auto.available = Some(2e9);
        assert!(auto.wants_iterative(120_000, 3_500_000));
        let mut auto = Auto::new(Choice::Auto);
        auto.available = Some(2e9);
        assert!(!auto.wants_iterative(9_000, 250_000));
        // Asked for, either one whatever the size.
        assert!(!Auto::new(Choice::Direct).wants_iterative(5_000_000, 1));
        assert!(Auto::new(Choice::Iterative).wants_iterative(10, 1));
    }
}
