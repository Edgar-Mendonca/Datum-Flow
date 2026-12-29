use super::*;
use std::time::Instant;
use flow_core::examples;
use flow_core::model::*;

const HISTORY: &str = include_str!("../../tests/data/history.csv");
const RESTART: &str = include_str!("../../tests/data/restart.csv");
const SCREEN: &str = include_str!("../../tests/data/screen.txt");

/// An element of a `.su2` file: its kind and its points.
type Elem = (u32, Vec<usize>);

/// A `.su2` file read back: elements, points, and each marker's line elements.
struct Su2Mesh {
    dim: usize,
    elems: Vec<Elem>,
    points: Vec<[f64; 2]>,
    markers: Vec<(String, Vec<Elem>)>,
}

fn parse_su2(text: &str) -> Su2Mesh {
    let mut lines = text.lines().filter(|l| !l.starts_with('%') && !l.trim().is_empty());
    let mut next = || lines.next().expect("more lines").trim().to_string();
    let val = |l: &str, key: &str| -> String { l.strip_prefix(key).unwrap_or_else(|| panic!("{key} expected, got {l}")).trim().to_string() };
    let dim: usize = val(&next(), "NDIME=").parse().unwrap();
    let ne: usize = val(&next(), "NELEM=").parse().unwrap();
    let elem = |l: String| -> Elem { let v: Vec<usize> = l.split_whitespace().map(|x| x.parse().unwrap()).collect(); (v[0] as u32, v[1..].to_vec()) };
    let mut elems = vec![];
    for _ in 0..ne {
        let (k, mut v) = elem(next());
        v.pop(); // the element's own number
        elems.push((k, v));
    }
    let np: usize = val(&next(), "NPOIN=").parse().unwrap();
    let mut points = vec![];
    for i in 0..np {
        let v: Vec<f64> = next().split_whitespace().map(|x| x.parse().unwrap()).collect();
        assert_eq!(v[2] as usize, i);
        points.push([v[0], v[1]]);
    }
    let nm: usize = val(&next(), "NMARK=").parse().unwrap();
    let mut markers = vec![];
    for _ in 0..nm {
        let name = val(&next(), "MARKER_TAG=");
        let n: usize = val(&next(), "MARKER_ELEMS=").parse().unwrap();
        markers.push((name, (0..n).map(|_| elem(next())).collect()));
    }
    Su2Mesh { dim, elems, points, markers }
}

fn meshed(m: &Model) -> (flow_mesh::Mesh, Setup) {
    let mesh = flow_mesh::mesh(m).unwrap();
    let s = Setup::from_model(m, &mesh).unwrap();
    (mesh, s)
}

fn area(p: &[[f64; 2]], t: &[usize]) -> f64 {
    let (a, b, c) = (p[t[0]], p[t[1]], p[t[2]]);
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]))
}

#[test]
fn the_mesh_file_has_four_triangles_per_element_and_two_lines_per_boundary_edge() {
    let m = examples::cylinder();
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let r = parse_su2(c.file("mesh.su2").unwrap());
    assert_eq!(r.dim, 2);
    assert_eq!(r.elems.len(), 4 * mesh.tris.len());
    assert!(r.elems.iter().all(|e| e.0 == 5 && e.1.len() == 3));
    // The points are the nodes, exactly, in order.
    assert_eq!(r.points, mesh.nodes);
    // Every straight triangle turns anticlockwise, and together they cover the region.
    let total: f64 = r.elems.iter().map(|e| area(&r.points, &e.1)).sum();
    assert!(r.elems.iter().all(|e| area(&r.points, &e.1) > 0.0));
    // (Straight sides through the midside nodes: within the curved elements' area to a few millionths.)
    assert!((total - mesh.area()).abs() < 1e-5 * mesh.area(), "{total} vs {}", mesh.area());
    // One marker per boundary, named by id, with two lines for each of its edges.
    assert_eq!(r.markers.len(), 4);
    for b in &m.boundaries {
        let name = case::marker_name(b);
        let (_, lines) = r.markers.iter().find(|k| k.0 == name).unwrap_or_else(|| panic!("no marker {name}"));
        let edges = mesh.edges.iter().filter(|e| e.boundary == b.id).count();
        assert!(edges > 0 && lines.len() == 2 * edges && lines.iter().all(|l| l.0 == 3 && l.1.len() == 2));
    }
    assert_eq!(c.marker(6), Some("b6_Cylinder"));
    assert_eq!(c.marker(5), Some("b5_Channel_walls"));
    // Inlet speeds node by node: Datum Flow's own parabola, zero where the inlet meets the walls.
    let inlet = c.file("inlet.dat").unwrap();
    let n_in = { let mut v: Vec<u32> = mesh.edges.iter().filter(|e| e.boundary == 3).flat_map(|e| e.n).collect(); v.sort(); v.dedup(); v.len() };
    assert!(inlet.starts_with("NMARK= 1\nMARKER_TAG= b3_Inlet\n") && inlet.contains(&format!("NROW={n_in}\nNCOL=6\n")));
    let rows: Vec<Vec<f64>> = inlet.lines().skip(5).map(|l| l.split('\t').map(|x| x.parse().unwrap()).collect()).collect();
    assert_eq!(rows.len(), n_in);
    for r in &rows {
        let y = r[1];
        let exact = 1.5 * 0.2 * 4.0 * y * (0.41 - y) / (0.41 * 0.41);
        assert!(r[0] == 0.0 && (r[3] - exact).abs() < 1e-12 && r[4] == 1.0 && r[5] == 0.0, "{r:?}");
    }
}

#[test]
fn the_configuration_says_each_condition() {
    let m = examples::cylinder();
    let (mesh, s) = meshed(&m);
    let cfg = case::case(&m, &mesh, &s).unwrap().file("case.cfg").unwrap().to_string();
    for line in [
        "SOLVER= INC_NAVIER_STOKES", "KIND_TURB_MODEL= NONE", "INC_NONDIM= DIMENSIONAL", "INC_ENERGY_EQUATION= NO",
        "INC_DENSITY_INIT= 1.0", "MU_CONSTANT= 0.001", "INC_VELOCITY_INIT= ( 0.2, 0.0, 0.0 )",
        "MARKER_HEATFLUX= ( b5_Channel_walls, 0.0, b6_Cylinder, 0.0 )", "MARKER_MONITORING= ( b5_Channel_walls, b6_Cylinder )",
        "INC_INLET_TYPE= VELOCITY_INLET", "MARKER_INLET= ( b3_Inlet, 293.15, 0.2, 1.0, 0.0, 0.0 )", "SPECIFIED_INLET_PROFILE= YES", "INLET_FILENAME= inlet.dat",
        "INC_OUTLET_TYPE= PRESSURE_OUTLET", "MARKER_OUTLET= ( b4_Outlet, 0.0 )",
        "CFL_NUMBER= 1000.0", "ITER= 20000", "CONV_RESIDUAL_MINVAL= -8.0", "MESH_FILENAME= mesh.su2", "OUTPUT_FILES= ( RESTART_ASCII )",
        "HISTORY_OUTPUT= ( ITER, RMS_RES, REL_RMS_RES, AERO_COEFF, AERO_COEFF_SURF )",
    ] {
        assert!(cfg.lines().any(|l| l == line), "missing {line}:\n{cfg}");
    }
    assert!(!cfg.contains("MARKER_SYM") && !cfg.contains("MARKER_MOVING"));
    // A moving lid, a closed box: no inlet or outlet, the lid's speed as a moving wall.
    let m = examples::cavity(100.0);
    let (mesh, s) = meshed(&m);
    let c = case::case(&m, &mesh, &s).unwrap();
    let cfg = c.file("case.cfg").unwrap();
    for line in ["SURFACE_MOVEMENT= ( MOVING_WALL )", "MARKER_MOVING= ( b2_Lid )", "SURFACE_TRANSLATION_RATE= 1.0 0.0 0.0", "MARKER_HEATFLUX= ( b2_Lid, 0.0, b3_Walls, 0.0 )", "MU_CONSTANT= 0.01", "INC_VELOCITY_INIT= ( 1.0, 0.0, 0.0 )"] {
        assert!(cfg.lines().any(|l| l == line), "missing {line}:\n{cfg}");
    }
    assert!(!cfg.contains("MARKER_INLET") && !cfg.contains("MARKER_OUTLET") && c.file("inlet.dat").is_none());
    // Symmetry, a second outlet at a pressure, settings carried over.
    let mut m = examples::channel();
    m.boundaries[2].edges = vec![EdgeRef { shape: 1, edge: 0 }];
    m.boundaries.push(Boundary { id: 9, name: "Middle (symmetry)".into(), edges: vec![EdgeRef { shape: 1, edge: 2 }], kind: BcKind::Symmetry, heat: HeatBc::Insulated });
    m.boundaries[1].kind = BcKind::Outlet { pressure: 12.5 };
    m.solver.su2 = Su2Settings { iterations: 345, orders: 6.0, cfl: 50.0, limit: 60.0 };
    let (mesh, s) = meshed(&m);
    let cfg = case::case(&m, &mesh, &s).unwrap().file("case.cfg").unwrap().to_string();
    for line in ["MARKER_SYM= ( b9_Middle__symmetry )", "MARKER_OUTLET= ( b3_Outlet, 12.5 )", "ITER= 345", "CONV_RESIDUAL_MINVAL= -6.0", "CFL_NUMBER= 50.0", &format!("MU_CONSTANT= {:?}", m.fluid.mu), &format!("INC_DENSITY_INIT= {:?}", m.fluid.rho)] {
        assert!(cfg.lines().any(|l| l == line), "missing {line}:\n{cfg}");
    }
}

#[test]
fn what_su2_cannot_be_given_is_refused_with_the_reason() {
    let base = examples::channel();
    let refused = |m: &Model, word: &str| {
        let e: Vec<_> = case::check(m).into_iter().filter(|i| i.level == "error").collect();
        assert!(e.iter().any(|i| i.text.contains(word) && !i.fix.is_empty()), "{word}: {e:?}");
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
    let mut m = base.clone(); m.boundaries[0].kind = BcKind::PressureInlet { pressure: 10.0 }; refused(&m, "total pressure");
    let mut m = base.clone(); m.boundaries[0].kind = BcKind::Periodic { partner: 3, pressure_drop: 1.0 }; refused(&m, "periodic");
    let mut m = base.clone(); m.three = Some(Three::default()); refused(&m, "3D");
    let mut m = base.clone(); m.solver.supg = true;
    assert!(case::check(&m).iter().all(|i| i.level == "warning"));
}

#[test]
fn the_history_file_gives_iterations_residuals_and_su2s_own_forces() {
    let h = read::history(HISTORY, &["b4_Walls".into(), "b6_Body".into(), "b9_None".into()]).unwrap();
    assert_eq!(h.iterations, 3);
    assert_eq!(h.rows, vec![[0.0, 0.0, 0.0, 0.0], [1.0, -1.0, -1.5, -0.5], [2.0, -8.25, -8.5, -8.125]]);
    assert_eq!(h.ref_force, Some(0.02));
    // Coefficients times the reference force: newtons per metre of depth.
    assert_eq!(h.forces, vec![("b4_Walls".to_string(), [0.5 * 0.02, 0.0]), ("b6_Body".to_string(), [0.5 * 0.02, 0.0625 * 0.02])]);
    // Damaged files are refused, not misread.
    assert!(read::history("\"Inner_Iter\",\"rms[P]\"\n1, x\n", &[]).is_err());
    assert!(read::history("\"Inner_Iter\",\"rms[P]\"\n1, 2, 3\n", &[]).unwrap_err().contains("3 values for 2 columns"));
    assert!(read::history("", &[]).is_err());
}

#[test]
fn the_restart_file_is_read_point_by_point_and_checked_against_the_mesh() {
    let nodes = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    let f = read::restart(RESTART, &nodes, 1e-9).unwrap();
    assert_eq!(f.p, vec![1.0, 2.0, 3.0]);
    assert_eq!(f.u, vec![[0.0, 0.0], [0.5, 0.125], [0.25, -0.5]]);
    assert!(read::restart(RESTART, &nodes[..2], 1e-9).unwrap_err().contains("3 points where the mesh has 2"));
    assert!(read::restart(RESTART, &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.5]], 1e-9).unwrap_err().contains("not at the node's place"));
    assert!(read::restart(&RESTART.replace("\n1, 1.0000", "\n2, 1.0000"), &nodes, 1e-9).unwrap_err().contains("twice"));
    assert!(read::restart(&RESTART.replace("0.25, -0.5", "nan, -0.5"), &nodes, 1e-9).unwrap_err().contains("diverged"));
    assert!(read::restart(&RESTART.replace("\"Velocity_y\"", "\"W\""), &nodes, 1e-9).unwrap_err().contains("Velocity_y"));
}

#[test]
fn printed_lines_give_the_iterations_the_version_and_the_ending() {
    let rows: Vec<(u32, Vec<f64>)> = SCREEN.lines().filter_map(read::screen_line).collect();
    assert_eq!(rows, vec![(0, vec![0.0, 0.0, 0.0]), (1, vec![-1.25, -0.5, -0.75]), (2, vec![-2.5, -1.0, -1.75])]);
    let r = row(3, &rows[2].1);
    assert!((r.continuity - 10f64.powf(-2.5)).abs() < 1e-15 && (r.momentum - 10f64.powf(-1.0)).abs() < 1e-15 && r.kind == "SU2");
    assert!(read::converged(SCREEN) && !read::converged("Maximum number of iterations reached (ITER = 5) before convergence."));
    assert_eq!(read::version("SU2 v8.3.0 \"Harrier\", The Open-Source CFD Code\nUsage: SU2_CFD"), Some("8.3.0".into()));
    assert_eq!(read::version("|   SU2 v7.5.1 \"Blackbird\"   |"), Some("7.5.1".into()));
    assert_eq!(read::version("gmsh 4.13"), None);
    assert!(read::tail("a\nError in \"x\":\n  Could not find the mesh.\nmore\n").starts_with("Error in"));
}

/// Datum Flow's own answer, written as SU2 would write it, comes back as the same answer: the
/// forces, flows and pressure drop worked out from it are those of the answer itself.
#[test]
fn an_answer_read_back_node_for_node_gives_datum_flows_own_values() {
    for (m, closed) in [(examples::cylinder(), false), (examples::cavity(100.0), true)] {
        let mesh = flow_mesh::mesh(&m).unwrap();
        let s = Setup::from_model(&m, &mesh).unwrap();
        let own = flow_solve::solve(&mesh, &s, &m.solver, None, &mut flow_solve::SparseLu::default(), &mut |_| true).unwrap();
        // SU2's pressure at every point (midside nodes: the mean of their corners), shifted by a constant in the closed box.
        let p = flow_post::fields::pressure(&mesh, &own.state);
        let shift = if closed { 3.25 } else { 0.0 };
        let mut text = String::from("\"PointID\",\"x\",\"y\",\"Pressure\",\"Velocity_x\",\"Velocity_y\"\n");
        for (i, n) in mesh.nodes.iter().enumerate() {
            text += &format!("{i}, {:.15e}, {:.15e}, {:.17e}, {:.17e}, {:.17e}\n", n[0], n[1], p[i] + shift, own.state.u[i][0], own.state.u[i][1]);
        }
        let f = read::restart(&text, &mesh.nodes, 1e-12).unwrap();
        let (state, _, residual, d) = onto(&mesh, &s, &f);
        let a = flow_post::Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
        let b = flow_post::Values::new(&m, &mesh, &state, &residual, d);
        for bd in &m.boundaries {
            let (fa, fb) = (a.force(bd.id), b.force(bd.id));
            let scale = fa[0].abs().max(fa[1].abs()).max(1e-12);
            assert!((fa[0] - fb[0]).abs() < 1e-8 * scale && (fa[1] - fb[1]).abs() < 1e-8 * scale, "{}: {fa:?} {fb:?}", bd.name);
            assert!((a.flow_rate(bd.id) - b.flow_rate(bd.id)).abs() < 1e-12);
        }
        assert!(state.p.iter().zip(&own.state.p).all(|(x, y)| (x - y).abs() < 1e-9), "pressure level");
    }
}

/// The whole run against a stand-in for SU2 (a script that prints its lines and leaves answer
/// files), so the runner, the following of residuals, stopping and reading are tested where SU2
/// is not installed.
#[cfg(unix)]
#[test]
fn a_run_follows_the_program_reads_its_answer_and_can_be_stopped() {
    use std::os::unix::fs::PermissionsExt;
    let m = examples::channel();
    let (mesh, s) = meshed(&m);
    let own = flow_solve::solve(&mesh, &s, &m.solver, None, &mut flow_solve::SparseLu::default(), &mut |_| true).unwrap();
    let p = flow_post::fields::pressure(&mesh, &own.state);
    let dir = std::env::temp_dir().join(format!("datum-flow-su2-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::from("\"PointID\",\"x\",\"y\",\"Pressure\",\"Velocity_x\",\"Velocity_y\"\n");
    for (i, n) in mesh.nodes.iter().enumerate() {
        text += &format!("{i}, {:.15e}, {:.15e}, {:.17e}, {:.17e}, {:.17e}\n", n[0], n[1], p[i], own.state.u[i][0], own.state.u[i][1]);
    }
    std::fs::write(dir.join("answer.csv"), text).unwrap();
    std::fs::write(dir.join("hist.csv"), "\"Inner_Iter\",\"RefForce\",\"CFx(b4_Plates)\",\"CFy(b4_Plates)\"\n1, 0.5, 0.25, 0.0\n").unwrap();
    let exe = dir.join("SU2_CFD");
    let script = format!("#!/bin/sh\nif [ \"$1\" = --help ]; then echo 'SU2 v9.9.1 \"Stand-in\"'; exit 0; fi\ngrep -q 'INC_NAVIER_STOKES' \"$1\" || exit 3\ntest -f mesh.su2 -a -f inlet.dat || exit 4\necho '|  Inner_Iter|   relrms[P]|'\nfor i in 0 1 2 3 4 5 6 7 8 9; do echo \"|  $i|  -$i.5|  -$i.25|  -$i.75|\"; sleep 0.05; done\ncp {0}/answer.csv restart_flow.csv\ncp {0}/hist.csv history.csv\necho 'All convergence criteria satisfied.'\n", dir.display());
    std::fs::write(&exe, script).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let su2 = locate(exe.to_str().unwrap()).unwrap();
    assert_eq!(su2.version, "9.9.1");
    let mut seen = vec![];
    let a = solve(&m, &mesh, &s, &su2, None, &mut |r| { seen.push(r.iter); true }).unwrap();
    assert_eq!(seen, (1..=10).collect::<Vec<u32>>());
    assert!(a.solved.converged && a.iterations == 10 && a.solved.message.contains("Solved by SU2 9.9.1"), "{}", a.solved.message);
    assert_eq!(a.forces, vec![(4, [0.125 * m.physics.depth, 0.0])]);
    let v = flow_post::Values::new(&m, &mesh, &a.solved.state, &a.solved.residual, a.solved.dofs);
    let w = flow_post::Values::new(&m, &mesh, &own.state, &own.residual, own.dofs);
    assert!((v.force(4)[0] - w.force(4)[0]).abs() < 1e-9 * w.force(4)[0].abs());
    // Kept in a chosen folder, with the case files beside the answer.
    let keep = dir.join("case");
    solve(&m, &mesh, &s, &su2, Some(&keep), &mut |_| true).unwrap();
    assert!(["mesh.su2", "case.cfg", "inlet.dat", "restart_flow.csv", "history.csv"].iter().all(|f| keep.join(f).is_file()));
    // Stopped after three lines: no answer was written yet, and that is said.
    let e = solve(&m, &mesh, &s, &su2, Some(&keep), &mut |r| r.iter < 3).unwrap_err();
    assert!(e.contains("SU2 wrote no answer (it was stopped)"), "{e}");
    // Past its time limit.
    let mut slow = m.clone();
    slow.solver.su2.limit = 1.0;
    std::fs::write(&exe, "#!/bin/sh\nif [ \"$1\" = --help ]; then echo 'SU2 v9.9.1'; exit 0; fi\nexec sleep 30\n").unwrap();
    let t = Instant::now();
    let e = solve(&slow, &mesh, &s, &su2, None, &mut |_| true).unwrap_err();
    assert!(e.contains("time limit of 1 s") && t.elapsed().as_secs_f64() < 10.0, "{e}");
    // Not found: said plainly, with where to get it.
    assert!(find("/no/such/SU2_CFD").unwrap_err().contains("File › Options › SU2"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// With SU2 installed (DATUM_SU2 or the PATH), the real program on the channel: plane Poiseuille
/// flow, whose pressure drop is 12 μ U L / H². Skipped, saying so, where SU2 is not installed.
#[test]
fn su2_itself_solves_the_channel_where_it_is_installed() {
    let Ok(su2) = locate("") else {
        eprintln!("SKIPPED: SU2 is not installed here (set DATUM_SU2 or put SU2_CFD on the PATH to run this test).");
        return;
    };
    let mut m = examples::channel();
    // SU2's second-order finite volumes need more points across than the example's five elements
    // (22% high there; 2.8% with elements half the size).
    m.mesh.size /= 2.0;
    let (mesh, s) = meshed(&m);
    let a = solve(&m, &mesh, &s, &su2, None, &mut |_| true).unwrap();
    assert!(a.solved.converged, "{}", a.solved.message);
    let v = flow_post::Values::new(&m, &mesh, &a.solved.state, &a.solved.residual, a.solved.dofs);
    let dp = v.mean_pressure(2) - v.mean_pressure(3);
    let exact = 12.0 * m.fluid.mu * 0.05 * 0.1 / (0.01 * 0.01);
    eprintln!("SU2 {}: channel pressure drop {dp} against {exact} ({} iterations)", su2.version, a.iterations);
    assert!((dp - exact).abs() < 0.05 * exact);
    // SU2 conserves mass on its own cells; integrated over Datum Flow's quadratic edges its
    // outflow is 0.14% high on this coarse mesh.
    let (net, inflow) = v.balance();
    eprintln!("net flow over the flow in {}", net / inflow);
    assert!(net.abs() < 3e-3 * inflow);
}
