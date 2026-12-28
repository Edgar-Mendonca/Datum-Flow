//! 3D meshing (0.2.11): the 3D mesh (`mesh3`), its elements (`elem`), the hexahedral mesher
//! from Datum Mesh (`hex`), the drawing's triangles swept into tetrahedra (`tets`), the shape
//! made from a model (`build`), the quality report (`quality`), mesh files (`msh`) and Gmsh run
//! as a separate program (`gmsh`).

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
