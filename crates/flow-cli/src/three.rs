//! The 3D mesh of the session (0.2.11): made from the model's 3D shape (Flow's own mesher or
//! Gmsh), or read from a file, and sent to the window as its outer surface (each curved face cut
//! into flat triangles through its mid-nodes), its element edges, a tag per face and the quality
//! report. An imported mesh is kept while the model is edited (it does not come from the
//! drawing); a mesh made from the drawing is shown only while the drawing is as it was made from.

use flow_core::model::{EdgeRef, Mesher3, Model, Sweep3};
use flow_mesh::three::quality::{report, Report};
use flow_mesh::three::{self as t3, Mesh3, Tag};
use serde::Serialize;
use std::sync::Arc;

type R<T> = Result<T, String>;

/// A 3D mesh held by the session.
#[derive(Clone)]
pub struct Held {
    pub mesh: Arc<Mesh3>,
    pub report: Report,
    /// Each element's scaled Jacobian.
    pub sj: Vec<f32>,
    pub seconds: f64,
    /// The file it was read from (None: made from the drawing).
    pub imported: Option<String>,
    /// What it was made from (`key`), so it is shown only while the drawing is the same.
    pub key: u64,
}

/// A fingerprint of what a 3D mesh made from the drawing depends on: the shapes, the 2D mesh
/// settings and the 3D shape (FNV-1a of their JSON).
pub fn key(m: &Model) -> u64 {
    let text = serde_json::to_string(&serde_json::json!([m.shapes, m.mesh, m.three])).unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// One boundary tag as the window shows it.
#[derive(Clone, Debug, Serialize)]
pub struct TagView {
    pub name: String,
    /// "edge" (the sweep of a 2D edge), "start", "end" or "named".
    pub kind: &'static str,
    /// The boundary of the 2D edge (0: none), and its kind ("inlet", "wall", …; "" for none).
    pub boundary: u32,
    /// The boundary's name ("" for none).
    pub bname: String,
    pub bc: String,
    pub faces: usize,
    pub area: f64,
}

/// The 3D mesh for the window.
#[derive(Clone, Debug, Serialize)]
pub struct Mesh3View {
    /// The surface's points (x, y, z, f32), its triangles, each triangle's tag and the scaled
    /// Jacobian of its element, and which of its sides are element edges (bits 0–2).
    pub nodes: Vec<f32>,
    pub tris: Vec<u32>,
    pub tri_tag: Vec<u32>,
    pub tri_q: Vec<f32>,
    pub tri_edges: Vec<u8>,
    pub tags: Vec<TagView>,
    pub report: Report,
    /// [x0, y0, z0, x1, y1, z1] (m).
    pub bounds: [f64; 6],
    pub seconds: f64,
    pub imported: Option<String>,
    pub hex: bool,
}

/// What a tag is called: the 2D edge's name, the caps by the sweep, or the file's name.
pub fn tag_name(m: &Model, t: &Tag) -> String {
    let extrude = !matches!(m.three.as_ref().map(|x| &x.sweep), Some(Sweep3::Revolve { .. }));
    match t {
        Tag::Edge { shape, edge } => m.edge_name(EdgeRef { shape: *shape, edge: *edge }),
        Tag::Start => if extrude { "Back (z = 0)".into() } else { "Start of the turn".into() },
        Tag::End => if extrude { "Front (z = depth)".into() } else { "End of the turn".into() },
        Tag::Named { name } => name.clone(),
    }
}

fn bc_name(k: &flow_core::model::BcKind) -> &'static str {
    use flow_core::model::BcKind::*;
    match k {
        Inlet { .. } => "inlet",
        Outlet { .. } => "outlet",
        PressureInlet { .. } => "pressure_inlet",
        Wall { .. } => "wall",
        Symmetry => "symmetry",
        Periodic { .. } => "periodic",
    }
}

impl Held {
    pub fn new(ms: Mesh3, seconds: f64, imported: Option<String>, key: u64) -> Held {
        let (report, sj) = report(&ms);
        Held { mesh: Arc::new(ms), report, sj, seconds, imported, key }
    }
    /// The window's view of the mesh.
    pub fn view(&self, m: &Model) -> Mesh3View {
        let ms = &*self.mesh;
        let mut map = vec![u32::MAX; ms.nodes.len()];
        let mut nodes: Vec<f32> = vec![];
        let mut id = |q: u32, nodes: &mut Vec<f32>| {
            if map[q as usize] == u32::MAX {
                map[q as usize] = (nodes.len() / 3) as u32;
                nodes.extend(ms.nodes[q as usize].map(|v| v as f32));
            }
            map[q as usize]
        };
        let (mut tris, mut tri_tag, mut tri_q, mut tri_edges) = (vec![], vec![], vec![], vec![]);
        for f in &ms.faces {
            let q: Vec<u32> = ms.face_nodes(f).iter().map(|&n| id(n, &mut nodes)).collect();
            // Each face in flat triangles through its mid-nodes (and centre), with which of each
            // triangle's sides (bits 0, 1, 2: a→b, b→c, c→a) are sides of the element's face, so
            // the window can draw the element edges as it paints the faces back to front.
            let sub: &[([usize; 3], u8)] = if q.len() == 9 {
                &[([0, 4, 8], 0b001), ([0, 8, 7], 0b100), ([4, 1, 5], 0b011), ([4, 5, 8], 0), ([8, 5, 2], 0b010), ([8, 2, 6], 0b010), ([7, 8, 6], 0), ([7, 6, 3], 0b110)]
            } else {
                &[([0, 3, 5], 0b101), ([3, 1, 4], 0b011), ([5, 4, 2], 0b110), ([3, 4, 5], 0)]
            };
            for (s, e) in sub {
                tris.extend(s.map(|i| q[i]));
                tri_tag.push(f.tag);
                tri_q.push(self.sj.get(f.el as usize).copied().unwrap_or(1.0));
                tri_edges.push(*e);
            }
        }
        let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for p in &ms.nodes {
            for c in 0..3 {
                b[c] = b[c].min(p[c]);
                b[c + 3] = b[c + 3].max(p[c]);
            }
        }
        let tags = ms.tags.iter().enumerate().map(|(k, t)| {
            let (kind, boundary, bname, bc) = match t {
                Tag::Edge { shape, edge } => match m.boundary_of(EdgeRef { shape: *shape, edge: *edge }) {
                    Some(bd) => ("edge", bd.id, bd.name.clone(), bc_name(&bd.kind).to_string()),
                    None => ("edge", 0, String::new(), String::new()),
                },
                Tag::Start => ("start", 0, String::new(), String::new()),
                Tag::End => ("end", 0, String::new(), String::new()),
                Tag::Named { .. } => ("named", 0, String::new(), String::new()),
            };
            TagView { name: tag_name(m, t), kind, boundary, bname, bc, faces: self.report.tags.get(k).map(|x| x.faces).unwrap_or(0), area: self.report.tags.get(k).map(|x| x.area).unwrap_or(0.0) }
        }).collect();
        Mesh3View { nodes, tris, tri_tag, tri_q, tri_edges, tags, report: self.report.clone(), bounds: b, seconds: self.seconds, imported: self.imported.clone(), hex: ms.hex() }
    }
}

/// Make the model's 3D mesh: its own mesher or Gmsh (`gmsh`: the path set under Options, or empty).
pub fn make(m: &Model, gmsh: &str) -> R<Held> {
    let t0 = std::time::Instant::now();
    let three = t3::build::three(m)?;
    let ms = match three.mesher {
        Mesher3::Own => t3::build::mesh3(m)?,
        Mesher3::Gmsh => t3::gmsh::mesh(m, gmsh)?,
    };
    Ok(Held::new(ms, t0.elapsed().as_secs_f64(), None, key(m)))
}

/// Read a 3D mesh file (`.msh` or `.inp`), its lengths × `scale` to metres.
pub fn import(name: &str, text: &str, scale: f64) -> R<Held> {
    if !(scale.is_finite() && scale > 0.0) {
        return Err("The length unit of the file must be above zero.".into());
    }
    let t0 = std::time::Instant::now();
    let ms = t3::msh::read(name, text, scale)?;
    Ok(Held::new(ms, t0.elapsed().as_secs_f64(), Some(name.rsplit(['/', '\\']).next().unwrap_or(name).to_string()), 0))
}

/// The mesh as Gmsh's `.msh` 4.1, each tag a physical surface named as the window names it.
pub fn msh(h: &Held, m: &Model) -> String {
    t3::msh::write_msh(&h.mesh, &|t| tag_name(m, t))
}
