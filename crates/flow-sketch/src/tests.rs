use super::*;
use flow_core::model::{BcKind, Boundary, EdgeRef, Geom};

fn s(x: &str) -> String { x.to_string() }

/// A 100 × 20 mm channel with its four sides' curve ids (bottom, right, top, left).
fn channel() -> (Session, [String; 4]) {
    let mut ss = Session::new();
    ss.apply(Cmd::Rect { a: [0.0, 0.0], b: [100.0, 20.0] }).unwrap();
    let ids: Vec<String> = ss.sk.curves.iter().map(|c| c.id.clone()).collect();
    (ss, [ids[0].clone(), ids[1].clone(), ids[2].clone(), ids[3].clone()])
}

fn bounds(g: &Geom) -> [f64; 4] { g.bounds() }

#[test]
fn a_rectangle_is_one_region_with_named_sides() {
    let (ss, ids) = channel();
    let out = ss.outline().unwrap();
    assert_eq!(out.len(), 1);
    let b = bounds(&out[0].geom);
    assert!((b[2] - b[0] - 0.1).abs() < 1e-12 && (b[3] - b[1] - 0.02).abs() < 1e-12, "{b:?}");
    let mut names = out[0].edges.clone();
    names.sort();
    let mut want = ids.to_vec();
    want.sort();
    assert_eq!(names, want);
    // Drawn square: horizontal and vertical held; four corners shared, the first on the origin.
    assert_eq!(ss.sk.constraints.len(), 4);
    assert_eq!(ss.sk.points.len(), 4);
    assert_eq!(ss.view(1.0)["dof"], 2);
}

#[test]
fn a_dimension_change_keeps_every_boundary() {
    let (mut ss, ids) = channel();
    let old = ss.outline().unwrap();
    let side = |name: &str| EdgeRef { shape: old[0].id, edge: old[0].edges.iter().position(|e| e == name).unwrap() as u32 };
    let bcs = vec![
        Boundary { id: 1, name: s("Inlet"), edges: vec![side(&ids[3])], kind: BcKind::Inlet { speed: 0.1, profile: Default::default() }, ..Default::default() },
        Boundary { id: 2, name: s("Outlet"), edges: vec![side(&ids[1])], kind: BcKind::Outlet { pressure: 0.0 }, ..Default::default() },
        Boundary { id: 3, name: s("Walls"), edges: vec![side(&ids[0]), side(&ids[2])], ..Default::default() },
    ];
    ss.apply(Cmd::Dimension { kind: s("length"), ids: vec![ids[0].clone()], value: None }).unwrap();
    let dim = ss.sk.constraints.last().unwrap().id.clone();
    ss.apply(Cmd::SetValue { id: dim, value: 250.0 }).unwrap();
    let new = ss.outline().unwrap();
    let b = bounds(&new[0].geom);
    assert!((b[2] - b[0] - 0.25).abs() < 1e-9, "{b:?}");
    let (moved, lost) = follow(&old, &bcs, &new);
    assert!(lost.is_empty());
    for (was, now) in bcs.iter().zip(&moved) {
        assert_eq!(was.edges.len(), now.edges.len(), "{}", was.name);
        for (e0, e1) in was.edges.iter().zip(&now.edges) {
            assert_eq!(old[0].edges[e0.edge as usize], new[0].edges[e1.edge as usize]);
        }
    }
}

#[test]
fn a_boundary_whose_edge_is_deleted_needs_repair() {
    let (mut ss, ids) = channel();
    let old = ss.outline().unwrap();
    let e = old[0].edges.iter().position(|n| *n == ids[1]).unwrap() as u32;
    let bcs = vec![Boundary { id: 1, name: s("Outlet"), edges: vec![EdgeRef { shape: 1, edge: e }], ..Default::default() }];
    // Replace the right side by an arc bulging out: the old curve is gone.
    let (p, q) = ([100.0, 0.0], [100.0, 20.0]);
    ss.apply(Cmd::Delete { ids: vec![ids[1].clone()] }).unwrap();
    ss.apply(Cmd::Arc { a: p, b: q, through: [110.0, 10.0] }).unwrap();
    let new = ss.outline().unwrap();
    assert_eq!(new.len(), 1);
    let (moved, lost) = follow(&old, &bcs, &new);
    assert_eq!(lost, vec![s("Outlet")]);
    assert!(moved[0].edges.is_empty());
}

#[test]
fn a_circle_inside_is_a_hole() {
    let (mut ss, _) = channel();
    ss.apply(Cmd::Circle { c: [30.0, 10.0], r: 4.0 }).unwrap();
    let out = ss.outline().unwrap();
    assert_eq!(out.len(), 2, "{out:?}");
    let hole = out.iter().find(|x| x.hole).unwrap();
    match hole.geom {
        Geom::Circle { c, r } => assert!((c[0] - 0.03).abs() < 1e-12 && (r - 0.004).abs() < 1e-12),
        _ => panic!("{:?}", hole.geom),
    }
    assert_eq!(hole.edges, vec![ss.sk.curves[4].id.clone()]);
}

#[test]
fn an_arc_side_keeps_its_bulge() {
    let mut ss = Session::new();
    ss.apply(Cmd::Line { pts: vec![[0.0, 0.0], [40.0, 0.0]] }).unwrap();
    ss.apply(Cmd::Arc { a: [40.0, 0.0], b: [0.0, 0.0], through: [20.0, 20.0] }).unwrap();
    let out = ss.outline().unwrap();
    assert_eq!(out.len(), 1);
    let area = out[0].geom.area().abs();
    let half = std::f64::consts::PI * 0.02 * 0.02 / 2.0;
    assert!((area - half).abs() < 1e-9 * half.max(1.0), "{area} {half}");
}

#[test]
fn a_conflict_is_refused_and_leaves_the_sketch() {
    let (mut ss, ids) = channel();
    ss.apply(Cmd::Dimension { kind: s("length"), ids: vec![ids[0].clone()], value: None }).unwrap();
    let before = serde_json::to_string(&ss.sk).unwrap();
    let ends = match ss.sk.curves[0].kind { CurveKind::Line { a, b } => vec![ss.sk.points[a].id.clone(), ss.sk.points[b].id.clone()], _ => unreachable!() };
    let e = ss.apply(Cmd::Dimension { kind: s("length"), ids: ends, value: Some(50.0) }).unwrap_err();
    assert!(e.contains("conflicts"), "{e}");
    assert_eq!(serde_json::to_string(&ss.sk).unwrap(), before);
}

#[test]
fn undo_and_redo_step_through_edits() {
    let (mut ss, ids) = channel();
    ss.apply(Cmd::Dimension { kind: s("length"), ids: vec![ids[1].clone()], value: Some(30.0) }).unwrap();
    let h = |ss: &Session| ss.outline().unwrap()[0].geom.bounds()[3];
    assert!((h(&ss) - 0.03).abs() < 1e-9);
    ss.apply(Cmd::Undo).unwrap();
    assert!((h(&ss) - 0.02).abs() < 1e-9);
    ss.apply(Cmd::Redo).unwrap();
    assert!((h(&ss) - 0.03).abs() < 1e-9);
    ss.apply(Cmd::Undo).unwrap();
    ss.apply(Cmd::Undo).unwrap();
    assert!(ss.sk.curves.is_empty());
    assert!(ss.apply(Cmd::Undo).is_err());
}

#[test]
fn a_dragged_corner_stays_within_its_constraints() {
    let (mut ss, ids) = channel();
    ss.apply(Cmd::Dimension { kind: s("length"), ids: vec![ids[0].clone()], value: None }).unwrap();
    let corner = match ss.sk.curves[2].kind { CurveKind::Line { a, .. } => ss.sk.points[a].id.clone(), _ => unreachable!() };
    ss.apply(Cmd::Drag { id: corner, to: [140.0, 35.0] }).unwrap();
    let b = ss.outline().unwrap()[0].geom.bounds();
    // The width is held at 100 mm; the height follows the drag.
    assert!((b[2] - b[0] - 0.1).abs() < 1e-9, "{b:?}");
    assert!(b[3] > 0.021, "{b:?}");
}

#[test]
fn shapes_drawn_again_keep_their_outline_and_names() {
    let shapes = flow_core::examples::cylinder().shapes;
    let (ss, renamed) = Session::seed(&shapes).unwrap();
    let out = ss.outline().unwrap();
    let area = |v: &[Shape]| v.iter().map(|s| s.geom.area().abs() * if s.hole { -1.0 } else { 1.0 }).sum::<f64>();
    assert!((area(&out) - area(&shapes)).abs() < 1e-9 * area(&shapes).abs(), "{} {}", area(&out), area(&shapes));
    // Every renamed edge appears in the new outline.
    for e in renamed.iter().flat_map(|s| &s.edges) {
        assert!(out.iter().any(|s| s.edges.contains(e)), "{e}");
    }
}

#[test]
fn the_view_lists_what_the_window_draws() {
    let (mut ss, ids) = channel();
    ss.apply(Cmd::Dimension { kind: s("length"), ids: vec![ids[0].clone()], value: None }).unwrap();
    let v = ss.view(0.5);
    assert_eq!(v["curves"].as_array().unwrap().len(), 4);
    assert_eq!(v["regions"], 1);
    let dim = v["constraints"].as_array().unwrap().iter().find(|c| c["kind"] == "length").unwrap();
    assert_eq!(dim["label"], "100");
    assert!(dim["lines"].as_array().is_some_and(|l| !l.is_empty()));
    assert_eq!(v["status"], "solved");
}

#[test]
fn the_sketch_round_trips_through_the_file() {
    let (mut ss, ids) = channel();
    ss.apply(Cmd::Dimension { kind: s("length"), ids: vec![ids[0].clone()], value: None }).unwrap();
    let back = Session::from_value(&ss.to_value()).unwrap();
    assert_eq!(serde_json::to_string(&back.sk).unwrap(), serde_json::to_string(&ss.sk).unwrap());
    assert_eq!(back.outline().unwrap(), ss.outline().unwrap());
}

#[test]
fn a_finished_sketch_opens_again_with_its_dimensions_and_boundaries() {
    use flow_core::doc::Doc;
    let mut d = Doc::new(flow_core::examples::channel());
    let walls_before: Vec<usize> = d.m.boundaries.iter().map(|b| b.edges.len()).collect();
    let mut sm = SketchMode::open(&d.m).unwrap();
    assert!(!sm.session.can_undo());
    let first = sm.session.sk.curves[0].id.clone();
    sm.session.apply(Cmd::Dimension { kind: s("length"), ids: vec![first], value: None }).unwrap();
    let dim = sm.session.sk.constraints.last().unwrap().id.clone();
    let was = d.m.shapes[0].geom.bounds();
    sm.session.apply(Cmd::SetValue { id: dim.clone(), value: (was[2] - was[0]) * 2000.0 }).unwrap();
    let (op, lost) = sm.finish(&d.m).unwrap();
    assert!(lost.is_empty());
    d.apply(op).unwrap();
    let now = d.m.shapes[0].geom.bounds();
    assert!(((now[2] - now[0]) - 2.0 * (was[2] - was[0])).abs() < 1e-9, "{was:?} {now:?}");
    assert_eq!(d.m.boundaries.iter().map(|b| b.edges.len()).collect::<Vec<_>>(), walls_before);
    for sh in &d.m.shapes {
        for e in 0..sh.edges.len() {
            assert!(d.m.boundary_of(EdgeRef { shape: sh.id, edge: e as u32 }).is_some(), "{} edge {e}", sh.name);
        }
    }
    assert!(d.m.shapes.iter().all(|sh| d.m.boundary(sh.id).is_none()), "shape and boundary ids share one counter");
    // The sides keep the names they had.
    assert_eq!(d.m.shapes[0].edges, flow_core::examples::channel().shapes[0].edges);
    // Opened again: the same sketch, its dimension still there.
    let again = SketchMode::open(&d.m).unwrap();
    assert!(again.session.sk.constraints.iter().any(|c| c.id == dim));
    // One undo gives the channel back.
    d.undo();
    assert_eq!(d.m.shapes[0].geom.bounds(), was);
    assert!(d.m.sketch.is_none());
}

#[test]
fn parameters_drive_sketch_dimensions_and_keep_the_boundaries() {
    use flow_core::doc::Doc;
    use flow_core::params::{Param, Use};
    let mut d = Doc::new(flow_core::examples::channel());
    let mut sm = SketchMode::open(&d.m).unwrap();
    sm.session.apply(Cmd::Dimension { kind: s("length"), ids: vec![s("Bottom")], value: None }).unwrap();
    let dim = sm.session.sk.constraints.last().unwrap().id.clone();
    d.apply(sm.finish(&d.m).unwrap().0).unwrap();
    let t = dim_targets(&d.m);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].id, format!("dim:{dim}"));
    assert!((t[0].value - 0.1).abs() < 1e-12 && t[0].kind == "len" && t[0].label.contains("Bottom"), "{t:?}");
    d.apply(flow_core::Op::SetParams { params: vec![Param { name: s("L"), value: 0.3, kind: s("len"), note: String::new() }], uses: vec![Use { target: t[0].id.clone(), expr: s("L")}] }).unwrap();
    let m = with_params(&d.m).unwrap();
    let b = m.shapes[0].geom.bounds();
    assert!((b[2] - b[0] - 0.3).abs() < 1e-9, "{b:?}");
    let names = |m: &flow_core::model::Model| m.boundaries.iter().map(|b| b.edges.iter().map(|e| m.shapes.iter().find(|s| s.id == e.shape).unwrap().edges[e.edge as usize].clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(names(&m), names(&d.m));
    // Through a sweep's value too.
    let m2 = with_params(&flow_core::params::with_value(&d.m, "L", 0.15).unwrap()).unwrap();
    assert!((m2.shapes[0].geom.bounds()[2] - 0.15).abs() < 1e-9);
    assert!(with_params(&flow_core::params::with_value(&d.m, "L", -1.0).unwrap()).is_err());
}
