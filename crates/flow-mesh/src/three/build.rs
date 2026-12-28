//! The 3D mesh of a model (0.2.11): its drawing extruded or revolved (`Model::three`), meshed in
//! 27-node bricks by the mapped and swept mesher from Datum Mesh (`hex`) where the region allows,
//! else in 10-node tetrahedra swept from the drawing's triangles (`tets`), or by Gmsh (`gmsh`).
//! Element Type Automatic falls back from bricks to tetrahedra and says why (as Datum Mesh does).

use super::hex::corpus::{self, Piece};
use super::hex::{self, Ask, Seed};
use super::mesh3::{Mesh3, Tag};
use flow_core::model::{arc, Axis, EdgeRef, Elements3, Geom, Model, Sweep3, Three};
use std::collections::HashMap;

/// The model's 3D shape, or why there is none.
pub fn three(m: &Model) -> Result<&Three, String> {
    let t = m.three.as_ref().ok_or("The model is 2D: choose Extrude or Revolve (Geometry › 3D Shape) first.")?;
    if let Some(e) = t.problem() {
        return Err(e);
    }
    m.check_geometry()?;
    Ok(t)
}

/// Which side of the axis the drawing is on (+1: y > at for the x axis, x > at for the y axis).
pub fn side(m: &Model, t: &Three) -> f64 {
    match (&t.sweep, m.bounds()) {
        (Sweep3::Revolve { axis, at, .. }, Some(b)) => {
            let (lo, hi) = match axis { Axis::X => (b[1], b[3]), Axis::Y => (b[0], b[2]) };
            if hi - at >= at - lo { 1.0 } else { -1.0 }
        }
        _ => 1.0,
    }
}

/// The drawing's plane in the hex mesher's own frame: an extrusion as it is; a revolve as
/// (distance from the axis, place along it), the frame the mesher turns about its z axis. With
/// whether that map mirrors the plane.
fn local(t: &Three, s: f64) -> (Box<dyn Fn([f64; 2]) -> [f64; 2]>, bool) {
    match t.sweep {
        Sweep3::Extrude { .. } => (Box::new(|p| p), false),
        Sweep3::Revolve { axis: Axis::X, at, .. } => (Box::new(move |p: [f64; 2]| [s * (p[1] - at), p[0]]), s > 0.0),
        Sweep3::Revolve { axis: Axis::Y, at, .. } => (Box::new(move |p: [f64; 2]| [s * (p[0] - at), p[1]]), s < 0.0),
    }
}

/// From the mesher's frame back to the model's axes (a rotation: no element turns inside out).
fn global(t: &Three, s: f64, q: [f64; 3]) -> [f64; 3] {
    match t.sweep {
        Sweep3::Extrude { .. } => q,
        Sweep3::Revolve { axis: Axis::X, at, .. } => [q[2], at + s * q[0], s * q[1]],
        Sweep3::Revolve { axis: Axis::Y, at, .. } => [at + s * q[0], q[2], -s * q[1]],
    }
}

/// A shape's outline as pieces in the mesher's frame, counter-clockwise when `ccw`, with the edge
/// each piece is.
fn shape_loop(g: &Geom, id: u32, map: &dyn Fn([f64; 2]) -> [f64; 2], mirrored: bool, ccw: bool) -> (Vec<Piece>, Vec<EdgeRef>) {
    match g {
        Geom::Circle { c, r } => {
            let cc = map(*c);
            (vec![corpus::arc([cc[0] + r, cc[1]], cc, ccw)], vec![EdgeRef { shape: id, edge: 0 }])
        }
        Geom::Poly { pts, bulge } => {
            let n = pts.len();
            let mut pieces = vec![];
            for i in 0..n {
                let b = bulge.get(i).copied().unwrap_or(0.0);
                let p = map(pts[i]);
                if b == 0.0 {
                    pieces.push(corpus::line(p));
                } else {
                    let (cen, _, _, th) = arc(pts[i], pts[(i + 1) % n], b);
                    pieces.push(corpus::arc(p, map(cen), (th > 0.0) != mirrored));
                }
            }
            let mut edges: Vec<EdgeRef> = (0..n as u32).map(|e| EdgeRef { shape: id, edge: e }).collect();
            let turns_ccw = (g.area() > 0.0) != mirrored;
            if turns_ccw != ccw {
                // Run it the other way: piece k from the end of the old piece n−1−k, its arc turned.
                let old = pieces.clone();
                pieces = (0..n).map(|k| {
                    let o = n - 1 - k;
                    Piece { p: old[(o + 1) % n].p, arc: old[o].arc.map(|(c, w)| (c, !w)) }
                }).collect();
                edges.reverse();
            }
            (pieces, edges)
        }
    }
}

/// The region as loops of pieces in the mesher's frame (the outline first, then the holes) and
/// each piece's edge, when it is one shape with holes in it and no solid parts; else why not.
fn region(m: &Model, t: &Three, s: f64) -> Result<(Vec<Vec<Piece>>, Vec<EdgeRef>), String> {
    if m.shapes.iter().any(|x| x.solid.is_some()) {
        return Err("the model has solid parts, and bricks are made for one region of fluid".into());
    }
    let outer: Vec<_> = m.shapes.iter().filter(|x| !x.hole).collect();
    if outer.len() != 1 {
        return Err(format!("the region is made of {} shapes, and bricks are made for one shape (with holes in it)", outer.len()));
    }
    let (map, mirrored) = local(t, s);
    let (o, _) = outer[0].geom.outline(f64::INFINITY, 64);
    for h in m.shapes.iter().filter(|x| x.hole) {
        let (q, _) = h.geom.outline(f64::INFINITY, 64);
        if !q.iter().all(|&p| crate::mesh::inside(&o, p)) {
            return Err(format!("{} is not wholly inside {}", h.name, outer[0].name));
        }
    }
    let mut loops = vec![];
    let mut edges = vec![];
    for (sh, ccw) in std::iter::once((outer[0], true)).chain(m.shapes.iter().filter(|x| x.hole).map(|h| (h, false))) {
        let (p, e) = shape_loop(&sh.geom, sh.id, &*map, mirrored, ccw);
        loops.push(p);
        edges.extend(e);
    }
    if !matches!(t.sweep, Sweep3::Extrude { .. }) {
        let span = m.bounds().map(|b| (b[2] - b[0]).hypot(b[3] - b[1])).unwrap_or(1.0);
        if loops.iter().flatten().any(|pc| pc.p[0] < 1e-9 * span) || m.shapes.iter().any(|x| x.geom.outline(span / 64.0, 64).0.iter().any(|&p| map(p)[0] < 1e-9 * span)) {
            return Err("the region touches the axis, so the bricks there would be flat wedges".into());
        }
    }
    Ok((loops, edges))
}

/// The volume of the shape from its geometry (exact: area × depth, or Pappus), when the region
/// is one shape with holes; None otherwise (shapes that overlap are not added up here).
pub fn geom_volume(m: &Model, t: &Three) -> Option<f64> {
    let outer: Vec<_> = m.shapes.iter().filter(|x| !x.hole).collect();
    if outer.len() != 1 || outer.iter().any(|x| x.solid.is_some()) {
        return None;
    }
    let s = side(m, t);
    let (map, mirrored) = local(t, s);
    let mut loops = vec![];
    for (sh, ccw) in std::iter::once((outer[0], true)).chain(m.shapes.iter().filter(|x| x.hole).map(|h| (h, false))) {
        loops.push(shape_loop(&sh.geom, sh.id, &*map, mirrored, ccw).0);
    }
    Some(match t.sweep {
        Sweep3::Extrude { depth } => corpus::area(&loops) * depth,
        Sweep3::Revolve { angle, .. } => corpus::moment_x(&loops) * angle,
    })
}

/// How far a point of the drawing is from the revolve's axis (0 for an extrusion).
fn from_axis(t: &Three, p: [f64; 2]) -> f64 {
    match t.sweep {
        Sweep3::Revolve { axis: Axis::X, at, .. } => (p[1] - at).abs(),
        Sweep3::Revolve { axis: Axis::Y, at, .. } => (p[0] - at).abs(),
        Sweep3::Extrude { .. } => 0.0,
    }
}

/// The element size for the 3D mesh: the one asked for, or one that gives a few thousand elements.
pub fn size(m: &Model, t: &Three, bricks: bool) -> f64 {
    if t.size > 0.0 {
        return t.size;
    }
    let b = m.bounds().unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let area: f64 = m.shapes.iter().map(|s| if s.hole { -s.geom.area().abs() } else { s.geom.area().abs() }).sum::<f64>().max(1e-300);
    let length = match t.sweep {
        Sweep3::Extrude { depth } => depth,
        Sweep3::Revolve { angle, .. } => {
            let r = geom_volume(m, t).map(|v| v / (area * angle)).unwrap_or_else(|| from_axis(t, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]));
            r.max(1e-9) * angle
        }
    };
    let v = area * length;
    // Bricks: about 3 000 of them; tetrahedra: about 6 000 (3 per prism, area / 0.43 h² triangles).
    let h = if bricks { (v / 3000.0).cbrt() } else { (3.0 * v / (0.43 * 6000.0)).cbrt() };
    h.min((b[2] - b[0]).max(b[3] - b[1]) / 4.0).min(length / 2.0).max(1e-9)
}

/// The number of layers along the sweep.
pub fn layers(t: &Three, length: f64, h: f64) -> usize {
    if t.layers > 0 {
        return t.layers as usize;
    }
    let by_angle = match t.sweep { Sweep3::Revolve { angle, .. } => (angle / (std::f64::consts::PI / 8.0)).ceil(), _ => 1.0 };
    (length / h).ceil().max(by_angle).clamp(1.0, flow_core::model::MAX_LAYERS3 as f64) as usize
}

/// A long rectangle with one round hole (a cylinder in a channel), cut across into a square block
/// round the hole and plain blocks either side (Flow's addition to Datum Mesh's submapping, whose
/// plate-with-a-hole patches stretch badly in a long strip): each block's loops and the names of
/// its pieces ("cut" where it meets the next block). None when the region is not of that kind.
type Block = (Vec<Vec<Piece>>, Vec<String>);
fn strip(loops: &[Vec<Piece>], edges: &[EdgeRef]) -> Option<Vec<Block>> {
    if loops.len() != 2 || loops[0].len() != 4 || loops[1].len() != 1 || loops[0].iter().any(|p| p.arc.is_some()) {
        return None;
    }
    let (c, _) = loops[1][0].arc?;
    let r = (loops[1][0].p[0] - c[0]).hypot(loops[1][0].p[1] - c[1]);
    let p: Vec<[f64; 2]> = loops[0].iter().map(|x| x.p).collect();
    let (x0, x1) = (p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min), p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max));
    let (y0, y1) = (p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min), p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max));
    let tol = 1e-9 * (x1 - x0).max(y1 - y0);
    // Axis-aligned: every corner on the box.
    if !p.iter().all(|q| ((q[0] - x0).abs() < tol || (q[0] - x1).abs() < tol) && ((q[1] - y0).abs() < tol || (q[1] - y1).abs() < tol)) {
        return None;
    }
    // The name of the outline's side on x = v (`vertical`) or y = v.
    let side = |vertical: bool, v: f64| -> String {
        (0..4).find(|&i| { let (a, b) = (p[i], p[(i + 1) % 4]); if vertical { (a[0] - v).abs() < tol && (b[0] - v).abs() < tol } else { (a[1] - v).abs() < tol && (b[1] - v).abs() < tol } })
            .and_then(|i| edges.get(i)).map(|e| format!("e:{}:{}", e.shape, e.edge)).unwrap_or_default()
    };
    let hole = format!("e:{}:{}", edges.get(4)?.shape, edges.get(4)?.edge);
    let (w, hh) = (x1 - x0, y1 - y0);
    let along_x = w >= hh;
    let (lo, hi, len, c_along, c_across, a_lo, a_hi) = if along_x { (x0, x1, hh, c[0], c[1], y0, y1) } else { (y0, y1, w, c[1], c[0], x0, x1) };
    if (hi - lo) < 1.3 * len {
        return None;
    }
    let a = (c_along - len / 2.0).max(lo);
    let b = (c_along + len / 2.0).min(hi);
    // The hole well inside its square, clear of the cuts.
    if !(c_along - r > a + 0.1 * len && c_along + r < b - 0.1 * len && c_across - r > a_lo + 0.05 * len && c_across + r < a_hi - 0.05 * len) {
        return None;
    }
    // A block between u0 and u1 along the strip, counter-clockwise, with or without the hole.
    let block = |u0: f64, u1: f64, with_hole: bool| -> Block {
        let pt = |u: f64, v: f64| if along_x { [u, v] } else { [v, u] };
        let end0 = if (u0 - lo).abs() < tol { side(along_x, lo) } else { "cut".into() };
        let end1 = if (u1 - hi).abs() < tol { side(along_x, hi) } else { "cut".into() };
        let (low, high) = (side(!along_x, a_lo), side(!along_x, a_hi));
        // Along x: bottom (y0), right (u1), top (y1), left (u0). Along y the same box seen turned:
        // counter-clockwise is (x1, u0) → (x1, u1) → (x0, u1) → (x0, u0).
        let (pts, names) = if along_x {
            ([pt(u0, a_lo), pt(u1, a_lo), pt(u1, a_hi), pt(u0, a_hi)], vec![low, end1, high, end0])
        } else {
            ([pt(u0, a_hi), pt(u1, a_hi), pt(u1, a_lo), pt(u0, a_lo)], vec![high, end1, low, end0])
        };
        let mut loops = vec![pts.iter().map(|&q| corpus::line(q)).collect::<Vec<_>>()];
        let mut names = names;
        if with_hole {
            loops.push(vec![Piece { p: [c[0] + r, c[1]], arc: Some((c, false)) }]);
            names.push(hole.clone());
        }
        (loops, names)
    };
    let mut out = vec![];
    if a > lo + tol {
        out.push(block(lo, a, false));
    }
    out.push(block(a, b, true));
    if b < hi - tol {
        out.push(block(b, hi, false));
    }
    Some(out)
}

/// Mesh the blocks of a strip one by one, with the counts across the cuts and through the depth
/// locked so they meet node for node, and join them (nodes merged where they coincide).
fn strip_mesh(name: &str, blocks: &[Block], depth: f64, h: f64, layers: u32) -> Result<hex::Meshed, String> {
    // The count across the strip, and through the depth.
    let width = blocks.iter().find(|b| b.0.len() == 2).map(|b| { let p = &b.0[0]; (p[1].p[0] - p[2].p[0]).hypot(p[1].p[1] - p[2].p[1]) }).unwrap_or(h);
    let across = ((width / h).ceil() as u32).max(4).div_ceil(2) * 2;
    let through = if layers > 0 { layers } else { ((depth / h).ceil() as u32).max(1) };
    let (mut nodes, mut els, mut named, mut methods) = (vec![], vec![], vec![], vec![]);
    for (k, (loops, names)) in blocks.iter().enumerate() {
        let side = |i: usize| names.get(i).cloned().unwrap_or_default();
        let topo = corpus::extrude_with(&format!("{name}{k}"), loops, depth, &side, "start", "end");
        // Edges: per loop of n pieces, n at the bottom, n at the top, n links up.
        let n = loops[0].len();
        let mut seeds = vec![];
        for i in 0..n {
            if i % 2 == 1 {
                // The ends across the strip (pieces 1 and 3): the same count as the cuts.
                seeds.push((i, Seed::Count(across)));
                seeds.push((n + i, Seed::Count(across)));
            }
            seeds.push((2 * n + i, Seed::Count(through)));
        }
        let made = hex::mesh(&topo, &Ask { size: h, seeds })?;
        let off = nodes.len() as u32;
        nodes.extend(made.nodes);
        els.extend(made.els.iter().map(|q| q + off));
        for (nm, qs) in made.named {
            named.push((nm, qs.into_iter().map(|q| q.into_iter().map(|x| x + off).collect()).collect()));
        }
        methods.push(made.method);
    }
    // Merge coincident nodes (the cuts), by a grid of the tolerance.
    let span = nodes.iter().fold(0.0f64, |a, p| a.max(p[0].abs()).max(p[1].abs()).max(p[2].abs())).max(1e-300);
    let tol = 1e-9 * span;
    let mut cell: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut map = vec![0u32; nodes.len()];
    let mut kept: Vec<[f64; 3]> = vec![];
    for (i, p) in nodes.iter().enumerate() {
        let key = p.map(|v| (v / (10.0 * tol)).floor() as i64);
        let mut found = None;
        'look: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = cell.get(&[key[0] + dx, key[1] + dy, key[2] + dz]) {
                        if let Some(&j) = list.iter().find(|&&j| { let q = kept[j as usize]; (q[0] - p[0]).abs() <= tol && (q[1] - p[1]).abs() <= tol && (q[2] - p[2]).abs() <= tol }) {
                            found = Some(j);
                            break 'look;
                        }
                    }
                }
            }
        }
        map[i] = match found {
            Some(j) => j,
            None => {
                kept.push(*p);
                let j = (kept.len() - 1) as u32;
                cell.entry(key).or_default().push(j);
                j
            }
        };
    }
    let els = els.into_iter().map(|q| map[q as usize]).collect();
    let named = named.into_iter().filter(|(n, _)| n != "cut").map(|(n, qs): (String, Vec<Vec<u32>>)| (n, qs.into_iter().map(|q| q.into_iter().map(|x| map[x as usize]).collect()).collect())).collect();
    Ok(hex::Meshed {
        nodes: kept,
        els,
        named,
        volume: None,
        method: format!("the strip cut across into {} blocks, a square round the hole mapped in four patches and plain blocks either side, each swept in {through} layers", blocks.len()),
        counts: vec![],
    })
}

/// Bricks for the model, or why there cannot be.
pub fn bricks(m: &Model) -> Result<Mesh3, String> {
    let t = three(m)?;
    let s = side(m, t);
    let (loops, edges) = region(m, t, s)?;
    let name = |k: usize| edges.get(k).map(|e| format!("e:{}:{}", e.shape, e.edge)).unwrap_or_default();
    let topo = match t.sweep {
        Sweep3::Extrude { depth } => corpus::extrude_with(&m.name, &loops, depth, &name, "start", "end"),
        Sweep3::Revolve { angle, .. } => corpus::revolve_with(&m.name, &loops, angle, &name, "start", "end"),
    };
    let h = size(m, t, true);
    // Layers asked for: a count on every link of the sweep (the straight edges up an extrusion, the
    // arcs round a revolve's axis).
    let mut seeds = vec![];
    if t.layers > 0 {
        for (i, e) in topo.edges.iter().enumerate() {
            let link = match (&t.sweep, &e.curve) {
                (Sweep3::Extrude { .. }, hex::geom::Curve::Line { a, b }) => a[0] == b[0] && a[1] == b[1],
                (Sweep3::Revolve { .. }, hex::geom::Curve::Arc { y, .. }) => *y == [0.0, 1.0, 0.0],
                _ => false,
            };
            if link {
                seeds.push((i, Seed::Count(t.layers)));
            }
        }
    }
    let made = match (&t.sweep, strip(&loops, &edges)) {
        (Sweep3::Extrude { depth }, Some(blocks)) => strip_mesh(&m.name, &blocks, *depth, h, t.layers)?,
        _ => hex::mesh(&topo, &Ask { size: h, seeds })?,
    };
    let nodes: Vec<[f64; 3]> = made.nodes.iter().map(|&q| global(t, s, q)).collect();
    let mut by: HashMap<Vec<u32>, Tag> = HashMap::new();
    for (n, qs) in &made.named {
        let tag = match n.as_str() {
            "start" => Tag::Start,
            "end" => Tag::End,
            _ => match n.strip_prefix("e:").and_then(|r| r.split_once(':')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
                Some((shape, edge)) => Tag::Edge { shape, edge },
                None => Tag::Named { name: n.clone() },
            },
        };
        for q in qs {
            let mut k = q.clone();
            k.sort_unstable();
            by.insert(k, tag.clone());
        }
    }
    let mut ms = Mesh3::assemble(nodes, 27, made.els, vec![], &|c| {
        let mut k = c.to_vec();
        k.sort_unstable();
        by.get(&k).cloned()
    })?;
    ms.method = format!("27-node bricks, {}", made.method.replace(&format!("{}/", m.name), "").replace(&m.name, "the region"));
    ms.geom_volume = made.volume.or_else(|| geom_volume(m, t));
    Ok(ms)
}

/// Tetrahedra for the model: its triangles swept.
pub fn tets(m: &Model) -> Result<Mesh3, String> {
    let t = three(m)?;
    let h = size(m, t, false);
    let mut flat = m.clone();
    flat.three = None;
    flat.mesh.size = h;
    flat.mesh.layers = Default::default();
    flat.mesh.adapted.clear();
    // Local sizes are kept, but no finer than half the 3D size: the layers through the depth are
    // even, so much finer triangles would make needles.
    for r in &mut flat.mesh.refine {
        r.size = r.size.max(h / 2.0);
    }
    let g = crate::mesh::mesh(&flat)?;
    let length = match t.sweep {
        Sweep3::Extrude { depth } => depth,
        Sweep3::Revolve { angle, .. } => g.nodes.iter().map(|&p| from_axis(t, p)).fold(0.0, f64::max) * angle,
    };
    let n = layers(t, length, h);
    let est = g.tris.len() * n * 3;
    if est > super::mesh3::MAX_ELEMENTS3 {
        return Err(format!("The 3D mesh would have about {est} tetrahedra; this release takes up to {}. Use a larger 3D element size or fewer layers.", super::mesh3::MAX_ELEMENTS3));
    }
    let mut ms = super::tets::sweep(&g, t, n)?;
    ms.geom_volume = geom_volume(m, t);
    Ok(ms)
}

/// The smallest scaled Jacobian Automatic accepts in bricks (Datum Mesh's mesher tests ask 0.3
/// of its corpus); below it the mapped bricks are too distorted to be worth having.
pub const MIN_SJ: f64 = 0.2;

/// The model's 3D mesh by its own mesher, in the elements its settings ask for.
pub fn mesh3(m: &Model) -> Result<Mesh3, String> {
    let t = three(m)?;
    let shaped = |b: Mesh3| -> Result<Mesh3, String> {
        let sj = (0..b.count()).map(|e| super::quality::element(&b, e)[0]).fold(f64::INFINITY, f64::min);
        if sj < MIN_SJ { Err(format!("the mapped bricks would be badly shaped (smallest scaled Jacobian {sj:.2}, under {MIN_SJ})")) } else { Ok(b) }
    };
    match t.elements {
        Elements3::Bricks => {
            let mut b = bricks(m).map_err(|e| format!("The region cannot be meshed in bricks: {e}. Choose tetrahedra (Mesh › 3D Elements)."))?;
            if let Err(why) = shaped(b.clone()) {
                b.choice = format!("Bricks as asked, but {why}: tetrahedra (Mesh › 3D Elements) may be better here.");
            }
            Ok(b)
        }
        Elements3::Tets => tets(m),
        Elements3::Auto => match bricks(m).and_then(shaped) {
            Ok(b) => Ok(b),
            Err(why) => {
                let mut ms = tets(m)?;
                ms.choice = format!("Bricks were not made: {why}. Tetrahedra were made instead.");
                Ok(ms)
            }
        },
    }
}
