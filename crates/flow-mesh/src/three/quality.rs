//! The 3D mesh quality report (0.2.11, from Datum Mesh's report, with the Jacobian ratio and the
//! angles added): shape metrics with their extremes, means and histograms, and the validity
//! checks. A mesh with an element turned inside out is refused before it is kept.
//!
//! The metrics, each 1 for the ideal element (a cube, a regular tetrahedron), on the corner nodes
//! (Knupp, "Algebraic mesh quality metrics", SIAM J. Sci. Comput. 23, 2001). At a corner k the
//! corner matrix A_k has as columns the three edges leaving it; for tetrahedra it is taken against
//! the regular tetrahedron: T_k = A_k W⁻¹.
//!
//! - **Scaled Jacobian**: det A_k / (|e₁| |e₂| |e₃|), the smallest over the corners (tetrahedra × √2
//!   so the regular one scores 1). Negative for an inverted corner.
//! - **Jacobian ratio**: the smallest det J of the curved (quadratic) map over its largest, at the
//!   integration points and nodes; not above zero for an element folded anywhere inside.
//! - **Aspect ratio**: bricks, the longest of the three mean edge lengths over the shortest;
//!   tetrahedra, ℓ_max / (2√6 r) with r the inradius 3V / ΣA_f. 1 is ideal, larger is worse.
//! - **Skew** (Knupp): the shape metric of the corner matrices with unit columns, so only the angles count.
//! - **Smallest and largest angle**: tetrahedra, the six dihedral angles (70.5° for the regular one);
//!   bricks, the corner angles of their six faces (90° for a cube).

use super::elem::{self, cross, dot, norm, sub, P};
use super::mesh3::{closure, no_inner_vertex, Mesh3};
use serde::Serialize;

/// One metric over the mesh: its extremes, mean and histogram (counts between `edges`).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Metric {
    pub key: &'static str,
    pub name: &'static str,
    pub definition: &'static str,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub edges: Vec<f64>,
    pub counts: Vec<usize>,
    /// The element with the worst value.
    pub worst: usize,
}

/// A boundary tag's share of the surface.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TagArea {
    pub faces: usize,
    pub area: f64,
}

/// The report.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Report {
    pub kind: String,
    pub elements: usize,
    pub nodes: usize,
    pub corners: usize,
    /// Unknowns of a 3D flow solve on it (three velocities per node, a pressure per corner).
    pub unknowns: usize,
    pub metrics: Vec<Metric>,
    /// Elements turned inside out or folded (det J not above zero somewhere inside).
    pub inverted: usize,
    /// Faces shared by more than two elements; boundary edges not closed; faces pointing in.
    pub overlaps: usize,
    pub open_edges: usize,
    pub inward: usize,
    pub untagged: usize,
    /// Tetrahedra with all four corners on the boundary (none left after the split).
    pub no_inner_vertex: usize,
    /// How many were split at their centre.
    pub split: usize,
    pub volume: f64,
    pub geometry_volume: Option<f64>,
    pub volume_error: Option<f64>,
    /// |∮ n dA| / area, and ∮ x·n dA / (3V) − 1: both 0 for a closed surface.
    pub normal_sum: f64,
    pub flux_error: f64,
    pub tags: Vec<TagArea>,
    pub method: String,
    pub choice: String,
}

const SJ_EDGES: [f64; 7] = [-1.0, 0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const AR_EDGES: [f64; 7] = [1.0, 1.5, 2.0, 3.0, 5.0, 10.0, f64::INFINITY];
const ANG_EDGES: [f64; 8] = [0.0, 10.0, 20.0, 30.0, 45.0, 60.0, 90.0, 180.0];

fn metric(key: &'static str, name: &'static str, definition: &'static str, v: &[f64], edges: &[f64], high_good: bool) -> Metric {
    let mut counts = vec![0; edges.len() - 1];
    for &x in v {
        let i = edges.windows(2).position(|w| x < w[1]).unwrap_or(edges.len() - 2);
        counts[i] += 1;
    }
    let worst = if high_good {
        v.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0).unwrap_or(0)
    } else {
        v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0).unwrap_or(0)
    };
    Metric {
        key,
        name,
        definition,
        min: v.iter().copied().fold(f64::INFINITY, f64::min),
        max: v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        mean: v.iter().sum::<f64>() / v.len().max(1) as f64,
        edges: edges.to_vec(),
        counts,
        worst,
    }
}

fn det3(a: P, b: P, c: P) -> f64 {
    dot(a, cross(b, c))
}

/// 3 det(T)^(2/3) / |T|²_F, 0 for a flat or inverted T (from Datum Mesh).
fn shape_of(t: [P; 3]) -> f64 {
    let d = det3(t[0], t[1], t[2]);
    if !(d > 0.0) {
        return 0.0;
    }
    let f2: f64 = t.iter().map(|c| dot(*c, *c)).sum();
    3.0 * d.powf(2.0 / 3.0) / f2
}

/// The columns of A W⁻¹ for a regular tetrahedron's corner W of unit edges (from Datum Mesh).
fn against_regular(a: [P; 3]) -> [P; 3] {
    let s3 = 3f64.sqrt();
    let w = [[1.0, 0.5, 0.5], [0.0, s3 / 2.0, s3 / 6.0], [0.0, 0.0, (2.0f64 / 3.0).sqrt()]];
    let mut inv = [[0.0; 3]; 3];
    inv[0][0] = 1.0 / w[0][0];
    inv[1][1] = 1.0 / w[1][1];
    inv[2][2] = 1.0 / w[2][2];
    inv[0][1] = -w[0][1] * inv[1][1] / w[0][0];
    inv[1][2] = -w[1][2] * inv[2][2] / w[1][1];
    inv[0][2] = -(w[0][1] * inv[1][2] + w[0][2] * inv[2][2]) / w[0][0];
    [0, 1, 2].map(|j| [0, 1, 2].map(|r| (0..3).map(|i| a[i][r] * inv[i][j]).sum()))
}

fn angle(a: P, b: P) -> f64 {
    (dot(a, b) / (norm(a) * norm(b)).max(1e-300)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Per-element values: (scaled Jacobian, Jacobian ratio, aspect ratio, skew, smallest angle, largest angle).
pub fn element(m: &Mesh3, e: usize) -> [f64; 6] {
    let xyz = m.xyz(e);
    let p = |i: usize| xyz[i];
    let (lo, hi) = elem::det_range(&xyz);
    let ratio = if hi > 0.0 { lo / hi } else { -1.0 };
    if m.hex() {
        let c = elem::HEX_CORNER;
        let mut sj = f64::INFINITY;
        let mut sk = 0.0;
        let mut flat = false;
        for k in 0..8 {
            let cols = [0, 1, 2].map(|d| {
                let mut nb = c[k];
                nb[d] = -nb[d];
                let j = c.iter().position(|x| *x == nb).unwrap_or(0);
                if c[k][d] < 0.0 { sub(p(j), p(k)) } else { sub(p(k), p(j)) }
            });
            let l = cols.map(norm);
            let s = det3(cols[0], cols[1], cols[2]) / (l[0] * l[1] * l[2]).max(1e-300);
            sj = sj.min(s);
            if s > 0.0 { sk += 1.0 / s.powf(2.0 / 3.0) } else { flat = true }
        }
        let mean_len = |d: usize| -> f64 { elem::HEX_EDGES.iter().filter(|&&(a, b)| (0..3).all(|x| x == d || c[a][x] == c[b][x])).map(|&(a, b)| norm(sub(p(a), p(b)))).sum::<f64>() / 4.0 };
        let ml = [0, 1, 2].map(mean_len);
        let ar = ml.iter().copied().fold(0.0, f64::max) / ml.iter().copied().fold(f64::INFINITY, f64::min).max(1e-300);
        let (mut amin, mut amax) = (180.0f64, 0.0f64);
        for f in elem::HEX_FACES {
            for r in 0..4 {
                let a = angle(sub(p(f[(r + 1) % 4]), p(f[r])), sub(p(f[(r + 3) % 4]), p(f[r])));
                amin = amin.min(a);
                amax = amax.max(a);
            }
        }
        return [sj, ratio, ar, if flat { 0.0 } else { 8.0 / sk }, amin, amax];
    }
    const NB: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 2, 0, 3], [2, 0, 1, 3], [3, 0, 2, 1]];
    let mut sj = f64::INFINITY;
    let mut sk = 0.0;
    let mut flat = false;
    for nb in NB {
        let cols = [sub(p(nb[1]), p(nb[0])), sub(p(nb[2]), p(nb[0])), sub(p(nb[3]), p(nb[0]))];
        let l = cols.map(norm);
        let s = 2f64.sqrt() * det3(cols[0], cols[1], cols[2]) / (l[0] * l[1] * l[2]).max(1e-300);
        sj = sj.min(s);
        let unitc = [0, 1, 2].map(|i| cols[i].map(|v| v / l[i].max(1e-300)));
        let qs = shape_of(against_regular(unitc));
        if qs > 0.0 { sk += 1.0 / qs } else { flat = true }
    }
    let v = det3(sub(p(1), p(0)), sub(p(2), p(0)), sub(p(3), p(0))).abs() / 6.0;
    let area: f64 = elem::TET_FACES.iter().map(|f| 0.5 * norm(cross(sub(p(f[1]), p(f[0])), sub(p(f[2]), p(f[0]))))).sum();
    let lmax = elem::TET_EDGES.iter().map(|&(a, b)| norm(sub(p(a), p(b)))).fold(0.0, f64::max);
    let r = 3.0 * v / area.max(1e-300);
    let ar = lmax / (2.0 * 6f64.sqrt() * r).max(1e-300);
    // Dihedral angles: at edge (a, b), between the faces opposite the other two corners.
    let fnorm = |k: usize| {
        let f = elem::TET_FACES[k];
        cross(sub(p(f[1]), p(f[0])), sub(p(f[2]), p(f[0])))
    };
    let (mut amin, mut amax) = (180.0f64, 0.0f64);
    for (a, b) in elem::TET_EDGES {
        let others: Vec<usize> = (0..4).filter(|&i| i != a && i != b).collect();
        let d = 180.0 - angle(fnorm(others[0]), fnorm(others[1]));
        amin = amin.min(d);
        amax = amax.max(d);
    }
    [sj, ratio, ar, if flat { 0.0 } else { 4.0 / sk }, amin, amax]
}

/// The report of a mesh, and each element's scaled Jacobian (for colouring the view).
pub fn report(m: &Mesh3) -> (Report, Vec<f32>) {
    let n = m.count();
    let vals: Vec<[f64; 6]> = (0..n).map(|e| element(m, e)).collect();
    let col = |i: usize| vals.iter().map(|v| v[i]).collect::<Vec<f64>>();
    let hex = m.hex();
    let metrics = vec![
        metric("sj", "Scaled Jacobian", if hex { "det of the three edges at a corner over the product of their lengths, the smallest of the 8 corners" } else { "√2 × det of the three edges at a corner over the product of their lengths, the smallest of the 4 corners" }, &col(0), &SJ_EDGES, true),
        metric("ratio", "Jacobian ratio", "the smallest det J of the curved element over its largest, at its integration points and nodes", &col(1), &SJ_EDGES, true),
        metric("aspect", "Aspect ratio", if hex { "the longest of the three mean edge lengths over the shortest" } else { "the longest edge over 2√6 × the inradius" }, &col(2), &AR_EDGES, false),
        metric("skew", "Skew (Knupp)", "the shape metric of the corner matrices with unit edges: only the angles count (1 ideal)", &col(3), &SJ_EDGES, true),
        metric("min_angle", "Smallest angle (°)", if hex { "the smallest corner angle of the brick's faces" } else { "the smallest dihedral angle" }, &col(4), &ANG_EDGES, true),
        metric("max_angle", "Largest angle (°)", if hex { "the largest corner angle of the brick's faces" } else { "the largest dihedral angle" }, &col(5), &ANG_EDGES, false),
    ];
    let c = closure(m);
    let vol = c.volume;
    let gv = m.geom_volume.filter(|v| *v > 0.0);
    let mut tags = vec![TagArea { faces: 0, area: 0.0 }; m.tags.len()];
    for (k, a) in m.tag_areas().into_iter().enumerate() {
        tags[k].area = a;
    }
    for f in &m.faces {
        tags[f.tag as usize].faces += 1;
    }
    let r = Report {
        kind: m.kind().into(),
        elements: n,
        nodes: m.nodes.len(),
        corners: m.nv,
        unknowns: 3 * m.nodes.len() + m.nv,
        metrics,
        inverted: vals.iter().filter(|v| !(v[1] > 0.0)).count(),
        overlaps: c.overlaps,
        open_edges: c.open_edges,
        inward: c.inward,
        untagged: c.untagged,
        no_inner_vertex: no_inner_vertex(m).len(),
        split: m.split,
        volume: vol,
        geometry_volume: gv,
        volume_error: gv.map(|g| (vol - g) / g),
        normal_sum: c.normal_sum,
        flux_error: c.flux_volume / vol - 1.0,
        tags,
        method: m.method.clone(),
        choice: m.choice.clone(),
    };
    (r, vals.iter().map(|v| v[0] as f32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::three::mesh3::Mesh3;

    #[test]
    fn ideal_elements_score_one_and_their_angles_are_right() {
        let cube = crate::three::mesh3::cube(1);
        let (r, _) = report(&cube);
        for k in ["sj", "ratio", "skew"] {
            let m = r.metrics.iter().find(|m| m.key == k).unwrap();
            assert!((m.min - 1.0).abs() < 1e-12, "{k} {}", m.min);
        }
        let a = &r.metrics[4];
        assert!((a.min - 90.0).abs() < 1e-9 && (r.metrics[5].max - 90.0).abs() < 1e-9);
        assert_eq!((r.inverted, r.open_edges, r.overlaps, r.inward), (0, 0, 0, 0));
        // A regular tetrahedron with its mid-edge nodes: dihedral angles arccos(1/3).
        let s = 1.0 / 2f64.sqrt();
        let c: Vec<P> = vec![[1.0, 0.0, -s], [-1.0, 0.0, -s], [0.0, 1.0, s], [0.0, -1.0, s]];
        let mut nodes = c.clone();
        for (a, b) in elem::TET_EDGES {
            nodes.push([0, 1, 2].map(|k| (c[a][k] + c[b][k]) / 2.0));
        }
        let t = Mesh3::assemble(nodes, 10, (0..10).collect(), vec![], &|_| None).unwrap();
        let (r, _) = report(&t);
        let d = (1.0f64 / 3.0).acos().to_degrees();
        assert!((r.metrics[4].min - d).abs() < 1e-9 && (r.metrics[5].max - d).abs() < 1e-9);
        assert!((r.metrics[0].min - 1.0).abs() < 1e-12 && (r.metrics[2].max - 1.0).abs() < 1e-12);
        assert_eq!(r.no_inner_vertex, 1);
    }
}
