//! Datum Flow's desktop shell: the window's commands, files, options, recovery and the updater.
//! Everything that calculates lives in the engine crates; this file only passes it on.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pdf;
mod update;

use flow_core::doc::{keeps_results, Doc, Op};
use flow_core::model::{Fluid, Model, Units};
use flow_core::{examples, file, fluid, wire};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use flow_cli::Engine;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

const GITHUB: &str = "https://github.com/Edgar-Mendonca/Datum-Flow";
const SITE: &str = "https://edgar-mendonca.github.io/Datum";

// ---------------------------------------------------------------- state

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    /// Minutes between recovery saves; 0 turns them off.
    autosave: u32,
    beta: bool,
    /// auto, light or dark.
    theme: String,
    open_last: bool,
    /// Display units for new models: SI or US.
    units: String,
    snap: bool,
    grid: bool,
    /// Colour map new models start with: viridis, inferno or cividis.
    map: String,
    paper: String,
    landscape: bool,
    company: String,
    /// Keep the mesh and results in the .dflow file, so a model opens solved.
    keep_results: bool,
    /// Where Gmsh is (0.2.11; a program the person installs): empty to look on the PATH.
    gmsh: String,
    /// Where SU2's SU2_CFD is (0.2.13; a program the person installs): empty to look on the PATH.
    su2: String,
    /// A folder to keep SU2's case and answer files in (0.2.13): empty for a temporary folder, removed after the run.
    su2_folder: String,
    /// Where OpenFOAM is (0.2.14; a program the person installs): its etc/bashrc, its folder or
    /// its simpleFoam (on Windows, a Linux path is a bashrc in WSL). Empty: DATUM_OPENFOAM, the
    /// PATH, then the usual install folders.
    openfoam: String,
    /// A folder to keep OpenFOAM's case in (0.2.14): empty for a temporary folder, removed after the run.
    openfoam_folder: String,
}

impl Default for Options {
    fn default() -> Self {
        Self { autosave: 5, beta: false, theme: "auto".into(), open_last: false, units: "SI".into(), snap: true, grid: true, map: "viridis".into(), paper: "A4".into(), landscape: true, company: String::new(), keep_results: true, gmsh: String::new(), su2: String::new(), su2_folder: String::new(), openfoam: String::new(), openfoam_folder: String::new() }
    }
}

struct App {
    doc: Doc,
    path: Option<PathBuf>,
    /// The revision that is on disk; None for a model never saved.
    saved: Option<u64>,
    /// What a damaged file lost or changed when it was opened (shown under Messages).
    notes: Vec<String>,
    opts: Options,
    /// The mesh and the results of the open model, dropped when an edit makes them out of date.
    engine: Engine,
    /// Set while a solve runs on its worker thread; storing true asks it to stop.
    stop: Option<Arc<AtomicBool>>,
    /// The sketch being drawn, while the sketcher is open.
    sketch: Option<flow_sketch::SketchMode>,
    /// The last sweep's table (kept while the window is open, not in the file).
    sweep: Option<flow_cli::sweep::Table>,
    /// Where Results › Save Frames writes: the file chosen for the first frame (the others go
    /// beside it, numbered).
    frames_to: Option<PathBuf>,
}

impl App {
    fn new(opts: Options) -> App {
        let mut a = App { doc: Doc::new(Model::default()), path: None, saved: None, notes: vec![], opts, engine: Engine::default(), stop: None, sketch: None, sweep: None, frames_to: None };
        a.engine.su2 = su2_paths(&a.opts);
        a.engine.openfoam = openfoam_paths(&a.opts);
        a.load(Model::default(), None, vec![]);
        a
    }
    /// Replace the open model: a new, opened or recovered one.
    fn load(&mut self, mut m: Model, path: Option<PathBuf>, notes: Vec<String>) {
        if path.is_none() && m.shapes.is_empty() {
            m.units = if self.opts.units == "US" { Units::US } else { Units::SI };
            if ["viridis", "inferno", "cividis"].contains(&self.opts.map.as_str()) {
                m.view.map = self.opts.map.clone();
            }
        }
        self.doc = Doc::new(m);
        self.sketch = None;
        self.sweep = None;
        // A model just loaded (a file, an example, a blank drawing) has nothing to lose yet.
        self.saved = Some(self.doc.revision);
        self.path = path;
        self.notes = notes;
        self.engine.forget();
    }
    fn dirty(&self) -> bool {
        self.saved != Some(self.doc.revision)
    }
}

struct St(Mutex<App>);

impl St {
    /// A command that panicked must not lock every later one out, so a poisoned lock is reused.
    fn lock(&self) -> std::sync::MutexGuard<'_, App> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

type R<T> = Result<T, String>;

/// Runs an action so that an internal error (a panic) becomes an error message instead of
/// closing the app. Edits work on a copy of the model, so the model is left as it was.
fn guard<T>(f: impl FnOnce() -> R<T>) -> R<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err("Datum Flow met an internal error and stopped that action; your model is as it was. Details are in crash.log; please report it (Help › Report an Issue).".into())
    })
}

#[derive(Clone, Serialize)]
struct Named {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    /// The folder of File › Examples ("" outside them).
    folder: &'static str,
}

/// What the window gets after every action: the engine's view of the model (`wire::Out`) plus
/// what the shell owns.
#[derive(Clone, Serialize)]
struct Out {
    #[serde(flatten)]
    out: wire::Out,
    path: Option<String>,
    /// The file's name without its folder and extension, or the model's name.
    file: String,
    dirty: bool,
    notes: Vec<String>,
    version: &'static str,
    examples: Vec<Named>,
    templates: Vec<Named>,
    has_mesh: bool,
    has_results: bool,
}

fn out(a: &App) -> Out {
    Out {
        out: wire::out(&a.doc),
        path: a.path.as_ref().map(|p| p.display().to_string()),
        file: a.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| a.doc.m.name.clone()),
        dirty: a.dirty(),
        notes: a.notes.clone(),
        version: env!("CARGO_PKG_VERSION"),
        examples: examples::EXAMPLES.iter().map(|(id, title, about)| Named { id, title, about, folder: examples::folder(id) }).collect(),
        templates: examples::TEMPLATES.iter().map(|(id, title)| Named { id, title, about: examples::EXAMPLES.iter().find(|e| e.0 == *id).map(|e| e.2).unwrap_or(""), folder: examples::folder(id) }).collect(),
        has_mesh: a.engine.has_mesh() && a.engine.revision == a.doc.revision,
        has_results: a.engine.has_results() && a.engine.revision == a.doc.revision,
    }
}

fn dir(app: &AppHandle, data: bool) -> Option<PathBuf> {
    let d = if data { app.path().app_data_dir() } else { app.path().app_config_dir() }.ok()?;
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

// ---------------------------------------------------------------- the model and its edits

#[tauri::command]
fn state(st: State<St>) -> Out {
    out(&st.lock())
}

#[tauri::command]
fn apply(st: State<St>, op: Op) -> R<Out> {
    let mut a = st.lock();
    guard(|| {
        let keep = keeps_results(&op);
        let before = a.doc.revision;
        flow_cli::sweep::edit(&mut a.doc, op)?;
        if a.doc.revision != before {
            if keep {
                // The mesh and results still describe this model: they follow it to its new revision.
                if a.engine.revision == before {
                    a.engine.revision = a.doc.revision;
                }
            } else {
                a.engine.invalidate();
            }
        }
        Ok(out(&a))
    })
}

/// The sketcher's commands (flow_cli::sketch): open, edit and view answer with the sketch.
fn sketch_view_of(st: &St, cmd: &str, args: serde_json::Value) -> R<serde_json::Value> {
    let mut a = st.lock();
    let a = &mut *a;
    guard(|| match flow_cli::sketch::command(&mut a.sketch, &a.doc, cmd, &args)? {
        flow_cli::sketch::Reply::View(v) => Ok(v),
        _ => Ok(serde_json::Value::Null),
    })
}

#[tauri::command]
fn sketch_open(st: State<St>, px: f64) -> R<serde_json::Value> {
    sketch_view_of(&st, "sketch_open", serde_json::json!({ "px": px }))
}

#[tauri::command]
fn sketch_cmd(st: State<St>, cmd: serde_json::Value, px: f64) -> R<serde_json::Value> {
    sketch_view_of(&st, "sketch_cmd", serde_json::json!({ "cmd": cmd, "px": px }))
}

#[tauri::command]
fn sketch_view(st: State<St>, px: f64) -> R<serde_json::Value> {
    sketch_view_of(&st, "sketch_view", serde_json::json!({ "px": px }))
}

/// Finish the sketch: its regions become the model's shapes (one undo step).
#[tauri::command]
fn sketch_finish(st: State<St>) -> R<Out> {
    let mut a = st.lock();
    let a = &mut *a;
    guard(|| {
        let flow_cli::sketch::Reply::Finish(op, lost) = flow_cli::sketch::command(&mut a.sketch, &a.doc, "sketch_finish", &serde_json::Value::Null)? else { return Err("No sketch is open.".into()) };
        flow_cli::sweep::edit(&mut a.doc, op)?;
        a.engine.invalidate();
        a.sketch = None;
        a.notes.extend(flow_cli::sketch::lost_note(&lost));
        Ok(out(a))
    })
}

#[tauri::command]
fn sketch_cancel(st: State<St>) {
    st.lock().sketch = None;
}

#[tauri::command]
fn undo(st: State<St>) -> Out {
    let mut a = st.lock();
    if a.doc.undo() {
        a.engine.invalidate();
    }
    out(&a)
}

#[tauri::command]
fn redo(st: State<St>) -> Out {
    let mut a = st.lock();
    if a.doc.redo() {
        a.engine.invalidate();
    }
    out(&a)
}

/// A new model from an example or template id ("empty" for a blank drawing).
#[tauri::command]
fn new_doc(app: AppHandle, st: State<St>, id: String) -> R<Out> {
    let mut a = st.lock();
    guard(|| {
        let m = examples::example(&id).ok_or("That example does not exist.")?;
        a.load(m, None, vec![]);
        Ok(out(&a))
    })
    .inspect(|_| clear_recovery(&app))
}

/// A built-in fluid at a temperature (K), for the Physics inspector.
#[tauri::command]
fn fluid_preset(name: String, t: f64) -> R<Fluid> {
    fluid::preset(&name, t).ok_or_else(|| "That fluid is not built in.".into())
}

// ---------------------------------------------------------------- mesh, solve, results

/// Mesh the model (again) and return the mesh for the view.
#[tauri::command]
async fn mesh(st: State<'_, St>) -> R<flow_cli::engine::MeshView> {
    let mut a = st.lock();
    guard(|| {
        if a.stop.is_some() {
            return Err("A solve is running: stop it before meshing again.".into());
        }
        let (m, rev) = (a.doc.m.clone(), a.doc.revision);
        a.engine.mesh(&m, rev)
    })
}

/// The mesh already made for this model, if any.
#[tauri::command]
fn mesh_view(st: State<St>) -> Option<flow_cli::engine::MeshView> {
    let a = st.lock();
    if a.engine.revision == a.doc.revision { a.engine.mesh_view() } else { None }
}

/// Mesh › 3D Mesh (0.2.11): the model's 3D shape meshed by Flow's own mesher or by Gmsh (a
/// separate program, found as the options say).
#[tauri::command]
async fn mesh3(st: State<'_, St>) -> R<flow_cli::three::Mesh3View> {
    let mut a = st.lock();
    guard(|| {
        let (m, gmsh) = (a.doc.m.clone(), a.opts.gmsh.clone());
        a.engine.mesh3(&m, &gmsh)
    })
}

/// The 3D mesh held for this model, if any.
#[tauri::command]
fn mesh3_view(st: State<St>) -> Option<flow_cli::three::Mesh3View> {
    let a = st.lock();
    a.engine.mesh3_view(&a.doc.m)
}

/// Mesh › Import Mesh (0.2.11): a 3D mesh from a `.msh` (Gmsh, ASCII) or `.inp` file; `scale` is
/// metres per file unit. None when the person cancelled.
#[tauri::command]
async fn import_mesh(app: AppHandle, st: State<'_, St>, scale: f64, path: Option<String>) -> R<Option<flow_cli::three::Mesh3View>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "3D mesh (.msh, .inp)", &["msh", "inp"])) else { return Ok(None) };
    let text = read_limited(&path)?;
    let mut a = st.lock();
    guard(|| {
        let m = a.doc.m.clone();
        a.engine.import_mesh(&m, &path.display().to_string(), &text, scale).map(Some)
    })
}

/// Forget the 3D mesh (an imported one stays until this).
#[tauri::command]
fn clear_mesh3(st: State<St>) {
    st.lock().engine.clear_mesh3();
}

/// The checks before solving.
#[tauri::command]
fn check(st: State<St>) -> Vec<flow_mesh::Issue> {
    let a = st.lock();
    a.engine.check_at(&a.doc.m, a.doc.revision)
}

#[derive(Clone, Serialize)]
struct Done {
    summary: Option<flow_cli::engine::Summary>,
    error: Option<String>,
    out: Out,
}

/// Start solving on a worker thread. Every iteration is sent as a "solve-progress" event, and
/// the end as "solve-done". Returns the monitors' names.
#[tauri::command]
fn solve_start(app: AppHandle, st: State<St>) -> R<Vec<String>> {
    let mut a = st.lock();
    if a.stop.is_some() {
        return Err("A solve is already running.".into());
    }
    let job = guard(|| {
        let (m, rev) = (a.doc.m.clone(), a.doc.revision);
        a.engine.job(&m, rev)
    })?;
    let stop = Arc::new(AtomicBool::new(false));
    a.stop = Some(stop.clone());
    let names = job.monitor_names();
    std::thread::Builder::new().name("solve".into()).spawn(move || {
        let ran = guard(|| job.run(&mut |p| {
            let _ = app.emit("solve-progress", p);
            !stop.load(Ordering::Relaxed)
        }));
        let st = app.state::<St>();
        let mut a = st.lock();
        a.stop = None;
        let (summary, error) = match ran {
            Ok(ran) => match a.engine.finish(&job, ran) {
                Some(s) => (Some(s), None),
                None => (None, Some("The model changed while it was being solved, so the results were dropped.".to_string())),
            },
            Err(e) => (None, Some(e)),
        };
        let _ = app.emit("solve-done", Done { summary, error, out: out(&a) });
    }).map_err(|e| format!("Could not start the solver: {e}"))?;
    Ok(names)
}

/// The values parameters can drive in the open model.
#[tauri::command]
fn targets(st: State<St>) -> Vec<flow_core::params::Target> {
    flow_cli::sweep::targets(&st.lock().doc.m)
}

/// Run adaptive refinement on a worker thread: "adapt-progress" after each iteration and cycle,
/// "adapt-done" with the cycles and the new state. The model takes the last mesh's sizes (one
/// undo step) and keeps its mesh and results. Solve › Stop (solve_stop) stops it.
#[tauri::command]
fn adapt_start(app: AppHandle, st: State<St>) -> R<()> {
    let mut a = st.lock();
    if a.stop.is_some() {
        return Err("A solve is already running.".into());
    }
    let m = a.doc.m.clone();
    let stop = Arc::new(AtomicBool::new(false));
    a.stop = Some(stop.clone());
    std::thread::Builder::new().name("adapt".into()).spawn(move || {
        let ran = guard(|| flow_cli::adapt::run(&m, &mut |p| {
            let _ = app.emit("adapt-progress", p);
            !stop.load(Ordering::Relaxed)
        }));
        let st = app.state::<St>();
        let mut a = st.lock();
        a.stop = None;
        let done = match ran {
            Ok(o) => {
                let kept = a.doc.m == m && o.engine.has_results();
                if kept {
                    let mesh = o.model.mesh.clone();
                    if a.doc.apply(Op::SetMesh { mesh }).is_ok() {
                        a.engine = o.engine;
                        a.engine.revision = a.doc.revision;
                    }
                }
                serde_json::json!({ "cycles": o.cycles, "message": if kept { o.message } else { "The model changed while it was being refined, so the result was dropped.".into() }, "converged": o.converged, "out": out(&a) })
            }
            Err(e) => serde_json::json!({ "error": e, "out": out(&a) }),
        };
        let _ = app.emit("adapt-done", done);
    }).map_err(|e| format!("Could not start adaptive refinement: {e}"))?;
    Ok(())
}

/// Run the model's sweep on a worker thread: "sweep-progress" after each iteration and point,
/// "sweep-done" with the table or an error. Solve › Stop (solve_stop) stops it.
#[tauri::command]
fn sweep_start(app: AppHandle, st: State<St>) -> R<()> {
    let mut a = st.lock();
    if a.stop.is_some() {
        return Err("A solve is already running.".into());
    }
    let m = a.doc.m.clone();
    let stop = Arc::new(AtomicBool::new(false));
    a.stop = Some(stop.clone());
    std::thread::Builder::new().name("sweep".into()).spawn(move || {
        let ran = guard(|| flow_cli::sweep::run(&m, &mut |p| {
            let _ = app.emit("sweep-progress", p);
            !stop.load(Ordering::Relaxed)
        }));
        let st = app.state::<St>();
        let mut a = st.lock();
        a.stop = None;
        let done = match ran {
            Ok(t) => {
                a.sweep = Some(t.clone());
                serde_json::json!({ "table": t })
            }
            Err(e) => serde_json::json!({ "error": e }),
        };
        let _ = app.emit("sweep-done", done);
    }).map_err(|e| format!("Could not start the sweep: {e}"))?;
    Ok(())
}

/// The last sweep's table, if one ran since the model was opened.
#[tauri::command]
fn sweep_table(st: State<St>) -> Option<flow_cli::sweep::Table> {
    st.lock().sweep.clone()
}

/// Ask the running solve to stop after its current iteration.
#[tauri::command]
fn solve_stop(st: State<St>) {
    if let Some(s) = &st.lock().stop {
        s.store(true, Ordering::Relaxed);
    }
}

/// How the last solve went (history, monitors, message), if there are results.
#[tauri::command]
fn summary(st: State<St>) -> Option<flow_cli::engine::Summary> {
    let a = st.lock();
    if a.engine.revision == a.doc.revision { a.engine.summary().cloned() } else { None }
}

#[tauri::command]
async fn field(st: State<'_, St>, id: String, lines: Option<usize>) -> R<flow_cli::engine::NodalField> {
    let mut g = st.lock();
    let a = &mut *g;
    guard(|| a.engine.field(&a.doc.m, &id, lines.unwrap_or(24)))
}

/// A field of the 3D solution (0.2.12): on the 3D view's surface, and on the plane axis = at
/// (axis 0 x, 1 y, 2 z) when given.
#[tauri::command]
async fn field3(st: State<'_, St>, id: String, axis: Option<usize>, at: Option<f64>) -> R<flow_cli::three::Field3> {
    let a = st.lock();
    guard(|| a.engine.field3(&a.doc.m, &id, axis.zip(at)))
}

/// The probes of a 3D solution (0.2.12).
#[tauri::command]
fn probes3(st: State<St>) -> R<Vec<(String, flow_post::three::Sample3)>> {
    let a = st.lock();
    guard(|| a.engine.probes3(&a.doc.m))
}

/// The smallest and largest value of every field (the results tree).
#[tauri::command]
async fn field_ranges(st: State<'_, St>) -> R<Vec<flow_cli::engine::FieldRange>> {
    let mut g = st.lock();
    let a = &mut *g;
    guard(|| a.engine.field_ranges(&a.doc.m))
}

/// What crosses plot line `index`: flow, heat carried, mixing-cup temperature.
#[tauri::command]
fn across(st: State<St>, index: usize) -> R<flow_post::paths::Across> {
    let a = st.lock();
    guard(|| a.engine.across(&a.doc.m, index))
}

/// The particle paths from the model's seed lines.
#[tauri::command]
async fn paths(st: State<'_, St>) -> R<Vec<flow_post::paths::Path>> {
    let a = st.lock();
    guard(|| a.engine.paths(&a.doc.m))
}

#[tauri::command]
fn arrows(st: State<St>, count: usize) -> R<Vec<[f32; 4]>> {
    let a = st.lock();
    guard(|| a.engine.arrows(&a.doc.m, count))
}

/// Show a frame of a march in place of the last time (None: the last time); returns its time.
#[tauri::command]
fn show_frame(st: State<St>, k: Option<usize>) -> R<f64> {
    let mut a = st.lock();
    guard(|| a.engine.show_frame(k))
}

/// Results › Save Frames: ask where the first frame goes (the rest are numbered beside it);
/// returns that place, None when cancelled.
#[tauri::command]
async fn frames_target(app: AppHandle, st: State<'_, St>, name: String) -> R<Option<String>> {
    let name: String = name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();
    let Some(path) = app.dialog().file().add_filter("PNG", &["png"]).set_file_name(format!("{}-0001.png", name.trim())).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    st.lock().frames_to = Some(path.clone());
    Ok(Some(path.display().to_string()))
}

/// One frame's picture (a PNG data URL), numbered beside the place `frames_target` chose.
#[tauri::command]
fn save_frame(st: State<St>, k: usize, data: String) -> R<String> {
    let base = st.lock().frames_to.clone().ok_or("Choose where the frames go first (Results › Save Frames).")?;
    let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("frame");
    // "Name-0001" → "Name": the number is put back for each frame.
    let stem = stem.strip_suffix("-0001").unwrap_or(stem);
    let path = base.with_file_name(format!("{stem}-{:04}.png", k + 1));
    let b64 = data.strip_prefix("data:image/png;base64,").ok_or("A frame must be a PNG picture.")?;
    write_safely(&path, &base64_decode(b64)?).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

#[tauri::command]
fn probe(st: State<St>, x: f64, y: f64) -> R<flow_post::Sample> {
    let a = st.lock();
    guard(|| a.engine.probe(x, y))
}

#[tauri::command]
fn probes(st: State<St>) -> R<Vec<(String, flow_post::Sample)>> {
    let a = st.lock();
    guard(|| a.engine.probes(&a.doc.m))
}

#[tauri::command]
fn line(st: State<St>, index: usize) -> R<Vec<(f64, flow_post::Sample)>> {
    let a = st.lock();
    guard(|| a.engine.line(&a.doc.m, index))
}

#[tauri::command]
fn values(st: State<St>) -> R<Vec<flow_cli::engine::ValueRow>> {
    let a = st.lock();
    guard(|| a.engine.values(&a.doc.m))
}

/// The text of an export: "vtu", "probes" (CSV) or "line" (CSV of plot line `index`).
#[tauri::command]
async fn export_text(st: State<'_, St>, what: String, index: Option<usize>) -> R<String> {
    let a = st.lock();
    guard(|| match what.as_str() {
        "vtu" => a.engine.vtu(&a.doc.m),
        "msh" => a.engine.msh(&a.doc.m),
        "su2_log" => a.engine.su2_log().map(str::to_string).ok_or_else(|| "SU2 has not run yet: solve with SU2 first.".into()),
        "openfoam_log" => a.engine.openfoam_log().map(str::to_string).ok_or_else(|| "OpenFOAM has not run yet: solve with OpenFOAM first.".into()),
        "probes" => a.engine.probes_csv(&a.doc.m),
        "line" => a.engine.line_csv(&a.doc.m, index.unwrap_or(0)),
        "sweep" => a.sweep.as_ref().map(flow_cli::sweep::csv).ok_or_else(|| "Run a sweep first.".into()),
        _ => Err("That export does not exist.".into()),
    })
}

/// The verification record shipped with this version (Help › Verification).
#[tauri::command]
fn verification() -> serde_json::Value {
    serde_json::from_str(flow_verify::report::bundled()).unwrap_or(serde_json::Value::Null)
}

// ---------------------------------------------------------------- files

fn pick(app: &AppHandle, name: &str, exts: &[&str]) -> Option<PathBuf> {
    app.dialog().file().add_filter(name, exts).blocking_pick_file().and_then(|f| f.into_path().ok())
}

/// Read a text file, refusing anything too large to be a model.
fn read_limited(path: &Path) -> R<String> {
    let len = std::fs::metadata(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > file::MAX_BYTES as u64 {
        return Err("This file is too large to be a Datum Flow model.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[tauri::command]
async fn open(app: AppHandle, st: State<'_, St>, path: Option<String>) -> R<Option<Out>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Datum Flow model", &["dflow"])) else { return Ok(None) };
    let text = read_limited(&path)?;
    let mut a = st.lock();
    guard(|| {
        let (m, mut notes, results) = file::read_all(&text)?;
        a.load(m, Some(path.clone()), vec![]);
        // Results kept in the file come back when they still belong to the model.
        if let Some(r) = results {
            let rev = a.doc.revision;
            let m = a.doc.m.clone();
            if let Err(e) = a.engine.from_file(&m, &r, rev) {
                notes.push(e);
            }
        }
        a.notes = notes;
        Ok(())
    })?;
    remember(&app, &path);
    clear_recovery(&app);
    Ok(Some(out(&a)))
}

/// Geometry › Import DXF: outlines of a drawing become shapes. `scale` is metres per drawing unit.
#[tauri::command]
async fn import_dxf(app: AppHandle, st: State<'_, St>, scale: f64, path: Option<String>) -> R<Option<Out>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "DXF drawing", &["dxf"])) else { return Ok(None) };
    let text = read_limited(&path)?;
    let mut a = st.lock();
    guard(|| {
        if a.stop.is_some() {
            return Err("A solve is running: stop it before changing the model.".into());
        }
        let (outlines, notes) = flow_core::dxf::read(&text, scale)?;
        a.doc.apply(Op::AddShapes { shapes: outlines.into_iter().map(|o| (o.name, o.hole, o.geom)).collect() })?;
        a.engine.invalidate();
        a.notes = notes.into_iter().map(|n| format!("DXF import: {n}")).collect();
        Ok(Some(out(&a)))
    })
}

/// Save the model: to `path` when given, to its own file, or (never saved, or `as_new`) where the
/// person chooses. None when they cancelled.
#[tauri::command]
async fn save(app: AppHandle, st: State<'_, St>, path: Option<String>, as_new: Option<bool>) -> R<Option<Out>> {
    let (known, name) = {
        let a = st.lock();
        (path.map(PathBuf::from).or_else(|| a.path.clone().filter(|_| as_new != Some(true))), a.doc.m.name.clone())
    };
    let path = match known {
        Some(p) => p,
        None => {
            let safe: String = name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();
            match app.dialog().file().add_filter("Datum Flow model", &["dflow"]).set_file_name(format!("{}.dflow", safe.trim())).blocking_save_file() {
                Some(f) => f.into_path().map_err(|e| e.to_string())?,
                None => return Ok(None),
            }
        }
    };
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dflow")) {
        return Err("Datum Flow models are saved as .dflow files.".into());
    }
    let mut a = st.lock();
    let results = if a.opts.keep_results { a.engine.to_file(&a.doc.m, a.doc.revision) } else { None };
    write_safely(&path, file::write_with(&a.doc.m, results.as_ref()).as_bytes()).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    a.saved = Some(a.doc.revision);
    a.path = Some(path.clone());
    remember(&app, &path);
    clear_recovery(&app);
    Ok(Some(out(&a)))
}

/// Text that a spreadsheet would run as a formula gets an apostrophe in front (CSV exports).
// ENGINE: the CSV exports of probes and line plots pass every text cell through this.
#[allow(dead_code)]
pub fn csv_safe(cell: &str) -> String {
    let risky = cell.starts_with(['=', '+', '-', '@']) && cell.parse::<f64>().is_err();
    let cell = if risky { format!("'{cell}") } else { cell.to_string() };
    if cell.contains([',', '"', '\n']) { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell }
}

/// Saves a picture or a file the window made (a PNG data URL, CSV or other text) where the
/// person chooses. Only export file types; returns the path, None when cancelled.
#[tauri::command]
async fn save_file(app: AppHandle, name: String, data: String) -> R<Option<String>> {
    let name: String = name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();
    let ext = name.rsplit('.').next().unwrap_or("txt").to_lowercase();
    if !["png", "csv", "vtu", "txt", "svg", "md", "msh"].contains(&ext.as_str()) {
        return Err("That kind of file cannot be saved from here.".into());
    }
    let Some(path) = app.dialog().file().add_filter(ext.to_uppercase(), &[&ext]).set_file_name(&name).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let bytes = match data.strip_prefix("data:").and_then(|d| d.split_once(";base64,")) {
        Some((_, b64)) => base64_decode(b64)?,
        None => data.into_bytes(),
    };
    write_safely(&path, &bytes).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

/// File › Print › Save as PDF: asks where, then writes the pages the window has laid out for
/// printing straight to that file (Windows); returns the path, None when cancelled.
#[tauri::command]
async fn save_pdf(app: AppHandle, window: tauri::WebviewWindow, name: String, w_mm: f64, h_mm: f64, margins: [f64; 4]) -> R<Option<String>> {
    if cfg!(not(windows)) {
        return Err("native-pdf-unavailable".into());
    }
    let name: String = name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();
    let Some(path) = app.dialog().file().add_filter("PDF", &["pdf"]).set_file_name(format!("{}.pdf", name.trim())).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    pdf::write(&window, &path, w_mm, h_mm, margins.map(|m| m.clamp(0.0, 60.0))).await?;
    Ok(Some(path.display().to_string()))
}

/// Write a file so a crash or a full disk never leaves it half written: write a temporary file
/// beside it, flush it to disk, then rename it over the old one.
fn write_safely(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("{}.saving", path.extension().and_then(|e| e.to_str()).unwrap_or("tmp")));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn base64_decode(s: &str) -> R<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        acc = (acc << 6 | val(c).ok_or("The picture data is damaged.")? as u32) & 0x00FF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- options, recovery, recent

fn options_file(app: &AppHandle) -> Option<PathBuf> {
    dir(app, false).map(|d| d.join("options.json"))
}

#[tauri::command]
fn options(st: State<St>) -> Options {
    st.lock().opts.clone()
}

#[tauri::command]
fn set_options(app: AppHandle, st: State<St>, opts: Options) -> Out {
    if let Some(f) = options_file(&app) {
        let _ = write_safely(&f, serde_json::to_string(&opts).unwrap_or_default().as_bytes());
    }
    let mut a = st.lock();
    a.engine.su2 = su2_paths(&opts);
    a.engine.openfoam = openfoam_paths(&opts);
    a.opts = opts;
    out(&a)
}

fn su2_paths(o: &Options) -> flow_cli::engine::Su2Paths {
    flow_cli::engine::Su2Paths { exe: o.su2.clone(), folder: o.su2_folder.clone() }
}

fn openfoam_paths(o: &Options) -> flow_cli::engine::OpenFoamPaths {
    flow_cli::engine::OpenFoamPaths { exe: o.openfoam.clone(), folder: o.openfoam_folder.clone() }
}

/// File › Options › OpenFOAM: whether OpenFOAM is found where the options say (or in
/// DATUM_OPENFOAM, on the PATH, in the usual folders), and its version.
#[tauri::command]
async fn openfoam_info(path: String) -> R<String> {
    guard(|| flow_external::openfoam::locate(&path).map(|p| format!("OpenFOAM {} at {}", p.version, p.place())))
}

/// Solve › Write OpenFOAM Case: the model's OpenFOAM case (constant/, system/, 0/) written into a
/// folder the person chooses (or `folder`), without running OpenFOAM. Returns the folder, None when cancelled.
#[tauri::command]
async fn openfoam_export(app: AppHandle, st: State<'_, St>, folder: Option<String>) -> R<Option<String>> {
    let files = {
        let mut a = st.lock();
        let (m, rev) = (a.doc.m.clone(), a.doc.revision);
        guard(|| a.engine.openfoam_case(&m, rev))?
    };
    let Some(dir) = folder.map(PathBuf::from).or_else(|| app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok())) else { return Ok(None) };
    flow_external::write_files(&dir, &files)?;
    Ok(Some(dir.display().to_string()))
}

/// File › Options › SU2: whether SU2 is found where the options say (or on the PATH), and its version.
#[tauri::command]
async fn su2_info(path: String) -> R<String> {
    guard(|| flow_external::su2::locate(&path).map(|p| format!("SU2 {} at {}", p.version, p.exe.display())))
}

/// Solve › Write SU2 Case: the model's SU2 case written into a folder the person chooses (or
/// `folder`), without running SU2. Returns the folder, None when cancelled.
#[tauri::command]
async fn su2_export(app: AppHandle, st: State<'_, St>, folder: Option<String>) -> R<Option<String>> {
    let files = {
        let mut a = st.lock();
        let (m, rev) = (a.doc.m.clone(), a.doc.revision);
        guard(|| a.engine.su2_case(&m, rev))?
    };
    let Some(dir) = folder.map(PathBuf::from).or_else(|| app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok())) else { return Ok(None) };
    let case = flow_external::su2::Case { files, markers: vec![] };
    flow_external::su2::write(&dir, &case)?;
    Ok(Some(dir.display().to_string()))
}

#[derive(Serialize, Deserialize)]
struct Recovery {
    name: String,
    path: Option<String>,
    saved: String,
}

fn recovery_files(app: &AppHandle) -> Option<(PathBuf, PathBuf)> {
    dir(app, true).map(|d| (d.join("recovery.dflow"), d.join("recovery.json")))
}

fn clear_recovery(app: &AppHandle) {
    if let Some((a, b)) = recovery_files(app) {
        let _ = std::fs::remove_file(a);
        let _ = std::fs::remove_file(b);
    }
}

#[tauri::command]
fn autosave(app: AppHandle, st: State<St>) {
    let a = st.lock();
    if let (true, Some((file, meta))) = (a.dirty(), recovery_files(&app)) {
        let info = Recovery { name: a.doc.m.name.clone(), path: a.path.as_ref().map(|p| p.display().to_string()), saved: chrono::Local::now().format("%d-%b-%y %H:%M").to_string() };
        let _ = write_safely(&file, file::write(&a.doc.m).as_bytes());
        let _ = write_safely(&meta, serde_json::to_string(&info).unwrap_or_default().as_bytes());
    }
}

#[tauri::command]
fn recovery(app: AppHandle) -> Option<Recovery> {
    let (file, meta) = recovery_files(&app)?;
    file.exists().then_some(())?;
    serde_json::from_str(&read_limited(&meta).ok()?).ok()
}

#[tauri::command]
fn recover(app: AppHandle, st: State<St>, keep: bool) -> R<Option<Out>> {
    let info = recovery(app.clone());
    let files = recovery_files(&app);
    if !keep {
        clear_recovery(&app);
        return Ok(None);
    }
    let (file, _) = files.ok_or("No recovered model was found.")?;
    let text = read_limited(&file)?;
    let mut a = st.lock();
    guard(|| {
        let (m, notes) = file::read(&text)?;
        a.load(m, info.and_then(|i| i.path).map(PathBuf::from), notes);
        // Recovered work is not on disk yet.
        a.saved = None;
        Ok(Some(out(&a)))
    })
}

fn recent_paths(app: &AppHandle) -> Vec<String> {
    options_file(app).map(|f| f.with_file_name("recent.json")).and_then(|f| read_limited(&f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn remember(app: &AppHandle, path: &Path) {
    let p = path.display().to_string();
    let mut v = recent_paths(app);
    v.retain(|x| *x != p);
    v.insert(0, p);
    v.truncate(12);
    if let Some(f) = options_file(app).map(|f| f.with_file_name("recent.json")) {
        let _ = write_safely(&f, serde_json::to_string(&v).unwrap_or_default().as_bytes());
    }
}

#[derive(Serialize)]
struct Recent {
    path: String,
    name: String,
    modified: String,
}

#[tauri::command]
fn recent(app: AppHandle) -> Vec<Recent> {
    recent_paths(&app)
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?.modified().ok()?;
            let modified = chrono::DateTime::<chrono::Local>::from(m).format("%d-%b-%y %H:%M").to_string();
            let name = Path::new(&p).file_stem()?.to_string_lossy().into_owned();
            Some(Recent { path: p, name, modified })
        })
        .collect()
}

/// The file given on the command line (a double-clicked .dflow), or the last one when asked.
#[tauri::command]
fn startup_file(app: AppHandle, st: State<St>) -> Option<String> {
    let last = || if st.lock().opts.open_last { recent_paths(&app).into_iter().find(|p| Path::new(p).exists()) } else { None };
    std::env::args().skip(1).find(|a| a.to_lowercase().ends_with(".dflow")).or_else(last)
}

/// Whether a link may be opened: the project's own GitHub pages and the Datum site only (an exact
/// prefix, then plain URL characters).
fn link_allowed(url: &str) -> bool {
    [GITHUB, SITE].iter().any(|base| url.strip_prefix(base).is_some_and(|rest| (rest.is_empty() || rest.starts_with('/')) && rest.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.#?=&".contains(c)) && !rest.contains("..")))
}

/// Opens one of the project's pages in the browser (only those).
#[tauri::command]
fn open_link(url: String) -> R<()> {
    if !link_allowed(&url) {
        return Err("Only the Datum Flow pages on GitHub and the Datum site can be opened.".into());
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&url).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn quit(app: AppHandle) {
    clear_recovery(&app);
    app.exit(0);
}

#[tauri::command]
async fn guide(app: AppHandle) -> R<String> {
    tauri::async_runtime::spawn_blocking(move || update::guide(&app).map(|p| p.display().to_string())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn check_update(st: State<'_, St>) -> R<update::Info> {
    let beta = st.lock().opts.beta;
    tauri::async_runtime::spawn_blocking(move || update::check(beta)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_update(app: AppHandle, url: String, sums: Option<String>) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || update::install(&app, &url, sums.as_deref())).await.map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Anything that ever panics is written to crash.log (version, place, message) for an issue report.
            if let Some(log) = dir(app.handle(), true).map(|d| d.join("crash.log")) {
                let default = std::panic::take_hook();
                std::panic::set_hook(Box::new(move |info| {
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
                        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
                        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
                        let _ = writeln!(f, "{} Datum Flow {} panicked at {at}: {what}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), env!("CARGO_PKG_VERSION"));
                    }
                    default(info);
                }));
            }
            let opts: Options = options_file(app.handle()).and_then(|f| read_limited(&f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            app.manage(St(Mutex::new(App::new(opts))));
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                if w.state::<St>().lock().dirty() {
                    api.prevent_close();
                    let _ = w.emit("close-requested", ());
                } else {
                    clear_recovery(w.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            state, apply, sketch_open, sketch_cmd, sketch_view, sketch_finish, sketch_cancel, undo, redo, new_doc, fluid_preset, import_dxf, mesh, mesh_view, mesh3, mesh3_view, import_mesh, clear_mesh3, check, solve_start, solve_stop, su2_info, su2_export, openfoam_info, openfoam_export, targets, sweep_start, sweep_table, adapt_start, summary, field, field3, probes3, field_ranges,
            paths, across, arrows, probe, probes, line, values, export_text, verification, open, save, save_file, save_pdf, options, set_options, autosave, recovery, recover, recent, startup_file, open_link, version, quit, check_update, install_update, guide, show_frame, frames_target, save_frame
        ])
        .run(tauri::generate_context!())
        .expect("Datum Flow failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_replaces_the_file_whole_and_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("datum-flow-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("model.dflow");
        write_safely(&f, b"first, and longer than the second").unwrap();
        write_safely(&f, b"second").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file left");
        // A folder that does not exist: an error, and nothing written.
        assert!(write_safely(&dir.join("no/such/model.dflow"), b"x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_projects_own_pages_open() {
        for ok in [GITHUB, "https://github.com/Edgar-Mendonca/Datum-Flow/releases", "https://github.com/Edgar-Mendonca/Datum-Flow/issues/new", "https://edgar-mendonca.github.io/Datum/apps/flow"] {
            assert!(link_allowed(ok), "{ok}");
        }
        for bad in ["https://github.com/Edgar-Mendonca/Datum-Flow.evil.example/x", "https://github.com/Edgar-Mendonca/Datum-Flow/../../other", "https://example.com", "file:///etc/passwd", "https://github.com/Edgar-Mendonca/Datum-Flow/ --flag", "https://edgar-mendonca.github.io/Datumx"] {
            assert!(!link_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn a_model_is_dirty_only_after_a_real_change_and_clean_after_loading() {
        let mut a = App::new(Options::default());
        assert!(!a.dirty());
        a.doc.apply(Op::SetName { name: "Duct".into() }).unwrap();
        assert!(a.dirty());
        a.saved = Some(a.doc.revision);
        assert!(!a.dirty());
        a.doc.undo();
        assert!(a.dirty());
        // A model just loaded has nothing to lose: an example, or an opened file.
        a.load(examples::example("cylinder").unwrap(), None, vec![]);
        assert!(!a.dirty() && a.path.is_none());
        a.load(examples::example("cylinder").unwrap(), Some(PathBuf::from("x.dflow")), vec!["note".into()]);
        assert!(!a.dirty() && out(&a).notes.len() == 1 && out(&a).file == "x");
        // New models take the unit system from Options; examples keep their own.
        a.opts.units = "US".into();
        a.load(Model::default(), None, vec![]);
        assert!(a.doc.m.units == Units::US && !a.dirty());
    }

    #[test]
    fn what_the_window_gets_has_the_engines_fields_and_the_shells() {
        let mut a = App::new(Options::default());
        a.load(examples::example("cylinder").unwrap(), None, vec![]);
        let v = serde_json::to_value(out(&a)).unwrap();
        for key in ["m", "units", "numbers", "edges", "bounds", "can_undo", "path", "file", "dirty", "notes", "version", "examples", "templates", "has_mesh", "has_results"] {
            assert!(v.get(key).is_some(), "{key} is missing");
        }
        assert_eq!(v["examples"].as_array().unwrap().len(), examples::EXAMPLES.len());
        assert_eq!(v["templates"].as_array().unwrap().len(), examples::TEMPLATES.len());
    }

    #[test]
    fn exported_text_is_safe_for_spreadsheets_and_pictures_decode() {
        assert_eq!(csv_safe("=1+1"), "'=1+1");
        assert_eq!(csv_safe("-12.5"), "-12.5");
        assert_eq!(csv_safe("a,b"), "\"a,b\"");
        assert_eq!(csv_safe("@x \"y\""), "\"'@x \"\"y\"\"\"");
        assert_eq!(base64_decode("SGVsbG8=").unwrap(), b"Hello");
        assert!(base64_decode("SGV$bG8=").is_err());
    }

    #[test]
    fn a_panic_in_an_action_becomes_a_message() {
        let r: R<()> = guard(|| panic!("boom"));
        assert!(r.unwrap_err().contains("internal error"));
    }
}
