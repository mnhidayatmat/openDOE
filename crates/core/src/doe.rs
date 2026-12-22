use crate::{Factor, check_factors};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CcdKind {
    Faced,
    Circumscribed,
    Inscribed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesignSpec {
    pub kind: CcdKind,
    #[serde(default)]
    pub half: bool,
    pub centers: usize,
    #[serde(default)]
    pub checks: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    Corner,
    Axial,
    Center,
    Check,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesignRun {
    pub kind: RunKind,
    pub fit: bool,
    pub coded: Vec<f64>,
    pub x: Vec<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Design {
    pub alpha: f64,
    pub runs: Vec<DesignRun>,
}

pub fn halton(index: usize, base: usize) -> f64 {
    let (mut f, mut r, mut i) = (1.0, 0.0, index);
    while i > 0 {
        f /= base as f64;
        r += f * (i % base) as f64;
        i /= base;
    }
    r
}

pub const PRIMES: [usize; 6] = [2, 3, 5, 7, 11, 13];

pub fn ccd(factors: &[Factor], spec: &DesignSpec) -> Result<Design, String> {
    check_factors(factors)?;
    let k = factors.len();
    if spec.half && k < 5 {
        return Err("The half design is only available for 5 or 6 variables.".into());
    }
    if !(1..=10).contains(&spec.centers) {
        return Err("Use 1 to 10 centre cases.".into());
    }
    if spec.checks > 20 {
        return Err("Use at most 20 check cases.".into());
    }
    let base = if spec.half { k - 1 } else { k };
    let n_corner = 1usize << base;
    let rotatable = (n_corner as f64).powf(0.25);
    let (corner, star) = match spec.kind {
        CcdKind::Faced => (1.0, 1.0),
        CcdKind::Circumscribed => (1.0, rotatable),
        CcdKind::Inscribed => (1.0 / rotatable, 1.0),
    };

    let mut points: Vec<(RunKind, Vec<f64>)> = Vec::new();
    for i in 0..n_corner {
        let mut p: Vec<f64> = (0..base).map(|j| if i >> j & 1 == 1 { 1.0 } else { -1.0 }).collect();
        if spec.half {
            p.push(p.iter().product());
        }
        points.push((RunKind::Corner, p.iter().map(|v| v * corner).collect()));
    }
    for j in 0..k {
        for s in [-star, star] {
            let mut p = vec![0.0; k];
            p[j] = s;
            points.push((RunKind::Axial, p));
        }
    }
    for _ in 0..spec.centers {
        points.push((RunKind::Center, vec![0.0; k]));
    }
    for i in 0..spec.checks {
        let p = (0..k).map(|j| (2.0 * halton(i + 5, PRIMES[j]) - 1.0) * 0.8 * corner).collect();
        points.push((RunKind::Check, p));
    }

    let runs = points
        .into_iter()
        .map(|(kind, coded)| DesignRun {
            kind,
            fit: kind != RunKind::Check,
            x: coded.iter().zip(factors).map(|(c, f)| tidy(f.decode(*c), f)).collect(),
            coded,
        })
        .collect();
    Ok(Design { alpha: star / corner, runs })
}

/// Rounds to about 1/100000 of the variable's range, so tables stay readable.
fn tidy(v: f64, f: &Factor) -> f64 {
    let digits = (5.0 - (f.max - f.min).log10().floor()).clamp(0.0, 15.0) as i32;
    let scale = 10f64.powi(digits);
    let r = (v * scale).round() / scale;
    if r == 0.0 { 0.0 } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factors(k: usize) -> Vec<Factor> {
        (0..k).map(|i| Factor { name: format!("x{i}"), unit: String::new(), min: 0.0, max: 10.0 }).collect()
    }
    fn spec(kind: CcdKind) -> DesignSpec {
        DesignSpec { kind, half: false, centers: 1, checks: 0 }
    }

    #[test]
    fn run_counts() {
        for (k, n) in [(2, 9), (3, 15), (4, 25), (5, 43), (6, 77)] {
            assert_eq!(ccd(&factors(k), &spec(CcdKind::Faced)).unwrap().runs.len(), n);
        }
        let half = DesignSpec { half: true, ..spec(CcdKind::Faced) };
        assert_eq!(ccd(&factors(5), &half).unwrap().runs.len(), 27);
        assert!(ccd(&factors(3), &half).is_err());
    }

    #[test]
    fn faced_and_inscribed_stay_inside_limits() {
        for kind in [CcdKind::Faced, CcdKind::Inscribed] {
            let s = DesignSpec { checks: 8, ..spec(kind) };
            let d = ccd(&factors(3), &s).unwrap();
            assert!(d.runs.iter().flat_map(|r| &r.x).all(|v| (0.0..=10.0).contains(v)));
        }
        let d = ccd(&factors(2), &spec(CcdKind::Circumscribed)).unwrap();
        assert!((d.alpha - 2f64.sqrt()).abs() < 1e-12);
        assert!(d.runs.iter().flat_map(|r| &r.x).any(|v| *v > 10.0));
    }
}
