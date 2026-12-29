//! An SU2 case written from a model and its mesh: the mesh in SU2's own text format (`.su2`), the
//! configuration (`case.cfg`) and the inlets' speeds node by node (`inlet.dat`).
//!
//! Datum Flow's six-node triangles are written as four straight three-node triangles each, through
//! their corner and midside nodes, so SU2's points are Datum Flow's nodes, numbered the same: its
//! answer comes back node for node, with nothing interpolated. Every boundary is one SU2 marker.
//! Inlets take the speed Datum Flow itself would hold at each node (any profile, formula, table or
//! flow rate), through SU2's inlet profile file.

use flow_core::model::*;
use flow_core::numbers::numbers;
use flow_mesh::{Issue, Mesh};
use flow_solve::Setup;
use std::fmt::Write;

/// The files of a case, and the marker each boundary became.
#[derive(Clone, Debug, Default)]
pub struct Case {
    /// File name and text, in the order they are written.
    pub files: Vec<(String, String)>,
    /// Boundary id and its marker's name.
    pub markers: Vec<(u32, String)>,
}

impl Case {
    pub fn file(&self, name: &str) -> Option<&str> {
        self.files.iter().find(|f| f.0 == name).map(|f| f.1.as_str())
    }
    pub fn marker(&self, boundary: u32) -> Option<&str> {
        self.markers.iter().find(|m| m.0 == boundary).map(|m| m.1.as_str())
    }
}

/// A boundary's marker name: SU2 reads names up to a space, comma or bracket, so only letters,
/// digits, `_` and `-` are kept, after the boundary's id (which keeps them apart).
pub fn marker_name(b: &Boundary) -> String {
    let clean: String = b.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(32).collect();
    let clean = clean.trim_matches('_');
    if clean.is_empty() { format!("b{}", b.id) } else { format!("b{}_{clean}", b.id) }
}

fn issue(level: &'static str, text: impl Into<String>, fix: &str, boundary: u32) -> Issue {
    Issue { level, text: text.into(), fix: fix.into(), boundary }
}

/// What SU2 cannot be given from this model, said before solving: every Datum Flow condition
/// either maps onto SU2's incompressible laminar solver or is refused here with the reason.
pub fn check(m: &Model) -> Vec<Issue> {
    let mut out = vec![];
    let own = "or choose Datum Flow's own solver (Solve › Solver).";
    let no = |what: &str, why: &str, fix: &str| issue("error", format!("SU2 cannot be given this model: {what}. {why}"), fix, 0);
    if m.three.is_some() {
        out.push(no("it is 3D", "In this release SU2 is run on 2D models only.", &format!("Choose Geometry › 2D Only, {own}")));
    }
    if m.solver.time.on {
        out.push(no("it is solved in time", "In this release SU2 is run for steady flow only.", &format!("Turn time off (Solve › In Time), {own}")));
    }
    if m.physics.axisymmetric {
        out.push(no("it is axisymmetric", "Round bodies are not written for SU2 in this release.", &format!("Turn axisymmetric off in Physics, {own}")));
    }
    if m.physics.heat {
        out.push(no("heat is on", "Heat and buoyancy are not written for SU2 in this release.", &format!("Turn heat off in Physics, {own}")));
    }
    if !m.fluid.viscosity.is_newtonian() || m.fluid.mu_follows_t {
        out.push(no("its viscosity changes with the shear rate or the temperature", "SU2 is given a fluid of constant viscosity.", &format!("Use a Newtonian fluid of constant viscosity (Physics › Fluid), {own}")));
    }
    if m.shapes.iter().any(|s| s.solid.is_some()) {
        out.push(no("it has solid parts", "Heat through solids needs SU2's multi-zone set-up, which is not written.", &format!("Make the solid parts holes or fluid, {own}")));
    }
    for b in m.boundaries.iter().filter(|b| !b.edges.is_empty()) {
        match &b.kind {
            BcKind::Periodic { .. } => out.push(issue("error", format!("SU2 cannot be given \"{}\": periodic boundaries are not written for SU2 in this release.", b.name), &format!("Use an inlet and an outlet instead, {own}"), b.id)),
            BcKind::PressureInlet { .. } => out.push(issue("error", format!("SU2 cannot be given \"{}\": SU2's pressure inlet holds the total pressure, Datum Flow's the pressure itself, so they are not the same condition.", b.name), &format!("Give it a speed or a flow rate (an inlet), {own}"), b.id)),
            _ => {}
        }
    }
    if m.solver.supg {
        out.push(issue("warning", "Streamline stabilisation is Datum Flow's own: SU2 uses its own upwind scheme, so the setting is not used.", "Leave it: SU2 solves without it.", 0));
    }
    out
}

/// The SU2 case for a model on its mesh. `setup` is Datum Flow's own problem on that mesh
/// (`Setup::from_model`): its fixed speeds are what the inlet file holds.
pub fn case(m: &Model, mesh: &Mesh, setup: &Setup) -> Result<Case, String> {
    if let Some(e) = check(m).into_iter().find(|i| i.level == "error") {
        return Err(format!("{} {}", e.text, e.fix));
    }
    if mesh.tris.is_empty() {
        return Err("There is no mesh to write: mesh the model first.".into());
    }
    let markers: Vec<(u32, String)> = m.boundaries.iter().filter(|b| mesh.edges.iter().any(|e| e.boundary == b.id)).map(|b| (b.id, marker_name(b))).collect();
    if let Some(e) = mesh.edges.iter().find(|e| !markers.iter().any(|k| k.0 == e.boundary)) {
        return Err(format!("Edge {} of shape {} has no boundary: give it one (Physics) before writing the SU2 case.", e.edge + 1, e.shape));
    }
    let mut files = vec![("mesh.su2".to_string(), mesh_file(mesh, &markers))];
    let inlets: Vec<&Boundary> = markers.iter().filter_map(|k| m.boundary(k.0)).filter(|b| matches!(b.kind, BcKind::Inlet { .. })).collect();
    files.push(("case.cfg".to_string(), config(m, &markers, !inlets.is_empty())));
    if !inlets.is_empty() {
        files.push(("inlet.dat".to_string(), inlet_file(m, mesh, setup, &inlets)));
    }
    Ok(Case { files, markers })
}

/// The mesh in SU2's native format: each six-node triangle as four straight triangles (VTK type
/// 5), each boundary edge as two lines (type 3), points numbered as Datum Flow's nodes.
pub fn mesh_file(mesh: &Mesh, markers: &[(u32, String)]) -> String {
    let mut s = String::with_capacity(64 * mesh.nodes.len() + 48 * mesh.tris.len());
    let _ = writeln!(s, "% Written by Datum Flow {}: each six-node triangle as four straight triangles; points are Datum Flow's nodes.", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(s, "NDIME= 2\nNELEM= {}", 4 * mesh.tris.len());
    let mut k = 0usize;
    for t in &mesh.tris {
        // Corners 0, 1, 2 anticlockwise; midside nodes 3 (0–1), 4 (1–2), 5 (2–0).
        for [a, b, c] in [[t[0], t[3], t[5]], [t[3], t[1], t[4]], [t[5], t[4], t[2]], [t[3], t[4], t[5]]] {
            let _ = writeln!(s, "5 {a} {b} {c} {k}");
            k += 1;
        }
    }
    let _ = writeln!(s, "NPOIN= {}", mesh.nodes.len());
    for (i, p) in mesh.nodes.iter().enumerate() {
        let _ = writeln!(s, "{:?} {:?} {i}", p[0], p[1]);
    }
    let _ = writeln!(s, "NMARK= {}", markers.len());
    for (id, name) in markers {
        let edges: Vec<&flow_mesh::BEdge> = mesh.edges.iter().filter(|e| e.boundary == *id).collect();
        let _ = writeln!(s, "MARKER_TAG= {name}\nMARKER_ELEMS= {}", 2 * edges.len());
        for e in edges {
            let _ = writeln!(s, "3 {} {}\n3 {} {}", e.n[0], e.n[1], e.n[1], e.n[2]);
        }
    }
    s
}

/// The speed at every node of each inlet, from Datum Flow's own fixed values: SU2's inlet profile
/// file (x, y, temperature, speed, direction).
pub fn inlet_file(m: &Model, mesh: &Mesh, setup: &Setup, inlets: &[&Boundary]) -> String {
    let mut s = format!("NMARK= {}\n", inlets.len());
    for b in inlets {
        let mut nodes: Vec<u32> = mesh.edges.iter().filter(|e| e.boundary == b.id).flat_map(|e| e.n).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let _ = write!(s, "MARKER_TAG= {}\nNROW={}\nNCOL=6\n# COORD-X COORD-Y TEMPERATURE VELOCITY NORMAL-X NORMAL-Y\n", marker_name(b), nodes.len());
        for n in nodes {
            let p = mesh.nodes[n as usize];
            let u = [setup.vel[2 * n as usize].unwrap_or(0.0), setup.vel[2 * n as usize + 1].unwrap_or(0.0)];
            let speed = u[0].hypot(u[1]);
            // A node at rest (where the inlet meets a wall) still needs a direction.
            let d = if speed > 0.0 { [u[0] / speed, u[1] / speed] } else { [1.0, 0.0] };
            let _ = writeln!(s, "{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}", p[0], p[1], m.physics.t_ref, speed, d[0], d[1]);
        }
    }
    s
}

fn list(items: &[String]) -> String {
    format!("( {} )", items.join(", "))
}

/// The configuration: SU2's incompressible laminar solver, the fluid in SI units, one marker per
/// boundary, residuals relative to their largest, the answer written as CSV.
pub fn config(m: &Model, markers: &[(u32, String)], inlet_file: bool) -> String {
    let su = &m.solver.su2;
    let f = &m.fluid;
    let speed = numbers(m).speed;
    let init = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
    let mut walls = vec![];
    let (mut moving, mut rates) = (vec![], vec![]);
    let (mut sym, mut inlets, mut outlets) = (vec![], vec![], vec![]);
    for (id, name) in markers {
        let Some(b) = m.boundary(*id) else { continue };
        match &b.kind {
            BcKind::Wall { u } => {
                walls.push(name.clone());
                if u[0] != 0.0 || u[1] != 0.0 {
                    moving.push(name.clone());
                    rates.push(format!("{:?} {:?} 0.0", u[0], u[1]));
                }
            }
            BcKind::Symmetry => sym.push(name.clone()),
            BcKind::Inlet { speed, .. } => inlets.push(format!("{name}, {:?}, {:?}, 1.0, 0.0, 0.0", m.physics.t_ref, speed.abs())),
            BcKind::Outlet { pressure } => outlets.push(format!("{name}, {pressure:?}")),
            BcKind::PressureInlet { .. } | BcKind::Periodic { .. } => {}
        }
    }
    let mut s = String::new();
    let _ = writeln!(s, "% Written by Datum Flow {} for SU2: \"{}\"", env!("CARGO_PKG_VERSION"), m.name.replace(['\n', '\r'], " "));
    let _ = writeln!(s, "% Steady laminar incompressible flow, SI units. The mesh's points are Datum Flow's nodes.");
    s += "SOLVER= INC_NAVIER_STOKES\nKIND_TURB_MODEL= NONE\nMATH_PROBLEM= DIRECT\nRESTART_SOL= NO\n";
    s += "INC_NONDIM= DIMENSIONAL\nFLUID_MODEL= CONSTANT_DENSITY\nINC_ENERGY_EQUATION= NO\nVISCOSITY_MODEL= CONSTANT_VISCOSITY\n";
    let _ = writeln!(s, "INC_DENSITY_INIT= {:?}\nMU_CONSTANT= {:?}\nINC_VELOCITY_INIT= ( {init:?}, 0.0, 0.0 )", f.rho, f.mu);
    s += "REF_ORIGIN_MOMENT_X= 0.0\nREF_ORIGIN_MOMENT_Y= 0.0\nREF_ORIGIN_MOMENT_Z= 0.0\nREF_LENGTH= 1.0\nREF_AREA= 1.0\n";
    if !walls.is_empty() {
        let _ = writeln!(s, "MARKER_HEATFLUX= {}", list(&walls.iter().map(|w| format!("{w}, 0.0")).collect::<Vec<_>>()));
        let _ = writeln!(s, "MARKER_PLOTTING= {}\nMARKER_MONITORING= {}", list(&walls), list(&walls));
    }
    if !moving.is_empty() {
        let _ = writeln!(s, "SURFACE_MOVEMENT= {}\nMARKER_MOVING= {}\nSURFACE_TRANSLATION_RATE= {}", list(&vec!["MOVING_WALL".to_string(); moving.len()]), list(&moving), rates.join(" "));
    }
    if !sym.is_empty() {
        let _ = writeln!(s, "MARKER_SYM= {}", list(&sym));
    }
    if !inlets.is_empty() {
        let _ = writeln!(s, "INC_INLET_TYPE= {}\nMARKER_INLET= {}", vec!["VELOCITY_INLET"; inlets.len()].join(", "), list(&inlets));
        if inlet_file {
            s += "SPECIFIED_INLET_PROFILE= YES\nINLET_FILENAME= inlet.dat\n";
        }
    }
    if !outlets.is_empty() {
        let _ = writeln!(s, "INC_OUTLET_TYPE= {}\nMARKER_OUTLET= {}", vec!["PRESSURE_OUTLET"; outlets.len()].join(", "), list(&outlets));
    }
    s += "NUM_METHOD_GRAD= WEIGHTED_LEAST_SQUARES\nCONV_NUM_METHOD_FLOW= FDS\nMUSCL_FLOW= YES\nSLOPE_LIMITER_FLOW= NONE\nTIME_DISCRE_FLOW= EULER_IMPLICIT\n";
    let _ = writeln!(s, "CFL_NUMBER= {:?}\nCFL_ADAPT= NO\nITER= {}", su.cfl, su.iterations);
    s += "LINEAR_SOLVER= FGMRES\nLINEAR_SOLVER_PREC= ILU\nLINEAR_SOLVER_ERROR= 1E-6\nLINEAR_SOLVER_ITER= 20\n";
    let _ = writeln!(s, "CONV_FIELD= REL_RMS_PRESSURE, REL_RMS_VELOCITY-X, REL_RMS_VELOCITY-Y\nCONV_RESIDUAL_MINVAL= {:?}\nCONV_STARTITER= 10", -su.orders);
    s += "MESH_FILENAME= mesh.su2\nMESH_FORMAT= SU2\n";
    s += "SCREEN_OUTPUT= ( INNER_ITER, REL_RMS_PRESSURE, REL_RMS_VELOCITY-X, REL_RMS_VELOCITY-Y )\nSCREEN_WRT_FREQ_INNER= 1\n";
    s += if walls.is_empty() { "HISTORY_OUTPUT= ( ITER, RMS_RES, REL_RMS_RES )\n" } else { "HISTORY_OUTPUT= ( ITER, RMS_RES, REL_RMS_RES, AERO_COEFF, AERO_COEFF_SURF )\n" };
    // The answer is written every 250 iterations too, so a run that is stopped still has one.
    s += "OUTPUT_FILES= ( RESTART_ASCII )\nOUTPUT_WRT_FREQ= 250\nTABULAR_FORMAT= CSV\nCONV_FILENAME= history\nRESTART_FILENAME= restart_flow\n";
    s
}
