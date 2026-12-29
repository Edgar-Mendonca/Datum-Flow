//! Verification of heat through solid parts (0.2.6): exact conduction through layers of solid and
//! still fluid, and natural convection in a cavity with one conducting wall (Kaminski & Prakash 1986).

use crate::cases::{failed, row, SECONDARY};
use crate::report::Check;
use crate::run::solve_model;
use flow_core::model::*;
use flow_post::values::sample;

fn rect(id: u32, name: &str, x0: f64, y0: f64, x1: f64, y1: f64, solid: Option<Solid>) -> Shape {
    Shape { id, name: name.into(), hole: false, geom: Geom::rect(x0, y0, x1, y1), edges: vec!["Bottom".into(), "Right".into(), "Top".into(), "Left".into()], solid }
}
fn bnd(id: u32, name: &str, edges: &[(u32, u32)], heat: HeatBc) -> Boundary {
    Boundary { id, name: name.into(), edges: edges.iter().map(|(s, e)| EdgeRef { shape: *s, edge: *e }).collect(), kind: BcKind::Wall { u: [0.0; 2] }, heat }
}

/// A wall of three layers, solid A, still fluid B and solid C, between two fluids reached through
/// heat-transfer coefficients: q = (T∞₁ − T∞₄) / (1/h₁ + L_A/k_A + L_B/k_B + L_C/k_C + 1/h₄),
/// the temperature straight within each layer (Bergman et al., Fundamentals of Heat and Mass
/// Transfer, 7th ed., eq. (3.15)).
pub fn composite_wall() -> Vec<Check> {
    let case = "Wall of solid, still fluid and solid layers";
    let src = "exact (series thermal resistances; Bergman et al. 2011, eq. (3.15))";
    let (la, lb, lc, h) = (0.02, 0.03, 0.01, 0.02);
    let (ka, kb, kc) = (10.0, 0.5, 1.0);
    let (h1, t1, h4, t4) = (50.0, 400.0, 20.0, 300.0);
    let solid = |k: f64, name: &str| Some(Solid { material: name.into(), k, rho: 1000.0, cp: 500.0 });
    let mut m = Model {
        name: case.into(),
        shapes: vec![rect(1, "A", 0.0, 0.0, la, h, solid(ka, "A")), rect(2, "B", la, 0.0, la + lb, h, None), rect(3, "C", la + lb, 0.0, la + lb + lc, h, solid(kc, "C"))],
        fluid: Fluid { k: kb, ..flow_core::fluid::custom("Still fluid", 1.0, 1.0, kb, 1.0, 0.0) },
        physics: Physics { heat: true, buoyancy: false, t_ref: 350.0, ..Default::default() },
        solver: SolverSettings { tol: 1e-12, ..Default::default() },
        ..Default::default()
    };
    m.boundaries = vec![
        bnd(4, "Warm side", &[(1, 3)], HeatBc::Convective { h: h1, t_inf: t1 }),
        bnd(5, "Cool side", &[(3, 1)], HeatBc::Convective { h: h4, t_inf: t4 }),
        bnd(6, "Top and bottom", &[(1, 0), (1, 2), (2, 0), (2, 2), (3, 0), (3, 2)], HeatBc::Insulated),
    ];
    m.mesh.size = 0.004;
    let r = match solve_model(&m) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let q = (t1 - t4) / (1.0 / h1 + la / ka + lb / kb + lc / kc + 1.0 / h4);
    let exact = |x: f64| {
        let ts = t1 - q / h1;
        if x <= la { ts - q * x / ka } else if x <= la + lb { ts - q * la / ka - q * (x - la) / kb } else { ts - q * la / ka - q * lb / kb - q * (x - la - lb) / kc }
    };
    let err = r.mesh.nodes.iter().zip(&r.solved.state.t).map(|(x, t)| (t - exact(x[0])).abs()).fold(0.0, f64::max);
    let v = r.values();
    let loc = r.locator();
    let at = |x: f64| sample(&r.mesh, &r.solved.state, &loc, [x, h / 2.0]).temperature;
    let speed = r.solved.state.u.iter().fold(0.0f64, |a, u| a.max(u[0].hypot(u[1])));
    let note = "Conductivities 10, 0.5 and 1 W/m·K over 20, 30 and 10 mm; h 50 and 20 W/m²·K to 400 K and 300 K. The middle layer is the fluid, held still by its walls; the temperature is straight in each layer, which the quadratic elements hold exactly.";
    vec![
        row(1, case, "Heat through the wall (W per metre depth)", q * h, v.heat_flow(4), 1e-9, false, src, "exact", note),
        row(1, case, "Largest error of the temperature (K)", 0.0, err, 1e-8, true, src, "exact", ""),
        row(1, case, "Temperature where solid A meets the fluid (K)", exact(la), at(la), 1e-8, true, src, "exact", "Continuous across the interface, with the heat flow."),
        row(1, case, "Temperature where the fluid meets solid C (K)", exact(la + lb), at(la + lb), 1e-8, true, src, "exact", ""),
        row(1, case, "Largest speed in the still fluid (m/s)", 0.0, speed, 1e-12, true, "exact (nothing drives a flow)", "exact", ""),
        row(1, case, "Heat solid A gives the fluid, from Values › Solids (W per metre depth)", q * h, v.solid_heat_to_fluid(1).unwrap_or(f64::NAN), 1e-9, false, src, "exact", "Read off the conduction in the solid next to its interface with the fluid."),
        row(1, case, "Heat solid C gives the fluid (W per metre depth)", -q * h, v.solid_heat_to_fluid(3).unwrap_or(f64::NAN), 1e-9, false, src, "exact", ""),
    ]
}

/// Kaminski & Prakash (1986): a square cavity L × L of air (Pr 0.7), its left wall at T_C, and on
/// its right a solid wall of thickness t = 0.2 L whose outside is at T_H; the top and bottom are
/// insulated. C = k_w L / (k_f t). Nu = Q / (k_f ΔT), Q the heat across per depth.
pub(crate) fn conducting_wall(gr: f64, c: f64, size: f64) -> Result<f64, String> {
    let (l, t, t0) = (1.0, 0.2, 293.15);
    let ra = 0.7 * gr;
    let kw = c * t / l;
    let mut m = Model {
        name: "Cavity with a conducting wall".into(),
        shapes: vec![rect(1, "Air", 0.0, 0.0, l, l, None), rect(2, "Wall", l, 0.0, l + t, l, Some(Solid { material: "Wall".into(), k: kw, rho: 1.0, cp: 1.0 }))],
        // Dimensionless air: ρ = k = cp = 1 (α = 1), μ = Pr = 0.7, β = 1, ΔT = 1, so Ra = 0.7 g.
        fluid: flow_core::fluid::custom("Air (dimensionless)", 1.0, 0.7, 1.0, 1.0, 1.0),
        // Ra = g β ΔT L³ / (ν α) with β = ΔT = L = α = 1 and ν = 0.7: g = 0.7 Ra.
        physics: Physics { heat: true, buoyancy: true, gravity: [0.0, -0.7 * ra], t_ref: t0, length: l, depth: 1.0, axisymmetric: false, ..Default::default() },
        solver: SolverSettings { tol: 1e-10, ..Default::default() },
        ..Default::default()
    };
    m.boundaries = vec![
        bnd(3, "Cold wall", &[(1, 3)], HeatBc::Temperature { t: t0 - 0.5 }),
        bnd(4, "Hot outside", &[(2, 1)], HeatBc::Temperature { t: t0 + 0.5 }),
        bnd(5, "Insulated", &[(1, 0), (1, 2), (2, 0), (2, 2)], HeatBc::Insulated),
    ];
    m.mesh.size = size;
    m.mesh.wall = 0.3;
    let r = solve_model(&m)?;
    Ok(-r.values().heat_flow(3))
}

pub fn kaminski_prakash() -> Vec<Check> {
    let case = "Cavity with one conducting wall (Kaminski & Prakash 1986)";
    let src = "Kaminski & Prakash (1986), Int. J. Heat Mass Transfer 29, 1979–1988, Table 1 (t/L = 0.2)";
    let mut rows = vec![];
    for (gr, list) in [(1e5, [(5.0, 2.08), (25.0, 3.42), (50.0, 3.72)]), (1e6, [(5.0, 2.87), (25.0, 5.89), (50.0, 6.81)])] {
        for (c, nu) in list {
            match conducting_wall(gr, c, 0.04) {
                Ok(v) => rows.push(row(3, case, &format!("Nusselt number, Gr {gr:.0e}, C = {c}"), nu, v, 0.02, false, src, SECONDARY,
                    if rows.is_empty() { "Air, Pr 0.7; the wall is 0.2 L thick, C = k_w L / (k_f t), so k_w / k_f = 1, 5 and 10; Nu = Q / (k_f ΔT) with ΔT across the wall's outside and the cold wall. Within 2 %: the paper's grid was 40 × 30 (ten lines in the wall). Keyed in from a research summary of the paper; not yet checked against it here." } else { "" })),
                Err(e) => rows.extend(failed(3, case, e)),
            }
        }
    }
    rows
}

/// Quintero & Vera (2017): a counterflow parallel-plate exchanger. Channel 1 (half-width a, its
/// centre line y = 0 a symmetry line) carries fluid in at θ = 0 from the left; channel 2 (the same
/// half-width, centre line y = 2a + δ) carries it in at θ = 1 from the right, twice as fast (m = 2,
/// k = 1); a wall of thickness δ and conductivity k_w lies between, its ends insulated. Returns
/// the bulk outlet temperature of channel 1. Pe₁ = 2 a V₁ / α.
pub(crate) fn counterflow(pe1: f64, xi: f64, kappa: f64, dw: f64, size: f64) -> Result<f64, String> {
    counterflow_ends(pe1, xi, kappa, dw, size, false)
}

/// The same, with the wall's ends held at the inlet temperatures (θ = 0 at the cold stream's
/// inlet end, 1 at the other) when `fixed` (the paper's Eqs. (12′)–(13′)).
pub(crate) fn counterflow_ends(pe1: f64, xi: f64, kappa: f64, dw: f64, size: f64, fixed: bool) -> Result<f64, String> {
    let a = 1.0;
    let delta = dw * a * pe1;
    let len = xi * a * pe1;
    let v1 = pe1 / (2.0 * a);
    let (y1, y2) = (a, a + delta);
    let top = y2 + a;
    let kw = kappa * delta / a;
    let mut m = Model {
        name: "Counterflow exchanger".into(),
        shapes: vec![
            rect(1, "Channel 1", 0.0, 0.0, len, y1, None),
            rect(2, "Wall", 0.0, y1, len, y2, Some(Solid { material: "Wall".into(), k: kw, rho: 1.0, cp: 1.0 })),
            rect(3, "Channel 2", 0.0, y2, len, top, None),
        ],
        fluid: flow_core::fluid::custom("Fluid", 1.0, 1.0, 1.0, 1.0, 0.0),
        physics: Physics { heat: true, buoyancy: false, t_ref: 0.5, length: 2.0 * a, ..Default::default() },
        solver: SolverSettings { tol: 1e-10, ..Default::default() },
        ..Default::default()
    };
    let inlet = |id: u32, name: &str, shape: u32, edge: u32, formula: String, t: f64| Boundary { id, name: name.into(), edges: vec![EdgeRef { shape, edge }], kind: BcKind::Inlet { speed: 0.0, profile: Profile::Formula, rate: None, formula, table: vec![] }, heat: HeatBc::Temperature { t } };
    let open = |id: u32, name: &str, shape: u32, edge: u32| Boundary { id, name: name.into(), edges: vec![EdgeRef { shape, edge }], kind: BcKind::Outlet { pressure: 0.0 }, heat: HeatBc::Insulated };
    let sym = |id: u32, name: &str, shape: u32, edge: u32| Boundary { id, name: name.into(), edges: vec![EdgeRef { shape, edge }], kind: BcKind::Symmetry, heat: HeatBc::Insulated };
    m.boundaries = vec![
        // Fully developed: 3/2 V (1 − (Y/a)²) from each channel's centre line.
        inlet(4, "In 1", 1, 3, format!("1.5*{v1}*(1-(y/{a})^2)"), 0.0),
        open(5, "Out 1", 1, 1),
        sym(6, "Centre 1", 1, 0),
        inlet(7, "In 2", 3, 1, format!("1.5*{}*(1-(({top}-y)/{a})^2)", 2.0 * v1), 1.0),
        open(8, "Out 2", 3, 3),
        sym(9, "Centre 2", 3, 2),
    ];
    if fixed {
        m.boundaries.push(bnd(10, "Wall start", &[(2, 3)], HeatBc::Temperature { t: 0.0 }));
        m.boundaries.push(bnd(11, "Wall end", &[(2, 1)], HeatBc::Temperature { t: 1.0 }));
    } else {
        m.boundaries.push(bnd(10, "Wall ends", &[(2, 1), (2, 3)], HeatBc::Insulated));
    }
    m.mesh.size = size;
    let r = solve_model(&m)?;
    Ok(r.values().mean_temperature(5))
}

pub fn counterflow_exchanger() -> Vec<Check> {
    let case = "Counterflow exchanger, a wall between the streams (Quintero & Vera 2017)";
    let src = "Quintero & Vera (2017), Int. J. Heat Mass Transfer 104, 1229–1245, Table 2 (22-term exact solution; m = 2, k = 1, Δ_w = 10⁻², ends insulated)";
    let mut rows = vec![];
    for (xi, want) in [(0.5, 0.4611), (2.0, 0.8560)] {
        match counterflow(100.0, xi, 2.0, 1e-2, 0.2) {
            Ok(v) => rows.push(row(2, case, &format!("Bulk outlet temperature of the cold stream, ξ_L = {xi}, κ_w = 2"), want, v, 5e-3, false, src, SECONDARY,
                if rows.is_empty() { "Fluid entering at θ = 0 and 1 from opposite ends, the second stream twice as fast, through channels whose centre lines are symmetry lines, a solid wall between them, Pe₁ = 100. Within 0.5 %: the exact solution leaves out heat conduction along the flow in the fluid (the paper's Eqs. (1)–(2)), which Datum Flow keeps (doubling Pe moved the result by 0.05 %). Table 2 and the definitions were read in the original by the user's research (2026-12-28), not here." } else { "" })),
            Err(e) => rows.extend(failed(2, case, e)),
        }
    }
    let src2 = "Quintero & Vera (2017), Table 2, panel II (22-term series; wall ends at the inlet temperatures, Eqs. (12′)–(13′))";
    for (xi, want) in [(0.5, 0.4679), (2.0, 0.8597)] {
        match counterflow_ends(100.0, xi, 2.0, 1e-2, 0.2, true) {
            Ok(v) => rows.push(row(2, case, &format!("Bulk outlet temperature, wall ends held at the inlet temperatures, ξ_L = {xi}, κ_w = 2"), want, v, 1e-2, false, src2, SECONDARY,
                if xi == 0.5 { "Within 1 %: with the wall's ends held, the paper's own 12-term series and its numerical solution differ from the 22-term values by up to 0.86 % (its Table 2)." } else { "" })),
            Err(e) => rows.extend(failed(2, case, e)),
        }
    }
    rows
}

// ---------------------------------------------------------------- 0.2.7: fins

/// A straight fin of length L and thickness t (a solid strip on its own), its base held at T_b,
/// both faces losing heat to surroundings at T∞ through h, its tip insulated or losing heat too.
/// Returns the heat through the base and the tip's temperature, per metre depth.
pub(crate) fn fin(tip_convects: bool) -> Result<(f64, f64, f64, f64, f64), String> {
    let (len, t, k, h) = (0.05, 0.002, 200.0, 25.0);
    let (tb, tinf) = (350.0, 300.0);
    let mut m = Model {
        name: "Straight fin".into(),
        shapes: vec![rect(1, "Fin", 0.0, 0.0, len, t, Some(Solid { material: "Aluminium-like".into(), k, rho: 2700.0, cp: 900.0 }))],
        fluid: flow_core::fluid::custom("Air", 1.2, 1.8e-5, 0.026, 1007.0, 0.0),
        physics: Physics { heat: true, buoyancy: false, t_ref: tinf, ..Default::default() },
        solver: SolverSettings { tol: 1e-12, ..Default::default() },
        ..Default::default()
    };
    let conv = HeatBc::Convective { h, t_inf: tinf };
    m.boundaries = vec![
        bnd(2, "Base", &[(1, 3)], HeatBc::Temperature { t: tb }),
        bnd(3, "Faces", &[(1, 0), (1, 2)], conv.clone()),
        bnd(4, "Tip", &[(1, 1)], if tip_convects { conv } else { HeatBc::Insulated }),
    ];
    m.mesh.size = t / 4.0;
    let r = solve_model(&m)?;
    let q = r.values().heat_flow(2);
    let eta = r.values().solid_efficiency(1).unwrap_or(f64::NAN);
    let loc = r.locator();
    let tip = sample(&r.mesh, &r.solved.state, &loc, [len, t / 2.0]).temperature;
    // The 1D fin: m = √(h P / (k A_c)) with P = 2 (both faces, per metre depth) and A_c = t.
    let mm = (2.0 * h / (k * t)).sqrt();
    let scale = (h * 2.0 * k * t).sqrt() * (tb - tinf);
    let th = (mm * len).tanh();
    let (q_exact, tip_exact) = if tip_convects {
        let beta = h / (mm * k);
        (scale * (th + beta) / (1.0 + beta * th), tinf + (tb - tinf) / ((mm * len).cosh() + beta * (mm * len).sinh()))
    } else {
        (scale * th, tinf + (tb - tinf) / (mm * len).cosh())
    };
    Ok((q, q_exact, tip, tip_exact, eta))
}

pub fn fins() -> Vec<Check> {
    let case = "Straight fin losing heat from its faces";
    let mut rows = vec![];
    for (convects, src, name) in [
        (false, "exact 1D fin, insulated tip (Bergman, Lavine, Incropera & DeWitt 2011, Table 3.4)", "insulated tip"),
        (true, "exact 1D fin, tip losing heat (Bergman, Lavine, Incropera & DeWitt 2011, Table 3.4)", "tip losing heat"),
    ] {
        match fin(convects) {
            Ok((q, qe, tip, te, eta)) => {
                let note = if rows.is_empty() { "Aluminium-like (k 200 W/m·K), 50 mm long, 2 mm thick, h 25 W/m²·K, base 50 K above the surroundings: mL = 0.56, Biot number h t / (2k) = 1.25 × 10⁻⁴. The 1D theory leaves out the temperature change across the thickness, an error of the order of the Biot number; within 10⁻³. The formulas are the standard ones (keyed in from a research summary; the book's table not checked here)." } else { "" };
                rows.push(row(1, case, &format!("Heat through the base, {name} (W per metre depth)"), qe, q, 1e-3, false, src, SECONDARY, note));
                rows.push(row(1, case, &format!("Temperature at the tip, {name} (K)"), te, tip, 0.05, true, src, SECONDARY, ""));
                if !convects {
                    // Fin efficiency: the heat it gives over what it would give all at the base temperature.
                    let (ml, ideal) = ((2.0 * 25.0 / (200.0 * 0.002_f64)).sqrt() * 0.05, 25.0 * 2.0 * 0.05 * 50.0);
                    rows.push(row(1, case, "Fin efficiency, insulated tip: tanh(mL)/(mL)", ml.tanh() / ml, q / ideal, 1e-3, false, src, SECONDARY, ""));
                    rows.push(row(1, case, "Fin efficiency read off Values › Solids (surface efficiency)", ml.tanh() / ml, eta, 1e-3, false, src, SECONDARY, "The mean temperature of the faces losing heat over the base's, both above the surroundings."));
                }
            }
            Err(e) => rows.extend(failed(1, case, e)),
        }
    }
    rows
}
