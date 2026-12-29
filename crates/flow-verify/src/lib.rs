//! Datum Flow's engine, part five: verification. Every case solves a problem whose answer is
//! known and compares; each comparison is one row of the report shown in Help › Verification and
//! one assertion of the test suite. A failing row blocks a release.

#![allow(clippy::needless_range_loop)]

pub mod cases;
pub mod external;
pub mod flow3;
pub mod gci;
pub mod linear;
pub mod meshing3;
pub mod parallel;
pub mod report;
pub mod run;
pub mod solids;
pub mod stabilised;
pub mod transient;
pub mod turbulence;

#[cfg(test)]
mod tests;

pub use run::{solve_model, Run};
