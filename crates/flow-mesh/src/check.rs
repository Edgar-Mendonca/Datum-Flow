//! The checks made before solving (the boundary wizard): each finding says what is wrong and how
//! to fix it, in plain words. Any error stops the solve.

use crate::mesh::Mesh;
use flow_core::model::*;
use flow_core::numbers::numbers;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Issue {
    /// "error" (the solve is refused), "warning" or "ok".
    pub level: &'static str,
    pub text: String,
    /// What to do about it.
    pub fix: String,
    /// The boundary it is about (0 = the model as a whole).
    pub boundary: u32,
}

fn issue(level: &'static str, text: impl Into<String>, fix: &str, boundary: u32) -> Issue {
    Issue { level, text: text.into(), fix: fix.into(), boundary }
}

/// Whether any finding refuses the solve.
pub fn blocked(issues: &[Issue]) -> bool {
    issues.iter().any(|i| i.level == "error")
}

/// Check the model, and its mesh if there is one (with a mesh, only edges that really bound the
/// fluid are asked for a boundary).
pub fn check(m: &Model, mesh: Option<&Mesh>) -> Vec<Issue> {
    let mut out = vec![];
    if let Err(e) = m.check_geometry() {
        out.push(issue("error", e, "Fix the drawing in the Geometry tab.", 0));
        return out;
    }
    // 0.2.12: a 3D shape is solved in 3D, for steady flow of a fluid of constant viscosity.
    let caps: Vec<u32> = m.three.as_ref().filter(|t| !t.full_turn()).map(|t| vec![t.start, t.end]).unwrap_or_default();
    if m.three.is_some() {
        let not_yet = |what: &str, fix: &str| issue("error", format!("{what} in 3D come in a later release."), fix, 0);
        if m.physics.heat { out.push(not_yet("Heat and temperature", "Turn heat off (Physics › Heat) to solve the 3D flow, or choose Geometry › 2D Only.")); }
        if m.solver.time.on { out.push(not_yet("Flows in time", "Turn time off (Solve › Time) to solve the steady 3D flow, or choose Geometry › 2D Only.")); }
        if m.physics.axisymmetric { out.push(issue("error", "The model is axisymmetric and 3D: a 3D shape is already the whole round body.", "Turn axisymmetric off in Physics (a revolved 3D shape needs no axis condition), or choose Geometry › 2D Only.", 0)); }
        if !m.fluid.viscosity.is_newtonian() || m.fluid.mu_follows_t { out.push(not_yet("Fluids whose viscosity changes with the shear rate or the temperature", "Use a fluid of constant viscosity (Physics › Fluid), or choose Geometry › 2D Only.")); }
        if m.shapes.iter().any(|s| s.solid.is_some()) { out.push(not_yet("Solid parts", "Make the solid parts holes or fluid, or choose Geometry › 2D Only.")); }
        if m.boundaries.iter().any(|b| !b.edges.is_empty() && matches!(b.kind, BcKind::Periodic { .. })) { out.push(not_yet("Periodic boundaries", "Use an inlet and an outlet instead, or choose Geometry › 2D Only.")); }
        if m.solver.supg { out.push(issue("warning", "Streamline stabilisation is for 2D models: it is left off in 3D.", "Untick it under Solver settings, or leave it: the model solves without it.", 0)); }
        for b in m.boundaries.iter().filter(|b| caps.contains(&b.id)) {
            if let BcKind::Inlet { profile, .. } = &b.kind {
                if *profile != Profile::Uniform {
                    out.push(issue("error", format!("Inlet \"{}\" is on an end cap of the 3D shape, where only a uniform speed can be given.", b.name), "Give it a uniform profile (the other profiles run along a 2D edge).", b.id));
                }
            }
        }
    }
    // Edges without a boundary.
    let free: Vec<EdgeRef> = match mesh {
        Some(g) => {
            let mut v: Vec<EdgeRef> = g.edges.iter().filter(|e| e.boundary == 0).map(|e| EdgeRef { shape: e.shape, edge: e.edge }).collect();
            v.sort();
            v.dedup();
            v
        }
        None => m.all_edges().into_iter().filter(|e| m.boundary_of(*e).is_none() && !m.interface(*e)).collect(),
    };
    if !free.is_empty() {
        let names: Vec<String> = free.iter().take(4).map(|e| format!("\"{}\"", m.edge_name(*e))).collect();
        let more = if free.len() > 4 { format!(" and {} more", free.len() - 4) } else { String::new() };
        out.push(issue("error", format!("{} {} no boundary: {}{more}.", free.len(), if free.len() == 1 { "edge has" } else { "edges have" }, names.join(", ")),
            "Click each edge and say what it is (inlet, outlet, wall or symmetry), or use Physics › Wall the Rest.", 0));
    }
    let used = |b: &&Boundary| !b.edges.is_empty() || caps.contains(&b.id);
    let inlets: Vec<&Boundary> = m.boundaries.iter().filter(used).filter(|b| matches!(b.kind, BcKind::Inlet { .. })).collect();
    let outlets: Vec<&Boundary> = m.boundaries.iter().filter(used).filter(|b| matches!(b.kind, BcKind::Outlet { .. } | BcKind::PressureInlet { .. })).collect();
    if !inlets.is_empty() && outlets.is_empty() {
        out.push(issue("error", "There is no outlet: the fluid that comes in has nowhere to go.", "Make one edge a pressure outlet (Physics › Outlet).", 0));
    }
    let n = numbers(m);
    let moving = m.boundaries.iter().filter(used).any(|b| matches!(b.kind, BcKind::Wall { u } if u != [0.0, 0.0]));
    let pushed = inlets.iter().any(|b| match &b.kind {
        BcKind::Inlet { profile: Profile::Formula, .. } => true,
        BcKind::Inlet { profile: Profile::Table, table, .. } => table.iter().any(|r| r[1] != 0.0),
        BcKind::Inlet { rate: Some(q), .. } => *q > 0.0,
        BcKind::Inlet { speed, .. } => *speed > 0.0,
        _ => false,
    });
    let pressures: Vec<f64> = outlets.iter().filter_map(|b| match b.kind { BcKind::Outlet { pressure } | BcKind::PressureInlet { pressure } => Some(pressure), _ => None }).collect();
    let periodic_drop = m.boundaries.iter().filter(used).any(|b| matches!(b.kind, BcKind::Periodic { pressure_drop, .. } if pressure_drop != 0.0));
    let pressure_driven = pressures.iter().any(|p| *p != pressures[0]) || periodic_drop;
    let buoyant = m.physics.heat && m.physics.buoyancy && n.ra > 0.0;
    // Heat alone may drive a model: conduction through solid parts and still fluid, or a body
    // cooling from its starting temperature.
    let heated = m.physics.heat && (m.boundaries.iter().filter(used).any(|b| !matches!(b.heat, HeatBc::Insulated)) || (m.solver.time.on && m.solver.time.start_temperature > 0.0));
    if free.is_empty() && !moving && !pushed && !pressure_driven && !buoyant && !heated {
        out.push(issue("error", "Nothing drives the flow: no inlet speed, no moving wall, no pressure difference and no buoyancy.", "Give an inlet a speed, move a wall, or turn on heat and buoyancy with a temperature difference.", 0));
    }
    // A solid part's edges can hold a temperature or pass heat, but no flow crosses them.
    for b in m.boundaries.iter().filter(used) {
        if matches!(b.kind, BcKind::Inlet { .. } | BcKind::Outlet { .. } | BcKind::PressureInlet { .. } | BcKind::Periodic { .. }) && b.edges.iter().any(|e| m.shape(e.shape).is_some_and(|s| s.solid.is_some())) {
            out.push(issue("error", format!("{} is on the edge of a solid part, where nothing flows in or out.", b.name), "Make the solid's edges walls (their heat can be anything), or give the flow its own edge.", b.id));
        }
    }
    if m.shapes.iter().any(|s| s.solid.is_some()) && !m.physics.heat {
        out.push(issue("warning", "The model has solid parts but heat is off: they are only bodies the flow goes round.", "Turn on heat (Physics) to work out the temperature through them.", 0));
    }
    if m.physics.axisymmetric && m.solver.supg {
        out.push(issue("warning", "Streamline stabilisation is for plane models: it is left off for this round (axisymmetric) one.", "Untick it under Solver settings, or leave it: the model solves without it.", 0));
    }
    if m.physics.axisymmetric {
        // The x-axis is the axis: the region is the half above it.
        if m.bounds().is_some_and(|b| b[1] < -1e-9 * (b[3] - b[1]).abs().max(1e-12)) {
            out.push(issue("error", "The model is axisymmetric, but part of the region lies below the x-axis.", "Draw only the half above the axis (y is the radius), or turn axisymmetric off in Physics.", 0));
        }
        for b in m.boundaries.iter().filter(used) {
            let on_axis = b.edges.iter().any(|e| m.shape(e.shape).is_some_and(|s| { let (p, q) = s.geom.edge_ends(e.edge as usize); s.geom.straight(e.edge as usize) && p[1].abs() < 1e-12 && q[1].abs() < 1e-12 }));
            if on_axis && b.kind != BcKind::Symmetry {
                out.push(issue("error", format!("\"{}\" lies on the axis but is not a symmetry line.", b.name), "Make the edge on the x-axis a Symmetry boundary: it is the axis of the round body.", b.id));
            }
        }
    }
    for b in m.boundaries.iter().filter(|b| b.edges.is_empty() && !caps.contains(&b.id)) {
        out.push(issue("warning", format!("\"{}\" is not on any edge.", b.name), "Pick its edges in the view, or delete it.", b.id));
    }
    for b in m.boundaries.iter().filter(used) {
        let shapes: Vec<Option<&Shape>> = b.edges.iter().map(|e| m.shape(e.shape)).collect();
        match &b.kind {
            BcKind::Inlet { speed, profile, rate, formula, .. } => {
                if *profile != Profile::Formula && *profile != Profile::Table && rate.unwrap_or(*speed) == 0.0 {
                    out.push(issue("warning", format!("Inlet \"{}\" has zero speed.", b.name), "Give it a speed or a flow rate, or make it a wall.", b.id));
                }
                if matches!(profile, Profile::Formula | Profile::Table) && !b.edges.iter().zip(&shapes).all(|(e, s)| s.is_some_and(|s| s.geom.straight(e.edge as usize))) {
                    out.push(issue("error", format!("Inlet \"{}\" takes its profile from a formula or table but has a curved edge.", b.name), "Use straight edges for it: the position s runs from 0 to 1 along each one.", b.id));
                }
                if *profile == Profile::Formula {
                    if let (Some(e), Some(Some(s))) = (b.edges.first(), shapes.first()) {
                        let (p, _) = s.geom.edge_ends(e.edge as usize);
                        if let Err(err) = flow_core::params::eval_at(formula, &m.params, 0.5, p, 0.0) {
                            out.push(issue("error", format!("The formula of inlet \"{}\" cannot be used: {err}", b.name), "Write it with s (0 to 1 along the edge), x, y, numbers and the model's parameters.", b.id));
                        }
                    }
                }
                if matches!(profile, Profile::Parabolic | Profile::Duct) && !(b.edges.len() == 1 && shapes[0].is_some_and(|s| s.geom.straight(b.edges[0].edge as usize))) {
                    out.push(issue("error", format!("Inlet \"{}\" has a fully developed profile but is not one straight edge.", b.name), "Use one straight edge for it, or choose a uniform profile.", b.id));
                }
                if m.physics.heat && !matches!(b.heat, HeatBc::Temperature { .. }) {
                    out.push(issue("error", format!("Inlet \"{}\" needs a temperature: heat is on, and the fluid coming in must have one.", b.name), "Set the inlet's temperature in its Heat settings.", b.id));
                }
            }
            BcKind::PressureInlet { .. } => {
                if m.physics.heat && !matches!(b.heat, HeatBc::Temperature { .. }) {
                    out.push(issue("error", format!("Pressure inlet \"{}\" needs a temperature: heat is on, and the fluid coming in must have one.", b.name), "Set the inlet's temperature in its Heat settings.", b.id));
                }
            }
            BcKind::Periodic { partner, .. } => {
                let straight = |bd: &Boundary| bd.edges.iter().all(|e| m.shape(e.shape).is_some_and(|s| s.geom.straight(e.edge as usize)));
                let len = |bd: &Boundary| bd.edges.iter().filter_map(|e| m.shape(e.shape).map(|s| flow_core::numbers::edge_length(&s.geom, e.edge as usize))).sum::<f64>();
                match m.boundary(*partner) {
                    Some(p) if matches!(p.kind, BcKind::Periodic { partner: back, .. } if back == b.id) => {
                        if !straight(b) || !straight(p) {
                            out.push(issue("error", format!("Periodic \"{}\" and \"{}\" must be straight edges.", b.name, p.name), "Use straight edges, one a shifted copy of the other.", b.id));
                        } else if (len(b) - len(p)).abs() > 1e-6 * len(b).max(len(p)) {
                            out.push(issue("error", format!("Periodic \"{}\" and \"{}\" are not the same length.", b.name, p.name), "A repeating section needs the edge where the flow leaves to be a shifted copy of the edge where it comes in.", b.id));
                        }
                    }
                    _ => out.push(issue("error", format!("Periodic \"{}\" has no partner that repeats it.", b.name), "Choose the boundary it repeats; both must be periodic, each naming the other.", b.id)),
                }
            }
            _ => {}
        }
        if !m.physics.heat && b.heat != HeatBc::Insulated {
            out.push(issue("error", format!("\"{}\" has a temperature or heat flux set, but heat is off.", b.name), "Turn heat on (Physics › Heat), or set the boundary back to insulated.", b.id));
        }
    }
    if m.physics.heat {
        let fixed = m.boundaries.iter().filter(used).any(|b| matches!(b.heat, HeatBc::Temperature { .. } | HeatBc::Convective { .. }));
        if !fixed {
            out.push(issue("error", "Heat is on but no boundary has a temperature, so the temperature level is not set.", "Give at least one boundary a temperature, or a heat-transfer coefficient to the outside.", 0));
        }
        if m.physics.buoyancy {
            if m.physics.gravity == [0.0, 0.0] {
                out.push(issue("error", "Buoyancy is on but gravity is zero.", "Set gravity in Physics (9.81 m/s² downwards on Earth).", 0));
            }
            if m.fluid.beta == 0.0 {
                out.push(issue("warning", "Buoyancy is on but the fluid's expansion coefficient is zero, so warm fluid will not rise.", "Set the expansion coefficient of the fluid.", 0));
            }
        }
    }
    // 0.2.15: the Spalart–Allmaras model, for steady plane flow of a fluid of constant viscosity.
    let sa = m.physics.turbulence.on();
    if sa {
        let not_yet = |what: &str, fix: &str| issue("error", format!("{what} with the turbulence model come in a later release."), fix, 0);
        if m.physics.heat { out.push(not_yet("Heat and temperature", "Turn heat off (Physics › Heat), or choose Physics › Turbulence › Laminar.")); }
        if m.solver.time.on { out.push(not_yet("Flows in time", "Turn time off (Solve › Time) to solve the steady turbulent flow, or choose Laminar.")); }
        if m.physics.axisymmetric { out.push(not_yet("Axisymmetric (round) models", "Turn axisymmetric off (Physics), or choose Physics › Turbulence › Laminar.")); }
        if m.three.is_some() { out.push(not_yet("3D models", "Choose Geometry › 2D Only, or Physics › Turbulence › Laminar.")); }
        if !m.fluid.viscosity.is_newtonian() || m.fluid.mu_follows_t { out.push(not_yet("Fluids whose viscosity changes with the shear rate or the temperature", "Use a fluid of constant viscosity (Physics › Fluid), or choose Laminar.")); }
        if m.shapes.iter().any(|s| s.solid.is_some()) { out.push(not_yet("Solid parts", "Make the solid parts holes, or choose Laminar.")); }
        if m.solver.external != External::Own { out.push(issue("error", "The turbulence model is solved by Datum Flow's own solver only: the outside solvers are given laminar cases.", "Choose Solve › Solver › Datum Flow, or Physics › Turbulence › Laminar.", 0)); }
        if !m.boundaries.iter().filter(used).any(|b| matches!(b.kind, BcKind::Wall { .. })) {
            out.push(issue("error", "The turbulence model needs a wall: without one there is no turbulence for it to make.", "Make at least one edge a wall, or choose Physics › Turbulence › Laminar.", 0));
        }
        if m.solver.supg && m.three.is_none() {
            out.push(issue("warning", "Streamline stabilisation of the flow is left off with the turbulence model (its own equation is always stabilised).", "Untick it under Solver settings, or leave it: the model solves without it.", 0));
        }
        if n.turbulent().is_none() && n.speed > 0.0 {
            out.push(issue("warning", format!("Re ≈ {}: this flow is probably laminar, but the Spalart–Allmaras model treats it as turbulent everywhere.", flow_core::units::num(n.re, 2).replace("e", " × 10^")), "Choose Physics › Turbulence › Laminar for a laminar flow; the model is meant for fully turbulent flow.", 0));
        }
        if let Some(g) = mesh {
            if let Some((yplus, first)) = first_cell(m, g, &n) {
                if yplus > 5.0 {
                    out.push(issue("warning", format!("The cells at the walls are thick for the turbulence model: the first nodes sit at y⁺ ≈ {} (estimated from a flat plate's friction); it is meant for y⁺ about 1.", flow_core::units::num(yplus, 2)), &format!("Turn on boundary layers (Mesh › Boundary layers) with the first layer about {} m thick, or the walls' friction and the flow near them will be off.", flow_core::units::num(first, 2)), 0));
                }
            }
        }
    }
    if sa {
        // The turbulence model is on: a high Reynolds number is what it is for.
    } else if let Some(t) = n.turbulent() {
        if m.solver.allow_turbulent {
            out.push(issue("warning", t, "\"Solve anyway\" is on: the laminar answer may not be what really happens.", 0));
        } else {
            out.push(issue("error", t, "Choose a turbulence model (Physics › Turbulence › Spalart–Allmaras), lower the speed or the size, or tick Solve › Solve Anyway to see the laminar answer.", 0));
        }
    } else if n.through && n.re > 2300.0 {
        out.push(issue("warning", format!("Re ≈ {:.0}: this flow is close to turbulent and may not settle to a steady answer.", n.re), "Treat the result with care; a finer mesh helps the solver.", 0));
    } else if n.ra > 1e8 {
        out.push(issue("warning", format!("Ra ≈ {:.1e}: this natural convection is close to turbulent and may not settle to a steady answer.", n.ra), "Treat the result with care; refine the mesh at the walls.", 0));
    }
    // A mesh too coarse for the speed: the element Reynolds number.
    if let Some(g) = mesh {
        let cell = m.fluid.rho * n.speed * g.quality.edges[1] / m.fluid.mu;
        if cell > 60.0 && !sa {
            out.push(issue("warning", format!("The mesh is coarse for this speed (about {cell:.0} for the Reynolds number of one element).", ), "If the solve struggles or the result looks wavy, use a smaller element size or more refinement at walls.", 0));
        }
        if g.quality.min_angle < 12.0 {
            out.push(issue("warning", format!("The mesh has thin triangles (smallest angle {:.0}°).", g.quality.min_angle), "Look at Mesh › Quality; a smaller size near the worst place usually fixes it.", 0));
        }
    }
    if !blocked(&out) {
        out.insert(0, issue("ok", if mesh.is_some() { "Ready to solve." } else { "The setup is complete." }, "", 0));
    }
    out
}

/// The y⁺ of the first nodes off the walls (the largest over the wall elements), estimated from
/// the turbulent flat plate's friction cf ≈ 0.027 Re^(−1/7) at the model's Reynolds number (the
/// power law of White's textbooks; an estimate for the advice only), and the first layer's thickness that would put them at y⁺ = 1.
/// The first node is the midside node, half an element's height from the wall.
pub fn first_cell(m: &Model, g: &Mesh, n: &flow_core::numbers::Numbers) -> Option<(f64, f64)> {
    if n.speed <= 0.0 || n.re <= 0.0 || n.nu <= 0.0 {
        return None;
    }
    let cf = 0.027 * n.re.max(1e3).powf(-1.0 / 7.0);
    let ut = n.speed * (0.5 * cf).sqrt();
    let mut owner: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
    for (k, t) in g.tris.iter().enumerate() {
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            owner.insert((a.min(b), a.max(b)), k);
        }
    }
    let mut worst = 0.0f64;
    for e in &g.edges {
        if !m.boundary(e.boundary).is_some_and(|b| matches!(b.kind, BcKind::Wall { .. })) {
            continue;
        }
        let (a, b) = (e.n[0], e.n[2]);
        let Some(&k) = owner.get(&(a.min(b), a.max(b))) else { continue };
        let t = g.tris[k];
        let Some(&c) = t[..3].iter().find(|c| **c != a && **c != b) else { continue };
        let (p, q, r) = (g.nodes[a as usize], g.nodes[b as usize], g.nodes[c as usize]);
        let len = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-300);
        let height = ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])).abs() / len;
        worst = worst.max(0.5 * height * ut / n.nu);
    }
    (worst > 0.0).then_some((worst, 2.0 * n.nu / ut))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::examples::*;

    fn errors(m: &Model) -> Vec<String> {
        check(m, None).into_iter().filter(|i| i.level == "error").map(|i| i.text).collect()
    }

    #[test]
    fn every_example_is_ready_to_solve() {
        for (id, title, _) in EXAMPLES {
            if id == "empty" { continue; }
            let m = example(id).unwrap();
            let g = crate::mesh(&m).unwrap();
            if m.three.is_some() {
                // A 3D model (0.2.12) is checked without the 2D mesh; the engine adds its 3D mesh's checks.
                let c = check(&m, None);
                assert!(c[0].level == "ok" && c.iter().all(|i| i.level != "error"), "{title}: {c:?}");
                let mut h = m.clone();
                h.physics.heat = true;
                assert!(check(&h, None).iter().any(|i| i.level == "error" && i.text.contains("in 3D come in a later release")), "{title}");
                continue;
            }
            let c = check(&m, Some(&g));
            assert!(c[0].level == "ok" && c[0].text == "Ready to solve.", "{title}: {c:?}");
            assert!(c.iter().all(|i| i.level != "error"), "{title}: {c:?}");
        }
    }

    #[test]
    fn the_wizard_refuses_and_says_why() {
        // No outlet.
        let mut m = channel();
        m.boundaries[1].kind = BcKind::Wall { u: [0.0; 2] };
        assert!(errors(&m).iter().any(|e| e.contains("no outlet")));
        // An edge with no boundary, named.
        let mut m = channel();
        m.boundaries[2].edges.pop();
        let e = errors(&m);
        assert!(e.iter().any(|e| e.contains("1 edge has no boundary") && e.contains("\"Top\"")), "{e:?}");
        // With a mesh, an edge buried inside the region is not asked for.
        let mut m = channel();
        m.shapes.push(Shape { id: 9, name: "Extra".into(), geom: Geom::rect(0.02, 0.002, 0.03, 0.008), edges: vec![String::new(); 4], ..Default::default() });
        assert!(errors(&m).iter().any(|e| e.contains("4 edges have no boundary")));
        let g = crate::mesh(&m).unwrap();
        assert!(!blocked(&check(&m, Some(&g))));
        // Temperatures set but heat off.
        let mut m = heated_cavity(1e4);
        m.physics.heat = false;
        m.physics.buoyancy = false;
        let e = errors(&m);
        assert!(e.iter().any(|e| e.contains("heat is off")) && e.iter().any(|e| e.contains("Nothing drives")), "{e:?}");
        // Probably turbulent, in the brief's words; "solve anyway" turns it into a warning.
        let mut m = channel();
        m.boundaries[0].kind = BcKind::inlet(1.2, Profile::Parabolic);
        assert!(errors(&m).iter().any(|e| e.starts_with("Re ≈ 12000: this flow is probably turbulent; without a turbulence model it would be solved as laminar.")));
        m.solver.allow_turbulent = true;
        assert!(errors(&m).is_empty() && check(&m, None).iter().any(|i| i.level == "warning" && i.text.contains("probably turbulent")));
        // 0.2.15: with the Spalart–Allmaras model the same flow is not refused; a coarse wall
        // mesh is a warning that says how thin the first layer should be.
        m.solver.allow_turbulent = false;
        m.physics.turbulence.model = TurbModel::SpalartAllmaras;
        let g = crate::mesh(&m).unwrap();
        let found = check(&m, Some(&g));
        assert!(!blocked(&found), "{found:?}");
        let yplus = found.iter().find(|i| i.text.contains("y⁺")).expect("the first cells are too thick");
        assert!(yplus.level == "warning" && yplus.fix.contains("Boundary layers"), "{yplus:?}");
        // What the model cannot do yet is refused, saying why.
        m.physics.heat = true;
        m.solver.time.on = true;
        let e = errors(&m);
        assert!(e.iter().any(|t| t.starts_with("Heat and temperature with the turbulence model")) && e.iter().any(|t| t.starts_with("Flows in time with the turbulence model")), "{e:?}");
        // A slow flow with the model on is a warning, not an error.
        let mut slow = flow_core::examples::channel();
        slow.physics.turbulence.model = TurbModel::SpalartAllmaras;
        assert!(errors(&slow).is_empty() && check(&slow, None).iter().any(|i| i.level == "warning" && i.text.contains("probably laminar")));
        // Heat on with no temperature anywhere; an inlet without one.
        let mut m = heatsink();
        m.boundaries[0].heat = HeatBc::Insulated;
        assert!(errors(&m).iter().any(|e| e.contains("Inlet \"Inlet\" needs a temperature")));
        m.boundaries[2].heat = HeatBc::Insulated;
        assert!(errors(&m).iter().any(|e| e.contains("no boundary has a temperature")));
        // A parabolic inlet over two edges; zero gravity with buoyancy.
        let mut m = step(100.0);
        m.boundaries[0].edges.push(EdgeRef { shape: 1, edge: 4 });
        m.boundaries[2].edges.retain(|e| e.edge != 4);
        assert!(errors(&m).iter().any(|e| e.contains("not one straight edge")));
        // A curved symmetry (slip) edge is allowed now; a periodic edge needs its partner.
        let mut m = cylinder();
        m.boundaries[3].kind = BcKind::Symmetry;
        assert!(!errors(&m).iter().any(|e| e.contains("Symmetry")), "{:?}", errors(&m));
        m.boundaries[3].kind = BcKind::Periodic { partner: 999, pressure_drop: 0.0 };
        assert!(errors(&m).iter().any(|e| e.contains("has no partner")));
        let mut m = heated_cavity(1e4);
        m.physics.gravity = [0.0, 0.0];
        assert!(errors(&m).iter().any(|e| e.contains("gravity is zero")));
        // A broken drawing is the only thing reported.
        let mut m = cavity(100.0);
        m.shapes.clear();
        let c = check(&m, None);
        assert!(c.len() == 1 && c[0].level == "error" && c[0].text.contains("nothing to mesh"));
    }
}
