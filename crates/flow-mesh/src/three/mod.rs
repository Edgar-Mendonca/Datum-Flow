//! 3D meshing (0.2.11): the 3D mesh (`mesh3`), its elements (`elem`), the hexahedral mesher
//! from Datum Mesh (`hex`), the drawing's triangles swept into tetrahedra (`tets`), the shape
//! made from a model (`build`), the quality report (`quality`), mesh files (`msh`) and Gmsh run
//! as a separate program (`gmsh`).

// The mesher from Datum Mesh indexes its grids by position and spells NaN-safe tests as
// `!(x > 0.0)`, as Datum Mesh does; kept so.
#![allow(clippy::needless_range_loop, clippy::type_complexity, clippy::neg_cmp_op_on_partial_ord)]

pub mod build;
pub mod elem;
pub mod gmsh;
pub mod hex;
pub mod mesh3;
pub mod msh;
pub mod quality;
pub mod tets;

pub use mesh3::{BFace, Mesh3, Tag};

#[cfg(test)]
mod tests;
