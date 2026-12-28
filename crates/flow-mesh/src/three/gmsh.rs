//! Gmsh as a separate program (0.2.11, following Datum Mesh's Gmsh service): for shapes Flow's
//! own mesher does not take, the drawing is written as a Gmsh script (the region as plane
//! surfaces joined and cut with the OpenCASCADE kernel, then extruded or revolved), Gmsh is run
//! as its own process with a time limit, and the `.msh` it writes is read back. Gmsh is never
//! bundled or linked: the person installs it (gmsh.info) and Flow finds it under Options, in
//! `DATUM_GMSH`, or on the PATH; if it is not there, the message says so plainly.
//!
//! Gmsh's surfaces are not Flow's edges, so every boundary face is tagged by where it lies: on
//! the start or end cap, or on the sweep of the drawing's edge it is nearest to. Each element's
//! solid part is found by where its centre lies in the drawing.

use super::mesh3::{split_boundary_tets, Mesh3, Tag};
use flow_core::model::{arc, arc_mid, Axis, EdgeRef, Geom, Model, Sweep3, Three};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long Gmsh may run before it is stopped.
pub const LIMIT: Duration = Duration::from_secs(300);

const NOT_FOUND: &str = "Gmsh was not found. Gmsh is a free mesher you install yourself (from gmsh.info); Datum Flow runs it as a separate program and never includes it. Install it and put it on the PATH, or set where it is under File › Options › Gmsh.";

/// Where Gmsh is: the path set under Options (when not empty), then `DATUM_GMSH`, then the PATH.
pub fn find(setting: &str) -> Result<PathBuf, String> {
    let setting = setting.trim();
    if !setting.is_empty() {
        let p = PathBuf::from(setting);
        return if p.is_file() { Ok(p) } else { Err(format!("Gmsh was not found at {setting} (File › Options › Gmsh). Set the path to gmsh{}, or leave it empty to look on the PATH.", if cfg!(windows) { ".exe" } else { "" })) };
    }
    if let Ok(p) = std::env::var("DATUM_GMSH") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    let exe = if cfg!(windows) { "gmsh.exe" } else { "gmsh" };
    std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join(exe)).find(|p| p.is_file())).ok_or_else(|| NOT_FOUND.to_string())
}

/// The Gmsh script for the model's 3D shape: elements about `h` across, 10-node tetrahedra,
/// saved to `out` as `.msh` 4.1 ASCII.
pub fn script(m: &Model, t: &Three, h: f64, out: &str) -> Result<String, String> {
    use std::fmt::Write;
    let mut s = String::from("// Written by Datum Flow: the drawing, extruded or revolved, for Gmsh to mesh.\nSetFactory(\"OpenCASCADE\");\nGeometry.Tolerance = 1e-9;\n");
    let (mut np, mut nc, mut nl, mut ns) = (0usize, 0usize, 0usize, 0usize);
    let mut point = |s: &mut String, p: [f64; 2]| {
        np += 1;
        let _ = writeln!(s, "Point({np}) = {{{:e}, {:e}, 0}};", p[0], p[1]);
        np
    };
    let mut add = vec![];
    let mut cut = vec![];
    for sh in &m.shapes {
        ns += 1;
        match &sh.geom {
            Geom::Circle { c, r } => {
                let _ = writeln!(s, "Disk({ns}) = {{{:e}, {:e}, 0, {:e}}};", c[0], c[1], r);
            }
            Geom::Poly { pts, bulge } => {
                let n = pts.len();
                let ids: Vec<usize> = pts.iter().map(|&p| point(&mut s, p)).collect();
                let mut curves = vec![];
                for i in 0..n {
                    let (a, b) = (ids[i], ids[(i + 1) % n]);
                    let bu = bulge.get(i).copied().unwrap_or(0.0);
                    if bu == 0.0 {
                        nc += 1;
                        let _ = writeln!(s, "Line({nc}) = {{{a}, {b}}};");
                        curves.push(nc);
                    } else {
                        // An arc through its middle point, in two halves (each under half a turn).
                        let (cen, _, _, _) = arc(pts[i], pts[(i + 1) % n], bu);
                        let mid = arc_mid(pts[i], pts[(i + 1) % n], bu);
                        let (c, md) = (point(&mut s, cen), point(&mut s, mid));
                        for (u, v) in [(a, md), (md, b)] {
                            nc += 1;
                            let _ = writeln!(s, "Circle({nc}) = {{{u}, {c}, {v}}};");
                            curves.push(nc);
                        }
                    }
                }
                nl += 1;
                let list: Vec<String> = curves.iter().map(|c| c.to_string()).collect();
                let _ = writeln!(s, "Curve Loop({nl}) = {{{}}};\nPlane Surface({ns}) = {{{nl}}};", list.join(", "));
            }
        }
        if sh.hole { cut.push(ns) } else { add.push(ns) }
    }
    if add.is_empty() {
        return Err("There is nothing to mesh: draw the flow region first.".into());
    }
    let list = |v: &[usize]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
    let mut region = format!("r() = {{{}}};\n", list(&add));
    if add.len() > 1 {
        region = format!("r() = BooleanUnion{{ Surface{{{}}}; Delete; }}{{ Surface{{{}}}; Delete; }};\n", add[0], list(&add[1..]));
    }
    if !cut.is_empty() {
        region += &format!("r() = BooleanDifference{{ Surface{{r()}}; Delete; }}{{ Surface{{{}}}; Delete; }};\n", list(&cut));
    }
    s += &region;
    match t.sweep {
        Sweep3::Extrude { depth } => {
            let _ = writeln!(s, "Extrude {{0, 0, {depth:e}}} {{ Surface{{r()}}; }}");
        }
        Sweep3::Revolve { axis, at, angle } => {
            let (d, p) = match axis { Axis::X => ([1, 0, 0], [0.0, at, 0.0]), Axis::Y => ([0, 1, 0], [at, 0.0, 0.0]) };
            let _ = writeln!(s, "Extrude {{{{{}, {}, {}}}, {{{:e}, {:e}, 0}}, {angle:e}}} {{ Surface{{r()}}; }}", d[0], d[1], d[2], p[0], p[1]);
        }
    }
    let _ = write!(s, "Mesh.MeshSizeMax = {h:e};\nMesh.MeshSizeMin = {:e};\nMesh.ElementOrder = 2;\nMesh.HighOrderOptimize = 1;\nMesh.MshFileVersion = 4.1;\nMesh.Binary = 0;\nMesh.SaveAll = 1;\nMesh 3;\nSave \"{out}\";\n", h / 10.0);
    Ok(s)
}

/// The last lines of Gmsh's output, for a message: its error lines if it printed any, else its last few.
pub fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let errors: Vec<&str> = lines.iter().copied().filter(|l| l.starts_with("Error")).collect();
    let pick = if errors.is_empty() { &lines[lines.len().saturating_sub(4)..] } else { &errors[errors.len().saturating_sub(4)..] };
    if pick.is_empty() { "no output".into() } else { pick.join(" / ") }
}

/// Run Gmsh on `geo` in `dir`, its output to a log there; past `limit` it is stopped. Returns the output.
pub fn run(gmsh: &Path, geo: &Path, dir: &Path, limit: Duration) -> Result<String, String> {
    let log_path = dir.join("gmsh.log");
    let log = std::fs::File::create(&log_path).map_err(|e| format!("Gmsh's log could not be made: {e}"))?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(gmsh)
        .arg(geo)
        .arg("-parse_and_exit")
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .stdout(log)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("Gmsh could not be started from {}: {e}", gmsh.display()))?;
    let t0 = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("Gmsh could not be watched: {e}"))? {
            let out = std::fs::read_to_string(&log_path).unwrap_or_default();
            if !status.success() {
                return Err(format!("Gmsh failed (exit status {}): {}", status.code().map(|c| c.to_string()).unwrap_or_else(|| "none".into()), tail(&out)));
            }
            return Ok(out);
        }
        if t0.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Gmsh did not finish within {:.0} s and was stopped. Try a larger 3D element size.", limit.as_secs_f64()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The 2D edge (or cap) a boundary face lies on, from its corners' places in the drawing.
pub fn classify(m: &Model, t: &Three, corners: &[[f64; 3]]) -> Option<Tag> {
    let s = super::build::side(m, t);
    let span = m.bounds().map(|b| (b[2] - b[0]).hypot(b[3] - b[1])).unwrap_or(1.0);
    let back: Vec<([f64; 2], f64)> = corners.iter().map(|&q| t.unplace(q, s)).collect();
    let tol = 1e-6;
    if !t.full_turn() {
        // A corner on a revolve's axis is on both caps: only the others say which.
        let r = |p: [f64; 2]| match t.sweep { Sweep3::Revolve { axis: Axis::X, at, .. } => (p[1] - at).abs(), Sweep3::Revolve { axis: Axis::Y, at, .. } => (p[0] - at).abs(), Sweep3::Extrude { .. } => f64::INFINITY };
        let off: Vec<f64> = back.iter().filter(|b| r(b.0) > 1e-9 * span).map(|b| b.1).collect();
        let off: Vec<f64> = if off.is_empty() { back.iter().map(|b| b.1).collect() } else { off };
        if off.iter().all(|f| f.abs() < tol) {
            return Some(Tag::Start);
        }
        if off.iter().all(|f| (f - 1.0).abs() < tol) {
            return Some(Tag::End);
        }
    }
    // The nearest edge, by the farthest corner from it.
    let mut best: Option<(f64, EdgeRef)> = None;
    for sh in &m.shapes {
        let (o, starts) = sh.geom.outline(span / 2000.0, 256);
        for e in 0..sh.geom.edges() {
            let a = starts[e];
            let z = starts.get(e + 1).copied().unwrap_or(o.len());
            let mut pts: Vec<[f64; 2]> = o[a..z].to_vec();
            pts.push(o[z % o.len()]);
            let d = back.iter().map(|(p, _)| pts.windows(2).map(|w| seg_dist(*p, w[0], w[1])).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, EdgeRef { shape: sh.id, edge: e as u32 }));
            }
        }
    }
    best.filter(|b| b.0 < 1e-3 * span).map(|b| Tag::edge(b.1))
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let f = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (a[0] + f * dx - p[0]).hypot(a[1] + f * dy - p[1])
}

/// Tag a mesh's boundary faces by where they lie, and its elements by the solid part they are in.
pub fn retag(ms: &mut Mesh3, m: &Model, t: &Three) {
    let nc = if ms.hex() { 4 } else { 3 };
    let mut tags: Vec<Tag> = vec![];
    let mut idx = std::collections::HashMap::new();
    let mut faces = ms.faces.clone();
    for f in faces.iter_mut() {
        let x = ms.face_xyz(f);
        let tag = classify(m, t, &x[..nc]).unwrap_or_else(|| ms.tags[f.tag as usize].clone());
        let i = *idx.entry(tag.clone()).or_insert_with(|| {
            tags.push(tag);
            tags.len() - 1
        });
        f.tag = i as u32;
    }
    ms.faces = faces;
    ms.tags = tags;
    let s = super::build::side(m, t);
    let solids: Vec<(u32, Vec<[f64; 2]>)> = m.shapes.iter().filter(|x| x.solid.is_some()).map(|x| (x.id, x.geom.outline(f64::INFINITY, 64).0)).collect();
    if !solids.is_empty() {
        for e in 0..ms.count() {
            let (p, _) = t.unplace(ms.centre(e), s);
            ms.solid[e] = solids.iter().find(|(_, o)| crate::mesh::inside(o, p)).map(|x| x.0).unwrap_or(0);
        }
    }
}

/// Mesh the model's 3D shape with Gmsh (`setting`: the path set under Options, or empty).
pub fn mesh(m: &Model, setting: &str) -> Result<Mesh3, String> {
    let t = super::build::three(m)?;
    let gmsh = find(setting)?;
    let h = super::build::size(m, t, false);
    let dir = std::env::temp_dir().join(format!("datum-flow-gmsh-{}-{}", std::process::id(), Instant::now().elapsed().as_nanos() ^ (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0))));
    std::fs::create_dir_all(&dir).map_err(|e| format!("The folder for Gmsh's files could not be made: {e}"))?;
    let result = (|| {
        let geo = dir.join("model.geo");
        std::fs::write(&geo, script(m, t, h, "model.msh")?).map_err(|e| format!("Gmsh's script could not be written: {e}"))?;
        let log = run(&gmsh, &geo, &dir, LIMIT)?;
        let text = std::fs::read_to_string(dir.join("model.msh")).map_err(|_| format!("Gmsh wrote no mesh: {}", tail(&log)))?;
        let raw = super::msh::read_msh(&text, 1.0)?;
        let mut ms = super::msh::to_mesh3(raw)?;
        retag(&mut ms, m, t);
        let split = split_boundary_tets(&mut ms);
        // "Info : Running '…' [Gmsh 4.13.1, 1 node, …]": the version, when it says.
        let version = log.lines().find_map(|l| l.split("[Gmsh ").nth(1)).and_then(|v| v.split([',', ']']).next()).map(|v| format!(" {}", v.trim())).unwrap_or_default();
        ms.method = format!("{} by Gmsh{version} (a separate program){}", ms.kind(), if split > 0 { format!("; {split} tetrahedra with no corner inside the region were split at their centre") } else { String::new() });
        ms.geom_volume = super::build::geom_volume(m, t);
        Ok(ms)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}
