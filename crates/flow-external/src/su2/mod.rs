//! SU2 as a separate program (0.2.13). SU2 (su2code.github.io) is an open-source flow solver under
//! the LGPL; Datum Flow never links it, bundles it or copies it. The person installs SU2 and Datum
//! Flow finds `SU2_CFD` under Options, in `DATUM_SU2`, or on the PATH; writes the case (`case`),
//! runs SU2 as its own process with a time limit, following its residuals as it prints them, and
//! reads its answer back onto Datum Flow's mesh (`read`), node for node.
//!
//! The answer then goes through Datum Flow's own results code: fields, probes, lines, values. Forces
//! and flows are worked out from SU2's velocities and pressures with Datum Flow's equations (the
//! residual at the walls' nodes, as for its own answers); SU2's own surface forces, from its
//! history file, are kept beside them as a cross-check.

pub mod case;
pub mod read;

use flow_core::model::Model;
use flow_mesh::Mesh;
use flow_solve::assemble::{assemble, Load};
use flow_solve::{Dofs, Row, Setup, Solved, State, Stats};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub use case::{check, Case};

const NOT_FOUND: &str = "SU2 was not found. SU2 is a free flow solver you install yourself (from su2code.github.io, or its releases on github.com/su2code/SU2); Datum Flow runs its SU2_CFD as a separate program and never includes it. Install it and put it on the PATH, or set where SU2_CFD is under File › Options › SU2.";

/// The file name of SU2's solver.
pub fn exe_name() -> &'static str {
    if cfg!(windows) { "SU2_CFD.exe" } else { "SU2_CFD" }
}

/// Where SU2_CFD is: the path set under Options (when not empty), then `DATUM_SU2`, then the PATH.
pub fn find(setting: &str) -> Result<PathBuf, String> {
    let setting = setting.trim();
    if !setting.is_empty() {
        let p = PathBuf::from(setting);
        // A folder: SU2_CFD inside it, or in its bin folder.
        let p = if p.is_dir() { [p.join(exe_name()), p.join("bin").join(exe_name())].into_iter().find(|q| q.is_file()).unwrap_or(p) } else { p };
        return if p.is_file() { Ok(p) } else { Err(format!("SU2 was not found at {setting} (File › Options › SU2). Set the path to {}, or leave it empty to look on the PATH.", exe_name())) };
    }
    if let Ok(p) = std::env::var("DATUM_SU2") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join(exe_name())).find(|p| p.is_file())).ok_or_else(|| NOT_FOUND.to_string())
}

/// SU2 found and asked its version.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub exe: PathBuf,
    pub version: String,
}

/// Find SU2 and ask it its version (`SU2_CFD --help`, which prints it first).
pub fn locate(setting: &str) -> Result<Program, String> {
    let exe = find(setting)?;
    let dir = std::env::temp_dir();
    let out = run(&exe, &["--help"], &dir, Duration::from_secs(30), &mut |_| true)?;
    let version = read::version(&out.log).ok_or_else(|| format!("{} did not say it is SU2 (its first lines: {}).", exe.display(), read::tail(&out.log)))?;
    Ok(Program { exe, version })
}

/// How a run of the program ended.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// What it printed (its output and errors, as they came).
    pub log: String,
    /// `on_line` asked it to stop.
    pub stopped: bool,
    /// It ran past the time limit and was stopped.
    pub timed_out: bool,
    /// Its exit code (None when it was stopped or killed).
    pub code: Option<i32>,
    pub seconds: f64,
}

/// The most of the log kept in memory (bytes); past it, lines of residuals are left out.
const LOG_BYTES: usize = 8 << 20;

/// Run `exe` with `args` in `dir`. Every line it prints goes to `on_line`, which stops it by
/// returning false; past `limit` it is stopped.
pub fn run(exe: &Path, args: &[&str], dir: &Path, limit: Duration, on_line: &mut dyn FnMut(&str) -> bool) -> Result<Outcome, String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args).current_dir(dir).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window for the separate program.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("SU2 could not be started from {}: {e}", exe.display()))?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let mut readers = vec![];
    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || for l in std::io::BufReader::new(out).lines().map_while(Result::ok) { if tx.send(l).is_err() { break; } }));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || for l in std::io::BufReader::new(err).lines().map_while(Result::ok) { if tx.send(l).is_err() { break; } }));
    }
    drop(tx);
    let t0 = Instant::now();
    let mut o = Outcome::default();
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                if o.log.len() < LOG_BYTES || read::screen_line(&line).is_none() {
                    o.log.push_str(&line);
                    o.log.push('\n');
                }
                if !o.stopped && !o.timed_out && !on_line(&line) {
                    o.stopped = true;
                    let _ = child.kill();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if !o.stopped && !o.timed_out && t0.elapsed() > limit {
            o.timed_out = true;
            let _ = child.kill();
        }
    }
    let status = child.wait().map_err(|e| format!("SU2 could not be watched: {e}"))?;
    for r in readers {
        let _ = r.join();
    }
    o.code = status.code();
    o.seconds = t0.elapsed().as_secs_f64();
    Ok(o)
}

/// Write a case's files into `dir`.
pub fn write(dir: &Path, c: &Case) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("The folder {} could not be made: {e}", dir.display()))?;
    for (name, text) in &c.files {
        std::fs::write(dir.join(name), text).map_err(|e| format!("{name} could not be written in {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// SU2's answer as Datum Flow's unknowns on the same mesh: velocities at every node, pressures at
/// the corners; values Datum Flow holds fixed (walls, inlets) are its own, and in a closed region
/// the pressure is shifted to Datum Flow's level (zero at the pinned corner). The residual of
/// Datum Flow's equations at that state gives the reactions, so forces are worked out as for its
/// own answers.
pub fn onto(mesh: &Mesh, setup: &Setup, f: &read::Field) -> (State, Vec<f64>, Vec<f64>, Dofs) {
    let d = Dofs::of(mesh, false);
    let mut x = vec![0.0; d.n()];
    for (n, u) in f.u.iter().enumerate() {
        x[d.u(n, 0)] = u[0];
        x[d.u(n, 1)] = u[1];
    }
    for (k, v) in setup.vel.iter().enumerate() {
        if let Some(v) = v {
            x[k] = *v;
        }
    }
    let shift = setup.pin.map(|k| f.p[k]).unwrap_or(0.0);
    for c in 0..d.nv {
        x[d.p(c)] = f.p[c] - shift;
    }
    let residual = assemble(mesh, setup, d, &x, Load(1.0), false, None);
    (State::from_vec(d, &x), x, residual, d)
}

/// What SU2 found, on Datum Flow's mesh.
#[derive(Clone, Debug)]
pub struct Answer {
    pub solved: Solved,
    /// SU2's version.
    pub version: String,
    /// What SU2 printed.
    pub log: String,
    /// SU2's own force on each wall (boundary id; N per metre of depth: x, y), from its history.
    pub forces: Vec<(u32, [f64; 2])>,
    pub iterations: u32,
}

/// "10⁸": ten to a whole power, in superscript digits.
fn ten_to(x: f64) -> String {
    let sup = |c: char| match c { '-' => '⁻', '0' => '⁰', '1' => '¹', '2' => '²', '3' => '³', '4' => '⁴', '5' => '⁵', '6' => '⁶', '7' => '⁷', '8' => '⁸', '9' => '⁹', c => c };
    if x.is_finite() { format!("10{}", format!("{:.0}", x).chars().map(sup).collect::<String>()) } else { "—".into() }
}

fn row(iter: u32, v: &[f64]) -> Row {
    // SU2 prints log10 of each residual relative to its largest; the window plots the values.
    let e = |i: usize| v.get(i).map(|x| 10f64.powf(*x)).unwrap_or(f64::NAN);
    Row { iter, kind: "SU2", load: 1.0, momentum: e(1).max(e(2)), continuity: e(0), energy: 0.0 }
}

/// Solve a model with SU2 on Datum Flow's mesh: write the case into `folder` (or a temporary
/// folder, removed after), run SU2, read its answer back. `on` hears each iteration and stops the
/// run by returning false (the answer SU2 last wrote is then read).
pub fn solve(m: &Model, mesh: &Mesh, setup: &Setup, su2: &Program, folder: Option<&Path>, on: &mut dyn FnMut(&Row) -> bool) -> Result<Answer, String> {
    let c = case::case(m, mesh, setup)?;
    let temp = folder.is_none();
    let dir = match folder {
        Some(f) => f.to_path_buf(),
        None => std::env::temp_dir().join(format!("datum-flow-su2-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0))),
    };
    // Nothing from an earlier run is read by mistake.
    for old in ["restart_flow.csv", "history.csv"] {
        let _ = std::fs::remove_file(dir.join(old));
    }
    let result = (|| {
        write(&dir, &c)?;
        let mut rows: Vec<Row> = vec![];
        let limit = Duration::from_secs_f64(m.solver.su2.limit);
        let out = run(&su2.exe, &["case.cfg"], &dir, limit, &mut |line| match read::screen_line(line) {
            Some((it, v)) => {
                let r = row(it + 1, &v);
                rows.push(r);
                on(&r)
            }
            None => true,
        })?;
        let ended = || if out.stopped { "it was stopped".to_string() } else if out.timed_out { format!("it ran past its time limit of {:.0} s", m.solver.su2.limit) } else { format!("exit status {}", out.code.map(|c| c.to_string()).unwrap_or_else(|| "none".into())) };
        let text = std::fs::read_to_string(dir.join("restart_flow.csv")).map_err(|_| format!("SU2 wrote no answer ({}): {}", ended(), read::tail(&out.log)))?;
        let span = m.bounds().map(|b| (b[2] - b[0]).hypot(b[3] - b[1])).unwrap_or(1.0);
        let field = read::restart(&text, &mesh.nodes, 1e-9 * span.max(1e-300))?;
        let walls: Vec<String> = c.markers.iter().filter(|k| m.boundary(k.0).is_some_and(|b| matches!(b.kind, flow_core::model::BcKind::Wall { .. }))).map(|k| k.1.clone()).collect();
        let hist = std::fs::read_to_string(dir.join("history.csv")).ok().and_then(|t| read::history(&t, &walls).ok()).unwrap_or_default();
        let forces = hist.forces.iter().filter_map(|(name, f)| c.markers.iter().find(|k| &k.1 == name).map(|k| (k.0, [f[0] * m.physics.depth, f[1] * m.physics.depth]))).collect();
        let iterations = rows.last().map(|r| r.iter).unwrap_or(hist.iterations);
        let fell = rows.last().map(|r| -r.worst().log10()).unwrap_or(f64::NAN);
        let converged = read::converged(&out.log) && !out.stopped && !out.timed_out;
        let message = if converged {
            format!("Solved by SU2 {} (a separate program) in {iterations} iterations: every residual fell by at least {}. Its answer is shown on Datum Flow's mesh, node for node.", su2.version, ten_to(m.solver.su2.orders))
        } else if out.stopped {
            format!("Stopped. The answer shown is the last SU2 {} wrote (it writes one every 250 iterations); its residuals had fallen by about {} after {iterations} iterations.", su2.version, ten_to(fell))
        } else if out.timed_out {
            format!("SU2 {} was stopped at its time limit of {:.0} s (Solver settings › SU2) after {iterations} iterations, its residuals fallen by about {}: the answer shown is the last it wrote, not converged.", su2.version, m.solver.su2.limit, ten_to(fell))
        } else if out.code != Some(0) {
            format!("SU2 {} ended with an error ({}): {}. The answer shown is the last it wrote.", su2.version, ended(), read::tail(&out.log))
        } else {
            format!("SU2 {} ran its {} iterations without converging (its residuals fell by about {}, not {}): the answer shown is its last.", su2.version, m.solver.su2.iterations, ten_to(fell), ten_to(m.solver.su2.orders))
        };
        let (state, x, residual, dofs) = onto(mesh, setup, &field);
        let stats = Stats { unknowns: 3 * mesh.nodes.len(), nonzeros: 0, seconds: out.seconds, linear_solver: "SU2", steps: 0, linear_iterations: 0, linear_solves: 0, threads: 1 };
        let solved = Solved { state, x, residual, dofs, converged, stopped: out.stopped, history: rows, message, stats };
        Ok(Answer { solved, version: su2.version.clone(), log: out.log, forces, iterations })
    })();
    if temp {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

#[cfg(test)]
mod tests;
