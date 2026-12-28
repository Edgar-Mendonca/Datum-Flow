//! Steady incompressible flow in 3D (0.2.12): Taylor–Hood on 27-node bricks (Q2 velocity,
//! continuous trilinear Q1 pressure) and on 10-node tetrahedra (P2–P1), Picard then Newton with a
//! line search and continuation, as in 2D. The linear solves go through the same `LinearSolver`
//! (the direct LU, or GMRES with the block preconditioner for large models), and the assembly is
//! shared over the threads by owners, the same to the last bit on any number of them.
//!
//! On stability (Boffi, Brezzi & Fortin 2008, §8): P2–P1 on tetrahedra is stable when every
//! tetrahedron has a corner inside the region (Theorem 8.2; the 3D mesher splits those that have
//! none), and the brick pair must be the full 27-node Q2 with continuous Q1 pressure, not the
//! 20-node serendipity element (Šístek et al. 2011, §5.2). `infsup` measures the discrete
//! inf–sup constant of small meshes for the verification report.

pub mod assemble;
pub mod fe;
pub mod infsup;
pub mod par;
pub mod setup;
pub mod solve;

pub use assemble::{assemble3, mass_diagonal3, pattern, Free3};
pub use solve::{solve3, Solved3, Step3};

use flow_mesh::three::elem::P;
use std::sync::Arc;

/// Where each unknown lives: three velocities per node (node by node), then a pressure per corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dofs3 {
    pub nn: usize,
    pub nv: usize,
}
impl Dofs3 {
    pub fn of(m: &flow_mesh::three::Mesh3) -> Dofs3 {
        Dofs3 { nn: m.nodes.len(), nv: m.nv }
    }
    pub fn n(&self) -> usize {
        3 * self.nn + self.nv
    }
    #[inline]
    pub fn u(&self, node: usize, c: usize) -> usize {
        3 * node + c
    }
    #[inline]
    pub fn p(&self, corner: usize) -> usize {
        3 * self.nn + corner
    }
}

pub type VecFn3 = Arc<dyn Fn(P) -> P + Send + Sync>;

/// The 3D problem: the fluid, which velocities are fixed and at what value, the open faces.
#[derive(Clone)]
pub struct Setup3 {
    pub rho: f64,
    pub mu: f64,
    pub grad_div: f64,
    /// Fixed velocity components, three per node (x, y, z); None = free.
    pub vel: Vec<Option<f64>>,
    /// A corner whose pressure is held at zero (closed regions).
    pub pin: Option<usize>,
    /// Boundary faces (index into the mesh's faces) open to a pressure (Pa).
    pub outlets: Vec<(usize, f64)>,
    /// Body force per volume (N/m³), for exact solutions.
    pub force: Option<VecFn3>,
}

impl Setup3 {
    /// Nothing fixed, no loads.
    pub fn new(m: &flow_mesh::three::Mesh3, rho: f64, mu: f64) -> Setup3 {
        Setup3 { rho, mu, grad_div: 0.0, vel: vec![None; 3 * m.nodes.len()], pin: None, outlets: vec![], force: None }
    }
    /// Fix the velocity on every boundary node to `u(x)` and pin the pressure.
    pub fn enclose(&mut self, m: &flow_mesh::three::Mesh3, u: impl Fn(P) -> P) {
        for n in flow_mesh::three::mesh3::on_boundary(m).iter().enumerate().filter(|b| *b.1).map(|b| b.0) {
            let v = u(m.nodes[n]);
            for c in 0..3 {
                self.vel[3 * n + c] = Some(v[c]);
            }
        }
        self.pin = Some(0);
    }
}

/// The solution as fields: velocity at every node, pressure at every corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State3 {
    pub u: Vec<P>,
    pub p: Vec<f64>,
}
impl State3 {
    pub fn from_vec(d: Dofs3, x: &[f64]) -> State3 {
        State3 { u: (0..d.nn).map(|i| [x[3 * i], x[3 * i + 1], x[3 * i + 2]]).collect(), p: x[3 * d.nn..].to_vec() }
    }
    pub fn to_vec(&self, d: Dofs3) -> Vec<f64> {
        let mut x = vec![0.0; d.n()];
        for (i, u) in self.u.iter().enumerate().take(d.nn) {
            x[3 * i..3 * i + 3].copy_from_slice(u);
        }
        for (i, p) in self.p.iter().enumerate().take(d.nv) {
            x[3 * d.nn + i] = *p;
        }
        x
    }
}

#[cfg(test)]
mod tests;
