//! Datum Flow's engine: outside solvers, each a separate program the person installs (0.2.13:
//! SU2). Datum Flow writes the program's input files from the model and its mesh, runs the
//! program as its own process (never linked, never bundled), and reads the files it writes back
//! onto Datum Flow's own mesh, so the usual views, values and report work on its answer.

pub mod su2;
