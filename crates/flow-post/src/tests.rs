//! The results against exact answers: channel flow has them all in closed form.

use crate::values::*;
use crate::*;
use flow_core::examples;
use flow_core::model::*;
use flow_solve::{solve, Setup, SparseLu};

#[test]
fn channel_flow_gives_the_exact_profile_pressure_drop_and_forces() {
    let m = examples::channel();
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let r = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    assert!(r.converged, "{}", r.message);
    let v = Values::new(&m, &mesh, &r.state, &r.residual, r.dofs);
    let loc = Locator::new(&mesh);
    let (h, l, um, mu) = (0.01, 0.1, 0.05, m.fluid.mu);
    // The parabola, at any point: u = 6 U (y/H)(1 − y/H).
    for p in [[0.05, 0.005], [0.03, 0.002], [0.08, 0.0085]] {
        let got = sample(&mesh, &r.state, &loc, p);
        let want = 6.0 * um * (p[1] / h) * (1.0 - p[1] / h);
        assert!((got.u - want).abs() < 1e-9 && got.v.abs() < 1e-9 && got.inside, "{got:?} {want}");
        // Vorticity −du/dy.
        assert!((got.vorticity + 6.0 * um / h * (1.0 - 2.0 * p[1] / h)).abs() < 1e-6);
    }
    assert!(!sample(&mesh, &r.state, &loc, [0.2, 0.0]).inside);
    // Flow rate U H (per metre of depth), in at the inlet and out at the outlet.
    assert!((v.flow_rate(3) - um * h).abs() < 1e-12 && (v.flow_rate(2) + um * h).abs() < 1e-12);
    let (net, inflow) = v.balance();
    assert!(net.abs() < 1e-12 * inflow && (inflow - um * h).abs() < 1e-12, "{net} {inflow}");
    // Pressure drop 12 μ U L / H².
    let dp = 12.0 * mu * um * l / (h * h);
    let (got, kind) = monitor(&v, &loc, &MonitorKind::PressureDrop { from: 2, to: 3 });
    assert!((got - dp).abs() < 1e-8 * dp && kind == "pressure", "{got} {dp}");
    // Friction on the two plates balances the pressure drop: F = Δp H, along the flow.
    let f = v.drag_lift(4);
    assert!((f[0] - dp * h).abs() < 1e-8 * dp * h && f[1].abs() < 1e-8 * dp * h, "{f:?} {}", dp * h);
    assert_eq!(v.flow_dir(), [1.0, 0.0]);
    // The stream function runs from 0 on the bottom plate to the flow rate on the top one (it is
    // a cubic here, so its quadratic elements are close, not exact).
    let psi = stream_function(&mesh, &r.state, &mut SparseLu::default()).unwrap();
    let top = mesh.edges.iter().find(|e| e.edge == 2).unwrap().n[1] as usize;
    let bottom = mesh.edges.iter().find(|e| e.edge == 0).unwrap().n[1] as usize;
    assert!((psi[top] - psi[bottom] - um * h).abs() < 1e-3 * um * h && psi[bottom].abs() < 1e-3 * um * h, "{} {}", psi[top], psi[bottom]);
    assert_eq!(fields::stream_levels(&psi, 9).len(), 9);
    // Fields by name.
    assert!(nodal(&mesh, &r.state, "speed", None).unwrap().len() == mesh.nodes.len() && nodal(&mesh, &r.state, "temperature", None).is_none() && nodal(&mesh, &r.state, "stream", None).is_none() && nodal(&mesh, &r.state, "nope", None).is_none());
    // Line plot across the channel: 51 points, the maximum 1.5 U in the middle.
    let pts = along(&mesh, &r.state, &loc, &m.lines[0]);
    assert!(pts.len() == 51 && (pts[25].1.u - 1.5 * um).abs() < 1e-9 && (pts[50].0 - h).abs() < 1e-15);
    // Arrows only inside the fluid.
    let a = arrows(&mesh, &r.state, &loc, [0.0, 0.0, 0.1, 0.02], 200);
    assert!(a.len() > 60 && a.iter().all(|p| p[1] < 0.01 && p[2] > 0.0));
    // The files.
    let vtu = export::vtu(&mesh, &r.state, &[]);
    assert!(vtu.contains(&format!("NumberOfPoints=\"{}\" NumberOfCells=\"{}\"", mesh.nodes.len(), mesh.tris.len())) && vtu.contains("Name=\"velocity\"") && !vtu.contains("temperature") && vtu.ends_with("</VTKFile>\n"));
    let csv = export::line_csv(Units::SI, false, &pts);
    assert!(csv.starts_with("distance [m],x [m],y [m],u [m/s],v [m/s],speed [m/s],pressure [Pa],vorticity [1/s]\n") && csv.lines().count() == 52);
    let csv = export::probes_csv(Units::US, false, &[("=cmd()".into(), pts[25].1), ("a,b".into(), sample(&mesh, &r.state, &loc, [9.0, 9.0]))]);
    assert!(csv.contains("'=cmd()") && csv.contains("\"a,b\"") && csv.contains("u [ft/s]"), "{csv}");
    assert_eq!(export::cell("-12.5"), "-12.5");
}

#[test]
fn heat_flows_balance_in_the_heat_sink() {
    let m = examples::heatsink();
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let r = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    assert!(r.converged, "{}", r.message);
    let v = Values::new(&m, &mesh, &r.state, &r.residual, r.dofs);
    // Mass: what comes in goes out.
    let (net, inflow) = v.balance();
    assert!(net.abs() < 1e-9 * inflow, "{net} {inflow}");
    // Heat: what the fin gives the air is what the air carries away (conduction through the
    // inlet and outlet is small but not zero, hence the 1%).
    let (conducted, carried) = v.heat_balance();
    let fin = v.heat_flow(4);
    assert!(fin > 0.0 && (carried - fin).abs() < 0.01 * fin, "fin {fin} W, carried {carried} W, conducted {conducted} W");
    // The air leaves warmer than it came in and cooler than the fin.
    let out = v.mean_temperature(3);
    assert!(out > 293.15 + 1.0 && out < 333.15, "{out}");
    // Energy from the mixing-cup temperature: ṁ cp (T_out − T_in) = heat from the fin.
    let mdot = m.fluid.rho * v.flow_rate(3);
    assert!((mdot * m.fluid.cp * (out - 293.15) - fin).abs() < 0.01 * fin);
    let loc = Locator::new(&mesh);
    let (dp, _) = monitor(&v, &loc, &MonitorKind::PressureDrop { from: 2, to: 3 });
    assert!(dp > 0.0 && dp < 100.0, "{dp}");
    eprintln!("heat sink: fin {fin:.3} W/m, outlet {:.2} °C, Δp {dp:.3} Pa, {} iterations", out - 273.15, r.history.len());
    assert!(export::vtu(&mesh, &r.state, &[]).contains("Name=\"temperature\""));
}

#[test]
fn the_flow_across_any_line_and_particle_paths_are_exact_in_channel_flow() {
    use crate::paths::*;
    let mut m = examples::channel();
    m.solver.tol = 1e-12;
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let r = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    let loc = Locator::new(&mesh);
    let (h, um) = (0.01, 0.05);
    // Straight across, slanting, backwards (the flow counts the other way), and a line that sticks
    // out of the channel on both sides: always the whole flow U H.
    for (a, b, want, wet) in [([0.05, 0.0], [0.05, 0.01], um * h, h), ([0.02, 0.0], [0.07, 0.01], um * h, 0.05f64.hypot(0.01)), ([0.031, 0.01], [0.031, 0.0], -um * h, h), ([0.04, -0.01], [0.06, 0.02], um * h, 0.02f64.hypot(0.03) / 3.0)] {
        let l = Line { name: String::new(), a, b, n: 2 };
        let x = across(&mesh, &r.state, &loc, &l, false, 1.0, 1.0, 0.0);
        assert!((x.flow - want).abs() < 1e-11 * um * h, "{a:?}→{b:?}: {} vs {want}", x.flow);
        assert!((x.wet - wet).abs() < 1e-9 * wet, "{} vs {wet}", x.wet);
        assert!(x.heat.is_nan() && x.temperature.is_nan());
    }
    // A line along the flow carries none of it.
    let x = across(&mesh, &r.state, &loc, &Line { name: String::new(), a: [0.01, 0.003], b: [0.09, 0.003], n: 2 }, false, 1.0, 1.0, 0.0);
    assert!(x.flow.abs() < 1e-14, "{}", x.flow);
    // A particle at height y moves at u(y) and stays at y: it crosses 0.09 m in 0.09 / u(y).
    for y in [0.005, 0.002, 0.0093] {
        let p = trace(&mesh, &r.state, &loc, [0.005, y], 1.5 * um);
        let u = 6.0 * um * (y / h) * (1.0 - y / h);
        let last = p.points.last().unwrap();
        assert_eq!(p.end, "left", "{y}");
        assert!((last[0] - 0.1).abs() < 1e-6, "{last:?}");
        assert!(p.points.iter().all(|q| (q[1] - y).abs() < 1e-9), "{y}");
        assert!((p.time - 0.095 / u).abs() < 1e-5 * p.time, "{} vs {}", p.time, 0.095 / u);
        assert!(p.points.windows(2).all(|w| ((w[1][0] - w[0][0]) - u * (w[1][2] - w[0][2])).abs() < 1e-9));
    }
    // Outside the fluid, and from a seed line of five.
    assert_eq!(trace(&mesh, &r.state, &loc, [0.05, 0.02], um).end, "outside");
    let all = paths(&mesh, &r.state, &loc, &[Seed { name: String::new(), a: [0.0, 0.0], b: [0.0, 0.01], n: 5 }], &|b| b != 4);
    assert_eq!(all.len(), 5);
    // The two on the plates do not move.
    assert_eq!(all.iter().map(|p| p.end).collect::<Vec<_>>(), ["stopped", "left", "left", "left", "stopped"]);
}

#[test]
fn particles_in_a_closed_cavity_come_back_to_where_they_started() {
    use crate::paths::*;
    let m = examples::cavity(100.0);
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let r = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    let loc = Locator::new(&mesh);
    let b = m.bounds().unwrap();
    let (w, hh) = (b[2] - b[0], b[3] - b[1]);
    let all = paths(&mesh, &r.state, &loc, &[Seed { name: String::new(), a: [b[0] + 0.6172 * w, b[1] + 0.78 * hh], b: [b[0] + 0.6172 * w, b[1] + 0.95 * hh], n: 5 }], &|_| false);
    for p in &all {
        assert_eq!(p.end, "loop", "{} {}", p.time, p.points.len());
        assert!(p.time > 0.0 && p.length > 0.0);
    }
    // Farther from the centre of the main vortex (0.6172, 0.7344 at Re 100), a longer way round.
    assert!(all.windows(2).all(|w| w[1].length > w[0].length), "{:?}", all.iter().map(|p| p.length).collect::<Vec<_>>());
}

#[test]
fn a_formula_over_the_fields_is_worked_out_at_every_node() {
    let m = examples::channel();
    let mesh = flow_mesh::mesh(&m).unwrap();
    let s = Setup::from_model(&m, &mesh).unwrap();
    let r = solve(&mesh, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true).unwrap();
    let p = fields::pressure(&mesh, &r.state);
    let total = fields::formula(&mesh, &r.state, &m.fluid, &[], "p + 0.5*rho*speed^2").unwrap();
    for i in 0..mesh.nodes.len() {
        let u = r.state.u[i];
        assert!((total[i] - (p[i] + 0.5 * m.fluid.rho * (u[0] * u[0] + u[1] * u[1]))).abs() < 1e-12);
    }
    // The error of the exact profile, with a parameter.
    let pm = [flow_core::params::Param { name: "U".into(), value: 0.05, ..Default::default() }];
    let e = fields::formula(&mesh, &r.state, &m.fluid, &pm, "u - 6*U*(y/0.01)*(1 - y/0.01)").unwrap();
    assert!(e.iter().all(|x| x.abs() < 1e-8));
    // No value where it divides by zero; unknown names and broken expressions are refused.
    let q = fields::formula(&mesh, &r.state, &m.fluid, &[], "1/v").unwrap();
    assert!(q.iter().any(|x| x.is_nan()));
    assert!(fields::formula(&mesh, &r.state, &m.fluid, &[], "speed + W").unwrap_err().contains("W"));
    assert!(fields::formula(&mesh, &r.state, &m.fluid, &[], "speed +").is_err());
    let t = fields::formula(&mesh, &r.state, &m.fluid, &[], "T").unwrap();
    assert!(t.iter().all(|x| x.is_nan()));
}
