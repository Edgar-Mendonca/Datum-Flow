//! Mesh files (0.2.11): Gmsh's `.msh` (ASCII, format 2.2 or 4.1) and `.inp` in the CalculiX
//! input format read (the readers are Datum Mesh's, from Datum Mesh, changed to read 27-node
//! bricks and to hand back raw elements), and `.msh` 4.1 written. A mesh read in linear elements
//! (4-node tetrahedra, 8-node bricks) or in 20-node bricks is made quadratic with straight sides
//! (10-node tetrahedra, 27-node bricks), and the file says so in its method.

use super::elem::{self, P};
use super::mesh3::{Mesh3, Tag};
use std::collections::HashMap;

/// Elements as read: in our node order, of one kind, with the named faces by their corners and
/// node sets (an `.inp`), and each element's physical volume (a `.msh`, when every one has one).
#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub nodes: Vec<P>,
    pub els: Vec<Vec<u32>>,
    pub hex: bool,
    pub named: Vec<(String, Vec<Vec<u32>>)>,
    pub sets: Vec<(String, std::collections::HashSet<u32>)>,
    pub vols: Vec<usize>,
    pub vol_names: Vec<(usize, String)>,
}

/// Read a mesh file by its name's extension (`.msh` or `.inp`), lengths × `scale` to metres, as a `Mesh3`.
pub fn read(name: &str, text: &str, scale: f64) -> Result<Mesh3, String> {
    let low = name.to_ascii_lowercase();
    let raw = if low.ends_with(".inp") { read_inp(text, scale)? } else if low.ends_with(".msh") || text.contains("$MeshFormat") { read_msh(text, scale)? } else { return Err("Datum Flow reads 3D meshes from .msh (Gmsh, ASCII) and .inp files.".into()) };
    let mut m = to_mesh3(raw)?;
    m.method = format!("{}, read from {}{}", m.kind(), name.rsplit(['/', '\\']).next().unwrap_or(name), if m.method.is_empty() { String::new() } else { format!(" ({})", m.method) });
    let n = super::mesh3::split_boundary_tets(&mut m);
    if n > 0 {
        m.method += &format!("; {n} tetrahedra with no corner inside the region were split at their centre");
    }
    Ok(m)
}

/// The raw elements as a `Mesh3`: made quadratic where they are not (straight sides), faces
/// tagged by the file's named surfaces (then node sets), the rest grouped where the surface is smooth.
pub fn to_mesh3(r: Raw) -> Result<Mesh3, String> {
    let per0 = r.els.first().map(|e| e.len()).unwrap_or(0);
    let mut nodes = r.nodes.clone();
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    let mut faces: HashMap<[u32; 4], u32> = HashMap::new();
    let add = |nodes: &mut Vec<P>, p: P| {
        nodes.push(p);
        (nodes.len() - 1) as u32
    };
    let mut els: Vec<u32> = vec![];
    let note;
    if r.hex {
        note = match per0 { 8 => "made 27-node from 8-node bricks, straight sides", 20 => "made 27-node from 20-node bricks", _ => "" };
        for e in &r.els {
            let mut el = e.clone();
            if per0 == 8 {
                for (a, b) in elem::HEX_EDGES {
                    let k = (el[a].min(el[b]), el[a].max(el[b]));
                    let id = match edges.get(&k) { Some(&i) => i, None => { let (p, q) = (nodes[el[a] as usize], nodes[el[b] as usize]); let i = add(&mut nodes, [0, 1, 2].map(|c| (p[c] + q[c]) / 2.0)); edges.insert(k, i); i } };
                    el.push(id);
                }
            }
            if el.len() == 20 {
                // Face centres: of the 8-node face (serendipity), −¼ Σ corners + ½ Σ mid-edges; the
                // centre of the 20-node brick, −¼ Σ corners + ¼ Σ mid-edges.
                for (k, f) in elem::HEX_FACES.iter().enumerate() {
                    let mut key = [el[f[0]], el[f[1]], el[f[2]], el[f[3]]];
                    key.sort_unstable();
                    let id = match faces.get(&key) {
                        Some(&i) => i,
                        None => {
                            let fnodes = elem::face_nodes(27, k);
                            let mut p = [0.0; 3];
                            for (j, &i) in fnodes[..8].iter().enumerate() {
                                let w = if j < 4 { -0.25 } else { 0.5 };
                                for c in 0..3 { p[c] += w * nodes[el[i] as usize][c]; }
                            }
                            let i = add(&mut nodes, p);
                            faces.insert(key, i);
                            i
                        }
                    };
                    el.push(id);
                }
                let mut p = [0.0; 3];
                for (j, &i) in el[..20].iter().enumerate() {
                    let w = if j < 8 { -0.25 } else { 0.25 };
                    for c in 0..3 { p[c] += w * nodes[i as usize][c]; }
                }
                el.push(add(&mut nodes, p));
            }
            els.extend(el);
        }
    } else {
        note = if per0 == 4 { "made 10-node from 4-node tetrahedra, straight sides" } else { "" };
        for e in &r.els {
            let mut el = e.clone();
            if per0 == 4 {
                for (a, b) in elem::TET_EDGES {
                    let k = (el[a].min(el[b]), el[a].max(el[b]));
                    let id = match edges.get(&k) { Some(&i) => i, None => { let (p, q) = (nodes[el[a] as usize], nodes[el[b] as usize]); let i = add(&mut nodes, [0, 1, 2].map(|c| (p[c] + q[c]) / 2.0)); edges.insert(k, i); i } };
                    el.push(id);
                }
            }
            els.extend(el);
        }
    }
    let per = if r.hex { 27 } else { 10 };
    let mut by: HashMap<Vec<u32>, String> = HashMap::new();
    for (n, list) in &r.named {
        for c in list {
            let mut k = c.clone();
            k.sort_unstable();
            by.entry(k).or_insert_with(|| n.clone());
        }
    }
    let sets = &r.sets;
    let solid = vec![0; els.len() / per];
    let mut m = Mesh3::assemble(nodes, per, els, solid, &|c| by.get(c).cloned().or_else(|| sets.iter().find(|s| c.iter().all(|q| s.1.contains(q))).map(|s| s.0.clone())).map(|name| Tag::Named { name }))?;
    m.method = note.into();
    Ok(m)
}

/// Write the mesh as Gmsh's `.msh` 4.1 (ASCII): its nodes, its elements (Gmsh types 11 and 12,
/// in Gmsh's node order), and its boundary faces (types 9 and 10) as one physical surface per
/// tag, named as `name_of` says; one physical volume. Coordinates in metres.
pub fn write_msh(m: &Mesh3, name_of: &dyn Fn(&Tag) -> String) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let (vt, ft) = if m.hex() { (12, 10) } else { (11, 9) };
    let nt = m.tags.len();
    let _ = writeln!(s, "$MeshFormat\n4.1 0 8\n$EndMeshFormat");
    let _ = writeln!(s, "$PhysicalNames\n{}", nt + 1);
    for (k, t) in m.tags.iter().enumerate() {
        let _ = writeln!(s, "2 {} \"{}\"", k + 1, name_of(t).replace('"', "'"));
    }
    let _ = writeln!(s, "3 {} \"Volume\"\n$EndPhysicalNames", nt + 1);
    // Entities: one surface per tag, one volume (no points or curves).
    let span = m.span();
    let _ = writeln!(s, "$Entities\n0 0 {nt} 1");
    for k in 0..nt {
        let _ = writeln!(s, "{} 0 0 0 {span} {span} {span} 1 {} 0", k + 1, k + 1);
    }
    let _ = writeln!(s, "1 0 0 0 {span} {span} {span} 1 {} 0\n$EndEntities", nt + 1);
    let n = m.nodes.len();
    let _ = writeln!(s, "$Nodes\n1 {n} 1 {n}\n3 1 0 {n}");
    for i in 1..=n {
        let _ = writeln!(s, "{i}");
    }
    for p in &m.nodes {
        let _ = writeln!(s, "{:e} {:e} {:e}", p[0], p[1], p[2]);
    }
    let _ = writeln!(s, "$EndNodes");
    let ne = m.count();
    let nf = m.faces.len();
    let mut by_tag: Vec<Vec<usize>> = vec![vec![]; nt];
    for (i, f) in m.faces.iter().enumerate() {
        by_tag[f.tag as usize].push(i);
    }
    let blocks = 1 + by_tag.iter().filter(|v| !v.is_empty()).count();
    let _ = writeln!(s, "$Elements\n{blocks} {} 1 {}", ne + nf, ne + nf);
    let mut id = 1;
    for (k, list) in by_tag.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        let _ = writeln!(s, "2 {} {ft} {}", k + 1, list.len());
        for &i in list {
            let q = m.face_nodes(&m.faces[i]);
            let line: Vec<String> = q.iter().map(|v| (v + 1).to_string()).collect();
            let _ = writeln!(s, "{id} {}", line.join(" "));
            id += 1;
        }
    }
    let _ = writeln!(s, "3 1 {vt} {ne}");
    for e in 0..ne {
        let el = m.el(e);
        let g: Vec<u32> = if m.hex() { to_gmsh27(el) } else { let mut v = el.to_vec(); v.swap(8, 9); v };
        let line: Vec<String> = g.iter().map(|v| (v + 1).to_string()).collect();
        let _ = writeln!(s, "{id} {}", line.join(" "));
        id += 1;
    }
    let _ = writeln!(s, "$EndElements");
    s
}

/// Gmsh's 20-node order of mid-edge nodes, by their ends.
const GMSH20: [(usize, usize); 12] = [(0, 1), (0, 3), (0, 4), (1, 2), (1, 5), (2, 3), (2, 6), (3, 7), (4, 5), (4, 7), (5, 6), (6, 7)];
/// Gmsh's order of a 27-node brick's face nodes: ζ = −1, η = −1, ξ = −1, ξ = +1, η = +1, ζ = +1 (our faces 0, 2, 5, 3, 4, 1).
const GMSH27_FACES: [usize; 6] = [0, 2, 5, 3, 4, 1];

fn to_gmsh27(el: &[u32]) -> Vec<u32> {
    let mut g = el[..8].to_vec();
    for (a, b) in GMSH20 {
        g.push(el[8 + elem::hex_edge(a, b).unwrap_or(0)]);
    }
    for f in GMSH27_FACES {
        g.push(el[20 + f]);
    }
    g.push(el[26]);
    g
}

/// Read a Gmsh mesh (`.msh`, ASCII, format 2.2 or 4.1), coordinates times `scale` (to metres).
/// Physical surfaces become named faces.
pub fn read_msh(text: &str, scale: f64) -> Result<Raw, String> {
    let sec = |name: &str| -> Option<Vec<&str>> {
        let start = text.find(&format!("${name}"))?;
        let body = &text[start..];
        let end = body.find(&format!("$End{name}"))?;
        Some(body[..end].lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).collect())
    };
    let fmt = sec("MeshFormat").ok_or("This is not a Gmsh mesh file (no $MeshFormat).")?;
    let head: Vec<&str> = fmt.first().ok_or("The $MeshFormat section is empty.")?.split_whitespace().collect();
    let version: f64 = head.first().and_then(|v| v.parse().ok()).ok_or("The mesh format version cannot be read.")?;
    if head.get(1) == Some(&"1") {
        return Err("This Gmsh file is binary; save it as ASCII (File › Export, uncheck Binary).".into());
    }
    let num = |s: &str| s.parse::<f64>().map_err(|_| format!("“{s}” in the mesh file is not a number."));
    let int = |s: &str| s.parse::<usize>().map_err(|_| format!("“{s}” in the mesh file is not a whole number."));
    let names_of = |d: &str| -> HashMap<usize, String> {
        sec("PhysicalNames").map(|l| l.iter().skip(1).filter_map(|x| {
            let mut p = x.splitn(3, ' ');
            let (dim, tag, name) = (p.next()?, p.next()?, p.next()?);
            (dim == d).then(|| (tag.parse().ok(), name.trim().trim_matches('"').to_string())).and_then(|(t, n)| t.map(|t| (t, n)))
        }).collect()).unwrap_or_default()
    };
    let names = names_of("2");
    // physical volumes, so each element's solid is read, not guessed.
    let vol_names = names_of("3");
    let mut index: HashMap<usize, u32> = HashMap::new();
    let mut nodes: Vec<[f64; 3]> = vec![];
    let lines = sec("Nodes").ok_or("The mesh file has no $Nodes.")?;
    let mut add = |tag: usize, x: &[&str]| -> Result<(), String> {
        if x.len() < 3 {
            return Err("A node line has fewer than three coordinates.".into());
        }
        index.insert(tag, nodes.len() as u32);
        nodes.push([num(x[0])? * scale, num(x[1])? * scale, num(x[2])? * scale]);
        Ok(())
    };
    // Tetrahedra (type 4: 4 nodes; 11: 10 nodes), hexahedra (5: 8 nodes, 17: 20 nodes),
    // and triangles (2: 3; 9: 6) and quadrilaterals (3: 4; 16: 8) with their physical surface
    // (2.2: the first tag; 4.1: by the entity's physical tags), by their corners.
    let mut tets: Vec<Vec<usize>> = vec![];
    let mut hexes: Vec<Vec<usize>> = vec![];
    // each tetrahedron's and hexahedron's physical volume (0: none).
    let (mut tet_vol, mut hex_vol): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
    let mut tris: Vec<(usize, Vec<usize>)> = vec![];
    // Other solid elements (prisms, pyramids, 27-node hexahedra…), and other elements of any kind.
    let (mut solid_other, mut other) = (0usize, 0usize);
    if version < 3.0 {
        for l in lines.iter().skip(1) {
            let x: Vec<&str> = l.split_whitespace().collect();
            if x.len() < 4 {
                return Err("A node line has fewer than three coordinates.".into());
            }
            add(int(x[0])?, &x[1..])?;
        }
        for l in sec("Elements").ok_or("The mesh file has no $Elements.")?.iter().skip(1) {
            let x: Vec<usize> = l.split_whitespace().map(int).collect::<Result<_, _>>()?;
            if x.len() < 3 {
                continue;
            }
            let (ty, ntags) = (x[1], x[2]);
            let nodes_at = 3 + ntags;
            let phys = if ntags > 0 { *x.get(3).ok_or("An element line is too short.")? } else { 0 };
            match ty {
                4 | 11 => {
                    tets.push(x.get(nodes_at..).ok_or("An element line is too short.")?.to_vec());
                    tet_vol.push(phys);
                }
                5 | 17 => {
                    hexes.push(x.get(nodes_at..).ok_or("An element line is too short.")?.to_vec());
                    hex_vol.push(phys);
                }
                2 | 9 if x.len() >= nodes_at + 3 => tris.push((phys, x[nodes_at..nodes_at + 3].to_vec())),
                3 | 10 | 16 if x.len() >= nodes_at + 4 => tris.push((phys, x[nodes_at..nodes_at + 4].to_vec())),
                15 | 1 | 8 | 2 | 9 | 3 | 10 | 16 => {}
                12 => {
                    hexes.push(x.get(nodes_at..).ok_or("An element line is too short.")?.to_vec());
                    hex_vol.push(phys);
                }
                6 | 7 | 13 | 14 | 18 | 19 => solid_other += 1,
                _ => other += 1,
            }
        }
    } else {
        // 4.1: the surfaces' physical tags from $Entities.
        let mut surf_phys: HashMap<usize, usize> = HashMap::new();
        let mut vol_phys: HashMap<usize, usize> = HashMap::new();
        if let Some(ent) = sec("Entities") {
            let c: Vec<usize> = ent.first().ok_or("The $Entities section is empty.")?.split_whitespace().map(int).collect::<Result<_, _>>()?;
            let skip = c.first().copied().unwrap_or(0) + c.get(1).copied().unwrap_or(0);
            let ns = c.get(2).copied().unwrap_or(0);
            for (k, l) in ent.iter().skip(1 + skip).take(ns + c.get(3).copied().unwrap_or(0)).enumerate() {
                let x: Vec<&str> = l.split_whitespace().collect();
                if x.len() > 8 && int(x[7]).unwrap_or(0) > 0 {
                    if k < ns { surf_phys.insert(int(x[0])?, int(x[8])?); } else { vol_phys.insert(int(x[0])?, int(x[8])?); }
                }
            }
        }
        let mut i = 1;
        while i < lines.len() {
            let h: Vec<usize> = lines[i].split_whitespace().map(int).collect::<Result<_, _>>()?;
            let count = *h.get(3).ok_or("A $Nodes block header is too short.")?;
            let tags: Vec<usize> = lines.get(i + 1..i + 1 + count).ok_or("A $Nodes block is cut short.")?.iter().map(|t| int(t)).collect::<Result<_, _>>()?;
            for (j, t) in tags.iter().enumerate() {
                let x: Vec<&str> = lines.get(i + 1 + count + j).ok_or("A $Nodes block is cut short.")?.split_whitespace().collect();
                add(*t, &x)?;
            }
            i += 1 + 2 * count;
        }
        let el = sec("Elements").ok_or("The mesh file has no $Elements.")?;
        let mut i = 1;
        while i < el.len() {
            let h: Vec<usize> = el[i].split_whitespace().map(int).collect::<Result<_, _>>()?;
            if h.len() < 4 {
                return Err("An $Elements block header is too short.".into());
            }
            let (dim, ent, ty, count) = (h[0], h[1], h[2], h[3]);
            for l in el.get(i + 1..i + 1 + count).ok_or("An $Elements block is cut short.")? {
                let x: Vec<usize> = l.split_whitespace().map(int).collect::<Result<_, _>>()?;
                match ty {
                    4 | 11 => {
                        tets.push(x.get(1..).ok_or("An element line is empty.")?.to_vec());
                        tet_vol.push(vol_phys.get(&ent).copied().unwrap_or(0));
                    }
                    5 | 17 => {
                        hexes.push(x.get(1..).ok_or("An element line is empty.")?.to_vec());
                        hex_vol.push(vol_phys.get(&ent).copied().unwrap_or(0));
                    }
                    2 | 9 if dim == 2 && x.len() >= 4 => tris.push((surf_phys.get(&ent).copied().unwrap_or(0), x[1..4].to_vec())),
                    3 | 10 | 16 if dim == 2 && x.len() >= 5 => tris.push((surf_phys.get(&ent).copied().unwrap_or(0), x[1..5].to_vec())),
                    15 | 1 | 8 | 2 | 9 | 3 | 10 | 16 => {}
                    12 => {
                        hexes.push(x.get(1..).ok_or("An element line is empty.")?.to_vec());
                        hex_vol.push(vol_phys.get(&ent).copied().unwrap_or(0));
                    }
                    _ if dim == 3 => solid_other += 1,
                    _ => other += 1,
                }
            }
            i += 1 + count;
        }
    }
    if !tets.is_empty() && !hexes.is_empty() {
        return Err(format!("The mesh mixes {} tetrahedra and {} hexahedra; Datum Flow takes meshes of one kind in this release. Mesh it all in tetrahedra, or all in hexahedra.", tets.len(), hexes.len()));
    }
    if solid_other > 0 {
        return Err(format!("The mesh has {solid_other} prisms, pyramids or other solid elements Datum Flow does not read (a hex-dominant mesh, perhaps). Mesh it all in tetrahedra, or all in hexahedra."));
    }
    if tets.is_empty() && hexes.is_empty() && other > 0 {
        return Err("The mesh has no tetrahedra or hexahedra: it is made of other elements. Mesh it with tetrahedra or hexahedra.".into());
    }
    let hex = !hexes.is_empty();
    let els = if hex { &hexes } else { &tets };
    let per = els.first().map(|t| t.len()).unwrap_or(4);
    if !matches!((hex, per), (true, 8 | 20 | 27) | (false, 4 | 10)) {
        return Err("An element of the mesh has the wrong number of nodes.".into());
    }
    let look = |t: usize| index.get(&t).copied().ok_or_else(|| format!("An element refers to node {t}, which is not in the file."));
    // Gmsh's 20-node order of mid-edge nodes, by their ends.
    const GMSH20: [(usize, usize); 12] = [(0, 1), (0, 3), (0, 4), (1, 2), (1, 5), (2, 3), (2, 6), (3, 7), (4, 5), (4, 7), (5, 6), (6, 7)];
    let mut out = vec![];
    for t in els {
        if t.len() != per {
            return Err(format!("The mesh mixes {} of different orders.", if hex { "hexahedra" } else { "tetrahedra" }));
        }
        let mut el: Vec<u32> = t.iter().map(|&q| look(q)).collect::<Result<_, _>>()?;
        if !hex && per == 10 {
            // Gmsh numbers the last two mid-edge nodes (2,3) then (1,3); ours (1,3) then (2,3).
            el.swap(8, 9);
        }
        if hex && per >= 20 {
            let g = el.clone();
            for (i, &(a, b)) in GMSH20.iter().enumerate() {
                el[8 + elem::hex_edge(a, b).unwrap_or(i)] = g[8 + i];
            }
            if per == 27 {
                // The six face nodes, each to the face whose corners it lies amid (Gmsh's own
                // order of them is not ours), then the centre.
                let mut free: Vec<u32> = g[20..26].to_vec();
                for (k, f) in elem::HEX_FACES.iter().enumerate() {
                    let c = f.iter().fold([0.0; 3], |a, &i| { let p = nodes[el[i] as usize]; [a[0] + p[0] / 4.0, a[1] + p[1] / 4.0, a[2] + p[2] / 4.0] });
                    let j = (0..free.len()).min_by(|&a, &b| elem::norm(elem::sub(nodes[free[a] as usize], c)).total_cmp(&elem::norm(elem::sub(nodes[free[b] as usize], c)))).unwrap_or(0);
                    el[20 + k] = free.remove(j);
                }
                el[26] = g[26];
            }
        }
        out.push(el);
    }
    let mut named: Vec<(String, Vec<Vec<u32>>)> = vec![];
    for (phys, tri) in tris {
        if phys == 0 {
            continue;
        }
        let name = names.get(&phys).cloned().unwrap_or_else(|| format!("Surface {phys}"));
        let c: Vec<u32> = tri.iter().map(|&q| look(q)).collect::<Result<_, _>>()?;
        match named.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1.push(c),
            None => named.push((name, vec![c])),
        }
    }
    let vols = if hex { hex_vol } else { tet_vol };
    let vols = if !vols.is_empty() && vols.iter().all(|&v| v > 0) { vols } else { vec![] };
    Ok(Raw { nodes, els: out, hex, named, sets: vec![], vols, vol_names: vol_names.into_iter().collect() })
}

/// Read an `.inp` mesh in the CalculiX input format (nodes, C3D4 or C3D10 elements, or
/// C3D8, C3D8I or C3D20 ones, node sets and element-face surfaces), coordinates times `scale` (to metres). Named surfaces and node sets on
/// the outside become named faces.
pub fn read_inp(text: &str, scale: f64) -> Result<Raw, String> {
    let mut index: HashMap<usize, u32> = HashMap::new();
    let mut nodes: Vec<[f64; 3]> = vec![];
    let mut tets: Vec<Vec<usize>> = vec![];
    let mut tet_id: HashMap<usize, usize> = HashMap::new();
    let mut nsets: Vec<(String, Vec<usize>)> = vec![];
    let mut elsets: HashMap<String, Vec<usize>> = HashMap::new();
    let mut surfaces: Vec<(String, Vec<(String, usize)>)> = vec![];
    let mut mode = "";
    let mut per = 0;
    let mut cur = String::new();
    let mut generate = false;
    let mut pending: Vec<usize> = vec![];
    let mut other = 0;
    // the kind of the element block being read, and how many of each kind:
    // tetrahedra, C3D8 (full integration), C3D8I (incompatible modes), C3D20; reduced ones refused.
    let mut kind = 0usize;
    let mut count = [0usize; 4];
    let mut reduced = String::new();
    let opt = |l: &str, k: &str| l.split(',').skip(1).find_map(|p| { let mut kv = p.splitn(2, '='); (kv.next()?.trim().eq_ignore_ascii_case(k)).then(|| kv.next().unwrap_or("").trim().to_string()) });
    let int = |s: &str| s.trim().parse::<usize>().map_err(|_| format!("“{}” in the .inp file is not a whole number.", s.trim()));
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("**") {
            continue;
        }
        if let Some(kw) = l.strip_prefix('*') {
            let k = kw.split(',').next().unwrap_or("").trim().to_ascii_uppercase();
            generate = l.to_ascii_uppercase().contains("GENERATE");
            mode = match k.as_str() {
                "NODE" => "node",
                "ELEMENT" => {
                    let ty = opt(l, "type").unwrap_or_default().to_ascii_uppercase();
                    (per, kind) = match ty.as_str() {
                        // the plain types only. Modified (C3D10M), hybrid (…H), coupled
                        // (…T) and reduced (…R) forms were read as plain ones (but R), with no word.
                        "C3D10" => (10, 0),
                        "C3D4" => (4, 0),
                        "C3D8" => (8, 1),
                        "C3D8I" => (8, 2),
                        "C3D20" => (20, 3),
                        _ => (0, 0),
                    };
                    if per == 0 {
                        if ["C3D4", "C3D8", "C3D10", "C3D20"].iter().any(|f| ty.strip_prefix(f).is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphabetic()))) {
                            reduced = ty.clone();
                        } else if ty.starts_with("C3D") {
                            other += 1;
                        }
                        ""
                    } else {
                        cur = opt(l, "elset").unwrap_or_default().to_ascii_uppercase();
                        "elem"
                    }
                }
                "NSET" => {
                    cur = opt(l, "nset").unwrap_or_default();
                    nsets.push((cur.clone(), vec![]));
                    "nset"
                }
                "ELSET" => {
                    cur = opt(l, "elset").unwrap_or_default().to_ascii_uppercase();
                    "elset"
                }
                "SURFACE" => {
                    if opt(l, "type").is_some_and(|t| t.eq_ignore_ascii_case("node")) {
                        ""
                    } else {
                        surfaces.push((opt(l, "name").unwrap_or_else(|| "Surface".into()), vec![]));
                        "surface"
                    }
                }
                _ => "",
            };
            continue;
        }
        let parts: Vec<&str> = l.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        match mode {
            "node" => {
                if parts.len() < 4 {
                    return Err("A *NODE line needs a number and three coordinates.".into());
                }
                let p = |i: usize| parts[i].parse::<f64>().map_err(|_| format!("“{}” in the .inp file is not a number.", parts[i]));
                index.insert(int(parts[0])?, nodes.len() as u32);
                nodes.push([p(1)? * scale, p(2)? * scale, p(3)? * scale]);
            }
            "elem" => {
                // An element may run over several lines.
                for p in &parts {
                    pending.push(int(p)?);
                }
                if pending.len() > per {
                    let id = pending[0];
                    tet_id.insert(id, tets.len());
                    if !cur.is_empty() {
                        elsets.entry(cur.clone()).or_default().push(id);
                    }
                    tets.push(pending[1..=per].to_vec());
                    count[kind] += 1;
                    pending.clear();
                }
            }
            "nset" | "elset" => {
                let ids: Vec<usize> = if generate && parts.len() >= 2 {
                    let (a, b, s) = (int(parts[0])?, int(parts[1])?, parts.get(2).map(|x| int(x)).transpose()?.unwrap_or(1).max(1));
                    (a..=b.min(a + 1_000_000)).step_by(s).collect()
                } else {
                    parts.iter().filter_map(|p| p.parse().ok()).collect()
                };
                if mode == "nset" {
                    if let Some(s) = nsets.last_mut() {
                        s.1.extend(ids);
                    }
                } else {
                    elsets.entry(cur.clone()).or_default().extend(ids);
                }
            }
            "surface" if parts.len() >= 2 => {
                // The face's number, 1 to 6 (mapped to the element's own faces below).
                let face = match parts[1].to_ascii_uppercase().as_str() {
                    "S1" => 1,
                    "S2" => 2,
                    "S3" => 3,
                    "S4" => 4,
                    "S5" => 5,
                    "S6" => 6,
                    _ => continue,
                };
                if let Some(s) = surfaces.last_mut() {
                    s.1.push((parts[0].to_ascii_uppercase(), face));
                }
            }
            _ => {}
        }
    }
    if !reduced.is_empty() {
        let suffix = reduced.trim_start_matches(|c: char| !c.is_ascii_digit()).trim_start_matches(|c: char| c.is_ascii_digit());
        let why = if suffix.contains('R') {
            "reduced integration"
        } else if suffix.contains('H') {
            "hybrid: pressure as an unknown of its own"
        } else if suffix.contains('M') {
            "a modified element"
        } else if suffix.contains('T') {
            "coupled with temperature"
        } else {
            "a variant of the plain element"
        };
        return Err(format!("The .inp file has {reduced} elements ({why}), which Datum Flow does not read, and reading them as plain ones would give another answer: use C3D4, C3D10, C3D8, C3D8I or C3D20."));
    }
    if tets.is_empty() {
        return Err(if other > 0 { "The .inp file has no tetrahedra or hexahedra: its solid elements are of another kind (wedges, pyramids…). Mesh it with C3D4, C3D10, C3D8I or C3D20.".into() } else { "The .inp file has no C3D4, C3D10, C3D8, C3D8I or C3D20 elements.".into() });
    }
    if other > 0 {
        return Err("The .inp file has solid elements of another kind too (wedges, pyramids…); Datum Flow takes meshes of one kind in this release. Mesh it all with C3D4, C3D10, C3D8I or C3D20.".into());
    }
    if count[0] > 0 && count[1..].iter().any(|c| *c > 0) {
        return Err("The .inp file mixes tetrahedra and hexahedra; Datum Flow takes meshes of one kind in this release. Mesh it all in tetrahedra, or all in hexahedra.".into());
    }
    if count[1] > 0 && count[2] > 0 {
        return Err("The .inp file mixes C3D8 and C3D8I elements; give them all one type.".into());
    }
    let hex = count[0] == 0;
    let look = |t: usize| index.get(&t).copied().ok_or_else(|| format!("An element refers to node {t}, which is not in the file."));
    let out: Vec<Vec<u32>> = tets.iter().map(|t| t.iter().map(|&q| look(q)).collect::<Result<Vec<u32>, String>>()).collect::<Result<_, _>>()?;
    if out.iter().any(|t| t.len() != out[0].len()) {
        return Err(if hex { "The .inp file mixes 8-node and 20-node hexahedra." } else { "The .inp file mixes C3D4 and C3D10 elements." }.into());
    }
    // A face number's corners: tetrahedra S1–S4 are the faces opposite corners 3, 2, 0, 1;
    // hexahedra S1–S6 are `elem::HEX_FACES` in order.
    let corners_of = |el: &[u32], s: usize| -> Vec<u32> {
        if hex {
            elem::HEX_FACES[s - 1].iter().map(|&i| el[i]).collect()
        } else {
            elem::TET_FACES[[3, 2, 0, 1][(s - 1).min(3)]].iter().map(|&i| el[i]).collect()
        }
    };
    let mut named: Vec<(String, Vec<Vec<u32>>)> = vec![];
    for (name, list) in surfaces {
        let mut tris = vec![];
        for (set, k) in list {
            // a surface naming an element set or an element the file does not have, or
            // a fifth face of a tetrahedron, came out short with no word; it is refused now.
            let els: Vec<usize> = match set.parse::<usize>() {
                Ok(e) => vec![e],
                Err(_) => elsets.get(&set).cloned().ok_or_else(|| format!("The .inp file's surface {name} names the element set {set}, which the file does not have."))?,
            };
            if !hex && k > 4 {
                return Err(format!("The .inp file's surface {name} names face S{k} of a tetrahedron, which has four (S1 to S4)."));
            }
            for e in els {
                let t = tet_id.get(&e).ok_or_else(|| format!("The .inp file's surface {name} names element {e}, which is not a tetrahedron or hexahedron of the file."))?;
                tris.push(corners_of(&out[*t], k));
            }
        }
        named.push((name, tris));
    }
    // Node sets: the outer faces whose corners are all in the set (found when the mesh is made).
    let sets: Vec<(String, std::collections::HashSet<u32>)> = nsets.into_iter().filter(|s| !s.0.is_empty()).map(|(n, ids)| (n, ids.into_iter().filter_map(|i| index.get(&i).copied()).collect())).collect();
    Ok(Raw { nodes, els: out, hex, named, sets, vols: vec![], vol_names: vec![] })
}
