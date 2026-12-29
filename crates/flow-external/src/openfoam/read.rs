//! Reading what OpenFOAM writes: the lines its solver prints while it runs (residuals, the end),
//! its fields (`U`, `p`: one value per cell, in ASCII), its own force on each wall (the `forces`
//! function object's file), and its version.

/// One iteration of the steady solver, from its printed lines: the initial residuals of the
/// velocity components (the larger) and of the pressure (the first pressure solve).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iteration {
    pub iter: u32,
    pub momentum: f64,
    pub continuity: f64,
}

/// Follows the solver's printed lines; `line` gives an iteration when one ends.
#[derive(Clone, Debug, Default)]
pub struct Follow {
    iter: Option<u32>,
    u: Option<f64>,
    p: Option<f64>,
}

/// A number after `key` in a line (up to a comma or a space).
fn after(l: &str, key: &str) -> Option<f64> {
    let at = l.find(key)? + key.len();
    l[at..].trim_start().split([',', ' ']).next()?.parse().ok()
}

impl Follow {
    pub fn line(&mut self, line: &str) -> Option<Iteration> {
        let l = line.trim();
        if let Some(t) = l.strip_prefix("Time = ") {
            self.iter = t.trim().parse::<f64>().ok().filter(|t| *t >= 0.0 && t.fract() == 0.0).map(|t| t as u32);
            self.u = None;
            self.p = None;
        } else if l.contains("Solving for ") {
            let var = l.split("Solving for ").nth(1)?.split(',').next()?.trim();
            let r = after(l, "Initial residual =")?;
            match var {
                "Ux" | "Uy" | "Uz" => self.u = Some(self.u.map_or(r, |u| u.max(r))),
                "p" if self.p.is_none() => self.p = Some(r),
                _ => {}
            }
        } else if l.starts_with("ExecutionTime") {
            let it = self.iter?;
            let (u, p) = (self.u.take()?, self.p.take()?);
            return Some(Iteration { iter: it, momentum: u, continuity: p });
        }
        None
    }
}

/// Whether a printed line is one of the many that repeat every iteration (left out of a long log).
pub fn routine(line: &str) -> bool {
    let l = line.trim();
    l.is_empty() || l.starts_with("Time = ") || l.contains("Solving for ") || l.starts_with("ExecutionTime") || l.starts_with("time step continuity errors")
}

/// Whether the solver says its residuals met the controls (`SIMPLE solution converged in N iterations`).
pub fn converged(log: &str) -> bool {
    log.lines().any(|l| l.contains("solution converged in"))
}

/// The version an OpenFOAM `etc/bashrc` sets (`export WM_PROJECT_VERSION=v2406`, or `=12`).
pub fn bashrc_version(text: &str) -> Option<String> {
    text.lines().map(str::trim).filter(|l| !l.starts_with('#')).find_map(|l| {
        let v = l.split("WM_PROJECT_VERSION=").nth(1)?;
        let v: String = v.trim_matches(|c| c == '"' || c == '\'').chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
        (!v.is_empty() && v.chars().any(|c| c.is_ascii_digit())).then_some(v)
    })
}

/// The version from what an OpenFOAM program prints: `DATUM_VERSION=…` (written by the probe),
/// `Using: OpenFOAM-v2406 (2406)` (or `OpenFOAM- (1912)`, an API number alone), or its banner's
/// `Version:  12`.
pub fn version(text: &str) -> Option<String> {
    let good = |v: &str| (!v.is_empty() && v.chars().any(|c| c.is_ascii_digit())).then(|| v.to_string());
    for l in text.lines().map(str::trim) {
        if let Some(v) = l.strip_prefix("DATUM_VERSION=").and_then(|v| good(v.trim())) {
            return Some(v);
        }
    }
    for l in text.lines().map(str::trim) {
        if let Some(rest) = l.split("Using: OpenFOAM-").nth(1) {
            let v: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
            if let Some(v) = good(&v) {
                return Some(v);
            }
            let api: String = rest.split('(').nth(1).unwrap_or("").chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Some(a) = good(&api) {
                return Some(format!("v{a}"));
            }
        }
        if let Some(rest) = l.split("Version:").nth(1) {
            let v: String = rest.trim().chars().take_while(|c| !c.is_whitespace() && *c != '|').collect();
            if let Some(v) = good(&v) {
                return Some(v);
            }
        }
    }
    None
}

/// The last lines of OpenFOAM's output, for a message: its fatal error if it printed one, else its last few.
pub fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty() && !l.chars().all(|c| "-+|=*/\\".contains(c))).collect();
    if let Some(i) = lines.iter().position(|l| l.contains("FOAM FATAL")) {
        return lines[i..lines.len().min(i + 4)].join(" / ");
    }
    let pick = &lines[lines.len().saturating_sub(3)..];
    if pick.is_empty() { "no output".into() } else { pick.join(" / ") }
}

/// A file's text with its `/* */` and `//` comments taken out.
fn uncomment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("/*") {
            rest = r.find("*/").map_or("", |e| &r[e + 2..]);
        } else if let Some(r) = rest.strip_prefix("//") {
            rest = r.find('\n').map_or("", |e| &r[e..]);
        } else {
            let c = rest.chars().next().expect("not empty");
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The cell values of a field file (`internalField`): `n` values of `width` numbers each (1 for
/// `p`, 3 for `U`), from a `uniform` value or a `nonuniform List<…>` of them.
pub fn cells(text: &str, n: usize, width: usize, what: &str) -> Result<Vec<Vec<f64>>, String> {
    let text = uncomment(text);
    let bad = |why: &str| format!("OpenFOAM's {what} could not be read: {why}.");
    let at = text.find("internalField").ok_or_else(|| bad("it has no internalField"))?;
    let body = &text[at + "internalField".len()..];
    let end = body.find(';').ok_or_else(|| bad("its internalField does not end"))?;
    let body = &body[..end];
    let nums = |s: &str| -> Result<Vec<f64>, String> {
        s.split(|c: char| c.is_whitespace() || c == '(' || c == ')').filter(|t| !t.is_empty()).map(|t| t.parse::<f64>().map_err(|_| bad(&format!("\"{t}\" is not a number")))).collect()
    };
    let body = body.trim();
    if let Some(v) = body.strip_prefix("uniform") {
        let v = nums(v)?;
        if v.len() != width {
            return Err(bad("its uniform value has the wrong size"));
        }
        return Ok(vec![v; n]);
    }
    let list = body.strip_prefix("nonuniform").ok_or_else(|| bad("its internalField is neither uniform nor nonuniform"))?.trim();
    let list = list.strip_prefix("List<").and_then(|l| l.find('>').map(|e| &l[e + 1..])).ok_or_else(|| bad("its list has no type"))?.trim();
    let open = list.find('(').ok_or_else(|| bad("its list does not open"))?;
    let count: usize = list[..open].trim().parse().map_err(|_| bad("its list has no length"))?;
    if count != n {
        return Err(format!("OpenFOAM's {what} has {count} cells where the case has {n}: it was not solved on this mesh."));
    }
    let v = nums(&list[open..])?;
    if v.len() != n * width {
        return Err(bad("its list is not complete"));
    }
    if let Some(i) = v.iter().position(|x| !x.is_finite()) {
        return Err(format!("OpenFOAM's {what} is not a number in cell {}: the run diverged.", i / width));
    }
    Ok(v.chunks(width).map(|c| c.to_vec()).collect())
}

/// The total force (N: x, y, z) on the last line of a `forces` function object's file: the
/// summed `force.dat` (Time, total, pressure, viscous) of newer releases, or the bracketed
/// `forces.dat` (Time, ((pressure) (viscous) (porous)), …) of older ones.
pub fn force(text: &str) -> Option<[f64; 3]> {
    let line = text.lines().map(str::trim).rfind(|l| !l.is_empty() && !l.starts_with('#'))?;
    let v: Vec<f64> = line.split(|c: char| c.is_whitespace() || c == '(' || c == ')').filter(|t| !t.is_empty()).map(|t| t.parse::<f64>()).collect::<Result<_, _>>().ok()?;
    let nested = line.contains("((");
    let f = if nested {
        // Time, then pressure, viscous and porous force vectors.
        if v.len() < 10 { return None; }
        [v[1] + v[4] + v[7], v[2] + v[5] + v[8], v[3] + v[6] + v[9]]
    } else {
        if v.len() < 4 { return None; }
        [v[1], v[2], v[3]]
    };
    f.iter().all(|x| x.is_finite()).then_some(f)
}
