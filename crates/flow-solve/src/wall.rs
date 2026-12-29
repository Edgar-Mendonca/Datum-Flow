//! The distance to the nearest wall (0.2.15), which the Spalart–Allmaras model needs at every
//! point of the flow.
//!
//! It is the exact distance to the walls as meshed: every wall edge is the quadratic curve through
//! its three nodes (straight, or on an arc), and the distance to it is found by projecting onto it
//! (straight edges exactly; curved ones from the nearest of eight chords, refined by Newton's
//! method on the curve's parameter). Not an approximation by a Poisson or eikonal equation: for a
//! 2D model the exact search is cheap. The edges are kept in buckets on a grid, and a point looks
//! in rings of buckets around itself until no unseen edge can be nearer.

use rayon::prelude::*;

/// The walls, ready for distance queries.
pub struct Walls {
    /// Each wall edge: start, middle, end.
    edges: Vec<[[f64; 2]; 3]>,
    x0: [f64; 2],
    cell: f64,
    nx: usize,
    ny: usize,
    /// For each bucket (row-major), the edges whose box (widened) meets it.
    buckets: Vec<Vec<u32>>,
}

/// The point at parameter t ∈ [0, 1] on the quadratic edge (a, m, b) and its tangent.
fn at(e: &[[f64; 2]; 3], t: f64) -> ([f64; 2], [f64; 2]) {
    let n = [(1.0 - t) * (1.0 - 2.0 * t), 4.0 * t * (1.0 - t), t * (2.0 * t - 1.0)];
    let dn = [4.0 * t - 3.0, 4.0 - 8.0 * t, 4.0 * t - 1.0];
    let mut p = [0.0; 2];
    let mut d = [0.0; 2];
    for k in 0..3 {
        for c in 0..2 {
            p[c] += n[k] * e[k][c];
            d[c] += dn[k] * e[k][c];
        }
    }
    (p, d)
}

/// The distance from p to the straight piece a–b.
fn to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1]), t)
}

/// The distance from p to one quadratic edge.
pub fn to_edge(p: [f64; 2], e: &[[f64; 2]; 3]) -> f64 {
    let (a, m, b) = (e[0], e[1], e[2]);
    // Straight when the middle node lies on the chord.
    let chord = (b[0] - a[0]).hypot(b[1] - a[1]);
    let off = ((b[0] - a[0]) * (m[1] - a[1]) - (b[1] - a[1]) * (m[0] - a[0])).abs() / chord.max(1e-300);
    if off <= 1e-12 * chord {
        return to_segment(p, a, b).0;
    }
    // The nearest of eight chords brackets the nearest point; golden-section search on the curve
    // within the bracket, then Newton on (x(t) − p)·x'(t) = 0 to polish. Only points on the
    // curve are measured (a chord passes inside it).
    const K: usize = 8;
    let (mut best, mut tb) = (f64::INFINITY, 0.0);
    let mut prev = a;
    for k in 1..=K {
        let (q, _) = at(e, k as f64 / K as f64);
        let (d, s) = to_segment(p, prev, q);
        if d < best {
            best = d;
            tb = (k as f64 - 1.0 + s) / K as f64;
        }
        prev = q;
    }
    let dist = |t: f64| { let (x, _) = at(e, t); (x[0] - p[0]).hypot(x[1] - p[1]) };
    let (mut lo, mut hi) = ((tb - 1.0 / K as f64).max(0.0), (tb + 1.0 / K as f64).min(1.0));
    const G: f64 = 0.618_033_988_749_894_9;
    let (mut c, mut d) = (hi - G * (hi - lo), lo + G * (hi - lo));
    let (mut fc, mut fd) = (dist(c), dist(d));
    for _ in 0..60 {
        if fc < fd {
            hi = d;
            d = c;
            fd = fc;
            c = hi - G * (hi - lo);
            fc = dist(c);
        } else {
            lo = c;
            c = d;
            fc = fd;
            d = lo + G * (hi - lo);
            fd = dist(d);
        }
    }
    let mut t = 0.5 * (lo + hi);
    let ddx = [4.0 * (a[0] - 2.0 * m[0] + b[0]), 4.0 * (a[1] - 2.0 * m[1] + b[1])];
    for _ in 0..3 {
        let (x, dx) = at(e, t);
        let r = [x[0] - p[0], x[1] - p[1]];
        let df = dx[0] * dx[0] + dx[1] * dx[1] + r[0] * ddx[0] + r[1] * ddx[1];
        if df <= 0.0 {
            break;
        }
        let tn = (t - (r[0] * dx[0] + r[1] * dx[1]) / df).clamp(0.0, 1.0);
        if dist(tn) > dist(t) {
            break;
        }
        t = tn;
    }
    dist(t).min(dist(0.0)).min(dist(1.0))
}

impl Walls {
    /// The walls from their edges (start, middle, end); at least one.
    pub fn new(edges: Vec<[[f64; 2]; 3]>) -> Walls {
        // Each edge's box, widened by its diagonal: a quadratic edge lies inside the triangle of its
        // ends and its control point 2m − (a + b)/2, which is within that of the nodes' box.
        let boxes: Vec<([f64; 2], [f64; 2])> = edges.iter().map(|e| {
            let (mut a, mut b) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in e {
                for c in 0..2 {
                    a[c] = a[c].min(p[c]);
                    b[c] = b[c].max(p[c]);
                }
            }
            let pad = (b[0] - a[0]).hypot(b[1] - a[1]);
            ([a[0] - pad, a[1] - pad], [b[0] + pad, b[1] + pad])
        }).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (a, b) in &boxes {
            for c in 0..2 {
                lo[c] = lo[c].min(a[c]);
                hi[c] = hi[c].max(b[c]);
            }
        }
        if edges.is_empty() {
            return Walls { edges, x0: [0.0; 2], cell: 1.0, nx: 1, ny: 1, buckets: vec![vec![]] };
        }
        let (w, h) = ((hi[0] - lo[0]).max(1e-300), (hi[1] - lo[1]).max(1e-300));
        // About two edges per bucket along the walls, at most 1024 buckets a side.
        let span = w.max(h);
        let cell = (span / (edges.len() as f64 / 2.0).max(1.0)).max(span / 1024.0).max(1e-300);
        let (nx, ny) = (((w / cell).ceil() as usize).clamp(1, 1024), ((h / cell).ceil() as usize).clamp(1, 1024));
        let mut buckets = vec![vec![]; nx * ny];
        for (k, (a, b)) in boxes.iter().enumerate() {
            let i0 = (((a[0] - lo[0]) / cell).floor().max(0.0) as usize).min(nx - 1);
            let i1 = (((b[0] - lo[0]) / cell).floor().max(0.0) as usize).min(nx - 1);
            let j0 = (((a[1] - lo[1]) / cell).floor().max(0.0) as usize).min(ny - 1);
            let j1 = (((b[1] - lo[1]) / cell).floor().max(0.0) as usize).min(ny - 1);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    buckets[j * nx + i].push(k as u32);
                }
            }
        }
        Walls { edges, x0: lo, cell, nx, ny, buckets }
    }

    /// Whether there is any wall at all.
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// The distance from p to the nearest wall (infinite when there are none).
    pub fn distance(&self, p: [f64; 2]) -> f64 {
        if self.edges.is_empty() {
            return f64::INFINITY;
        }
        let fi = (p[0] - self.x0[0]) / self.cell;
        let fj = (p[1] - self.x0[1]) / self.cell;
        let ci = (fi.floor().max(0.0) as usize).min(self.nx - 1) as i64;
        let cj = (fj.floor().max(0.0) as usize).min(self.ny - 1) as i64;
        let mut best = f64::INFINITY;
        let most = self.nx.max(self.ny) as i64;
        for r in 0..=most {
            for j in (cj - r)..=(cj + r) {
                if j < 0 || j >= self.ny as i64 {
                    continue;
                }
                let step = if j == cj - r || j == cj + r { 1 } else { (2 * r).max(1) };
                let mut i = ci - r;
                while i <= ci + r {
                    if i >= 0 && i < self.nx as i64 {
                        for &k in &self.buckets[j as usize * self.nx + i as usize] {
                            best = best.min(to_edge(p, &self.edges[k as usize]));
                        }
                    }
                    i += step;
                }
            }
            let covered = ci - r <= 0 && cj - r <= 0 && ci + r >= self.nx as i64 - 1 && cj + r >= self.ny as i64 - 1;
            if covered || best <= self.unseen(p, ci, cj, r) {
                break;
            }
        }
        best
    }

    /// How near an edge not in the square of buckets searched (ring r about bucket ci, cj) can be:
    /// such edges lie in the grid outside the square, in four strips.
    fn unseen(&self, p: [f64; 2], ci: i64, cj: i64, r: i64) -> f64 {
        let c = self.cell;
        let (gx1, gy1) = (self.nx as f64 * c, self.ny as f64 * c);
        let (sx0, sx1) = (((ci - r) as f64 * c).max(0.0), ((ci + r + 1) as f64 * c).min(gx1));
        let (sy0, sy1) = (((cj - r) as f64 * c).max(0.0), ((cj + r + 1) as f64 * c).min(gy1));
        let (px, py) = (p[0] - self.x0[0], p[1] - self.x0[1]);
        let to = |x0: f64, x1: f64, y0: f64, y1: f64| -> f64 {
            if x1 <= x0 || y1 <= y0 { return f64::INFINITY; }
            (x0 - px).max(px - x1).max(0.0).hypot((y0 - py).max(py - y1).max(0.0))
        };
        to(0.0, sx0, 0.0, gy1).min(to(sx1, gx1, 0.0, gy1)).min(to(sx0, sx1, 0.0, sy0)).min(to(sx0, sx1, sy1, gy1))
    }

    /// The distance at many points, on every core.
    pub fn distances(&self, pts: &[[f64; 2]]) -> Vec<f64> {
        pts.par_iter().map(|p| self.distance(*p)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A circle of radius r about c as `n` quadratic edges with their middle nodes on it.
    fn circle(c: [f64; 2], r: f64, n: usize) -> Vec<[[f64; 2]; 3]> {
        let pt = |a: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
        (0..n).map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            let b = std::f64::consts::TAU * (k + 1) as f64 / n as f64;
            [pt(a), pt(0.5 * (a + b)), pt(b)]
        }).collect()
    }

    #[test]
    fn distances_to_straight_walls_are_exact() {
        // The channel between y = 0 and y = 2, from x = 0 to 10, each wall in 20 pieces.
        let mut e = vec![];
        for k in 0..20 {
            let (a, b) = (k as f64 * 0.5, (k + 1) as f64 * 0.5);
            e.push([[a, 0.0], [0.5 * (a + b), 0.0], [b, 0.0]]);
            e.push([[b, 2.0], [0.5 * (a + b), 2.0], [a, 2.0]]);
        }
        let w = Walls::new(e);
        for (p, d) in [([3.3, 0.1], 0.1), ([7.0, 1.0], 1.0), ([0.01, 1.9], 0.1), ([5.0, 1e-7], 1e-7), ([12.0, 1.0], (2.0f64).hypot(1.0)), ([-1.0, -1.0], 2f64.sqrt())] {
            let got = w.distance(p);
            assert!((got - d).abs() < 1e-14 * (1.0 + d), "{p:?}: {got} against {d}");
        }
    }

    #[test]
    fn distances_to_a_curved_wall_follow_the_quadratic_edges() {
        // Outside and inside a circle of radius 0.05 in 16 quadratic edges: the distance to the
        // quadratic edges themselves (against a dense sampling of them), and |ρ − R| up to the
        // edges' own departure from the circle.
        let (c, r) = ([0.2, 0.2], 0.05);
        let edges = circle(c, r, 16);
        let w = Walls::new(edges.clone());
        let dense = |p: [f64; 2]| edges.iter().flat_map(|e| (0..=20000).map(move |k| at(e, k as f64 / 20000.0).0)).map(|q| (q[0] - p[0]).hypot(q[1] - p[1])).fold(f64::INFINITY, f64::min);
        let (mut worst, mut off) = (0.0f64, 0.0f64);
        for k in 0..40 {
            let a = 0.1731 * k as f64;
            for rho in [0.0501, 0.051, 0.06, 0.1, 0.3, 0.049, 0.02, 1e-3] {
                let p = [c[0] + rho * a.cos(), c[1] + rho * a.sin()];
                let got = w.distance(p);
                worst = worst.max((got - dense(p)).abs());
                off = off.max((got - (rho - r).abs()).abs());
            }
        }
        assert!(worst < 4e-8 * r && off < 1e-4 * r, "{worst} {off}");
        // On the quadratic curve itself the distance is zero, and from its middle node too.
        let e = edges[3];
        let (on, _) = at(&e, 0.37);
        assert!(to_edge(on, &e) < 1e-15 && to_edge(e[1], &e) < 1e-15);
        // A finer circle comes closer to |ρ − R| (the edges' departure falls as h⁴).
        let fine = Walls::new(circle(c, r, 64));
        let p = [c[0] + 0.07 * 0.3f64.cos(), c[1] + 0.07 * 0.3f64.sin()];
        assert!((fine.distance(p) - 0.02).abs() < 4e-6 * r, "{}", fine.distance(p) - 0.02);
    }

    #[test]
    fn many_points_agree_with_a_search_of_every_edge() {
        // A ring of edges and a line: the bucket search finds what looking at every edge finds.
        let mut e = circle([0.5, 0.5], 0.2, 40);
        for k in 0..30 {
            let (a, b) = (k as f64 / 30.0, (k + 1) as f64 / 30.0);
            e.push([[a, 0.0], [0.5 * (a + b), 0.0], [b, 0.0]]);
        }
        let w = Walls::new(e.clone());
        let pts: Vec<[f64; 2]> = (0..2000).map(|k| [((k * 37) % 101) as f64 / 80.0 - 0.1, ((k * 53) % 97) as f64 / 70.0 - 0.2]).collect();
        let got = w.distances(&pts);
        for (p, g) in pts.iter().zip(got) {
            let all = e.iter().map(|x| to_edge(*p, x)).fold(f64::INFINITY, f64::min);
            assert_eq!(g, all, "{p:?}");
        }
        assert!(Walls::new(vec![]).distance([0.0, 0.0]).is_infinite());
    }
}
