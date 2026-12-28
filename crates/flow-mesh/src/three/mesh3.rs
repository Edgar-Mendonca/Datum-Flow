//! The 3D mesh (0.2.11): 27-node bricks or 10-node tetrahedra with shared node numbering (corner
//! nodes first, for the pressure of 0.2.12), every boundary face tagged by where it came from (a
//! 2D edge swept, an end cap, or a named surface of an imported mesh), and the checks that make
//! a mesh fit to solve on: every element's Jacobian positive, the boundary closed with outward
//! normals, no tetrahedron without a vertex inside the region.

use super::elem::{self, cross, dot, norm, sub, P};
use flow_core::model::EdgeRef;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Where a boundary face came from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Tag {
    /// The sweep of an edge of the drawing.
    Edge { shape: u32, edge: u32 },
    /// The end cap where the sweep starts (the drawing itself) or ends.
    Start,
    End,
    /// A named surface of an imported mesh, or a face found on it (split where it turns sharply).
    Named { name: String },
}

impl Tag {
    pub fn edge(e: EdgeRef) -> Tag {
        Tag::Edge { shape: e.shape, edge: e.edge }
    }
}

/// A boundary face: its element, the element's local face, and its tag (an index into `tags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BFace {
    pub el: u32,
    pub face: u8,
    pub tag: u32,
}

/// The 3D mesh.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh3 {
    /// Corner nodes first (`nv` of them), then mid-edge, face and centre nodes.
    pub nodes: Vec<P>,
    pub nv: usize,
    /// Nodes per element: 27 (bricks) or 10 (tetrahedra).
    pub per: usize,
    /// Element nodes, `per` for each element, in the order of `elem`.
    pub els: Vec<u32>,
    /// Each element's solid part (its shape's id), or 0 in the fluid.
    pub solid: Vec<u32>,
    pub faces: Vec<BFace>,
    pub tags: Vec<Tag>,
    /// How the mesh was made, for the report ("27-node bricks swept from …").
    pub method: String,
    /// Why the elements are what they are, when chosen automatically (bricks refused: why).
    pub choice: String,
    /// The volume of the geometry it was made from (m³), when known exactly.
    pub geom_volume: Option<f64>,
    /// Tetrahedra split at their centre because all four of their corners were on the boundary.
    pub split: usize,
}

/// The most elements of a 3D mesh in this release.
pub const MAX_ELEMENTS3: usize = 300_000;
/// The most nodes.
pub const MAX_NODES3: usize = 2_500_000;

impl Mesh3 {
    pub fn count(&self) -> usize {
        self.els.len() / self.per.max(1)
    }
    pub fn hex(&self) -> bool {
        self.per == 27
    }
    pub fn el(&self, e: usize) -> &[u32] {
        &self.els[e * self.per..(e + 1) * self.per]
    }
    pub fn xyz(&self, e: usize) -> Vec<P> {
        self.el(e).iter().map(|&n| self.nodes[n as usize]).collect()
    }
    /// The elements, as people say them.
    pub fn kind(&self) -> &'static str {
        if self.hex() { "27-node bricks" } else { "10-node tetrahedra" }
    }
    /// A boundary face's nodes (6 or 9), in face order (outward by the right-hand rule).
    pub fn face_nodes(&self, f: &BFace) -> Vec<u32> {
        let el = self.el(f.el as usize);
        elem::face_nodes(self.per, f.face as usize).iter().map(|&i| el[i]).collect()
    }
    pub fn face_xyz(&self, f: &BFace) -> Vec<P> {
        self.face_nodes(f).iter().map(|&n| self.nodes[n as usize]).collect()
    }
    /// The mesh's volume (m³), each element by its rule.
    pub fn volume(&self) -> f64 {
        (0..self.count()).map(|e| elem::volume(&self.xyz(e))).sum()
    }
    /// The size of the box round the mesh.
    pub fn span(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &self.nodes {
            for c in 0..3 {
                lo[c] = lo[c].min(p[c]);
                hi[c] = hi[c].max(p[c]);
            }
        }
        (0..3).map(|c| hi[c] - lo[c]).fold(0.0, f64::max).max(1e-300)
    }
    /// The boundary's area by tag (m²).
    pub fn tag_areas(&self) -> Vec<f64> {
        let mut a = vec![0.0; self.tags.len()];
        for f in &self.faces {
            a[f.tag as usize] += elem::face_points(&self.face_xyz(f)).iter().map(|q| norm(q.1)).sum::<f64>();
        }
        a
    }

    /// Build a mesh from elements of any numbering (every element `per` nodes, either way round):
    /// elements turned so their volume is positive, corner nodes renumbered first, unused nodes
    /// dropped, the boundary found and its faces tagged by `tag_of` (the face's sorted corner
    /// node ids in the caller's numbering → a tag), the rest grouped into named faces split where the surface turns more
    /// than 35° (as Datum Mesh does). Errs on a folded element or a face shared by three.
    pub fn assemble(nodes: Vec<P>, per: usize, mut els: Vec<u32>, solid: Vec<u32>, tag_of: &dyn Fn(&[u32]) -> Option<Tag>) -> Result<Mesh3, String> {
        if per != 10 && per != 27 {
            return Err("A 3D mesh here is of 10-node tetrahedra or 27-node bricks.".into());
        }
        let n = els.len() / per;
        if n == 0 {
            return Err("The mesh has no elements.".into());
        }
        if n > MAX_ELEMENTS3 || nodes.len() > MAX_NODES3 {
            return Err(format!("The mesh would have {n} elements and {} nodes; this release takes up to {MAX_ELEMENTS3} elements. Use a larger element size.", nodes.len()));
        }
        if els.iter().any(|&i| i as usize >= nodes.len()) || nodes.iter().flatten().any(|v| !v.is_finite()) {
            return Err("An element of the mesh refers to a node that is not there, or a node is not a number.".into());
        }
        // Turn mirrored elements.
        for e in 0..n {
            let el = &mut els[e * per..(e + 1) * per];
            let xyz: Vec<P> = el.iter().map(|&q| nodes[q as usize]).collect();
            if elem::volume(&xyz) < 0.0 {
                mirror(per, el);
            }
        }
        // Corners first.
        let nc = elem::corners(per);
        let mut map = vec![u32::MAX; nodes.len()];
        let mut out: Vec<P> = vec![];
        for e in 0..n {
            for &q in &els[e * per..e * per + nc] {
                if map[q as usize] == u32::MAX {
                    map[q as usize] = out.len() as u32;
                    out.push(nodes[q as usize]);
                }
            }
        }
        let nv = out.len();
        for e in 0..n {
            for &q in &els[e * per + nc..(e + 1) * per] {
                if map[q as usize] == u32::MAX {
                    map[q as usize] = out.len() as u32;
                    out.push(nodes[q as usize]);
                } else if (map[q as usize] as usize) < nv {
                    return Err("A mid-side node of the mesh is also a corner of another element.".into());
                }
            }
        }
        let mut inv = vec![0u32; out.len()];
        for (old, &new) in map.iter().enumerate() {
            if new != u32::MAX {
                inv[new as usize] = old as u32;
            }
        }
        for q in els.iter_mut() {
            *q = map[*q as usize];
        }
        let mut m = Mesh3 { nodes: out, nv, per, els, solid: if solid.len() == n { solid } else { vec![0; n] }, ..Default::default() };
        // Folded elements are refused, saying where.
        for e in 0..n {
            let (lo, _) = elem::det_range(&m.xyz(e));
            if !(lo > 0.0) {
                let c = m.centre(e);
                return Err(format!("Element {} of the mesh (near {:.4}, {:.4}, {:.4} m) is folded or turned inside out: its Jacobian is not above zero everywhere inside it.", e + 1, c[0], c[1], c[2]));
            }
        }
        // Tags are asked for by the caller's own node numbers.
        m.find_boundary(&|c: &[u32]| {
            let mut o: Vec<u32> = c.iter().map(|&q| inv[q as usize]).collect();
            o.sort_unstable();
            tag_of(&o)
        })?;
        Ok(m)
    }

    /// The centre of an element's corners.
    pub fn centre(&self, e: usize) -> P {
        let nc = elem::corners(self.per);
        let el = self.el(e);
        let mut c = [0.0; 3];
        for &q in &el[..nc] {
            for k in 0..3 {
                c[k] += self.nodes[q as usize][k] / nc as f64;
            }
        }
        c
    }

    /// Every element face by its sorted corners, with (element, local face) and how many have it.
    fn facet_map(&self) -> HashMap<[u32; 4], (u32, u8, u32)> {
        let nc = if self.hex() { 4 } else { 3 };
        let mut seen: HashMap<[u32; 4], (u32, u8, u32)> = HashMap::new();
        for e in 0..self.count() {
            let el = self.el(e);
            for k in 0..elem::faces_per(self.per) {
                let f = elem::face_nodes(self.per, k);
                let mut key = [u32::MAX; 4];
                for r in 0..nc {
                    key[r] = el[f[r]];
                }
                key.sort_unstable();
                let s = seen.entry(key).or_insert((e as u32, k as u8, 0));
                s.2 += 1;
            }
        }
        seen
    }

    /// Find the boundary faces (those of one element only) and tag them.
    fn find_boundary(&mut self, tag_of: &dyn Fn(&[u32]) -> Option<Tag>) -> Result<(), String> {
        let seen = self.facet_map();
        if let Some(k) = seen.values().find(|s| s.2 > 2) {
            return Err(format!("A face of element {} is shared by {} elements: elements overlap there.", k.0 + 1, k.2));
        }
        let mut outer: Vec<([u32; 4], u32, u8)> = seen.iter().filter(|s| s.1 .2 == 1).map(|(k, s)| (*k, s.0, s.1)).collect();
        outer.sort_unstable_by_key(|o| (o.1, o.2));
        let nc = if self.hex() { 4 } else { 3 };
        let mut tags: Vec<Tag> = vec![];
        let mut idx: HashMap<Tag, u32> = HashMap::new();
        let mut faces = vec![];
        let mut loose = vec![];
        for (key, e, k) in &outer {
            match tag_of(&key[..nc]) {
                Some(t) => {
                    let i = *idx.entry(t.clone()).or_insert_with(|| {
                        tags.push(t);
                        (tags.len() - 1) as u32
                    });
                    faces.push(BFace { el: *e, face: *k, tag: i });
                }
                None => loose.push(BFace { el: *e, face: *k, tag: 0 }),
            }
        }
        // Untagged faces: grouped where the surface is smooth (turns less than 35°).
        if !loose.is_empty() {
            let normal = |m: &Mesh3, f: &BFace| {
                let x = m.face_xyz(f);
                let v = cross(sub(x[1], x[0]), sub(x[2], x[0]));
                v.map(|c| c / norm(v).max(1e-300))
            };
            let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
            for (i, f) in loose.iter().enumerate() {
                let c = self.face_nodes(f);
                for r in 0..nc {
                    let (a, b) = (c[r], c[(r + 1) % nc]);
                    by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
                }
            }
            let cos_max = 35f64.to_radians().cos();
            let mut group = vec![usize::MAX; loose.len()];
            let mut count = 0;
            for start in 0..loose.len() {
                if group[start] != usize::MAX {
                    continue;
                }
                count += 1;
                let t = Tag::Named { name: format!("Face {count}") };
                tags.push(t);
                let ti = (tags.len() - 1) as u32;
                group[start] = ti as usize;
                let mut stack = vec![start];
                while let Some(i) = stack.pop() {
                    loose[i].tag = ti;
                    let ni = normal(self, &loose[i]);
                    let c = self.face_nodes(&loose[i]);
                    for r in 0..nc {
                        let (a, b) = (c[r], c[(r + 1) % nc]);
                        for &j in &by_edge[&(a.min(b), a.max(b))] {
                            if group[j] == usize::MAX && dot(ni, normal(self, &loose[j])) >= cos_max {
                                group[j] = ti as usize;
                                stack.push(j);
                            }
                        }
                    }
                }
            }
            faces.extend(loose);
        }
        self.faces = faces;
        self.tags = tags;
        Ok(())
    }

    /// Check a mesh read back from a file or the engine's own: indices in range, numbers finite,
    /// faces on real elements and tags.
    pub fn valid(&self) -> Result<(), String> {
        if !(self.per == 10 || self.per == 27) || !self.els.len().is_multiple_of(self.per) || self.count() == 0 {
            return Err("The 3D mesh has an unknown kind of element.".into());
        }
        if self.els.iter().any(|&i| i as usize >= self.nodes.len()) || self.nodes.iter().flatten().any(|v| !v.is_finite()) {
            return Err("The 3D mesh refers to a node that is not there.".into());
        }
        if self.faces.iter().any(|f| f.el as usize >= self.count() || f.face as usize >= elem::faces_per(self.per) || f.tag as usize >= self.tags.len()) {
            return Err("A boundary face of the 3D mesh refers to an element or tag that is not there.".into());
        }
        Ok(())
    }
}

/// Turn an element over (its numbering mirrored), keeping every mid-node on its edge or face.
pub fn mirror(per: usize, el: &mut [u32]) {
    if per == 10 {
        // Swap corners 1 and 2: edges (0,1)↔(2,0), (1,2) stays, (1,3)↔(2,3).
        el.swap(1, 2);
        let m = [el[4], el[5], el[6], el[7], el[8], el[9]];
        el[4..10].copy_from_slice(&[m[2], m[1], m[0], m[3], m[5], m[4]]);
        return;
    }
    // Bricks: the mirror ξ → −ξ (corner k ↔ the one across x), every node by its natural coordinates.
    let refs = elem::hex_ref();
    let old = el.to_vec();
    for (i, r) in refs.iter().enumerate() {
        let m = [-r[0], r[1], r[2]];
        let j = refs.iter().position(|q| *q == m).unwrap_or(i);
        el[i] = old[j];
    }
}

/// The checks of a mesh's boundary (verification rows and the quality report): faces once each,
/// closed, normals outward, and the divergence theorem.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Closure {
    /// Boundary faces.
    pub faces: usize,
    /// Faces with no tag.
    pub untagged: usize,
    /// Element faces shared by more than two elements.
    pub overlaps: usize,
    /// Edges of the boundary not met by exactly two boundary faces, once each way round.
    pub open_edges: usize,
    /// Boundary faces whose normal points into their element.
    pub inward: usize,
    /// |∮ n dA| over the total area (0 for a closed surface).
    pub normal_sum: f64,
    /// ∮ x·n dA / 3 (m³), and the mesh's volume by its elements.
    pub flux_volume: f64,
    pub volume: f64,
    pub area: f64,
}

/// Check the boundary.
pub fn closure(m: &Mesh3) -> Closure {
    let mut c = Closure { faces: m.faces.len(), ..Default::default() };
    c.overlaps = m.facet_map().values().filter(|s| s.2 > 2).count();
    c.untagged = m.faces.iter().filter(|f| f.tag as usize >= m.tags.len()).count();
    let nc = if m.hex() { 4 } else { 3 };
    // Each directed edge of the boundary faces once, and its reverse once.
    let mut dir: HashMap<(u32, u32), i32> = HashMap::new();
    let (mut ns, mut flux, mut area) = ([0.0; 3], 0.0, 0.0);
    for f in &m.faces {
        let q = m.face_nodes(f);
        for r in 0..nc {
            *dir.entry((q[r], q[(r + 1) % nc])).or_default() += 1;
        }
        let x = m.face_xyz(f);
        for (p, nv) in elem::face_points(&x) {
            for k in 0..3 {
                ns[k] += nv[k];
            }
            flux += dot(p, nv);
            area += norm(nv);
        }
        // Outward: the curved face's normal at its middle points away from a point just inside
        // the element there (the face's middle in the element's own coordinates, moved a little
        // towards the element's centre).
        let el = m.xyz(f.el as usize);
        let refs = if m.hex() { elem::hex_ref() } else { elem::tet_ref() };
        let fl = elem::face_nodes(m.per, f.face as usize);
        let rc = refs.iter().fold([0.0; 3], |a, r| [a[0] + r[0], a[1] + r[1], a[2] + r[2]]).map(|v| v / refs.len() as f64);
        let rf = fl[..nc].iter().fold([0.0; 3], |a, &i| [a[0] + refs[i][0], a[1] + refs[i][1], a[2] + refs[i][2]]).map(|v| v / nc as f64);
        let inside = elem::at(&el, [0, 1, 2].map(|k| rf[k] + 1e-3 * (rc[k] - rf[k])));
        let on = elem::at(&el, rf);
        let (s0, t0) = if nc == 4 { (0.0, 0.0) } else { (1.0 / 3.0, 1.0 / 3.0) };
        let (_, d) = elem::face_shape(x.len(), s0, t0);
        let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
        for (i, p) in x.iter().enumerate() {
            for k in 0..3 {
                a[k] += d[i][0] * p[k];
                b[k] += d[i][1] * p[k];
            }
        }
        if dot(cross(a, b), sub(on, inside)) <= 0.0 {
            c.inward += 1;
        }
    }
    c.open_edges = dir.iter().filter(|(&(a, b), &k)| k != 1 || dir.get(&(b, a)) != Some(&1)).count();
    c.normal_sum = norm(ns) / area.max(1e-300);
    c.flux_volume = flux / 3.0;
    c.volume = m.volume();
    c.area = area;
    c
}

/// Topological counts: corner vertices, element edges, element faces, elements; and the Euler
/// characteristic V − E + F − C (1 for a solid without tunnels or cavities).
pub fn topology(m: &Mesh3) -> (usize, usize, usize, usize, i64) {
    let mut edges: std::collections::HashSet<(u32, u32)> = Default::default();
    let mut faces: std::collections::HashSet<[u32; 4]> = Default::default();
    let mut verts: std::collections::HashSet<u32> = Default::default();
    let nc = if m.hex() { 4 } else { 3 };
    for e in 0..m.count() {
        let el = m.el(e);
        let list: Vec<(usize, usize)> = if m.hex() { elem::HEX_EDGES.to_vec() } else { elem::TET_EDGES.to_vec() };
        for (a, b) in list {
            edges.insert((el[a].min(el[b]), el[a].max(el[b])));
        }
        for k in 0..elem::faces_per(m.per) {
            let f = elem::face_nodes(m.per, k);
            let mut key = [u32::MAX; 4];
            for r in 0..nc {
                key[r] = el[f[r]];
            }
            key.sort_unstable();
            faces.insert(key);
        }
        for &q in &el[..elem::corners(m.per)] {
            verts.insert(q);
        }
    }
    let (v, e, f, c) = (verts.len(), edges.len(), faces.len(), m.count());
    (v, e, f, c, v as i64 - e as i64 + f as i64 - c as i64)
}

/// Whether each node lies on the boundary.
pub fn on_boundary(m: &Mesh3) -> Vec<bool> {
    let mut on = vec![false; m.nodes.len()];
    for f in &m.faces {
        for q in m.face_nodes(f) {
            on[q as usize] = true;
        }
    }
    on
}

/// Tetrahedra whose four corners are all on the boundary (none inside the region): Taylor–Hood
/// P2–P1 is proved stable when every tetrahedron has a vertex inside (Boffi, Brezzi and Fortin
/// 2008, Theorem 8.2).
pub fn no_inner_vertex(m: &Mesh3) -> Vec<usize> {
    if m.hex() {
        return vec![];
    }
    let on = on_boundary(m);
    (0..m.count()).filter(|&e| m.el(e)[..4].iter().all(|&q| on[q as usize])).collect()
}

/// Split every tetrahedron without an inner vertex at its centre into four (the centre is
/// inside the region), keeping the 10-node elements conforming: its faces are unchanged, the
/// four new edges get mid-nodes on the element's own (curved) map. Returns how many were split.
pub fn split_boundary_tets(m: &mut Mesh3) -> usize {
    let bad = no_inner_vertex(m);
    if bad.is_empty() {
        return 0;
    }
    let tags: HashMap<(u32, u8), u32> = m.faces.iter().map(|f| ((f.el, f.face), f.tag)).collect();
    let is_bad: std::collections::HashSet<usize> = bad.iter().copied().collect();
    let mut nodes = m.nodes.clone();
    let mut els: Vec<u32> = vec![];
    let mut solid = vec![];
    let mut faces = vec![];
    let n = m.count();
    for e in 0..n {
        let el = m.el(e).to_vec();
        if !is_bad.contains(&e) {
            let ne = (els.len() / 10) as u32;
            for k in 0..4u8 {
                if let Some(&t) = tags.get(&(e as u32, k)) {
                    faces.push(BFace { el: ne, face: k, tag: t });
                }
            }
            els.extend(&el);
            solid.push(m.solid[e]);
            continue;
        }
        let xyz = m.xyz(e);
        let add = |nodes: &mut Vec<P>, x: P| {
            nodes.push(elem::at(&xyz, x));
            (nodes.len() - 1) as u32
        };
        // The centre (L = ¼ each) and the mid-points of corner–centre (L = 5/8 at the corner, 1/8 others).
        let c = add(&mut nodes, [0.25; 3]);
        let refs = elem::tet_ref();
        let mids: Vec<u32> = (0..4).map(|k| add(&mut nodes, [0, 1, 2].map(|i| 0.125 + 0.5 * refs[k][i]))).collect();
        // Each face k (opposite corner k) with the centre: corners f0, f1, f2 then the centre as
        // corner 3 of a new element whose face 3 is the old face (TET_FACES[3] = [0, 2, 1]).
        for k in 0..4usize {
            let f = elem::TET_FACES[k];
            // New element corners: (f0, f2, f1, centre): its face 3 = [0, 2, 1] → (f0, f1, f2), outward as before.
            let cs = [f[0], f[2], f[1]];
            let mut ne = vec![el[cs[0]], el[cs[1]], el[cs[2]], c];
            // Mid-edge nodes of (0,1), (1,2), (2,0) from the old element; (0,3), (1,3), (2,3) new.
            for (a, b) in [(cs[0], cs[1]), (cs[1], cs[2]), (cs[2], cs[0])] {
                ne.push(el[4 + elem::tet_edge(a, b)]);
            }
            for &a in &cs {
                ne.push(mids[a]);
            }
            let id = (els.len() / 10) as u32;
            if let Some(&t) = tags.get(&(e as u32, k as u8)) {
                faces.push(BFace { el: id, face: 3, tag: t });
            }
            els.extend(ne);
            solid.push(m.solid[e]);
        }
    }
    // The new nodes are not corners: corners stay first only if added after `nv`; they are
    // centres (corners of the new elements), so renumber corners first again.
    let (per, tagsv) = (10, m.tags.clone());
    let face_tags: HashMap<(u32, u8), u32> = faces.iter().map(|f| ((f.el, f.face), f.tag)).collect();
    let mut fresh = match Mesh3::assemble(nodes, per, els.clone(), solid, &|_| None) {
        Ok(x) => x,
        Err(_) => return 0,
    };
    // Tags carried over by element and face (assemble keeps the element order).
    fresh.tags = tagsv;
    let mut fs = vec![];
    for f in &fresh.faces {
        if let Some(&t) = face_tags.get(&(f.el, f.face)) {
            fs.push(BFace { tag: t, ..*f });
        }
    }
    fresh.faces = fs;
    let kept = (m.method.clone(), m.choice.clone(), m.geom_volume, m.split);
    *m = fresh;
    (m.method, m.choice, m.geom_volume) = (kept.0, kept.1, kept.2);
    m.split = kept.3 + bad.len();
    bad.len()
}

/// A unit cube in n³ 27-node bricks, faces tagged by the side they are on.
pub fn cube(n: usize) -> Mesh3 {
    let k = 2 * n + 1;
    let id = |i: usize, j: usize, l: usize| (i + k * (j + k * l)) as u32;
    let mut nodes = vec![];
    for l in 0..k {
        for j in 0..k {
            for i in 0..k {
                nodes.push([i as f64 / (k - 1) as f64, j as f64 / (k - 1) as f64, l as f64 / (k - 1) as f64]);
            }
        }
    }
    let refs = elem::hex_ref();
    let mut els = vec![];
    for c in 0..n {
        for b in 0..n {
            for a in 0..n {
                for r in &refs {
                    let o = r.map(|v| (v + 1.0) as usize);
                    els.push(id(2 * a + o[0], 2 * b + o[1], 2 * c + o[2]));
                }
            }
        }
    }
    let pts = nodes.clone();
    Mesh3::assemble(nodes, 27, els, vec![], &|c| {
        let p: Vec<P> = c.iter().map(|&q| pts[q as usize]).collect();
        (0..3).find_map(|d| {
            if p.iter().all(|x| x[d] == 0.0) { Some(Tag::Named { name: format!("{d}-") }) } else if p.iter().all(|x| x[d] == 1.0) { Some(Tag::Named { name: format!("{d}+") }) } else { None }
        })
    })
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cube_of_bricks_is_closed_and_counts_its_nodes() {
        let m = cube(2);
        assert_eq!(m.nodes.len(), 5 * 5 * 5);
        assert_eq!(m.nv, 27);
        let c = closure(&m);
        assert_eq!((c.faces, c.untagged, c.overlaps, c.open_edges, c.inward), (24, 0, 0, 0, 0));
        assert!(c.normal_sum < 1e-14 && (c.flux_volume - 1.0).abs() < 1e-13 && (c.volume - 1.0).abs() < 1e-13);
        assert_eq!(m.tags.len(), 6);
        let (v, e, f, cc, chi) = topology(&m);
        assert_eq!(v + e + f + cc, m.nodes.len());
        assert_eq!(chi, 1);
        // A mirrored element is turned back.
        let mut els = m.els.clone();
        mirror(27, &mut els[..27]);
        let n2 = Mesh3::assemble(m.nodes.clone(), 27, els, vec![], &|_| None).unwrap();
        assert!((n2.volume() - 1.0).abs() < 1e-13);
        assert_eq!(closure(&n2).inward, 0);
    }
}
