//! The verification cases as tests: any FAIL fails the build. The slow benchmarks are ignored by
//! default and run nightly and before every release (`--include-ignored`, in release mode).

use crate::cases;
use crate::run;
use crate::report::*;

fn assert_pass(rows: &[Check]) {
    let bad: Vec<String> = rows.iter().filter(|c| !c.pass).map(|c| format!("{} | {} | reference {} result {} error {:.3e} tolerance {:.3e} | {}", c.case, c.quantity, c.reference, c.result, c.error, c.tolerance, c.note)).collect();
    assert!(bad.is_empty(), "verification FAILED:\n{}", bad.join("\n"));
    assert!(!rows.is_empty());
}

#[test]
fn the_3d_meshes_are_closed_valid_and_of_the_right_volume() {
    let rows = crate::meshing3::quick();
    for r in &rows {
        eprintln!("MESH3 {} | {} | ref {} result {} err {:.2e} tol {:.1e} {}", r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, if r.pass { "PASS" } else { "FAIL" });
    }
    assert_pass(&rows);
    assert!(rows.len() >= 50, "{} rows", rows.len());
}

#[test]
fn exact_solutions_are_reproduced_to_round_off() {
    let mut rows = cases::couette();
    rows.extend(cases::poiseuille());
    rows.extend(cases::conduction());
    assert_pass(&rows);
    assert!(rows.iter().all(|c| c.tier == 1 && c.tolerance <= 1e-8));
}

#[test]
fn errors_fall_at_the_formal_order() {
    // One mesh level fewer than the report, to keep unoptimised test runs short; the report's
    // levels run in `the_full_suite_passes`.
    let rows = cases::manufactured(&[8, 16, 32]);
    assert_pass(&rows);
    assert!(rows.len() == 3 && rows.iter().all(|c| c.tolerance == 0.1 && c.steps.len() == 3));
}

#[test]
fn the_cylinder_benchmark_passes() {
    let rows = cases::cylinder();
    assert_pass(&rows);
    // Beyond its band, the drag is right to four figures even on these coarse meshes.
    let drag = rows.iter().find(|r| r.quantity == "Drag coefficient").expect("the ten-digit drag row");
    assert!(drag.error < 1e-4 && drag.steps.len() == 3, "{drag:?}");
}

#[test]
#[ignore = "minutes: run in release mode, nightly and before a release"]
fn the_full_suite_passes() {
    let rows = cases::full();
    assert_pass(&rows);
    // Every row of the record shipped with this build is still produced, and still passes.
    let shipped = shipped();
    // Rows comparing with SU2 and OpenFOAM come from `external::su2` and `external::openfoam`
    // where those programs are installed, not from the suite.
    let own = |c: &&Check| c.tier < 5 && !c.case.ends_with(crate::external::SU2_CASE) && !c.case.ends_with(crate::external::OPENFOAM_CASE);
    for s in shipped.checks.iter().filter(own) {
        let now = rows.iter().find(|c| c.tier == s.tier && c.case == s.case && c.quantity == s.quantity).unwrap_or_else(|| panic!("the shipped record has a row the suite no longer makes: {} | {}", s.case, s.quantity));
        assert!(now.pass);
    }
    assert_eq!(rows.len(), shipped.checks.iter().filter(own).count(), "the suite has rows the shipped record lacks: run the report again");
}

/// 0.2.15: the wall distance and the turbulent channel at Re_τ 1000 (quick, in every test run).
#[test]
fn the_turbulent_channel_meets_the_law_of_the_wall_and_deans_friction() {
    let rows = crate::turbulence::quick();
    for r in &rows {
        eprintln!("TURB {} | {} | ref {} result {} err {:.2e} tol {:.1e} {}", r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, if r.pass { "PASS" } else { "FAIL" });
    }
    assert_pass(&rows);
    assert_eq!(rows.len(), 6);
}

#[test]
#[ignore = "minutes: run in release mode, nightly and before a release"]
fn the_turbulence_cases_pass() {
    let rows = crate::turbulence::full();
    for r in &rows {
        eprintln!("TURB {} | {} | ref {} result {} err {:.2e} tol {:.1e} {}", r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, if r.pass { "PASS" } else { "FAIL" });
    }
    assert_pass(&rows);
}

/// The channel solve under small changes: Reynolds numbers between the report's and other grids.
#[test]
#[ignore = "release mode: the turbulent channel under perturbations"]
fn the_turbulent_channel_converges_under_small_changes() {
    let mut bad = vec![];
    for (re, first, g) in [(500.0, 1.0, 1.2), (600.0, 0.5, 1.1), (800.0, 1.0, 1.15), (1050.0, 1.0, 1.2), (1200.0, 0.8, 1.2), (1500.0, 1.0, 1.25), (3000.0, 0.5, 1.1), (4000.0, 1.0, 1.2), (6000.0, 0.5, 1.12), (10000.0, 1.0, 1.15)] {
        let (m, mesh) = crate::turbulence::channel_case(re, first, g, 1);
        let r = crate::turbulence::solve_sa(&m, mesh);
        eprintln!("ROBUST channel Re_τ {re} first {first} growth {g}: {}", match &r { Ok(r) => format!("converged in {} rows", r.solved.history.len()), Err(e) => e.clone() });
        if r.is_err() { bad.push(re); }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn the_shipped_record_is_current_and_has_no_failures() {
    let r = shipped();
    assert_eq!(r.version, env!("CARGO_PKG_VERSION"), "run `cargo run --release -p flow-verify --bin report` for this version");
    assert!(r.failed() == 0 && r.checks.len() >= 45, "{} checks, {} failed", r.checks.len(), r.failed());
    // The never-cut list: the cylinder and cavity benchmarks, mass conservation, every tier 1 to 3.
    for need in ["Cylinder in a channel, Re 20", "Lid-driven cavity, Re 1000", "Heated cavity, Ra 1e6", "Plane Poiseuille flow", "Manufactured solution: flow, heat and buoyancy", "Backward-facing step, Re 389"] {
        assert!(r.checks.iter().any(|c| c.case == need), "{need} is missing from the record");
    }
    assert!(r.checks.iter().any(|c| c.quantity.starts_with("Net flow through all boundaries")));
    assert!(!r.not_verified.is_empty() && markdown(&r).contains("checks pass"));
}

#[test]
fn a_changed_value_is_flagged_against_the_last_release() {
    let old = Report { version: "0.0.9".into(), checks: vec![
        Check { tier: 3, case: "A".into(), quantity: "x".into(), reference: 1.0, result: 1.001, tolerance: 0.01, pass: true, ..Default::default() },
        Check { tier: 3, case: "A".into(), quantity: "y".into(), reference: 2.0, result: 2.0, tolerance: 0.01, pass: true, ..Default::default() },
    ], ..Default::default() };
    let mut now = old.checks.clone();
    now[0].result = 1.004;
    now.push(Check { tier: 1, case: "New".into(), quantity: "z".into(), pass: true, ..Default::default() });
    let rows = regress(&old, &now);
    assert!(rows.len() == 2 && rows[0].reference == 2.0 && rows[0].result == 1.0 && rows[0].pass);
    assert!(rows[1].case == "Changed since 0.0.9" && rows[1].quantity == "A: x" && rows[1].reference == 1.001 && rows[1].result == 1.004 && rows[1].pass);
    // A value that moved out of its tolerance fails the regression row too.
    now[0].pass = false;
    assert!(!regress(&old, &now)[1].pass);
}

#[test]
fn the_new_boundaries_meet_their_exact_answers() {
    for rows in [cases::periodic(), cases::slip_slope(), cases::convective(), cases::flow_rate(), cases::pressure_inlet(), cases::cylinder_row()] {
        assert_pass(&rows);
    }
}


#[test]
#[ignore = "seconds in release mode: the parallel-plates heat transfer of Shah & London"]
fn plates_meet_shah_and_london() {
    for rows in [cases::plates_h(), cases::plates_t()] {
        for r in &rows {
            println!("PLATES {} | {} | ref {} result {} err {:.2e}", r.case, r.quantity, r.reference, r.result, r.error);
        }
        assert_pass(&rows);
    }
}

#[test]
fn an_inlet_profile_from_a_formula_or_a_table_is_what_it_says() {
    use flow_core::model::*;
    // The parabola written as a formula, and as a fine table, gives the parabolic inlet's flow.
    let base = run::solve_model(&flow_core::examples::channel()).unwrap();
    let speed = |r: &run::Run| r.values().flow_rate(3);
    for profile in [Profile::Formula, Profile::Table] {
        let mut m = flow_core::examples::channel();
        m.params = vec![flow_core::params::Param { name: "U".into(), value: 0.05, kind: "speed".into(), note: String::new() }];
        if let BcKind::Inlet { profile: p, formula, table, .. } = &mut m.boundaries[0].kind {
            *p = profile;
            *formula = "6 * U * s * (1 - s)".into();
            *table = (0..=400).map(|i| { let s = i as f64 / 400.0; [s, 6.0 * 0.05 * s * (1.0 - s)] }).collect();
        }
        let r = run::solve_model(&m).unwrap();
        let rel = (speed(&r) - speed(&base)).abs() / speed(&base);
        assert!(rel < if profile == Profile::Formula { 1e-12 } else { 1e-4 }, "{profile:?}: {rel}");
    }
}

#[test]
fn power_law_and_temperature_viscosity_meet_their_exact_answers() {
    for rows in [cases::power_law_channel(0.5), cases::power_law_channel(1.5), cases::viscosity_follows_temperature()] {
        for r in &rows {
            println!("VISC {} | {} | ref {} result {} err {:.2e}", r.case, r.quantity, r.reference, r.result, r.error);
        }
        assert_pass(&rows);
    }
}

#[test]
#[ignore = "a minute in release mode: the power-law cavity"]
fn the_power_law_cavity_meets_the_papers() {
    let rows = cases::power_law_cavity();
    for r in &rows {
        println!("CAV {} | {} | ref {} result {} err {:.2e}", r.case, r.quantity, r.reference, r.result, r.error);
    }
    assert_pass(&rows);
}

#[test]
fn hagen_poiseuille_is_exact() {
    let rows = cases::hagen_poiseuille();
    for r in &rows { println!("PIPE {} | ref {} result {} err {:.2e}", r.quantity, r.reference, r.result, r.error); }
    assert_pass(&rows);
}

#[test]
#[ignore = "seconds in release mode: pipe heat transfer of Shah & London"]
fn pipes_meet_shah_and_london() {
    for rows in [cases::pipe_heat_h(), cases::pipe_heat_t()] {
        for r in &rows { println!("PIPE {} | ref {} result {} err {:.2e}", r.quantity, r.reference, r.result, r.error); }
        assert_pass(&rows);
    }
}

#[test]
fn a_layered_mesh_keeps_poiseuille_flow_exact() {
    assert_pass(&cases::layered_channel());
}

#[test]
#[ignore = "a minute and a half in release mode: layers on the heated cavity, the adaptive cylinder"]
fn layers_and_adaptive_refinement_meet_the_references() {
    for rows in [cases::layered_heated(), cases::adaptive_cylinder()] {
        for r in &rows { println!("NEW {} | ref {} result {} err {:.2e} | {}", r.quantity, r.reference, r.result, r.error, r.note); }
        assert_pass(&rows);
    }
}

#[test]
fn lines_paths_and_formulas_meet_their_exact_answers() {
    let rows = cases::lines_and_paths();
    for r in &rows { println!("LINES {} | ref {} result {} err {:.2e} | {}", r.quantity, r.reference, r.result, r.error, r.note); }
    assert_pass(&rows);
}

#[test]
fn flows_started_from_rest_meet_their_exact_answers() {
    let mut rows = crate::transient::couette_started();
    rows.extend(crate::transient::channel_started());
    if let Some(r) = rows.iter().find(|r| !r.pass) {
        panic!("{} | {}: {:e} against {:e} (tolerance {:e}) {}", r.case, r.quantity, r.result, r.reference, r.tolerance, r.note);
    }
}


#[test]
fn stabilisation_keeps_a_thin_layer_smooth() {
    // The exact solutions with stabilisation (Kovasznay's order on fine meshes) are in the full suite.
    assert_pass(&crate::stabilised::convection_layer());
}

#[test]
fn conduction_in_time_meets_its_exact_answer() {
    // The warming box (energy kept in time) is in the full suite.
    assert_pass(&crate::transient::conduction_started());
}

#[test]
fn a_layer_cooled_through_its_surface_meets_its_exact_answer() {
    assert_pass(&crate::transient::convective_slab());
}

#[test]
fn heat_through_solid_layers_is_exact() {
    let rows = crate::solids::composite_wall();
    for r in &rows { eprintln!("{} | {}: {:e} against {:e}", r.quantity, if r.pass { "PASS" } else { "FAIL" }, r.result, r.reference); }
    assert_pass(&rows);
}



#[test]
fn fins_meet_the_one_dimensional_fin_solutions() {
    let rows = crate::solids::fins();
    for r in &rows { eprintln!("{}: {:e} against {:e} (err {:.2e})", r.quantity, r.result, r.reference, r.error); }
    assert_pass(&rows);
}


#[test]
fn the_parallel_assembly_and_solves_on_several_threads_give_the_serial_answers() {
    let rows = crate::parallel::quick();
    assert_pass(&rows);
    assert!(rows.len() == 4 && rows.iter().all(|c| c.tier == 1));
}

#[test]
#[ignore = "minutes in release mode: a million unknowns (in the full suite too)"]
fn a_million_unknowns_solve_to_the_benchmark_values() {
    let rows = crate::parallel::million();
    for r in &rows {
        eprintln!("{} | {} | {} | error {:.2e} (tolerance {:.0e}) | {}", r.case, r.quantity, r.result, r.error, r.tolerance, r.note);
    }
    assert_pass(&rows);
}

#[test]
#[ignore = "a few minutes in release mode: the cavity on 1, 2 and 4 threads (in the full suite too)"]
fn the_thread_table_gives_the_same_answer_on_every_count() {
    let rows = crate::parallel::scaling();
    for r in &rows {
        eprintln!("{} | {} | {:e} | {}", r.case, r.quantity, r.result, r.note);
    }
    assert_pass(&rows);
}

#[test]
fn flow_in_3d_meets_its_exact_answers() {
    let rows = crate::flow3::quick();
    for r in &rows {
        eprintln!("FLOW3 {} | {} | ref {} result {} err {:.2e} tol {:.1e} {} | {}", r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, if r.pass { "PASS" } else { "FAIL" }, r.note);
    }
    assert_pass(&rows);
}


#[test]
#[ignore = "where OpenFOAM is installed: a couple of minutes in release mode (Datum Flow against OpenFOAM on the cylinder and the cavity)"]
fn openfoam_agrees_with_datum_flow_where_it_is_installed() {
    match crate::external::openfoam() {
        Ok(rows) => {
            for r in &rows {
                eprintln!("OpenFOAM {} | {} | ref {} result {} err {:.2e} tol {:.1e} {}", r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, if r.pass { "PASS" } else { "FAIL" });
            }
            assert_pass(&rows);
            assert_eq!(rows.len(), 9);
        }
        Err(why) => eprintln!("SKIPPED (not counted): {why}"),
    }
}

#[test]
#[ignore = "where SU2 is installed: a couple of minutes in release mode (Datum Flow against SU2 on the cylinder and the cavity)"]
fn su2_agrees_with_datum_flow_where_it_is_installed() {
    match crate::external::su2() {
        Ok(rows) => {
            for r in &rows {
                eprintln!("SU2 {} | {} | ref {} result {} err {:.2e} tol {:.1e} {}", r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, if r.pass { "PASS" } else { "FAIL" });
            }
            assert_pass(&rows);
            assert_eq!(rows.len(), 11);
        }
        Err(why) => eprintln!("SKIPPED (not counted): {why}"),
    }
}
