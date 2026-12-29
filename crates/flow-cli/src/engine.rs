use flow_core::model::*;
use flow_core::numbers::numbers;
use flow_mesh::{check, Issue, Mesh, Quality};
use flow_post::values::{along, arrows, monitor, sample, Sample, Values};
use flow_post::paths::{self, Across, Path};
use flow_post::{fields, Locator};
use flow_core::pack;
use flow_solve::{march, solve, Auto, Dofs, Hooks, Row, Setup, Solved, SparseLu, State, Stats, Step, TimeRow, TimeStep};
use serde_json::{json, Value};
use serde::Serialize;
use std::sync::Arc;

type R<T> = Result<T, String>;

/// The mesh, in the compact form the window draws from.
#[derive(Clone, Debug, Serialize)]
pub struct MeshView {
    /// x, y of every node (corner nodes first).
    pub nodes: Vec<f32>,
    pub nv: usize,
    /// Six node numbers per element.
    pub tris: Vec<u32>,
    /// Four numbers per boundary edge: start, middle, end node, boundary id.
    pub edges: Vec<u32>,
    /// Smallest angle of every element (degrees).
    pub angle: Vec<f32>,
    pub quality: Quality,
    pub size: f64,
    pub seconds: f64,
}

/// One field at every node, in SI units.
#[derive(Clone, Debug, Serialize)]
pub struct NodalField {
    pub id: String,
    pub name: String,
    /// Kind of unit ("speed", "pressure", "temp", …).
    pub kind: String,
    pub values: Vec<f32>,
    pub min: f64,
    pub max: f64,
    /// For the stream function: the levels to draw as streamlines.
    pub levels: Vec<f64>,
}

/// The smallest and largest value of one field (SI), for the results tree.
#[derive(Clone, Debug, Serialize)]
pub struct FieldRange {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub min: f64,
    pub max: f64,
}

/// One line of the values table.
#[derive(Clone, Debug, Serialize)]
pub struct ValueRow {
    pub group: &'static str,
    pub name: String,
    pub value: f64,
    pub kind: &'static str,
    /// A remark beside the value ("should be near zero").
    pub note: &'static str,
}

/// How the last solve went.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary {
    pub converged: bool,
    pub stopped: bool,
    pub message: String,
    pub advice: Vec<String>,
    pub stats: Stats,
    pub history: Vec<Row>,
    /// The monitors' names, kinds of unit, and their value after every iteration.
    pub monitor_names: Vec<String>,
    pub monitor_kinds: Vec<&'static str>,
    /// Steady: the monitors after every iteration. Time-dependent: after every step (`times`).
    pub monitors: Vec<Vec<f64>>,
    /// Time-dependent: every accepted step, and the time reached (None: steady).
    pub times: Vec<TimeRow>,
    pub t: Option<f64>,
    /// The times of the frames kept for playing the flow back (kept while the model is open).
    pub frames: Vec<f64>,
    /// In time with heat: the heat the fluid holds after every step (J), for the rate it stores heat.
    pub stored: Vec<f64>,
    /// The program that solved it (0.2.13): empty for Datum Flow's own solver, else e.g. "SU2 8.3.0"
    /// or "OpenFOAM v2406" (0.2.14).
    pub solver: String,
    /// That program's own force on each wall (boundary id; N: x, y): SU2's from its history,
    /// OpenFOAM's from its forces function object; a cross-check of the forces worked out from its
    /// answer.
    pub external_forces: Vec<(u32, [f64; 2])>,
}

/// A moment of a march kept for playing it back: the unknowns and the residual (whose values at
/// fixed unknowns are the forces and heat flows), interpolated to the frame's time.
#[derive(Clone)]
pub struct Frame {
    pub t: f64,
    pub x: Vec<f64>,
    pub residual: Vec<f64>,
}

/// The most memory the frames of one march may take (bytes).
const FRAME_BYTES: usize = 400 << 20;

/// What the window is told after every iteration, and, solving in time, after every step.
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub row: Row,
    pub monitors: Vec<f64>,
    /// The step just taken (time-dependent).
    pub time: Option<TimeRow>,
    /// An iteration inside a time step: only for following the solve, not a point of its history.
    pub inner: bool,
}

/// What a solve found: the state, the monitors' history and, in time, the steps.
pub struct Ran {
    pub solved: Solved,
    /// A 3D solve's answer (0.2.12).
    pub three: Option<flow_solve::three::Solved3>,
    pub monitors: Vec<Vec<f64>>,
    pub times: Vec<TimeRow>,
    pub t: Option<f64>,
    pub frames: Vec<Frame>,
    pub stored: Vec<f64>,
    /// Solved by an outside program (0.2.13: SU2; 0.2.14: OpenFOAM).
    pub external: Option<ExternalRan>,
}

/// What a run of an outside program adds to its answer (0.2.13).
pub struct ExternalRan {
    /// The program and its version, e.g. "SU2 8.3.0".
    pub solver: String,
    /// Its own force on each wall (boundary id; N: x, y).
    pub forces: Vec<(u32, [f64; 2])>,
    /// What it printed.
    pub log: String,
}

/// Where an outside program is and where its files go (0.2.13), from the options: empty for the
/// PATH and a temporary folder.
#[derive(Clone, Debug, Default)]
pub struct Su2Paths {
    pub exe: String,
    pub folder: String,
}
/// Where OpenFOAM is (its etc/bashrc, its folder or its solver; 0.2.14) and where its case goes.
pub type OpenFoamPaths = Su2Paths;

/// The program that solves a job, other than Datum Flow's own (0.2.13).
enum Outside {
    Su2(flow_external::su2::Program, Option<std::path::PathBuf>),
    OpenFoam(flow_external::openfoam::Program, Option<std::path::PathBuf>),
}

/// The folder set in the options, or None for a temporary one.
fn folder_of(f: &str) -> Option<std::path::PathBuf> {
    Some(f.trim()).filter(|f| !f.is_empty()).map(std::path::PathBuf::from)
}

struct Results {
    solved: Solved,
    locator: Locator,
    psi: Option<Vec<f64>>,
    summary: Summary,
    /// Frames of a march, and the one shown in place of the last time (None: the last time).
    frames: Vec<Frame>,
    shown: Option<usize>,
    /// The last time's unknowns and residual while a frame is shown.
    latest: Option<(Vec<f64>, Vec<f64>)>,
}

/// The mesh and the results that belong to one revision of the model.
#[derive(Default)]
pub struct Engine {
    /// The document revision the mesh and results belong to.
    pub revision: u64,
    mesh: Option<(Arc<Mesh>, f64)>,
    results: Option<Results>,
    /// The results are of a round body (axisymmetric): streamlines from Stokes's stream function.
    axi: bool,
    /// The 3D mesh (0.2.11), made from the drawing or read from a file.
    pub space: Option<crate::three::Held>,
    /// The results of a 3D solve (0.2.12), on the 3D mesh held.
    res3: Option<crate::three::Results3>,
    /// Where SU2 is (0.2.13): kept through every edit.
    pub su2: Su2Paths,
    /// Where OpenFOAM is (0.2.14): kept through every edit.
    pub openfoam: OpenFoamPaths,
    /// What the outside program printed on its last run, for saving: its name ("SU2", "OpenFOAM") and its log.
    external_log: Option<(&'static str, String)>,
}

/// A solve, ready to run away from the document (on a worker thread): it owns copies of what it needs.
pub struct Job {
    pub revision: u64,
    model: Model,
    mesh: Arc<Mesh>,
    setup: Setup,
    start: Option<State>,
    /// Solving in time: the time `start` was reached (a stopped march carries on from there).
    t_start: Option<f64>,
    /// A 3D solve (0.2.12): the 2D mesh and setup above are then empty.
    space: Option<crate::three::Job3>,
    /// Solved by an outside program (0.2.13): the program, and the folder for its files (None: a temporary one).
    outside: Option<Outside>,
}

impl Job {
    pub fn monitor_names(&self) -> Vec<String> {
        self.model.monitors.iter().map(|m| m.name.clone()).collect()
    }
    /// Run the solve. `on` hears every iteration (and every time step) and stops it by returning false.
    pub fn run(&self, on: &mut dyn FnMut(&Progress) -> bool) -> R<Ran> {
        if let Some(j) = &self.space {
            return self.run3(j, on);
        }
        if let Some(outside) = &self.outside {
            let mut hear = |r: &Row| on(&Progress { row: *r, monitors: vec![], time: None, inner: false });
            let (solved, ran) = match outside {
                Outside::Su2(prog, folder) => {
                    let a = flow_external::su2::solve(&self.model, &self.mesh, &self.setup, prog, folder.as_deref(), &mut hear)?;
                    (a.solved, ExternalRan { solver: format!("SU2 {}", a.version), forces: a.forces, log: a.log })
                }
                Outside::OpenFoam(prog, folder) => {
                    let a = flow_external::openfoam::solve(&self.model, &self.mesh, &self.setup, prog, folder.as_deref(), &mut hear)?;
                    (a.solved, ExternalRan { solver: format!("OpenFOAM {}", a.version), forces: a.forces, log: a.log })
                }
            };
            // The monitors are known at the program's answer only: one value each, at its last iteration.
            let loc = Locator::new(&self.mesh);
            let v = Values::new(&self.model, &self.mesh, &solved.state, &solved.residual, solved.dofs);
            let last: Vec<f64> = self.model.monitors.iter().map(|m| monitor(&v, &loc, &m.kind).0).collect();
            let monitors = if solved.history.is_empty() { vec![] } else { vec![last] };
            return Ok(Ran { solved, monitors, times: vec![], t: None, frames: vec![], stored: vec![], three: None, external: Some(ran) });
        }
        let loc = Locator::new(&self.mesh);
        let mut history = vec![];
        let monitors_at = |x: &[f64], residual: &[f64], d: Dofs| -> Vec<f64> {
            let state = State::from_vec(d, x);
            let v = Values::new(&self.model, &self.mesh, &state, residual, d);
            self.model.monitors.iter().map(|m| monitor(&v, &loc, &m.kind).0).collect()
        };
        if self.model.solver.time.on {
            // The residuals of each step's last iteration: the history the window plots.
            let mut rows = vec![];
            let start = self.start.as_ref().zip(self.t_start);
            // Frames at end × k / count, interpolated between the steps either side.
            let ts = &self.model.solver.time;
            let n_unknowns = Dofs::of(&self.mesh, self.setup.heat).n();
            let count = (ts.frames as usize).min(FRAME_BYTES / (16 * n_unknowns.max(1))).max(if ts.frames > 0 { 2 } else { 0 });
            let mut frames: Vec<Frame> = vec![];
            let mut stored: Vec<f64> = vec![];
            let mut prev: Option<(f64, Vec<f64>, Vec<f64>)> = None;
            let marched = {
                let on = std::cell::RefCell::new(&mut *on);
                let last_row = std::cell::Cell::new(None::<Row>);
                let mut iter = |s: &Step| {
                    last_row.set(Some(s.row));
                    (on.borrow_mut())(&Progress { row: s.row, monitors: vec![], time: None, inner: true })
                };
                let mut step = |s: &TimeStep| {
                    if count > 0 {
                        let (t0, x0, r0) = prev.take().unwrap_or_else(|| (s.row.t - s.row.dt, s.x.to_vec(), s.residual.to_vec()));
                        let first = ((t0 / ts.end * count as f64) - 1e-9).floor() as i64 + 1;
                        let last = ((s.row.t / ts.end * count as f64) + 1e-9).floor() as i64;
                        for k in first.max(1)..=last {
                            let tk = ts.end * k as f64 / count as f64;
                            let f = ((tk - t0) / (s.row.t - t0).max(1e-300)).clamp(0.0, 1.0);
                            let mix = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(p, q)| p + f * (q - p)).collect::<Vec<f64>>();
                            frames.push(Frame { t: tk, x: mix(&x0, s.x), residual: mix(&r0, s.residual) });
                        }
                        prev = Some((s.row.t, s.x.to_vec(), s.residual.to_vec()));
                    }
                    let monitors = monitors_at(s.x, s.residual, s.dofs);
                    if s.dofs.heat {
                        let st = State::from_vec(s.dofs, s.x);
                        stored.push(Values::new(&self.model, &self.mesh, &st, s.residual, s.dofs).heat_stored());
                    }
                    history.push(monitors.clone());
                    let mut row = last_row.get().unwrap_or(Row { iter: 0, kind: "Newton", load: 1.0, momentum: 0.0, continuity: 0.0, energy: 0.0, turbulence: 0.0 });
                    row.iter = s.row.step;
                    rows.push(row);
                    (on.borrow_mut())(&Progress { row, monitors, time: Some(s.row), inner: false })
                };
                // Inlets whose speed is a formula in t are worked out again at every step.
                let in_time = self.model.boundaries.iter().any(|b| matches!(&b.kind, BcKind::Inlet { profile: Profile::Formula, formula, .. } if flow_core::params::uses(formula, "t")));
                let (model, mesh) = (&self.model, &self.mesh);
                let mut at_time = |t: f64, s: &mut Setup| {
                    if let Ok(new) = Setup::from_model_at(model, mesh, t) {
                        s.vel = new.vel;
                        s.ties = new.ties;
                    }
                };
                let bc: Option<flow_solve::time::BoundaryHook> = if in_time { Some(&mut at_time) } else { None };
                march(&self.mesh, &self.setup, &self.model.solver, start, &mut Auto::new(self.model.solver.linear), Hooks { iter: &mut iter, step: &mut step, bc })?
            };
            let mut solved = marched.solved;
            solved.history = rows;
            return Ok(Ran { solved, monitors: history, times: marched.times, t: Some(marched.t), frames, stored, three: None, external: None });
        }
        let mut hear = |s: &Step| {
            let monitors = monitors_at(s.x, s.residual, s.dofs);
            history.push(monitors.clone());
            on(&Progress { row: s.row, monitors, time: None, inner: false })
        };
        let mut linear = Auto::new(self.model.solver.linear);
        // The Spalart–Allmaras model (0.2.15): the flow and the model in turn.
        let solved = if self.model.physics.turbulence.on() {
            let sa = flow_solve::turb::Sa::from_model(&self.model, &self.mesh, &self.setup)?;
            flow_solve::turb::solve_rans(&self.mesh, &self.setup, &sa, &self.model.solver, self.start.as_ref(), &mut linear, &mut hear)?
        } else {
            solve(&self.mesh, &self.setup, &self.model.solver, self.start.as_ref(), &mut linear, &mut hear)?
        };
        Ok(Ran { solved, monitors: history, times: vec![], t: None, frames: vec![], stored: vec![], three: None, external: None })
    }
}

impl Job {
    /// The 3D solve: the monitors followed after every iteration, as in 2D.
    fn run3(&self, j: &crate::three::Job3, on: &mut dyn FnMut(&Progress) -> bool) -> R<Ran> {
        let mut history = vec![];
        let m = &self.model;
        let solved = flow_solve::three::solve3(&j.mesh, &j.setup, &m.solver, j.start.as_ref(), &mut Auto::new(m.solver.linear), &mut |s| {
            let st = flow_solve::three::State3::from_vec(s.dofs, s.x);
            let monitors: Vec<f64> = match flow_post::three::Values3::new(m, &j.mesh, &st, s.residual, s.dofs) {
                Ok(v) => m.monitors.iter().map(|k| flow_post::three::monitor3(&v, &k.kind).0).collect(),
                Err(_) => vec![f64::NAN; m.monitors.len()],
            };
            history.push(monitors.clone());
            on(&Progress { row: s.row, monitors, time: None, inner: false })
        })?;
        // The 2D part of the answer is empty; the history, message and stats are the 3D solve's.
        let plain = Solved { state: State::default(), x: vec![], residual: vec![], dofs: Dofs { nn: 0, nv: 0, heat: false }, converged: solved.converged, stopped: solved.stopped, history: solved.history.clone(), message: solved.message.clone(), stats: solved.stats.clone() };
        Ok(Ran { solved: plain, monitors: history, times: vec![], t: None, frames: vec![], stored: vec![], three: Some(solved), external: None })
    }
}

impl Engine {
    /// Drop the mesh and the results after an edit (the 3D mesh stays: it is shown while the
    /// drawing it was made from is the same, or always when it was read from a file).
    pub fn invalidate(&mut self) {
        let keep = self.space.take();
        let (su2, of) = (std::mem::take(&mut self.su2), std::mem::take(&mut self.openfoam));
        *self = Engine::default();
        self.space = keep;
        self.su2 = su2;
        self.openfoam = of;
    }
    /// Drop everything (a new or opened model); where SU2 and OpenFOAM are stays known.
    pub fn forget(&mut self) {
        let (su2, of) = (std::mem::take(&mut self.su2), std::mem::take(&mut self.openfoam));
        *self = Engine::default();
        self.su2 = su2;
        self.openfoam = of;
    }
    /// What SU2 printed on its last run (0.2.13).
    pub fn su2_log(&self) -> Option<&str> {
        self.external_log.as_ref().filter(|l| l.0 == "SU2").map(|l| l.1.as_str())
    }
    /// What OpenFOAM printed on its last run (0.2.14).
    pub fn openfoam_log(&self) -> Option<&str> {
        self.external_log.as_ref().filter(|l| l.0 == "OpenFOAM").map(|l| l.1.as_str())
    }
    /// The OpenFOAM case of the model, its files by name (with their folders), to write into a
    /// folder without running OpenFOAM (0.2.14): on the mesh held for this revision, made if needed.
    pub fn openfoam_case(&mut self, m: &Model, revision: u64) -> R<Vec<(String, String)>> {
        if let Some(e) = flow_external::openfoam::check(m).into_iter().find(|i| i.level == "error") {
            return Err(format!("{} {}", e.text, e.fix));
        }
        if self.mesh.is_none() || self.revision != revision {
            self.mesh(m, revision)?;
        }
        let mesh = self.mesh.as_ref().expect("meshed above").0.clone();
        if let Some(e) = check(m, Some(&mesh)).into_iter().find(|i| i.level == "error") {
            return Err(format!("{} {}", e.text, e.fix));
        }
        let setup = Setup::from_model(m, &mesh)?;
        Ok(flow_external::openfoam::case::case(m, &mesh, &setup)?.files)
    }
    /// The SU2 case of the model, its files by name, to write into a folder without running SU2
    /// (0.2.13): on the mesh held for this revision, made if needed.
    pub fn su2_case(&mut self, m: &Model, revision: u64) -> R<Vec<(String, String)>> {
        if let Some(e) = flow_external::su2::check(m).into_iter().find(|i| i.level == "error") {
            return Err(format!("{} {}", e.text, e.fix));
        }
        if self.mesh.is_none() || self.revision != revision {
            self.mesh(m, revision)?;
        }
        let mesh = self.mesh.as_ref().expect("meshed above").0.clone();
        if let Some(e) = check(m, Some(&mesh)).into_iter().find(|i| i.level == "error") {
            return Err(format!("{} {}", e.text, e.fix));
        }
        let setup = Setup::from_model(m, &mesh)?;
        Ok(flow_external::su2::case::case(m, &mesh, &setup)?.files)
    }
    /// Make the model's 3D mesh (`gmsh`: Gmsh's path from the options, or empty).
    pub fn mesh3(&mut self, m: &Model, gmsh: &str) -> R<crate::three::Mesh3View> {
        let h = crate::three::make(m, gmsh)?;
        let v = h.view(m);
        self.space = Some(h);
        Ok(v)
    }
    /// Read a 3D mesh file.
    pub fn import_mesh(&mut self, m: &Model, name: &str, text: &str, scale: f64) -> R<crate::three::Mesh3View> {
        let h = crate::three::import(name, text, scale)?;
        let v = h.view(m);
        self.space = Some(h);
        Ok(v)
    }
    /// The 3D mesh held for this model, if any.
    pub fn mesh3_view(&self, m: &Model) -> Option<crate::three::Mesh3View> {
        self.space.as_ref().filter(|h| h.imported.is_some() || h.key == crate::three::key(m)).map(|h| h.view(m))
    }
    /// Forget the 3D mesh.
    pub fn clear_mesh3(&mut self) {
        self.space = None;
    }
    /// The 3D mesh as a `.msh` file.
    pub fn msh(&self, m: &Model) -> R<String> {
        self.space.as_ref().filter(|h| h.imported.is_some() || h.key == crate::three::key(m)).map(|h| crate::three::msh(h, m)).ok_or_else(|| "There is no 3D mesh: make one first (Mesh › 3D Mesh).".into())
    }
    pub fn has_mesh(&self) -> bool {
        self.mesh.is_some()
    }
    pub fn has_results(&self) -> bool {
        self.results.is_some() || self.res3.is_some()
    }
    /// The 3D mesh held for this model, if any (made from its drawing as it is now, or imported).
    fn held(&self, m: &Model) -> Option<&crate::three::Held> {
        self.space.as_ref().filter(|h| h.imported.is_some() || h.key == crate::three::key(m))
    }
    pub fn mesh_ref(&self) -> Option<&Mesh> {
        self.mesh.as_ref().map(|m| &*m.0)
    }

    /// Mesh the model (again).
    pub fn mesh(&mut self, m: &Model, revision: u64) -> R<MeshView> {
        let t = std::time::Instant::now();
        let g = flow_mesh::mesh(m)?;
        self.results = None;
        self.mesh = Some((Arc::new(g), t.elapsed().as_secs_f64()));
        self.revision = revision;
        self.mesh_view().ok_or_else(|| "There is no mesh.".into())
    }
    pub fn mesh_view(&self) -> Option<MeshView> {
        let (g, seconds) = self.mesh.as_ref()?;
        Some(MeshView {
            nodes: g.nodes.iter().flat_map(|p| [p[0] as f32, p[1] as f32]).collect(),
            nv: g.nv,
            tris: g.tris.iter().flatten().copied().collect(),
            edges: g.edges.iter().flat_map(|e| [e.n[0], e.n[1], e.n[2], e.boundary]).collect(),
            angle: g.angle.clone(),
            quality: g.quality.clone(),
            size: g.size,
            seconds: *seconds,
        })
    }
    /// The checks before solving, against the mesh if there is one.
    pub fn check(&self, m: &Model) -> Vec<Issue> {
        if m.three.is_some() {
            // 3D (0.2.12): the model's checks, then its 3D mesh's when there is one.
            let mut out = check(m, None);
            if let Some(h) = self.held(m) {
                let more = crate::three::check3(m, h);
                if !more.is_empty() {
                    out.retain(|i| i.level != "ok");
                    out.extend(more);
                } else if let Some(i) = out.first_mut().filter(|i| i.level == "ok") {
                    i.text = "Ready to solve.".into();
                }
            }
            return self.with_external(m, out);
        }
        self.with_external(m, check(m, self.mesh_ref()))
    }
    /// The checks for the model at `revision`: against the mesh when it belongs to that revision,
    /// else the model's alone.
    pub fn check_at(&self, m: &Model, revision: u64) -> Vec<Issue> {
        if self.revision == revision { self.check(m) } else { self.with_external(m, check(m, None)) }
    }
    /// Solved by an outside program (0.2.13: SU2; 0.2.14: OpenFOAM): what it cannot be given, and
    /// whether it is there.
    fn with_external(&self, m: &Model, mut out: Vec<Issue>) -> Vec<Issue> {
        let (mut more, found) = match m.solver.external {
            External::Own => return out,
            External::Su2 => (flow_external::su2::check(m), flow_external::su2::find(&self.su2.exe).map(|_| ()).map_err(|e| (e, "SU2"))),
            External::OpenFoam => (flow_external::openfoam::check(m), flow_external::openfoam::find(&self.openfoam.exe).map(|_| ()).map_err(|e| (e, "OpenFOAM"))),
        };
        if let Err((e, name)) = found {
            more.insert(0, Issue { level: "error", text: e, fix: format!("Install {name}, or choose Datum Flow's own solver (Solve › Solver)."), boundary: 0 });
        }
        if more.iter().any(|i| i.level == "error") {
            out.retain(|i| i.level != "ok");
        }
        out.extend(more);
        out
    }

    /// Get a solve ready: mesh if needed, refuse if the checks find an error.
    pub fn job(&mut self, m: &Model, revision: u64) -> R<Job> {
        if m.three.is_some() {
            return self.job3(m, revision);
        }
        if self.mesh.is_none() || self.revision != revision {
            self.mesh(m, revision)?;
        }
        let mesh = self.mesh.as_ref().expect("meshed above").0.clone();
        let issues = self.check(m);
        if let Some(e) = issues.iter().find(|i| i.level == "error") {
            return Err(format!("{} {}", e.text, e.fix));
        }
        let mut setup = Setup::from_model(m, &mesh)?;
        let outside = match m.solver.external {
            External::Own => None,
            External::Su2 => Some(Outside::Su2(flow_external::su2::locate(&self.su2.exe)?, folder_of(&self.su2.folder))),
            External::OpenFoam => Some(Outside::OpenFoam(flow_external::openfoam::locate(&self.openfoam.exe)?, folder_of(&self.openfoam.folder))),
        };
        if outside.is_some() {
            return Ok(Job { revision, model: m.clone(), mesh, setup, start: None, t_start: None, space: None, outside });
        }
        // Inlets that change in time: the scale of "converged" is set by the strongest inflow over
        // the run (a speed of sin(π t / 8) is zero at the start).
        if m.solver.time.on && m.boundaries.iter().any(|b| matches!(&b.kind, BcKind::Inlet { profile: Profile::Formula, formula, .. } if flow_core::params::uses(formula, "t"))) {
            let size = |s: &Setup| s.vel.iter().flatten().map(|v| v.abs()).sum::<f64>();
            for k in 1..=40 {
                let s = Setup::from_model_at(m, &mesh, m.solver.time.end * k as f64 / 40.0)?;
                if size(&s) > size(&setup) { setup = s; }
            }
        }
        // Carry on from the last answer on this mesh, if there is one (resume). In time, only a
        // march that stopped before the end carries on; one that reached it starts again from rest.
        // (The last time, even while a frame of a march is shown.)
        let mut start = self.results.as_ref().map(|r| match &r.latest { Some((x, _)) => State::from_vec(r.solved.dofs, x), None => r.solved.state.clone() });
        let mut t_start = None;
        if m.solver.time.on {
            match self.results.as_ref().and_then(|r| r.summary.t) {
                Some(t) if t < m.solver.time.end * (1.0 - 1e-12) => t_start = Some(t),
                _ => start = None,
            }
        }
        Ok(Job { revision, model: m.clone(), mesh, setup, start, t_start, space: None, outside: None })
    }
    /// A 3D solve (0.2.12): on the 3D mesh held for the model, made with Flow's own mesher when
    /// there is none (Gmsh's is made only by Mesh › 3D Mesh); refused if the checks find an error.
    fn job3(&mut self, m: &Model, revision: u64) -> R<Job> {
        if self.held(m).is_none() {
            if m.three.as_ref().is_some_and(|t| t.mesher == Mesher3::Gmsh) {
                return Err("Make the 3D mesh first (Mesh › 3D Mesh): Gmsh's mesh is made only when asked.".into());
            }
            self.mesh3(m, "")?;
        }
        let issues = self.check(m);
        if let Some(e) = issues.iter().find(|i| i.level == "error") {
            return Err(format!("{} {}", e.text, e.fix));
        }
        let mesh = self.held(m).expect("made above").mesh.clone();
        let setup = flow_solve::three::Setup3::from_model(m, &mesh)?;
        // Carry on from the last answer on this mesh (resume).
        let start = self.res3.as_ref().filter(|r| Arc::ptr_eq(&r.mesh, &mesh) && self.revision == revision).map(|r| r.solved.state.clone());
        self.revision = revision;
        let space = Some(crate::three::Job3 { mesh, setup: setup.clone(), start });
        Ok(Job { revision, model: m.clone(), mesh: Arc::new(Mesh::default()), setup: Setup::new(&Mesh::default(), m.fluid.rho, m.fluid.mu), start: None, t_start: None, space, outside: None })
    }
    /// Keep what a job found. Ignored if the model has moved on since the job was made.
    pub fn finish(&mut self, job: &Job, ran: Ran) -> Option<Summary> {
        if let (Some(j), Some(s3)) = (&job.space, ran.three) {
            // 3D: kept only if the model and its 3D mesh are those the job was made with.
            if self.revision != job.revision || !self.space.as_ref().is_some_and(|h| Arc::ptr_eq(&h.mesh, &j.mesh)) {
                return None;
            }
            let kinds = match flow_post::three::Values3::new(&job.model, &j.mesh, &s3.state, &s3.residual, s3.dofs) {
                Ok(v) => job.model.monitors.iter().map(|k| flow_post::three::monitor3(&v, &k.kind).1).collect(),
                Err(_) => vec![],
            };
            let advice = if s3.converged || s3.stopped { vec![] } else { vec!["Raise the speed in steps (Solve › Settings › Continuation: Always), or use a finer 3D mesh where the flow changes fast.".to_string()] };
            let summary = Summary { converged: s3.converged, stopped: s3.stopped, message: s3.message.clone(), advice, stats: s3.stats.clone(), history: s3.history.clone(), monitor_names: job.monitor_names(), monitor_kinds: kinds, monitors: ran.monitors, times: vec![], t: None, frames: vec![], stored: vec![], solver: String::new(), external_forces: vec![] };
            self.results = None;
            self.mesh = None;
            self.res3 = Some(crate::three::Results3 { mesh: j.mesh.clone(), solved: s3, summary: summary.clone() });
            return Some(summary);
        }
        let Ran { solved, monitors, times, t, frames, stored, external, .. } = ran;
        self.axi = job.model.physics.axisymmetric;
        if self.revision != job.revision || !self.mesh.as_ref().is_some_and(|m| Arc::ptr_eq(&m.0, &job.mesh)) {
            return None;
        }
        let advice = if solved.converged || solved.stopped { vec![] } else {
            match job.model.solver.external {
                External::Su2 => vec!["Let SU2 run longer (Solver settings › SU2: more iterations, a longer time limit), lower its CFL number if its residuals grow, or use a finer mesh.".to_string()],
                External::OpenFoam => vec!["Let OpenFOAM run longer (Solver settings › OpenFOAM: more iterations, a longer time limit), ask for a larger residual, or use a finer mesh.".to_string()],
                External::Own => flow_solve::advice::advice(&job.model, &job.mesh),
            }
        };
        let (solver, external_forces) = match external {
            Some(r) => {
                self.external_log = Some((if r.solver.starts_with("OpenFOAM") { "OpenFOAM" } else { "SU2" }, r.log));
                (r.solver, r.forces)
            }
            None => (String::new(), vec![]),
        };
        let kinds = {
            let v = Values::new(&job.model, &job.mesh, &solved.state, &solved.residual, solved.dofs);
            let loc = Locator::new(&job.mesh);
            job.model.monitors.iter().map(|m| monitor(&v, &loc, &m.kind).1).collect()
        };
        // A march carried on from a stop keeps the steps before it.
        let (times, monitors) = match (&self.results, job.t_start) {
            (Some(r), Some(_)) if !r.summary.times.is_empty() => {
                let mut tt = r.summary.times.clone();
                let base = tt.last().map(|x| x.step).unwrap_or(0);
                tt.extend(times.into_iter().map(|mut x| { x.step += base; x }));
                let mut mm = r.summary.monitors.clone();
                mm.extend(monitors);
                (tt, mm)
            }
            _ => (times, monitors),
        };
        let history = match (&self.results, job.t_start) {
            (Some(r), Some(_)) => {
                let base = r.summary.times.last().map(|x| x.step).unwrap_or(0);
                r.summary.history.iter().copied().chain(solved.history.iter().map(|h| Row { iter: h.iter + base, ..*h })).collect()
            }
            _ => solved.history.clone(),
        };
        // A march carried on keeps the frames and the stored heat before the stop.
        let (frames, stored) = match (&self.results, job.t_start) {
            (Some(r), Some(_)) => { let mut f = r.frames.clone(); f.extend(frames); let mut s = r.summary.stored.clone(); s.extend(stored); (f, s) }
            _ => (frames, stored),
        };
        let summary = Summary { converged: solved.converged, stopped: solved.stopped, message: solved.message.clone(), advice, stats: solved.stats.clone(), history, monitor_names: job.monitor_names(), monitor_kinds: kinds, monitors, times, t, frames: frames.iter().map(|f| f.t).collect(), stored, solver, external_forces };
        self.results = Some(Results { locator: Locator::new(&job.mesh), solved, psi: None, summary: summary.clone(), frames, shown: None, latest: None });
        Some(summary)
    }
    /// Solve here and now (the command line and the tests; the window uses a worker thread).
    pub fn solve_now(&mut self, m: &Model, revision: u64, on: &mut dyn FnMut(&Progress) -> bool) -> R<Summary> {
        let job = self.job(m, revision)?;
        let ran = job.run(on)?;
        self.finish(&job, ran).ok_or_else(|| "The model changed while it was being solved.".into())
    }
    /// Show a frame of the march in place of the last time (None: the last time again). Fields,
    /// values, probes, lines and paths then read that moment. Returns its time.
    pub fn show_frame(&mut self, k: Option<usize>) -> R<f64> {
        let r = self.results.as_mut().ok_or("There are no results yet: solve the model first (Solve › Solve).")?;
        let d = r.solved.dofs;
        match k {
            Some(k) => {
                let f = r.frames.get(k).ok_or("There is no such frame: solve in time again to keep frames.")?;
                if r.latest.is_none() {
                    r.latest = Some((r.solved.x.clone(), r.solved.residual.clone()));
                }
                r.solved.x = f.x.clone();
                r.solved.residual = f.residual.clone();
                r.shown = Some(k);
            }
            None => {
                if let Some((x, res)) = r.latest.take() {
                    r.solved.x = x;
                    r.solved.residual = res;
                }
                r.shown = None;
            }
        }
        r.solved.state = State::from_vec(d, &r.solved.x);
        r.psi = None;
        Ok(match r.shown { Some(k) => r.frames[k].t, None => r.summary.t.unwrap_or(0.0) })
    }
    /// The frame shown (None: the last time).
    pub fn shown_frame(&self) -> Option<usize> {
        self.results.as_ref().and_then(|r| r.shown)
    }

    pub fn summary(&self) -> Option<&Summary> {
        self.results.as_ref().map(|r| &r.summary).or(self.res3.as_ref().map(|r| &r.summary))
    }
    /// A field of the 3D solution for the window: on the surface, and on the plane `axis` = `at`
    /// when asked (0.2.12).
    pub fn field3(&self, m: &Model, id: &str, cut: Option<(usize, f64)>) -> R<crate::three::Field3> {
        let r = self.res3.as_ref().ok_or("There are no 3D results yet: solve the model first (Solve › Solve).")?;
        let h = self.held(m).filter(|h| Arc::ptr_eq(&h.mesh, &r.mesh)).ok_or("The 3D mesh has changed since the solve: solve again.")?;
        crate::three::field3(h, r, id, cut)
    }
    /// The model's probes in 3D (x, y, z).
    pub fn probes3(&self, m: &Model) -> R<Vec<(String, flow_post::three::Sample3)>> {
        let r = self.res3.as_ref().ok_or("There are no 3D results yet: solve the model first (Solve › Solve).")?;
        Ok(m.probes.iter().enumerate().map(|(i, p)| (if p.name.is_empty() { format!("Probe {}", i + 1) } else { p.name.clone() }, flow_post::three::sample3(&r.mesh, &r.solved.state, [p.x, p.y, p.z]))).collect())
    }
    /// The values table of a 3D solution: monitors, every boundary's numbers, the probes, the
    /// mass balance and the extremes.
    fn values3(&self, m: &Model, r: &crate::three::Results3) -> R<Vec<ValueRow>> {
        let s = &r.solved;
        let v = flow_post::three::Values3::new(m, &r.mesh, &s.state, &s.residual, s.dofs)?;
        let mut out = vec![];
        let mut row = |group: &'static str, name: String, value: f64, kind: &'static str, note: &'static str| out.push(ValueRow { group, name, value, kind, note });
        for mon in &m.monitors {
            let (value, kind) = flow_post::three::monitor3(&v, &mon.kind);
            row("Monitors", mon.name.clone(), value, kind, "");
        }
        for id in v.ids() {
            let (name, kind) = match m.boundary(id) { Some(b) => (b.name.clone(), b.kind.clone()), None => ("End caps (fixed wall)".to_string(), BcKind::Wall { u: [0.0; 2] }) };
            match kind {
                BcKind::Inlet { .. } | BcKind::Outlet { .. } | BcKind::PressureInlet { .. } | BcKind::Periodic { .. } => {
                    row("Boundaries", format!("{name}: flow out"), v.flow_rate(id), "flow", "");
                    row("Boundaries", format!("{name}: mean pressure"), v.mean_pressure(id), "pressure", "");
                }
                BcKind::Wall { .. } => {
                    let f = v.force(id);
                    let dl = v.drag_lift(id);
                    row("Boundaries", format!("{name}: force x"), f[0], "force", "");
                    row("Boundaries", format!("{name}: force y"), f[1], "force", "");
                    row("Boundaries", format!("{name}: force z"), f[2], "force", "");
                    row("Boundaries", format!("{name}: drag"), dl[0], "force", "along the oncoming flow");
                    row("Boundaries", format!("{name}: lift"), dl[1], "force", "across the flow in the drawing's plane");
                }
                BcKind::Symmetry => {}
            }
            row("Boundaries", format!("{name}: area"), v.area(id), "area", "");
        }
        let probes: Vec<(String, flow_post::three::Sample3)> = m.probes.iter().enumerate().map(|(i, p)| (if p.name.is_empty() { format!("Probe {}", i + 1) } else { p.name.clone() }, v.sample([p.x, p.y, p.z]))).collect();
        for (name, p) in &probes {
            row("Probes", format!("{name}: pressure"), p.pressure, "pressure", if p.inside { "" } else { "outside the flow" });
            row("Probes", format!("{name}: speed"), p.speed, "speed", "");
        }
        if probes.len() >= 2 {
            row("Probes", format!("Pressure difference, {} − {}", probes[0].0, probes[1].0), probes[0].1.pressure - probes[1].1.pressure, "pressure", "the first probe minus the second");
        }
        let (net, inflow) = v.balance();
        row("Balances", "Flow in".into(), inflow, "flow", "");
        row("Balances", "Net flow through all boundaries".into(), net, "flow", "mass conservation: should be near zero");
        if inflow > 0.0 {
            row("Balances", "Net flow over the flow in".into(), net / inflow, "ratio", "mass conservation: should be near zero");
        }
        row("Extremes", "Largest speed".into(), s.state.u.iter().map(|u| (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt()).fold(0.0, f64::max), "speed", "");
        let pr = fields::range(&s.state.p);
        row("Extremes", "Lowest pressure".into(), pr[0], "pressure", "");
        row("Extremes", "Highest pressure".into(), pr[1], "pressure", "");
        Ok(out)
    }

    /// The mesh and results to keep in the `.dflow` file, if there are results for this revision.
    /// Long arrays are stored exactly and compactly (`flow_core::pack`); the fingerprint ties them
    /// to the model they were solved from.
    pub fn to_file(&self, m: &Model, revision: u64) -> Option<Value> {
        let (Some((g, _)), Some(r)) = (&self.mesh, &self.results) else { return None };
        if self.revision != revision {
            return None;
        }
        let s = &r.summary;
        // The last time, even while a frame is shown.
        let latest = r.latest.as_ref().map(|(x, res)| (State::from_vec(r.solved.dofs, x), res));
        let (st, residual) = match &latest { Some((st, res)) => (st, *res), None => (&r.solved.state, &r.solved.residual) };
        let mut out = json!({
            "fingerprint": pack::fingerprint(m),
            "mesh": {
                "nv": g.nv, "size": g.size,
                "nodes": pack::f64s(&g.nodes.iter().flatten().copied().collect::<Vec<f64>>()),
                "tris": pack::u32s(&g.tris.iter().flatten().copied().collect::<Vec<u32>>()),
                "edges": pack::u32s(&g.edges.iter().flat_map(|e| [e.shape, e.edge, e.boundary, e.n[0], e.n[1], e.n[2]]).collect::<Vec<u32>>()),
                "solid": if g.has_solid() { Some(pack::u32s(&g.solid)) } else { None },
            },
            "u": pack::f64s(&st.u.iter().flatten().copied().collect::<Vec<f64>>()),
            "p": pack::f64s(&st.p),
            "t": pack::f64s(&st.t),
            "residual": pack::f64s(residual),
            "summary": {
                "converged": s.converged, "stopped": s.stopped, "message": s.message, "advice": s.advice,
                "unknowns": s.stats.unknowns, "nonzeros": s.stats.nonzeros, "seconds": s.stats.seconds, "steps": s.stats.steps,
                "history": s.history.iter().map(|h| [h.iter as f64, (h.kind == "Newton") as u8 as f64, h.load, h.momentum, h.continuity, h.energy]).collect::<Vec<_>>(),
                "monitor_names": s.monitor_names, "monitor_kinds": s.monitor_kinds, "monitors": s.monitors,
                "times": s.times.iter().map(|r| [r.step as f64, r.t, r.dt, r.iters as f64, r.error, r.rejected as f64]).collect::<Vec<_>>(),
                "t": s.t,
                "stored": s.stored,
            },
        });
        // The turbulence model's fields and residuals (0.2.15); left out when laminar, so files read as before.
        if !st.nt.is_empty() {
            out["nt"] = json!(pack::f64s(&st.nt));
            out["nut"] = json!(pack::f64s(&st.nut));
            out["wall"] = json!(pack::f64s(&st.wall));
            out["summary"]["history"] = json!(s.history.iter().map(|h| [h.iter as f64, (h.kind == "Newton") as u8 as f64, h.load, h.momentum, h.continuity, h.energy, h.turbulence]).collect::<Vec<_>>());
        }
        // Solved by an outside program (0.2.13): said in the file, with its own wall forces
        // (under "su2_forces" for SU2, as 0.2.13 wrote them, and "openfoam_forces" for OpenFOAM);
        // left out otherwise.
        if !s.solver.is_empty() {
            out["summary"]["solver"] = json!(s.solver);
            let key = if s.solver.starts_with("OpenFOAM") { "openfoam_forces" } else { "su2_forces" };
            out["summary"][key] = json!(s.external_forces.iter().map(|(b, f)| [*b as f64, f[0], f[1]]).collect::<Vec<_>>());
        }
        // The iterative solver's work (0.2.9); left out after a direct solve, so files read as before.
        if s.stats.linear_solves > 0 {
            out["summary"]["linear_iterations"] = json!(s.stats.linear_iterations);
            out["summary"]["linear_solves"] = json!(s.stats.linear_solves);
        }
        Some(out)
    }

    /// Take the mesh and results stored in a file, if they still belong to this model. An error
    /// says why they were not used (the model was changed, or the data is damaged); the model
    /// is then simply not solved.
    pub fn from_file(&mut self, m: &Model, v: &Value, revision: u64) -> R<()> {
        self.axi = m.physics.axisymmetric;
        if v["fingerprint"].as_str() != Some(pack::fingerprint(m).as_str()) {
            return Err("The results stored in this file do not match its model (it was changed outside Datum Flow), so they were left out. Solve again to see them.".into());
        }
        let damaged = || "The results stored in this file are damaged, so they were left out. Solve again to see them.".to_string();
        let f = |k: &str| v[k].as_str().and_then(pack::to_f64s).ok_or_else(damaged);
        let mv = &v["mesh"];
        let nodes = mv["nodes"].as_str().and_then(pack::to_f64s).ok_or_else(damaged)?;
        let tris = mv["tris"].as_str().and_then(pack::to_u32s).ok_or_else(damaged)?;
        let edges = mv["edges"].as_str().and_then(pack::to_u32s).ok_or_else(damaged)?;
        let (nv, size) = (mv["nv"].as_u64().ok_or_else(damaged)? as usize, mv["size"].as_f64().ok_or_else(damaged)?);
        if nodes.len() % 2 != 0 || tris.len() % 6 != 0 || edges.len() % 6 != 0 {
            return Err(damaged());
        }
        let g = flow_mesh::rebuild(
            nodes.chunks(2).map(|c| [c[0], c[1]]).collect(), nv,
            tris.chunks(6).map(|c| [c[0], c[1], c[2], c[3], c[4], c[5]]).collect(),
            edges.chunks(6).map(|c| flow_mesh::BEdge { shape: c[0], edge: c[1], boundary: c[2], n: [c[3], c[4], c[5]] }).collect(), size,
            // Solid parts (0.2.6); absent in files without them.
            match mv["solid"].as_str() { Some(x) => pack::to_u32s(x).ok_or_else(damaged)?, None => vec![] },
        ).map_err(|e| format!("{e} The results were left out; solve again to see them."))?;
        let (u, p, t, residual) = (f("u")?, f("p")?, f("t")?, f("residual")?);
        let heat = !t.is_empty();
        let dofs = Dofs::of(&g, heat);
        if heat != m.physics.heat || u.len() != 2 * dofs.nn || p.len() != dofs.nv || (heat && t.len() != dofs.nn) || residual.len() != dofs.n()
            || !u.iter().chain(&p).chain(&t).chain(&residual).all(|x| x.is_finite()) || g.edges.iter().any(|e| m.boundary(e.boundary).is_none()) {
            return Err(damaged());
        }
        // The turbulence model's fields (0.2.15); absent in laminar files.
        let opt = |k: &str| -> R<Vec<f64>> { match v[k].as_str() { Some(x) => pack::to_f64s(x).ok_or_else(damaged), None => Ok(vec![]) } };
        let (nt, nut, wall) = (opt("nt")?, opt("nut")?, opt("wall")?);
        let turbulent = m.physics.turbulence.on() && m.solver.external == External::Own;
        if turbulent == nt.is_empty() || [&nt, &nut, &wall].iter().any(|f| !f.is_empty() && (f.len() != dofs.nn || !f.iter().all(|x| x.is_finite()))) || nut.len() != nt.len() || wall.len() != nt.len() {
            return Err(damaged());
        }
        let state = State { u: u.chunks(2).map(|c| [c[0], c[1]]).collect(), p, t, nt, nut, wall };
        let sv = &v["summary"];
        let num = |k: &str| sv[k].as_f64().unwrap_or(0.0);
        let strs = |k: &str| sv[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
        let solver: String = sv["solver"].as_str().unwrap_or("").chars().take(64).collect();
        // Solved by an outside program: its rows are of its kind.
        let outside: Option<&'static str> = if solver.starts_with("OpenFOAM") { Some("OpenFOAM") } else if solver.is_empty() { None } else { Some("SU2") };
        const KINDS: [&str; 9] = ["force", "flow", "pressure", "temp", "power", "ratio", "speed", "len", "energy"];
        let history: Vec<Row> = sv["history"].as_array().map(|a| a.iter().filter_map(|h| {
            let h: Vec<f64> = h.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
            (h.len() == 6 || h.len() == 7).then(|| Row { iter: h[0] as u32, kind: if let Some(k) = outside { k } else if h[1] == 1.0 { "Newton" } else { "Picard" }, load: h[2], momentum: h[3], continuity: h[4], energy: h[5], turbulence: h.get(6).copied().unwrap_or(0.0) })
        }).collect()).unwrap_or_default();
        let solves = num("linear_solves") as u32;
        let stats = Stats {
            unknowns: num("unknowns") as usize, nonzeros: num("nonzeros") as usize, seconds: num("seconds"), steps: num("steps") as u32,
            linear_solver: if let Some(k) = outside { k } else if solves > 0 { flow_solve::Iterative::default().name_static() } else { "sparse direct LU" },
            linear_iterations: num("linear_iterations") as u64, linear_solves: solves, threads: 0,
        };
        let summary = Summary {
            converged: sv["converged"].as_bool().unwrap_or(false), stopped: sv["stopped"].as_bool().unwrap_or(false),
            message: sv["message"].as_str().unwrap_or("").chars().take(2000).collect(), advice: strs("advice"), stats: stats.clone(), history: history.clone(),
            monitor_names: strs("monitor_names"),
            monitor_kinds: strs("monitor_kinds").iter().map(|k| KINDS.iter().find(|x| **x == k).copied().unwrap_or("ratio")).collect(),
            monitors: sv["monitors"].as_array().map(|a| a.iter().map(|r| r.as_array().map(|r| r.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()).collect()).unwrap_or_default(),
            times: sv["times"].as_array().map(|a| a.iter().filter_map(|h| {
                let h: Vec<f64> = h.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
                (h.len() == 6 && h.iter().all(|x| x.is_finite())).then(|| TimeRow { step: h[0] as u32, t: h[1], dt: h[2], iters: h[3] as u32, error: h[4], rejected: h[5] as u32 })
            }).collect()).unwrap_or_default(),
            t: sv["t"].as_f64().filter(|t| t.is_finite()),
            // Frames are kept while the model is open, not in the file.
            frames: vec![],
            stored: sv["stored"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default(),
            external_forces: sv[if outside == Some("OpenFOAM") { "openfoam_forces" } else { "su2_forces" }].as_array().map(|a| a.iter().filter_map(|r| {
                let r: Vec<f64> = r.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
                (r.len() == 3 && r.iter().all(|x| x.is_finite()) && m.boundary(r[0] as u32).is_some()).then(|| (r[0] as u32, [r[1], r[2]]))
            }).collect()).unwrap_or_default(),
            solver,
        };
        let x = state.to_vec(dofs);
        let solved = Solved { state, x, residual, dofs, converged: summary.converged, stopped: summary.stopped, history, message: summary.message.clone(), stats };
        let g = Arc::new(g);
        self.results = Some(Results { locator: Locator::new(&g), solved, psi: None, summary, frames: vec![], shown: None, latest: None });
        self.mesh = Some((g, 0.0));
        self.revision = revision;
        Ok(())
    }

    /// The element sizes adaptive refinement asks for after this solve (see
    /// `fields::adapted_sizes`): from the estimated error of the velocity, and of the temperature
    /// when the temperature drives the flow.
    pub fn adapted_sizes(&self, m: &Model, share: f64) -> R<Vec<[f64; 3]>> {
        let (mesh, r) = self.need()?;
        let s = &r.solved.state;
        let umax = s.u.iter().map(|u| u[0].hypot(u[1])).fold(0.0, f64::max).max(1e-300);
        let t_scale = (m.physics.heat && !s.t.is_empty()).then(|| { let [lo, hi] = fields::range(&s.t); (hi - lo).max(1e-9) });
        let eta = fields::kelly(mesh, s, umax, t_scale);
        Ok(fields::adapted_sizes(mesh, &eta, share))
    }
    fn need(&self) -> R<(&Mesh, &Results)> {
        match (&self.mesh, &self.results) {
            (Some(m), Some(r)) => Ok((&m.0, r)),
            _ => Err("There are no results yet: solve the model first (Solve › Solve).".into()),
        }
    }
    fn psi(&mut self) -> R<Vec<f64>> {
        let (mesh, r) = self.need()?;
        if let Some(p) = &r.psi {
            return Ok(p.clone());
        }
        let p = fields::stream_function_of(mesh, &r.solved.state, &mut SparseLu::default(), self.axi)?;
        self.results.as_mut().expect("checked").psi = Some(p.clone());
        Ok(p)
    }
    /// A formula's field at every node, by the formula's name.
    fn formula<'m>(&self, m: &'m Model, name: &str) -> R<(Vec<f64>, &'m FieldFormula)> {
        let (mesh, r) = self.need()?;
        let f = m.formulas.iter().find(|f| f.name == name).ok_or("That field formula no longer exists.")?;
        let v = fields::formula(mesh, &r.solved.state, &m.fluid, &m.params, &f.expr).map_err(|e| format!("{}: {e}", f.name))?;
        Ok((v, f))
    }
    /// A field at every node. "stream" also brings the levels for `lines` streamlines; "f:name"
    /// is the model's field formula of that name.
    pub fn field(&mut self, m: &Model, id: &str, lines: usize) -> R<NodalField> {
        if let Some(name) = id.strip_prefix("f:") {
            let (v, f) = self.formula(m, name)?;
            let [min, max] = fields::range(&v);
            return Ok(NodalField { id: id.into(), name: f.name.clone(), kind: f.kind.clone(), levels: vec![], values: v.iter().map(|x| *x as f32).collect(), min, max });
        }
        let psi = if id == "stream" { Some(self.psi()?) } else { None };
        let (mesh, r) = self.need()?;
        let (_, name, kind) = fields::FIELDS.iter().find(|f| f.0 == id).ok_or("That field does not exist.")?;
        let missing = if id == "temperature" { "This model has no temperature: turn heat on in Physics and solve again." } else { "This model has no turbulence model: choose Physics › Turbulence › Spalart–Allmaras and solve again." };
        let v = fields::nodal(mesh, &r.solved.state, id, psi.as_deref()).ok_or(missing)?;
        let [mut min, mut max] = fields::range(&v);
        // Playing a march back: one colour range for every frame, so the colours mean the same
        // throughout (the stream function, solved per frame, keeps its own).
        if r.shown.is_some() && id != "stream" {
            for f in &r.frames {
                if let Some(w) = fields::nodal(mesh, &State::from_vec(r.solved.dofs, &f.x), id, None) {
                    let [a, b] = fields::range(&w);
                    min = min.min(a);
                    max = max.max(b);
                }
            }
        }
        Ok(NodalField { id: id.into(), name: name.to_string(), kind: kind.to_string(), levels: if id == "stream" { fields::stream_levels(&v, lines.clamp(1, 200)) } else { vec![] }, values: v.iter().map(|x| *x as f32).collect(), min, max })
    }
    /// The smallest and largest value of every field there is (temperature only with heat), then
    /// the formulas' (a formula that cannot be worked out is left out).
    pub fn field_ranges(&mut self, m: &Model) -> R<Vec<FieldRange>> {
        if let Some(r) = &self.res3 {
            return Ok(flow_post::three::FIELDS3.iter().filter_map(|(id, name, kind)| {
                let v = flow_post::three::nodal3(&r.mesh, &r.solved.state, id)?;
                let [min, max] = fields::range(&v);
                Some(FieldRange { id: id.to_string(), name: name.to_string(), kind: kind.to_string(), min, max })
            }).collect());
        }
        let psi = self.psi()?;
        let (mesh, r) = self.need()?;
        let mut out: Vec<FieldRange> = fields::FIELDS.iter().filter_map(|(id, name, kind)| {
            let v = fields::nodal(mesh, &r.solved.state, id, Some(&psi))?;
            let [min, max] = fields::range(&v);
            Some(FieldRange { id: id.to_string(), name: name.to_string(), kind: kind.to_string(), min, max })
        }).collect();
        for f in &m.formulas {
            if let Ok((v, _)) = self.formula(m, &f.name) {
                let [min, max] = fields::range(&v);
                out.push(FieldRange { id: format!("f:{}", f.name), name: f.name.clone(), kind: f.kind.clone(), min, max });
            }
        }
        Ok(out)
    }
    /// The particle paths from the model's seed lines.
    pub fn paths(&self, m: &Model) -> R<Vec<Path>> {
        let (mesh, r) = self.need()?;
        let open = |b: u32| m.boundary(b).is_some_and(|b| matches!(b.kind, BcKind::Inlet { .. } | BcKind::Outlet { .. } | BcKind::PressureInlet { .. } | BcKind::Periodic { .. }));
        Ok(paths::paths(mesh, &r.solved.state, &r.locator, &m.seeds, &open))
    }
    /// What crosses one of the model's plot lines.
    pub fn across(&self, m: &Model, index: usize) -> R<Across> {
        let (mesh, r) = self.need()?;
        let l = m.lines.get(index).ok_or("That plot line no longer exists.")?;
        let v = Values::new(m, mesh, &r.solved.state, &r.solved.residual, r.solved.dofs);
        Ok(paths::across(mesh, &r.solved.state, &r.locator, l, m.physics.axisymmetric, v.scale(), m.fluid.rho * m.fluid.cp, m.physics.t_ref))
    }
    /// Velocity arrows on a grid of about `count` points: x, y, u, v.
    pub fn arrows(&self, m: &Model, count: usize) -> R<Vec<[f32; 4]>> {
        let (mesh, r) = self.need()?;
        let b = m.bounds().ok_or("The model has no flow region.")?;
        Ok(arrows(mesh, &r.solved.state, &r.locator, b, count).into_iter().map(|a| a.map(|v| v as f32)).collect())
    }
    pub fn probe(&self, x: f64, y: f64) -> R<Sample> {
        let (mesh, r) = self.need()?;
        Ok(sample(mesh, &r.solved.state, &r.locator, [x, y]))
    }
    pub fn probes(&self, m: &Model) -> R<Vec<(String, Sample)>> {
        let (mesh, r) = self.need()?;
        Ok(m.probes.iter().enumerate().map(|(i, p)| (if p.name.is_empty() { format!("Probe {}", i + 1) } else { p.name.clone() }, sample(mesh, &r.solved.state, &r.locator, [p.x, p.y]))).collect())
    }
    /// The solution along one of the model's plot lines: distance and values.
    pub fn line(&self, m: &Model, index: usize) -> R<Vec<(f64, Sample)>> {
        let (mesh, r) = self.need()?;
        let l = m.lines.get(index).ok_or("That plot line no longer exists.")?;
        Ok(along(mesh, &r.solved.state, &r.locator, l))
    }
    /// The values table: monitors, every boundary's numbers, the balances and the extremes.
    pub fn values(&self, m: &Model) -> R<Vec<ValueRow>> {
        if let Some(r) = &self.res3 {
            return self.values3(m, r);
        }
        let (mesh, r) = self.need()?;
        let v = Values::new(m, mesh, &r.solved.state, &r.solved.residual, r.solved.dofs);
        let mut out = vec![];
        let mut row = |group: &'static str, name: String, value: f64, kind: &'static str, note: &'static str| out.push(ValueRow { group, name, value, kind, note });
        let mut kinds = vec![];
        for mon in &m.monitors {
            let (value, kind) = monitor(&v, &r.locator, &mon.kind);
            row("Monitors", mon.name.clone(), value, kind, "");
            kinds.push(kind);
        }
        // In time: each monitor that has settled into an oscillation, over its last full period,
        // and the Strouhal number f L / U (the lift's frequency first, as a body sheds vortices).
        let sm = &r.summary;
        if sm.t.is_some() && sm.times.len() == sm.monitors.len() {
            let t: Vec<f64> = sm.times.iter().map(|x| x.t).collect();
            let mut strouhal: Option<(usize, f64)> = None;
            for (i, mon) in m.monitors.iter().enumerate() {
                let y: Vec<f64> = sm.monitors.iter().map(|v| v.get(i).copied().unwrap_or(f64::NAN)).collect();
                if !y.iter().all(|x| x.is_finite()) { continue; }
                let scale = y.iter().fold(0.0f64, |a, x| a.max(x.abs()));
                let Some(o) = flow_post::series::oscillation(&t, &y, 1e-6 * scale.max(1e-300)) else { continue };
                let kind = kinds.get(i).copied().unwrap_or("ratio");
                row("Oscillation", format!("{}: period", mon.name), o.period, "time", "from the last two upward crossings of its middle value");
                row("Oscillation", format!("{}: frequency", mon.name), o.frequency, "freq", "");
                row("Oscillation", format!("{}: lowest", mon.name), o.min, kind, "over the last full period");
                row("Oscillation", format!("{}: highest", mon.name), o.max, kind, "over the last full period");
                row("Oscillation", format!("{}: mean", mon.name), o.mean, kind, "over the last full period");
                let lift = matches!(mon.kind, MonitorKind::Lift { .. });
                if strouhal.is_none() || (lift && !matches!(m.monitors[strouhal.expect("set").0].kind, MonitorKind::Lift { .. })) {
                    strouhal = Some((i, o.frequency));
                }
            }
            let n = numbers(m);
            if let Some((i, f)) = strouhal {
                if n.speed > 0.0 && n.length > 0.0 {
                    row("Oscillation", format!("Strouhal number (from {})", m.monitors[i].name), f * n.length / n.speed, "ratio", "frequency × reference length / reference speed");
                }
            }
        }
        let heat = r.solved.dofs.heat;
        // Solid parts (0.2.6): the temperatures through each.
        for sh in m.shapes.iter().filter(|s| s.solid.is_some()) {
            if let Some([lo, hi, mean]) = v.solid_temperatures(sh.id) {
                row("Solids", format!("{}: lowest temperature", sh.name), lo, "temp", "");
                row("Solids", format!("{}: highest temperature", sh.name), hi, "temp", "");
                row("Solids", format!("{}: mean temperature", sh.name), mean, "temp", "over its area");
            }
            // 0.2.8: what each part gives the fluid, and how well it carries its heat out.
            if let Some(q) = v.solid_heat_to_fluid(sh.id) {
                row("Solids", format!("{}: heat into the fluid", sh.name), q, "power", if m.solver.time.on { "across its interface with the fluid; the heat stored right at it not counted" } else { "across its interface with the fluid" });
            }
            if let Some(eta) = v.solid_efficiency(sh.id) {
                row("Solids", format!("{}: surface efficiency", sh.name), eta, "ratio", "(mean surface − reference) ÷ (farthest − reference) temperature");
            }
        }
        for b in m.boundaries.iter().filter(|b| mesh.edges.iter().any(|e| e.boundary == b.id)) {
            match b.kind {
                BcKind::Inlet { .. } | BcKind::Outlet { .. } | BcKind::PressureInlet { .. } | BcKind::Periodic { .. } => {
                    row("Boundaries", format!("{}: flow out", b.name), v.flow_rate(b.id), "flow", "");
                    row("Boundaries", format!("{}: mean pressure", b.name), v.mean_pressure(b.id), "pressure", "");
                    if heat { row("Boundaries", format!("{}: mean temperature", b.name), v.mean_temperature(b.id), "temp", ""); }
                }
                BcKind::Wall { .. } => {
                    let f = v.force(b.id);
                    row("Boundaries", format!("{}: force x", b.name), f[0], "force", "");
                    row("Boundaries", format!("{}: force y", b.name), f[1], "force", "");
                    if heat && b.heat != HeatBc::Insulated {
                        row("Boundaries", format!("{}: heat into the fluid", b.name), v.heat_flow(b.id), "power", "");
                        if matches!(b.heat, HeatBc::Temperature { .. }) && numbers(m).dt > 0.0 { row("Boundaries", format!("{}: Nusselt number", b.name), v.nusselt(b.id), "ratio", ""); }
                    }
                }
                BcKind::Symmetry => {}
            }
            if heat && matches!(b.heat, HeatBc::Convective { .. }) && !matches!(b.kind, BcKind::Wall { .. }) {
                row("Boundaries", format!("{}: heat into the fluid", b.name), v.heat_flow(b.id), "power", "");
            }
        }
        // Solved by an outside program (0.2.13): its own surface forces beside those worked out from its answer.
        let (group, from) = if r.summary.solver.starts_with("OpenFOAM") { ("OpenFOAM's own forces", "from OpenFOAM's forces function object: a cross-check") } else { ("SU2's own forces", "from SU2's history: a cross-check") };
        for (id, f) in &r.summary.external_forces {
            let Some(b) = m.boundary(*id) else { continue };
            let d = v.flow_dir();
            row(group, format!("{}: force x", b.name), f[0], "force", from);
            row(group, format!("{}: force y", b.name), f[1], "force", "");
            row(group, format!("{}: drag", b.name), f[0] * d[0] + f[1] * d[1], "force", "along the oncoming flow");
            row(group, format!("{}: lift", b.name), -f[0] * d[1] + f[1] * d[0], "force", "across the flow, to its left");
        }
        let (net, inflow) = v.balance();
        row("Balances", "Flow in".into(), inflow, "flow", "");
        row("Balances", "Net flow through all boundaries".into(), net, "flow", if r.summary.solver.is_empty() { "mass conservation: should be near zero" } else { "mass conservation: the outside program conserves mass on its own cells, so this shows how far its answer, read onto Datum Flow's mesh, is from doing so there" });
        if heat {
            let (conducted, carried) = v.heat_balance();
            row("Balances", "Heat conducted in through boundaries".into(), conducted, "power", "");
            // In time the fluid also stores heat: conducted in = carried out + the rate it stores.
            let sm = &r.summary;
            let rate = if sm.t.is_some() && sm.stored.len() == sm.times.len() {
                let t: Vec<f64> = sm.times.iter().map(|x| x.t).collect();
                let at = match r.shown { Some(k) => r.frames[k].t, None => sm.t.unwrap_or(0.0) };
                flow_post::series::rate(&t, &sm.stored, at)
            } else { None };
            match rate {
                Some(q) => {
                    row("Balances", "Heat carried out by the flow".into(), carried, "power", "");
                    row("Balances", "Heat stored in the fluid".into(), v.heat_stored(), "energy", "above the reference temperature");
                    row("Balances", "Rate the fluid stores heat".into(), q, "power", "with the heat carried out, should match the heat conducted in");
                }
                None => row("Balances", "Heat carried out by the flow".into(), carried, "power", "should match the heat conducted in"),
            }
        }
        for (i, l) in m.lines.iter().enumerate() {
            let x = self.across(m, i)?;
            let name = if l.name.is_empty() { format!("Line {}", i + 1) } else { l.name.clone() };
            row("Plot lines", format!("{name}: flow across"), x.flow, "flow", "left to right, walking from its start to its end");
            if heat {
                row("Plot lines", format!("{name}: heat carried across"), x.heat, "power", "");
                row("Plot lines", format!("{name}: mean temperature across"), x.temperature, "temp", "weighted by the flow");
            }
        }
        if !m.seeds.is_empty() {
            let all = self.paths(m)?;
            for (i, sd) in m.seeds.iter().enumerate() {
                let name = if sd.name.is_empty() { format!("Seed line {}", i + 1) } else { sd.name.clone() };
                let mine: Vec<&Path> = all.iter().filter(|p| p.seed == i).collect();
                let left: Vec<f64> = mine.iter().filter(|p| p.end == "left").map(|p| p.time).collect();
                row("Particle paths", format!("{name}: particles that leave"), left.len() as f64, "", "through an inlet or outlet");
                if !left.is_empty() {
                    row("Particle paths", format!("{name}: shortest time to leave"), left.iter().copied().fold(f64::INFINITY, f64::min), "time", "");
                    row("Particle paths", format!("{name}: mean time to leave"), left.iter().sum::<f64>() / left.len() as f64, "time", "");
                    row("Particle paths", format!("{name}: longest time to leave"), left.iter().copied().fold(0.0, f64::max), "time", "");
                }
                let loops = mine.iter().filter(|p| p.end == "loop").count();
                if loops > 0 { row("Particle paths", format!("{name}: particles going round a closed path"), loops as f64, "", "caught in a recirculation"); }
            }
        }
        let s = &r.solved.state;
        row("Extremes", "Largest speed".into(), s.u.iter().map(|u| u[0].hypot(u[1])).fold(0.0, f64::max), "speed", "");
        let pr = fields::range(&s.p);
        row("Extremes", "Lowest pressure".into(), pr[0], "pressure", "");
        row("Extremes", "Highest pressure".into(), pr[1], "pressure", "");
        if heat {
            let tr = fields::range(&s.t);
            row("Extremes", "Lowest temperature".into(), tr[0], "temp", "");
            row("Extremes", "Highest temperature".into(), tr[1], "temp", "");
        }
        Ok(out)
    }
    /// The results as a VTU file, the model's formulas included.
    pub fn vtu(&self, m: &Model) -> R<String> {
        let extra: Vec<(String, Vec<f64>)> = m.formulas.iter().filter_map(|f| self.formula(m, &f.name).ok().map(|(v, _)| (f.name.clone(), v))).collect();
        let (mesh, r) = self.need()?;
        Ok(flow_post::export::vtu(mesh, &r.solved.state, &extra))
    }
    pub fn probes_csv(&self, m: &Model) -> R<String> {
        let heat = self.need()?.1.solved.dofs.heat;
        Ok(flow_post::export::probes_csv(m.units, heat, &self.probes(m)?))
    }
    pub fn line_csv(&self, m: &Model, index: usize) -> R<String> {
        let heat = self.need()?.1.solved.dofs.heat;
        Ok(flow_post::export::line_csv(m.units, heat, &self.line(m, index)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::examples;

    #[test]
    fn a_session_meshes_checks_solves_and_reads_the_cylinder() {
        let m = examples::example("cylinder").unwrap();
        let mut e = Engine::default();
        assert!(e.field(&m, "speed", 0).unwrap_err().contains("no results yet") && !e.has_mesh());
        let view = e.mesh(&m, 7).unwrap();
        assert!(view.tris.len() == 6 * view.quality.elements && view.nodes.len() == 2 * view.quality.nodes && view.edges.len() % 4 == 0 && e.revision == 7);
        assert_eq!(e.check(&m)[0].text, "Ready to solve.");
        let mut seen = vec![];
        let s = e.solve_now(&m, 7, &mut |p| { seen.push(p.clone()); true }).unwrap();
        assert!(s.converged && s.advice.is_empty() && s.history.len() == seen.len() && s.monitors.len() == seen.len(), "{}", s.message);
        assert!(s.monitor_names == ["Drag on the cylinder", "Lift on the cylinder"] && s.monitor_kinds == ["force", "force"]);
        // The drag coefficient (force × 500) of the benchmark, on the example's own mesh: 5.5795.
        let rows = e.values(&m).unwrap();
        let get = |name: &str| rows.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}")).value;
        assert!((get("Drag on the cylinder") * 500.0 - 5.5795).abs() < 0.002 && (get("Lift on the cylinder") * 500.0 - 0.0106).abs() < 0.0005, "{}", get("Drag on the cylinder") * 500.0);
        // The monitors were followed while solving and end at the same value.
        assert!((seen.last().unwrap().monitors[0] - get("Drag on the cylinder")).abs() < 1e-12);
        assert!(get("Net flow through all boundaries").abs() < 1e-12 * get("Flow in") && (get("Flow in") - 0.2 * 0.41).abs() < 1e-9);
        assert!((get("Cylinder: force x") - get("Drag on the cylinder")).abs() < 1e-12);
        // Pressure difference front to back: 0.1175.
        let dp = e.probe(0.15, 0.2).unwrap().pressure - e.probe(0.25, 0.2).unwrap().pressure;
        assert!((dp - 0.1175).abs() < 0.0005, "{dp}");
        assert!(!e.probe(0.2, 0.2).unwrap().inside);
        // Fields, streamlines, arrows, lines and files.
        let f = e.field(&m, "speed", 0).unwrap();
        assert!(f.values.len() == view.quality.nodes && f.min == 0.0 && f.max > 0.3 && f.max < 0.45 && f.kind == "speed" && f.levels.is_empty());
        let psi = e.field(&m, "stream", 20).unwrap();
        assert!(psi.levels.len() == 20 && (psi.max - psi.min - 0.2 * 0.41).abs() < 1e-3);
        assert!(e.field(&m, "temperature", 0).unwrap_err().contains("no temperature") && e.field(&m, "nope", 0).is_err());
        // Every field's range at once: the same as one by one, and no temperature without heat.
        let ranges = e.field_ranges(&m).unwrap();
        assert!(ranges.len() == 6 && !ranges.iter().any(|r| r.id == "temperature"));
        let speed = ranges.iter().find(|r| r.id == "speed").unwrap();
        assert!(speed.min == f.min && speed.max == f.max && speed.kind == "speed");
        assert!(e.arrows(&m, 300).unwrap().len() > 200);
        assert_eq!(e.line(&m, 0).unwrap().len(), 201);
        assert!(e.line(&m, 9).is_err() && e.probes(&m).unwrap().len() == 2);
        assert!(e.vtu(&m).unwrap().contains("UnstructuredGrid") && e.probes_csv(&m).unwrap().lines().count() == 3 && e.line_csv(&m, 0).unwrap().lines().count() == 202);
        // Solving again resumes from the answer: one iteration.
        let again = e.solve_now(&m, 7, &mut |_| true).unwrap();
        assert!(again.converged && again.history.len() == 1);
        // A new mesh drops the results.
        e.mesh(&m, 8).unwrap();
        assert!(!e.has_results() && e.has_mesh());
    }

    #[test]
    fn formulas_lines_and_seed_lines_reach_the_values_table_and_the_files() {
        let mut m = examples::example("cylinder").unwrap();
        m.formulas = vec![FieldFormula { name: "Total pressure".into(), expr: "p + 0.5*rho*speed^2".into(), kind: "pressure".into() }];
        m.lines = vec![Line { name: "Behind".into(), a: [1.0, 0.0], b: [1.0, 0.41], n: 11 }];
        m.seeds = vec![Seed { name: "Upstream".into(), a: [0.05, 0.05], b: [0.05, 0.36], n: 7 }];
        let mut e = Engine::default();
        e.solve_now(&m, 1, &mut |_| true).unwrap();
        let f = e.field(&m, "f:Total pressure", 0).unwrap();
        assert!(f.kind == "pressure" && f.name == "Total pressure" && f.max > 0.0 && f.values.len() == e.field(&m, "speed", 0).unwrap().values.len());
        assert!(e.field(&m, "f:Gone", 0).unwrap_err().contains("no longer exists"));
        assert!(e.field_ranges(&m).unwrap().iter().any(|r| r.id == "f:Total pressure" && r.kind == "pressure"));
        assert!(e.vtu(&m).unwrap().contains("Name=\"Total pressure\""));
        let rows = e.values(&m).unwrap();
        let get = |name: &str| rows.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}")).value;
        // The flow across a line behind the cylinder is the flow in (to the weak mass balance).
        assert!((get("Behind: flow across") / get("Flow in") - 1.0).abs() < 1e-3, "{}", get("Behind: flow across"));
        // Seven particles; none starts on a wall, so all reach the outlet, the slowest near the walls.
        assert_eq!(get("Upstream: particles that leave"), 7.0);
        assert!(get("Upstream: shortest time to leave") > 2.2 / 0.3 && get("Upstream: longest time to leave") > get("Upstream: mean time to leave"));
        let p = e.paths(&m).unwrap();
        assert!(p.len() == 7 && p.iter().all(|p| p.end == "left" && p.points.last().unwrap()[0] > 2.2 - 1e-6), "{:?}", p.iter().map(|p| (p.end, *p.points.last().unwrap())).collect::<Vec<_>>());
    }

    #[test]
    fn a_blocked_or_failed_solve_says_why_and_what_to_try() {
        let mut e = Engine::default();
        let mut m = examples::example("channel").unwrap();
        m.boundaries[1].kind = BcKind::Wall { u: [0.0; 2] };
        let err = e.solve_now(&m, 1, &mut |_| true).unwrap_err();
        assert!(err.contains("no outlet") && err.contains("pressure outlet"), "{err}");
        // A cavity far too fast for its mesh, with continuation off and few iterations: no
        // convergence, a message and advice, and still a flow to look at.
        let mut m = examples::cavity(20_000.0);
        m.mesh = MeshSettings { size: 0.1, wall: 1.0, corner: 1.0, ..Default::default() };
        m.solver = SolverSettings { max_iter: 6, continuation: Continuation::Off, allow_turbulent: true, ..Default::default() };
        let s = e.solve_now(&m, 2, &mut |_| true).unwrap();
        assert!(!s.converged && s.message.starts_with("Did not converge") && !s.advice.is_empty(), "{s:?}");
        assert!(s.advice.iter().any(|a| a.contains("Raise Re in steps")) && e.has_results());
        // Stopped by the user.
        let m = examples::example("cavity-100").unwrap();
        let s = e.solve_now(&m, 3, &mut |_| false).unwrap();
        assert!(s.stopped && !s.converged && s.advice.is_empty());
    }

    fn solved(id: &str) -> (Model, Engine, Summary, f64) {
        let m = examples::example(id).unwrap();
        let mut e = Engine::default();
        let t = std::time::Instant::now();
        let s = e.solve_now(&m, 1, &mut |_| true).unwrap_or_else(|err| panic!("{id}: {err}"));
        (m, e, s, t.elapsed().as_secs_f64())
    }
    fn conserves(id: &str, limit: f64, most_newton: usize) {
        let (m, e, s, secs) = solved(id);
        assert!(s.converged, "{id}: {}", s.message);
        let rows = e.values(&m).unwrap();
        let get = |name: &str| rows.iter().find(|r| r.name == name).map(|r| r.value).unwrap_or(f64::NAN);
        let n = numbers(&m);
        // Net flow against the flow in, or (a closed box) against speed × size.
        let scale = get("Flow in").max(n.speed.max(get("Largest speed")) * n.length * 1e-3);
        assert!(get("Net flow through all boundaries").abs() <= 1e-9 * scale, "{id}: net {} of {}", get("Net flow through all boundaries"), scale);
        // Newton takes over after the Picard start and finishes in a few steps. A model solved in
        // time instead reaches its end time (a step whose prediction already meets the tolerance
        // needs no iteration).
        let newton = s.history.iter().filter(|h| h.kind == "Newton").count();
        if m.solver.time.on {
            assert!(s.t == Some(m.solver.time.end) && !s.times.is_empty(), "{id}: {}", s.message);
        } else {
            assert!(newton <= most_newton && s.stats.steps == 0, "{id}: {newton} Newton steps, {} continuation steps", s.stats.steps);
        }
        assert!(secs < limit, "{id} took {secs:.0} s");
        eprintln!("{id}: {} unknowns, {} iterations ({newton} Newton), {secs:.1} s", s.stats.unknowns, s.history.len());
    }

    #[test]
    fn examples_conserve_mass_and_converge_in_a_few_newton_steps() {
        for id in ["channel", "cavity-100", "cylinder", "heated-1e4", "heatsink"] {
            conserves(id, 120.0, 8);
        }
    }

    #[test]
    fn a_3d_mesh_follows_its_drawing_and_an_imported_one_stays_until_another_model() {
        let mut m = examples::duct_3d();
        m.three.as_mut().unwrap().size = 0.1;
        let mut e = Engine::default();
        let v = e.mesh3(&m, "").unwrap();
        assert!(v.hex && v.report.open_edges == 0 && v.tags.iter().any(|t| t.name == "Cylinder" && t.bc == "wall"));
        assert!(v.tri_edges.len() == v.tri_tag.len() && v.tris.len() == 3 * v.tri_tag.len());
        // An edit elsewhere keeps it; a change of the drawing hides it; going back shows it again.
        e.invalidate();
        assert!(e.mesh3_view(&m).is_some());
        let mut n = m.clone();
        n.three.as_mut().unwrap().sweep = Sweep3::Extrude { depth: 0.2 };
        assert!(e.mesh3_view(&n).is_none() && e.msh(&n).is_err());
        assert!(e.mesh3_view(&m).is_some() && e.msh(&m).unwrap().starts_with("$MeshFormat\n4.1"));
        // An imported mesh stays through edits of the model, until another model is opened.
        let text = e.msh(&m).unwrap();
        e.import_mesh(&n, "duct.msh", &text, 1.0).unwrap();
        e.invalidate();
        assert!(e.mesh3_view(&n).is_some_and(|v| v.imported.as_deref() == Some("duct.msh")));
        e.forget();
        assert!(e.mesh3_view(&n).is_none());
        // A 2D model has no 3D mesh to make, and says how to get one.
        assert!(e.mesh3(&examples::channel(), "").unwrap_err().contains("Extrude or Revolve"));
    }

    #[test]
    fn a_3d_model_solves_in_3d_and_reads_its_values_fields_and_cuts() {
        // The duct example on a coarse 3D mesh: Solve makes the 3D mesh, solves it in 3D (0.2.12).
        let mut m = examples::duct_3d();
        m.three.as_mut().unwrap().size = 0.12;
        let mut e = Engine::default();
        assert_eq!(e.check(&m)[0].text, "The setup is complete.");
        let s = e.solve_now(&m, 3, &mut |_| true).unwrap();
        assert!(s.converged && e.has_results() && !e.has_mesh() && s.stats.unknowns > 1000, "{}", s.message);
        assert!(s.monitor_kinds == ["force", "force"] && s.monitors.len() == s.history.len());
        assert_eq!(e.check(&m)[0].text, "Ready to solve.");
        let rows = e.values(&m).unwrap();
        let get = |name: &str| rows.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}")).value;
        assert!(get("Net flow over the flow in").abs() < 1e-9 && (get("Flow in") - 0.2 * 0.41 * 0.41).abs() < 1e-9 * get("Flow in"));
        assert!((get("Cylinder: drag") - get("Drag on the cylinder")).abs() < 1e-15 && get("Cylinder: drag") > 0.0);
        assert!(get("Pressure difference, Front of the cylinder − Back of the cylinder") > 0.1);
        // The field on the surface (one value per node of the view) and a cut through the middle.
        let view = e.mesh3_view(&m).unwrap();
        let f = e.field3(&m, "speed", Some((2, 0.205))).unwrap();
        assert!(f.surface.len() == view.nodes.len() / 3 && f.min == 0.0 && f.max > 0.4);
        let cut = f.slice.unwrap();
        assert!(cut.values.len() > 100 && cut.points.len() == 3 * cut.values.len() && cut.points.chunks(3).all(|p| (p[2] - 0.205).abs() < 1e-6));
        assert!(e.field3(&m, "nope", None).is_err() && e.field_ranges(&m).unwrap().len() == 5);
        let p = e.probes3(&m).unwrap();
        assert!(p.len() == 2 && p.iter().all(|x| x.1.inside));
        // Resuming starts from the answer; an edit of the model drops the results.
        assert_eq!(e.solve_now(&m, 3, &mut |_| true).unwrap().history.len(), 1);
        e.invalidate();
        assert!(!e.has_results() && e.field3(&m, "speed", None).is_err());
        // A face set without a boundary refuses the solve, saying which.
        let mut n = m.clone();
        n.boundaries.retain(|b| b.name != "Cylinder");
        assert!(e.solve_now(&n, 4, &mut |_| true).unwrap_err().contains("Cylinder"));
    }

    #[test]
    #[ignore = "the slower examples: run in release mode, nightly and before a release"]
    fn every_example_solves_in_under_a_minute_and_conserves_mass() {
        for (id, _, _) in examples::EXAMPLES {
            // Ra 10⁶ needs damped Newton steps at first: more of them, still no continuation.
            // The vortex-shedding example takes minutes; the verification's 2D-2 case solves it.
            // The turbulent channel is solved by its own test (the turbulence model takes more iterations).
            if id != "empty" && id != "cylinder-100" && id != "duct-3d" && id != "channel-turbulent" { conserves(id, 60.0, if id == "heated-1e6" { 20 } else { 10 }); }
        }
    }

    #[test]
    #[ignore = "release mode: the turbulent example"]
    fn the_turbulent_channel_example_solves_conserves_mass_and_shows_its_fields() {
        let (m, mut e, s, secs) = solved("channel-turbulent");
        eprintln!("{} in {secs:.1} s, {} unknowns", s.message, s.stats.unknowns);
        assert!(s.converged, "{}", s.message);
        let rows = e.values(&m).unwrap();
        let get = |name: &str| rows.iter().find(|r| r.name == name).map(|r| r.value).unwrap_or(f64::NAN);
        assert!(get("Net flow through all boundaries").abs() <= 1e-9 * get("Flow in"), "{}", get("Net flow through all boundaries"));
        for id in ["nut", "nutilde", "walldist"] {
            let f = e.field(&m, id, 0).unwrap();
            assert!(f.max > 0.0 && f.min >= -1e-12 * f.max.max(1.0) || id == "nutilde", "{id}: {} to {}", f.min, f.max);
        }
        // The model's fields come back from the file exactly, and only for the same model.
        let v = e.to_file(&m, 1).unwrap();
        assert!(v["nt"].is_string() && v["summary"]["history"][0].as_array().unwrap().len() == 7);
        let mut back = Engine::default();
        back.from_file(&m, &v, 1).unwrap();
        assert_eq!(back.field(&m, "nut", 0).unwrap().values, e.field(&m, "nut", 0).unwrap().values);
        assert_eq!(back.summary().unwrap().history.last().unwrap().turbulence, s.history.last().unwrap().turbulence);
        let mut laminar = m.clone();
        laminar.physics.turbulence.model = TurbModel::Laminar;
        assert!(Engine::default().from_file(&laminar, &v, 1).is_err());
        for r in &rows { eprintln!("{}: {} = {}", r.group, r.name, r.value); }
    }

    #[test]
    #[ignore = "the speed gate: run in release mode, nightly and before a release"]
    fn two_hundred_thousand_unknowns_solve_within_a_few_minutes() {
        let mut m = examples::cavity(100.0);
        m.mesh = MeshSettings { size: 0.0069, wall: 1.0, corner: 1.0, ..Default::default() };
        let mut e = Engine::default();
        let t = std::time::Instant::now();
        let s = e.solve_now(&m, 1, &mut |_| true).unwrap();
        let secs = t.elapsed().as_secs_f64();
        eprintln!("speed gate: {} unknowns, {} iterations, {secs:.0} s", s.stats.unknowns, s.history.len());
        assert!(s.converged && s.stats.unknowns >= 200_000, "{} unknowns: {}", s.stats.unknowns, s.message);
        assert!(secs < 300.0, "{secs:.0} s");
    }

    #[test]
    fn a_coarser_and_a_finer_mesh_agree_on_the_examples_numbers() {
        // Mesh independence: halving the element size moves each example's key number only a little.
        let key = |id: &str, factor: f64, name: &str| -> f64 {
            let mut m = examples::example(id).unwrap();
            m.mesh.size /= factor;
            for r in &mut m.mesh.refine { r.size /= factor; }
            let mut e = Engine::default();
            assert!(e.solve_now(&m, 1, &mut |_| true).unwrap().converged);
            e.values(&m).unwrap().iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}")).value
        };
        for (id, name, within) in [("channel", "Pressure drop", 1e-9), ("cylinder", "Drag on the cylinder", 2e-3), ("heated-1e4", "Nusselt number, warm wall", 2e-3), ("heatsink", "Heat removed from the fin", 1e-2), ("heatsink", "Pressure drop", 1e-2)] {
            let (coarse, fine) = (key(id, 0.7, name), key(id, 1.4, name));
            assert!((coarse - fine).abs() <= within * fine.abs(), "{id} {name}: {coarse} on the coarse mesh, {fine} on the fine one");
            eprintln!("{id} {name}: {coarse:.6e} → {fine:.6e} ({:.1e})", (coarse - fine).abs() / fine.abs());
        }
    }

    #[test]
    fn results_kept_in_the_file_come_back_exactly_and_only_for_the_same_model() {
        let m = examples::example("heatsink").unwrap();
        let mut e = Engine::default();
        assert!(e.to_file(&m, 1).is_none());
        e.solve_now(&m, 1, &mut |_| true).unwrap();
        assert!(e.to_file(&m, 2).is_none(), "results of another revision are not stored");
        let stored = e.to_file(&m, 1).unwrap();
        let text = flow_core::file::write_with(&m, Some(&stored));
        let plain = flow_core::file::write(&m);
        eprintln!("heat sink file: {} kB with results, {} kB without", text.len() / 1024, plain.len() / 1024);
        let (m2, notes, results) = flow_core::file::read_all(&text).unwrap();
        assert!(notes.is_empty() && m2 == m);
        let mut f = Engine::default();
        f.from_file(&m2, results.as_ref().unwrap(), 5).unwrap();
        assert!(f.has_results() && f.has_mesh() && f.revision == 5);
        // Every number reads back the same: values, fields, the history.
        let (a, b) = (e.values(&m).unwrap(), f.values(&m2).unwrap());
        assert!(a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.name == y.name && (x.value == y.value || (x.value.is_nan() && y.value.is_nan()))));
        assert_eq!(e.field(&m, "temperature", 0).unwrap().values, f.field(&m, "temperature", 0).unwrap().values);
        let (sa, sb) = (e.summary().unwrap(), f.summary().unwrap());
        assert!(sa.history == sb.history && sa.monitors == sb.monitors && sa.monitor_kinds == sb.monitor_kinds && sa.message == sb.message && sb.converged);
        assert_eq!(e.mesh_view().unwrap().angle, f.mesh_view().unwrap().angle);
        // Solving again resumes from the stored answer: one iteration.
        assert_eq!(f.solve_now(&m2, 5, &mut |_| true).unwrap().history.len(), 1);
        // A model changed outside the app, or damaged data: the results are refused, in words.
        let mut changed = m.clone();
        changed.fluid.mu *= 1.01;
        let mut g = Engine::default();
        assert!(g.from_file(&changed, &stored, 1).unwrap_err().contains("do not match") && !g.has_results());
        let mut bad = stored.clone();
        bad["u"] = json!("AAAA");
        assert!(g.from_file(&m, &bad, 1).unwrap_err().contains("damaged") && !g.has_results());
        bad = stored.clone();
        bad["mesh"]["tris"] = json!("not base64!");
        assert!(g.from_file(&m, &bad, 1).is_err());
        // The view is not part of the fingerprint: a different field shown keeps the results.
        let mut shown = m.clone();
        shown.view.field = "speed".into();
        assert!(g.from_file(&shown, &stored, 1).is_ok());
    }

    #[test]
    fn a_flow_followed_in_time_keeps_its_steps_stops_carries_on_and_reads_back() {
        let mut m = examples::cavity(100.0);
        m.mesh.size = 0.1;
        m.solver.time = TimeSettings { on: true, end: 1.0, ..Default::default() };
        // Stopped after the fifth step, then carried on to the end.
        let mut e = Engine::default();
        let mut steps = 0;
        let s = e.solve_now(&m, 1, &mut |p| { if p.time.is_some() { steps += 1; } steps < 5 }).unwrap();
        assert!(s.stopped && !s.converged && s.times.len() == 5 && s.t == Some(s.times[4].t), "{}", s.message);
        assert!(s.message.contains("Stopped at t ="), "{}", s.message);
        let (mut inner, mut outer) = (0, 0);
        let s = e.solve_now(&m, 1, &mut |p| { if p.inner { inner += 1 } else { outer += 1 }; true }).unwrap();
        assert!(s.converged && s.t == Some(1.0) && inner > outer && outer + 5 == s.times.len(), "{} {:?}", s.message, s.t);
        assert!(s.times.windows(2).all(|w| w[1].t > w[0].t && w[1].step == w[0].step + 1), "the steps go on from the stop");
        assert!(s.monitors.len() == s.times.len() && s.history.len() == s.times.len());
        // The steps grow as the flow settles; the lid has set the centre moving.
        assert!(s.times.last().unwrap().dt > 10.0 * s.times[0].dt);
        assert!(s.monitors.last().unwrap()[0] > 0.05);
        // A file keeps the steps; solving again from the end starts from rest.
        let f = e.to_file(&m, 1).unwrap();
        let mut back = Engine::default();
        back.from_file(&m, &f, 1).unwrap();
        let b = back.summary().unwrap();
        assert!(b.times == s.times && b.t == Some(1.0) && b.monitors == s.monitors);
        let again = back.solve_now(&m, 1, &mut |_| true).unwrap();
        assert!(again.times[0].step == 1 && again.times[0].t < 0.01, "a march that reached its end starts again from rest");
        // Steady models are unchanged: no steps, no time.
        let mut st = examples::cavity(100.0);
        st.mesh.size = 0.1;
        let ss = Engine::default().solve_now(&st, 1, &mut |p| { assert!(p.time.is_none() && !p.inner); true }).unwrap();
        assert!(ss.converged && ss.t.is_none() && ss.times.is_empty());
    }

    #[test]
    fn a_monitor_that_swings_gets_its_period_extremes_and_strouhal_number() {
        let mut m = examples::cavity(100.0);
        m.mesh.size = 0.1;
        m.solver.time = TimeSettings { on: true, end: 2.0, max_step: 0.01, ..Default::default() };
        m.monitors = vec![Monitor { name: "Drag".into(), kind: MonitorKind::Drag { boundary: 2 } }, Monitor { name: "Lift".into(), kind: MonitorKind::Lift { boundary: 2 } }];
        let mut e = Engine::default();
        e.solve_now(&m, 1, &mut |_| true).unwrap();
        // The march here barely swings; give its history a known swing to read back.
        let r = e.results.as_mut().unwrap();
        let t: Vec<f64> = r.summary.times.iter().map(|x| x.t).collect();
        r.summary.monitors = t.iter().map(|t| vec![2.0 + 0.1 * (2.0 * std::f64::consts::PI * t / 0.4).cos(), 0.5 * (2.0 * std::f64::consts::PI * t / 0.2).sin()]).collect();
        let rows = e.values(&m).unwrap();
        let get = |n: &str| rows.iter().find(|r| r.name == n).unwrap_or_else(|| panic!("{n}: {:?}", rows.iter().map(|r| &r.name).collect::<Vec<_>>())).value;
        assert!((get("Lift: period") - 0.2).abs() < 1e-3 && (get("Lift: frequency") - 5.0).abs() < 0.05);
        assert!((get("Lift: highest") - 0.5).abs() < 2e-3 && (get("Lift: lowest") + 0.5).abs() < 2e-3, "{} {}", get("Lift: highest"), get("Lift: lowest"));
        assert!((get("Drag: period") - 0.4).abs() < 2e-3 && (get("Drag: mean") - 2.0).abs() < 1e-2);
        // f L / U with the lid's speed (1 m/s) and the box's size (1 m), from the lift.
        let n = numbers(&m);
        assert!((get("Strouhal number (from Lift)") - 5.0 * n.length / n.speed).abs() < 0.05 * n.length / n.speed);
        assert!(rows.iter().find(|r| r.name == "Lift: frequency").unwrap().kind == "freq");
        // A steady model has no oscillation group.
        let mut st = m.clone();
        st.solver.time.on = false;
        let mut es = Engine::default();
        es.solve_now(&st, 1, &mut |_| true).unwrap();
        assert!(es.values(&st).unwrap().iter().all(|r| r.group != "Oscillation"));
    }

    #[test]
    fn a_march_keeps_frames_to_play_back_without_changing_the_saved_results() {
        let mut m = examples::cavity(100.0);
        m.mesh.size = 0.1;
        m.solver.time = TimeSettings { on: true, end: 2.0, frames: 8, ..Default::default() };
        let mut e = Engine::default();
        let s = e.solve_now(&m, 1, &mut |_| true).unwrap();
        assert_eq!(s.frames.len(), 8);
        assert!(s.frames.iter().enumerate().all(|(k, t)| (t - 0.25 * (k + 1) as f64).abs() < 1e-12), "{:?}", s.frames);
        let last = e.field(&m, "speed", 0).unwrap();
        let saved = e.to_file(&m, 1).unwrap();
        // The last frame is the last time.
        assert!((e.show_frame(Some(7)).unwrap() - 2.0).abs() < 1e-12);
        let f7 = e.field(&m, "speed", 0).unwrap();
        assert!(f7.values.iter().zip(&last.values).all(|(a, b)| (a - b).abs() <= 1e-6 * last.max as f32));
        // An early frame: the eddy is still forming; its colour range is that of every frame.
        assert!((e.show_frame(Some(0)).unwrap() - 0.25).abs() < 1e-12);
        let f0 = e.field(&m, "speed", 0).unwrap();
        assert!(f0.values.iter().zip(&last.values).any(|(a, b)| (a - b).abs() > 0.01));
        assert!(f0.max >= last.max && f0.min <= last.min);
        let centre = |e: &Engine| e.probe(0.5, 0.5).unwrap().speed;
        let early = centre(&e);
        assert_eq!(e.shown_frame(), Some(0));
        // Saving keeps the last time, whichever frame is shown.
        assert_eq!(e.to_file(&m, 1).unwrap(), saved);
        assert!((e.show_frame(None).unwrap() - 2.0).abs() < 1e-12);
        assert!(centre(&e) > early && e.field(&m, "speed", 0).unwrap().values == last.values);
        assert!(e.show_frame(Some(99)).is_err());
        // No frames when none are asked for.
        m.solver.time.frames = 0;
        assert!(Engine::default().solve_now(&m, 1, &mut |_| true).unwrap().frames.is_empty());
    }

    #[test]
    fn a_box_warming_in_time_balances_the_heat_it_stores() {
        let mut m = examples::example("heated-warming").unwrap();
        m.mesh.size = 0.1;
        m.solver.time.end = 0.05;
        let mut e = Engine::default();
        let s = e.solve_now(&m, 1, &mut |_| true).unwrap();
        assert!(s.converged && s.stored.len() == s.times.len());
        let rows = e.values(&m).unwrap();
        let get = |n: &str| rows.iter().find(|r| r.name == n).unwrap_or_else(|| panic!("{n}")).value;
        // Heat comes in (the box starts cold) and is stored; nothing is carried out of a closed box.
        let (conducted, rate) = (get("Heat conducted in through boundaries"), get("Rate the fluid stores heat"));
        assert!(conducted > 0.0 && (conducted - rate).abs() < 1e-2 * conducted, "{conducted} {rate}");
        assert!(get("Heat stored in the fluid") < 0.0 && s.stored.last().unwrap() > &s.stored[0], "it warms from below the reference");
        let mon = |n: &str| s.monitors.last().unwrap()[s.monitor_names.iter().position(|x| x == n).unwrap()];
        assert!((mon("Heat stored in the fluid") - get("Heat stored in the fluid")).abs() < 1e-12);
        assert!(mon("Temperature at the centre") < 293.15 && mon("Temperature at the centre") > 293.15 - 0.5 - 1e-9);
        // The file keeps the stored heat; reopened, the balance is the same.
        let f = e.to_file(&m, 1).unwrap();
        let mut back = Engine::default();
        back.from_file(&m, &f, 1).unwrap();
        assert!(back.values(&m).unwrap().iter().any(|r| r.name == "Rate the fluid stores heat" && (r.value - rate).abs() < 1e-12 * rate.abs().max(1.0)));
        // A ramp: the warm wall starts at the starting temperature, so the first step takes in far less heat.
        let mut ramped = m.clone();
        ramped.solver.time.ramp = 0.02;
        let mut er = Engine::default();
        let sr = er.solve_now(&ramped, 1, &mut |_| true).unwrap();
        let heat = |s: &Summary| s.monitors[0][s.monitor_names.iter().position(|x| x.starts_with("Heat into")).unwrap()];
        assert!(heat(&sr).abs() < 0.2 * heat(&s).abs(), "{} {}", heat(&sr), heat(&s));
    }

    #[test]
    fn an_inlet_formula_in_t_is_worked_out_at_every_step() {
        let mut m = examples::channel();
        m.mesh.size = 0.004;
        // The mean speed rises from 0 to 0.05 m/s over the first second, then holds.
        m.boundaries[0].kind = BcKind::Inlet { speed: 0.0, profile: Profile::Formula, rate: None, formula: "6*0.05*s*(1-s)*min(1, t)".into(), table: vec![] };
        m.monitors = vec![Monitor { name: "In".into(), kind: MonitorKind::FlowRate { boundary: 2 } }];
        m.solver.time = TimeSettings { on: true, end: 1.5, max_step: 0.05, ..Default::default() };
        let s = Engine::default().solve_now(&m, 1, &mut |_| true).unwrap();
        assert!(s.converged, "{}", s.message);
        for (row, mon) in s.times.iter().zip(&s.monitors) {
            let want = -0.05 * row.t.min(1.0) * 0.01;
            assert!((mon[0] - want).abs() < 1e-9 * 0.05 * 0.01, "t {}: {} against {want}", row.t, mon[0]);
        }
    }

    #[test]
    fn a_model_with_a_solid_part_solves_lists_it_and_reads_back() {
        let mut m = examples::example("conducting-wall").unwrap();
        m.mesh.size = 0.1;
        let mut e = Engine::default();
        let s = e.solve_now(&m, 1, &mut |_| true).unwrap();
        assert!(s.converged, "{}", s.message);
        let rows = e.values(&m).unwrap();
        let get = |n: &str| rows.iter().find(|r| r.name == n).unwrap_or_else(|| panic!("{n}")).value;
        // The wall lies between the warm outside and the air: its temperatures in between.
        let (lo, hi, mean) = (get("Wall: lowest temperature"), get("Wall: highest temperature"), get("Wall: mean temperature"));
        assert!(lo < mean && mean < hi && hi <= 293.65 + 1e-9 && lo > 293.15 - 0.5, "{lo} {mean} {hi}");
        // Steady and closed: the heat in through the warm outside leaves through the cool wall.
        // (To 10⁻³ on this coarse mesh: the corners each boundary shares are integrated directly.)
        assert!((get("Warm outside: heat into the fluid") + get("Cool wall: heat into the fluid")).abs() < 1e-3 * get("Warm outside: heat into the fluid"));
        // Nothing moves in the wall.
        let g = e.mesh_ref().unwrap();
        let u = &e.results.as_ref().unwrap().solved.state.u;
        assert!(g.tris.iter().zip(&g.solid).filter(|(_, s)| **s == 2).all(|(t, _)| t.iter().all(|n| u[*n as usize] == [0.0, 0.0])));
        // The file keeps which elements are solid.
        let f = e.to_file(&m, 1).unwrap();
        let mut back = Engine::default();
        back.from_file(&m, &f, 1).unwrap();
        assert_eq!(back.mesh_ref().unwrap().solid, g.solid);
    }

    #[test]
    fn the_heat_each_solid_gives_the_fluid_adds_up_to_the_heating() {
        let mut m = examples::example("fin-in-air").unwrap();
        m.mesh.size = 0.006;
        m.mesh.refine.iter_mut().for_each(|r| r.size = 0.002);
        let mut e = Engine::default();
        let s = e.solve_now(&m, 1, &mut |_| true).unwrap();
        assert!(s.converged, "{}", s.message);
        let rows = e.values(&m).unwrap();
        let get = |n: &str| rows.iter().find(|r| r.name == n).unwrap_or_else(|| panic!("{n}")).value;
        let given = get("Base plate: heat into the fluid") + get("Fin: heat into the fluid");
        assert!((given - 10.0).abs() < 1e-6, "{given}");
        assert!(get("Fin: heat into the fluid") > 0.0 && get("Base plate: heat into the fluid") > 0.0);
        let eta = get("Fin: surface efficiency");
        assert!(eta > 0.9 && eta <= 1.0, "{eta}");
    }

    /// OpenFOAM through the session (0.2.14), with a stand-in install: chosen in the model, refused
    /// by the checks when it is not found, run, its answer marked as OpenFOAM's in the summary,
    /// the values and the file, and read back from the file as OpenFOAM's.
    #[cfg(unix)]
    #[test]
    fn a_model_solved_by_openfoam_is_marked_as_openfoams_everywhere() {
        use std::os::unix::fs::PermissionsExt;
        let mut m = examples::channel();
        m.solver.external = External::OpenFoam;
        let mut e = Engine::default();
        e.openfoam.exe = "/no/such/openfoam/etc/bashrc".into();
        assert!(e.check(&m).iter().any(|i| i.level == "error" && i.text.contains("OpenFOAM was not found at /no/such/openfoam/etc/bashrc")));
        assert!(e.job(&m, 1).err().unwrap().contains("OpenFOAM was not found"));
        // A stand-in install: its bashrc puts a simpleFoam and a postProcess on the PATH.
        let dir = std::env::temp_dir().join(format!("datum-flow-engine-openfoam-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc/bashrc"), format!("export WM_PROJECT_VERSION=v9998\nexport PATH={}:$PATH\n", bin.display())).unwrap();
        let solver = "#!/bin/sh\nif [ \"$1\" = -help ]; then echo 'Usage: simpleFoam'; exit 0; fi\nfor i in 1 2 3 4 5; do echo \"Time = $i\"; echo \"x:  Solving for Ux, Initial residual = 0.0$i, Final residual = 0, No Iterations 1\"; echo \"x:  Solving for p, Initial residual = 0.00$i, Final residual = 0, No Iterations 1\"; echo 'ExecutionTime = 0 s'; done\nmkdir -p 5\nprintf 'internalField uniform (0 0 0);\\n' > 5/U\nprintf 'internalField uniform 0;\\n' > 5/p\necho 'SIMPLE solution converged in 5 iterations'\n";
        let post = "#!/bin/sh\nmkdir -p postProcessing/forces_b4_Plates/5\nprintf '# Time total_x total_y total_z\\n5 0.125 0 0\\n' > postProcessing/forces_b4_Plates/5/force.dat\n";
        for (name, text) in [("simpleFoam", solver), ("postProcess", post)] {
            std::fs::write(bin.join(name), text).unwrap();
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        e.openfoam.exe = dir.join("etc/bashrc").display().to_string();
        e.invalidate();
        assert_eq!(e.openfoam.exe, dir.join("etc/bashrc").display().to_string(), "where OpenFOAM is stays known through an edit");
        let mut seen = 0;
        let sm = e.solve_now(&m, 2, &mut |p| { seen += 1; p.row.kind == "OpenFOAM" }).unwrap();
        assert!(sm.converged && sm.solver == "OpenFOAM v9998" && seen == 5 && sm.history.len() == 5 && sm.stats.linear_solver == "OpenFOAM", "{}", sm.message);
        assert!(e.openfoam_log().unwrap().contains("SIMPLE solution converged") && e.su2_log().is_none());
        let v = e.values(&m).unwrap();
        let get = |g: &str, n: &str| v.iter().find(|r| r.group == g && r.name == n).map(|r| r.value).unwrap_or(f64::NAN);
        assert_eq!(get("OpenFOAM's own forces", "Plates: force x"), 0.125);
        // Kept in the file as OpenFOAM's, and read back as OpenFOAM's.
        let f = e.to_file(&m, 2).unwrap();
        assert_eq!(f["summary"]["solver"], "OpenFOAM v9998");
        assert!(f["summary"]["openfoam_forces"].is_array() && f["summary"].get("su2_forces").is_none());
        let mut back = Engine::default();
        back.from_file(&m, &f, 3).unwrap();
        let b = back.summary().unwrap();
        assert!(b.solver == "OpenFOAM v9998" && b.external_forces == sm.external_forces && b.history.iter().all(|r| r.kind == "OpenFOAM") && b.stats.linear_solver == "OpenFOAM");
        // A 3D model is not given to OpenFOAM: refused, not solved by Datum Flow instead.
        let mut d3 = examples::duct_3d();
        d3.solver.external = External::OpenFoam;
        assert!(e.job(&d3, 5).err().unwrap().contains("it is 3D"));
        // The case alone, for running OpenFOAM by hand.
        let files = e.openfoam_case(&m, 4).unwrap();
        assert!(["constant/polyMesh/points", "constant/polyMesh/boundary", "system/controlDict", "0/U", "0/p"].iter().all(|n| files.iter().any(|f| f.0 == *n)));
        // The model file says so, and reads back.
        let text = flow_core::file::write(&m);
        assert!(text.contains("\"external\": \"openfoam\""), "{}", &text[..text.len().min(400)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// SU2 through the session (0.2.13), with a stand-in program: chosen in the model, refused
    /// by the checks when it is not found, run, its answer marked as SU2's in the summary, the
    /// values and the file, and read back from the file as SU2's.
    #[cfg(unix)]
    #[test]
    fn a_model_solved_by_su2_is_marked_as_su2s_everywhere() {
        use std::os::unix::fs::PermissionsExt;
        let mut m = examples::channel();
        m.solver.external = External::Su2;
        let mut e = Engine::default();
        e.su2.exe = "/no/such/SU2_CFD".into();
        assert!(e.check(&m).iter().any(|i| i.level == "error" && i.text.contains("SU2 was not found at /no/such/SU2_CFD")));
        assert!(e.job(&m, 1).err().unwrap().contains("SU2 was not found"));
        // The stand-in leaves Datum Flow's own answer on the same mesh as SU2's.
        let mesh = flow_mesh::mesh(&m).unwrap();
        let s = Setup::from_model(&m, &mesh).unwrap();
        let own = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
        let p = fields::pressure(&mesh, &own.state);
        let dir = std::env::temp_dir().join(format!("datum-flow-engine-su2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = String::from("\"PointID\",\"x\",\"y\",\"Pressure\",\"Velocity_x\",\"Velocity_y\"\n");
        for (i, n) in mesh.nodes.iter().enumerate() {
            text += &format!("{i}, {:.15e}, {:.15e}, {:.17e}, {:.17e}, {:.17e}\n", n[0], n[1], p[i], own.state.u[i][0], own.state.u[i][1]);
        }
        std::fs::write(dir.join("answer.csv"), text).unwrap();
        std::fs::write(dir.join("hist.csv"), "\"Inner_Iter\",\"RefForce\",\"CFx(b4_Plates)\",\"CFy(b4_Plates)\"\n4, 0.5, 0.25, 0.0\n").unwrap();
        let exe = dir.join("SU2_CFD");
        std::fs::write(&exe, format!("#!/bin/sh\nif [ \"$1\" = --help ]; then echo 'SU2 v9.9.2'; exit 0; fi\nfor i in 0 1 2 3 4; do echo \"|  $i|  -$i.5|  -$i.25|  -$i.75|\"; done\ncp {0}/answer.csv restart_flow.csv\ncp {0}/hist.csv history.csv\necho 'All convergence criteria satisfied.'\n", dir.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        e.su2.exe = exe.display().to_string();
        e.invalidate();
        assert_eq!(e.su2.exe, exe.display().to_string(), "where SU2 is stays known through an edit");
        let mut seen = 0;
        let sm = e.solve_now(&m, 2, &mut |p| { seen += 1; p.row.kind == "SU2" }).unwrap();
        assert!(sm.converged && sm.solver == "SU2 9.9.2" && seen == 5 && sm.history.len() == 5 && sm.stats.linear_solver == "SU2", "{}", sm.message);
        assert!(e.su2_log().unwrap().contains("All convergence criteria satisfied"));
        let v = e.values(&m).unwrap();
        let get = |g: &str, n: &str| v.iter().find(|r| r.group == g && r.name == n).map(|r| r.value).unwrap_or(f64::NAN);
        assert_eq!(get("SU2's own forces", "Plates: force x"), 0.125 * m.physics.depth);
        let ours = Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
        assert!((get("Boundaries", "Plates: force x") - ours.force(4)[0]).abs() < 1e-9 * ours.force(4)[0].abs());
        // Kept in the file as SU2's, and read back as SU2's.
        let f = e.to_file(&m, 2).unwrap();
        assert_eq!(f["summary"]["solver"], "SU2 9.9.2");
        let mut back = Engine::default();
        back.from_file(&m, &f, 3).unwrap();
        let b = back.summary().unwrap();
        assert!(b.solver == "SU2 9.9.2" && b.external_forces == sm.external_forces && b.history.iter().all(|r| r.kind == "SU2") && b.stats.linear_solver == "SU2");
        // Datum Flow's own answers keep their files as before: no solver named.
        let mut own_e = Engine::default();
        let c = examples::channel();
        own_e.solve_now(&c, 1, &mut |_| true).unwrap();
        let g = own_e.to_file(&c, 1).unwrap();
        assert!(g["summary"].get("solver").is_none() && own_e.summary().unwrap().solver.is_empty());
        assert!(!flow_core::file::write(&c).contains("external"));
        // A 3D model is not given to SU2: refused, not solved by Datum Flow instead.
        let mut d3 = examples::duct_3d();
        d3.solver.external = External::Su2;
        assert!(e.job(&d3, 5).err().unwrap().contains("it is 3D"));
        // The case alone, for running SU2 by hand.
        let files = e.su2_case(&m, 4).unwrap();
        assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["mesh.su2", "case.cfg", "inlet.dat"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod robustness {
    use super::*;
    /// The turbulent example under small changes (threads, inlet ratio, Re, first layer, last-bit
    /// changes of the speed): every one must converge. Release mode; minutes.
    #[test]
    #[ignore = "release mode, minutes: the turbulent solve under perturbations"]
    fn the_turbulent_example_converges_under_small_changes() {
        let base = flow_core::examples::channel_turbulent();
        let mut cases: Vec<(String, Model)> = vec![("base".into(), base.clone())];
        for t in [1u32, 2, 3, 8] { let mut m = base.clone(); m.solver.threads = t; cases.push((format!("threads {t}"), m)); }
        { let mut m = base.clone(); m.physics.turbulence.inlet_ratio = 3.05; cases.push(("ratio 3.05".into(), m)); }
        for (name, f) in [("Re +5%", 1.05), ("Re -5%", 0.95), ("speed (1+1e-15)", 1.0 + 1e-15), ("speed (1-2e-15)", 1.0 - 2e-15)] {
            let mut m = base.clone();
            if let BcKind::Inlet { speed, .. } = &mut m.boundaries[0].kind { let v: &mut f64 = speed; *v *= f; }
            cases.push((name.into(), m));
        }
        for f in [0.98, 1.01, 1.02, 1.04] { let mut m = base.clone(); m.mesh.layers.first *= f; cases.push((format!("first layer x{f}"), m)); }
        for k in [3.0, 5.0, -4.0, -7.0] {
            let mut m = base.clone();
            if let BcKind::Inlet { speed, .. } = &mut m.boundaries[0].kind { let v: &mut f64 = speed; *v *= 1.0 + k * 1e-15; }
            cases.push((format!("speed (1{k:+}e-15)"), m));
        }
        { let mut m = base.clone(); m.mesh.size = 0.0041; cases.push(("size 4.1 mm".into(), m)); }
        let only = std::env::var("CASE").ok();
        let mut bad = vec![];
        for (name, m) in cases {
            if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) { continue; }
            let mut e = Engine::default();
            let t = std::time::Instant::now();
            let s = e.solve_now(&m, 1, &mut |_| true);
            let (ok, iters, msg) = match &s { Ok(s) => (s.converged, s.history.len(), s.message.clone()), Err(err) => (false, 0, err.clone()) };
            eprintln!("ROBUST {name:20} converged {ok} rows {iters} {:.1}s {}", t.elapsed().as_secs_f64(), msg);
            if !ok { bad.push(name); }
        }
        assert!(bad.is_empty(), "did not converge: {bad:?}");
    }
}
