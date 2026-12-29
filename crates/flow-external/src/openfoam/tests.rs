use super::*;
use flow_core::examples;
use flow_core::model::*;
use std::time::Instant;

const LOG: &str = include_str!("../../tests/data/foam_log.txt");
const U: &str = include_str!("../../tests/data/foam_U");
const P: &str = include_str!("../../tests/data/foam_p");
const FORCE: &str = include_str!("../../tests/data/foam_force.dat");
const FORCES_OLD: &str = include_str!("../../tests/data/foam_forces_old.dat");

fn meshed(m: &Model) -> (flow_mesh::Mesh, Setup) {
    let mesh = flow_mesh::mesh(m).unwrap();
    let s = Setup::from_model(m, &mesh).unwrap();
    (mesh, s)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// A face's area vector (by its points' order) and centre.
fn area(pm: &case::PolyMesh, f: usize) -> ([f64; 3], [f64; 3]) {
    let v: Vec<[f64; 3]> = pm.faces[f].iter().map(|&k| pm.points[k]).collect();
    let mut s = [0.0; 3];
    for i in 1..v.len() - 1 {
        let c = cross(sub(v[i], v[0]), sub(v[i + 1], v[0]));
        s = [s[0] + 0.5 * c[0], s[1] + 0.5 * c[1], s[2] + 0.5 * c[2]];
    }
    let n = v.len() as f64;
    (s, [v.iter().map(|p| p[0]).sum::<f64>() / n, v.iter().map(|p| p[1]).sum::<f64>() / n, v.iter().map(|p| p[2]).sum::<f64>() / n])
}

#[test]
fn the_poly_mesh_is_one_layer_of_closed_prisms_in_openfoams_order() {
    let m = examples::cylinder();
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let pm = &c.poly;
    let (n, t) = (mesh.nodes.len(), mesh.tris.len());
    // Counts: two layers of points, four prisms per element, every face once.
    assert_eq!(pm.points.len(), 2 * n);
    assert_eq!(pm.cells.len(), 4 * t);
    let nb: usize = mesh.edges.len() * 2;
    let ni = (3 * 4 * t - nb) / 2;
    assert_eq!(pm.internal(), ni);
    assert_eq!(pm.faces.len(), ni + nb + 2 * 4 * t);
    assert_eq!(pm.owner.len(), pm.faces.len());
    // Upper-triangular order: internal faces by owner, then neighbour, each owner below its neighbour.
    assert!(pm.owner[..ni].iter().zip(&pm.neighbour).all(|(o, nb)| o < nb));
    assert!((1..ni).all(|f| (pm.owner[f - 1], pm.neighbour[f - 1]) < (pm.owner[f], pm.neighbour[f])));
    // Boundary faces grouped by patch, one after the other, the front and back last.
    assert_eq!(pm.patches.len(), m.boundaries.len() + 1);
    let mut at = ni;
    for p in &pm.patches {
        assert_eq!(p.start, at);
        at += p.n;
    }
    assert_eq!(at, pm.faces.len());
    assert_eq!(pm.patches.last().unwrap(), &case::Patch { name: case::EMPTY.into(), kind: "empty", start: ni + nb, n: 8 * t });
    for b in &m.boundaries {
        let p = pm.patches.iter().find(|p| p.name == case::patch_name(b)).unwrap();
        assert_eq!(p.n, 2 * mesh.edges.iter().filter(|e| e.boundary == b.id).count());
        assert_eq!(p.kind, match b.kind { BcKind::Wall { .. } => "wall", _ => "patch" });
    }
    // Every cell is closed (its faces' outward areas sum to nothing) with a positive volume,
    // internal faces point from owner to neighbour, boundary faces out of the region.
    let mut sum = vec![[0.0f64; 3]; pm.cells.len()];
    let mut vol = vec![0.0f64; pm.cells.len()];
    let centre = |c: usize| { let x = pm.centre(c); [x[0], x[1], 0.5 * m.physics.depth] };
    for f in 0..pm.faces.len() {
        let (a, x) = area(pm, f);
        let o = pm.owner[f];
        for k in 0..3 { sum[o][k] += a[k]; }
        vol[o] += (a[0] * x[0] + a[1] * x[1] + a[2] * x[2]) / 3.0;
        let d = sub(x, centre(o));
        assert!(a[0] * d[0] + a[1] * d[1] + a[2] * d[2] > 0.0, "face {f} points into its owner");
        if f < ni {
            let nb = pm.neighbour[f];
            for k in 0..3 { sum[nb][k] -= a[k]; }
            vol[nb] -= (a[0] * x[0] + a[1] * x[1] + a[2] * x[2]) / 3.0;
        }
    }
    let scale = mesh.area().sqrt() * m.physics.depth;
    assert!(sum.iter().all(|s| s.iter().all(|x| x.abs() < 1e-12 * scale)), "a cell is not closed");
    assert!(vol.iter().all(|v| *v > 0.0));
    let total: f64 = vol.iter().sum();
    assert!((total - mesh.area() * m.physics.depth).abs() < 1e-5 * total, "{total}");
    // Every point is used; the boundary faces of each patch lie on its boundary's edges.
    let mut used = vec![false; pm.points.len()];
    for f in &pm.faces { for &k in f { used[k] = true; } }
    assert!(used.iter().all(|u| *u));
    assert_eq!(pm.on_edge.len(), nb);
}

/// The five polyMesh files say what the mesh holds, in OpenFOAM's text format.
#[test]
fn the_poly_mesh_files_hold_the_mesh_as_written() {
    let m = examples::cavity(100.0);
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let pm = &c.poly;
    let count = |name: &str| -> (String, usize, Vec<String>) {
        let t = c.file(&format!("constant/polyMesh/{name}")).unwrap_or_else(|| panic!("{name}"));
        let body = &t[t.find("}\n").unwrap() + 2..];
        let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
        let n: usize = lines.next().unwrap().parse().unwrap();
        assert_eq!(lines.next(), Some("("));
        let items: Vec<String> = lines.take_while(|l| *l != ")").map(str::to_string).collect();
        (t.to_string(), n, items)
    };
    let (t, n, pts) = count("points");
    assert!(t.contains("class       vectorField;") && t.contains("object      points;") && n == pm.points.len() && pts.len() == n);
    assert_eq!(pts[1], format!("({:?} {:?} 0.0)", mesh.nodes[1][0], mesh.nodes[1][1]));
    let (t, n, faces) = count("faces");
    assert!(t.contains("class       faceList;") && n == pm.faces.len());
    assert!(faces[..pm.internal()].iter().all(|f| f.starts_with("4(")) && faces.last().unwrap().starts_with("3("));
    let (t, n, own) = count("owner");
    assert!(t.contains(&format!("note        \"nPoints:{}  nCells:{}  nFaces:{}  nInternalFaces:{}\"", pm.points.len(), pm.cells.len(), pm.faces.len(), pm.internal())) && n == pm.faces.len() && own[0] == "0");
    let (_, n, _) = count("neighbour");
    assert_eq!(n, pm.internal());
    let b = c.file("constant/polyMesh/boundary").unwrap();
    assert!(b.contains("class       polyBoundaryMesh;"));
    let lid = pm.patches.iter().find(|p| p.name == "b2_Lid").unwrap();
    assert!(b.contains(&format!("    b2_Lid\n    {{\n        type            wall;\n        inGroups        1(wall);\n        nFaces          {};\n        startFace       {};\n    }}", lid.n, lid.start)), "{b}");
    assert!(b.contains("    frontAndBack\n    {\n        type            empty;\n        inGroups        1(empty);"));
}

#[test]
fn the_dictionaries_say_each_condition() {
    let m = examples::cylinder();
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let names: Vec<&str> = c.files.iter().map(|f| f.0.as_str()).collect();
    for f in ["system/controlDict", "system/controlDict.forces", "system/fvSchemes", "system/fvSolution", "constant/transportProperties", "constant/physicalProperties", "constant/turbulenceProperties", "constant/momentumTransport", "0/U", "0/p"] {
        assert!(names.contains(&f), "{f}");
    }
    let has = |file: &str, lines: &[&str]| {
        let t = c.file(file).unwrap();
        for l in lines {
            assert!(t.lines().any(|x| x.trim_end() == *l), "{file} lacks {l}:\n{t}");
        }
    };
    has("constant/transportProperties", &["transportModel  Newtonian;", &format!("nu              [0 2 -1 0 0 0 0] {:?};", m.fluid.mu / m.fluid.rho)]);
    has("constant/turbulenceProperties", &["simulationType  laminar;"]);
    has("system/controlDict", &["application     simpleFoam;", "endTime         20000;", "writeInterval   250;", "writeFormat     ascii;", "deltaT          1;"]);
    assert!(!c.file("system/controlDict").unwrap().contains("functions"), "the solve does not depend on function objects");
    has("system/controlDict.forces", &["    forces_b6_Cylinder", "        type            forces;", "        patches         (b6_Cylinder);", "        rhoInf          1.0;"]);
    has("system/fvSchemes", &["    default         steadyState;", "    div(phi,U)      bounded Gauss linearUpwind grad(U);"]);
    has("system/fvSolution", &["SIMPLE", "        p               1e-7;", "        U               1e-7;"]);
    assert!(!c.file("system/fvSolution").unwrap().contains("pRefCell"), "an outlet sets the pressure's level");
    // Walls hold no slip; the outlet a fixed pressure (kinematic) and free velocity; the inlet
    // Datum Flow's parabola, as the mean over each face.
    let u = c.file("0/U").unwrap();
    let block = |t: &str, name: &str| -> String { let a = t.find(&format!("    {name}\n    {{")).unwrap_or_else(|| panic!("{name}")); t[a..].split("\n    }\n").next().unwrap().to_string() };
    assert!(block(u, "b6_Cylinder").contains("type            noSlip;") && block(u, "b5_Channel_walls").contains("noSlip"));
    assert!(block(u, "b4_Outlet").contains("zeroGradient") && block(u, "frontAndBack").contains("empty"));
    let inlet = block(u, "b3_Inlet");
    let pm = &c.poly;
    let p_in = pm.patches.iter().find(|p| p.name == "b3_Inlet").unwrap();
    let vals: Vec<[f64; 3]> = inlet.lines().filter(|l| l.starts_with('(') && l.ends_with(')')).map(|l| { let v: Vec<f64> = l.trim_matches(['(', ')']).split(' ').map(|x| x.parse().unwrap()).collect(); [v[0], v[1], v[2]] }).collect();
    assert!(inlet.contains(&format!("nonuniform List<vector>\n{}\n(", p_in.n)) && vals.len() == p_in.n);
    let mut flow = 0.0;
    for (k, v) in vals.iter().enumerate() {
        let f = pm.faces[p_in.start + k].clone();
        let (y0, y1) = (pm.points[f[0]][1], pm.points[f[1]][1]);
        // The exact mean of the parabola over the face.
        let prim = |y: f64| 1.5 * 0.2 * 4.0 * (0.41 * y * y / 2.0 - y * y * y / 3.0) / (0.41 * 0.41);
        let mean = (prim(y1) - prim(y0)) / (y1 - y0);
        assert!((v[0] - mean).abs() < 1e-12 && v[1] == 0.0 && v[2] == 0.0, "{v:?} {mean}");
        flow += v[0] * (y1 - y0).abs();
    }
    assert!((flow - 0.2 * 0.41).abs() < 1e-12, "the inflow is Datum Flow's: {flow}");
    let p = c.file("0/p").unwrap();
    assert!(block(p, "b4_Outlet").contains("type            fixedValue;\n        value           uniform 0.0;") && block(p, "b6_Cylinder").contains("zeroGradient") && block(p, "b3_Inlet").contains("zeroGradient"));
    // A moving lid in a closed box: its speed face by face; the pressure held in the first cell.
    let m = examples::cavity(100.0);
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let lid = block(c.file("0/U").unwrap(), "b2_Lid");
    // Datum Flow holds the lid's end nodes at rest (the walls meet it there): the quadratic along
    // the end edges gives the four faces there other means.
    let speeds: Vec<&str> = lid.lines().filter(|l| l.starts_with('(') && l.ends_with(')')).collect();
    assert!(lid.contains("fixedValue") && speeds.len() == c.poly.patches[0].n && speeds.iter().filter(|l| { let v: Vec<f64> = l.trim_matches(['(', ')']).split(' ').map(|x| x.parse().unwrap()).collect(); (v[0] - 1.0).abs() < 1e-12 && v[1] == 0.0 }).count() == speeds.len() - 4, "{lid}");
    assert!(block(c.file("0/U").unwrap(), "b3_Walls").contains("noSlip"));
    let t = c.file("system/fvSolution").unwrap();
    assert!(t.contains("    pRefCell        0;\n    pRefValue       0;"));
    assert!(c.file("constant/transportProperties").unwrap().contains(&format!("{:?};", m.fluid.mu / m.fluid.rho)));
    // Symmetry, a second outlet at a pressure, settings carried over.
    let mut m = examples::channel();
    m.boundaries[2].edges = vec![EdgeRef { shape: 1, edge: 0 }];
    m.boundaries.push(Boundary { id: 9, name: "Middle (symmetry)".into(), edges: vec![EdgeRef { shape: 1, edge: 2 }], kind: BcKind::Symmetry, heat: HeatBc::Insulated });
    m.boundaries[1].kind = BcKind::Outlet { pressure: 12.5 };
    m.solver.openfoam = OpenFoamSettings { iterations: 345, residual: 1e-5, limit: 60.0 };
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    assert!(block(c.file("0/U").unwrap(), "b9_Middle__symmetry").contains("type            symmetry;") && block(c.file("0/p").unwrap(), "b9_Middle__symmetry").contains("symmetry"));
    assert!(c.file("constant/polyMesh/boundary").unwrap().contains("    b9_Middle__symmetry\n    {\n        type            symmetry;"));
    assert!(block(c.file("0/p").unwrap(), "b3_Outlet").contains(&format!("uniform {:?};", 12.5 / m.fluid.rho)));
    let t = c.file("system/controlDict").unwrap();
    assert!(t.contains("endTime         345;") && t.contains("writeInterval   115;"), "the last iteration allowed is written");
    assert!(c.file("system/fvSolution").unwrap().contains("        p               1e-5;"));
    assert_eq!((case::write_interval(20_000), case::write_interval(100), case::write_interval(1009)), (250, 100, 250));
}

#[test]
fn what_openfoam_cannot_be_given_is_refused_with_the_reason() {
    let base = examples::channel();
    let refused = |m: &Model, word: &str| {
        let e: Vec<_> = case::check(m).into_iter().filter(|i| i.level == "error").collect();
        assert!(e.iter().any(|i| i.text.contains(word) && i.text.contains("OpenFOAM") && !i.fix.is_empty()), "{word}: {e:?}");
        let (mesh, s) = meshed(&base);
        assert!(case::case(m, &mesh, &s).unwrap_err().contains(word));
    };
    assert!(case::check(&base).is_empty());
    let mut m = base.clone(); m.solver.time.on = true; refused(&m, "solved in time");
    let mut m = base.clone(); m.physics.heat = true; refused(&m, "heat is on");
    let mut m = base.clone(); m.physics.axisymmetric = true; refused(&m, "axisymmetric");
    let mut m = base.clone(); m.fluid.viscosity = Viscosity::PowerLaw { k: 0.1, n: 0.5 }; refused(&m, "viscosity");
    let mut m = base.clone(); m.fluid.mu_follows_t = true; refused(&m, "viscosity");
    let mut m = base.clone(); m.shapes.push(Shape { id: 7, name: "Block".into(), hole: false, geom: Geom::rect(0.04, 0.0, 0.05, 0.002), edges: vec![], solid: Some(Solid { material: "steel".into(), k: 50.0, rho: 7800.0, cp: 500.0 }) }); refused(&m, "solid parts");
    let mut m = base.clone(); m.boundaries[0].kind = BcKind::PressureInlet { pressure: 10.0 }; refused(&m, "pressure inlet");
    let mut m = base.clone(); m.boundaries[0].kind = BcKind::Periodic { partner: 3, pressure_drop: 1.0 }; refused(&m, "periodic");
    let mut m = base.clone(); m.three = Some(Three::default()); refused(&m, "3D");
    let mut m = base.clone(); m.solver.supg = true;
    assert!(case::check(&m).iter().all(|i| i.level == "warning"));
}

#[test]
fn printed_lines_give_the_iterations_the_version_and_the_ending() {
    let mut f = read::Follow::default();
    let its: Vec<read::Iteration> = LOG.lines().filter_map(|l| f.line(l)).collect();
    // The larger velocity residual; the first pressure solve of each iteration.
    assert_eq!(its, vec![
        read::Iteration { iter: 1, momentum: 1.0, continuity: 1.0 },
        read::Iteration { iter: 2, momentum: 0.25, continuity: 0.0625 },
        read::Iteration { iter: 3, momentum: 2.5e-8, continuity: 5e-9 },
    ]);
    let r = row(&its[1]);
    assert!(r.kind == "OpenFOAM" && r.iter == 2 && r.momentum == 0.25 && r.continuity == 0.0625);
    assert!(read::converged(LOG) && !read::converged("Time = 5\nEnd\n"));
    assert!(LOG.lines().filter(|l| read::routine(l)).count() > 20 && !read::routine("SIMPLE solution converged in 3 iterations"));
    assert_eq!(read::version("DATUM_VERSION=v2406\nDATUM_SOLVER=simpleFoam\nUsage: simpleFoam"), Some("v2406".into()));
    assert_eq!(read::version("DATUM_VERSION=\nUsing: OpenFOAM- (1912) - visit www.openfoam.com"), Some("v1912".into()));
    assert_eq!(read::version("Using: OpenFOAM-v2312 (2312) - visit www.openfoam.com"), Some("v2312".into()));
    assert_eq!(read::version("|   \\\\  /    A nd           | Version:  12                                    |"), Some("12".into()));
    assert_eq!(read::version("Usage: simpleFoam [OPTIONS]"), None);
    assert_eq!(read::bashrc_version("# export WM_PROJECT_VERSION=old\nexport WM_PROJECT=OpenFOAM\nexport WM_PROJECT_VERSION=v2406\n"), Some("v2406".into()));
    assert_eq!(read::bashrc_version("export WM_PROJECT_VERSION=12\n"), Some("12".into()));
    assert!(read::tail("a\n--> FOAM FATAL ERROR: \n    cannot find file \"0/U\"\nmore\nFOAM exiting\n").starts_with("--> FOAM FATAL ERROR: / cannot find file"));
    assert_eq!(read::tail("one\ntwo\nthree\nfour\n"), "two / three / four");
}

#[test]
fn field_files_give_one_value_per_cell_and_damage_is_refused() {
    let u = read::cells(U, 3, 3, "velocity").unwrap();
    assert_eq!(u, vec![vec![0.5, 0.125, 0.0], vec![-1.5e-3, 2.0, 0.0], vec![0.0; 3]]);
    let p = read::cells(P, 3, 1, "pressure").unwrap();
    assert_eq!(p, vec![vec![0.25], vec![-1.0], vec![1e-3]]);
    assert_eq!(read::cells("internalField   uniform (1 2 0);\n", 2, 3, "velocity").unwrap(), vec![vec![1.0, 2.0, 0.0]; 2]);
    assert!(read::cells(U, 4, 3, "velocity").unwrap_err().contains("3 cells where the case has 4"));
    assert!(read::cells(&U.replace("(-1.5e-03 2 0)", "(nan 2 0)"), 3, 3, "velocity").unwrap_err().contains("diverged"));
    // A cell missing (the sample may be checked out with CRLF line ends on Windows).
    let short = U.replace("\r\n", "\n").replace("(0 0 0)\n)", ")");
    assert_ne!(short, U.replace("\r\n", "\n"));
    assert!(read::cells(&short, 3, 3, "velocity").is_err());
    assert!(read::cells(&short.replace('\n', "\r\n"), 3, 3, "velocity").is_err());
    assert_eq!(read::cells(&U.replace("\r\n", "\n").replace('\n', "\r\n"), 3, 3, "velocity").unwrap(), u);
    assert!(read::cells("dimensions [0 1 -1 0 0 0 0];\n", 3, 3, "velocity").unwrap_err().contains("no internalField"));
    assert!(read::cells("internalField   uniform (1 2);\n", 2, 3, "velocity").is_err());
}

#[test]
fn force_files_of_both_layouts_give_the_last_total() {
    assert_eq!(read::force(FORCE), Some([0.75, -0.125, 0.0]));
    assert_eq!(read::force(FORCES_OLD), Some([0.75, 0.125, 0.0]));
    assert_eq!(read::force("# Time total_x\n"), None);
    assert_eq!(read::force("250 x y z\n"), None);
}

/// The fit at the nodes is exact for quadratic fields, wherever the node is.
#[test]
fn the_fit_at_the_nodes_is_exact_for_quadratic_fields() {
    let m = examples::cylinder();
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let q = |x: [f64; 2]| [1.0 + 2.0 * x[0] - 3.0 * x[1] + 4.0 * x[0] * x[0] - 5.0 * x[0] * x[1] + 6.0 * x[1] * x[1], 0.5 - x[0] * x[1]];
    let cells: Vec<[f64; 2]> = (0..c.poly.cells.len()).map(|k| q(c.poly.centre(k))).collect();
    let p: Vec<f64> = cells.iter().map(|v| v[1]).collect();
    let f = to_nodes(&mesh, &c.poly, &cells, &p, &[], &[]);
    for (k, x) in mesh.nodes.iter().enumerate() {
        let e = q(*x);
        assert!((f.u[k][0] - e[0]).abs() < 1e-8 && (f.u[k][1] - e[1]).abs() < 1e-8 && (f.p[k] - e[1]).abs() < 1e-8, "node {k} at {x:?}: {:?} {} against {e:?}", f.u[k], f.p[k]);
    }
    // Too few points for a plane: their weighted mean.
    assert_eq!(fit([0.0, 0.0], &[([1.0, 0.0], [2.0, 4.0])]), [2.0, 4.0]);
}

/// Datum Flow's own answer, as OpenFOAM would hold it (one value per cell, at its centre), comes
/// back close to Datum Flow's own values: what the fit at the nodes costs.
#[test]
fn an_answer_held_per_cell_gives_datum_flows_own_values_back() {
    for (m, closed) in [(examples::cylinder(), false), (examples::cavity(100.0), true)] {
        let (mesh, s) = meshed(&m);
        let own = flow_solve::solve(&mesh, &s, &m.solver, None, &mut flow_solve::SparseLu::default(), &mut |_| true).unwrap();
        let c = case::case(&m, &mesh, &s).unwrap();
        let loc = flow_post::Locator::new(&mesh);
        let shift = if closed { 3.25 } else { 0.0 };
        let (mut u, mut p) = (vec![], vec![]);
        for k in 0..c.poly.cells.len() {
            let q = flow_post::values::sample(&mesh, &own.state, &loc, c.poly.centre(k));
            u.push([q.u, q.v]);
            p.push(q.pressure + shift);
        }
        let (fu, fp) = fixed_faces(&m, &mesh, &s, &c);
        let f = to_nodes(&mesh, &c.poly, &u, &p, &fu, &fp);
        let (state, _, residual, d) = onto(&mesh, &s, &f);
        let a = flow_post::Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
        let b = flow_post::Values::new(&m, &mesh, &state, &residual, d);
        let scale = m.boundaries.iter().map(|bd| a.force(bd.id)[0].hypot(a.force(bd.id)[1])).fold(0.0, f64::max);
        for bd in &m.boundaries {
            let (fa, fb) = (a.force(bd.id), b.force(bd.id));
            // Drag, and the pressure pushing on the lid, to a few parts in ten thousand.
            // Open: to a few parts in ten thousand. Closed: the lid's singular corners cost a few per cent.
            let tol = if closed { 5e-2 } else { 1e-3 };
            assert!((fa[0] - fb[0]).abs() < tol * scale && (fa[1] - fb[1]).abs() < 10.0 * tol * scale, "{}: {fa:?} {fb:?}", bd.name);
        }
        let (net, inflow) = b.balance();
        assert!(net.abs() < 1e-5 * inflow.abs().max(1e-12) || closed, "{net} {inflow}");
        let pmax = own.state.p.iter().map(|x| x.abs()).fold(0.0, f64::max);
        let mut errs: Vec<f64> = state.p.iter().zip(&own.state.p).map(|(x, y)| (x - y).abs() / pmax).collect();
        errs.sort_by(f64::total_cmp);
        eprintln!("pressure errors over the largest: median {:.2e}, 99% {:.2e}, largest {:.2e}", errs[errs.len() / 2], errs[errs.len() * 99 / 100], errs[errs.len() - 1]);
        assert!(errs[errs.len() * 99 / 100] < 1e-2, "pressure level");
    }
}

/// A stand-in OpenFOAM install: an etc/bashrc that puts its programs on the PATH, a simpleFoam
/// that prints residual lines and leaves an answer (Datum Flow's own, one value per cell), and a
/// postProcess that leaves a force file.
#[cfg(unix)]
fn stand_in(dir: &Path, u: &str, p: &str, slow: bool) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("platforms/linux64/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(dir.join("etc")).unwrap();
    std::fs::write(dir.join("answer_U"), u).unwrap();
    std::fs::write(dir.join("answer_p"), p).unwrap();
    std::fs::write(dir.join("etc/bashrc"), format!("# A stand-in for Datum Flow's tests\nexport WM_PROJECT_VERSION=v9999\nexport PATH={}:$PATH\n", bin.display())).unwrap();
    let run = if slow { "exec sleep 30\n".to_string() } else {
        format!("test -f constant/polyMesh/owner -a -f 0/U -a -f system/fvSolution || exit 4\ngrep -q 'simulationType  laminar' constant/turbulenceProperties || exit 5\nfor i in 1 2 3 4 5 6 7 8 9 10; do echo \"Time = $i\"; echo \"smoothSolver:  Solving for Ux, Initial residual = 0.$i, Final residual = 0.01, No Iterations 2\"; echo \"smoothSolver:  Solving for Uy, Initial residual = 0.0$i, Final residual = 0.01, No Iterations 2\"; echo \"GAMG:  Solving for p, Initial residual = 0.00$i, Final residual = 0.0001, No Iterations 9\"; echo 'ExecutionTime = 0.1 s  ClockTime = 0 s'; sleep 0.05; done\nmkdir -p 250\ncp {0}/answer_U 250/U\ncp {0}/answer_p 250/p\necho 'SIMPLE solution converged in 10 iterations'\necho End\n", dir.display())
    };
    let solver = format!("#!/bin/sh\nif [ \"$1\" = -help ]; then echo 'Usage: simpleFoam [OPTIONS]'; exit 0; fi\n{run}");
    let post = "#!/bin/sh\nfor w in $(grep -o 'forces_[A-Za-z0-9_]*' system/controlDict.forces); do mkdir -p postProcessing/$w/250; printf '# Time total_x total_y total_z\\n250 0.5 0.25 0\\n' > postProcessing/$w/250/force.dat; done\necho End\n";
    for (name, text) in [("simpleFoam", solver.as_str()), ("postProcess", post)] {
        std::fs::write(bin.join(name), text).unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir.join("etc/bashrc")
}

/// An answer per cell in OpenFOAM's text, as the stand-in leaves it.
fn field_text(cells: &[Vec<f64>], vector: bool) -> String {
    let kind = if vector { "vector" } else { "scalar" };
    let mut s = format!("FoamFile\n{{\n    class       vol{}Field;\n}}\ninternalField   nonuniform List<{kind}>\n{}\n(\n", if vector { "Vector" } else { "Scalar" }, cells.len());
    for c in cells {
        if vector { s += &format!("({:e} {:e} 0)\n", c[0], c[1]); } else { s += &format!("{:e}\n", c[0]); }
    }
    s + ")\n;\n"
}

/// The whole run against a stand-in for OpenFOAM, so the finding, the runner, the following of
/// residuals, stopping and reading back are tested where OpenFOAM is not installed.
#[cfg(unix)]
#[test]
fn a_run_follows_the_program_reads_its_answer_and_can_be_stopped() {
    let m = examples::channel();
    let (mesh, s) = meshed(&m);
    let own = flow_solve::solve(&mesh, &s, &m.solver, None, &mut flow_solve::SparseLu::default(), &mut |_| true).unwrap();
    let c = case::case(&m, &mesh, &s).unwrap();
    let loc = flow_post::Locator::new(&mesh);
    let (mut u, mut p) = (vec![], vec![]);
    for k in 0..c.poly.cells.len() {
        let q = flow_post::values::sample(&mesh, &own.state, &loc, c.poly.centre(k));
        u.push(vec![q.u, q.v]);
        p.push(vec![q.pressure / m.fluid.rho]);
    }
    let dir = std::env::temp_dir().join(format!("datum-flow-openfoam-test-{}", std::process::id()));
    let rc = stand_in(&dir.join("install"), &field_text(&u, true), &field_text(&p, false), false);
    // Found by its bashrc, its folder, or one of its programs (whose install's bashrc is then used).
    let of = locate(rc.to_str().unwrap()).unwrap();
    assert_eq!((of.version.as_str(), of.solver.as_str(), of.post.as_str()), ("v9999", "simpleFoam", "postProcess"));
    assert_eq!(of.how, How::Bashrc(rc.clone()));
    assert_eq!(find(dir.join("install").to_str().unwrap()).unwrap(), How::Bashrc(rc.clone()));
    let bin = dir.join("install/platforms/linux64/bin");
    let expect = if std::env::var_os("WM_PROJECT_DIR").is_none() { How::Bashrc(rc.clone()) } else { How::Direct(bin.clone()) };
    assert_eq!(resolve(&bin.join("simpleFoam")), Some(expect.clone()));
    assert_eq!(resolve(&bin), Some(expect));
    let mut seen = vec![];
    let a = solve(&m, &mesh, &s, &of, None, &mut |r| { seen.push(r.iter); true }).unwrap();
    assert_eq!(seen, (1..=10).collect::<Vec<u32>>());
    assert!(a.solved.converged && a.iterations == 10 && a.solved.message.contains("Solved by OpenFOAM v9999"), "{}", a.solved.message);
    assert!(a.solved.history.iter().all(|r| r.kind == "OpenFOAM") && (a.solved.history[9].momentum - 0.10).abs() < 1e-12);
    assert_eq!(a.forces, vec![(4, [0.5, 0.25])]);
    assert!(a.log.contains("SIMPLE solution converged") && a.log.contains("OpenFOAM's own wall forces (postProcess -latestTime -dict system/controlDict.forces)"));
    // The answer read back gives Datum Flow's own drag on the plates and pressure drop, to the fit's accuracy.
    let v = flow_post::Values::new(&m, &mesh, &a.solved.state, &a.solved.residual, a.solved.dofs);
    let w = flow_post::Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
    assert!((v.force(4)[0] - w.force(4)[0]).abs() < 1e-3 * w.force(4)[0].abs(), "{:?} {:?}", v.force(4), w.force(4));
    assert!((v.mean_pressure(2) - w.mean_pressure(2)).abs() < 1e-3 * w.mean_pressure(2).abs());
    // Kept in a chosen folder, with the case beside the answer and the log.
    let keep = dir.join("case");
    solve(&m, &mesh, &s, &of, Some(&keep), &mut |_| true).unwrap();
    assert!(["constant/polyMesh/owner", "system/controlDict", "0/U", "250/U", "250/p", "log.simpleFoam", "postProcessing/forces_b4_Plates/250/force.dat"].iter().all(|f| keep.join(f).is_file()));
    // Stopped after three iterations: no answer was written yet (the earlier one was cleared), and that is said.
    let e = solve(&m, &mesh, &s, &of, Some(&keep), &mut |r| r.iter < 3).unwrap_err();
    assert!(e.contains("OpenFOAM v9999 wrote no answer (it was stopped)") && !keep.join("250").exists(), "{e}");
    // Past its time limit.
    let mut slow = m.clone();
    slow.solver.openfoam.limit = 1.0;
    let rc2 = stand_in(&dir.join("slow"), "", "", true);
    let of2 = locate(rc2.to_str().unwrap()).unwrap();
    let t = Instant::now();
    let e = solve(&slow, &mesh, &s, &of2, None, &mut |_| true).unwrap_err();
    assert!(e.contains("time limit of 1 s") && t.elapsed().as_secs_f64() < 10.0, "{e}");
    // Not found: said plainly, with where to get it.
    assert!(find("/no/such/openfoam/etc/bashrc").unwrap_err().contains("File › Options › OpenFOAM"));
    assert!(NOT_FOUND.contains("openfoam.com") && NOT_FOUND.contains("WSL"));
    // A bashrc that does not set up OpenFOAM is refused, saying what happened.
    std::fs::write(dir.join("empty_path_bashrc"), "export PATH=/nonexistent\n").unwrap();
    assert!(locate(dir.join("empty_path_bashrc").to_str().unwrap()).unwrap_err().contains("could not be started"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// With OpenFOAM installed (Options, DATUM_OPENFOAM, the PATH or the usual folders), the real
/// program on the channel: plane Poiseuille flow, whose pressure drop is 12 μ U L / H². Skipped,
/// saying so, where OpenFOAM is not installed.
#[test]
fn openfoam_itself_solves_the_channel_where_it_is_installed() {
    let Ok(of) = locate("") else {
        eprintln!("SKIPPED: OpenFOAM is not installed here (set DATUM_OPENFOAM to its etc/bashrc, or put simpleFoam on the PATH, to run this test).");
        return;
    };
    let m = examples::channel();
    let (mesh, s) = meshed(&m);
    let a = solve(&m, &mesh, &s, &of, None, &mut |_| true).unwrap();
    assert!(a.solved.converged, "{}", a.solved.message);
    let v = flow_post::Values::new(&m, &mesh, &a.solved.state, &a.solved.residual, a.solved.dofs);
    let dp = v.mean_pressure(2) - v.mean_pressure(3);
    let exact = 12.0 * m.fluid.mu * 0.05 * 0.1 / (0.01 * 0.01);
    eprintln!("OpenFOAM {}: channel pressure drop {dp} against {exact} ({} iterations)", of.version, a.iterations);
    assert!((dp - exact).abs() < 0.05 * exact);
    let (net, inflow) = v.balance();
    eprintln!("net flow over the flow in {}", net / inflow);
    assert!(net.abs() < 0.05 * inflow.abs());
}
