//! Boundary layers: thin elements stacked along the walls, so the steep velocity and temperature
//! changes there are resolved with few elements.
//!
//! Along each run of wall points of an outline, points are set off into the fluid along the
//! wall's inward normal (averaged at corners, lengthened so the layers keep their thickness) at
//! the layer heights h₁, h₁(1 + g), … . Where a run of walls meets another boundary (an inlet, an
//! outlet), the layer's points lie on that boundary. The quadrilaterals between neighbouring
//! offsets are split into two triangles each. The rest of the region is meshed inside the
//! outermost offset line, which replaces the wall in the outline handed to the triangulator.
//! Layers that would fold (at a tight inside corner) or cross (in a narrow gap) are thinned until
//! they fit.

/// One closed outline: its points in order, which segment (i → i+1) is a wall, and +1 when the
/// fluid is on the left of the direction of travel, −1 when on the right.
pub struct Outline {
    pub pts: Vec<[f64; 2]>,
    pub wall: Vec<bool>,
    pub side: f64,
}

/// The layers of every outline.
pub struct Built {
    /// For each outline, the outline the rest of the mesh fills: None when it has no walls.
    pub inner: Vec<Option<Vec<[f64; 2]>>>,
    /// The layer triangles (any orientation).
    pub tris: Vec<[[f64; 2]; 3]>,
    /// How much the asked-for thickness had to be cut to fit (1 = not at all).
    pub scale: f64,
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] { [a[0] - b[0], a[1] - b[1]] }
fn add(a: [f64; 2], b: [f64; 2], k: f64) -> [f64; 2] { [a[0] + b[0] * k, a[1] + b[1] * k] }
fn len(a: [f64; 2]) -> f64 { a[0].hypot(a[1]) }
fn unit(a: [f64; 2]) -> [f64; 2] { let l = len(a).max(1e-300); [a[0] / l, a[1] / l] }
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 { a[0] * b[1] - a[1] * b[0] }
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 { a[0] * b[0] + a[1] * b[1] }

/// The heights of the layers above the wall: 0, h₁, h₁ + h₁g, …
fn heights(first: f64, growth: f64, count: u32) -> Vec<f64> {
    let mut h = vec![0.0];
    let mut t = first;
    for _ in 0..count {
        let last = *h.last().unwrap_or(&0.0);
        h.push(last + t);
        t *= growth;
    }
    h
}

/// The layers of one outline at the given heights (scaled by `k`): the inner outline and the
/// triangles, or None when they do not fit (a fold, or a run end too short).
/// An inner outline and its layer triangles.
type Layered = (Vec<[f64; 2]>, Vec<[[f64; 2]; 3]>);

fn one(o: &Outline, hs: &[f64], k: f64) -> Option<Layered> {
    let n = o.pts.len();
    let p = |i: usize| o.pts[i % n];
    let inward = |i: usize| { let d = unit(sub(p(i + 1), p(i))); [-d[1] * o.side, d[0] * o.side] };
    let w = |i: usize| o.wall[i % n];
    let top = hs[hs.len() - 1] * k;
    // At each point: None when it is not on a wall; else the offsets at every height.
    let mut cols: Vec<Option<Vec<[f64; 2]>>> = vec![None; n];
    // Run ends whose column stands free in the fluid (the next boundary runs on nearly straight,
    // as ahead of a flat plate): the rest of the mesh then meets the column itself.
    let mut free = vec![false; n];
    for i in 0..n {
        let (before, after) = (w(i + n - 1), w(i));
        if !before && !after {
            continue;
        }
        let dir = if before && after {
            let (a, b) = (inward(i + n - 1), inward(i));
            let m = unit([a[0] + b[0], a[1] + b[1]]);
            // Lengthened at a corner so the layers keep their thickness from both walls.
            let c = dot(m, a).max(0.5);
            [m[0] / c, m[1] / c]
        } else {
            // The end of a run: along the neighbouring boundary, away from the corner, as far as
            // keeps the layer's thickness across the wall.
            let (other, nw) = if after { (sub(p(i + n - 1), p(i)), inward(i)) } else { (sub(p(i + 1), p(i)), inward(i + n - 1)) };
            let d = unit(other);
            let c = dot(d, nw);
            if c < 0.3 {
                free[i] = true;
                nw
            } else {
                if top >= 0.8 * len(other) * c {
                    return None;
                }
                [d[0] / c, d[1] / c]
            }
        };
        cols[i] = Some(hs.iter().map(|h| add(p(i), dir, h * k)).collect());
    }
    if cols.iter().all(|c| c.is_none()) {
        return Some((o.pts.clone(), vec![]));
    }
    // The triangles: two in each quadrilateral between neighbouring wall points.
    let mut tris = vec![];
    for i in 0..n {
        if !w(i) {
            continue;
        }
        let (a, b) = (cols[i].as_ref()?, cols[(i + 1) % n].as_ref()?);
        for j in 0..hs.len() - 1 {
            let (p0, p1, p2, p3) = (a[j], b[j], b[j + 1], a[j + 1]);
            // The shorter diagonal.
            let (t1, t2) = if len(sub(p2, p0)) <= len(sub(p3, p1)) { ([p0, p1, p2], [p0, p2, p3]) } else { ([p0, p1, p3], [p1, p2, p3]) };
            for t in [t1, t2] {
                // Fluid on the inward side: the triangle turns the same way as the outline's fluid.
                let s = cross(sub(t[1], t[0]), sub(t[2], t[0])) * o.side;
                if s <= 0.0 {
                    return None;
                }
                tris.push(t);
            }
        }
    }
    // The inner outline: walls replaced by their outermost offsets; the points of a neighbouring
    // boundary that the layer covers are left out.
    let mut inner = vec![];
    for i in 0..n {
        match &cols[i] {
            Some(c) => {
                let (before, after) = (w(i + n - 1), w(i));
                if before && after {
                    inner.push(c[c.len() - 1]);
                } else if free[i] && after {
                    // A free column at a run's start: the wall's corner, then up the column.
                    inner.extend(c.iter().copied());
                } else if free[i] {
                    // At a run's end: down the column to the wall.
                    inner.extend(c.iter().rev().copied());
                } else if after {
                    // A run starts here: drop the covered points before it, then go up the column.
                    let edge = c[c.len() - 1];
                    while inner.last().is_some_and(|q: &[f64; 2]| len(sub(*q, p(i))) <= len(sub(edge, p(i))) * (1.0 + 1e-9)) {
                        inner.pop();
                    }
                    inner.push(edge);
                } else {
                    inner.push(c[c.len() - 1]);
                }
            }
            None => {
                // After a run ends, skip the points the layer covers.
                let prev = (0..n).rev().map(|k| (i + k) % n).find(|j| cols[*j].is_some() && !w(*j) && w(*j + n - 1) && !free[*j]);
                let covered = prev.is_some_and(|j| {
                    let c = cols[j].as_ref().expect("found above");
                    let reach = len(sub(c[c.len() - 1], p(j)));
                    // Only right after the run (no other point between).
                    (j + 1) % n == i && len(sub(p(i), p(j))) <= reach * (1.0 + 1e-9)
                });
                if !covered {
                    inner.push(p(i));
                }
            }
        }
    }
    // A run that starts at point 0 may have left covered points at the end of the list.
    if let Some(c) = cols[0].as_ref().filter(|_| w(0) && !w(n - 1) && !free[0]) {
        let edge = c[c.len() - 1];
        while inner.len() > 1 && inner.last().is_some_and(|q| len(sub(*q, p(0))) <= len(sub(edge, p(0))) * (1.0 + 1e-9)) {
            inner.pop();
        }
    }
    Some((inner, tris))
}

/// Whether segments ab and cd cross (touching at shared ends does not count).
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (d1, d2) = (cross(sub(b, a), sub(c, a)), cross(sub(b, a), sub(d, a)));
    let (d3, d4) = (cross(sub(d, c), sub(a, c)), cross(sub(d, c), sub(b, c)));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Whether any two segments of the closed polylines cross (a spatial hash keeps it quick).
fn any_crossing(loops: &[&Vec<[f64; 2]>], cell: f64) -> bool {
    let mut segs: Vec<([f64; 2], [f64; 2])> = vec![];
    for l in loops {
        for i in 0..l.len() {
            segs.push((l[i], l[(i + 1) % l.len()]));
        }
    }
    let key = |x: f64| (x / cell).floor() as i64;
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (k, (a, b)) in segs.iter().enumerate() {
        for x in key(a[0].min(b[0]))..=key(a[0].max(b[0])) {
            for y in key(a[1].min(b[1]))..=key(a[1].max(b[1])) {
                let v = grid.entry((x, y)).or_default();
                if v.len() < 64 {
                    v.push(k);
                }
            }
        }
    }
    grid.values().any(|v| (0..v.len()).any(|i| (i + 1..v.len()).any(|j| { let (s, t) = (segs[v[i]], segs[v[j]]); crosses(s.0, s.1, t.0, t.1) })))
}

/// Build the layers of every outline; their thickness is halved until nothing folds or crosses.
/// An error says why they cannot be made at all.
pub fn build(outlines: &[Outline], first: f64, growth: f64, count: u32, cell: f64) -> Result<Built, String> {
    let hs = heights(first, growth, count);
    let mut k = 1.0;
    for _ in 0..8 {
        let mut ok = true;
        let mut inner = vec![];
        let mut tris = vec![];
        for o in outlines {
            match one(o, &hs, k) {
                Some((l, t)) => {
                    inner.push(if t.is_empty() { None } else { Some(l) });
                    tris.extend(t);
                }
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            let all: Vec<&Vec<[f64; 2]>> = inner.iter().enumerate().map(|(i, l)| l.as_ref().unwrap_or(&outlines[i].pts)).collect();
            if !any_crossing(&all, cell) {
                return Ok(Built { inner, tris, scale: k });
            }
        }
        k *= 0.5;
    }
    Err("The boundary layers do not fit: a gap or a corner is too small for them. Use fewer layers or a thinner first layer, or a smaller element size at the walls.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_gets_its_layers_along_both_walls_and_the_ends_on_the_inlet_and_outlet() {
        // A 10 × 1 channel, walls top and bottom, inlet and outlet at the ends.
        let pts = vec![[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 0.5], [10.0, 1.0], [5.0, 1.0], [0.0, 1.0], [0.0, 0.5]];
        let wall = vec![true, true, false, false, true, true, false, false];
        let b = build(&[Outline { pts, wall, side: 1.0 }], 0.01, 1.5, 3, 0.5).unwrap();
        assert_eq!(b.scale, 1.0);
        // Two runs of two wall segments, three layers, two triangles each.
        assert_eq!(b.tris.len(), 2 * 2 * 3 * 2);
        let inner = b.inner[0].as_ref().unwrap();
        let t = 0.01 + 0.015 + 0.0225;
        // The inner outline runs at the layers' top along both walls.
        assert!(inner.iter().filter(|p| (p[1] - t).abs() < 1e-12).count() == 3, "{inner:?}");
        assert!(inner.iter().filter(|p| (p[1] - (1.0 - t)).abs() < 1e-12).count() == 3, "{inner:?}");
        // The area of the layers is exactly their thickness times the walls' length.
        let area: f64 = b.tris.iter().map(|t| cross(sub(t[1], t[0]), sub(t[2], t[0])).abs() / 2.0).sum();
        assert!((area - 2.0 * 10.0 * t).abs() < 1e-12, "{area}");
    }

    #[test]
    fn a_plate_in_a_stream_ends_its_layers_with_columns_in_the_fluid() {
        // Slip ahead, a plate, slip behind, along the bottom of a box.
        let pts = vec![[-1.0, 0.0], [0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 2.0], [-1.0, 2.0]];
        let wall = vec![false, true, true, false, false, false, false];
        let b = build(&[Outline { pts, wall, side: 1.0 }], 0.01, 1.2, 3, 0.5).unwrap();
        let inner = b.inner[0].as_ref().unwrap();
        // The inner outline has the plate's two ends and both columns: 3 + 3 + 1 (the middle) + the rest.
        assert!(inner.contains(&[0.0, 0.0]) && inner.contains(&[1.0, 0.0]), "{inner:?}");
        assert_eq!(inner.len(), 7 - 3 + 2 * 4 + 1, "{inner:?}");
        assert_eq!(b.tris.len(), 2 * 3 * 2);
    }

    #[test]
    fn a_round_body_gets_closed_layers_and_a_narrow_gap_thinner_ones() {
        let n = 64;
        let circle: Vec<[f64; 2]> = (0..n).map(|i| { let a = std::f64::consts::TAU * i as f64 / n as f64; [a.cos(), a.sin()] }).collect();
        // A hole: its points run anticlockwise and the fluid is outside, on the right.
        let b = build(&[Outline { pts: circle.clone(), wall: vec![true; n], side: -1.0 }], 0.01, 1.2, 4, 0.5).unwrap();
        assert_eq!(b.tris.len(), n * 4 * 2);
        let inner = b.inner[0].as_ref().unwrap();
        assert!(inner.iter().all(|p| p[0].hypot(p[1]) > 1.0));
        // Layers 0.4 thick on both walls of a channel 0.5 wide cannot fit: they are thinned.
        let pts = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 0.5], [0.0, 0.5]];
        let b = build(&[Outline { pts, wall: vec![true, false, true, false], side: 1.0 }], 0.1, 1.0, 4, 0.2).unwrap();
        assert!(b.scale < 1.0 && b.scale * 0.4 * 2.0 < 0.5, "{}", b.scale);
    }
}
