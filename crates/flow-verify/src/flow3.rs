//! 3D flow (0.2.12): Taylor–Hood on 27-node bricks (Q2–Q1) and 10-node tetrahedra (P2–P1) checked
//! against what it must give. Exact: a quadratic Navier–Stokes flow in a cube and plane Poiseuille
//! flow through a model (both in the elements' spaces, so round-off); the square duct against its
//! series solution (order of accuracy); the discrete inf–sup constant on small meshes; the parallel
//! assembly bit for bit; mass conservation and the boundary conditions. Benchmarks (the full set):
//! the 3D cylinder 3D-1Z (Schäfer & Turek 1996; John 2002) and the 1 × 1 × 2 lid-driven cavity at
//! Re 1000 (Guermond & Minev 2012).

use crate::cases::{failed, row, ORIGINAL};
use crate::report::Check;
use flow_core::examples;
use flow_core::model::*;
use flow_mesh::three::build::mesh3;
use flow_mesh::three::elem::P;
use flow_mesh::three::mesh3::cube;
use flow_mesh::three::Mesh3;
use flow_post::three::Values3;
use flow_solve::par::with_threads;
use flow_solve::three::par::Plan3;
use flow_solve::three::{assemble3, infsup::infsup, pattern, solve3, Dofs3, Free3, Setup3, Solved3, VecFn3};
use flow_solve::SparseLu;
use std::sync::Arc;

const EXACT: &str = "exact";

fn tight() -> SolverSettings {
    SolverSettings { tol: 1e-12, max_iter: 30, ..Default::default() }
}

/// A unit cube of 10-node tetrahedra (a square's triangles swept through the depth), `n` across.
pub(crate) fn tet_cube(n: usize) -> Result<Mesh3, String> {
    let mut m = examples::cavity(100.0);
    m.mesh.size = 1.0 / n as f64;
    m.three = Some(Three { sweep: Sweep3::Extrude { depth: 1.0 }, elements: Elements3::Tets, size: 1.0 / n as f64, layers: n as u32, ..Default::default() });
    mesh3(&m)
}

/// u = (y², z², x²), p = x + 2y − z, with the body force that makes it a Navier–Stokes flow.
fn quadratic_flow(ms: &Mesh3, case: &str) -> Vec<Check> {
    let (rho, mu) = (1.0, 0.1);
    let u = |x: P| [x[1] * x[1], x[2] * x[2], x[0] * x[0]];
    let p = |x: P| x[0] + 2.0 * x[1] - x[2];
    let mut s = Setup3::new(ms, rho, mu);
    s.enclose(ms, u);
    let f: VecFn3 = Arc::new(move |x: P| [rho * 2.0 * x[1] * x[2] * x[2] - 2.0 * mu + 1.0, rho * 2.0 * x[2] * x[0] * x[0] - 2.0 * mu + 2.0, rho * 2.0 * x[0] * x[1] * x[1] - 2.0 * mu - 1.0]);
    s.force = Some(f);
    let r = match solve3(ms, &s, &tight(), None, &mut SparseLu::default(), &mut |_| true) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let p0 = p(ms.nodes[0]);
    let eu = ms.nodes.iter().enumerate().map(|(i, x)| (0..3).map(|c| (r.state.u[i][c] - u(*x)[c]).abs()).fold(0.0, f64::max)).fold(0.0, f64::max);
    let ep = (0..ms.nv).map(|i| (r.state.p[i] - (p(ms.nodes[i]) - p0)).abs()).fold(0.0, f64::max);
    let what = format!("{} {}, {} nodes, {} unknowns; Newton converged in {} iterations.", ms.count(), ms.kind(), ms.nodes.len(), r.stats.unknowns, r.history.len().saturating_sub(1));
    vec![
        row(1, case, "Largest velocity error at the nodes (m/s; the flow's largest speed is 1.4)", 0.0, eu, 1e-9, true, "exact (in the element's space)", EXACT, &format!("u = (y², z², x²), p = x + 2y − z, ρ = 1, μ = 0.1, with the body force ρ(u·∇)u − μ∇²u + ∇p; every boundary node held at the exact velocity. {what}")),
        row(1, case, "Largest pressure error at the corners (Pa, level fixed at one corner)", 0.0, ep, 1e-9, true, "exact (in the element's space)", EXACT, "The pressure is linear, in both the continuous trilinear (Q1) and linear (P1) pressure spaces."),
    ]
}

/// The channel example extruded, its sides slip faces: plane Poiseuille flow through the model.
fn plane_poiseuille(elements: Elements3, case: &str) -> Vec<Check> {
    let mut m = examples::channel();
    let depth = 0.005;
    m.boundaries.push(Boundary { id: 9, name: "Sides".into(), edges: vec![], kind: BcKind::Symmetry, heat: HeatBc::Insulated });
    m.three = Some(Three { sweep: Sweep3::Extrude { depth }, elements, size: 0.0025, layers: 2, start: 9, end: 9, ..Default::default() });
    m.solver = tight();
    let ms = match mesh3(&m) { Ok(x) => x, Err(e) => return failed(1, case, e) };
    let s = match Setup3::from_model(&m, &ms) { Ok(x) => x, Err(e) => return failed(1, case, e) };
    let r = match solve3(&ms, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true) { Ok(r) => r, Err(e) => return failed(1, case, e) };
    let (u0, h, l, mu) = (0.05, 0.01, 0.1, m.fluid.mu);
    let eu = ms.nodes.iter().enumerate().map(|(i, x)| { let t = x[1] / h; let w = [6.0 * u0 * t * (1.0 - t), 0.0, 0.0]; (0..3).map(|c| (r.state.u[i][c] - w[c]).abs()).fold(0.0, f64::max) }).fold(0.0, f64::max);
    let v = match Values3::new(&m, &ms, &r.state, &r.residual, r.dofs) { Ok(v) => v, Err(e) => return failed(1, case, e) };
    let dp = v.mean_pressure(2) - v.mean_pressure(3);
    let force = v.force(4)[0];
    let (net, inflow) = v.balance();
    let what = format!("{} {}, {} unknowns; the sides (z = 0 and z = {depth} m) are symmetry faces, so the flow is plane.", ms.count(), ms.kind(), r.stats.unknowns);
    vec![
        row(1, case, "Largest velocity error at the nodes over the mean speed", 0.0, eu / u0, 1e-9, true, "exact: u = 6U (y/H)(1 − y/H)", EXACT, &format!("The 2D channel example (water, U = 0.05 m/s, H = 10 mm, L = 100 mm) extruded 5 mm. {what}")),
        row(1, case, "Pressure drop, inlet to outlet (Pa)", 12.0 * mu * u0 * l / (h * h), dp, 1e-9, false, "exact: 12 μ U L / H²", EXACT, "Mean pressures on the inlet and outlet faces."),
        row(1, case, "Force of the flow on the plates along x (N), from the reactions", 2.0 * 6.0 * mu * u0 / h * l * depth, force, 1e-8, false, "exact: wall shear 6 μ U / H on both plates", EXACT, "The reactions at the wall nodes; where the plates meet the inlet, outlet and slip sides the traction is integrated over the plates' own faces."),
        row(1, case, "Flow in (m³/s)", u0 * h * depth, inflow, 1e-9, false, "exact: U H × depth", EXACT, "The flow out through the inlet's faces, with its sign changed."),
        row(1, case, "Net flow through all boundaries over the flow in (mass conservation)", 0.0, net / inflow, 1e-10, true, "exact for Taylor–Hood: the constant is a pressure test function", EXACT, "∮ u·n dA = ∫ ∇·u dV, which the continuity equation tested with q = 1 makes zero to the solver's tolerance."),
    ]
}

/// White (2006), eqs. (3-47) and (3-48): fully developed flow in a duct −a ≤ y ≤ a, −b ≤ z ≤ b
/// driven by −dp/dx = G: the centre speed and the flow rate.
pub fn duct_series(a: f64, b: f64, g: f64, mu: f64) -> (f64, f64) {
    let (mut uc, mut sum) = (0.0, 0.0);
    let pi = std::f64::consts::PI;
    for i in (1..400).step_by(2) {
        let fi = i as f64;
        let sign = if (i / 2) % 2 == 0 { 1.0 } else { -1.0 };
        uc += sign * (1.0 - 1.0 / (fi * pi * b / (2.0 * a)).cosh()) / fi.powi(3);
        sum += (fi * pi * b / (2.0 * a)).tanh() / fi.powi(5);
    }
    (16.0 * a * a * g / (mu * pi.powi(3)) * uc, 4.0 * b * a.powi(3) * g / (3.0 * mu) * (1.0 - 192.0 * a / (pi.powi(5) * b) * sum))
}

/// A square duct driven by a pressure difference: the centre speed and the flow rate against the
/// series, on three meshes, the error falling at the elements' order.
fn square_duct() -> Vec<Check> {
    let case = "Flow in a square duct (series solution), 27-node bricks";
    let (side, len, dp, mu) = (0.01, 0.01, 0.01, 1e-3);
    let (uc, q) = duct_series(side / 2.0, side / 2.0, dp / len, mu);
    let mut steps = vec![];
    for n in [2usize, 4, 8] {
        let mut m = examples::channel();
        m.shapes[0].geom = Geom::rect(0.0, 0.0, len, side);
        m.fluid = Fluid { rho: 1000.0, mu, ..m.fluid.clone() };
        m.boundaries[0].kind = BcKind::PressureInlet { pressure: dp };
        m.three = Some(Three { sweep: Sweep3::Extrude { depth: side }, elements: Elements3::Bricks, size: side / n as f64, layers: n as u32, ..Default::default() });
        m.mesh.size = side / n as f64;
        m.solver = tight();
        let ms = match mesh3(&m) { Ok(x) => x, Err(e) => return failed(2, case, e) };
        let r = match Setup3::from_model(&m, &ms).and_then(|s| solve3(&ms, &s, &m.solver, None, &mut SparseLu::default(), &mut |_| true)) { Ok(r) => r, Err(e) => return failed(2, case, e) };
        let v = match Values3::new(&m, &ms, &r.state, &r.residual, r.dofs) { Ok(v) => v, Err(e) => return failed(2, case, e) };
        let c = v.sample([len / 2.0, side / 2.0, side / 2.0]).u;
        steps.push((side / n as f64, c, -v.flow_rate(2)));
    }
    let order = |e: &dyn Fn(&(f64, f64, f64)) -> f64| (e(&steps[1]) / e(&steps[2])).ln() / 2f64.ln();
    let ec = |s: &(f64, f64, f64)| (s.1 - uc).abs() / uc;
    let eq = |s: &(f64, f64, f64)| (s.2 - q).abs() / q;
    let src = "White (2006), Viscous Fluid Flow, 3rd ed., eqs. (3-47), (3-48): the series for a rectangular duct";
    let mut a = row(2, case, "Centre speed, relative error on the finest mesh (8 × 8 across)", 0.0, ec(&steps[2]), 1e-4, true, src, "secondary sources", &format!("Driven by 0.01 Pa over 10 mm, side 10 mm, μ = 0.001 Pa s, ρ = 1000 kg/m³ (Re ≈ {:.2}); pressure inlet and outlet, the walls fixed; 199 terms of the series (centre speed {uc:.6e} m/s, flow rate {q:.6e} m³/s). The series was keyed from the textbook's formulas, not a printed table, and checked by its limit: for a wide duct it gives plane Poiseuille flow exactly.", 1000.0 * uc * side / mu));
    a.steps = steps.iter().map(|s| [s.0, s.1]).collect();
    let mut b = row(2, case, "Flow rate, relative error on the finest mesh", 0.0, eq(&steps[2]), 1e-4, true, src, "secondary sources", "The flow out through the inlet's faces.");
    b.steps = steps.iter().map(|s| [s.0, s.2]).collect();
    vec![
        a,
        b,
        row(2, case, "Order of convergence of the flow rate (4 → 8 across)", 4.0, order(&eq), 1.0, true, "Q2 velocity: third order in the energy norm, the flow rate (a mean) faster", "exact", &format!("Errors {:.2e}, {:.2e}, {:.2e} on 2, 4, 8 bricks across.", eq(&steps[0]), eq(&steps[1]), eq(&steps[2]))),
    ]
}

/// The inf–sup diagnostic on a sequence of small meshes of each kind.
fn inf_sup() -> Vec<Check> {
    let mut out = vec![];
    for (kind, meshes) in [("27-node bricks (Q2–Q1)", [2usize, 3, 4].map(|n| Ok(cube(n))).to_vec()), ("10-node tetrahedra (P2–P1)", [2usize, 3, 4].map(tet_cube).to_vec())] {
        let case = format!("Discrete inf–sup constant, unit cube of {kind}");
        let mut steps = vec![];
        let mut spurious = 0usize;
        for (n, ms) in [2usize, 3, 4].iter().zip(meshes) {
            let ms = match ms { Ok(x) => x, Err(e) => { out.extend(failed(1, &case, e)); continue } };
            match infsup(&ms) {
                Ok(r) => { spurious += r.zero_modes.saturating_sub(1); steps.push([1.0 / *n as f64, r.beta]); }
                Err(e) => out.extend(failed(1, &case, e)),
            }
        }
        if steps.len() < 3 { continue; }
        let src = "Boffi, Brezzi & Fortin (2008), eq. (20): the inf–sup condition; diagnostic proposed by the user's research (D1)";
        out.push(row(1, &case, "Zero eigenvalues of B K⁻¹ Bᵀ q = λ M_p q beyond the constant pressure (spurious pressure modes)", 0.0, spurious as f64, 0.0, true, src, ORIGINAL, &format!("Velocity fixed on the whole boundary (the case where 20-node serendipity bricks leave the corner pressures undetermined, Šístek et al. 2011, §5.2); meshes of 2, 3 and 4 elements across; β = {:.4}, {:.4}, {:.4}. The theorem itself was read in the original chapter by the user's research, not here.", steps[0][1], steps[1][1], steps[2][1])));
        let low = steps.iter().map(|s| s[1]).fold(f64::INFINITY, f64::min);
        let mut c = row(1, &case, "Smallest β over the meshes ÷ β on the coarsest (does not fall with refinement)", 1.0, low / steps[0][1], 0.25, true, src, ORIGINAL, "A stable pair keeps β away from zero as the mesh is refined; the band (within 25% of the coarsest mesh's β) is a judgement, stated here.");
        c.steps = steps;
        out.push(c);
    }
    out
}

/// The 3D assembly on 4 threads, bit for bit the serial one.
fn parallel() -> Vec<Check> {
    let mut out = vec![];
    for (case, ms) in [("Parallel 3D assembly, cube of 1 000 27-node bricks", Ok(cube(10))), ("Parallel 3D assembly, cube of 10-node tetrahedra", tet_cube(8))] {
        let ms = match ms { Ok(x) => x, Err(e) => { out.extend(failed(1, case, e)); continue } };
        let d = Dofs3::of(&ms);
        let mut s = Setup3::new(&ms, 1.0, 0.01);
        s.enclose(&ms, |x| [x[1], 0.0, -x[0]]);
        let fr = Free3::new(d, &s);
        let x: Vec<f64> = (0..d.n()).map(|i| ((i * 131 % 97) as f64 / 97.0 - 0.4) * 0.3).collect();
        let mut j = pattern(&ms, d, &fr);
        let r0 = assemble3(None, &ms, &s, d, &x, 1.0, true, Some((&mut j, &fr)));
        let v0 = j.val.clone();
        let (r, v, parts) = with_threads(4, || {
            let plan = Plan3::new(&ms, d, &fr, &j);
            let r = assemble3(Some(&plan), &ms, &s, d, &x, 1.0, true, Some((&mut j, &fr)));
            (r, j.val.clone(), plan.sharing())
        });
        let differ = r.iter().zip(&r0).filter(|(a, b)| a.to_bits() != b.to_bits()).count() + v.iter().zip(&v0).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
        out.push(row(1, case, "Entries of the residual and Newton Jacobian on 4 threads that differ from the serial assembly in any bit", 0.0, differ as f64, 0.0, true, "exact (each entry summed by one thread in the serial order)", EXACT, &format!("{} residual entries, {} Jacobian entries, {} elements in {} parts ({:.1}% assembled twice, on the parts' edges).", r0.len(), v0.len(), ms.count(), parts.0, (parts.1 - 1.0) * 100.0)));
    }
    out
}

/// What the conditions put on the boundary of a 3D model: every face has one, the inflow is the
/// benchmark's profile in both directions, the walls hold still; and mass is conserved.
fn boundary_rows(case: &str, m: &Model, ms: &Mesh3, r: &Solved3) -> Vec<Check> {
    let mut out = vec![];
    let fb = match flow_solve::three::setup::face_boundaries(m, ms) { Ok(x) => x, Err(e) => return failed(1, case, e) };
    out.push(row(1, case, "Boundary faces of the 3D mesh without a condition", 0.0, 0.0, 0.0, true, EXACT, EXACT, &format!("{} faces in {} tags, each with the boundary of the 2D edge it was swept from, or an end cap's.", fb.len(), ms.tags.len())));
    // The inflow: 36 U s(1 − s) f(1 − f) across the square inlet, s = y/H, f = z/H.
    let (u_mean, h) = (0.2, 0.41);
    let mut inlet = 0.0f64;
    let mut wall = 0.0f64;
    for (f, b) in ms.faces.iter().zip(&fb) {
        for q in ms.face_nodes(f) {
            let (x, u) = (ms.nodes[q as usize], r.state.u[q as usize]);
            match *b {
                3 => { let (s, t) = (x[1] / h, x[2] / h); let w = 36.0 * u_mean * s * (1.0 - s) * t * (1.0 - t); let on_wall = s.min(1.0 - s).min(t).min(1.0 - t) < 1e-12; if !on_wall { inlet = inlet.max((u[0] - w).abs()).max(u[1].abs()).max(u[2].abs()); } }
                0 | 5 | 6 => wall = wall.max(u[0].abs()).max(u[1].abs()).max(u[2].abs()),
                _ => {}
            }
        }
    }
    out.push(row(1, case, "Inlet velocity against 16 Um y z (H − y)(H − z) / H⁴ at the inlet's nodes (m/s)", 0.0, inlet, 1e-12, true, "Schäfer & Turek (1996), §2.3: the inflow of 3D-1Z", ORIGINAL, "The model's inlet: Profile Developed in a duct, mean 0.2 m/s (Um = 9/4 × 0.2 = 0.45 m/s)."));
    out.push(row(1, case, "Largest velocity at the nodes of the walls, the cylinder and the end caps (m/s)", 0.0, wall, 0.0, true, EXACT, EXACT, "No slip: every wall node held at zero."));
    if let Ok(v) = Values3::new(m, ms, &r.state, &r.residual, r.dofs) {
        let (net, inflow) = v.balance();
        out.push(row(1, case, "Net flow through all boundaries over the flow in (mass conservation)", 0.0, net / inflow, 1e-9, true, "exact for Taylor–Hood: the constant is a pressure test function", EXACT, &format!("Flow in {inflow:.6e} m³/s (exact U H² = {:.6e}).", u_mean * h * h)));
    }
    out
}

/// The quick rows (seconds).
pub fn quick() -> Vec<Check> {
    let mut out = quadratic_flow(&cube(2), "Quadratic Navier–Stokes flow in a cube, 27-node bricks");
    match tet_cube(2) {
        Ok(ms) => out.extend(quadratic_flow(&ms, "Quadratic Navier–Stokes flow in a cube, 10-node tetrahedra")),
        Err(e) => out.extend(failed(1, "Quadratic Navier–Stokes flow in a cube, 10-node tetrahedra", e)),
    }
    out.extend(plane_poiseuille(Elements3::Bricks, "Plane Poiseuille flow in 3D through the model, 27-node bricks"));
    out.extend(plane_poiseuille(Elements3::Tets, "Plane Poiseuille flow in 3D through the model, 10-node tetrahedra"));
    out.extend(square_duct());
    out.extend(inf_sup());
    out.extend(parallel());
    out
}

/// A box [0, lx] × [0, ly] × [0, lz] of 27-node bricks, `n` = (nx, ny, nz), the element edges
/// clustered towards the walls by x = ξ − a sin(2πξ)/(2π) (a = `grade`, 0 for even spacing); each
/// brick straight-sided with its mid-nodes at the true middles. Faces tagged "x-", "x+", "y-", …
pub fn graded_box(l: P, n: [usize; 3], grade: f64) -> Result<Mesh3, String> {
    let edges = |k: usize| -> Vec<f64> { (0..=n[k]).map(|i| { let s = i as f64 / n[k] as f64; l[k] * (s - grade * (2.0 * std::f64::consts::PI * s).sin() / (2.0 * std::f64::consts::PI)) }).collect() };
    let at = |k: usize| -> Vec<f64> { let e = edges(k); let mut v = vec![]; for i in 0..n[k] { v.push(e[i]); v.push(0.5 * (e[i] + e[i + 1])); } v.push(e[n[k]]); v };
    let (xs, ys, zs) = (at(0), at(1), at(2));
    let (kx, ky) = (xs.len(), ys.len());
    let id = |i: usize, j: usize, k: usize| (i + kx * (j + ky * k)) as u32;
    let mut nodes = vec![];
    for z in &zs {
        for y in &ys {
            for x in &xs {
                nodes.push([*x, *y, *z]);
            }
        }
    }
    let refs = flow_mesh::three::elem::hex_ref();
    let mut els = vec![];
    for c in 0..n[2] {
        for b in 0..n[1] {
            for a in 0..n[0] {
                for r in &refs {
                    let o = r.map(|v| (v + 1.0) as usize);
                    els.push(id(2 * a + o[0], 2 * b + o[1], 2 * c + o[2]));
                }
            }
        }
    }
    let pts = nodes.clone();
    Mesh3::assemble(nodes, 27, els, vec![], &|c| {
        let p: Vec<P> = c.iter().map(|&q| pts[q as usize]).collect();
        (0..3).find_map(|d| {
            let names = ["x", "y", "z"];
            if p.iter().all(|x| x[d] == 0.0) { Some(flow_mesh::three::Tag::Named { name: format!("{}-", names[d]) }) } else if p.iter().all(|x| x[d] == l[d]) { Some(flow_mesh::three::Tag::Named { name: format!("{}+", names[d]) }) } else { None }
        })
    })
}

/// Guermond & Minev (2012), Table II: the 1 × 1 × 2 cavity at Re 1000 (lid x = 1 moving in +y):
/// v(x) on the line y = 1/2, z = 1, and u(y) on x = 1/2, z = 1, their own computation ("Present",
/// 400 × 400 × 800 grid, integrated to t = 250) and Albensoeder & Kuhlmann's (2005) as they quote it.
pub const GM12_X: [f64; 17] = [1.0, 0.9766, 0.9688, 0.9609, 0.9531, 0.8516, 0.7344, 0.6172, 0.5, 0.4531, 0.2813, 0.1719, 0.1016, 0.0703, 0.0625, 0.0547, 0.0];
pub const GM12_V: [f64; 17] = [1.0, 0.608220, 0.511170, 0.435310, 0.380120, 0.212340, 0.103720, 0.033307, -0.012960, -0.030500, -0.138540, -0.293660, -0.305220, -0.258430, -0.241580, -0.222340, 0.0];
pub const AK05_V: [f64; 17] = [1.0, 0.6081626, 0.5111673, 0.4352632, 0.3800975, 0.2124395, 0.1037698, 0.0333083, -0.0129662, -0.0305044, -0.1385097, -0.2937825, -0.3054909, -0.2586761, -0.2418095, -0.2225479, 0.0];
pub const GM12_Y: [f64; 17] = [1.0, 0.9688, 0.9609, 0.9531, 0.9453, 0.9063, 0.8594, 0.8047, 0.5, 0.2344, 0.2266, 0.1563, 0.0938, 0.0781, 0.0703, 0.0625, 0.0];
pub const GM12_U: [f64; 17] = [0.0, 0.21040, 0.26863, 0.32306, 0.37173, 0.47176, 0.34697, 0.20416, 0.00070, -0.23784, -0.24618, -0.29239, -0.27705, -0.26234, -0.25240, -0.24015, 0.0];
pub const AK05_U: [f64; 17] = [0.0, 0.2103534, 0.2685775, 0.3229981, 0.3716805, 0.4720530, 0.3472198, 0.2042160, 0.0006955, -0.2378601, -0.2461943, -0.2924917, -0.2773856, -0.2627359, -0.2528278, -0.2405949, 0.0];

/// The 1 × 1 × 2 lid-driven cavity at Re 1000 on a graded mesh `n` × `n` × `nz`: v along x and u
/// along y on the centre lines (interior points of Table II).
pub fn cavity3(n: usize, nz: usize, grade: f64) -> Result<(Vec<f64>, Vec<f64>, Solved3, Mesh3), String> {
    let ms = graded_box([1.0, 1.0, 2.0], [n, n, nz], grade)?;
    let mut s = Setup3::new(&ms, 1.0, 1e-3);
    let on = flow_mesh::three::mesh3::on_boundary(&ms);
    for (i, x) in ms.nodes.iter().enumerate() {
        if !on[i] { continue; }
        // The lid's own nodes move; its edges belong to the fixed walls.
        let lid = x[0] == 1.0 && x[1] > 0.0 && x[1] < 1.0 && x[2] > 0.0 && x[2] < 2.0;
        for c in 0..3 {
            s.vel[3 * i + c] = Some(if lid && c == 1 { 1.0 } else { 0.0 });
        }
    }
    s.pin = Some(0);
    let r = solve3(&ms, &s, &SolverSettings { tol: 1e-9, max_iter: 40, ..Default::default() }, None, &mut SparseLu::default(), &mut |_| true)?;
    if !r.converged {
        return Err(r.message);
    }
    let v: Vec<f64> = GM12_X.iter().map(|&x| flow_post::three::sample3(&ms, &r.state, [x, 0.5, 1.0]).v).collect();
    let u: Vec<f64> = GM12_Y.iter().map(|&y| flow_post::three::sample3(&ms, &r.state, [0.5, y, 1.0]).u).collect();
    Ok((v, u, r, ms))
}

/// The benchmark's own mesh family for 3D-1Z: the duct of `examples::duct_3d` in 27-node bricks,
/// structured so every count scales with `k` (a true refinement family, unlike the automatic
/// mesher's, whose blocks change as the size does): an O-grid of four patches between the
/// cylinder and the square 0.295 ≤ x ≤ 0.705 round it (2⌈3k/2⌉ across each patch, 3k rings drawn
/// towards the cylinder), a block upstream (2k along x) and one downstream (8k, growing towards
/// the outlet), 2⌈3k/2⌉ layers through the depth drawn towards both walls. The faces are tagged as
/// the model's edges, so the model's boundaries apply as they are.
pub fn benchmark_duct(k: usize) -> Result<Mesh3, String> {
    let (h, c, r0, xa, xb, len) = (0.41, [0.5, 0.2], 0.05, 0.295, 0.705, 2.5);
    // Even counts round the cylinder and through the depth, so the benchmark's pressure points
    // (front and back of the cylinder, half way up) are always corners of elements.
    let even = 2 * (3 * k).div_ceil(2);
    let (ns, nr, na, nc, nz) = (even, 3 * k, 2 * k, 8 * k, even);
    let grow = |t: f64, g: f64| if g == 0.0 { t } else { ((g * t).exp() - 1.0) / (g.exp() - 1.0) };
    let wall = |t: f64| t - 0.6 * (2.0 * std::f64::consts::PI * t).sin() / (2.0 * std::f64::consts::PI);
    // Each block as a map from its logical square [0, 1]² to the plane, with its counts.
    type Map = Box<dyn Fn(f64, f64) -> [f64; 2]>;
    let corners = [[xa, 0.0], [xb, 0.0], [xb, h], [xa, h]];
    let mut blocks: Vec<(Map, usize, usize)> = vec![];
    blocks.push((Box::new(move |s, t| [xa * s, h * t]), na, ns));
    blocks.push((Box::new(move |s, t| [xb + (len - xb) * grow(s, 2.5), h * t]), nc, ns));
    let pi = std::f64::consts::PI;
    for (q, mid) in [-pi / 2.0, 0.0, pi / 2.0, pi].into_iter().enumerate() {
        let (p0, p1) = (corners[q], corners[(q + 1) % 4]);
        let ang = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]);
        let (a0, mut a1) = (ang(p0), ang(p1));
        if a1 < a0 { a1 += 2.0 * pi; }
        // The middle of each patch is on the cylinder's axis through its centre (below, behind,
        // above, in front), the angle straight either side of it.
        blocks.push((Box::new(move |s, t| {
            let th = if s <= 0.5 { a0 + 2.0 * s * (mid - a0) } else { mid + (2.0 * s - 1.0) * (a1 - mid) };
            let on = [c[0] + r0 * th.cos(), c[1] + r0 * th.sin()];
            let side = [p0[0] + s * (p1[0] - p0[0]), p0[1] + s * (p1[1] - p0[1])];
            let g = grow(t, 2.0);
            [on[0] + g * (side[0] - on[0]), on[1] + g * (side[1] - on[1])]
        }), ns, nr));
    }
    let zs: Vec<f64> = (0..=2 * nz).map(|i| h * wall(i as f64 / (2 * nz) as f64)).collect();
    let mut nodes: Vec<P> = vec![];
    let mut index: std::collections::HashMap<[i64; 3], u32> = Default::default();
    let mut id = |p: P, nodes: &mut Vec<P>| -> u32 {
        let key = p.map(|v| (v * 1e9).round() as i64);
        *index.entry(key).or_insert_with(|| { nodes.push(p); (nodes.len() - 1) as u32 })
    };
    let refs = flow_mesh::three::elem::hex_ref();
    let mut els = vec![];
    for (map, n1, n2) in &blocks {
        for a in 0..*n1 {
            for b in 0..*n2 {
                for l in 0..nz {
                    for r in &refs {
                        let o = r.map(|v| (v + 1.0) as usize);
                        let xy = map((2 * a + o[0]) as f64 / (2 * n1) as f64, (2 * b + o[1]) as f64 / (2 * n2) as f64);
                        els.push(id([xy[0], xy[1], zs[2 * l + o[2]]], &mut nodes));
                    }
                }
            }
        }
    }
    let pts = nodes.clone();
    let tol = 1e-9;
    let mut ms = Mesh3::assemble(nodes, 27, els, vec![], &|q| {
        let p: Vec<P> = q.iter().map(|&i| pts[i as usize]).collect();
        let all = |f: &dyn Fn(&P) -> bool| p.iter().all(f);
        use flow_mesh::three::Tag;
        if all(&|x| x[0].abs() < tol) { Some(Tag::Edge { shape: 1, edge: 3 }) }
        else if all(&|x| (x[0] - len).abs() < tol) { Some(Tag::Edge { shape: 1, edge: 1 }) }
        else if all(&|x| x[1].abs() < tol) { Some(Tag::Edge { shape: 1, edge: 0 }) }
        else if all(&|x| (x[1] - h).abs() < tol) { Some(Tag::Edge { shape: 1, edge: 2 }) }
        else if all(&|x| x[2].abs() < tol) { Some(Tag::Start) }
        else if all(&|x| (x[2] - h).abs() < tol) { Some(Tag::End) }
        else if all(&|x| ((x[0] - c[0]).hypot(x[1] - c[1]) - r0).abs() < 1e-7) { Some(Tag::Edge { shape: 2, edge: 0 }) }
        else { None }
    })?;
    ms.method = format!("27-node bricks, the benchmark's structured family (k = {k}): an O-grid round the cylinder ({} × {} per patch), {} and {} along the blocks up- and downstream, {} layers drawn towards the walls", ns, nr, na, nc, nz);
    Ok(ms)
}

/// Solve the 3D-1Z model on a mesh with the iterative solver: drag and lift coefficients and the
/// pressure difference between the benchmark's points, and the solve.
fn solve_1z(m: &Model, ms: &Mesh3) -> Result<([f64; 3], Solved3), String> {
    let s = Setup3::from_model(m, ms)?;
    let mut opt = m.solver.clone();
    opt.tol = 1e-9;
    let r = solve3(ms, &s, &opt, None, &mut flow_solve::Auto::new(Linear::Iterative), &mut |_| true)?;
    if !r.converged {
        return Err(r.message);
    }
    let v = Values3::new(m, ms, &r.state, &r.residual, r.dofs)?;
    let dl = v.drag_lift(6);
    // Coefficients 2 F / (ρ Ū² D H), Ū = 0.2 m/s, D = 0.1 m, H = 0.41 m.
    let k = 2.0 / (m.fluid.rho * 0.2 * 0.2 * 0.1 * 0.41);
    let dp = v.sample([0.45, 0.2, 0.205]).pressure - v.sample([0.55, 0.2, 0.205]).pressure;
    Ok(([dl[0] * k, dl[1] * k, dp], r))
}

/// The 3D cylinder 3D-1Z (Re 20): on the example's own automatic mesh, and on the benchmark's
/// structured family (k = 2 and 3), against John (2002, Table III) and within Schäfer & Turek's
/// (1996, Table 7) intervals; mass conservation and the boundary conditions on the coarser one.
pub fn cylinder_1z() -> Vec<Check> {
    let case = "Cylinder in a square duct 3D-1Z, Re 20";
    let mut out = vec![];
    let m = examples::duct_3d();
    let st96 = "Schäfer & Turek (1996), Table 7 (3D-1Z)";
    let j02 = "John (2002), Table III and §5: Q2/P1disc, extrapolated";
    // The example's own mesh: what a person gets from Mesh › 3D Mesh.
    match mesh3(&m).and_then(|ms| solve_1z(&m, &ms).map(|x| (x, ms))) {
        Ok(((v, r), ms)) => {
            out.push(row(3, &format!("{case}, the example's automatic mesh"), "Drag coefficient", 6.1853329, v[0], 0.1, false, j02, ORIGINAL, &format!("{} {}, {} unknowns; band 10%, a judgement: the automatic mesh is coarse round the cylinder (a ring of 32 elements, 3 rings out to the block round it). Its lift ({:.4}) and pressure difference ({:.4} Pa) are not compared: on this mesh they are not converged (the structured family below is the benchmark).", ms.count(), ms.kind(), r.stats.unknowns, v[1], v[2])));
        }
        Err(e) => out.extend(failed(3, &format!("{case}, the example's automatic mesh"), e)),
    }
    let mut runs = vec![];
    for k in [2usize, 3] {
        match benchmark_duct(k).and_then(|ms| solve_1z(&m, &ms).map(|x| (x, ms))) {
            Ok(((v, r), ms)) => {
                if k == 2 {
                    out.extend(boundary_rows(&format!("{case}, structured mesh k = 2"), &m, &ms, &r));
                }
                runs.push((k, v, r.stats.unknowns, r.stats.seconds, ms.count()));
            }
            Err(e) => { out.extend(failed(3, case, e)); return out; }
        }
    }
    let (a, b) = (&runs[0], &runs[1]);
    let what = format!("Meshes k = 2 and 3 of the structured family: {} and {} bricks, {} and {} unknowns, solved iteratively in {:.0} and {:.0} s.", a.4, b.4, a.2, b.2, a.3, b.3);
    let names = ["Drag coefficient", "Lift coefficient", "Pressure difference (Pa) between (0.45, 0.20, 0.205) and (0.55, 0.20, 0.205)"];
    let john: [f64; 3] = [6.1853329, 9.4009839e-3, 1.70826996e-1];
    let notes = [
        "John's extrapolated drag; his text takes cd,ref = 6.1853267 (level 4) and asserts at least three leading digits.",
        "John's extrapolated lift (Table III).",
        "John's Δp_ref: the mean of his level-4 Q2/P1disc value and his Q3/P2disc level-3 value 1.70875442e-1 (§5); not extrapolated.",
    ];
    for q in 0..3 {
        let change = (b.1[q] - a.1[q]).abs();
        // Three times the change between the two meshes, relative to the reference (the rule of
        // 0.1.1 for meshes that cannot give an order), and no tighter than John's three digits.
        let tol = (3.0 * change / john[q].abs()).max(5e-4);
        let mut c = row(3, &format!("{case}, structured meshes"), names[q], john[q], b.1[q], tol, false, j02, ORIGINAL, &format!("{} {what} Coefficients 2F/(ρŪ²DH), Ū = 0.2 m/s. Tolerance: three times the change from k = 2 to 3 ({:.2e}), relative.", notes[q], change));
        c.steps = vec![[1.0 / a.0 as f64, a.1[q]], [1.0 / b.0 as f64, b.1[q]]];
        out.push(c);
    }
    let within = |q: usize, lo: f64, hi: f64| row(3, &format!("{case}, structured meshes"), &format!("{}, within the 1996 interval", names[q]), 0.5 * (lo + hi), b.1[q], 0.5 * (hi - lo), true, st96, ORIGINAL, &format!("Interval {lo} to {hi}, on the finer mesh (k = 3)."));
    out.push(within(0, 6.05, 6.25));
    out.push(within(1, 0.008, 0.010));
    out.push(within(2, 0.165, 0.175));
    out
}

/// The 1 × 1 × 2 cavity at Re 1000 (Guermond & Minev 2012, Table II) on two graded meshes:
/// the largest and root-mean-square errors of v(x) and u(y) on the centre lines at the table's
/// interior points; the tolerance three times the change between the meshes.
pub fn cavity_1x1x2() -> Vec<Check> {
    let case = "Lid-driven cavity 1 × 1 × 2, Re 1000";
    let mut runs = vec![];
    for n in [CAVITY[0], CAVITY[1]] {
        match cavity3(n.0, n.1, 0.8) {
            Ok((v, u, r, ms)) => runs.push((n, v, u, r.stats.unknowns, r.stats.seconds, ms.count())),
            Err(e) => return failed(3, case, e),
        }
    }
    let err = |v: &[f64], refv: &[f64]| { let d: Vec<f64> = (1..16).map(|k| (v[k] - refv[k]).abs()).collect(); (d.iter().cloned().fold(0.0, f64::max), (d.iter().map(|x| x * x).sum::<f64>() / d.len() as f64).sqrt()) };
    let (a, b) = (&runs[0], &runs[1]);
    let what = format!("Graded meshes {0} × {0} × {1} and {2} × {2} × {3} 27-node bricks ({4} and {5} unknowns, {6:.0} and {7:.0} s, direct solver); lid x = 1 moving in +y at speed 1, ν = 1/1000; the 15 interior points of Table II.", a.0 .0, a.0 .1, b.0 .0, b.0 .1, a.3, b.3, a.4, b.4);
    let src = "Guermond & Minev (2012), Table II, \"Present\" (their own 400 × 400 × 800 computation)";
    let mut out = vec![];
    // The table's u has the sign of the mirror-image flow: with the lid at x = 1 moving in +y (as
    // its v column and the research say) the fluid must cross x = 1/2 near y = 1 towards −x, and the
    // computed u matches the table's magnitudes with the opposite sign. Compared with its sign
    // changed, and said so (to be checked against the paper).
    let flip = |a: &[f64; 17]| a.map(|v| -v);
    let (gu, aku) = (flip(&GM12_U), flip(&AK05_U));
    for (name, ia, refv, ak) in [("v along x (y = 1/2, z = 1)", 1usize, &GM12_V, &AK05_V), ("u along y (x = 1/2, z = 1), against the table's u with its sign changed", 2, &gu, &aku)] {
        let pick = |r: &((usize, usize), Vec<f64>, Vec<f64>, usize, f64, usize)| if ia == 1 { r.1.clone() } else { r.2.clone() };
        let (fa, fb) = (pick(a), pick(b));
        let (ma, ra) = err(&fa, refv);
        let (mb, rb) = err(&fb, refv);
        let change = (1..16).map(|k| (fb[k] - fa[k]).abs()).fold(0.0, f64::max);
        let (mk, _) = err(&fb, ak);
        let mut c = row(3, case, &format!("{name}: largest error at the table's points (lid speeds)"), 0.0, mb, (3.0 * change).max(0.01), true, src, ORIGINAL, &format!("{what} RMS error {rb:.4} (coarser mesh: largest {ma:.4}, RMS {ra:.4}); against Albensoeder & Kuhlmann's values as Guermond & Minev quote them (secondary) the largest error is {mk:.4}. Tolerance: three times the largest change between the meshes ({change:.4}), at least 0.01. A 1 × 1 × 2 box, not a cube."));
        c.steps = vec![[1.0 / a.0 .0 as f64, ma], [1.0 / b.0 .0 as f64, mb]];
        out.push(c);
    }
    out
}

/// The cavity's two meshes: elements across (x and y), and along z.
pub const CAVITY: [(usize, usize); 2] = [(10, 10), (12, 12)];

/// The full set's 3D rows (minutes).
pub fn full() -> Vec<Check> {
    let mut out = cylinder_1z();
    out.extend(cavity_1x1x2());
    out
}
