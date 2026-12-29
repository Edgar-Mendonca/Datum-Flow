//! An OpenFOAM case written from a model and its mesh: the mesh in OpenFOAM's own format
//! (`constant/polyMesh`), the fluid (`constant/`), the boundary values (`0/U`, `0/p`) and the
//! solver's controls (`system/`). Every file is Datum Flow's own text; nothing of OpenFOAM's is
//! copied.
//!
//! OpenFOAM is three-dimensional: a plane model is one layer of cells, as deep as the model, with
//! `empty` front and back faces. Datum Flow's six-node triangles are cut into four straight
//! triangles through their corner and midside nodes (as for SU2), and each becomes a prism, so the
//! cells' corners are Datum Flow's nodes. Every boundary is one OpenFOAM patch.
//!
//! OpenFOAM's incompressible solvers work in kinematic pressure (p / ρ, m²/s²) and kinematic
//! viscosity (μ / ρ, m²/s); both are written so.

use flow_core::model::*;
use flow_mesh::{Issue, Mesh};
use flow_solve::Setup;
use std::collections::HashMap;
use std::fmt::Write;

/// The files of a case, and the patch each boundary became.
#[derive(Clone, Debug, Default)]
pub struct Case {
    /// File name (with its folder) and text, in the order they are written.
    pub files: Vec<(String, String)>,
    /// Boundary id and its patch's name.
    pub patches: Vec<(u32, String)>,
    /// The mesh as written.
    pub poly: PolyMesh,
}

impl Case {
    pub fn file(&self, name: &str) -> Option<&str> {
        self.files.iter().find(|f| f.0 == name).map(|f| f.1.as_str())
    }
    pub fn patch(&self, boundary: u32) -> Option<&str> {
        self.patches.iter().find(|m| m.0 == boundary).map(|m| m.1.as_str())
    }
}

/// The front and back patch of a plane model.
pub const EMPTY: &str = "frontAndBack";

/// A boundary's patch name: OpenFOAM's words hold no spaces or brackets, so only letters, digits
/// and `_` are kept, after the boundary's id (which keeps them apart and starts with a letter).
pub fn patch_name(b: &Boundary) -> String {
    let clean: String = b.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(32).collect();
    let clean = clean.trim_matches('_');
    if clean.is_empty() { format!("b{}", b.id) } else { format!("b{}_{clean}", b.id) }
}

fn issue(level: &'static str, text: impl Into<String>, fix: &str, boundary: u32) -> Issue {
    Issue { level, text: text.into(), fix: fix.into(), boundary }
}

/// What OpenFOAM cannot be given from this model, said before solving: every Datum Flow condition
/// either maps onto OpenFOAM's steady incompressible laminar solver or is refused here with the reason.
pub fn check(m: &Model) -> Vec<Issue> {
    let mut out = vec![];
    let own = "or choose Datum Flow's own solver (Solve › Solver).";
    let no = |what: &str, why: &str, fix: &str| issue("error", format!("OpenFOAM cannot be given this model: {what}. {why}"), fix, 0);
    if m.three.is_some() {
        out.push(no("it is 3D", "In this release OpenFOAM is run on 2D models only.", &format!("Choose Geometry › 2D Only, {own}")));
    }
    if m.solver.time.on {
        out.push(no("it is solved in time", "In this release OpenFOAM is run for steady flow only.", &format!("Turn time off (Solve › In Time), {own}")));
    }
    if m.physics.axisymmetric {
        out.push(no("it is axisymmetric", "Round bodies (OpenFOAM's wedge) are not written in this release.", &format!("Turn axisymmetric off in Physics, {own}")));
    }
    if m.physics.heat {
        out.push(no("heat is on", "Heat and buoyancy need another OpenFOAM solver, which is not written in this release.", &format!("Turn heat off in Physics, {own}")));
    }
    if !m.fluid.viscosity.is_newtonian() || m.fluid.mu_follows_t {
        out.push(no("its viscosity changes with the shear rate or the temperature", "OpenFOAM is given a fluid of constant viscosity.", &format!("Use a Newtonian fluid of constant viscosity (Physics › Fluid), {own}")));
    }
    if m.shapes.iter().any(|s| s.solid.is_some()) {
        out.push(no("it has solid parts", "Heat through solids needs OpenFOAM's multi-region set-up, which is not written.", &format!("Make the solid parts holes or fluid, {own}")));
    }
    for b in m.boundaries.iter().filter(|b| !b.edges.is_empty()) {
        match &b.kind {
            BcKind::Periodic { .. } => out.push(issue("error", format!("OpenFOAM cannot be given \"{}\": periodic boundaries (OpenFOAM's cyclic patches need matching faces) are not written in this release.", b.name), &format!("Use an inlet and an outlet instead, {own}"), b.id)),
            BcKind::PressureInlet { .. } => out.push(issue("error", format!("OpenFOAM cannot be given \"{}\": a pressure inlet is not written for OpenFOAM in this release.", b.name), &format!("Give it a speed or a flow rate (an inlet), {own}"), b.id)),
            _ => {}
        }
    }
    if m.solver.supg {
        out.push(issue("warning", "Streamline stabilisation is Datum Flow's own: OpenFOAM uses its own upwind-biased scheme, so the setting is not used.", "Leave it: OpenFOAM solves without it.", 0));
    }
    out
}

/// A patch of the mesh: its name, OpenFOAM type, and its faces (`start`, `n`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patch {
    pub name: String,
    pub kind: &'static str,
    pub start: usize,
    pub n: usize,
}

/// OpenFOAM's mesh: points, faces (by points; normals from owner to neighbour, or out of the
/// region), each face's owner and each internal face's neighbour, and the patches. Internal faces
/// come first, in order of owner then neighbour; boundary faces follow, grouped by patch.
#[derive(Clone, Debug, Default)]
pub struct PolyMesh {
    pub points: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
    pub owner: Vec<usize>,
    pub neighbour: Vec<usize>,
    pub patches: Vec<Patch>,
    /// Every cell's three corners (Datum Flow's nodes), anticlockwise.
    pub cells: Vec<[usize; 3]>,
    /// For each boundary face of a patch other than the front and back, the Datum Flow boundary
    /// edge it lies on (index into the mesh's edges) and its half (0: from n[0] to n[1], 1: from n[1] to n[2]).
    pub on_edge: Vec<(usize, usize)>,
}

impl PolyMesh {
    pub fn internal(&self) -> usize {
        self.neighbour.len()
    }
    /// The centre of a cell in the plane (its triangle's centroid).
    pub fn centre(&self, c: usize) -> [f64; 2] {
        let t = self.cells[c];
        let p = |i: usize| self.points[t[i]];
        [(p(0)[0] + p(1)[0] + p(2)[0]) / 3.0, (p(0)[1] + p(1)[1] + p(2)[1]) / 3.0]
    }
    /// The centre of a boundary face in the plane (the middle of its edge).
    pub fn face_centre(&self, f: usize) -> [f64; 2] {
        let v = &self.faces[f];
        [(self.points[v[0]][0] + self.points[v[1]][0]) / 2.0, (self.points[v[0]][1] + self.points[v[1]][1]) / 2.0]
    }
}

/// The four straight triangles of a six-node triangle (corners 0, 1, 2 anticlockwise; midside
/// nodes 3 on 0–1, 4 on 1–2, 5 on 2–0), each anticlockwise.
pub fn split(t: &[u32; 6]) -> [[usize; 3]; 4] {
    let n = |i: usize| t[i] as usize;
    [[n(0), n(3), n(5)], [n(3), n(1), n(4)], [n(5), n(4), n(2)], [n(3), n(4), n(5)]]
}

/// The mesh as OpenFOAM's: one layer of prisms, `depth` deep, over the four straight triangles of
/// every element; one patch per boundary (`patches`, with their types), then the front and back.
pub fn poly_mesh(mesh: &Mesh, patches: &[(u32, String, &'static str)], depth: f64) -> Result<PolyMesh, String> {
    let n = mesh.nodes.len();
    let mut pm = PolyMesh { points: Vec::with_capacity(2 * n), ..Default::default() };
    pm.points.extend(mesh.nodes.iter().map(|p| [p[0], p[1], 0.0]));
    pm.points.extend(mesh.nodes.iter().map(|p| [p[0], p[1], depth]));
    for t in &mesh.tris {
        pm.cells.extend(split(t));
    }
    // Each side of each straight triangle, by its two nodes: the cell it belongs to and its direction there.
    let mut once: HashMap<(usize, usize), (usize, usize, usize)> = HashMap::with_capacity(3 * pm.cells.len());
    let mut internal: Vec<(usize, usize, [usize; 2])> = Vec::with_capacity(3 * pm.cells.len() / 2);
    for (c, t) in pm.cells.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let key = (a.min(b), a.max(b));
            match once.remove(&key) {
                // Shared with an earlier cell, the owner: its direction makes the face point out of it.
                Some((c0, a0, b0)) => internal.push((c0, c, [a0, b0])),
                None => { once.insert(key, (c, a, b)); }
            }
        }
    }
    internal.sort_unstable_by_key(|f| (f.0, f.1));
    for (o, nb, [a, b]) in &internal {
        pm.faces.push(vec![*a, *b, b + n, a + n]);
        pm.owner.push(*o);
        pm.neighbour.push(*nb);
    }
    for (id, name, kind) in patches {
        let start = pm.faces.len();
        for (k, e) in mesh.edges.iter().enumerate().filter(|(_, e)| e.boundary == *id) {
            for half in 0..2 {
                let (p, q) = (e.n[half] as usize, e.n[half + 1] as usize);
                let (c, a, b) = once.remove(&(p.min(q), p.max(q))).ok_or_else(|| format!("Boundary edge {} of shape {} is not on the outside of the mesh.", e.edge + 1, e.shape))?;
                pm.faces.push(vec![a, b, b + n, a + n]);
                pm.owner.push(c);
                pm.on_edge.push((k, half));
            }
        }
        pm.patches.push(Patch { name: name.clone(), kind, start, n: pm.faces.len() - start });
    }
    if !once.is_empty() {
        return Err(format!("{} sides on the outside of the mesh have no boundary: give every edge one (Physics) before writing the OpenFOAM case.", once.len()));
    }
    let start = pm.faces.len();
    for (c, t) in pm.cells.iter().enumerate() {
        // The back (z = 0) turns clockwise seen from the front, so it points out of the cell.
        pm.faces.push(vec![t[0], t[2], t[1]]);
        pm.owner.push(c);
        pm.faces.push(vec![t[0] + n, t[1] + n, t[2] + n]);
        pm.owner.push(c);
    }
    pm.patches.push(Patch { name: EMPTY.into(), kind: "empty", start, n: pm.faces.len() - start });
    Ok(pm)
}

/// OpenFOAM's file header.
fn header(class: &str, location: &str, object: &str, note: Option<&str>) -> String {
    let mut s = format!("/* Written by Datum Flow {} for OpenFOAM. */\nFoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n", env!("CARGO_PKG_VERSION"));
    if let Some(n) = note {
        let _ = writeln!(s, "    note        \"{n}\";");
    }
    let _ = write!(s, "    location    \"{location}\";\n    object      {object};\n}}\n\n");
    s
}

fn labels(s: &mut String, v: &[usize]) {
    let _ = write!(s, "{}\n(\n", v.len());
    for x in v {
        let _ = writeln!(s, "{x}");
    }
    s.push_str(")\n");
}

/// The five files of `constant/polyMesh`.
pub fn poly_files(pm: &PolyMesh) -> Vec<(String, String)> {
    let at = "constant/polyMesh";
    let note = format!("nPoints:{}  nCells:{}  nFaces:{}  nInternalFaces:{}", pm.points.len(), pm.cells.len(), pm.faces.len(), pm.internal());
    let mut points = header("vectorField", at, "points", None);
    let _ = write!(points, "{}\n(\n", pm.points.len());
    for p in &pm.points {
        let _ = writeln!(points, "({:?} {:?} {:?})", p[0], p[1], p[2]);
    }
    points.push_str(")\n");
    let mut faces = header("faceList", at, "faces", None);
    let _ = write!(faces, "{}\n(\n", pm.faces.len());
    for f in &pm.faces {
        let _ = writeln!(faces, "{}({})", f.len(), f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" "));
    }
    faces.push_str(")\n");
    let mut owner = header("labelList", at, "owner", Some(&note));
    labels(&mut owner, &pm.owner);
    let mut neighbour = header("labelList", at, "neighbour", Some(&note));
    labels(&mut neighbour, &pm.neighbour);
    let mut boundary = header("polyBoundaryMesh", at, "boundary", None);
    let _ = write!(boundary, "{}\n(\n", pm.patches.len());
    for p in &pm.patches {
        let group = if p.kind == "patch" { String::new() } else { format!("        inGroups        1({});\n", p.kind) };
        let _ = write!(boundary, "    {}\n    {{\n        type            {};\n{group}        nFaces          {};\n        startFace       {};\n    }}\n", p.name, p.kind, p.n, p.start);
    }
    boundary.push_str(")\n");
    [("points", points), ("faces", faces), ("owner", owner), ("neighbour", neighbour), ("boundary", boundary)].into_iter().map(|(n, t)| (format!("{at}/{n}"), t)).collect()
}

/// The mean over half `half` of a boundary edge of a value Datum Flow holds at its three nodes
/// (`v`: at n[0], n[1], n[2]), along the edge's quadratic: so OpenFOAM's face values carry exactly
/// Datum Flow's flow through a straight edge.
pub fn half_mean(v: [f64; 3], half: usize) -> f64 {
    let w = if half == 0 { [5.0 / 12.0, 2.0 / 3.0, -1.0 / 12.0] } else { [-1.0 / 12.0, 2.0 / 3.0, 5.0 / 12.0] };
    w[0] * v[0] + w[1] * v[1] + w[2] * v[2]
}

/// What each boundary becomes: its patch type.
fn patch_kind(b: &Boundary) -> &'static str {
    match b.kind {
        BcKind::Wall { .. } => "wall",
        BcKind::Symmetry => "symmetry",
        _ => "patch",
    }
}

/// The OpenFOAM case for a model on its mesh. `setup` is Datum Flow's own problem on that mesh
/// (`Setup::from_model`): its fixed speeds are what the inlets and moving walls hold.
pub fn case(m: &Model, mesh: &Mesh, setup: &Setup) -> Result<Case, String> {
    if let Some(e) = check(m).into_iter().find(|i| i.level == "error") {
        return Err(format!("{} {}", e.text, e.fix));
    }
    if mesh.tris.is_empty() {
        return Err("There is no mesh to write: mesh the model first.".into());
    }
    if !(m.physics.depth > 0.0 && m.fluid.rho > 0.0 && m.fluid.mu > 0.0) {
        return Err("OpenFOAM needs a depth, a density and a viscosity above zero (Physics).".into());
    }
    let used: Vec<&Boundary> = m.boundaries.iter().filter(|b| mesh.edges.iter().any(|e| e.boundary == b.id)).collect();
    if let Some(e) = mesh.edges.iter().find(|e| !used.iter().any(|b| b.id == e.boundary)) {
        return Err(format!("Edge {} of shape {} has no boundary: give it one (Physics) before writing the OpenFOAM case.", e.edge + 1, e.shape));
    }
    let kinds: Vec<(u32, String, &'static str)> = used.iter().map(|b| (b.id, patch_name(b), patch_kind(b))).collect();
    let pm = poly_mesh(mesh, &kinds, m.physics.depth)?;
    let patches: Vec<(u32, String)> = kinds.iter().map(|k| (k.0, k.1.clone())).collect();
    let mut files = poly_files(&pm);
    let walls: Vec<String> = used.iter().filter(|b| matches!(b.kind, BcKind::Wall { .. })).map(|b| patch_name(b)).collect();
    files.push(("system/controlDict".into(), control(m, &[])));
    if !walls.is_empty() {
        files.push(("system/controlDict.forces".into(), control(m, &walls)));
    }
    files.push(("system/fvSchemes".into(), schemes()));
    files.push(("system/fvSolution".into(), solution(m, !used.iter().any(|b| matches!(b.kind, BcKind::Outlet { .. })))));
    let nu = m.fluid.mu / m.fluid.rho;
    for (name, obj) in [("transportProperties", "transportProperties"), ("physicalProperties", "physicalProperties")] {
        // Both names: OpenFOAM's releases read one or the other.
        let mut s = header("dictionary", "constant", obj, None);
        let _ = write!(s, "// The fluid: kinematic viscosity μ / ρ = {:?} / {:?} (m²/s).\ntransportModel  Newtonian;\nviscosityModel  constant;\nnu              [0 2 -1 0 0 0 0] {nu:?};\n", m.fluid.mu, m.fluid.rho);
        files.push((format!("constant/{name}"), s));
    }
    for name in ["turbulenceProperties", "momentumTransport"] {
        let mut s = header("dictionary", "constant", name, None);
        s.push_str("simulationType  laminar;\n");
        files.push((format!("constant/{name}"), s));
    }
    files.push(("0/U".into(), velocity(mesh, setup, &pm, &used)));
    files.push(("0/p".into(), pressure(m, &used)));
    Ok(Case { files, patches, poly: pm })
}

/// `0/U`: no slip on fixed walls; on inlets and moving walls the speed Datum Flow itself holds,
/// face by face; free outflow at outlets.
pub fn velocity(mesh: &Mesh, setup: &Setup, pm: &PolyMesh, used: &[&Boundary]) -> String {
    let mut s = header("volVectorField", "0", "U", None);
    s.push_str("dimensions      [0 1 -1 0 0 0 0];\n\ninternalField   uniform (0 0 0);\n\nboundaryField\n{\n");
    let internal = pm.internal();
    for (b, p) in used.iter().zip(&pm.patches) {
        let _ = writeln!(s, "    {}\n    {{", p.name);
        let fixed = |s: &mut String| {
            let _ = write!(s, "        type            fixedValue;\n        value           nonuniform List<vector>\n{}\n(\n", p.n);
            for f in p.start..p.start + p.n {
                let (k, half) = pm.on_edge[f - internal];
                let e = &mesh.edges[k];
                let at = |c: usize| e.n.map(|nd| setup.vel[2 * nd as usize + c].unwrap_or(0.0));
                let _ = writeln!(s, "({:?} {:?} 0)", half_mean(at(0), half), half_mean(at(1), half));
            }
            s.push_str(")\n;\n");
        };
        match b.kind {
            BcKind::Wall { u: [0.0, 0.0] } => s.push_str("        type            noSlip;\n"),
            BcKind::Wall { .. } | BcKind::Inlet { .. } => fixed(&mut s),
            BcKind::Outlet { .. } => s.push_str("        type            zeroGradient;\n"),
            BcKind::Symmetry => s.push_str("        type            symmetry;\n"),
            BcKind::PressureInlet { .. } | BcKind::Periodic { .. } => {}
        }
        s.push_str("    }\n");
    }
    let _ = write!(s, "    {EMPTY}\n    {{\n        type            empty;\n    }}\n}}\n");
    s
}

/// `0/p`, kinematic (p / ρ): held at outlets, free elsewhere.
pub fn pressure(m: &Model, used: &[&Boundary]) -> String {
    let mut s = header("volScalarField", "0", "p", None);
    s.push_str("// Kinematic pressure: p / ρ (m²/s²).\ndimensions      [0 2 -2 0 0 0 0];\n\ninternalField   uniform 0;\n\nboundaryField\n{\n");
    for b in used {
        let _ = writeln!(s, "    {}\n    {{", patch_name(b));
        match b.kind {
            BcKind::Outlet { pressure } => { let _ = writeln!(s, "        type            fixedValue;\n        value           uniform {:?};", pressure / m.fluid.rho); }
            BcKind::Symmetry => s.push_str("        type            symmetry;\n"),
            _ => s.push_str("        type            zeroGradient;\n"),
        }
        s.push_str("    }\n");
    }
    let _ = write!(s, "    {EMPTY}\n    {{\n        type            empty;\n    }}\n}}\n");
    s
}

/// How often the answer is written: every 250 iterations or a little fewer, so that the last
/// iteration allowed is written too (OpenFOAM writes only on whole intervals).
pub fn write_interval(iterations: u32) -> u32 {
    if iterations <= 250 { return iterations.max(1); }
    (50..=250).rev().find(|d| iterations.is_multiple_of(*d)).unwrap_or(250)
}

/// `system/controlDict`: one iteration per "time step" of the steady solver, the answer written
/// every 250 iterations or so (so a stopped run still has one), only the latest kept. With
/// `walls`, the same with OpenFOAM's own force on each wall (its `forces` function object), for
/// running afterwards on the answer (`postProcess -dict system/controlDict.forces`): the solve
/// itself does not depend on function objects.
pub fn control(m: &Model, walls: &[String]) -> String {
    let mut s = header("dictionary", "system", "controlDict", None);
    let it = m.solver.openfoam.iterations;
    let _ = write!(s, "// \"{}\": steady laminar incompressible flow, SI units.\napplication     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {it};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   {};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  15;\nwriteCompression off;\ntimeFormat      general;\ntimePrecision   8;\nrunTimeModifiable false;\n", m.name.replace(['\n', '\r', '"', '*', '/'], " "), write_interval(it));
    if !walls.is_empty() {
        s.push_str("\nfunctions\n{\n");
        for w in walls {
            let _ = write!(s, "    forces_{w}\n    {{\n        type            forces;\n        libs            (\"libforces.so\");\n        writeControl    timeStep;\n        writeInterval   1;\n        patches         ({w});\n        rho             rhoInf;\n        rhoInf          {:?};\n        CofR            (0 0 0);\n    }}\n", m.fluid.rho);
        }
        s.push_str("}\n");
    }
    s
}

/// `system/fvSchemes`: steady, second order (linear-upwind convection, central diffusion).
pub fn schemes() -> String {
    let mut s = header("dictionary", "system", "fvSchemes", None);
    s.push_str("ddtSchemes\n{\n    default         steadyState;\n}\n\ngradSchemes\n{\n    default         Gauss linear;\n}\n\ndivSchemes\n{\n    default         Gauss linear;\n    div(phi,U)      bounded Gauss linearUpwind grad(U);\n}\n\nlaplacianSchemes\n{\n    default         Gauss linear corrected;\n}\n\ninterpolationSchemes\n{\n    default         linear;\n}\n\nsnGradSchemes\n{\n    default         corrected;\n}\n");
    s
}

/// `system/fvSolution`: SIMPLEC, converged when every initial residual is below the setting; in a
/// closed region the pressure is held at zero in the first cell.
pub fn solution(m: &Model, closed: bool) -> String {
    let r = m.solver.openfoam.residual;
    let mut s = header("dictionary", "system", "fvSolution", None);
    s.push_str("solvers\n{\n    p\n    {\n        solver          GAMG;\n        smoother        GaussSeidel;\n        tolerance       1e-14;\n        relTol          0.01;\n    }\n\n    \"(U|Ux|Uy|Uz)\"\n    {\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n        tolerance       1e-14;\n        relTol          0.05;\n    }\n}\n\n");
    let reference = if closed { "    pRefCell        0;\n    pRefValue       0;\n" } else { "" };
    // The steady controls under both names OpenFOAM's releases read.
    for name in ["SIMPLE", "PIMPLE"] {
        let _ = write!(s, "{name}\n{{\n    nNonOrthogonalCorrectors 0;\n    consistent      yes;\n{reference}    residualControl\n    {{\n        p               {r:?};\n        U               {r:?};\n    }}\n}}\n\n");
    }
    s.push_str("relaxationFactors\n{\n    equations\n    {\n        U               0.9;\n    }\n}\n");
    s
}
