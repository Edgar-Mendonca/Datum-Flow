//! Fields at the mesh nodes, ready to draw: one number per node (corner and midside).

use flow_core::model::{Fluid, FIELD_VARS};
use flow_core::params::{Compiled, Param};
use flow_mesh::Mesh;
use flow_solve::fe::{geo, NODES_REF, QP};
use flow_solve::{Csc, LinearSolver, State};

/// The fields the window can colour by: (id, name, kind of unit).
/// The last three (0.2.15) only with the turbulence model.
pub const FIELDS: [(&str, &str, &str); 10] = [
    ("speed", "Speed", "speed"),
    ("pressure", "Pressure", "pressure"),
    ("temperature", "Temperature", "temp"),
    ("vorticity", "Vorticity", "vorticity"),
    ("u", "Velocity x", "speed"),
    ("v", "Velocity y", "speed"),
    ("stream", "Stream function", "stream"),
    ("nut", "Eddy viscosity", "kinvisc"),
    ("nutilde", "Spalart–Allmaras ν̃", "kinvisc"),
    ("walldist", "Wall distance", "len"),
];

/// Pressure at every node: the corner values, and their mean at midside nodes.
pub fn pressure(mesh: &Mesh, s: &State) -> Vec<f64> {
    let mut p = vec![0.0; mesh.nodes.len()];
    p[..mesh.nv].copy_from_slice(&s.p);
    for t in &mesh.tris {
        for j in 0..3 {
            p[t[3 + j] as usize] = 0.5 * (s.p[t[j] as usize] + s.p[t[(j + 1) % 3] as usize]);
        }
    }
    p
}

/// A field worked out by a formula at every node, from the solved fields (SI) and the fluid's
/// properties; see `FIELD_VARS` for the names it may use. NaN where the formula has no value.
pub fn formula(mesh: &Mesh, s: &State, fluid: &Fluid, params: &[Param], expr: &str) -> Result<Vec<f64>, String> {
    let names: Vec<&str> = FIELD_VARS.iter().map(|v| v.0).collect();
    let c = Compiled::new(expr, params, &names)?;
    let uses = |n: &str| expr.contains(n);
    let p = if uses("p") { pressure(mesh, s) } else { vec![0.0; mesh.nodes.len()] };
    let w = if uses("vort") { vorticity(mesh, s) } else { vec![0.0; mesh.nodes.len()] };
    Ok((0..mesh.nodes.len()).map(|i| {
        let (x, u) = (mesh.nodes[i], s.u[i]);
        let t = s.t.get(i).copied().unwrap_or(f64::NAN);
        let vars = [("x", x[0]), ("y", x[1]), ("u", u[0]), ("v", u[1]), ("speed", u[0].hypot(u[1])), ("p", p[i]), ("T", t), ("vort", w[i]), ("rho", fluid.rho), ("mu", fluid.mu), ("cp", fluid.cp), ("k", fluid.k)];
        c.value(params, &vars)
    }).collect())
}

/// Vorticity ∂v/∂x − ∂u/∂y at every node: each element's value at the node, averaged.
pub fn vorticity(mesh: &Mesh, s: &State) -> Vec<f64> {
    let mut w = vec![0.0; mesh.nodes.len()];
    let mut count = vec![0u32; mesh.nodes.len()];
    for t in &mesh.tris {
        let xy = t.map(|n| mesh.nodes[n as usize]);
        for (a, r) in NODES_REF.iter().enumerate() {
            let g = geo(&xy, r.0, r.1);
            let mut om = 0.0;
            for b in 0..6 {
                let u = s.u[t[b] as usize];
                om += g.dn[b][0] * u[1] - g.dn[b][1] * u[0];
            }
            w[t[a] as usize] += om;
            count[t[a] as usize] += 1;
        }
    }
    for (v, c) in w.iter_mut().zip(count) {
        if c > 0 { *v /= c as f64; }
    }
    w
}

/// The stream function ψ at every node (u = ∂ψ/∂y, v = −∂ψ/∂x): its level lines are the
/// streamlines, and the difference between two lines is the flow passing between them. Found as
/// the function whose gradient best matches (−v, u); zero on the first fixed wall.
pub fn stream_function(mesh: &Mesh, s: &State, solver: &mut dyn LinearSolver) -> Result<Vec<f64>, String> {
    stream_function_of(mesh, s, solver, false)
}

/// The stream function; for a round body (`axi`) Stokes's, whose gradient is r (−u_r, u_z), so
/// its level lines are still the streamlines.
pub fn stream_function_of(mesh: &Mesh, s: &State, solver: &mut dyn LinearSolver, axi: bool) -> Result<Vec<f64>, String> {
    let nn = mesh.nodes.len();
    if nn < 2 {
        return Ok(vec![0.0; nn]);
    }
    // Node 0 is held at zero; the others are unknown.
    let mut adj: Vec<Vec<usize>> = vec![vec![]; nn];
    for t in &mesh.tris {
        for a in t {
            adj[*a as usize].extend(t.iter().filter(|b| **b != 0).map(|b| *b as usize - 1));
        }
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
        a.dedup();
    }
    let mut k = Csc::from_columns(adj.into_iter().skip(1).collect());
    let mut rhs = vec![0.0; nn - 1];
    for t in &mesh.tris {
        let xy = t.map(|n| mesh.nodes[n as usize]);
        for q in QP {
            let g = geo(&xy, q.0, q.1);
            let w = g.det * q.2;
            let mut u = [0.0; 2];
            for a in 0..6 {
                u[0] += g.n[a] * s.u[t[a] as usize][0];
                u[1] += g.n[a] * s.u[t[a] as usize][1];
            }
            if axi {
                u = [u[0] * g.x[1], u[1] * g.x[1]];
            }
            for a in 0..6 {
                let ia = t[a] as usize;
                if ia == 0 { continue; }
                rhs[ia - 1] += w * (-u[1] * g.dn[a][0] + u[0] * g.dn[a][1]);
                for b in 0..6 {
                    let ib = t[b] as usize;
                    if ib != 0 {
                        k.add(ia - 1, ib - 1, w * (g.dn[a][0] * g.dn[b][0] + g.dn[a][1] * g.dn[b][1]));
                    }
                }
            }
        }
    }
    let x = solver.solve(&k, &rhs)?;
    let mut psi = vec![0.0; nn];
    psi[1..].copy_from_slice(&x);
    // Zero on a wall that does not move, if there is one (the usual convention).
    let still = mesh.edges.iter().find(|e| e.n.iter().all(|n| s.u[*n as usize] == [0.0, 0.0])).map(|e| psi[e.n[0] as usize]).unwrap_or(0.0);
    psi.iter_mut().for_each(|v| *v -= still);
    Ok(psi)
}

/// A field at every node by its id; None for an unknown id or temperature without heat.
/// `psi` is the stream function if it has been worked out.
pub fn nodal(mesh: &Mesh, s: &State, field: &str, psi: Option<&[f64]>) -> Option<Vec<f64>> {
    Some(match field {
        "speed" => s.u.iter().map(|u| u[0].hypot(u[1])).collect(),
        "u" => s.u.iter().map(|u| u[0]).collect(),
        "v" => s.u.iter().map(|u| u[1]).collect(),
        "pressure" => pressure(mesh, s),
        "temperature" if !s.t.is_empty() => s.t.clone(),
        "vorticity" => vorticity(mesh, s),
        "stream" => psi?.to_vec(),
        "nut" if !s.nut.is_empty() => s.nut.clone(),
        "nutilde" if !s.nt.is_empty() => s.nt.clone(),
        "walldist" if !s.wall.is_empty() => s.wall.clone(),
        _ => return None,
    })
}

/// Levels for drawing `n` streamlines: evenly spaced through the sorted nodal values, so slow
/// eddies get lines too, not only the main stream.
pub fn stream_levels(psi: &[f64], n: usize) -> Vec<f64> {
    let mut v: Vec<f64> = psi.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() || n == 0 {
        return vec![];
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f64> = (1..=n).map(|k| v[((k as f64 / (n + 1) as f64) * (v.len() - 1) as f64).round() as usize]).collect();
    out.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * (a.abs() + b.abs()) + f64::MIN_POSITIVE);
    out
}

/// The smallest and largest value, ignoring anything not a number.
pub fn range(v: &[f64]) -> [f64; 2] {
    let r = v.iter().filter(|x| x.is_finite()).fold([f64::INFINITY, f64::NEG_INFINITY], |r, x| [r[0].min(*x), r[1].max(*x)]);
    if r[0] > r[1] { [0.0, 0.0] } else { r }
}

/// The lowest (or highest) value of a nodal field anywhere on the mesh, not only at the nodes,
/// and where it is: the elements round the extreme node are searched on a fine grid of their
/// quadratic shape functions.
pub fn extremum(mesh: &Mesh, v: &[f64], lowest: bool) -> (f64, [f64; 2]) {
    let better = |a: f64, b: f64| if lowest { a < b } else { a > b };
    let Some(node) = (0..v.len()).filter(|i| v[*i].is_finite()).reduce(|a, b| if better(v[b], v[a]) { b } else { a }) else { return (f64::NAN, [f64::NAN; 2]) };
    let mut best = (v[node], mesh.nodes[node]);
    const N: usize = 48;
    for t in mesh.tris.iter().filter(|t| t.contains(&(node as u32))) {
        let xy = t.map(|n| mesh.nodes[n as usize]);
        for i in 0..=N {
            for j in 0..=(N - i) {
                let g = geo(&xy, i as f64 / N as f64, j as f64 / N as f64);
                let val: f64 = (0..6).map(|a| g.n[a] * v[t[a] as usize]).sum();
                if better(val, best.0) { best = (val, g.x); }
            }
        }
    }
    best
}

/// The estimated error of every element (Kelly, Gago, Zienkiewicz & Babuška 1983): the jump of
/// the velocity's normal gradient across the element's edges, η_K² = Σ_e (h_e / 2) ∫_e |[∂u/∂n]|² ds,
/// the velocity over `u_scale` and, with `t_scale` given, the temperature over it added. Edges on
/// the boundary carry no jump. Larger means a finer mesh is wanted there.
pub fn kelly(mesh: &Mesh, s: &State, u_scale: f64, t_scale: Option<f64>) -> Vec<f64> {
    const CORNER: [[f64; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    // Three Gauss points on [0, 1].
    const G: [(f64, f64); 3] = [(0.112_701_665_379_258_3, 5.0 / 18.0), (0.5, 8.0 / 18.0), (0.887_298_334_620_741_7, 5.0 / 18.0)];
    let mut owner: std::collections::HashMap<(u32, u32), (usize, usize)> = std::collections::HashMap::with_capacity(mesh.tris.len() * 2);
    let mut eta2 = vec![0.0; mesh.tris.len()];
    let us = u_scale.max(1e-300);
    // The scaled gradient of every quantity at a place of an element.
    let grads = |k: usize, at: [f64; 2]| -> Vec<[f64; 2]> {
        let t = &mesh.tris[k];
        let xy = t.map(|n| mesh.nodes[n as usize]);
        let g = geo(&xy, at[0], at[1]);
        let mut out = vec![[0.0; 2]; if t_scale.is_some() { 3 } else { 2 }];
        for a in 0..6 {
            let n = t[a] as usize;
            for c in 0..2 {
                out[c][0] += g.dn[a][0] * s.u[n][c] / us;
                out[c][1] += g.dn[a][1] * s.u[n][c] / us;
            }
            if let Some(ts) = t_scale {
                out[2][0] += g.dn[a][0] * s.t[n] / ts.max(1e-300);
                out[2][1] += g.dn[a][1] * s.t[n] / ts.max(1e-300);
            }
        }
        out
    };
    for (k, t) in mesh.tris.iter().enumerate() {
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            if let Some((other, oj)) = owner.insert((a.min(b), a.max(b)), (k, j)) {
                // The same edge seen from both elements: the jump at its Gauss points.
                let (pa, pb) = (mesh.nodes[a as usize], mesh.nodes[b as usize]);
                let len = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
                let nrm = [(pb[1] - pa[1]) / len, -(pb[0] - pa[0]) / len];
                let mut sum = 0.0;
                for (sp, w) in G {
                    // From this element the edge runs a → b; from the other, b → a.
                    let (c0, c1) = (CORNER[j], CORNER[(j + 1) % 3]);
                    let here = grads(k, [c0[0] + sp * (c1[0] - c0[0]), c0[1] + sp * (c1[1] - c0[1])]);
                    let (d0, d1) = (CORNER[oj], CORNER[(oj + 1) % 3]);
                    let there = grads(other, [d0[0] + (1.0 - sp) * (d1[0] - d0[0]), d0[1] + (1.0 - sp) * (d1[1] - d0[1])]);
                    for (gh, gt) in here.iter().zip(&there) {
                        let jump = (gh[0] - gt[0]) * nrm[0] + (gh[1] - gt[1]) * nrm[1];
                        sum += w * jump * jump;
                    }
                }
                let e = 0.5 * len * len * sum;
                eta2[k] += e;
                eta2[other] += e;
            }
        }
    }
    eta2.into_iter().map(f64::sqrt).collect()
}

/// The new element sizes adaptive refinement asks for: the elements with the largest estimated
/// error (those that together hold `share` of the total error squared) are halved; the rest keep
/// their size. Returned as (x, y, size) at each element's centre (m).
pub fn adapted_sizes(mesh: &Mesh, eta: &[f64], share: f64) -> Vec<[f64; 3]> {
    let mut order: Vec<usize> = (0..eta.len()).collect();
    order.sort_by(|a, b| eta[*b].total_cmp(&eta[*a]));
    let total: f64 = eta.iter().map(|e| e * e).sum();
    let mut marked = vec![false; eta.len()];
    let mut acc = 0.0;
    for k in order {
        if acc >= share * total {
            break;
        }
        acc += eta[k] * eta[k];
        marked[k] = true;
    }
    mesh.tris
        .iter()
        .enumerate()
        .map(|(k, t)| {
            let p = [mesh.nodes[t[0] as usize], mesh.nodes[t[1] as usize], mesh.nodes[t[2] as usize]];
            let area = 0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs();
            // The side of an equilateral triangle of this area.
            let h = (4.0 * area / 3f64.sqrt()).sqrt();
            [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0, if marked[k] { 0.5 * h } else { h }]
        })
        .collect()
}
