//! The turbulence model's cases (0.2.15): the wall distance, fully developed turbulent channel
//! flow against the law of the wall and a published friction law, and the zero-pressure-gradient
//! flat plate against a published friction correlation.

use crate::cases::{bnd, failed, row};
use crate::report::Check;
use crate::run::Run;
use flow_core::model::*;
use flow_mesh::{BEdge, Mesh};
use flow_solve::fe::{geo, QP};
use flow_solve::turb::{solve_rans, Sa, KAPPA};
use flow_solve::{Setup, SparseLu};

/// Cell edges from 0 to `top`, the first `first` thick, each `g` times the one before (the last
/// stretched to end at `top`).
pub fn graded(top: f64, first: f64, g: f64) -> Vec<f64> {
    let mut ys = vec![0.0];
    let mut h = first;
    while ys.last().unwrap() + h < top * 0.999 {
        let y = ys.last().unwrap() + h;
        ys.push(y);
        h *= g;
    }
    let k = top / ys.last().unwrap();
    ys.iter().map(|y| y * k).collect()
}

/// Cell edges from 0 to `top`: the first `first` thick, growing by `g` up to `most`, held there up
/// to `until`, then growing by `g` again.
pub fn capped(top: f64, first: f64, g: f64, most: f64, until: f64) -> Vec<f64> {
    let mut ys = vec![0.0];
    let mut h = first;
    loop {
        let y = *ys.last().unwrap();
        if y + h >= top * 0.999 {
            break;
        }
        ys.push(y + h);
        h = if y + h < until { (h * g).min(most) } else { h * g };
    }
    let k = top / ys.last().unwrap();
    ys.iter().map(|y| y * k).collect()
}

/// The same, mirrored about the middle: fine at both ends.
pub fn two_sided(top: f64, first: f64, g: f64) -> Vec<f64> {
    let mut lower = graded(top / 2.0, first, g);
    let upper: Vec<f64> = lower.iter().rev().skip(1).map(|y| top - y).collect();
    lower.extend(upper);
    lower
}

/// Solve a model on a mesh made for it with the Spalart–Allmaras model.
pub fn solve_sa(m: &Model, mesh: Mesh) -> Result<Run, String> {
    let s = Setup::from_model(m, &mesh)?;
    let sa = Sa::from_model(m, &mesh, &s)?;
    let solved = solve_rans(&mesh, &s, &sa, &m.solver, None, &mut SparseLu::default(), &mut |_| true)?;
    if !solved.converged {
        return Err(solved.message);
    }
    Ok(Run { m: m.clone(), mesh, solved })
}

/// The periodic channel between walls 2h apart at Re_τ = u_τ h/ν, in units where h = u_τ = ρ = 1
/// (so the pressure drop over the length L is L/h: τ_w 2L = Δp 2h), its first cells `first_plus`
/// wall units thick, growing by `g`, `nx` elements along it.
pub fn channel_case(re_tau: f64, first_plus: f64, g: f64, nx: usize) -> (Model, Mesh) {
    let (l, h) = (0.5, 1.0);
    let mut m = Model { name: format!("Turbulent channel, Re_τ {re_tau}"), ..Default::default() };
    m.shapes = vec![crate::cases::box_shape(0.0, 0.0, l, 2.0 * h)];
    m.fluid = Fluid { name: "Unit fluid".into(), rho: 1.0, mu: 1.0 / re_tau, ..Fluid::default() };
    m.physics.turbulence.model = TurbModel::SpalartAllmaras;
    let dp = l / h;
    m.boundaries = vec![
        bnd(2, "In", 1, &[3], BcKind::Periodic { partner: 3, pressure_drop: -dp }, HeatBc::Insulated),
        bnd(3, "Out", 1, &[1], BcKind::Periodic { partner: 2, pressure_drop: dp }, HeatBc::Insulated),
        bnd(4, "Walls", 1, &[0, 2], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
    ];
    m.solver.tol = 1e-9;
    m.solver.max_iter = 100;
    let xs: Vec<f64> = (0..=nx).map(|i| l * i as f64 / nx as f64).collect();
    let mesh = Mesh::tensor(&xs, &two_sided(2.0 * h, first_plus / re_tau, g), [4, 3, 4, 2]).expect("the channel's grid");
    (m, mesh)
}

/// The bulk velocity of a run (flow over the area).
fn bulk(r: &Run) -> f64 {
    let mut q = 0.0;
    for t in &r.mesh.tris {
        let xy = t.map(|n| r.mesh.nodes[n as usize]);
        for qp in QP {
            let g = geo(&xy, qp.0, qp.1);
            q += g.det * qp.2 * (0..6).map(|a| g.n[a] * r.solved.state.u[t[a] as usize][0]).sum::<f64>();
        }
    }
    q / r.mesh.area()
}

/// Reichardt's (1951) velocity profile in wall units, with κ = 0.41.
pub fn reichardt(yp: f64) -> f64 {
    (1.0 + KAPPA * yp).ln() / KAPPA + 7.8 * (1.0 - (-yp / 11.0).exp() - yp / 11.0 * (-yp / 3.0).exp())
}

/// Dean's (1978) friction law for fully developed channel flow, c_f = 0.073 Re_m^(−1/4), Re_m on
/// the bulk velocity and the full height 2h.
pub fn dean(re_m: f64) -> f64 {
    0.073 * re_m.powf(-0.25)
}

/// The channel at one Reynolds number: friction against Dean, the profile against Reichardt,
/// the model's own inner-layer ν̃ = κ u_τ y, and the wall force against the pressure drop.
pub fn channel(re_tau: f64, first_plus: f64, g: f64, nx: usize, band: f64) -> Vec<Check> {
    let case = format!("Turbulent channel (Spalart–Allmaras), Re_τ {re_tau}");
    let (m, mesh) = channel_case(re_tau, first_plus, g, nx);
    let r = match solve_sa(&m, mesh) { Ok(r) => r, Err(e) => return failed(1, &case, e) };
    let ub = bulk(&r);
    let re_m = ub * 2.0 * re_tau;
    let cf = 2.0 / (ub * ub);
    // The profile along the left edge, lower half: u⁺ = u, y⁺ = y Re_τ.
    let mut col: Vec<(f64, f64, f64)> = r.mesh.nodes.iter().enumerate().filter(|(_, x)| x[0].abs() < 1e-12 && x[1] <= 1.0).map(|(i, x)| (x[1], r.solved.state.u[i][0], r.solved.state.nt[i])).collect();
    col.sort_by(|a, b| a.0.total_cmp(&b.0));
    let reach = (0.2 * re_tau).min(300.0);
    let du = col.iter().filter(|c| c.0 * re_tau <= reach).map(|c| (c.1 - reichardt(c.0 * re_tau)).abs()).fold(0.0, f64::max);
    let inner = col.iter().filter(|c| c.0 > 0.0 && c.0 * re_tau <= 20.0).map(|c| (c.2 / (KAPPA * c.0) - 1.0).abs()).fold(0.0, f64::max);
    // The wall force from the reactions at every wall node (x): τ_w 2L = Δp 2h = 1.
    let nodes: std::collections::BTreeSet<u32> = r.mesh.edges.iter().filter(|e| e.boundary == 4).flat_map(|e| e.n).collect();
    let walls: f64 = nodes.iter().map(|n| r.solved.residual[2 * *n as usize]).sum();
    let elems = r.mesh.tris.len();
    let note = format!("A periodic section 0.5 h long between walls 2h apart, driven by its pressure drop (so u_τ is set exactly), {elems} elements, the first cells {first_plus} wall unit thick growing by {g}; ν̃ = 0 at the walls.");
    vec![
        row(3, &case, "Skin-friction coefficient c_f = 2 τ_w / (ρ U_b²)", dean(re_m), cf, band, false, &format!("Dean (1978): c_f = 0.073 Re_m^(−1/4) at Re_m = U_b 2h/ν = {:.0}", re_m), "secondary sources", &format!("{note} Band {:.0}%: a judgement (Dean's correlation is a fit to measurements, which scatter by a few per cent, and the model is not fitted to it; on these grids the model's friction runs from 4% below Dean's at Re_τ 550 to 7% above at Re_τ 5000).", band * 100.0)),
        row(3, &case, &format!("Largest |u⁺ − Reichardt's u⁺| for y⁺ up to {reach:.0} (wall units)"), 0.0, du, 1.0, true, "Reichardt (1951), with κ = 0.41", "secondary sources", "The law of the wall, from the wall through the buffer layer into the log layer. Band 1 wall unit: a judgement (the model's buffer layer is known to differ from Reichardt's fit by about half a unit)."),
        row(3, &case, "Largest |ν̃/(κ u_τ y) − 1| for y⁺ up to 20", 0.0, inner, 0.05, true, "Spalart & Allmaras (1994): the model is built so that ν̃ = κ u_τ y next to a wall, down to the wall", "secondary sources", "A property of the model itself, as its authors designed it (f_v1, f_v2), exact where the shear stress is the wall's; in a channel the stress falls by y/h (3.6% at y⁺ 20 for Re_τ 550). Band 5%: a judgement."),
        row(1, &case, "Force on the walls along the channel over the pressure drop's force Δp 2h", 1.0, walls.abs(), 1e-6, false, "exact (momentum balance)", "exact", "The reactions at the wall nodes balance the pressure drop, to the solver's tolerance (the coupled residual falls below 10⁻⁹ of its scale)."),
    ]
}

/// The quick channel: Re_τ 1000 on a coarser grid (in the normal test run).
pub fn quick() -> Vec<Check> {
    let mut c = wall_distance();
    c.extend(channel(1000.0, 1.0, 1.2, 1, 0.08));
    c
}

/// Every turbulence case (in the full set).
pub fn full() -> Vec<Check> {
    let mut c = vec![];
    for re in [550.0, 2000.0, 5000.0] {
        c.extend(channel(re, 0.5, 1.1, 1, 0.08));
    }
    c
}

/// The wall distance against exact distances: the channel's straight walls (exact to round-off)
/// and the cylinder example's mesh (|r − R|, up to the quadratic edges' own departure from the circle).
pub fn wall_distance() -> Vec<Check> {
    let case = "Wall distance";
    let (m, mesh) = channel_case(1000.0, 1.0, 1.2, 1);
    let s = match Setup::from_model(&m, &mesh) { Ok(s) => s, Err(e) => return failed(1, case, e) };
    let sa = match Sa::from_model(&m, &mesh, &s) { Ok(s) => s, Err(e) => return failed(1, case, e) };
    let straight = mesh.nodes.iter().zip(&sa.wall).map(|(x, d)| (d - x[1].min(2.0 - x[1])).abs()).fold(0.0, f64::max);
    let mut cyl = flow_core::examples::cylinder();
    cyl.physics.turbulence.model = TurbModel::SpalartAllmaras;
    let (round, nodes) = match flow_mesh::mesh(&cyl).and_then(|g| Setup::from_model(&cyl, &g).and_then(|s| Sa::from_model(&cyl, &g, &s)).map(|sa| (g, sa))) {
        Ok((g, sa)) => {
            // Only the cylinder is near enough to matter where |r − R| is less than the channel walls' distance.
            let (c, rr) = ([0.2, 0.2], 0.05);
            let worst = g.nodes.iter().zip(&sa.wall).filter(|(x, _)| { let rho = (x[0] - c[0]).hypot(x[1] - c[1]); (rho - rr) < x[1].min(0.41 - x[1]) }).map(|(x, d)| (d - ((x[0] - c[0]).hypot(x[1] - c[1]) - rr)).abs()).fold(0.0, f64::max);
            (worst / rr, g.nodes.len())
        }
        Err(e) => return failed(1, case, e),
    };
    vec![
        row(1, case, "Largest error at the channel's nodes, over the half-height (straight walls)", 0.0, straight, 1e-14, true, "exact (min(y, 2h − y))", "exact", "The distance to the nearest wall edge, found exactly by projection; the channel of the turbulent cases."),
        row(1, case, &format!("Largest error round the cylinder at the 2D-1 mesh's {nodes} nodes, over its radius"), 0.0, round, 1e-4, true, "exact (|r − R| for a circle)", "exact", "The walls are the mesh's quadratic edges; they depart from the true circle by about 10⁻⁵ R at this mesh, which bounds the error (the distance to the edges themselves is exact: unit test)."),
    ]
}

// ---------------------------------------------------------------- the flat plate

/// White's (2006) correlations for the turbulent flat plate: local c_f = 0.455 / ln²(0.06 Re_x)
/// and the plate's drag coefficient C_D = 0.523 / ln²(0.06 Re_L).
pub fn white_cf(re_x: f64) -> f64 {
    0.455 / (0.06 * re_x).ln().powi(2)
}
pub fn white_cd(re_l: f64) -> f64 {
    0.523 / (0.06 * re_l).ln().powi(2)
}

/// The zero-pressure-gradient plate of the NASA Turbulence Modeling Resource (Rumsey et al.): the
/// plate from x = 0 to 2, a slip line ahead of it from x = −1/3, height 1, U = 1, ρ = 1,
/// Re = 5 × 10⁶ per unit length, ν̃ = 3ν coming in. Outlets at the top and the right.
pub fn plate_case(nx_lead: usize, nx_plate: usize, first: f64, g: f64, cap: f64) -> (Model, Mesh) {
    let (x0, l, h) = (-1.0 / 3.0, 2.0, 1.0);
    let mut m = Model { name: "Turbulent flat plate (Spalart–Allmaras), Re 5 × 10⁶ per unit length".into(), ..Default::default() };
    m.shapes = vec![Shape { id: 1, name: "Region".into(), hole: false, geom: Geom::poly(&[[x0, 0.0], [0.0, 0.0], [l, 0.0], [l, h], [x0, h]]), edges: vec!["Ahead".into(), "Plate".into(), "Back".into(), "Top".into(), "Front".into()], solid: None }];
    m.fluid = Fluid { name: "Unit fluid".into(), rho: 1.0, mu: 2e-7, ..Fluid::default() };
    m.physics.turbulence = Turbulence { model: TurbModel::SpalartAllmaras, inlet_ratio: 3.0 };
    m.physics.length = 1.0;
    m.boundaries = vec![
        bnd(2, "Inflow", 1, &[4], BcKind::inlet(1.0, Profile::Uniform), HeatBc::Insulated),
        bnd(3, "Ahead", 1, &[0], BcKind::Symmetry, HeatBc::Insulated),
        bnd(4, "Plate", 1, &[1], BcKind::Wall { u: [0.0; 2] }, HeatBc::Insulated),
        bnd(5, "Outflow", 1, &[2, 3], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
    ];
    m.solver.tol = 1e-8;
    m.solver.max_iter = 60;
    // x: fine at the leading edge both ways; y: fine at the plate.
    let mut xs: Vec<f64> = geometric(-x0, 1e-3, nx_lead).iter().rev().map(|x| -x).collect();
    let along = geometric(l, 1e-3, nx_plate);
    xs.extend(along.iter().skip(1));
    let ys = capped(h, first, g, cap, 0.06);
    let mut mesh = Mesh::tensor(&xs, &ys, [1, 1, 1, 1]).expect("the plate's grid");
    // Tag the edges: bottom ahead of the plate / on it, right, top, left.
    let tol = 1e-12;
    for e in &mut mesh.edges {
        let (a, b) = (mesh.nodes[e.n[0] as usize], mesh.nodes[e.n[2] as usize]);
        let (edge, boundary) = if a[1].abs() < tol && b[1].abs() < tol {
            if 0.5 * (a[0] + b[0]) < 0.0 { (0, 3) } else { (1, 4) }
        } else if (a[0] - l).abs() < tol && (b[0] - l).abs() < tol { (2, 5) } else if (a[1] - h).abs() < tol && (b[1] - h).abs() < tol { (3, 5) } else { (4, 2) };
        *e = BEdge { shape: 1, edge, boundary, n: e.n };
    }
    (m, mesh)
}

/// `n` cells from 0 to `top`, the first `first` long, growing geometrically.
fn geometric(top: f64, first: f64, n: usize) -> Vec<f64> {
    // Find the ratio g with first (gⁿ − 1)/(g − 1) = top by bisection.
    let (mut lo, mut hi) = (1.0 + 1e-12, 2.0f64);
    for _ in 0..200 {
        let g = 0.5 * (lo + hi);
        let sum = first * (g.powi(n as i32) - 1.0) / (g - 1.0);
        if sum > top { hi = g } else { lo = g }
    }
    let g = 0.5 * (lo + hi);
    let mut xs = vec![0.0];
    let mut h = first;
    for _ in 0..n {
        let x = xs.last().unwrap() + h;
        xs.push(x);
        h *= g;
    }
    let k = top / xs.last().unwrap();
    xs.iter().map(|x| x * k).collect()
}

/// The wall shear stress μ ∂u_t/∂n at x on the plate (y = 0), from the element on the wall there.
pub fn wall_shear(r: &Run, boundary: u32, x: f64) -> Option<f64> {
    let mesh = &r.mesh;
    let mut owner: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
    for (k, t) in mesh.tris.iter().enumerate() {
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            owner.insert((a.min(b), a.max(b)), k);
        }
    }
    let e = mesh.edges.iter().find(|e| e.boundary == boundary && { let (a, b) = (mesh.nodes[e.n[0] as usize][0], mesh.nodes[e.n[2] as usize][0]); a.min(b) <= x && x <= a.max(b) })?;
    let ei = *owner.get(&(e.n[0].min(e.n[2]), e.n[0].max(e.n[2])))?;
    let tri = &mesh.tris[ei];
    let j = (0..3).find(|&j| { let (a, b) = (tri[j], tri[(j + 1) % 3]); (a == e.n[0] && b == e.n[2]) || (a == e.n[2] && b == e.n[0]) })?;
    let (pa, pb) = (mesh.nodes[tri[j] as usize], mesh.nodes[tri[(j + 1) % 3] as usize]);
    let s = (x - pa[0]) / (pb[0] - pa[0]);
    let (xi, eta) = match j { 0 => (s, 0.0), 1 => (1.0 - s, s), _ => (0.0, 1.0 - s) };
    let xy = tri.map(|n| mesh.nodes[n as usize]);
    let g = geo(&xy, xi, eta);
    let dudy: f64 = (0..6).map(|a| g.dn[a][1] * r.solved.state.u[tri[a] as usize][0]).sum();
    Some(r.m.fluid.mu * dudy)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The flat plate, for exploring (0.2.17 is to count it): friction along the plate against
    /// White's correlation, the drag, and the profile at x = 0.97. Sizes from NL, NP, FIRST, G, CAP.
    #[test]
    #[ignore = "minutes, and its local friction is not yet sound (see docs/MEMORY.md)"]
    fn explore_plate() {
        let env = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let (m, mesh) = plate_case(env("NL", 12.0) as usize, env("NP", 96.0) as usize, env("FIRST", 1e-5), env("G", 1.2), env("CAP", 2e-3));
        eprintln!("{} elements, {} nodes", mesh.tris.len(), mesh.nodes.len());
        let r = match solve_sa(&m, mesh) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return } };
        eprintln!("{} {:.1}s", r.solved.message, r.solved.stats.seconds);
        let nu = m.fluid.nu();
        for x in [0.1, 0.5, 0.97, 1.5, 1.9] {
            if let Some(tw) = wall_shear(&r, 4, x) {
                eprintln!("x {x}: cf {:.6} White {:.6} ({:+.2}%)", 2.0 * tw, white_cf(x / nu), (2.0 * tw / white_cf(x / nu) - 1.0) * 100.0);
            }
        }
        eprintln!("CD {:.6} White {:.6}", r.values().force(4)[0], white_cd(2.0 / nu));
    }
}
