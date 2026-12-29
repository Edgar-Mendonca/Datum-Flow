//! OpenFOAM as a separate program (0.2.14). OpenFOAM (openfoam.com, openfoam.org) is an
//! open-source finite-volume toolbox under the GPL; Datum Flow never links it, bundles it or
//! copies it. The person installs OpenFOAM and Datum Flow finds it under Options, in
//! `DATUM_OPENFOAM`, on the PATH, or in the usual install folders; writes the case (`case`), runs
//! its steady incompressible solver as its own process with a time limit, following its residuals
//! as it prints them, and reads its answer back (`read`) onto Datum Flow's mesh.
//!
//! OpenFOAM keeps one value per cell. The cells are the four straight triangles of every element
//! (one layer of prisms), so every Datum Flow node is a corner of cells around it: its value is a
//! least-squares fit of a quadratic through the centres of the cells near it (and the faces of the
//! boundaries OpenFOAM held fixed), taken at the node. The answer then goes through Datum Flow's
//! own results code; forces and flows are worked out from it with Datum Flow's equations, and
//! OpenFOAM's own force on each wall (its `forces` function object) is kept beside them.

pub mod case;
pub mod read;

use crate::{onto, Field, Outcome};
use flow_core::model::{BcKind, Model};
use flow_mesh::Mesh;
use flow_solve::{Row, Setup, Solved, Stats};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub use case::{check, Case};

const NOT_FOUND: &str = "OpenFOAM was not found. OpenFOAM is a free flow solver you install yourself (from openfoam.com or openfoam.org; on Windows, in WSL); Datum Flow runs its solver as a separate program and never includes it. Install it, then set its etc/bashrc (or its folder) under File › Options › OpenFOAM, or put simpleFoam on the PATH.";

/// How OpenFOAM's programs are started.
#[derive(Clone, Debug, PartialEq)]
pub enum How {
    /// The programs in this folder, run as they are (their environment already set).
    Direct(PathBuf),
    /// Through bash, after sourcing this `etc/bashrc` (which sets OpenFOAM's environment).
    Bashrc(PathBuf),
    /// On Windows, through WSL: bash inside WSL, after sourcing this `etc/bashrc` (a Linux path).
    Wsl(String),
}

/// OpenFOAM found: how to start it, its version, and its steady solver.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub how: How,
    pub version: String,
    /// `simpleFoam`, or `foamRun` (with `-solver incompressibleFluid`) where the release has it.
    pub solver: String,
    /// The program that runs function objects on an answer: `postProcess`, or `foamPostProcess`.
    pub post: String,
}

impl Program {
    /// Where it is, for messages.
    pub fn place(&self) -> String {
        match &self.how {
            How::Direct(d) => d.display().to_string(),
            How::Bashrc(r) => r.display().to_string(),
            How::Wsl(r) => format!("{r} (in WSL)"),
        }
    }
    /// The solver's arguments.
    pub fn args(&self) -> Vec<&str> {
        if self.solver == "foamRun" { vec!["-solver", "incompressibleFluid"] } else { vec![] }
    }
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// Sources the bashrc ($0), then runs the program and arguments given. The bashrc is sourced with
/// no arguments of its own (it would read them as settings) and its output dropped.
const SOURCED: &str = r#"rc="$0"; app=("$@"); set --; . "$rc" >/dev/null 2>&1 </dev/null; exec "${app[@]}""#;
/// The same inside WSL, first moving to the case folder given as a Windows path ($1).
const SOURCED_WSL: &str = r#"rc="$0"; cd "$(wslpath -u "$1")" || exit 9; shift; app=("$@"); set --; . "$rc" >/dev/null 2>&1 </dev/null; exec "${app[@]}""#;
/// Finds the version and the steady solver once OpenFOAM's environment is set.
const PROBE: &str = r#"echo "DATUM_VERSION=$WM_PROJECT_VERSION"; if command -v foamPostProcess >/dev/null 2>&1; then echo DATUM_POST=foamPostProcess; fi; if command -v foamRun >/dev/null 2>&1; then echo DATUM_SOLVER=foamRun; exec foamRun -help; else echo DATUM_SOLVER=simpleFoam; exec simpleFoam -help; fi"#;

/// A command running OpenFOAM's `app` with `args` in the case folder `dir`.
pub fn command(how: &How, app: &str, args: &[&str], dir: &Path) -> Command {
    match how {
        How::Direct(bin) => {
            let mut c = Command::new(bin.join(exe(app)));
            c.args(args).current_dir(dir);
            c
        }
        How::Bashrc(rc) => {
            let mut c = Command::new("bash");
            c.arg("-c").arg(SOURCED).arg(rc).arg(app).args(args).current_dir(dir);
            c
        }
        How::Wsl(rc) => {
            let mut c = Command::new("wsl.exe");
            c.args(["-e", "bash", "-c", SOURCED_WSL, rc]).arg(dir).arg(app).args(args);
            c
        }
    }
}

/// The bashrc of an install from one of its program folders: `<bin>/../etc`, a packaged
/// `<bin>/../share/openfoam/etc`, or `platforms/<arch>/bin/../../../etc`.
fn bashrc_near(bin: &Path) -> Option<PathBuf> {
    let up = |k: usize| { let mut p = bin.to_path_buf(); for _ in 0..k { p = p.parent()?.to_path_buf(); } Some(p) };
    [up(1).map(|p| p.join("etc/bashrc")), up(1).map(|p| p.join("share/openfoam/etc/bashrc")), up(3).map(|p| p.join("etc/bashrc"))].into_iter().flatten().find(|p| p.is_file())
}

/// How to start the OpenFOAM a path names: its `etc/bashrc`, its folder, a solver program
/// (`simpleFoam`, `foamRun`) or the folder of one. On Windows a Linux path (`/…`) is a bashrc in WSL.
pub fn resolve(path: &Path) -> Option<How> {
    let s = path.to_string_lossy();
    if cfg!(windows) && s.starts_with('/') {
        let rc = if s.ends_with("bashrc") { s.to_string() } else { format!("{}/etc/bashrc", s.trim_end_matches('/')) };
        return Some(How::Wsl(rc));
    }
    let solver = |d: &Path| ["simpleFoam", "foamRun"].iter().any(|n| d.join(exe(n)).is_file());
    let from_bin = |bin: &Path| -> How {
        // A program folder: its environment is set already, or its install's bashrc sets it.
        if std::env::var_os("WM_PROJECT_DIR").is_some() || cfg!(windows) { return How::Direct(bin.to_path_buf()); }
        bashrc_near(bin).map(How::Bashrc).unwrap_or_else(|| How::Direct(bin.to_path_buf()))
    };
    if path.is_dir() {
        for rc in [path.join("etc/bashrc"), path.join("bashrc")] {
            if rc.is_file() && !cfg!(windows) { return Some(How::Bashrc(rc)); }
        }
        return [path.to_path_buf(), path.join("bin")].into_iter().find(|d| solver(d)).map(|d| from_bin(&d));
    }
    if !path.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_string();
    if name.starts_with("simpleFoam") || name.starts_with("foamRun") {
        return path.parent().map(from_bin);
    }
    (!cfg!(windows)).then(|| How::Bashrc(path.to_path_buf()))
}

/// The usual install folders' bashrc files (Linux packages of both OpenFOAM releases, and builds
/// in the home folder), newest name last.
fn usual() -> Vec<PathBuf> {
    if cfg!(windows) { return vec![]; }
    let mut found = vec![];
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let roots = [Some(PathBuf::from("/usr/lib/openfoam")), Some(PathBuf::from("/opt")), Some(PathBuf::from("/usr/share")), home.map(|h| h.join("OpenFOAM"))];
    for root in roots.into_iter().flatten() {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for d in rd.flatten() {
            let n = d.file_name().to_string_lossy().to_lowercase();
            if n.starts_with("openfoam") {
                let rc = d.path().join("etc/bashrc");
                if rc.is_file() { found.push(rc); }
            }
        }
    }
    found.sort();
    found
}

/// Where OpenFOAM is: the path set under Options (when not empty), then `DATUM_OPENFOAM`, then a
/// solver on the PATH, then the usual install folders.
pub fn find(setting: &str) -> Result<How, String> {
    let setting = setting.trim();
    if !setting.is_empty() {
        return resolve(Path::new(setting)).ok_or_else(|| format!("OpenFOAM was not found at {setting} (File › Options › OpenFOAM). Set the path to its etc/bashrc, its folder, or its simpleFoam, or leave it empty to look on the PATH."));
    }
    if let Some(h) = std::env::var_os("DATUM_OPENFOAM").and_then(|p| resolve(Path::new(&p))) {
        return Ok(h);
    }
    let on_path = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).find(|d| ["simpleFoam", "foamRun"].iter().any(|n| d.join(exe(n)).is_file())));
    if let Some(h) = on_path.and_then(|d| resolve(&d)) {
        return Ok(h);
    }
    usual().pop().map(How::Bashrc).ok_or_else(|| NOT_FOUND.to_string())
}

/// Find OpenFOAM and ask it its version and steady solver (by starting the solver's `-help`).
pub fn locate(setting: &str) -> Result<Program, String> {
    let how = find(setting)?;
    let dir = std::env::temp_dir();
    let probe = match &how {
        How::Direct(bin) => {
            let solver = if bin.join(exe("foamRun")).is_file() { "foamRun" } else { "simpleFoam" };
            let out = crate::run_command("OpenFOAM", command(&how, solver, &["-help"], &dir), Duration::from_secs(60), &|_| false, &mut |_| true)?;
            let post = if bin.join(exe("foamPostProcess")).is_file() { "foamPostProcess" } else { "postProcess" };
            (out, solver.to_string(), post, std::env::var("WM_PROJECT_VERSION").ok())
        }
        How::Bashrc(rc) => {
            let out = crate::run_command("OpenFOAM", command(&how, "bash", &["-c", PROBE], &dir), Duration::from_secs(60), &|_| false, &mut |_| true)?;
            let solver = if out.log.contains("DATUM_SOLVER=foamRun") { "foamRun" } else { "simpleFoam" };
            let post = if out.log.contains("DATUM_POST=foamPostProcess") { "foamPostProcess" } else { "postProcess" };
            (out, solver.to_string(), post, std::fs::read_to_string(rc).ok().and_then(|t| read::bashrc_version(&t)))
        }
        How::Wsl(_) => {
            let out = crate::run_command("OpenFOAM", command(&how, "bash", &["-c", PROBE], &dir), Duration::from_secs(120), &|_| false, &mut |_| true)?;
            let solver = if out.log.contains("DATUM_SOLVER=foamRun") { "foamRun" } else { "simpleFoam" };
            let post = if out.log.contains("DATUM_POST=foamPostProcess") { "foamPostProcess" } else { "postProcess" };
            (out, solver.to_string(), post, None)
        }
    };
    let (out, solver, post, known) = probe;
    if !out.log.contains("Usage:") {
        return Err(format!("OpenFOAM's {solver} could not be started from {}: {}", match &how { How::Direct(d) => d.display().to_string(), How::Bashrc(r) => r.display().to_string(), How::Wsl(r) => r.clone() }, read::tail(&out.log)));
    }
    let version = read::version(&out.log).or(known).unwrap_or_else(|| "(version not known)".into());
    Ok(Program { how, version, solver, post: post.to_string() })
}

/// Write a case's files into `dir`.
pub fn write(dir: &Path, c: &Case) -> Result<(), String> {
    crate::write_files(dir, &c.files)
}

/// What OpenFOAM found, on Datum Flow's mesh.
#[derive(Clone, Debug)]
pub struct Answer {
    pub solved: Solved,
    /// OpenFOAM's version.
    pub version: String,
    /// What OpenFOAM printed.
    pub log: String,
    /// OpenFOAM's own force on each wall (boundary id; N over the model's depth: x, y), from its
    /// `forces` function object.
    pub forces: Vec<(u32, [f64; 2])>,
    pub iterations: u32,
}

fn row(it: &read::Iteration) -> Row {
    Row { iter: it.iter, kind: "OpenFOAM", load: 1.0, momentum: it.momentum, continuity: it.continuity, energy: 0.0, turbulence: 0.0 }
}

/// The time folders of a case (their names are numbers), as (time, name).
fn times(dir: &Path) -> Vec<(f64, String)> {
    let mut t: Vec<(f64, String)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|d| d.path().is_dir())
        .filter_map(|d| { let n = d.file_name().to_string_lossy().to_string(); n.parse::<f64>().ok().filter(|t| t.is_finite()).map(|t| (t, n)) })
        .collect();
    t.sort_by(|a, b| a.0.total_cmp(&b.0));
    t
}

/// Clear what an earlier run left in a case folder: its time folders (but 0), its function
/// objects' output, its log. Nothing else is touched.
fn clear(dir: &Path) {
    for (t, name) in times(dir) {
        if t != 0.0 {
            let _ = std::fs::remove_dir_all(dir.join(name));
        }
    }
    let _ = std::fs::remove_dir_all(dir.join("postProcessing"));
}

/// OpenFOAM's own force on a wall patch: the last line of its `forces` function object's file
/// (`postProcessing/forces_<patch>/<start time>/force.dat` or `forces.dat`).
fn own_force(dir: &Path, patch: &str) -> Option<[f64; 3]> {
    let base = dir.join("postProcessing").join(format!("forces_{patch}"));
    let (_, start) = times(&base).into_iter().next()?;
    ["force.dat", "forces.dat"].iter().find_map(|f| std::fs::read_to_string(base.join(&start).join(f)).ok()).and_then(|t| read::force(&t))
}

/// The answer at every node from OpenFOAM's cell values: at each node, a weighted least-squares
/// quadratic through the centres of the cells near it (the cells it is a corner of, and theirs,
/// widened until there are enough), with the boundary faces where OpenFOAM held the velocity
/// (walls, inlets) or the pressure (outlets) as points of the fit too; taken at the node.
pub fn to_nodes(mesh: &Mesh, pm: &case::PolyMesh, u: &[[f64; 2]], p: &[f64], fixed_u: &[(usize, [f64; 2])], fixed_p: &[(usize, f64)]) -> Field {
    let n = mesh.nodes.len();
    let mut node_cells: Vec<Vec<usize>> = vec![vec![]; n];
    for (c, t) in pm.cells.iter().enumerate() {
        for &k in t {
            node_cells[k].push(c);
        }
    }
    let mut node_faces_u: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, (f, _)) in fixed_u.iter().enumerate() {
        for &k in &pm.faces[*f][..2] {
            node_faces_u[k].push(i);
        }
    }
    let mut node_faces_p: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, (f, _)) in fixed_p.iter().enumerate() {
        for &k in &pm.faces[*f][..2] {
            node_faces_p[k].push(i);
        }
    }
    let centres: Vec<[f64; 2]> = (0..pm.cells.len()).map(|c| pm.centre(c)).collect();
    let mut field = Field { xy: mesh.nodes.clone(), p: vec![0.0; n], u: vec![[0.0; 2]; n] };
    let mut near: Vec<usize> = vec![];
    let mut mark = vec![usize::MAX; pm.cells.len()];
    for (k, at) in mesh.nodes.iter().enumerate() {
        // The cells round the node, then the cells round their corners, until there are enough.
        near.clear();
        for &c in &node_cells[k] {
            if mark[c] != k { mark[c] = k; near.push(c); }
        }
        let mut from = 0;
        while near.len() < 12 && from < near.len() {
            let to = near.len();
            for i in from..to {
                for &q in &pm.cells[near[i]] {
                    for &c in &node_cells[q] {
                        if mark[c] != k { mark[c] = k; near.push(c); }
                    }
                }
            }
            from = to;
        }
        // The fixed faces at the corners of those cells.
        let mut corners: Vec<usize> = near.iter().flat_map(|&c| pm.cells[c]).collect();
        corners.sort_unstable();
        corners.dedup();
        let mut fu: Vec<usize> = corners.iter().flat_map(|&q| node_faces_u[q].iter().copied()).collect();
        fu.sort_unstable();
        fu.dedup();
        let mut fp: Vec<usize> = corners.iter().flat_map(|&q| node_faces_p[q].iter().copied()).collect();
        fp.sort_unstable();
        fp.dedup();
        let pts_u: Vec<([f64; 2], [f64; 2])> = near.iter().map(|&c| (centres[c], u[c])).chain(fu.iter().map(|&i| (pm.face_centre(fixed_u[i].0), fixed_u[i].1))).collect();
        let pts_p: Vec<([f64; 2], [f64; 2])> = near.iter().map(|&c| (centres[c], [p[c], 0.0])).chain(fp.iter().map(|&i| (pm.face_centre(fixed_p[i].0), [fixed_p[i].1, 0.0]))).collect();
        field.u[k] = fit(*at, &pts_u);
        field.p[k] = fit(*at, &pts_p)[0];
    }
    field
}

/// A weighted least-squares fit through `pts` (place, two values), taken at `at`: a quadratic where
/// the points allow it, else a plane, else their weighted mean. Weights fall with the distance squared.
pub fn fit(at: [f64; 2], pts: &[([f64; 2], [f64; 2])]) -> [f64; 2] {
    let h2 = pts.iter().map(|(x, _)| (x[0] - at[0]).powi(2) + (x[1] - at[1]).powi(2)).fold(0.0, f64::max).max(1e-300);
    let h = h2.sqrt();
    for terms in [6usize, 3] {
        if pts.len() < terms + 2 {
            continue;
        }
        let mut a = [[0.0f64; 6]; 6];
        let mut b = [[0.0f64; 2]; 6];
        for (x, v) in pts {
            let (dx, dy) = ((x[0] - at[0]) / h, (x[1] - at[1]) / h);
            let w = 1.0 / (dx * dx + dy * dy + 1e-2);
            let phi = [1.0, dx, dy, dx * dx, dx * dy, dy * dy];
            for i in 0..terms {
                for j in 0..terms {
                    a[i][j] += w * phi[i] * phi[j];
                }
                b[i][0] += w * phi[i] * v[0];
                b[i][1] += w * phi[i] * v[1];
            }
        }
        if let Some(c) = solve_small(&mut a, &mut b, terms) {
            return c;
        }
    }
    let (mut s, mut w) = ([0.0; 2], 0.0);
    for (x, v) in pts {
        let ww = 1.0 / ((x[0] - at[0]).powi(2) + (x[1] - at[1]).powi(2) + 1e-2 * h2);
        s[0] += ww * v[0];
        s[1] += ww * v[1];
        w += ww;
    }
    if w > 0.0 { [s[0] / w, s[1] / w] } else { [0.0; 2] }
}

/// Gaussian elimination with partial pivoting on the first `n` rows; the first unknown, or None
/// when the system is close to singular (the points do not support the fit).
fn solve_small(a: &mut [[f64; 6]; 6], b: &mut [[f64; 2]; 6], n: usize) -> Option<[f64; 2]> {
    let scale = (0..n).map(|i| a[i][i].abs()).fold(0.0, f64::max);
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-10 * scale {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for r in col + 1..n {
            let f = a[r][col] / a[col][col];
            let pivot = a[col];
            for (x, p) in a[r][col..n].iter_mut().zip(&pivot[col..n]) {
                *x -= f * p;
            }
            b[r][0] -= f * b[col][0];
            b[r][1] -= f * b[col][1];
        }
    }
    let mut x = [[0.0f64; 2]; 6];
    for r in (0..n).rev() {
        let mut s = b[r];
        for c in r + 1..n {
            s[0] -= a[r][c] * x[c][0];
            s[1] -= a[r][c] * x[c][1];
        }
        x[r] = [s[0] / a[r][r], s[1] / a[r][r]];
    }
    Some(x[0])
}

/// Boundary faces where the case holds the velocity (face, value).
pub type FixedU = Vec<(usize, [f64; 2])>;
/// Boundary faces where the case holds the pressure (face, Pa).
pub type FixedP = Vec<(usize, f64)>;

/// The boundary faces where the case holds the velocity (walls, inlets) and the pressure
/// (outlets, kinematic × ρ), with their values, for the fit at the nodes.
pub fn fixed_faces(m: &Model, mesh: &Mesh, setup: &Setup, c: &Case) -> (FixedU, FixedP) {
    let pm = &c.poly;
    let internal = pm.internal();
    let (mut fu, mut fp) = (vec![], vec![]);
    for (patch, (id, _)) in pm.patches.iter().zip(&c.patches) {
        let Some(b) = m.boundary(*id) else { continue };
        for f in patch.start..patch.start + patch.n {
            let (k, half) = pm.on_edge[f - internal];
            match b.kind {
                BcKind::Wall { .. } | BcKind::Inlet { .. } => {
                    let e = &mesh.edges[k];
                    let at = |q: usize| e.n.map(|nd| setup.vel[2 * nd as usize + q].unwrap_or(0.0));
                    fu.push((f, [case::half_mean(at(0), half), case::half_mean(at(1), half)]));
                }
                BcKind::Outlet { pressure } => fp.push((f, pressure)),
                _ => {}
            }
        }
    }
    (fu, fp)
}

/// Solve a model with OpenFOAM on Datum Flow's mesh: write the case into `folder` (or a temporary
/// folder, removed after), run OpenFOAM's steady solver, read its answer back. `on` hears each
/// iteration and stops the run by returning false (the answer OpenFOAM last wrote is then read).
pub fn solve(m: &Model, mesh: &Mesh, setup: &Setup, of: &Program, folder: Option<&Path>, on: &mut dyn FnMut(&Row) -> bool) -> Result<Answer, String> {
    let mut c = case::case(m, mesh, setup)?;
    if of.solver == "foamRun" {
        for f in c.files.iter_mut().filter(|f| f.0.starts_with("system/controlDict")) {
            f.1 = f.1.replace("application     simpleFoam;", "application     foamRun;\nsolver          incompressibleFluid;");
        }
    }
    let temp = folder.is_none();
    let dir = match folder {
        Some(f) => f.to_path_buf(),
        None => crate::temp_folder("openfoam"),
    };
    clear(&dir);
    let name = format!("OpenFOAM {}", of.version);
    let result = (|| {
        write(&dir, &c)?;
        let mut rows: Vec<Row> = vec![];
        let mut follow = read::Follow::default();
        let limit = Duration::from_secs_f64(m.solver.openfoam.limit);
        let out: Outcome = crate::run_command("OpenFOAM", command(&of.how, &of.solver, &of.args(), &dir), limit, &read::routine, &mut |line| match follow.line(line) {
            Some(it) => {
                let r = row(&it);
                rows.push(r);
                on(&r)
            }
            None => true,
        })?;
        let ended = || if out.stopped { "it was stopped".to_string() } else if out.timed_out { format!("it ran past its time limit of {:.0} s", m.solver.openfoam.limit) } else { format!("exit status {}", out.code.map(|c| c.to_string()).unwrap_or_else(|| "none".into())) };
        let _ = std::fs::write(dir.join(format!("log.{}", of.solver)), &out.log);
        let last = times(&dir).into_iter().rfind(|t| t.0 > 0.0).ok_or_else(|| format!("{name} wrote no answer ({}): {}", ended(), read::tail(&out.log)))?;
        let at = dir.join(&last.1);
        let n = c.poly.cells.len();
        let text = |f: &str| std::fs::read_to_string(at.join(f)).map_err(|_| format!("{name} wrote no {f} at {} ({}): {}", last.1, ended(), read::tail(&out.log)));
        let u = read::cells(&text("U")?, n, 3, "velocity (U)")?;
        let p = read::cells(&text("p")?, n, 1, "pressure (p)")?;
        let u: Vec<[f64; 2]> = u.iter().map(|v| [v[0], v[1]]).collect();
        let p: Vec<f64> = p.iter().map(|v| v[0] * m.fluid.rho).collect();
        let (fu, fp) = fixed_faces(m, mesh, setup, &c);
        let field = to_nodes(mesh, &c.poly, &u, &p, &fu, &fp);
        // OpenFOAM's own force on each wall: its forces function object, run on the answer.
        let walls: Vec<&(u32, String)> = c.patches.iter().filter(|k| m.boundary(k.0).is_some_and(|b| matches!(b.kind, BcKind::Wall { .. }))).collect();
        let mut log = out.log.clone();
        let mut forces_note = String::new();
        if !walls.is_empty() {
            let mut args = vec!["-latestTime", "-dict", "system/controlDict.forces"];
            if of.post == "foamPostProcess" { args.extend(of.args()); }
            match crate::run_command("OpenFOAM", command(&of.how, &of.post, &args, &dir), Duration::from_secs(300), &|_| false, &mut |_| true) {
                Ok(o) => {
                    log += &format!("\n// Datum Flow: OpenFOAM's own wall forces ({} {})\n{}", of.post, args.join(" "), o.log);
                    if o.code != Some(0) { forces_note = format!(" OpenFOAM's own wall forces could not be worked out ({}: {}).", of.post, read::tail(&o.log)); }
                }
                Err(e) => forces_note = format!(" OpenFOAM's own wall forces could not be worked out: {e}"),
            }
        }
        let forces: Vec<(u32, [f64; 2])> = walls.iter().filter_map(|k| own_force(&dir, &k.1).map(|f| (k.0, [f[0], f[1]]))).collect();
        let iterations = rows.last().map(|r| r.iter).unwrap_or(last.0 as u32);
        let worst = rows.last().map(|r| r.worst()).unwrap_or(f64::NAN);
        let converged = read::converged(&out.log) && !out.stopped && !out.timed_out;
        let message = if converged {
            format!("Solved by {name} (a separate program) in {iterations} iterations: every residual fell below {:e}. Its answer, one value per cell, is shown on Datum Flow's mesh, fitted at each node.", m.solver.openfoam.residual)
        } else if out.stopped {
            format!("Stopped. The answer shown is the last {name} wrote (it writes one every 250 iterations, at iteration {}); its largest residual was {worst:.1e} after {iterations} iterations.", last.1)
        } else if out.timed_out {
            format!("{name} was stopped at its time limit of {:.0} s (Solver settings › OpenFOAM) after {iterations} iterations, its largest residual {worst:.1e}: the answer shown is the last it wrote, not converged.", m.solver.openfoam.limit)
        } else if out.code != Some(0) {
            format!("{name} ended with an error ({}): {}. The answer shown is the last it wrote.", ended(), read::tail(&out.log))
        } else {
            format!("{name} ran its {} iterations without converging (its largest residual {worst:.1e}, not below {:e}): the answer shown is its last.", m.solver.openfoam.iterations, m.solver.openfoam.residual)
        };
        let message = message + &forces_note;
        let (state, x, residual, dofs) = onto(mesh, setup, &field);
        let stats = Stats { unknowns: 3 * mesh.nodes.len(), nonzeros: 0, seconds: out.seconds, linear_solver: "OpenFOAM", steps: 0, linear_iterations: 0, linear_solves: 0, threads: 1 };
        let solved = Solved { state, x, residual, dofs, converged, stopped: out.stopped, history: rows, message, stats };
        Ok(Answer { solved, version: of.version.clone(), log, forces, iterations })
    })();
    if temp {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

#[cfg(test)]
mod tests;
