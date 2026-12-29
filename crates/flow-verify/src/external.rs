//! Datum Flow against SU2 (0.2.13) and OpenFOAM (0.2.14): the same case, on the same mesh, solved
//! by Datum Flow and by the other program run as a separate process (SU2's answer read back node
//! for node; OpenFOAM's, one value per cell, fitted at the nodes). These rows run only where the
//! program is installed (`DATUM_SU2`, `DATUM_OPENFOAM` or the PATH); elsewhere they are left out
//! and the report says so, under Not verified: a skipped comparison is never counted as a pass.
//! The release build has neither.
//!
//! The two methods differ (quadratic finite elements against a second-order finite-volume scheme
//! on the same points), so the bands are judgements, set after the first comparison and stated
//! in each row; they say the two agree as far as SU2's accuracy on that mesh allows.

use crate::cases::{row, SECONDARY};
use crate::report::Check;
use crate::run::{solve_model, Run};
use flow_core::examples;
use flow_external::{openfoam, su2};
use flow_post::values::sample;
use flow_post::{Locator, Values};
use flow_solve::{Setup, SparseLu};

/// SU2's answer on a run's own mesh, and the values worked out from it.
struct Su2Run {
    answer: su2::Answer,
}

fn by_su2(r: &Run, prog: &su2::Program) -> Result<Su2Run, String> {
    let setup = Setup::from_model(&r.m, &r.mesh)?;
    let answer = su2::solve(&r.m, &r.mesh, &setup, prog, None, &mut |_| true)?;
    if !answer.solved.converged {
        return Err(answer.solved.message);
    }
    Ok(Su2Run { answer })
}

impl Su2Run {
    fn values<'a>(&'a self, r: &'a Run) -> Values<'a> {
        let s = &self.answer.solved;
        Values::new(&r.m, &r.mesh, &s.state, &s.residual, s.dofs)
    }
}

/// The comparison rows, or why they were not run (SU2 not installed, or it failed).
/// The end of the case name of every row made here: these rows come from SU2 where it is installed,
/// not from `cases::full`, so the suite's own count leaves them out.
pub const SU2_CASE: &str = ": SU2 on the same mesh";

pub fn su2() -> Result<Vec<Check>, String> {
    let prog = su2::locate("").map_err(|e| format!("Datum Flow against SU2 (0.2.13): skipped, not counted — SU2 was not installed on the computer that made this report ({}). Where SU2 is installed, `cargo test -p flow-verify --release -- --include-ignored su2` and the report compare the cylinder benchmark 2D-1 and the cavity at Re 1000 on the same mesh.", e.split('.').next().unwrap_or("not found")))?;
    let mut rows = cylinder(&prog)?;
    rows.extend(cavity(&prog)?);
    Ok(rows)
}

fn cylinder(prog: &su2::Program) -> Result<Vec<Check>, String> {
    let case = &format!("Cylinder in a channel, Re 20{SU2_CASE}");
    let own = solve_model(&examples::cylinder())?;
    let theirs = by_su2(&own, prog)?;
    let (a, b) = (own.values(), theirs.values(&own));
    let src = format!("Datum Flow {}, the same mesh (the example's)", env!("CARGO_PKG_VERSION"));
    let v = format!("SU2 {}", prog.version);
    let coef = |f: f64| f * 500.0;
    let dp = |st: &flow_solve::State| { let l = Locator::new(&own.mesh); sample(&own.mesh, st, &l, [0.15, 0.2]).pressure - sample(&own.mesh, st, &l, [0.25, 0.2]).pressure };
    let own_force = theirs.answer.forces.iter().find(|f| f.0 == 6).map(|f| f.1).ok_or("SU2's history gave no force on the cylinder.")?;
    let (net, inflow) = b.balance();
    let lift_own = coef(-own_force[0] * b.flow_dir()[1] + own_force[1] * b.flow_dir()[0]);
    Ok(vec![
        row(3, case, "Drag coefficient (SU2's answer)", coef(a.drag_lift(6)[0]), coef(b.drag_lift(6)[0]), 0.01, false, &src, "", &format!("{v}, its velocities and pressures on Datum Flow's nodes; the force worked out from them by Datum Flow's equations, as for its own answers. Band 1%, a judgement: the first comparison differed by 0.02%.")),
        row(3, case, "Drag coefficient (SU2's own surface force)", coef(a.drag_lift(6)[0]), coef(own_force[0]), 0.02, false, &src, "", &format!("{v}'s own force on the cylinder, from its history file (coefficient × its reference force). Band 2%, a judgement: the first comparison differed by 0.7%.")),
        row(3, case, "Drag coefficient (SU2's answer) against the benchmark", 5.57953523384, coef(b.drag_lift(6)[0]), 0.01, false, "Nabh (1998), p. 74, as quoted by John & Matthies (2001), §5.1", SECONDARY, &format!("{v} on the example's mesh. Band 1%, a judgement.")),
        row(3, case, "Lift coefficient (SU2's answer)", coef(a.drag_lift(6)[1]), coef(b.drag_lift(6)[1]), 0.05, false, &src, "", &format!("{v}. Band 5%, a judgement: the first comparison differed by 2%. Not counted: SU2's own surface lift, {lift_own:.5}, about 30% below both (the lift is a small difference of large pressure forces).")),
        row(3, case, "Pressure difference, front to back of the cylinder (SU2's answer, Pa)", dp(&own.solved.state), dp(&theirs.answer.solved.state), 0.01, false, &src, "", &format!("{v}. Band 1%, a judgement: the first comparison differed by 0.2%.")),
        row(3, case, "Net flow through all boundaries, over the flow in (SU2's answer)", 0.0, (net / inflow).abs(), 1e-3, true, "exact (mass is conserved)", "exact", &format!("{v} conserves mass on its own cells round each point; integrated over Datum Flow's quadratic edges its answer leaves this much. Band 10⁻³, a judgement: the first comparison left 2 × 10⁻⁴.")),
    ])
}

fn cavity(prog: &su2::Program) -> Result<Vec<Check>, String> {
    let case = &format!("Lid-driven cavity, Re 1000{SU2_CASE}");
    let own = solve_model(&examples::cavity(1000.0))?;
    let theirs = by_su2(&own, prog)?;
    let v = format!("SU2 {}", prog.version);
    let src = format!("Datum Flow {}, the same mesh (the example's)", env!("CARGO_PKG_VERSION"));
    let psi = |st: &flow_solve::State| -> Result<f64, String> { Ok(flow_post::fields::extremum(&own.mesh, &flow_post::stream_function(&own.mesh, st, &mut SparseLu::default())?, true).0) };
    let l = Locator::new(&own.mesh);
    let at = |st: &flow_solve::State, x: f64, y: f64, c: usize| { let s = sample(&own.mesh, st, &l, [x, y]); [s.u, s.v][c] };
    let (a, b) = (&own.solved.state, &theirs.answer.solved.state);
    let mut rows = vec![row(3, case, "Stream function at the centre of the main eddy (SU2's answer)", psi(a)?, psi(b)?, 0.1, false, &src, "", &format!("{v}. Band 10%, a judgement: SU2's second-order finite volumes on these points are weaker in the eddy than the quadratic elements (the first comparison: 6.1% weaker; 4.5% on a mesh twice as fine). Botella & Peyret (1998) give −0.1189366."))];
    for (q, x, y, c) in [("u on the vertical centre line at y = 0.9531", 0.5, 0.9531, 0), ("u on the vertical centre line at y = 0.1719", 0.5, 0.1719, 0), ("v on the horizontal centre line at x = 0.9063", 0.9063, 0.5, 1), ("v on the horizontal centre line at x = 0.1563", 0.1563, 0.5, 1)] {
        rows.push(row(3, case, &format!("{q} (SU2's answer)"), at(a, x, y, c), at(b, x, y, c), 0.05, true, &src, "", &format!("{v}. Band 0.05 of the lid speed, a judgement: the first comparison differed by up to 0.034.")));
    }
    Ok(rows)
}

/// The end of the case name of every row comparing with OpenFOAM (0.2.14): like the SU2 rows,
/// they come from OpenFOAM where it is installed, not from `cases::full`, so the suite's own count
/// leaves them out.
pub const OPENFOAM_CASE: &str = ": OpenFOAM on the same mesh";

// The bands of the OpenFOAM rows: judgements set after the first comparison (OpenFOAM v1912, the
// examples' meshes), stated in each row with what that comparison found.
const BAND_DRAG: f64 = 0.02;
const FIRST_DRAG: &str = "0.7%";
const BAND_DP: f64 = 0.01;
const FIRST_DP: &str = "0.12%";
const BAND_MASS: f64 = 1e-2;
const FIRST_MASS: &str = "4.5 × 10⁻³";
const BAND_PSI: f64 = 0.05;
const FIRST_PSI: &str = "0.7%";
const BAND_LINE: f64 = 0.02;
const FIRST_LINE: &str = "0.005";

/// OpenFOAM's answer on a run's own mesh.
fn by_openfoam(r: &Run, prog: &openfoam::Program) -> Result<openfoam::Answer, String> {
    let setup = Setup::from_model(&r.m, &r.mesh)?;
    let answer = openfoam::solve(&r.m, &r.mesh, &setup, prog, None, &mut |_| true)?;
    if !answer.solved.converged {
        return Err(answer.solved.message);
    }
    Ok(answer)
}

/// Datum Flow against OpenFOAM (0.2.14): the cylinder 2D-1 and the cavity at Re 1000 on the same
/// mesh, or why they were not run (OpenFOAM not installed, or it failed).
pub fn openfoam() -> Result<Vec<Check>, String> {
    let prog = openfoam::locate("").map_err(|e| format!("Datum Flow against OpenFOAM (0.2.14): skipped, not counted — OpenFOAM was not installed on the computer that made this report ({}). Where OpenFOAM is installed (DATUM_OPENFOAM, the PATH or the usual install folders), `cargo test -p flow-verify --release -- --include-ignored openfoam` and the report compare the cylinder benchmark 2D-1 and the cavity at Re 1000 on the same mesh.", e.split('.').next().unwrap_or("not found")))?;
    let mut rows = foam_cylinder(&prog)?;
    rows.extend(foam_cavity(&prog)?);
    Ok(rows)
}

fn foam_cylinder(prog: &openfoam::Program) -> Result<Vec<Check>, String> {
    let case = &format!("Cylinder in a channel, Re 20{OPENFOAM_CASE}");
    let own = solve_model(&examples::cylinder())?;
    let theirs = by_openfoam(&own, prog)?;
    let s = &theirs.solved;
    let (a, b) = (own.values(), Values::new(&own.m, &own.mesh, &s.state, &s.residual, s.dofs));
    let src = format!("Datum Flow {}, the same mesh (the example's)", env!("CARGO_PKG_VERSION"));
    let v = format!("OpenFOAM {}", prog.version);
    let coef = |f: f64| f * 500.0;
    let dp = |st: &flow_solve::State| { let l = Locator::new(&own.mesh); sample(&own.mesh, st, &l, [0.15, 0.2]).pressure - sample(&own.mesh, st, &l, [0.25, 0.2]).pressure };
    let (net, inflow) = b.balance();
    let lift = coef(b.drag_lift(6)[1]);
    let own_force = theirs.forces.iter().find(|f| f.0 == 6).map(|f| format!(" OpenFOAM's own forces function object gave a drag coefficient of {:.5}.", coef(f.1[0]))).unwrap_or_else(|| " OpenFOAM's own forces function object gave no force here (it failed in the release tested), so it is not compared.".into());
    Ok(vec![
        row(3, case, "Drag coefficient (OpenFOAM's answer)", coef(a.drag_lift(6)[0]), coef(b.drag_lift(6)[0]), BAND_DRAG, false, &src, "", &format!("{v}, its cell values fitted at Datum Flow's nodes; the force worked out from them by Datum Flow's equations, as for its own answers. Band {:.0}%, a judgement: the first comparison differed by {FIRST_DRAG}.{own_force}", BAND_DRAG * 100.0)),
        row(3, case, "Drag coefficient (OpenFOAM's answer) against the benchmark", 5.57953523384, coef(b.drag_lift(6)[0]), BAND_DRAG, false, "Nabh (1998), p. 74, as quoted by John & Matthies (2001), §5.1", SECONDARY, &format!("{v} on the example's mesh. Band {:.0}%, a judgement.", BAND_DRAG * 100.0)),
        row(3, case, "Pressure difference, front to back of the cylinder (OpenFOAM's answer, Pa)", dp(&own.solved.state), dp(&s.state), BAND_DP, false, &src, "", &format!("{v}. Band {:.0}%, a judgement: the first comparison differed by {FIRST_DP}. Not counted: the lift coefficient from OpenFOAM's answer, {lift:.5} against Datum Flow's {:.5} (the lift is a small difference of large pressure forces, and OpenFOAM's cells on this mesh do not resolve it).", BAND_DP * 100.0, coef(a.drag_lift(6)[1]))),
        row(3, case, "Net flow through all boundaries, over the flow in (OpenFOAM's answer)", 0.0, (net / inflow).abs(), BAND_MASS, true, "exact (mass is conserved)", "exact", &format!("{v} conserves mass on its own cells; fitted at Datum Flow's nodes and integrated over its quadratic edges its answer leaves this much. Band 10⁻², a judgement: the first comparison left {FIRST_MASS}.")),
    ])
}

fn foam_cavity(prog: &openfoam::Program) -> Result<Vec<Check>, String> {
    let case = &format!("Lid-driven cavity, Re 1000{OPENFOAM_CASE}");
    let own = solve_model(&examples::cavity(1000.0))?;
    let theirs = by_openfoam(&own, prog)?;
    let v = format!("OpenFOAM {}", prog.version);
    let src = format!("Datum Flow {}, the same mesh (the example's)", env!("CARGO_PKG_VERSION"));
    let psi = |st: &flow_solve::State| -> Result<f64, String> { Ok(flow_post::fields::extremum(&own.mesh, &flow_post::stream_function(&own.mesh, st, &mut SparseLu::default())?, true).0) };
    let l = Locator::new(&own.mesh);
    let at = |st: &flow_solve::State, x: f64, y: f64, c: usize| { let s = sample(&own.mesh, st, &l, [x, y]); [s.u, s.v][c] };
    let (a, b) = (&own.solved.state, &theirs.solved.state);
    let mut rows = vec![row(3, case, "Stream function at the centre of the main eddy (OpenFOAM's answer)", psi(a)?, psi(b)?, BAND_PSI, false, &src, "", &format!("{v}. Band {:.0}%, a judgement: the first comparison differed by {FIRST_PSI}. Botella & Peyret (1998) give −0.1189366.", BAND_PSI * 100.0))];
    for (q, x, y, c) in [("u on the vertical centre line at y = 0.9531", 0.5, 0.9531, 0), ("u on the vertical centre line at y = 0.1719", 0.5, 0.1719, 0), ("v on the horizontal centre line at x = 0.9063", 0.9063, 0.5, 1), ("v on the horizontal centre line at x = 0.1563", 0.1563, 0.5, 1)] {
        rows.push(row(3, case, &format!("{q} (OpenFOAM's answer)"), at(a, x, y, c), at(b, x, y, c), BAND_LINE, true, &src, "", &format!("{v}. Band {BAND_LINE} of the lid speed, a judgement: the first comparison differed by up to {FIRST_LINE}.")));
    }
    Ok(rows)
}
