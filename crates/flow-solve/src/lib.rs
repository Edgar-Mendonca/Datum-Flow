//! Datum Flow's engine, part three: the flow solver. Steady or time-dependent (`time`), laminar, incompressible flow with
//! heat and buoyancy on Taylor–Hood elements (quadratic velocity and temperature, linear
//! pressure), one coupled system solved by Picard then Newton with a sparse direct LU, or for large models
//! by GMRES with a block preconditioner (`iterative`).

// Element loops index several small arrays by the same counter; that is the clearest way to write them.
#![allow(clippy::needless_range_loop)]

pub mod advice;
pub mod amg;
pub mod assemble;
pub mod fe;
pub mod iterative;
pub mod krylov;
pub mod par;
pub mod setup;
pub mod solve;
pub mod sparse;
pub mod three;
pub mod time;
pub mod turb;
pub mod wall;

pub use assemble::Dofs;
pub use setup::Setup;
pub use solve::{solve, Row, Solved, State, Stats, Step};
pub use iterative::{Auto, Iterative};
pub use sparse::{Blocks, Csc, LinearReport, LinearSolver, SparseLu};
pub use time::{march, Hooks, Marched, TimeRow, TimeStep};

#[cfg(test)]
mod tests;
