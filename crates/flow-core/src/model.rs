//! The model: what the user draws and sets. Everything is in SI base units (m, kg, s, K, Pa, W);
//! the window converts for display only (`units.rs`).

use serde::{Deserialize, Serialize};

/// The version of the `.dflow` format this build writes.
pub const FORMAT: u32 = 1;
/// Standard gravity (m/s²).
pub const G0: f64 = 9.806_65;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Units {
    #[default]
    SI,
    US,
}

/// An outline: a closed polygon whose sides may be arcs (`bulge` = tan of a quarter of the swept
/// angle, positive to the left of the side), or a circle. Counter-clockwise or clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Geom {
    Poly {
        pts: Vec<[f64; 2]>,
        #[serde(default)]
        bulge: Vec<f64>,
    },
    Circle { c: [f64; 2], r: f64 },
}

/// Which side of the line a→b a point is on (positive: left).
fn side(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// The point halfway along the arc of a bulged side.
pub fn arc_mid(p: [f64; 2], q: [f64; 2], bulge: f64) -> [f64; 2] {
    if bulge == 0.0 {
        return [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    }
    let (c, r, a0, th) = arc(p, q, bulge);
    [c[0] + r * (a0 + th / 2.0).cos(), c[1] + r * (a0 + th / 2.0).sin()]
}

/// The bulge of the arc from p to q that passes through t; 0 when t is on the chord's line.
/// None when no sensible arc exists (t at an end, or the arc would be almost a full circle).
pub fn bulge_through(p: [f64; 2], q: [f64; 2], t: [f64; 2]) -> Option<f64> {
    let chord = (q[0] - p[0]).hypot(q[1] - p[1]);
    if chord.is_nan() || chord <= 0.0 || [p, q].iter().any(|e| (t[0] - e[0]).hypot(t[1] - e[1]) < 1e-9 * chord) {
        return None;
    }
    let d = 2.0 * side(p, q, t);
    if d.abs() < 1e-12 * chord * chord {
        return Some(0.0);
    }
    // The circle through the three points.
    let (a2, b2, c2) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1], t[0] * t[0] + t[1] * t[1]);
    let det = 2.0 * (p[0] * (q[1] - t[1]) + q[0] * (t[1] - p[1]) + t[0] * (p[1] - q[1]));
    let c = [(a2 * (q[1] - t[1]) + b2 * (t[1] - p[1]) + c2 * (p[1] - q[1])) / det, (a2 * (t[0] - q[0]) + b2 * (p[0] - t[0]) + c2 * (q[0] - p[0])) / det];
    let ang = |x: [f64; 2]| (x[1] - c[1]).atan2(x[0] - c[0]);
    let tau = std::f64::consts::TAU;
    let s = (ang(q) - ang(p)).rem_euclid(tau);
    let st = (ang(t) - ang(p)).rem_euclid(tau);
    // Counter-clockwise from p to q if t lies on that way round, else clockwise.
    let sweep = if st < s { s } else { s - tau };
    if sweep.abs() > 350f64.to_radians() {
        return None;
    }
    // The sign that puts the arc on t's side of the chord (checked, not assumed).
    let b = (sweep.abs() / 4.0).tan();
    Some(if side(p, q, arc_mid(p, q, b)).signum() == side(p, q, t).signum() { b } else { -b })
}

/// The arc of a bulged side p→q: centre, radius, start angle and swept angle (signed).
pub fn arc(p: [f64; 2], q: [f64; 2], bulge: f64) -> ([f64; 2], f64, f64, f64) {
    let th = 4.0 * bulge.atan();
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let c = (dx * dx + dy * dy).sqrt();
    let r = c / (2.0 * (th / 2.0).sin()).abs();
    // Centre: from the chord's midpoint, along the chord's left normal by the signed distance.
    let d = c * 0.5 / (th / 2.0).tan();
    let (mx, my) = ((p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0);
    let (nx, ny) = (-dy / c, dx / c);
    let cen = [mx + nx * d, my + ny * d];
    let a0 = (p[1] - cen[1]).atan2(p[0] - cen[0]);
    (cen, r, a0, th)
}

impl Geom {
    pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Geom {
        let (a, b) = (x0.min(x1), x0.max(x1));
        let (c, d) = (y0.min(y1), y0.max(y1));
        Geom::Poly { pts: vec![[a, c], [b, c], [b, d], [a, d]], bulge: vec![0.0; 4] }
    }
    pub fn poly(pts: &[[f64; 2]]) -> Geom {
        Geom::Poly { pts: pts.to_vec(), bulge: vec![0.0; pts.len()] }
    }
    /// Number of edges a boundary can be put on.
    pub fn edges(&self) -> usize {
        match self {
            Geom::Poly { pts, .. } => pts.len(),
            Geom::Circle { .. } => 1,
        }
    }
    /// Signed area (positive counter-clockwise), arcs included.
    pub fn area(&self) -> f64 {
        match self {
            Geom::Circle { r, .. } => std::f64::consts::PI * r * r,
            Geom::Poly { pts, bulge } => {
                let n = pts.len();
                let mut a = 0.0;
                for i in 0..n {
                    let (p, q) = (pts[i], pts[(i + 1) % n]);
                    a += 0.5 * (p[0] * q[1] - q[0] * p[1]);
                    let b = bulge.get(i).copied().unwrap_or(0.0);
                    if b != 0.0 {
                        // The circular segment between the chord and the arc.
                        let th = 4.0 * b.atan();
                        let c = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
                        let r = c / (2.0 * (th / 2.0).sin().abs());
                        a += 0.5 * r * r * (th - th.sin());
                    }
                }
                a
            }
        }
    }
    /// The outline as points, arcs split so no piece is longer than `seg` (and at least `min`
    /// pieces per full circle). Edge i starts at index starts[i].
    pub fn outline(&self, seg: f64, min: usize) -> (Vec<[f64; 2]>, Vec<usize>) {
        match self {
            Geom::Circle { c, r } => {
                let n = ((std::f64::consts::TAU * r / seg).ceil() as usize).clamp(min.max(8), 4096);
                ((0..n).map(|i| { let t = i as f64 / n as f64 * std::f64::consts::TAU; [c[0] + r * t.cos(), c[1] + r * t.sin()] }).collect(), vec![0])
            }
            Geom::Poly { pts, bulge } => {
                let n = pts.len();
                let (mut out, mut starts) = (vec![], vec![]);
                for i in 0..n {
                    starts.push(out.len());
                    let (p, q) = (pts[i], pts[(i + 1) % n]);
                    out.push(p);
                    let b = bulge.get(i).copied().unwrap_or(0.0);
                    if b != 0.0 {
                        let (c, r, a0, th) = arc(p, q, b);
                        let k = ((r * th.abs() / seg).ceil() as usize).max(((th.abs() / std::f64::consts::TAU) * min as f64).ceil() as usize).clamp(2, 4096);
                        for j in 1..k {
                            let t = a0 + th * j as f64 / k as f64;
                            out.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
                        }
                    }
                }
                (out, starts)
            }
        }
    }
    /// [x0, y0, x1, y1] of the outline.
    pub fn bounds(&self) -> [f64; 4] {
        match self {
            Geom::Circle { c, r } => [c[0] - r, c[1] - r, c[0] + r, c[1] + r],
            Geom::Poly { .. } => {
                let (o, _) = self.outline(f64::INFINITY, 32);
                o.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
            }
        }
    }
    /// The two ends of edge `i` (a circle's one edge starts and ends at its rightmost point).
    pub fn edge_ends(&self, i: usize) -> ([f64; 2], [f64; 2]) {
        match self {
            Geom::Circle { c, r } => ([c[0] + r, c[1]], [c[0] + r, c[1]]),
            Geom::Poly { pts, .. } => (pts[i % pts.len()], pts[(i + 1) % pts.len()]),
        }
    }
    /// Whether edge `i` is a straight line.
    pub fn straight(&self, i: usize) -> bool {
        match self {
            Geom::Circle { .. } => false,
            Geom::Poly { bulge, .. } => bulge.get(i).copied().unwrap_or(0.0) == 0.0,
        }
    }
    /// What is wrong with the outline, in plain words; None when it can be meshed.
    pub fn problem(&self) -> Option<String> {
        let fin = |v: f64| v.is_finite() && v.abs() < 1e9;
        match self {
            Geom::Circle { c, r } => {
                if !(fin(c[0]) && fin(c[1]) && fin(*r)) { return Some("a circle has a value that is not a number".into()); }
                if *r <= 0.0 { return Some("a circle needs a radius above zero".into()); }
            }
            Geom::Poly { pts, bulge } => {
                if pts.len() < 3 { return Some("a polygon needs at least three corners".into()); }
                if pts.len() > 20_000 { return Some("a polygon has too many corners (over 20 000)".into()); }
                if !pts.iter().all(|p| fin(p[0]) && fin(p[1])) || !bulge.iter().all(|b| b.is_finite() && b.abs() < 1e3) { return Some("a polygon has a value that is not a number".into()); }
                let b = self.bounds();
                let size = (b[2] - b[0]).hypot(b[3] - b[1]);
                let n = pts.len();
                for i in 0..n {
                    let (p, q) = (pts[i], pts[(i + 1) % n]);
                    if (q[0] - p[0]).hypot(q[1] - p[1]) <= 1e-9 * size { return Some(format!("side {} has zero length (two corners at the same place)", i + 1)); }
                }
                if self.area().abs() <= 1e-12 * size * size { return Some("the outline encloses no area".into()); }
                // Sides must not cross each other, arcs included (split into short straight pieces).
                if n <= 2000 {
                    let (o, starts) = self.outline(size / 200.0, 64);
                    if o.len() <= 6000 {
                        let side_of = |k: usize| starts.iter().rposition(|s0| *s0 <= k).unwrap_or(0);
                        let m = o.len();
                        let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                        for i in 0..m {
                            for j in i + 2..m {
                                if i == 0 && j == m - 1 { continue; }
                                let (a, b2, c, d) = (o[i], o[(i + 1) % m], o[j], o[(j + 1) % m]);
                                // Quick reject on the pieces' boxes.
                                if a[0].max(b2[0]) < c[0].min(d[0]) || c[0].max(d[0]) < a[0].min(b2[0]) || a[1].max(b2[1]) < c[1].min(d[1]) || c[1].max(d[1]) < a[1].min(b2[1]) { continue; }
                                let (d1, d2, d3, d4) = (cross(c, d, a), cross(c, d, b2), cross(a, b2, c), cross(a, b2, d));
                                if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
                                    let (si, sj) = (side_of(i), side_of(j));
                                    return Some(if si == sj { format!("side {} crosses itself", si + 1) } else { format!("sides {} and {} cross each other", si + 1, sj + 1) });
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub id: u32,
    pub name: String,
    /// A hole is cut out of the flow region (a body in the flow); other shapes add to it.
    pub hole: bool,
    pub geom: Geom,
    /// A name for every edge (shown on the view and in the boundary lists).
    pub edges: Vec<String>,
    /// A solid part (0.2.6): heat conducts through it, nothing flows. It takes its place out of
    /// the flow region and is meshed with it, the two sharing nodes along their interface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<Solid>,
}

/// A solid part's material, with its properties at one temperature (SI).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    pub material: String,
    /// Thermal conductivity (W/m·K), density (kg/m³), specific heat (J/kg·K).
    pub k: f64,
    pub rho: f64,
    pub cp: f64,
}
impl Solid {
    pub fn problem(&self) -> Option<&'static str> {
        if !(self.k.is_finite() && self.rho.is_finite() && self.cp.is_finite()) { return Some("A solid's properties must be numbers."); }
        if self.k <= 0.0 || self.rho <= 0.0 || self.cp <= 0.0 { return Some("A solid's conductivity, density and specific heat must be above zero."); }
        None
    }
}

/// Solid materials to pick from: rounded handbook values at about 300 K (k W/m·K, ρ kg/m³, cp J/kg·K).
/// Check them against the data sheet of the material actually used.
pub const MATERIALS: [(&str, f64, f64, f64); 7] = [
    ("Copper", 401.0, 8933.0, 385.0),
    ("Aluminium", 237.0, 2702.0, 903.0),
    ("Carbon steel", 60.5, 7854.0, 434.0),
    ("Stainless steel", 14.9, 7900.0, 477.0),
    ("Glass", 1.4, 2225.0, 835.0),
    ("Concrete", 1.4, 2300.0, 880.0),
    ("Polymer (nylon)", 0.25, 1140.0, 1670.0),
];
impl Default for Shape {
    fn default() -> Self {
        Shape { id: 0, name: String::new(), hole: false, geom: Geom::rect(0.0, 0.0, 1.0, 1.0), edges: vec![], solid: None }
    }
}

/// One edge of one shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeRef {
    pub shape: u32,
    pub edge: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fluid {
    /// "water", "air", "oil" or "custom".
    pub preset: String,
    pub name: String,
    /// The temperature the properties are taken at (K).
    pub at: f64,
    /// Density (kg/m³).
    pub rho: f64,
    /// Dynamic viscosity (Pa·s).
    pub mu: f64,
    /// Thermal conductivity (W/m·K).
    pub k: f64,
    /// Specific heat at constant pressure (J/kg·K).
    pub cp: f64,
    /// Volumetric thermal expansion coefficient (1/K).
    pub beta: f64,
    /// Where the values come from.
    pub source: String,
    /// How the viscosity depends on the shear rate (Newtonian: it does not; `mu` is used).
    #[serde(skip_serializing_if = "Viscosity::is_newtonian")]
    pub viscosity: Viscosity,
    /// The viscosity follows the local temperature (a built-in fluid's values), not the one at `at`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mu_follows_t: bool,
}

/// How a fluid's viscosity depends on the shear rate γ̇ (1/s).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Viscosity {
    /// Constant: the fluid's `mu`.
    #[default]
    Newtonian,
    /// μ = K γ̇ⁿ⁻¹ (K in Pa·sⁿ): shear thinning for n < 1, thickening for n > 1.
    PowerLaw { k: f64, n: f64 },
    /// μ = μ∞ + (μ₀ − μ∞) (1 + (λ γ̇)²)^((n−1)/2).
    Carreau { mu0: f64, mu_inf: f64, lambda: f64, n: f64 },
}

impl Viscosity {
    pub fn is_newtonian(&self) -> bool { *self == Viscosity::Newtonian }
    /// The viscosity at shear rate `g` (1/s) and its slope dμ/dγ̇; `mu` for a Newtonian fluid.
    pub fn at(&self, mu: f64, g: f64) -> (f64, f64) {
        match *self {
            Viscosity::Newtonian => (mu, 0.0),
            Viscosity::PowerLaw { k, n } => {
                let v = k * g.powf(n - 1.0);
                (v, v * (n - 1.0) / g)
            }
            Viscosity::Carreau { mu0, mu_inf, lambda, n } => {
                let b = 1.0 + (lambda * g).powi(2);
                let v = mu_inf + (mu0 - mu_inf) * b.powf((n - 1.0) / 2.0);
                (v, (mu0 - mu_inf) * (n - 1.0) * b.powf((n - 3.0) / 2.0) * lambda * lambda * g)
            }
        }
    }
    /// What is wrong with the law's numbers, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        let fin = |v: &[f64]| v.iter().all(|x| x.is_finite());
        match *self {
            Viscosity::Newtonian => None,
            Viscosity::PowerLaw { k, n } => {
                if !fin(&[k, n]) { Some("The power law has a value that is not a number.") }
                else if k <= 0.0 { Some("The consistency K must be above zero.") }
                else if !(0.1..=2.0).contains(&n) { Some("The power-law index n must be from 0.1 to 2.") }
                else { None }
            }
            Viscosity::Carreau { mu0, mu_inf, lambda, n } => {
                if !fin(&[mu0, mu_inf, lambda, n]) { Some("The Carreau law has a value that is not a number.") }
                else if mu0 <= 0.0 || mu_inf < 0.0 || mu_inf > mu0 { Some("The Carreau viscosities need 0 ≤ μ∞ ≤ μ₀, with μ₀ above zero.") }
                else if lambda < 0.0 { Some("The Carreau time λ cannot be negative.") }
                else if !(0.1..=2.0).contains(&n) { Some("The Carreau index n must be from 0.1 to 2.") }
                else { None }
            }
        }
    }
}

impl Default for Fluid {
    fn default() -> Self {
        crate::fluid::preset("water", 293.15).expect("water")
    }
}
impl Fluid {
    /// Kinematic viscosity ν = μ/ρ (m²/s).
    pub fn nu(&self) -> f64 { self.mu / self.rho }
    /// Thermal diffusivity α = k/(ρ cp) (m²/s).
    pub fn alpha(&self) -> f64 { self.k / (self.rho * self.cp) }
    /// Prandtl number ν/α.
    pub fn pr(&self) -> f64 { self.nu() / self.alpha() }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Physics {
    /// Solve the temperature too.
    pub heat: bool,
    /// Warm fluid rises (the Boussinesq body force); needs `heat`.
    pub buoyancy: bool,
    /// Gravity (m/s², x and y).
    pub gravity: [f64; 2],
    /// The temperature at which the fluid has no buoyancy (K); also the starting temperature.
    pub t_ref: f64,
    /// The length used for the Reynolds and Rayleigh numbers (m); 0 = automatic.
    pub length: f64,
    /// Depth of the 2D model into the page (m), for flow rates, forces and heat flows.
    pub depth: f64,
    /// Axisymmetric: the region is half a section through something round (a pipe, a nozzle),
    /// x along its axis and y the radius; the x-axis is the axis. Flow rates, forces and heat
    /// flows are then for the whole round body, and `depth` is not used.
    pub axisymmetric: bool,
    /// The turbulence model (0.2.15): laminar flow, or the Spalart–Allmaras model. Left out of
    /// the file while laminar, so earlier files and their stored results read as they were.
    #[serde(skip_serializing_if = "Turbulence::is_laminar")]
    pub turbulence: Turbulence,
}
impl Default for Physics {
    fn default() -> Self {
        Physics { heat: false, buoyancy: false, gravity: [0.0, -G0], t_ref: 293.15, length: 0.0, depth: 1.0, axisymmetric: false, turbulence: Turbulence::default() }
    }
}

/// Which turbulence model the solver uses (0.2.15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurbModel {
    /// No model: the flow is solved as laminar.
    #[default]
    Laminar,
    /// The one-equation model of Spalart & Allmaras (1992, 1994), in its form without the trip
    /// term (ft2 = 0) and with the negative-ν̃ branch of Allmaras, Johnson & Spalart (2012).
    SpalartAllmaras,
}

/// The turbulence model and what comes in with the flow (0.2.15).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turbulence {
    pub model: TurbModel,
    /// The Spalart–Allmaras variable ν̃ at inlets as a multiple of the fluid's kinematic viscosity
    /// (3 to 5 is the published guidance for fully turbulent flow). Walls hold ν̃ = 0; outlets let it out.
    pub inlet_ratio: f64,
}
impl Default for Turbulence {
    fn default() -> Self { Turbulence { model: TurbModel::Laminar, inlet_ratio: 3.0 } }
}
impl Turbulence {
    pub fn is_laminar(&self) -> bool { self.model == TurbModel::Laminar && self.inlet_ratio == 3.0 }
    pub fn on(&self) -> bool { self.model != TurbModel::Laminar }
    /// What is wrong with the values, in plain words.
    pub fn problem(&self) -> Option<&'static str> {
        if !self.inlet_ratio.is_finite() || !(0.0..=1e6).contains(&self.inlet_ratio) { return Some("The inlet's ν̃/ν must be a number from 0 to 1 000 000."); }
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    #[default]
    Uniform,
    /// Fully developed between two walls: a parabola with the given mean speed.
    Parabolic,
    /// The speed across the edge from a formula (`Inlet::formula`).
    Formula,
    /// The speed across the edge from a table (`Inlet::table`).
    Table,
    /// 3D (0.2.12): developed in a rectangular duct, a parabola across the edge times a parabola
    /// through the depth, 36 U s (1 − s) f (1 − f) with the given mean U (the 3D cylinder
    /// benchmark's inflow); in 2D, the same as `Parabolic`.
    Duct,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BcKind {
    /// Flow comes in across the edge at a mean speed (m/s), or at a flow rate (m³/s) when
    /// `rate` is given. `formula` (in s from 0 to 1 along the edge, x, y and the parameters) or
    /// `table` (pairs of s and speed) give the speed across the edge for those profiles.
    Inlet {
        speed: f64,
        #[serde(default)]
        profile: Profile,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rate: Option<f64>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        formula: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        table: Vec<[f64; 2]>,
    },
    /// Flow leaves freely at a pressure (Pa, relative).
    Outlet { #[serde(default)] pressure: f64 },
    /// Flow comes in, driven by a pressure (Pa, relative) held on the edge.
    PressureInlet { #[serde(default)] pressure: f64 },
    /// A wall the fluid sticks to; `u` is the wall's own velocity (m/s; zero for a fixed wall, the lid speed for a moving one).
    Wall { #[serde(default)] u: [f64; 2] },
    /// No flow across, free to slide along (a symmetry line or a slip wall), at any slope.
    Symmetry,
    /// The flow leaving through this edge comes back in through `partner` (a repeating
    /// section), with the pressure lower here by `pressure_drop` (Pa).
    Periodic { partner: u32, #[serde(default)] pressure_drop: f64 },
}

impl BcKind {
    pub fn inlet(speed: f64, profile: Profile) -> BcKind { BcKind::Inlet { speed, profile, rate: None, formula: String::new(), table: vec![] } }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HeatBc {
    /// No heat crosses the edge.
    #[default]
    Insulated,
    /// The edge is held at a temperature (K).
    Temperature { t: f64 },
    /// Heat enters the fluid through the edge (W/m²; negative leaves).
    Flux { q: f64 },
    /// Heat passes to surroundings at `t_inf` (K) through a heat-transfer coefficient `h` (W/m²·K).
    Convective { h: f64, t_inf: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Boundary {
    pub id: u32,
    pub name: String,
    pub edges: Vec<EdgeRef>,
    pub kind: BcKind,
    pub heat: HeatBc,
}
impl Default for Boundary {
    fn default() -> Self {
        Boundary { id: 0, name: String::new(), edges: vec![], kind: BcKind::Wall { u: [0.0; 2] }, heat: HeatBc::Insulated }
    }
}

/// Where a local mesh size applies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Target {
    Edge { shape: u32, edge: u32 },
    Point { x: f64, y: f64 },
    Box { x0: f64, y0: f64, x1: f64, y1: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refine {
    pub at: Target,
    /// Element size there (m).
    pub size: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshSettings {
    /// Global element size (m); 0 = automatic.
    pub size: f64,
    /// Element size at walls as a share of the global size (1 = no refinement).
    pub wall: f64,
    /// Element size at sharp inside corners as a share of the global size.
    pub corner: f64,
    /// Element size in the wake behind bodies as a share of the global size.
    pub wake: f64,
    /// How fast elements grow away from a refined place (size gained per distance).
    pub growth: f64,
    /// Smallest angle the mesher aims for (degrees).
    pub min_angle: f64,
    pub refine: Vec<Refine>,
    /// Boundary layers: thin elements along walls.
    #[serde(skip_serializing_if = "Layers::is_off")]
    pub layers: Layers,
    /// Element sizes found by adaptive refinement: (x, y, size), m. Empty: none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub adapted: Vec<[f64; 3]>,
    /// How adaptive refinement runs.
    #[serde(skip_serializing_if = "Adapt::is_default")]
    pub adapt: Adapt,
}
impl Default for MeshSettings {
    fn default() -> Self {
        MeshSettings { size: 0.0, wall: 0.5, corner: 0.25, wake: 0.5, growth: 0.2, min_angle: 25.0, refine: vec![], layers: Layers::default(), adapted: vec![], adapt: Adapt::default() }
    }
}

/// The most elements adaptive refinement may make (the mesher's own limit).
pub const MAX_ADAPT_ELEMENTS: usize = 200_000;

/// Layers of thin elements along the walls, growing away from them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {
    /// How many layers (0 = none).
    pub count: u32,
    /// The first layer's thickness (m); 0 = automatic (a tenth of the element size at the wall).
    pub first: f64,
    /// Each layer this much thicker than the one before.
    pub growth: f64,
}
impl Default for Layers {
    fn default() -> Self { Layers { count: 0, first: 0.0, growth: 1.2 } }
}
impl Layers {
    pub fn is_off(&self) -> bool { self.count == 0 }
}

/// How adaptive refinement runs: refine where the estimated error is largest, solve again, until
/// the monitor watched changes by less than `tol` (relative) or `cycles` have run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adapt {
    /// The monitor watched (its name); empty: the first monitor.
    pub monitor: String,
    pub tol: f64,
    pub cycles: u32,
    /// The most elements a refined mesh may have.
    pub max_elements: usize,
}
impl Default for Adapt {
    fn default() -> Self { Adapt { monitor: String::new(), tol: 0.002, cycles: 5, max_elements: 60_000 } }
}
impl Adapt {
    pub fn is_default(&self) -> bool { *self == Adapt::default() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Continuation {
    /// Solve directly; raise the Reynolds or Rayleigh number in steps only if that fails.
    #[default]
    Auto,
    /// Always raise it in steps.
    Always,
    Off,
}

/// How the linear equations of each Newton or Picard step are solved (0.2.9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Linear {
    /// Directly for most models; iteratively for large ones.
    #[default]
    Auto,
    /// Sparse direct LU: exact, but its memory grows faster than the mesh.
    Direct,
    /// GMRES with a block preconditioner: less memory, for large models.
    Iterative,
}
impl Linear {
    pub fn is_auto(&self) -> bool { *self == Linear::Auto }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SolverSettings {
    /// Most iterations of one solve (each continuation step gets this many).
    pub max_iter: u32,
    /// Stop when the residual has fallen by this factor.
    pub tol: f64,
    /// Picard (simple) iterations before Newton takes over.
    pub picard: u32,
    pub continuation: Continuation,
    /// Grad-div stabilisation weight (0 = off; helps strong natural convection).
    pub grad_div: f64,
    /// Solve even when the Reynolds or Rayleigh number says the flow is probably turbulent.
    pub allow_turbulent: bool,
    /// Time-dependent solving (off: the steady flow). Left out of the file when off and unchanged,
    /// so files and their stored results from before 0.2.0 read as they were.
    #[serde(skip_serializing_if = "TimeSettings::is_default")]
    pub time: TimeSettings,
    /// Streamline-upwind/Petrov–Galerkin stabilisation (0.2.2): keeps fast flows and sharp
    /// temperature fronts smooth on coarser meshes. Plane models only; off: plain Galerkin.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub supg: bool,
    /// The linear solver (0.2.9); left out of the file while Auto, so earlier files read as they were.
    #[serde(skip_serializing_if = "Linear::is_auto")]
    pub linear: Linear,
    /// Threads for assembly and the linear solves (0.2.10); 0 = every core. Left out of the file
    /// while 0. The answer does not depend on it.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub threads: u32,
    /// Which program solves the model (0.2.13): Datum Flow's own solver, or SU2 run as a separate
    /// program the person installs. Left out of the file while it is Datum Flow's own, so earlier
    /// files and their stored results read as they were.
    #[serde(skip_serializing_if = "External::is_own")]
    pub external: External,
    /// How SU2 is run (0.2.13); left out of the file while default.
    #[serde(skip_serializing_if = "Su2Settings::is_default")]
    pub su2: Su2Settings,
    /// How OpenFOAM is run (0.2.14); left out of the file while default.
    #[serde(skip_serializing_if = "OpenFoamSettings::is_default")]
    pub openfoam: OpenFoamSettings,
}
fn is_zero_u32(v: &u32) -> bool { *v == 0 }

/// The program that solves the model (0.2.13).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum External {
    /// Datum Flow's own finite-element solver.
    #[default]
    Own,
    /// SU2 (su2code.github.io), an open-source finite-volume solver the person installs; Datum
    /// Flow writes its case, runs it as a separate program and reads its answer back.
    Su2,
    /// OpenFOAM (openfoam.com, openfoam.org), an open-source finite-volume toolbox the person
    /// installs (0.2.14); run the same way.
    #[serde(rename = "openfoam")]
    OpenFoam,
}
impl External {
    pub fn is_own(&self) -> bool { *self == External::Own }
}

/// How SU2 is run (0.2.13): its pseudo-time iterations towards the steady flow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Su2Settings {
    /// Most iterations.
    pub iterations: u32,
    /// Converged when every residual has fallen by this many powers of ten.
    pub orders: f64,
    /// The pseudo-time step, as a CFL number.
    pub cfl: f64,
    /// Longest run before SU2 is stopped (s).
    pub limit: f64,
}
impl Default for Su2Settings {
    fn default() -> Self { Su2Settings { iterations: 20_000, orders: 8.0, cfl: 1000.0, limit: 1800.0 } }
}
impl Su2Settings {
    pub fn is_default(&self) -> bool { *self == Su2Settings::default() }
    pub fn problem(&self) -> Option<&'static str> {
        if !(self.orders.is_finite() && self.cfl.is_finite() && self.limit.is_finite()) { return Some("Every SU2 setting must be a number."); }
        if self.iterations == 0 || self.iterations > 1_000_000 { return Some("SU2's iterations must be from 1 to 1 000 000."); }
        if !(1.0..=14.0).contains(&self.orders) { return Some("SU2's residual drop must be from 1 to 14 powers of ten."); }
        if !(self.cfl > 0.0 && self.cfl <= 1e7) { return Some("SU2's CFL number must be above 0 and at most 10 000 000."); }
        if !(1.0..=604_800.0).contains(&self.limit) { return Some("SU2's time limit must be from 1 s to a week."); }
        None
    }
}
/// How OpenFOAM is run (0.2.14): its steady solver's iterations (SIMPLE) towards the steady flow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenFoamSettings {
    /// Most iterations.
    pub iterations: u32,
    /// Converged when the initial residual of every equation (OpenFOAM's own, normalised) is below this.
    pub residual: f64,
    /// Longest run before OpenFOAM is stopped (s).
    pub limit: f64,
}
impl Default for OpenFoamSettings {
    fn default() -> Self { OpenFoamSettings { iterations: 20_000, residual: 1e-7, limit: 1800.0 } }
}
impl OpenFoamSettings {
    pub fn is_default(&self) -> bool { *self == OpenFoamSettings::default() }
    pub fn problem(&self) -> Option<&'static str> {
        if !(self.residual.is_finite() && self.limit.is_finite()) { return Some("Every OpenFOAM setting must be a number."); }
        if self.iterations == 0 || self.iterations > 1_000_000 { return Some("OpenFOAM's iterations must be from 1 to 1 000 000."); }
        if !(1e-14..=0.1).contains(&self.residual) { return Some("OpenFOAM's residual must be from 10⁻¹⁴ to 0.1."); }
        if !(1.0..=604_800.0).contains(&self.limit) { return Some("OpenFOAM's time limit must be from 1 s to a week."); }
        None
    }
}
impl Default for SolverSettings {
    fn default() -> Self {
        SolverSettings { max_iter: 40, tol: 1e-8, picard: 3, continuation: Continuation::Auto, grad_div: 0.0, allow_turbulent: false, time: TimeSettings::default(), supg: false, linear: Linear::Auto, threads: 0, external: External::Own, su2: Su2Settings::default(), openfoam: OpenFoamSettings::default() }
    }
}

/// How the flow is followed through time (0.2.0): from rest at t = 0 to `end`, in steps of the
/// second-order backward difference formula (BDF2), each chosen from an estimate of its error.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeSettings {
    /// Follow the flow through time instead of solving the steady flow.
    pub on: bool,
    /// The time to reach (s).
    pub end: f64,
    /// The first step (s), or every step when `adaptive` is off; 0 = chosen automatically.
    pub step: f64,
    /// Choose each step from an estimate of its error.
    pub adaptive: bool,
    /// The error one step may make, as a share of the largest speed (and temperature difference).
    pub accuracy: f64,
    /// The boundary speeds, pressures and gravity rise smoothly from zero over this time (s); 0 = at once.
    pub ramp: f64,
    /// The most steps.
    pub max_steps: u32,
    /// The longest step chosen for accuracy (s); 0 = a hundredth of the time to go. A flow that
    /// may start to oscillate (vortex shedding) needs it well under the period: long steps damp
    /// the oscillation before it can grow.
    pub max_step: f64,
    /// Moments kept for playing the flow back (0.2.3), evenly spaced to the end time; 0 = none.
    pub frames: u32,
    /// The fluid's temperature at t = 0 (K); 0 = the reference temperature (0.2.4). With a ramp,
    /// the boundaries' temperatures and heat fluxes rise from it with the rest of the driving.
    pub start_temperature: f64,
}
impl Default for TimeSettings {
    fn default() -> Self {
        TimeSettings { on: false, end: 1.0, step: 0.0, adaptive: true, accuracy: 1e-3, ramp: 0.0, max_steps: 5000, max_step: 0.0, frames: 50, start_temperature: 0.0 }
    }
}
impl TimeSettings {
    pub fn is_default(&self) -> bool {
        *self == TimeSettings::default()
    }
    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<&'static str> {
        let ok = |v: f64| v.is_finite();
        if !(ok(self.end) && ok(self.step) && ok(self.accuracy) && ok(self.ramp) && ok(self.max_step)) { return Some("Every time setting must be a number."); }
        if self.max_step < 0.0 { return Some("The longest step cannot be negative."); }
        if self.end <= 0.0 || self.end > 1e9 { return Some("The end time must be above zero (and at most 10⁹ s)."); }
        if self.step < 0.0 || self.step > self.end { return Some("The time step must be between zero (automatic) and the end time."); }
        if !(1e-7..=0.5).contains(&self.accuracy) { return Some("The accuracy must be between 10⁻⁷ and 0.5."); }
        if self.ramp < 0.0 { return Some("The ramp time cannot be negative."); }
        if self.max_steps == 0 || self.max_steps > 1_000_000 { return Some("The most steps must be between 1 and 1 000 000."); }
        if self.frames > 1000 { return Some("At most 1000 frames can be kept."); }
        if !self.start_temperature.is_finite() || self.start_temperature < 0.0 { return Some("The starting temperature must be a temperature above absolute zero (0 uses the reference temperature)."); }
        None
    }
}

/// A number watched while solving and listed in the results.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MonitorKind {
    /// Force on a boundary along the flow (N).
    Drag { boundary: u32 },
    /// Force on a boundary across the flow (N).
    Lift { boundary: u32 },
    /// Volume flow through a boundary (m³/s).
    FlowRate { boundary: u32 },
    /// Mean pressure on `from` minus mean pressure on `to` (Pa).
    PressureDrop { from: u32, to: u32 },
    /// Flow-weighted mean temperature on a boundary (K).
    MeanTemperature { boundary: u32 },
    /// Heat passing from a boundary into the fluid (W).
    HeatFlow { boundary: u32 },
    /// Average Nusselt number on a boundary.
    Nusselt { boundary: u32 },
    /// Speed at a point (m/s).
    Speed { x: f64, y: f64 },
    /// Temperature at a point (K).
    Temperature { x: f64, y: f64 },
    /// The heat the fluid holds above the reference temperature (J): it rises as the fluid warms.
    HeatStored,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Monitor {
    pub name: String,
    pub kind: MonitorKind,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Probe {
    pub name: String,
    pub x: f64,
    pub y: f64,
    /// Across the drawing's plane, for 3D models (0.2.12); left out of the file while 0.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub z: f64,
}
fn is_zero_f64(v: &f64) -> bool { *v == 0.0 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub name: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Number of points along it.
    pub n: u32,
}
impl Default for Line {
    fn default() -> Self {
        Line { name: String::new(), a: [0.0; 2], b: [1.0, 0.0], n: 101 }
    }
}

/// What the results view shows; saved with the file so it reopens the same.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// "speed", "pressure", "temperature", "vorticity", "u", "v", "stream" or "none".
    pub field: String,
    /// "viridis", "inferno", "cividis" or "diverging".
    pub map: String,
    pub arrows: bool,
    pub streamlines: bool,
    /// Particle paths from the seed lines.
    pub paths: bool,
    pub mesh: bool,
    /// Number of colour bands (0 = smooth).
    pub bands: u32,
    /// Colour ranges set by hand, by field (SI units: low, high); fields not listed are automatic.
    pub ranges: std::collections::BTreeMap<String, [f64; 2]>,
}
impl Default for View {
    fn default() -> Self {
        View { field: "speed".into(), map: "viridis".into(), arrows: false, streamlines: true, paths: true, mesh: false, bands: 0, ranges: Default::default() }
    }
}

/// A field worked out from the others by a formula, such as total pressure p + 0.5*rho*speed^2.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FieldFormula {
    pub name: String,
    pub expr: String,
    /// The kind of unit it is shown in ("pressure", "speed", …; empty for a plain number).
    pub kind: String,
}

/// The values a formula over the fields can use (SI units), and what each is.
pub const FIELD_VARS: [(&str, &str); 12] = [
    ("x", "position x (m)"),
    ("y", "position y (m; the radius of a round body)"),
    ("u", "velocity x (m/s)"),
    ("v", "velocity y (m/s)"),
    ("speed", "speed (m/s)"),
    ("p", "pressure (Pa)"),
    ("T", "temperature (K; only with heat)"),
    ("vort", "vorticity (1/s)"),
    ("rho", "the fluid's density (kg/m³)"),
    ("mu", "the fluid's viscosity (Pa·s)"),
    ("cp", "the fluid's specific heat (J/kg·K)"),
    ("k", "the fluid's conductivity (W/m·K)"),
];
/// The kinds of unit a formula's field can be shown in.
pub const FORMULA_KINDS: [&str; 10] = ["", "speed", "pressure", "temp", "dtemp", "vorticity", "stream", "flux", "density", "viscosity"];
pub const MAX_FORMULAS: usize = 20;

/// A seed line: particles start from `n` points evenly along it and follow the flow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seed {
    pub name: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub n: u32,
}
impl Default for Seed {
    fn default() -> Self {
        Seed { name: String::new(), a: [0.0; 2], b: [0.0, 1.0], n: 10 }
    }
}
pub const MAX_SEED_POINTS: u32 = 200;
/// The views a tutorial note can belong to, in the sidebar's order.
pub const TOUR_VIEWS: [&str; 10] = ["geometry", "physics", "mesh", "solve", "results", "values", "plots", "sweep", "checks", "verification"];

/// How the 2D drawing becomes a 3D shape (0.2.11). Lengths in m, angles in radians.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Sweep3 {
    /// The region pushed out of the drawing's plane along +z by `depth`.
    Extrude { depth: f64 },
    /// The region turned by `angle` (up to 2π) about a line of the drawing: the line y = `at`
    /// (`axis` "x") or x = `at` (`axis` "y"). The region must lie on one side of it.
    Revolve { axis: Axis, at: f64, angle: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    #[default]
    X,
    Y,
}

/// Which elements fill the 3D shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Elements3 {
    /// Bricks where the region can be mapped or swept, else tetrahedra (and the mesh says why).
    #[default]
    Auto,
    /// 27-node bricks only (refused, saying why, when the region cannot be mapped).
    Bricks,
    /// 10-node tetrahedra.
    Tets,
}

/// Who makes the 3D mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mesher3 {
    /// Datum Flow's own: mapped and swept bricks, or the drawing's triangles swept and cut into tetrahedra.
    #[default]
    Own,
    /// Gmsh, a separate program the person installs (never bundled): 10-node tetrahedra.
    Gmsh,
}

/// The 3D shape and its mesh settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Three {
    pub sweep: Sweep3,
    #[serde(default)]
    pub elements: Elements3,
    #[serde(default)]
    pub mesher: Mesher3,
    /// Element size (m); 0 = automatic (a few thousand elements).
    #[serde(default)]
    pub size: f64,
    /// Elements through the depth or round the turn; 0 = from the size.
    #[serde(default)]
    pub layers: u32,
    /// The boundaries of the end caps (0.2.12): where the sweep starts (the drawing's own plane)
    /// and where it ends, by id; 0 = a fixed wall. Left out of the file while 0.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub start: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub end: u32,
}
impl Default for Three {
    fn default() -> Self {
        Three { sweep: Sweep3::Extrude { depth: 0.1 }, elements: Elements3::Auto, mesher: Mesher3::Own, size: 0.0, layers: 0, start: 0, end: 0 }
    }
}
/// The most layers a 3D sweep may have.
pub const MAX_LAYERS3: u32 = 400;
impl Three {
    /// What is wrong with the settings, in plain words; None when they can be used.
    pub fn problem(&self) -> Option<String> {
        let ok = |v: f64| v.is_finite() && v.abs() < 1e9;
        match self.sweep {
            Sweep3::Extrude { depth } => {
                if !ok(depth) || depth <= 0.0 { return Some("The depth to extrude must be above zero.".into()); }
            }
            Sweep3::Revolve { at, angle, .. } => {
                if !ok(at) { return Some("The axis's position must be a number.".into()); }
                if !ok(angle) || angle <= 0.0 || angle > std::f64::consts::TAU * (1.0 + 1e-12) { return Some("The angle to revolve must be above 0° and at most 360°.".into()); }
            }
        }
        if !ok(self.size) || self.size < 0.0 { return Some("The 3D element size cannot be negative (0 means automatic).".into()); }
        if self.layers > MAX_LAYERS3 { return Some(format!("At most {MAX_LAYERS3} layers.")); }
        None
    }
    /// The angle to revolve, a full turn when within 10⁻⁹ of 2π (None for an extrusion).
    pub fn full_turn(&self) -> bool {
        matches!(self.sweep, Sweep3::Revolve { angle, .. } if (angle - std::f64::consts::TAU).abs() <= 1e-9)
    }
    /// A point of the drawing (x, y) carried a share `f` (0 to 1) of the way along the sweep, in
    /// the 3D model's axes: an extrusion moves it to z = f × depth; a revolve turns it about the
    /// axis by f × angle (a rotation, so no element is turned inside out).
    pub fn place(&self, p: [f64; 2], f: f64) -> [f64; 3] {
        match self.sweep {
            Sweep3::Extrude { depth } => [p[0], p[1], f * depth],
            Sweep3::Revolve { axis: Axis::X, at, angle } => {
                let (r, t) = (p[1] - at, f * angle);
                [p[0], at + r * t.cos(), r * t.sin()]
            }
            Sweep3::Revolve { axis: Axis::Y, at, angle } => {
                let (r, t) = (p[0] - at, f * angle);
                [at + r * t.cos(), p[1], -r * t.sin()]
            }
        }
    }
    /// The way back: a 3D point as (x, y) in the drawing and its share along the sweep. `side`
    /// is +1 when the drawing lies where y > at (axis x) or x > at (axis y), −1 on the other side.
    pub fn unplace(&self, q: [f64; 3], side: f64) -> ([f64; 2], f64) {
        match self.sweep {
            Sweep3::Extrude { depth } => ([q[0], q[1]], q[2] / depth),
            Sweep3::Revolve { axis, at, angle } => {
                let (a, u, v) = match axis { Axis::X => (q[0], q[1] - at, q[2]), Axis::Y => (q[1], q[0] - at, -q[2]) };
                let r = side * u.hypot(v);
                let t = (side * v).atan2(side * u).rem_euclid(std::f64::consts::TAU);
                // A point just short of the start reads as the start, not a full turn on.
                let t = if t > std::f64::consts::TAU - 1e-9 { 0.0 } else { t };
                let p = match axis { Axis::X => [a, at + r], Axis::Y => [at + r, a] };
                (p, t / angle)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub name: String,
    /// A line or two about the case (examples say what to look for).
    pub notes: String,
    pub units: Units,
    /// Snap grid of the drawing (m).
    pub grid: f64,
    pub shapes: Vec<Shape>,
    pub fluid: Fluid,
    pub physics: Physics,
    pub boundaries: Vec<Boundary>,
    pub mesh: MeshSettings,
    pub solver: SolverSettings,
    pub monitors: Vec<Monitor>,
    pub probes: Vec<Probe>,
    pub lines: Vec<Line>,
    /// Fields worked out by formulas (shown after solving, like the solved fields).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub formulas: Vec<FieldFormula>,
    /// Seed lines for particle paths.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub seeds: Vec<Seed>,
    /// Tutorial notes, one per view of the window ("geometry", "results", …): shown at the
    /// bottom right while that view is open.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tour: std::collections::BTreeMap<String, String>,
    pub view: View,
    /// The sketch the shapes were drawn with (the sketcher's own form, mm), kept so it opens
    /// again with its constraints and dimensions; none when the shapes were drawn directly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sketch: Option<serde_json::Value>,
    /// Named values that drive the model (`params`), what they drive (`uses`), and the sweep last set up.
    pub params: Vec<crate::params::Param>,
    pub uses: Vec<crate::params::Use>,
    pub sweep: crate::params::Sweep,
    /// The 3D shape made from the drawing (0.2.11): extruded or revolved, with its 3D mesh
    /// settings. None: a 2D model (left out of the file).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub three: Option<Three>,
}
impl Default for Model {
    fn default() -> Self {
        Model {
            name: "Untitled".into(), notes: String::new(), units: Units::SI, grid: 0.01, shapes: vec![], fluid: Fluid::default(), physics: Physics::default(),
            boundaries: vec![], mesh: MeshSettings::default(), solver: SolverSettings::default(), monitors: vec![], probes: vec![], lines: vec![], formulas: vec![], seeds: vec![], tour: Default::default(), view: View::default(), sketch: None, params: vec![], uses: vec![], sweep: Default::default(), three: None,
        }
    }
}

impl Model {
    pub fn shape(&self, id: u32) -> Option<&Shape> { self.shapes.iter().find(|s| s.id == id) }
    pub fn boundary(&self, id: u32) -> Option<&Boundary> { self.boundaries.iter().find(|b| b.id == id) }
    /// The boundary an edge belongs to.
    pub fn boundary_of(&self, e: EdgeRef) -> Option<&Boundary> { self.boundaries.iter().find(|b| b.edges.contains(&e)) }
    /// The next free id (shapes and boundaries share one counter).
    pub fn next_id(&self) -> u32 {
        self.shapes.iter().map(|s| s.id).chain(self.boundaries.iter().map(|b| b.id)).max().unwrap_or(0).saturating_add(1)
    }
    /// [x0, y0, x1, y1] of the flow region (the shapes that add to it).
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let mut it = self.shapes.iter().filter(|s| !s.hole).map(|s| s.geom.bounds());
        let first = it.next()?;
        Some(it.fold(first, |b, c| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[2]), b[3].max(c[3])]))
    }
    /// Whether an edge lies along the outline of a shape of the other kind, fluid against solid
    /// (0.2.6): an interface inside the region, which needs no boundary.
    pub fn interface(&self, e: EdgeRef) -> bool {
        let Some(s) = self.shape(e.shape) else { return false };
        if s.hole || self.bounds().is_none() { return false; }
        let b = self.bounds().unwrap_or([0.0; 4]);
        let tol = 1e-9 * (b[2] - b[0]).hypot(b[3] - b[1]).max(1e-300);
        let span = (b[2] - b[0]).hypot(b[3] - b[1]);
        let (o, st) = s.geom.outline(span / 256.0, 64);
        let i = e.edge as usize;
        let (a, z) = (st.get(i).copied().unwrap_or(0), st.get(i + 1).copied().unwrap_or(o.len()));
        let mut pts: Vec<[f64; 2]> = o[a..z].to_vec();
        pts.push(o[z % o.len()]);
        if pts.len() < 2 { return false; }
        // Three points inside the edge, along its points.
        let at = |f: f64| { let x = f * (pts.len() - 1) as f64; let k = (x.floor() as usize).min(pts.len() - 2); let r = x - k as f64; [pts[k][0] + r * (pts[k + 1][0] - pts[k][0]), pts[k][1] + r * (pts[k + 1][1] - pts[k][1])] };
        let probes = [at(0.25), at(0.5), at(0.75)];
        // Covered by another shape, inside it or along its outline, where a solid part is involved
        // (fluid against solid, a solid in the fluid, or two solids side by side).
        self.shapes.iter().filter(|t| t.id != s.id && !t.hole && (t.solid.is_some() || s.solid.is_some())).any(|t| {
            let (q, _) = t.geom.outline(span / 256.0, 64);
            let on = |p: &[f64; 2]| (0..q.len()).any(|k| {
                let (u, v) = (q[k], q[(k + 1) % q.len()]);
                let (dx, dy) = (v[0] - u[0], v[1] - u[1]);
                let l2 = dx * dx + dy * dy;
                let f = if l2 > 0.0 { (((p[0] - u[0]) * dx + (p[1] - u[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                (u[0] + f * dx - p[0]).hypot(u[1] + f * dy - p[1]) <= tol.max(span * 1e-6)
            });
            let inside = |p: &[f64; 2]| {
                let mut c = false;
                for k in 0..q.len() {
                    let (a, b) = (q[k], q[(k + 1) % q.len()]);
                    if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) { c = !c; }
                }
                c
            };
            // A fluid edge inside a solid is covered by it; a solid's edge, by the fluid around it.
            probes.iter().all(|p| on(p) || inside(p))
        })
    }
    /// Every edge of every shape.
    pub fn all_edges(&self) -> Vec<EdgeRef> {
        self.shapes.iter().flat_map(|s| (0..s.geom.edges() as u32).map(move |e| EdgeRef { shape: s.id, edge: e })).collect()
    }
    /// The name shown for an edge: its own name, or "Shape · side n".
    pub fn edge_name(&self, e: EdgeRef) -> String {
        match self.shape(e.shape) {
            Some(s) => match s.edges.get(e.edge as usize).filter(|n| !n.is_empty()) {
                Some(n) => n.clone(),
                None if s.geom.edges() == 1 => s.name.clone(),
                None => format!("{} · side {}", s.name, e.edge + 1),
            },
            None => format!("edge {}/{}", e.shape, e.edge),
        }
    }
    /// Check the drawing as a whole; the message says what to fix.
    pub fn check_geometry(&self) -> Result<(), String> {
        if !self.shapes.iter().any(|s| !s.hole) {
            return Err("There is nothing to mesh: draw the flow region first (Geometry › Rectangle, Circle or Polygon, or pick a template).".into());
        }
        for s in &self.shapes {
            if let Some(p) = s.geom.problem() {
                return Err(format!("\"{}\" cannot be used: {p}.", s.name));
            }
        }
        Ok(())
    }
    /// Make every value safe to work with: non-finite numbers and impossible settings go back to
    /// their defaults, references to things that no longer exist are dropped. Returns what changed.
    pub fn normalize(&mut self) -> Vec<String> {
        let mut notes = vec![];
        let d = Model::default();
        let fix = |v: &mut f64, lo: f64, hi: f64, def: f64, what: &str, notes: &mut Vec<String>| {
            if !v.is_finite() || *v < lo || *v > hi {
                notes.push(format!("{what} was out of range and was reset."));
                *v = def;
            }
        };
        fix(&mut self.grid, 1e-9, 1e6, d.grid, "The snap grid", &mut notes);
        let f = &mut self.fluid;
        let df = Fluid::default();
        fix(&mut f.rho, 1e-6, 1e6, df.rho, "The fluid's density", &mut notes);
        fix(&mut f.mu, 1e-12, 1e6, df.mu, "The fluid's viscosity", &mut notes);
        fix(&mut f.k, 1e-9, 1e6, df.k, "The fluid's conductivity", &mut notes);
        fix(&mut f.cp, 1e-6, 1e9, df.cp, "The fluid's specific heat", &mut notes);
        fix(&mut f.beta, -1.0, 1.0, df.beta, "The fluid's expansion coefficient", &mut notes);
        if f.viscosity.problem().is_some() {
            f.viscosity = Viscosity::Newtonian;
            notes.push("The fluid's viscosity law had impossible values and was set back to Newtonian.".into());
        }
        if f.mu_follows_t && crate::fluid::range(&f.preset).is_none() {
            f.mu_follows_t = false;
        }
        fix(&mut f.at, 1.0, 1e5, df.at, "The fluid's temperature", &mut notes);
        let p = &mut self.physics;
        fix(&mut p.gravity[0], -1e12, 1e12, 0.0, "Gravity", &mut notes);
        fix(&mut p.gravity[1], -1e12, 1e12, -G0, "Gravity", &mut notes);
        fix(&mut p.t_ref, 1.0, 1e5, 293.15, "The reference temperature", &mut notes);
        fix(&mut p.length, 0.0, 1e6, 0.0, "The reference length", &mut notes);
        fix(&mut p.depth, 1e-9, 1e6, 1.0, "The depth", &mut notes);
        if p.buoyancy && !p.heat {
            p.buoyancy = false;
        }
        if p.turbulence.problem().is_some() {
            p.turbulence.inlet_ratio = 3.0;
            notes.push("The turbulence's inlet ν̃/ν had an impossible value and was set back to 3.".into());
        }
        let m = &mut self.mesh;
        fix(&mut m.size, 0.0, 1e6, 0.0, "The element size", &mut notes);
        fix(&mut m.wall, 0.01, 1.0, 0.5, "The wall refinement", &mut notes);
        fix(&mut m.corner, 0.01, 1.0, 0.25, "The corner refinement", &mut notes);
        fix(&mut m.wake, 0.01, 1.0, 0.5, "The wake refinement", &mut notes);
        fix(&mut m.growth, 0.02, 2.0, 0.2, "The mesh growth rate", &mut notes);
        fix(&mut m.min_angle, 5.0, 33.0, 25.0, "The smallest mesh angle", &mut notes);
        if m.layers.count > 30 { m.layers.count = 30; notes.push("The number of boundary layers was cut to 30.".into()); }
        fix(&mut m.layers.first, 0.0, 1e6, 0.0, "The first boundary layer's thickness", &mut notes);
        fix(&mut m.layers.growth, 1.0, 3.0, 1.2, "The boundary layers' growth", &mut notes);
        let before = m.adapted.len();
        m.adapted.retain(|p| p.iter().all(|v| v.is_finite()) && p[2] > 0.0);
        m.adapted.truncate(100_000);
        if m.adapted.len() != before { notes.push("Adapted mesh sizes with impossible values were removed.".into()); }
        fix(&mut m.adapt.tol, 1e-6, 0.5, 0.002, "The adaptive refinement's tolerance", &mut notes);
        m.adapt.cycles = m.adapt.cycles.clamp(1, 12);
        m.adapt.max_elements = m.adapt.max_elements.clamp(1000, crate::model::MAX_ADAPT_ELEMENTS);
        let before = m.refine.len();
        m.refine.retain(|r| r.size.is_finite() && r.size > 0.0 && match &r.at {
            Target::Edge { .. } => true,
            Target::Point { x, y } => x.is_finite() && y.is_finite(),
            Target::Box { x0, y0, x1, y1 } => [x0, y0, x1, y1].iter().all(|v| v.is_finite()),
        });
        if m.refine.len() != before {
            notes.push("Local mesh sizes with impossible values were removed.".into());
        }
        let s = &mut self.solver;
        if s.max_iter == 0 || s.max_iter > 10_000 {
            s.max_iter = 40;
            notes.push("The iteration limit was reset.".into());
        }
        s.picard = s.picard.min(1000);
        if s.threads > 1024 {
            s.threads = 0;
            notes.push("The number of threads was out of range; every core is used.".into());
        }
        fix(&mut s.tol, 1e-14, 1e-1, 1e-8, "The convergence tolerance", &mut notes);
        fix(&mut s.grad_div, 0.0, 1e9, 0.0, "The grad-div weight", &mut notes);
        if s.su2.problem().is_some() {
            s.su2 = Su2Settings::default();
            notes.push("SU2's settings could not be used and were set back to their defaults.".into());
        }
        if s.openfoam.problem().is_some() {
            s.openfoam = OpenFoamSettings::default();
            notes.push("OpenFOAM's settings could not be used and were set back to their defaults.".into());
        }
        if s.time.problem().is_some() {
            s.time = TimeSettings { on: s.time.on, ..TimeSettings::default() };
            notes.push("The time settings could not be used and were set back to their defaults.".into());
        }
        for sh in &mut self.shapes {
            if sh.solid.as_ref().is_some_and(|x| x.problem().is_some()) {
                sh.solid = None;
                notes.push(format!("The material of {} could not be used and was removed.", sh.name));
            }
        }
        // Shapes: unique ids, an edge name per edge, no broken outlines kept silently.
        let mut seen = std::collections::HashSet::new();
        let before = self.shapes.len();
        self.shapes.retain(|s| s.id != 0 && seen.insert(s.id));
        if self.shapes.len() != before {
            notes.push("Shapes without a proper id were removed.".into());
        }
        for s in &mut self.shapes {
            if let Geom::Poly { pts, bulge } = &mut s.geom {
                bulge.resize(pts.len(), 0.0);
                for b in bulge.iter_mut() {
                    if !b.is_finite() || b.abs() > 1e3 { *b = 0.0; }
                }
            }
            s.edges.resize(s.geom.edges(), String::new());
            if s.name.is_empty() { s.name = format!("Shape {}", s.id); }
        }
        let before = self.shapes.len();
        self.shapes.retain(|s| s.geom.problem().is_none());
        if self.shapes.len() != before {
            notes.push(format!("{} shape(s) with a broken outline were removed.", before - self.shapes.len()));
        }
        // Boundaries: unique ids, each edge in one boundary only, only edges that exist.
        let shapes = &self.shapes;
        let exists = |e: &EdgeRef| shapes.iter().any(|s| s.id == e.shape && (e.edge as usize) < s.geom.edges());
        let mut used = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        let mut dropped = false;
        self.boundaries.retain(|b| b.id != 0 && !seen.contains(&b.id) && ids.insert(b.id));
        for b in &mut self.boundaries {
            let n = b.edges.len();
            b.edges.retain(|e| exists(e) && used.insert(*e));
            dropped |= b.edges.len() != n;
            match &mut b.kind {
                BcKind::Inlet { speed, profile, rate, formula, table } => {
                    if !speed.is_finite() || speed.abs() > 1e6 { *speed = 0.0; dropped = true; }
                    if rate.is_some_and(|q| !q.is_finite() || q.abs() > 1e9) { *rate = None; dropped = true; }
                    table.retain(|r| r[0].is_finite() && r[1].is_finite() && (0.0..=1.0).contains(&r[0]) && r[1].abs() < 1e6);
                    table.truncate(1000);
                    if formula.chars().count() > 400 { formula.clear(); }
                    if (*profile == Profile::Table && (table.len() < 2 || table.windows(2).any(|w| w[1][0] <= w[0][0]))) || (*profile == Profile::Formula && formula.trim().is_empty()) { *profile = Profile::Uniform; dropped = true; }
                }
                BcKind::Outlet { pressure } | BcKind::PressureInlet { pressure } => if !pressure.is_finite() || pressure.abs() > 1e12 { *pressure = 0.0; dropped = true; },
                BcKind::Periodic { pressure_drop, .. } => if !pressure_drop.is_finite() || pressure_drop.abs() > 1e12 { *pressure_drop = 0.0; dropped = true; },
                BcKind::Wall { u } => for v in u.iter_mut() { if !v.is_finite() || v.abs() > 1e6 { *v = 0.0; dropped = true; } },
                BcKind::Symmetry => {}
            }
            match &mut b.heat {
                HeatBc::Temperature { t } => if !t.is_finite() || *t <= 0.0 || *t > 1e5 { b.heat = HeatBc::Insulated; dropped = true; },
                HeatBc::Flux { q } => if !q.is_finite() || q.abs() > 1e12 { b.heat = HeatBc::Insulated; dropped = true; },
                HeatBc::Convective { h, t_inf } => if !h.is_finite() || *h <= 0.0 || *h > 1e9 || !t_inf.is_finite() || *t_inf <= 0.0 || *t_inf > 1e5 { b.heat = HeatBc::Insulated; dropped = true; },
                HeatBc::Insulated => {}
            }
            if b.name.is_empty() { b.name = format!("Boundary {}", b.id); }
        }
        if dropped {
            notes.push("Boundary settings that pointed at missing edges or had impossible values were reset.".into());
        }
        let bids: std::collections::HashSet<u32> = self.boundaries.iter().map(|b| b.id).collect();
        let before = self.monitors.len();
        self.monitors.retain(|m| match &m.kind {
            MonitorKind::Drag { boundary } | MonitorKind::Lift { boundary } | MonitorKind::FlowRate { boundary } | MonitorKind::MeanTemperature { boundary } | MonitorKind::HeatFlow { boundary } | MonitorKind::Nusselt { boundary } => bids.contains(boundary),
            MonitorKind::PressureDrop { from, to } => bids.contains(from) && bids.contains(to),
            MonitorKind::Speed { x, y } | MonitorKind::Temperature { x, y } => x.is_finite() && y.is_finite(),
            MonitorKind::HeatStored => true,
        });
        if self.monitors.len() != before {
            notes.push("Monitors of boundaries that no longer exist were removed.".into());
        }
        self.probes.retain(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
        self.lines.retain(|l| l.a.iter().chain(l.b.iter()).all(|v| v.is_finite()));
        for l in &mut self.lines { l.n = l.n.clamp(2, 5000); }
        self.seeds.retain(|l| l.a.iter().chain(l.b.iter()).all(|v| v.is_finite()));
        for l in &mut self.seeds { l.n = l.n.clamp(1, MAX_SEED_POINTS); }
        if self.formulas.len() > MAX_FORMULAS {
            self.formulas.truncate(MAX_FORMULAS);
            notes.push(format!("Only the first {MAX_FORMULAS} field formulas were kept."));
        }
        self.tour.retain(|k, v| TOUR_VIEWS.contains(&k.as_str()) && !v.trim().is_empty());
        for v in self.tour.values_mut() { if v.len() > 4000 { *v = v.chars().take(4000).collect(); } }
        for f in &mut self.formulas {
            if !FORMULA_KINDS.contains(&f.kind.as_str()) { f.kind.clear(); }
        }
        self.view.bands = self.view.bands.min(64);
        let before = self.view.ranges.len();
        self.view.ranges.retain(|k, r| k.len() < 40 && r[0].is_finite() && r[1].is_finite() && r[1] > r[0]);
        if self.view.ranges.len() != before {
            notes.push("Colour ranges with impossible values were set back to automatic.".into());
        }
        // Parameters: valid names, numbers, no repeats; uses that can be worked out; a sweep of numbers.
        let before = (self.params.len(), self.uses.len());
        let mut seen = vec![];
        self.params.retain(|p| {
            let ok = crate::params::bad_name(&p.name).is_none() && p.value.is_finite() && !seen.contains(&p.name);
            seen.push(p.name.clone());
            ok
        });
        self.params.truncate(200);
        let ps = self.params.clone();
        let mut targets = vec![];
        self.uses.retain(|u| {
            let ok = !u.target.is_empty() && !targets.contains(&u.target) && crate::params::eval(&u.expr, &ps).is_ok();
            targets.push(u.target.clone());
            ok
        });
        self.uses.truncate(500);
        if (self.params.len(), self.uses.len()) != before {
            notes.push("Some parameters or their uses could not be read and were left out.".into());
        }
        if self.three.as_ref().is_some_and(|t| t.problem().is_some()) {
            self.three = None;
            notes.push("The 3D shape's settings could not be used, so the model was read as 2D.".into());
        }
        // An end cap whose boundary is gone is a fixed wall again.
        let ids: Vec<u32> = self.boundaries.iter().map(|b| b.id).collect();
        if let Some(t) = self.three.as_mut() {
            for cap in [&mut t.start, &mut t.end] {
                if !ids.contains(cap) { *cap = 0; }
            }
        }
        self.sweep.values.retain(|x| x.is_finite());
        self.sweep.values.truncate(200);
        if !self.params.iter().any(|p| p.name == self.sweep.param) {
            self.sweep.param.clear();
        }
        notes
    }
}
