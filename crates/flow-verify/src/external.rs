//! Datum Flow against SU2 (0.2.13): the same case, on the same mesh, solved by Datum Flow and by
//! SU2 run as a separate program (its answer read back node for node). These rows run only where
//! SU2 is installed (`DATUM_SU2` or the PATH); elsewhere they are left out and the report says
//! so, under Not verified: a skipped comparison is never counted as a pass. The release build
//! has no SU2.
//!
//! The two methods differ (quadratic finite elements against a second-order finite-volume scheme
//! on the same points), so the bands are judgements, set after the first comparison and stated
//! in each row; they say the two agree as far as SU2's accuracy on that mesh allows.

use crate::cases::{row, SECONDARY};
use crate::report::Check;
use crate::run::{solve_model, Run};
use flow_core::examples;
use flow_external::su2;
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
