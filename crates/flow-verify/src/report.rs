//! The verification report: every check as one row, with a verdict. The record shipped with a
//! release is `report.json` beside this crate (written by `cargo run --release -p flow-verify
//! --bin report`), built into the app and shown in Help › Verification.

use serde::{Deserialize, Serialize};

/// The tiers of the report, in order.
pub const TIERS: [&str; 5] = ["Exact solutions", "Order of accuracy", "Benchmarks", "Validation against experiment", "Regression"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    /// 1 exact solutions, 2 order of accuracy, 3 benchmarks, 4 validation, 5 regression.
    pub tier: u8,
    pub case: String,
    pub quantity: String,
    pub reference: f64,
    pub result: f64,
    /// |result − reference|, relative to the reference unless `absolute`.
    pub error: f64,
    pub tolerance: f64,
    /// The error and tolerance are absolute differences (orders of accuracy, values near zero).
    pub absolute: bool,
    pub pass: bool,
    /// Where the reference comes from: author and year, or "exact".
    pub source: String,
    /// How the reference value was confirmed: "exact", "original paper", or "secondary sources".
    pub confirmed: String,
    /// How the tolerance was set, and anything else worth saying.
    pub note: String,
    /// Mesh convergence, coarsest first: element size and value.
    pub steps: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub version: String,
    /// The day the cases were run (yyyy-mm-dd).
    pub date: String,
    pub checks: Vec<Check>,
    /// What this version does not verify, said plainly.
    pub not_verified: Vec<String>,
    /// Seconds the whole suite took, and on what.
    pub seconds: f64,
    pub machine: String,
}

impl Report {
    pub fn passed(&self) -> usize { self.checks.iter().filter(|c| c.pass).count() }
    pub fn failed(&self) -> usize { self.checks.len() - self.passed() }
}

/// The record shipped with this build, as JSON text.
pub fn bundled() -> &'static str {
    include_str!("../report.json")
}

/// The record shipped with this build.
pub fn shipped() -> Report {
    serde_json::from_str(bundled()).unwrap_or_default()
}

/// What no row of the report covers, said plainly. `step` is the computed reattachment lengths.
pub fn not_verified() -> Vec<String> {
    vec![
        "The cylinder benchmark's (2D-1) ten-digit drag, lift and pressure difference are Nabh's (1998, p. 74) as quoted by John & Matthies (2001, §5.1), read there; Nabh's thesis itself was not read. (Earlier reports said they came from the benchmark authors' results pages: corrected in 0.2.9; the numbers are unchanged.) The 1996 paper gives intervals; its definitions and intervals were checked against it, and Datum Flow is checked against both. John & Matthies' own lift, 0.010618937712, differs from Nabh's in the eighth digit.".into(),
        "The backward-facing step is compared with measurements below Re 400 only. Above that the authors found the experimental flow three-dimensional, which a 2D solver cannot reproduce; the paper states no uncertainty for its reattachment lengths.".into(),
        "Compressible flows: this version does not solve them. Turbulent flow (0.2.15) is solved with the Spalart–Allmaras model only, in steady plane flow of a fluid of constant viscosity, without heat. From 0.2.12 it solves steady flow in 3D (Taylor–Hood on 27-node bricks and 10-node tetrahedra) of a fluid of constant viscosity; heat, flow in time, solid parts and periodic boundaries in 3D are not solved, and the time-dependent 3D benchmarks (3D-2Z, 3D-3Z, the cavity's start-up profiles of Guermond & Minev 2012, Tables III–X) are not verified.".into(),
        "3D meshing (0.2.11): Gmsh's meshes are checked by a unit test only where Gmsh is installed (it is not in the release build), not by a report row. Imported meshes are checked as they are read (folded elements and overlaps refused) but no imported file is a row. Bricks are made only for one region of fluid that maps or sweeps (a block, submapped rectilinear shapes, a disc, a ring, a plate with a round hole, revolved sections clear of the axis); other regions get tetrahedra.".into(),
        "3D flow (0.2.12): the 3D-1Z cylinder is verified on a structured mesh family built for it in the verification code (an O-grid drawn towards the cylinder); on the example's own automatic mesh only the drag is compared, within a 10% band, because the automatic mesher has no local refinement in 3D. The 3D cavity is the 1 × 1 × 2 box of Guermond & Minev (2012, Table II), at Re 1000, on one coarse graded mesh (9 × 9 × 18 bricks), within a stated tenth of the lid speed, and with the table's u compared with its sign changed (the sign to be checked against the paper): the unit-cube tables of Albensoeder & Kuhlmann (2005) and Ku, Hirsh & Taylor (1987) were not obtained, and Albensoeder & Kuhlmann's values are used only as Guermond & Minev quote them. The inf–sup diagnostic is computed on unit cubes of 2 to 4 elements across only (dense eigenvalues), and only for velocity fixed on the whole boundary. Symmetry faces in 3D must be square to x, y or z; tetrahedra are checked by the exact solutions and the inf–sup diagnostic, not by a benchmark.".into(),
        "Time-dependent flow is checked on flows started from rest with exact histories, a decaying vortex, and vortex shedding behind a cylinder (Schäfer & Turek's case 2D-2: the Strouhal number and largest drag against the paper's intervals). Heating in time is checked on conduction from a wall heated at once (exact) and on a closed box warming with natural convection (the heat stored against the heat that came in). Not checked against a published case: the ramp (its effect is tested, not its accuracy).".into(),
        "Case 2D-2: the paper's interval for the largest lift coefficient (0.99 to 1.01) lies above the benchmark group's own later values (about 0.986); the lift is compared with their 2014 data instead. All 2D-2 and 2D-3 reference values were keyed in from a research summary of the sources (2026-12-26), not yet checked against the originals here.".into(),
        "Symmetry and slip edges, heat-flux boundaries, moving walls other than a lid, and the light-oil and US-unit paths have unit tests but no benchmark row.".into(),
        "Streamline stabilisation (SUPG) is checked on a convected temperature with an exact answer and on exact flows (Poiseuille, Kovasznay). Not checked separately: its use with fluids whose viscosity varies (the strong residual then takes the local viscosity times the Laplacian), on curved elements (the Laplacian from the corners), and in time.".into(),
        "Heat through solid parts (0.2.6) is checked on layers of solid and still fluid (exact), a cavity with a conducting wall (Kaminski & Prakash 1986) and a counterflow exchanger with a low-conductivity wall (Quintero & Vera 2017, κ_w = 2). Not counted: the same exchanger with a highly conducting wall (κ_w = 50), where Datum Flow gives 0.5931 against 0.5853 (ξ_L = 1/2) and 0.9329 against 0.9307 (ξ_L = 2), unchanged by a finer mesh or a higher Péclet number. The table row (insulated wall ends, Δ_w = 10⁻²) and every definition were confirmed in the original by the user's research (2026-12-28), so it is not a mix-up of rows; curiously, Datum Flow's values lie within 0.3 % of the paper's thinner-wall row (Δ_w = 10⁻³: 0.5915, 0.9327). The cause is not known yet. Solids are not checked in time, nor in round models.".into(),
        "SU2 as an outside solver (0.2.13): its case writer, the reading of its files and the mapping of its answer onto Datum Flow's mesh are unit-tested (with a stand-in program where SU2 is absent); the comparison of its answers with Datum Flow's (the cylinder 2D-1 and the cavity at Re 1000, on the same mesh) runs only where SU2 is installed, which the release build is not, and its bands are judgements set after one comparison. Only steady 2D laminar flow without heat is given to SU2; it was tested with SU2 8.3.0 on Linux only.".into(),
        "OpenFOAM as an outside solver (0.2.14): its case writer (the polyMesh and the dictionaries), the reading of its log and fields, and the fit of its cell values at Datum Flow's nodes are unit-tested (with a stand-in install where OpenFOAM is absent); the comparison of its answers with Datum Flow's (the cylinder 2D-1 and the cavity at Re 1000, on the same mesh) runs only where OpenFOAM is installed, which the release build is not, and its bands are judgements set after one comparison. Only steady 2D laminar flow without heat is given to OpenFOAM; it was tested with OpenFOAM v1912 (Ubuntu's package) on Linux only, whose forces function object fails at start-up, so OpenFOAM's own wall forces were not compared. Releases with foamRun, and OpenFOAM through WSL on Windows, are untested. The cylinder's lift is not compared: OpenFOAM's cells on the example's mesh give 0.027 against 0.0106.".into(),
        "The Reynolds and Rayleigh limits of the turbulence warning are rules of thumb, not verified transition points.".into(),
        "The Spalart–Allmaras model (0.2.15) is verified on fully developed turbulent channel flow (Dean's friction law, Reichardt's law of the wall, the model's own inner-layer ν̃ = κ u_τ y) and the wall distance against exact distances. Dean (1978), Reichardt (1951) and Spalart & Allmaras (1994) were keyed in from the formulas as they are widely quoted, not read in the originals here (secondary sources). Not verified: the zero-pressure-gradient flat plate (explored, not counted: on the grids tried its drag came within 0.1% of White's 2006 correlation, but its local friction oscillated along the plate), separated flows (the backward-facing step of Driver & Seegmiller 1985), the model's transition behaviour (it is meant for fully turbulent flow), and the published SA results of the NASA Turbulence Modeling Resource (its pages could not be reached from this session). The channel's bands are judgements.".into(),
        "The iterative linear solver (0.2.9) is checked by giving the direct solver's answers on the cavity at Re 100, the heated cavity at Ra 10⁴ and the cylinder benchmark 2D-1, and by its iterations on the cavity at Re 100 and 400 as the mesh is halved. Not checked: Reynolds numbers above 400 (at Re 1000 its Newton systems did not converge in 2000 iterations and the direct solver solved them), round models, solid parts, streamline stabilisation and time-dependent flow beyond unit tests. From 0.2.10 the cylinder benchmark 2D-1 is solved on a mesh of about a million unknowns with it; no model that large is compared with the direct solver, whose factors would not fit in memory. There the drag is within 3 × 10⁻⁷ of the reference, but the lift stays 3 × 10⁻⁵ above it at 0.67 and at 0.97 million unknowns, not falling with the mesh; why is not known. Its iteration counts are not compared with published ones (those are for other elements and settings).".into(),
        "Work on several threads (0.2.10): the assembly is checked to give the serial residual and Jacobian to the last bit, and the iterative solve the same answer on 1, 2 and 4 threads. The direct solver's own parallel work gives the same answer only to round-off (checked to 10⁻¹² on the cavity). The times on 1, 2 and 4 threads are recorded, not judged: they depend on the computer.".into(),
    ]
}

/// Compare with the record of the release before: every value that moved gets a row, and one row
/// counts the values that did not.
pub fn regress(prev: &Report, checks: &[Check]) -> Vec<Check> {
    let mut rows = vec![];
    let (mut same, mut compared) = (0usize, 0usize);
    for c in checks.iter().filter(|c| c.tier < 5) {
        let Some(p) = prev.checks.iter().find(|p| p.tier == c.tier && p.case == c.case && p.quantity == c.quantity) else { continue };
        compared += 1;
        let scale = p.result.abs().max(c.reference.abs()).max(c.tolerance);
        if (c.result - p.result).abs() <= 1e-6 * scale {
            same += 1;
            continue;
        }
        rows.push(Check {
            tier: 5, case: format!("Changed since {}", prev.version), quantity: format!("{}: {}", c.case, c.quantity), reference: p.result, result: c.result,
            error: (c.result - p.result).abs() / p.result.abs().max(1e-300), tolerance: c.tolerance, absolute: false, pass: c.pass, source: format!("Datum Flow {}", prev.version), confirmed: "exact".into(),
            note: "The value differs from the last release's. It passes if the new value is still within its own tolerance.".into(), steps: vec![],
        });
    }
    rows.insert(0, Check {
        tier: 5, case: format!("Compared with {}", prev.version), quantity: "Values unchanged since the last release, of those compared".into(), reference: compared as f64, result: same as f64,
        error: (compared - same) as f64, tolerance: compared as f64, absolute: true, pass: true, source: format!("Datum Flow {}", prev.version), confirmed: "exact".into(),
        note: "Each value that changed is listed below with its old and new value.".into(), steps: vec![],
    });
    rows
}

fn n(v: f64) -> String {
    flow_core::units::num(v, 7)
}
fn e(v: f64) -> String {
    if v == 0.0 { "0".into() } else { format!("{v:.1e}") }
}

/// The record as a Markdown document (docs/VERIFICATION.md).
pub fn markdown(r: &Report) -> String {
    let mut o = String::new();
    o.push_str("# Datum Flow: verification report\n\n");
    o.push_str(&format!("Version **{}**, run on {} ({}; {:.0} s). **{} of {} checks pass**{}.\n\n", r.version, r.date, r.machine, r.seconds, r.passed(), r.checks.len(), if r.failed() == 0 { String::new() } else { format!(", {} FAIL", r.failed()) }));
    o.push_str("Every release of Datum Flow solves the problems below, whose answers are known, and compares. Any FAIL blocks the release. The same record is in the app under Help › Verification, and the cases are the test suite of `crates/flow-verify` (`cargo test -p flow-verify --release -- --include-ignored`).\n\n");
    o.push_str("## How to read it\n\n");
    o.push_str("- **Exact solutions** must be reproduced to round-off (1e-8): they lie in the space of the elements.\n");
    o.push_str("- **Order of accuracy:** the error must fall at the method's formal rate as the mesh is halved (3 for velocity and temperature, 2 for pressure, within ±0.1), by the method of manufactured solutions (Salari & Knupp 2000) and on Kovasznay's exact solution (1948).\n");
    o.push_str("- **Benchmarks** are published high-accuracy results. Each quantity is computed on three meshes (refinement ratio 1.5); the error of the finest must be within twice its Grid Convergence Index (Celik et al. 2008: safety factor 1.25 on the observed order), or within the reference's own stated accuracy where that is wider. Where the three values do not converge steadily the order cannot be established, and the band is three times the largest change between meshes instead.\n");
    o.push_str("- **In time** (from 0.2.0): flows started from rest are compared with their exact series solutions while still changing; the order of accuracy in time must be 2 (BDF2) within ±0.1, with fixed steps.\n");
    o.push_str("- **Error** is relative to the reference, except where marked *abs* (orders of accuracy and values whose reference is zero).\n");
    o.push_str("- **Validation** compares with laboratory measurements, labelled as such: the backward-facing step of Armaly et al. (1983), within a stated band, since the paper gives no uncertainty.\n");
    o.push_str("- **Reference** says how each published number was confirmed: \"original paper\" (the source names its table or figure) or \"secondary sources\" (not yet read from the original paper).\n\n");
    for (i, name) in TIERS.iter().enumerate() {
        let rows: Vec<&Check> = r.checks.iter().filter(|c| c.tier as usize == i + 1).collect();
        if rows.is_empty() {
            continue;
        }
        o.push_str(&format!("## {}. {}\n\n| Case | Quantity | Reference | Datum Flow | Error | Tolerance | | Source |\n| --- | --- | ---: | ---: | ---: | ---: | --- | --- |\n", i + 1, name));
        for c in &rows {
            let abs = if c.absolute { " abs" } else { "" };
            let conf = if c.confirmed == "exact" || c.confirmed.is_empty() { String::new() } else { format!(" *({})*", c.confirmed) };
            o.push_str(&format!("| {} | {} | {} | {} | {}{abs} | {}{abs} | **{}** | {}{conf} |\n", c.case, c.quantity, flow_core::units::num(c.reference, 12), n(c.result), e(c.error), e(c.tolerance), if c.pass { "PASS" } else { "FAIL" }, c.source));
        }
        o.push('\n');
        let notes: Vec<&&Check> = rows.iter().filter(|c| !c.note.is_empty() || !c.steps.is_empty()).collect();
        if !notes.is_empty() {
            o.push_str("Notes:\n\n");
            for c in notes {
                let steps = if c.steps.is_empty() { String::new() } else { format!(" Meshes, coarse to fine (element size → value): {}.", c.steps.iter().map(|s| format!("{} → {}", flow_core::units::num(s[0], 3), n(s[1]))).collect::<Vec<_>>().join("; ")) };
                o.push_str(&format!("- **{}: {}.** {}{}\n", c.case, c.quantity, c.note, steps));
            }
            o.push('\n');
        }
    }
    o.push_str("## Not verified\n\n");
    for line in &r.not_verified {
        o.push_str(&format!("- {line}\n"));
    }
    o.push_str("\n## Sources\n\n");
    o.push_str("- M. Schäfer, S. Turek, F. Durst, E. Krause, R. Rannacher (1996), \"Benchmark computations of laminar flow around a cylinder\", in *Flow Simulation with High-Performance Computers II*, Notes on Numerical Fluid Mechanics, Vieweg, 547–566. Reference values for case 2D-1 from the benchmark's results pages (TU Dortmund).\n");
    o.push_str("- V. John, G. Matthies (2001), \"Higher-order finite element discretizations in a benchmark problem for incompressible flows\", *International Journal for Numerical Methods in Fluids* 37(8), 885–903 (quoting G. Nabh (1998), PhD thesis, Heidelberg, Preprint 42/98, p. 74).\n");
    o.push_str("- O. Botella, R. Peyret (1998), \"Benchmark spectral results on the lid-driven cavity flow\", *Computers & Fluids* 27(4), 421–433.\n");
    o.push_str("- G. de Vahl Davis (1983), \"Natural convection of air in a square cavity: a bench mark numerical solution\", *International Journal for Numerical Methods in Fluids* 3, 249–264.\n");
    o.push_str("- B. F. Armaly, F. Durst, J. C. F. Pereira, B. Schönung (1983), \"Experimental and theoretical investigation of backward-facing step flow\", *Journal of Fluid Mechanics* 127, 473–496.\n");
    o.push_str("- L. I. G. Kovasznay (1948), \"Laminar flow behind a two-dimensional grid\", *Mathematical Proceedings of the Cambridge Philosophical Society* 44(1), 58–62.\n");
    o.push_str("- K. Salari, P. Knupp (2000), *Code Verification by the Method of Manufactured Solutions*, Sandia National Laboratories report SAND2000-1444.\n");
    o.push_str("- P. R. Spalart, S. R. Allmaras (1992), \"A one-equation turbulence model for aerodynamic flows\", AIAA paper 92-0439; and (1994) *La Recherche Aérospatiale* 1, 5–21. The model, in the form without the trip term.\n");
    o.push_str("- S. R. Allmaras, F. T. Johnson, P. R. Spalart (2012), \"Modifications and clarifications for the implementation of the Spalart-Allmaras turbulence model\", ICCFD7-1902. The negative-ν̃ branch and the modified vorticity.\n");
    o.push_str("- R. B. Dean (1978), \"Reynolds number dependence of skin friction and other bulk flow variables in two-dimensional rectangular duct flow\", *Journal of Fluids Engineering* 100, 215–223. c_f = 0.073 Re_m^(−1/4) (secondary sources).\n");
    o.push_str("- H. Reichardt (1951), \"Vollständige Darstellung der turbulenten Geschwindigkeitsverteilung in glatten Leitungen\", *ZAMM* 31, 208–219. The law of the wall used with κ = 0.41 (secondary sources).\n");
    o.push_str("- F. M. White (2006), *Viscous Fluid Flow*, 3rd ed., McGraw-Hill. The turbulent flat plate's friction correlations c_f = 0.455/ln²(0.06 Re_x) and C_D = 0.523/ln²(0.06 Re_L) (secondary sources: keyed in as quoted, the book not read here).\n");
    o.push_str("- I. B. Celik, U. Ghia, P. J. Roache, C. J. Freitas, H. Coleman, P. E. Raad (2008), \"Procedure for estimation and reporting of uncertainty due to discretization in CFD applications\", *Journal of Fluids Engineering* 130(7), 078001.\n");
    o
}
