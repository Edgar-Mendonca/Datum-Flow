//! Parameters: named values (SI) that drive the model through expressions, and the sweep that
//! runs a model over a list of one parameter's values.
//!
//! A *use* ties one value of the model (an inlet speed, a wall temperature, the fluid's
//! temperature, a circle's radius, a sketch dimension…) to an expression over the parameters,
//! such as `U`, `2 * H` or `Re * mu / (rho * D)`. The values are worked out after every edit, so
//! the model always agrees with its parameters. Sketch dimensions (`dim:` targets) need the
//! sketcher and are set by `flow_sketch::with_params`.

use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Param {
    pub name: String,
    /// The value in SI base units.
    pub value: f64,
    /// The kind of quantity (a `units` kind such as "len" or "speed"), for display; "" for a
    /// plain number.
    pub kind: String,
    pub note: String,
}

/// One value of the model set by an expression over the parameters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Use {
    /// What it sets (see [`targets`]), e.g. `bc:2.speed`, `fluid.at`, `shape:3.r`, `dim:Width`.
    pub target: String,
    pub expr: String,
}

/// A sweep: one parameter run over a list of values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sweep {
    pub param: String,
    /// SI values.
    pub values: Vec<f64>,
}

/// A value of the model a parameter can drive.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Target {
    pub id: String,
    pub label: String,
    /// The `units` kind of the value ("len", "speed", …; "angle" for radians).
    pub kind: String,
    /// Its value now (SI).
    pub value: f64,
}

/// The values parameters can drive in this model (sketch dimensions come from the sketcher).
pub fn targets(m: &Model) -> Vec<Target> {
    let t = |id: String, label: String, kind: &str, value: f64| Target { id, label, kind: kind.into(), value };
    let mut v = vec![];
    for b in &m.boundaries {
        match &b.kind {
            BcKind::Inlet { speed, rate, .. } => match rate {
                Some(q) => v.push(t(format!("bc:{}.rate", b.id), format!("{}: inlet flow rate", b.name), "flow", *q)),
                None => v.push(t(format!("bc:{}.speed", b.id), format!("{}: inlet speed", b.name), "speed", *speed)),
            },
            BcKind::Outlet { pressure } => v.push(t(format!("bc:{}.pressure", b.id), format!("{}: outlet pressure", b.name), "pressure", *pressure)),
            BcKind::PressureInlet { pressure } => v.push(t(format!("bc:{}.pressure", b.id), format!("{}: inlet pressure", b.name), "pressure", *pressure)),
            BcKind::Periodic { pressure_drop, .. } => v.push(t(format!("bc:{}.drop", b.id), format!("{}: pressure drop", b.name), "pressure", *pressure_drop)),
            BcKind::Wall { u } => {
                v.push(t(format!("bc:{}.ux", b.id), format!("{}: wall speed along x", b.name), "speed", u[0]));
                v.push(t(format!("bc:{}.uy", b.id), format!("{}: wall speed along y", b.name), "speed", u[1]));
            }
            BcKind::Symmetry => {}
        }
        match &b.heat {
            HeatBc::Temperature { t: x } => v.push(t(format!("bc:{}.t", b.id), format!("{}: temperature", b.name), "temp", *x)),
            HeatBc::Flux { q } => v.push(t(format!("bc:{}.q", b.id), format!("{}: heat flux", b.name), "flux", *q)),
            HeatBc::Convective { h, t_inf } => {
                v.push(t(format!("bc:{}.h", b.id), format!("{}: heat-transfer coefficient", b.name), "htc", *h));
                v.push(t(format!("bc:{}.tinf", b.id), format!("{}: outside temperature", b.name), "temp", *t_inf));
            }
            HeatBc::Insulated => {}
        }
    }
    let f = &m.fluid;
    v.push(t("fluid.at".into(), "Fluid: temperature its properties are taken at".into(), "temp", f.at));
    v.push(t("fluid.rho".into(), "Fluid: density".into(), "density", f.rho));
    v.push(t("fluid.mu".into(), "Fluid: viscosity".into(), "viscosity", f.mu));
    v.push(t("fluid.k".into(), "Fluid: thermal conductivity".into(), "cond", f.k));
    v.push(t("fluid.cp".into(), "Fluid: specific heat".into(), "cp", f.cp));
    v.push(t("fluid.beta".into(), "Fluid: expansion coefficient".into(), "expansion", f.beta));
    v.push(t("physics.t_ref".into(), "Reference temperature".into(), "temp", m.physics.t_ref));
    v.push(t("physics.depth".into(), "Depth into the page".into(), "len", m.physics.depth));
    v.push(t("physics.gy".into(), "Gravity along y".into(), "accel", m.physics.gravity[1]));
    v.push(t("mesh.size".into(), "Mesh: element size".into(), "len", m.mesh.size));
    for s in &m.shapes {
        if let Geom::Circle { c, r } = s.geom {
            v.push(t(format!("shape:{}.cx", s.id), format!("{}: centre x", s.name), "len", c[0]));
            v.push(t(format!("shape:{}.cy", s.id), format!("{}: centre y", s.name), "len", c[1]));
            v.push(t(format!("shape:{}.r", s.id), format!("{}: radius", s.name), "len", r));
        }
    }
    v
}

/// Set one target. Errors name the target in words.
fn set(m: &mut Model, target: &str, x: f64) -> Result<(), String> {
    let gone = || format!("\"{target}\" is no longer in the model.");
    if let Some(rest) = target.strip_prefix("bc:") {
        let (id, field) = rest.split_once('.').ok_or_else(gone)?;
        let id: u32 = id.parse().map_err(|_| gone())?;
        let b = m.boundaries.iter_mut().find(|b| b.id == id).ok_or_else(gone)?;
        match (field, &mut b.kind, &mut b.heat) {
            ("speed", BcKind::Inlet { speed, .. }, _) => *speed = x,
            ("rate", BcKind::Inlet { rate: Some(q), .. }, _) => *q = x,
            ("pressure", BcKind::Outlet { pressure } | BcKind::PressureInlet { pressure }, _) => *pressure = x,
            ("drop", BcKind::Periodic { pressure_drop, .. }, _) => *pressure_drop = x,
            ("h", _, HeatBc::Convective { h, .. }) => *h = x,
            ("tinf", _, HeatBc::Convective { t_inf, .. }) => *t_inf = x,
            ("ux", BcKind::Wall { u }, _) => u[0] = x,
            ("uy", BcKind::Wall { u }, _) => u[1] = x,
            ("t", _, HeatBc::Temperature { t }) => *t = x,
            ("q", _, HeatBc::Flux { q }) => *q = x,
            _ => return Err(format!("{} has no such value any more ({field}).", b.name)),
        }
        return Ok(());
    }
    if let Some(rest) = target.strip_prefix("shape:") {
        let (id, field) = rest.split_once('.').ok_or_else(gone)?;
        let id: u32 = id.parse().map_err(|_| gone())?;
        let s = m.shapes.iter_mut().find(|s| s.id == id).ok_or_else(gone)?;
        let Geom::Circle { c, r } = &mut s.geom else { return Err(format!("{} is no longer a circle.", s.name)) };
        match field {
            "cx" => c[0] = x,
            "cy" => c[1] = x,
            "r" => *r = x,
            _ => return Err(gone()),
        }
        return Ok(());
    }
    let f = &mut m.fluid;
    match target {
        "fluid.at" => {
            f.at = x;
            if let Some(p) = crate::fluid::preset(&f.preset, x) {
                // The viscosity law and its settings are the user's; the properties are the preset's.
                *f = Fluid { viscosity: f.viscosity.clone(), mu_follows_t: f.mu_follows_t, ..p };
            }
        }
        "fluid.rho" | "fluid.mu" | "fluid.k" | "fluid.cp" | "fluid.beta" => {
            let v = match target {
                "fluid.rho" => &mut f.rho,
                "fluid.mu" => &mut f.mu,
                "fluid.k" => &mut f.k,
                "fluid.cp" => &mut f.cp,
                _ => &mut f.beta,
            };
            if *v != x {
                *v = x;
                f.preset = "custom".into();
                f.source = "Set by parameters.".into();
            }
        }
        "physics.t_ref" => m.physics.t_ref = x,
        "physics.depth" => m.physics.depth = x,
        "physics.gy" => m.physics.gravity[1] = x,
        "mesh.size" => m.mesh.size = x,
        _ => return Err(format!("Parameters cannot set \"{target}\".")),
    }
    Ok(())
}

/// The words of expressions that are not parameter names.
const RESERVED: [&str; 13] = ["pi", "e", "sqrt", "abs", "sin", "cos", "tan", "exp", "ln", "log10", "min", "max", "pow"];

/// Why a name cannot be a parameter's, if it cannot.
pub fn bad_name(name: &str) -> Option<String> {
    let mut c = name.chars();
    let first_ok = c.next().is_some_and(|f| f.is_alphabetic() || f == '_');
    if !first_ok || !name.chars().all(|x| x.is_alphanumeric() || x == '_') || name.chars().count() > 32 {
        return Some(format!("\"{name}\" cannot be a parameter's name: use letters, digits and _, starting with a letter."));
    }
    RESERVED.contains(&name).then(|| format!("\"{name}\" is a word of expressions; choose another name."))
}

/// The value of an inlet formula at `s` (0 to 1 along the edge), the point `x`, `y` (m) and the
/// time `t` (s; 0 for a steady solve), with the parameters' values.
pub fn eval_at(expr: &str, params: &[Param], s: f64, at: [f64; 2], t: f64) -> Result<f64, String> {
    let mut all = vec![Param { name: "s".into(), value: s, ..Default::default() }, Param { name: "x".into(), value: at[0], ..Default::default() }, Param { name: "y".into(), value: at[1], ..Default::default() }, Param { name: "t".into(), value: t, ..Default::default() }];
    all.extend(params.iter().cloned());
    eval(expr, &all)
}

/// Whether an expression uses the name `name` (an inlet formula that changes in time uses t).
pub fn uses(expr: &str, name: &str) -> bool {
    lex(expr).map(|toks| toks.iter().any(|t| t.text() == name)).unwrap_or(false)
}

/// The value of an expression, with the parameters' values.
pub fn eval(expr: &str, params: &[Param]) -> Result<f64, String> {
    let toks = lex(expr)?;
    let mut p = Parser { t: &toks, i: 0, params, vars: &[] };
    let v = p.sum()?;
    if p.i != toks.len() {
        return Err(format!("\"{expr}\" could not be read after \"{}\".", toks[..p.i].iter().map(Tok::text).collect::<String>()));
    }
    if !v.is_finite() {
        return Err(format!("\"{expr}\" is not a number (a division by zero?)."));
    }
    Ok(v)
}

/// An expression read once and worked out many times, with values by name (a formula over the
/// fields is worked out at every node of the mesh).
pub struct Compiled {
    toks: Vec<Tok>,
}
impl Compiled {
    /// Reads `expr`; every name must be one of `vars`, a parameter, or a word of expressions.
    pub fn new(expr: &str, params: &[Param], vars: &[&str]) -> Result<Compiled, String> {
        let c = Compiled { toks: lex(expr)? };
        let probe: Vec<(&str, f64)> = vars.iter().map(|v| (*v, 1.0)).collect();
        let mut p = Parser { t: &c.toks, i: 0, params, vars: &probe };
        p.sum()?;
        if p.i != c.toks.len() {
            return Err(format!("\"{expr}\" could not be read after \"{}\".", c.toks[..p.i].iter().map(Tok::text).collect::<String>()));
        }
        Ok(c)
    }
    /// The value with these values by name (NaN where it is not a number, such as 1/0).
    pub fn value(&self, params: &[Param], vars: &[(&str, f64)]) -> f64 {
        let mut p = Parser { t: &self.toks, i: 0, params, vars };
        p.sum().ok().filter(|v| v.is_finite()).unwrap_or(f64::NAN)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
}
impl Tok {
    fn text(&self) -> String {
        match self {
            Tok::Num(x) => x.to_string(),
            Tok::Name(n) => n.clone(),
            Tok::Op(c) => c.to_string(),
        }
    }
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    if s.trim().is_empty() {
        return Err("An expression is empty.".into());
    }
    if s.len() > 400 {
        return Err("An expression is too long.".into());
    }
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || ch == '.' {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') && c.get(i + 1).is_some_and(|d| d.is_ascii_digit() || ((*d == '-' || *d == '+') && c.get(i + 2).is_some_and(|x| x.is_ascii_digit()))) {
                i += 2;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let t: String = c[st..i].iter().collect();
            out.push(Tok::Num(t.parse().map_err(|_| format!("\"{t}\" is not a number."))?));
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Name(c[st..i].iter().collect()));
        } else if "+-*/^(),".contains(ch) {
            out.push(Tok::Op(ch));
            i += 1;
        } else if ch == '×' || ch == '·' {
            out.push(Tok::Op('*'));
            i += 1;
        } else {
            return Err(format!("\"{ch}\" cannot be used in an expression."));
        }
    }
    Ok(out)
}

struct Parser<'a> {
    t: &'a [Tok],
    i: usize,
    params: &'a [Param],
    /// Values by name that come before the parameters (a formula's field values).
    vars: &'a [(&'a str, f64)],
}
impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i) }
    fn op(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Op(c)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn sum(&mut self) -> Result<f64, String> {
        let mut v = self.product()?;
        loop {
            if self.op('+') { v += self.product()? } else if self.op('-') { v -= self.product()? } else { return Ok(v) }
        }
    }
    fn product(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.op('*') { v *= self.unary()? } else if self.op('/') { v /= self.unary()? } else { return Ok(v) }
        }
    }
    fn unary(&mut self) -> Result<f64, String> {
        if self.op('-') {
            return Ok(-self.unary()?);
        }
        if self.op('+') {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Result<f64, String> {
        let b = self.atom()?;
        // Right-associative; the exponent may carry its own sign (2^-1).
        if self.op('^') { Ok(b.powf(self.unary()?)) } else { Ok(b) }
    }
    fn args(&mut self, name: &str) -> Result<Vec<f64>, String> {
        if !self.op('(') {
            return Err(format!("{name} needs its value in brackets: {name}(x)."));
        }
        let mut a = vec![self.sum()?];
        while self.op(',') {
            a.push(self.sum()?);
        }
        if !self.op(')') {
            return Err(format!("A bracket after {name}( is not closed."));
        }
        Ok(a)
    }
    fn atom(&mut self) -> Result<f64, String> {
        match self.peek().cloned() {
            Some(Tok::Num(x)) => {
                self.i += 1;
                Ok(x)
            }
            Some(Tok::Op('(')) => {
                self.i += 1;
                let v = self.sum()?;
                if !self.op(')') {
                    return Err("A bracket is not closed.".into());
                }
                Ok(v)
            }
            Some(Tok::Name(n)) => {
                self.i += 1;
                let one = |a: Vec<f64>, f: fn(f64) -> f64| if a.len() == 1 { Ok(f(a[0])) } else { Err(format!("{n} takes one value.")) };
                let two = |a: Vec<f64>, f: fn(f64, f64) -> f64| if a.len() == 2 { Ok(f(a[0], a[1])) } else { Err(format!("{n} takes two values.")) };
                match n.as_str() {
                    "pi" => Ok(std::f64::consts::PI),
                    "e" => Ok(std::f64::consts::E),
                    "sqrt" => { let a = self.args(&n)?; one(a, f64::sqrt) }
                    "abs" => { let a = self.args(&n)?; one(a, f64::abs) }
                    "sin" => { let a = self.args(&n)?; one(a, f64::sin) }
                    "cos" => { let a = self.args(&n)?; one(a, f64::cos) }
                    "tan" => { let a = self.args(&n)?; one(a, f64::tan) }
                    "exp" => { let a = self.args(&n)?; one(a, f64::exp) }
                    "ln" => { let a = self.args(&n)?; one(a, f64::ln) }
                    "log10" => { let a = self.args(&n)?; one(a, f64::log10) }
                    "min" => { let a = self.args(&n)?; two(a, f64::min) }
                    "max" => { let a = self.args(&n)?; two(a, f64::max) }
                    "pow" => { let a = self.args(&n)?; two(a, f64::powf) }
                    _ => match self.vars.iter().find(|v| v.0 == n) {
                        Some(v) => Ok(v.1),
                        None => self.params.iter().find(|p| p.name == n).map(|p| p.value).ok_or_else(|| if self.vars.is_empty() { format!("There is no parameter called {n}.") } else { format!("There is no parameter or field value called {n}.") }),
                    },
                }
            }
            Some(t) => Err(format!("\"{}\" is out of place.", t.text())),
            None => Err("An expression ends too soon.".into()),
        }
    }
}

/// A target in words: its label in this model, or its id.
pub fn label(m: &Model, id: &str) -> String {
    targets(m).into_iter().find(|t| t.id == id).map(|t| t.label).unwrap_or_else(|| id.strip_prefix("dim:").map(|d| format!("the sketch dimension {d}")).unwrap_or(id.to_string()))
}

/// Check the parameters (names, values) and every use's expression.
pub fn check(params: &[Param], uses: &[Use]) -> Result<(), String> {
    for (i, p) in params.iter().enumerate() {
        if let Some(e) = bad_name(&p.name) {
            return Err(e);
        }
        if params[..i].iter().any(|q| q.name == p.name) {
            return Err(format!("Two parameters are called {}.", p.name));
        }
        if !p.value.is_finite() {
            return Err(format!("{} needs a number.", p.name));
        }
    }
    if params.len() > 200 || uses.len() > 500 {
        return Err("Too many parameters or uses.".into());
    }
    for (i, u) in uses.iter().enumerate() {
        if uses[..i].iter().any(|w| w.target == u.target) {
            return Err(format!("Two uses set the same value ({}).", u.target));
        }
        eval(&u.expr, params).map_err(|e| format!("For {}: {e}", u.target))?;
    }
    Ok(())
}

/// Work out every use and set its value in the model (sketch dimensions are left to the
/// sketcher). With `strict`, a use whose target has gone is an error; otherwise it is skipped
/// (an edit that removed a boundary must not be refused because a parameter drove it).
pub fn apply(m: &mut Model, strict: bool) -> Result<(), String> {
    let (params, uses) = (m.params.clone(), m.uses.clone());
    for u in uses.iter().filter(|u| !u.target.starts_with("dim:")) {
        let x = eval(&u.expr, &params).map_err(|e| format!("For {}: {e}", u.target))?;
        if let Err(e) = set(m, &u.target, x) {
            if strict {
                return Err(e);
            }
        }
    }
    Ok(())
}

/// The model with parameter `name` set to `x` and every use worked out again (sketch dimensions
/// still to do).
pub fn with_value(m: &Model, name: &str, x: f64) -> Result<Model, String> {
    let mut m = m.clone();
    let p = m.params.iter_mut().find(|p| p.name == name).ok_or_else(|| format!("There is no parameter called {name}."))?;
    p.value = x;
    apply(&mut m, true)?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, value: f64) -> Param { Param { name: name.into(), value, ..Default::default() } }

    #[test]
    fn expressions_follow_the_usual_rules() {
        let ps = [p("U", 0.05), p("H", 0.01), p("mu", 1e-3)];
        let e = |s: &str| eval(s, &ps).unwrap();
        assert_eq!(e("1 + 2 * 3"), 7.0);
        assert_eq!(e("(1 + 2) * 3"), 9.0);
        assert_eq!(e("2 ^ 3 ^ 2"), 512.0);
        assert_eq!(e("-2 ^ 2"), -4.0);
        assert_eq!(e("2^-1"), 0.5);
        assert_eq!(e("1e-3 * 2E2"), 0.2);
        assert!((e("12 * mu * U * 0.1 / H^2") - 0.6).abs() < 1e-12);
        assert!((e("sqrt(16) + max(1, 2) + pi") - (6.0 + std::f64::consts::PI)).abs() < 1e-15);
        assert_eq!(e("2 × 3"), 6.0);
        for bad in ["", "1 +", "(1", "U U", "nope", "sqrt 4", "max(1)", "1 / 0", "3 $ 4"] {
            assert!(eval(bad, &ps).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_are_checked() {
        assert!(bad_name("U").is_none() && bad_name("T_hot2").is_none());
        for bad in ["", "2U", "a b", "pi", "sqrt", "a-b"] {
            assert!(bad_name(bad).is_some(), "{bad}");
        }
        assert!(check(&[p("U", 1.0), p("U", 2.0)], &[]).is_err());
        assert!(check(&[p("U", 1.0)], &[Use { target: "bc:2.speed".into(), expr: "V".into() }]).is_err());
    }

    #[test]
    fn uses_set_the_model_and_follow_every_edit() {
        let mut m = crate::examples::channel();
        m.params = vec![p("U", 0.02), p("T", 300.0)];
        m.uses = vec![Use { target: "bc:2.speed".into(), expr: "2 * U".into() }, Use { target: "fluid.at".into(), expr: "T".into() }];
        apply(&mut m, true).unwrap();
        assert!(matches!(m.boundaries[0].kind, BcKind::Inlet { speed, .. } if (speed - 0.04).abs() < 1e-15));
        assert_eq!(m.fluid.at, 300.0);
        assert_eq!(m.fluid.preset, "water");
        let w = crate::fluid::preset("water", 300.0).unwrap();
        assert_eq!(m.fluid.mu, w.mu);
        let s = with_value(&m, "U", 0.03).unwrap();
        assert!(matches!(s.boundaries[0].kind, BcKind::Inlet { speed, .. } if (speed - 0.06).abs() < 1e-15));
        // Every target listed can be set.
        for t in targets(&m) {
            let mut c = m.clone();
            set(&mut c, &t.id, t.value).unwrap();
        }
        assert!(with_value(&m, "V", 1.0).is_err());
        m.uses.push(Use { target: "bc:99.speed".into(), expr: "U".into() });
        assert!(apply(&mut m.clone(), true).is_err());
        assert!(apply(&mut m, false).is_ok());
    }

    #[test]
    fn damaged_parameters_in_a_file_are_left_out_not_trusted() {
        let mut m = crate::examples::channel();
        m.params = vec![p("U", 0.02), p("U", 0.03), p("2bad", 1.0), p("N", f64::NAN)];
        m.uses = vec![Use { target: "bc:2.speed".into(), expr: "U".into() }, Use { target: "fluid.at".into(), expr: "Q + 1".into() }, Use { target: "bc:2.speed".into(), expr: "U".into() }];
        m.sweep = Sweep { param: "Gone".into(), values: vec![1.0, f64::INFINITY] };
        let text = crate::file::write(&m);
        let (back, notes, _) = crate::file::read_all(&text).unwrap();
        assert_eq!(back.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["U"]);
        assert_eq!(back.uses.len(), 1);
        assert!(back.sweep.param.is_empty() && back.sweep.values.iter().all(|x| x.is_finite()));
        assert!(notes.iter().any(|n| n.contains("parameters")), "{notes:?}");
        // And every later edit still works.
        let mut d = crate::doc::Doc::new(back);
        d.apply(crate::Op::SetName { name: "Still fine".into() }).unwrap();
    }
}
