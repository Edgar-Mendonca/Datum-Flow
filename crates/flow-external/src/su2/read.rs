//! Reading what SU2 writes: its answer at every point (the ASCII restart file, CSV), its history
//! (CSV: residuals and its own surface forces), the lines it prints while it runs, and its version.

/// Columns of a CSV file by name (quotes and spaces taken off), with every row's numbers.
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub names: Vec<String>,
    pub rows: Vec<Vec<f64>>,
}

impl Table {
    /// Read SU2's CSV: a header of quoted names, then rows of numbers.
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let head = lines.next().ok_or("The file is empty.")?;
        let names: Vec<String> = head.split(',').map(|n| n.trim().trim_matches('"').trim().to_string()).collect();
        let mut rows = vec![];
        for (i, l) in lines.enumerate() {
            let row: Result<Vec<f64>, _> = l.split(',').map(|x| x.trim().parse::<f64>()).collect();
            let row = row.map_err(|_| format!("Line {} of the file is not a row of numbers.", i + 2))?;
            if row.len() != names.len() {
                return Err(format!("Line {} of the file has {} values for {} columns.", i + 2, row.len(), names.len()));
            }
            rows.push(row);
        }
        Ok(Table { names, rows })
    }
    pub fn col(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
    /// A column's values, every row.
    pub fn column(&self, name: &str) -> Option<Vec<f64>> {
        let c = self.col(name)?;
        Some(self.rows.iter().map(|r| r[c]).collect())
    }
    pub fn last(&self, name: &str) -> Option<f64> {
        let c = self.col(name)?;
        self.rows.last().map(|r| r[c])
    }
}

/// SU2's answer at its points, put back in the order of Datum Flow's nodes.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub xy: Vec<[f64; 2]>,
    pub p: Vec<f64>,
    pub u: Vec<[f64; 2]>,
}

/// Read the ASCII restart file (`restart_flow.csv`) for a mesh of `nodes`: every point by its
/// `PointID`, with its place checked against the node's (`tol`, metres).
pub fn restart(text: &str, nodes: &[[f64; 2]], tol: f64) -> Result<Field, String> {
    let t = Table::parse(text).map_err(|e| format!("SU2's answer (restart_flow.csv) could not be read: {e}"))?;
    let need = |n: &str| t.col(n).ok_or_else(|| format!("SU2's answer (restart_flow.csv) has no \"{n}\" column."));
    let (id, x, y, p, u, v) = (need("PointID")?, need("x")?, need("y")?, need("Pressure")?, need("Velocity_x")?, need("Velocity_y")?);
    if t.rows.len() != nodes.len() {
        return Err(format!("SU2's answer has {} points where the mesh has {} nodes: it was not solved on this mesh.", t.rows.len(), nodes.len()));
    }
    let mut f = Field { xy: vec![[f64::NAN; 2]; nodes.len()], p: vec![f64::NAN; nodes.len()], u: vec![[f64::NAN; 2]; nodes.len()] };
    for r in &t.rows {
        let k = r[id];
        if !(k >= 0.0 && k.fract() == 0.0 && (k as usize) < nodes.len()) {
            return Err(format!("SU2's answer names a point {k} the mesh does not have."));
        }
        let k = k as usize;
        if !f.p[k].is_nan() {
            return Err(format!("SU2's answer gives point {k} twice."));
        }
        if (r[x] - nodes[k][0]).abs() > tol || (r[y] - nodes[k][1]).abs() > tol {
            return Err(format!("SU2's point {k} is at ({}, {}), not at the node's place ({}, {}): it was not solved on this mesh.", r[x], r[y], nodes[k][0], nodes[k][1]));
        }
        if !(r[p].is_finite() && r[u].is_finite() && r[v].is_finite()) {
            return Err(format!("SU2's answer at point {k} is not a number: the run diverged."));
        }
        f.xy[k] = [r[x], r[y]];
        f.p[k] = r[p];
        f.u[k] = [r[u], r[v]];
    }
    Ok(f)
}

/// What SU2's history file says at the end of the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    /// Iterations run (the last row's inner iteration, counted from 1).
    pub iterations: u32,
    /// Every row: iteration, and the relative residuals of pressure, x- and y-velocity (log10).
    pub rows: Vec<[f64; 4]>,
    /// 0.5 ρ V² × the reference area SU2 divides its forces by.
    pub ref_force: Option<f64>,
    /// SU2's own force on each wall marker (per metre of depth in 2D): marker, x, y.
    pub forces: Vec<(String, [f64; 2])>,
}

/// Read SU2's history file (`history.csv`); `markers` are the wall markers to take forces for.
pub fn history(text: &str, markers: &[String]) -> Result<History, String> {
    let t = Table::parse(text).map_err(|e| format!("SU2's history (history.csv) could not be read: {e}"))?;
    let it = t.column("Inner_Iter").ok_or("SU2's history has no \"Inner_Iter\" column.")?;
    let cols = ["relrms[P]", "relrms[U]", "relrms[V]"].map(|n| t.col(n));
    let rows = t.rows.iter().zip(&it).map(|(r, i)| [*i, cols[0].map_or(f64::NAN, |c| r[c]), cols[1].map_or(f64::NAN, |c| r[c]), cols[2].map_or(f64::NAN, |c| r[c])]).collect();
    let ref_force = t.last("RefForce");
    let mut forces = vec![];
    if let Some(rf) = ref_force {
        for m in markers {
            if let (Some(cx), Some(cy)) = (t.last(&format!("CFx({m})")), t.last(&format!("CFy({m})"))) {
                forces.push((m.clone(), [cx * rf, cy * rf]));
            }
        }
    }
    Ok(History { iterations: it.last().map(|i| *i as u32 + 1).unwrap_or(0), rows, ref_force, forces })
}

/// One line SU2 prints per iteration: `|  12|  -1.23|  -2.34|  -3.45|`, as the iteration and its
/// values. Anything else (headings, notes) gives None.
pub fn screen_line(line: &str) -> Option<(u32, Vec<f64>)> {
    let l = line.trim();
    if !(l.starts_with('|') && l.ends_with('|')) {
        return None;
    }
    let mut parts = l.trim_matches('|').split('|').map(str::trim);
    let iter: u32 = parts.next()?.parse().ok()?;
    let vals: Option<Vec<f64>> = parts.map(|p| p.parse::<f64>().ok()).collect();
    let vals = vals?;
    (!vals.is_empty()).then_some((iter, vals))
}

/// SU2's version from what it prints (`SU2 v8.3.0 "Harrier"…`), e.g. "8.3.0".
pub fn version(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let at = l.find("SU2 v")?;
        let v: String = l[at + 5..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        (!v.is_empty() && v.chars().next().is_some_and(|c| c.is_ascii_digit())).then(|| v.trim_end_matches('.').to_string())
    })
}

/// Whether SU2 says its convergence criteria were met.
pub fn converged(log: &str) -> bool {
    log.contains("All convergence criteria satisfied")
}

/// The last lines of SU2's output, for a message: its error lines if it printed any, else its last few.
pub fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty() && !l.chars().all(|c| c == '-' || c == '+' || c == '|')).collect();
    let errors: Vec<&str> = lines.iter().enumerate().filter(|(_, l)| l.starts_with("Error")).flat_map(|(i, _)| lines[i..lines.len().min(i + 3)].to_vec()).collect();
    let pick = if errors.is_empty() { &lines[lines.len().saturating_sub(3)..] } else { &errors[..errors.len().min(4)] };
    if pick.is_empty() { "no output".into() } else { pick.join(" / ") }
}

