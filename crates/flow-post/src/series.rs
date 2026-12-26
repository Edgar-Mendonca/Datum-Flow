//! Time series of a solve in time (0.2.1): whether a monitor oscillates, its period, and its
//! mean, lowest and highest values over the last full period. A peak between samples is found
//! from the parabola through the highest sample and its two neighbours; a crossing of the mean,
//! by straight interpolation between the samples either side.

use serde::Serialize;

/// A monitor's oscillation over its last full periods.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Oscillation {
    /// The period (s) and frequency (1/s), from the upward crossings of the mean.
    pub period: f64,
    pub frequency: f64,
    /// The mean, lowest and highest values over the last full period.
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    /// How many full periods the series holds after it settled (the measurement uses the last).
    pub periods: usize,
    /// How much the last two periods differ, as a share of the period (0 when only one was measured).
    pub spread: f64,
}

/// The extreme of the parabola through three points (t, y), if it lies between the outer two;
/// otherwise the middle point's value.
fn vertex(t: [f64; 3], y: [f64; 3]) -> f64 {
    let (a, b) = (t[0] - t[1], t[2] - t[1]);
    let (fa, fb) = (y[0] - y[1], y[2] - y[1]);
    let den = a * b * (a - b);
    if den == 0.0 { return y[1]; }
    // y = y1 + c1 (t − t1) + c2 (t − t1)²
    let c2 = (fa * b - fb * a) / den;
    let c1 = (fb * a * a - fa * b * b) / den;
    if c2 == 0.0 { return y[1]; }
    let s = -c1 / (2.0 * c2);
    if s <= a.min(b) || s >= a.max(b) { return y[1]; }
    y[1] + c1 * s + c2 * s * s
}

/// The oscillation of `y` against `t`, if it has settled into one: at least three upward
/// crossings of its mean in the last half of the series, and the swing larger than `floor`.
pub fn oscillation(t: &[f64], y: &[f64], floor: f64) -> Option<Oscillation> {
    let n = t.len().min(y.len());
    if n < 12 { return None; }
    // The mean of the second half, to cross.
    let half = n / 2;
    let tail = &y[half..n];
    let (lo, hi) = tail.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    if !(hi - lo).is_finite() || hi - lo <= floor { return None; }
    let level = 0.5 * (lo + hi);
    let mut up = vec![];
    for i in half.max(1)..n {
        if y[i - 1] < level && y[i] >= level {
            let f = (level - y[i - 1]) / (y[i] - y[i - 1]);
            up.push(t[i - 1] + f * (t[i] - t[i - 1]));
        }
    }
    if up.len() < 3 { return None; }
    let k = up.len();
    let period = up[k - 1] - up[k - 2];
    let before = up[k - 2] - up[k - 3];
    if period <= 0.0 { return None; }
    // The last full period: from the second-last upward crossing to the last.
    let (a, b) = (up[k - 2], up[k - 1]);
    let (mut lo, mut hi, mut sum, mut wsum) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0);
    for i in 1..n - 1 {
        if t[i] < a || t[i] > b { continue; }
        let tri = ([t[i - 1], t[i], t[i + 1]], [y[i - 1], y[i], y[i + 1]]);
        if y[i] >= y[i - 1] && y[i] >= y[i + 1] { hi = hi.max(vertex(tri.0, tri.1)); }
        if y[i] <= y[i - 1] && y[i] <= y[i + 1] { lo = lo.min(vertex(tri.0, tri.1)); }
        hi = hi.max(y[i]);
        lo = lo.min(y[i]);
        // The mean by the trapezoid rule over the samples in the period.
        let w = 0.5 * (t[i + 1] - t[i - 1]);
        sum += w * y[i];
        wsum += w;
    }
    if wsum <= 0.0 { return None; }
    Some(Oscillation { period, frequency: 1.0 / period, mean: sum / wsum, min: lo, max: hi, periods: k - 1, spread: ((period - before) / period).abs() })
}

/// The rate of change of `y` at time `at`, from the parabola through the three samples around
/// it (at the last sample: through it and the two before; second order on uneven steps).
pub fn rate(t: &[f64], y: &[f64], at: f64) -> Option<f64> {
    let n = t.len().min(y.len());
    if n < 2 { return None; }
    if n == 2 { return Some((y[1] - y[0]) / (t[1] - t[0])); }
    let i = t[..n].partition_point(|x| *x < at - 1e-12 * at.abs().max(1.0)).min(n - 1);
    let c = i.clamp(1, n - 2);
    let (a, b, d) = (c - 1, c, c + 1);
    let (ta, tb, td) = (t[a], t[b], t[d]);
    // Derivative of the Lagrange parabola at `at`.
    let la = (2.0 * at - tb - td) / ((ta - tb) * (ta - td));
    let lb = (2.0 * at - ta - td) / ((tb - ta) * (tb - td));
    let ld = (2.0 * at - ta - tb) / ((td - ta) * (td - tb));
    Some(la * y[a] + lb * y[b] + ld * y[d])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sampled_sine_gives_its_period_mean_and_peaks() {
        // 3 + 2 sin(2π t / 0.3), sampled unevenly, after a transient that dies away.
        let mut t = vec![];
        let mut x = 0.0;
        let mut k = 0;
        while x < 4.0 {
            t.push(x);
            x += 0.007 + 0.002 * ((k % 5) as f64) / 5.0;
            k += 1;
        }
        let y: Vec<f64> = t.iter().map(|t| 3.0 + 2.0 * (2.0 * std::f64::consts::PI * t / 0.3).sin() + 5.0 * (-8.0 * t).exp()).collect();
        let o = oscillation(&t, &y, 1e-6).unwrap();
        assert!((o.period - 0.3).abs() < 1e-4, "{o:?}");
        assert!((o.max - 5.0).abs() < 2e-4 && (o.min - 1.0).abs() < 2e-4, "{o:?}");
        assert!((o.mean - 3.0).abs() < 5e-3, "{o:?}");
        assert!(o.periods >= 3 && o.spread < 1e-3);
        // The rate of a quadratic is exact, inside and at the end.
        let q: Vec<f64> = t.iter().map(|x| 1.0 + 2.0 * x - 0.5 * x * x).collect();
        for at in [1.0, *t.last().unwrap()] {
            assert!((rate(&t, &q, at).unwrap() - (2.0 - at)).abs() < 1e-9);
        }
        // A steady series has no oscillation.
        assert!(oscillation(&t, &vec![1.0; t.len()], 1e-9).is_none());
    }
}
