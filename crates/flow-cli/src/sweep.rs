//! Sweeps: one model solved at each value of one parameter, the monitors' final values
//! collected in a table. Also `edit`, which applies an edit with sketch dimensions driven by
//! parameters worked out in the same undo step. The shell, the command line and the UI tests'
//! bridge all go through here.

use crate::Engine;
use flow_core::doc::{Doc, Op};
use flow_core::model::Model;
use flow_core::params::{self, Target};
use serde::Serialize;

/// Apply an edit; when parameters drive sketch dimensions, the sketch is solved for them and
/// the new region is part of the same edit (one undo step).
pub fn edit(doc: &mut Doc, op: Op) -> Result<(), String> {
    let dims = |m: &Model| m.uses.iter().any(|u| u.target.starts_with("dim:"));
    if !matches!(op, Op::SetParams { .. } | Op::SetSketch { .. }) {
        return doc.apply(op);
    }
    let mut trial = Doc::new(doc.m.clone());
    trial.apply(op.clone())?;
    if !dims(&trial.m) {
        return doc.apply(op);
    }
    let m = flow_sketch::with_params(&trial.m)?;
    doc.apply(Op::Replace { model: Box::new(m) })
}

/// Every value parameters can drive: the model's and the sketch's dimensions.
pub fn targets(m: &Model) -> Vec<Target> {
    let mut v = params::targets(m);
    v.extend(flow_sketch::dim_targets(m));
    v
}

/// One point of a sweep.
#[derive(Clone, Debug, Serialize)]
pub struct Row {
    /// The parameter's value (SI).
    pub value: f64,
    pub converged: bool,
    pub iterations: usize,
    pub seconds: f64,
    /// How the point ended, in words (why it was skipped, if it was).
    pub message: String,
    /// Each monitor's final value; NaN where the point did not solve.
    pub monitors: Vec<f64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Table {
    pub param: String,
    /// The parameter's kind of unit.
    pub kind: String,
    pub monitor_names: Vec<String>,
    pub monitor_kinds: Vec<&'static str>,
    pub rows: Vec<Row>,
    /// Stopped before the last value.
    pub stopped: bool,
}

/// Progress after each point (and before the first): `done` of `total`.
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub value: f64,
    /// The point just finished.
    pub row: Option<Row>,
    /// The iteration under way at the current point.
    pub iteration: usize,
}

/// Run the model's sweep. `on` hears progress and returns false to stop.
pub fn run(m: &Model, on: &mut dyn FnMut(&Progress) -> bool) -> Result<Table, String> {
    let sw = &m.sweep;
    let p = m.params.iter().find(|p| p.name == sw.param).ok_or("Choose the parameter to sweep, and its values.")?;
    if sw.values.is_empty() {
        return Err(format!("Give the values of {} to run.", p.name));
    }
    if m.monitors.is_empty() {
        return Err("A sweep collects the monitors' values: add at least one monitor (Solve › Monitors) first.".into());
    }
    let mut out = Table {
        param: p.name.clone(),
        kind: p.kind.clone(),
        monitor_names: m.monitors.iter().map(|x| x.name.clone()).collect(),
        monitor_kinds: vec![],
        rows: vec![],
        stopped: false,
    };
    let total = sw.values.len();
    for (i, &x) in sw.values.iter().enumerate() {
        if !on(&Progress { done: i, total, value: x, row: None, iteration: 0 }) {
            out.stopped = true;
            break;
        }
        let nan = vec![f64::NAN; m.monitors.len()];
        let mut row = Row { value: x, converged: false, iterations: 0, seconds: 0.0, message: String::new(), monitors: nan.clone() };
        let model = params::with_value(m, &sw.param, x).and_then(|m2| flow_sketch::with_params(&m2));
        let mut stop = false;
        match model {
            Err(e) => row.message = format!("Skipped: {e}"),
            Ok(model) => {
                let mut e = Engine::default();
                match e.mesh(&model, 1) {
                    Err(err) => row.message = format!("Skipped: the mesh failed: {err}"),
                    Ok(_) => {
                        if let Some(issue) = e.check(&model).into_iter().find(|i| i.level == "error") {
                            row.message = format!("Skipped: {}", issue.text);
                        } else {
                            let r = e.solve_now(&model, 1, &mut |pr| {
                                let go = on(&Progress { done: i, total, value: x, row: None, iteration: pr.row.iter as usize });
                                stop |= !go;
                                go
                            });
                            match r {
                                Err(err) => row.message = err,
                                Ok(s) => {
                                    row.converged = s.converged;
                                    row.iterations = s.history.len();
                                    row.seconds = s.stats.seconds;
                                    row.message = s.message.clone();
                                    if out.monitor_kinds.is_empty() {
                                        out.monitor_kinds = s.monitor_kinds.clone();
                                    }
                                    // `monitors` holds every iteration's values; the last iteration's are the answer.
                                    if let (true, Some(last)) = (s.converged, s.monitors.last()) {
                                        row.monitors = last.clone();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        out.rows.push(row.clone());
        if stop {
            out.stopped = true;
            break;
        }
        on(&Progress { done: i + 1, total, value: x, row: Some(row), iteration: 0 });
    }
    if out.monitor_kinds.is_empty() {
        out.monitor_kinds = m.monitors.iter().map(|_| "ratio").collect();
    }
    Ok(out)
}

/// The table as CSV (SI units), one row per value.
pub fn csv(r: &Table) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut s = std::iter::once(q(&r.param)).chain(r.monitor_names.iter().map(|n| q(n))).chain(["converged".into(), "iterations".into()]).collect::<Vec<_>>().join(",") + "\n";
    for row in &r.rows {
        let mut cells = vec![format!("{}", row.value)];
        cells.extend(row.monitors.iter().map(|v| if v.is_finite() { format!("{v}") } else { String::new() }));
        cells.push(row.converged.to_string());
        cells.push(row.iterations.to_string());
        s += &(cells.join(",") + "\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::params::{Param, Sweep, Use};

    /// The channel with its inlet speed as a parameter.
    pub fn channel_sweep(speeds: &[f64]) -> Model {
        let mut m = flow_core::examples::channel();
        m.params = vec![Param { name: "U".into(), value: 0.05, kind: "speed".into(), note: "Mean inlet speed".into() }];
        m.uses = vec![Use { target: "bc:2.speed".into(), expr: "U".into() }];
        m.sweep = Sweep { param: "U".into(), values: speeds.to_vec() };
        m
    }

    #[test]
    fn a_sweep_solves_each_value_and_collects_the_monitors() {
        let m = channel_sweep(&[0.01, 0.03]);
        let mut seen = 0;
        let r = run(&m, &mut |p| {
            if p.row.is_some() {
                seen += 1;
            }
            true
        })
        .unwrap();
        assert_eq!((r.rows.len(), seen, r.stopped), (2, 2, false));
        assert_eq!(r.monitor_names[0], "Pressure drop");
        for row in &r.rows {
            let exact = 12.0 * m.fluid.mu * row.value * 0.1 / (0.01 * 0.01);
            assert!(row.converged && ((row.monitors[0] - exact) / exact).abs() < 1e-8, "{row:?} {exact}");
        }
        let c = csv(&r);
        assert!(c.starts_with("\"U\",\"Pressure drop\",\"Flow rate out\",converged,iterations\n0.01,"), "{c}");
    }

    #[test]
    fn a_sweep_can_be_stopped_and_explains_what_it_needs() {
        let m = channel_sweep(&[0.01, 0.02, 0.03]);
        let r = run(&m, &mut |p| p.done < 1).unwrap();
        assert!(r.stopped && r.rows.len() == 1);
        let mut none = m.clone();
        none.monitors.clear();
        assert!(run(&none, &mut |_| true).unwrap_err().contains("monitor"));
        let mut bad = m.clone();
        bad.sweep.values = vec![-0.01];
        let r = run(&bad, &mut |_| true).unwrap();
        assert!(!r.rows[0].converged && r.rows[0].message.starts_with("Skipped"), "{:?}", r.rows[0]);
    }

    #[test]
    fn edits_drive_sketch_dimensions_in_one_undo_step() {
        let mut d = Doc::new(flow_core::examples::channel());
        let mut sm = flow_sketch::SketchMode::open(&d.m).unwrap();
        sm.session.apply(flow_sketch::Cmd::Dimension { kind: "length".into(), ids: vec!["Bottom".into()], value: None }).unwrap();
        let op = sm.finish(&d.m).unwrap().0;
        edit(&mut d, op).unwrap();
        let t = targets(&d.m).into_iter().find(|t| t.id.starts_with("dim:")).unwrap();
        edit(&mut d, Op::SetParams { params: vec![Param { name: "L".into(), value: 0.25, kind: "len".into(), note: String::new() }], uses: vec![Use { target: t.id, expr: "L".into() }] }).unwrap();
        assert!((d.m.shapes[0].geom.bounds()[2] - 0.25).abs() < 1e-9);
        d.undo();
        assert!((d.m.shapes[0].geom.bounds()[2] - 0.1).abs() < 1e-9 && d.m.params.is_empty());
    }
}
