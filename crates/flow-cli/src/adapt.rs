//! Adaptive refinement: mesh, solve, estimate the error of every element, refine where it is
//! largest, and again, until the monitor watched changes by less than the tolerance between two
//! cycles. The shell, the command line and the UI tests' bridge all go through here.

use crate::Engine;
use flow_core::model::Model;
use serde::Serialize;

/// The share of the estimated error (squared) whose elements are refined each cycle.
pub const SHARE: f64 = 0.5;

#[derive(Clone, Debug, Serialize)]
pub struct Cycle {
    pub elements: usize,
    pub unknowns: usize,
    /// The watched monitor's value.
    pub value: f64,
    /// Its change from the cycle before, relative (NaN for the first).
    pub change: f64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub cycle: usize,
    pub cycles: usize,
    /// The cycle just finished.
    pub done: Option<Cycle>,
    pub iteration: usize,
}

pub struct Outcome {
    pub cycles: Vec<Cycle>,
    /// The model whose mesh settings made the last mesh.
    pub model: Model,
    /// The last cycle's mesh and results.
    pub engine: Engine,
    /// Why it ended, in words.
    pub message: String,
    pub converged: bool,
}

/// Run adaptive refinement on `m` (its `mesh.adapt` settings). `on` hears progress and returns
/// false to stop after the current solve.
pub fn run(m: &Model, on: &mut dyn FnMut(&Progress) -> bool) -> Result<Outcome, String> {
    let a = &m.mesh.adapt;
    let idx = if a.monitor.is_empty() { 0 } else { m.monitors.iter().position(|x| x.name == a.monitor).ok_or_else(|| format!("There is no monitor called {}.", a.monitor))? };
    if m.monitors.is_empty() {
        return Err("Adaptive refinement watches a monitor until it settles: add one first (a drag, a pressure drop, a heat flow).".into());
    }
    if m.solver.time.on {
        return Err("Adaptive refinement works on the steady flow: set Solve › Time back to steady first.".into());
    }
    let name = m.monitors[idx].name.clone();
    let total = a.cycles as usize;
    let mut model = m.clone();
    let mut cycles: Vec<Cycle> = vec![];
    for c in 0..total {
        let t0 = std::time::Instant::now();
        let mut e = Engine::default();
        let view = e.mesh(&model, 1)?;
        if let Some(i) = e.check(&model).into_iter().find(|i| i.level == "error") {
            return Err(i.text);
        }
        let mut stop = false;
        let s = e.solve_now(&model, 1, &mut |p| {
            let go = on(&Progress { cycle: c, cycles: total, done: None, iteration: p.row.iter as usize });
            stop |= !go;
            go
        })?;
        if stop {
            return Ok(Outcome { cycles, model, engine: e, message: "Stopped.".into(), converged: false });
        }
        if !s.converged {
            return Err(format!("The solve of cycle {} did not converge: {}", c + 1, s.message));
        }
        let value = s.monitors.last().and_then(|v| v.get(idx)).copied().unwrap_or(f64::NAN);
        let change = cycles.last().map(|p| ((value - p.value) / value.abs().max(1e-300)).abs()).unwrap_or(f64::NAN);
        let cy = Cycle { elements: view.quality.elements, unknowns: s.stats.unknowns, value, change, seconds: t0.elapsed().as_secs_f64() };
        cycles.push(cy.clone());
        on(&Progress { cycle: c + 1, cycles: total, done: Some(cy), iteration: 0 });
        if change <= a.tol {
            let message = format!("{name} changed by {:.2}% in the last cycle, within the {:.2}% asked for.", change * 100.0, a.tol * 100.0);
            return Ok(Outcome { cycles, model, engine: e, message, converged: true });
        }
        if c + 1 == total {
            let message = format!("{total} cycles run; {name} still changed by {:.2}% in the last.", change * 100.0);
            return Ok(Outcome { cycles, model, engine: e, message, converged: false });
        }
        // Refined meshes about double in elements: stop before the limit.
        if view.quality.elements * 2 > a.max_elements {
            let message = format!("The next mesh would pass {} elements; {name} changed by {:.2}% in the last cycle.", a.max_elements, change * 100.0);
            return Ok(Outcome { cycles, model, engine: e, message, converged: false });
        }
        model.mesh.adapted = e.adapted_sizes(&model, SHARE)?;
    }
    unreachable!("the loop returns on its last cycle")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cylinder_adapts_until_its_drag_settles() {
        let mut m = flow_core::examples::cylinder();
        m.mesh.size *= 3.0;
        for r in &mut m.mesh.refine { r.size *= 3.0; }
        m.mesh.adapt.monitor = "Drag on the cylinder".into();
        m.mesh.adapt.tol = 1e-3;
        let o = run(&m, &mut |_| true).unwrap();
        for c in &o.cycles { println!("ADAPT {} elements drag {:.6} change {:.2e}", c.elements, c.value * 500.0, c.change); }
        assert!(o.converged && o.cycles.len() >= 2, "{}", o.message);
        assert!(o.cycles.windows(2).all(|w| w[1].elements > w[0].elements));
        // The last mesh carries its sizes and is the engine's.
        assert!(!o.model.mesh.adapted.is_empty() && o.engine.has_results());
    }
}
