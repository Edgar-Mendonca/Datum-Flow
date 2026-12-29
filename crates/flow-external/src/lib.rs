//! Datum Flow's engine: outside solvers, each a separate program the person installs (0.2.13:
//! SU2; 0.2.14: OpenFOAM). Datum Flow writes the program's input files from the model and its
//! mesh, runs the program as its own process (never linked, never bundled), and reads the files it
//! writes back onto Datum Flow's own mesh, so the usual views, values and report work on its answer.
//!
//! What every outside solver shares lives here: the runner (lines streamed, a time limit, stop),
//! writing a case's files, and putting an answer at Datum Flow's nodes into its unknowns.

pub mod openfoam;
pub mod su2;

use flow_mesh::Mesh;
use flow_solve::assemble::{assemble, Load};
use flow_solve::{Dofs, Setup, State};
use std::io::BufRead;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// How a run of a program ended.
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

/// The most of a log kept in memory (bytes); past it, only lines `keep` asks for are kept.
const LOG_BYTES: usize = 8 << 20;

/// Run `cmd` (named `name` in messages). Every line it prints goes to `on_line`, which stops it by
/// returning false; past `limit` it is stopped. Once the log is long, lines for which `routine`
/// says true (residuals) are no longer kept.
pub fn run_command(name: &str, mut cmd: Command, limit: Duration, routine: &dyn Fn(&str) -> bool, on_line: &mut dyn FnMut(&str) -> bool) -> Result<Outcome, String> {
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window for the separate program.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("{name} could not be started from {}: {e}", cmd.get_program().to_string_lossy()))?;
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
                if o.log.len() < LOG_BYTES || !routine(&line) {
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
    let status = child.wait().map_err(|e| format!("{name} could not be watched: {e}"))?;
    for r in readers {
        let _ = r.join();
    }
    o.code = status.code();
    o.seconds = t0.elapsed().as_secs_f64();
    Ok(o)
}

/// Write a case's files (names may hold folders, such as `system/controlDict`) into `dir`.
pub fn write_files(dir: &Path, files: &[(String, String)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("The folder {} could not be made: {e}", dir.display()))?;
    for (name, text) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("The folder {} could not be made: {e}", parent.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("{name} could not be written in {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// A folder of its own for one run, in the system's temporary folder.
pub fn temp_folder(what: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("datum-flow-{what}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)))
}

/// An outside solver's answer at Datum Flow's nodes, in the nodes' order.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub xy: Vec<[f64; 2]>,
    pub p: Vec<f64>,
    pub u: Vec<[f64; 2]>,
}

/// An answer at the nodes as Datum Flow's unknowns on the same mesh: velocities at every node,
/// pressures at the corners; values Datum Flow holds fixed (walls, inlets) are its own, and in a
/// closed region the pressure is shifted to Datum Flow's level (zero at the pinned corner). The
/// residual of Datum Flow's equations at that state gives the reactions, so forces are worked out
/// as for its own answers.
pub fn onto(mesh: &Mesh, setup: &Setup, f: &Field) -> (State, Vec<f64>, Vec<f64>, Dofs) {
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

/// "10⁸": ten to a whole power, in superscript digits.
pub fn ten_to(x: f64) -> String {
    let sup = |c: char| match c { '-' => '⁻', '0' => '⁰', '1' => '¹', '2' => '²', '3' => '³', '4' => '⁴', '5' => '⁵', '6' => '⁶', '7' => '⁷', '8' => '⁸', '9' => '⁹', c => c };
    if x.is_finite() { format!("10{}", format!("{:.0}", x).chars().map(sup).collect::<String>()) } else { "—".into() }
}
