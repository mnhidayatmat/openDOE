use crate::model::{quadratic_terms, term_value};
use crate::{Factor, check_factors};
use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CcdKind {
    Faced,
    Circumscribed,
    Inscribed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Ccd,
    BoxBehnken,
    Doehlert,
    ThreeLevel,
    DOptimal,
    LatinHypercube,
    TwoLevel,
    PlackettBurman,
    Taguchi,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesignSpec {
    #[serde(default)]
    pub method: Method,
    /// Only for the central composite design.
    pub kind: CcdKind,
    #[serde(default)]
    pub half: bool,
    pub centers: usize,
    #[serde(default)]
    pub checks: usize,
    /// Number of cases for the methods that leave it open.
    #[serde(default)]
    pub cases: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    Corner,
    Axial,
    Edge,
    Design,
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

/// Cases in coded units, and what the check cases need to know about their region.
struct Layout {
    points: Vec<(RunKind, Vec<f64>)>,
    alpha: f64,
    /// Size of the box that the check cases are spread in.
    size: f64,
    /// Radius of a round design region.
    radius: Option<f64>,
    /// Scale of each variable, for designs that don't reach the same distance along every one.
    stretch: Vec<f64>,
}

pub fn build(factors: &[Factor], spec: &DesignSpec) -> Result<Design, String> {
    check_factors(factors)?;
    let k = factors.len();
    let method = spec.method;
    let half = spec.half && matches!(method, Method::Ccd | Method::TwoLevel);
    if half && k < 5 {
        return Err("The half design is only available for 5 or 6 variables.".into());
    }
    let has_centers = !matches!(method, Method::DOptimal | Method::LatinHypercube | Method::Taguchi);
    if has_centers && !(1..=10).contains(&spec.centers) {
        return Err("Use 1 to 10 centre cases.".into());
    }
    if spec.checks > 20 {
        return Err("Use at most 20 check cases.".into());
    }
    let mut out = Layout { points: Vec::new(), alpha: 1.0, size: 1.0, radius: None, stretch: vec![1.0; k] };
    match method {
        Method::Ccd => composite(k, spec.kind, half, &mut out),
        Method::BoxBehnken => {
            let blocks = blocks(k)?;
            out.radius = Some((blocks[0].len() as f64).sqrt());
            for b in blocks {
                for signs in corners(b.len()) {
                    let mut p = vec![0.0; k];
                    b.iter().zip(signs).for_each(|(j, s)| p[*j] = s);
                    out.points.push((RunKind::Edge, p));
                }
            }
        }
        Method::Doehlert => {
            out.radius = Some(1.0);
            // Every axis is stretched to use the full range of its variable.
            out.stretch = (1..=k).map(|j| (2.0 * j as f64 / (j + 1) as f64).sqrt()).collect();
            out.points = labelled(doehlert(k));
        }
        Method::ThreeLevel => {
            if k > 5 {
                return Err("The three-level factorial is available for 2 to 5 variables. With 6 it needs 729 cases.".into());
            }
            // The centre cases are added below.
            out.points = labelled(grid(k)).into_iter().filter(|(kind, _)| *kind != RunKind::Center).collect();
        }
        Method::DOptimal => {
            let n = case_count(spec, k, 3usize.pow(k as u32).min(200))?;
            out.points = labelled(d_optimal(k, n));
        }
        Method::LatinHypercube => {
            let n = case_count(spec, k, 200)?;
            out.points = latin_hypercube(k, n).into_iter().map(|p| (RunKind::Design, p)).collect();
        }
        Method::TwoLevel => out.points = factorial(k, half).into_iter().map(|p| (RunKind::Corner, p)).collect(),
        Method::PlackettBurman => {
            // With 4 variables two of the 12 cases are the same.
            if k < 5 {
                return Err("The Plackett–Burman design is available for 5 or 6 variables. Use the two-level factorial for fewer.".into());
            }
            out.points = plackett_burman(k).into_iter().map(|p| (RunKind::Corner, p)).collect();
        }
        Method::Taguchi => {
            if k < 3 {
                return Err("The Taguchi array is available for 3 to 6 variables. With 2 it is the same as the three-level factorial.".into());
            }
            out.points = labelled(taguchi(k));
        }
    }
    if has_centers {
        out.points.extend((0..spec.centers).map(|_| (RunKind::Center, vec![0.0; k])));
    }
    for i in 0..spec.checks {
        let mut p: Vec<f64> = (0..k).map(|j| (2.0 * halton(i + 5, PRIMES[j]) - 1.0) * 0.8 * out.size).collect();
        if let Some(limit) = out.radius.map(|r| 0.9 * r) {
            let r = p.iter().map(|v| v * v).sum::<f64>().sqrt();
            if r > limit {
                p.iter_mut().for_each(|v| *v *= limit / r);
            }
        }
        out.points.push((RunKind::Check, p));
    }

    let runs = out
        .points
        .into_iter()
        .map(|(kind, p)| {
            let coded: Vec<f64> = p.iter().zip(&out.stretch).map(|(v, s)| v * s).collect();
            DesignRun {
                kind,
                fit: kind != RunKind::Check,
                x: coded.iter().zip(factors).map(|(c, f)| tidy(f.decode(*c), f)).collect(),
                coded,
            }
        })
        .collect();
    Ok(Design { alpha: out.alpha, runs })
}

fn case_count(spec: &DesignSpec, k: usize, most: usize) -> Result<usize, String> {
    let least = quadratic_terms(k).len() + 1;
    spec.cases.filter(|n| (least..=most).contains(n)).ok_or_else(|| format!("Use {least} to {most} cases for the fit with {k} variables."))
}

fn labelled(points: Vec<Vec<f64>>) -> Vec<(RunKind, Vec<f64>)> {
    points
        .into_iter()
        .map(|p| {
            let kind = match p.iter().filter(|v| **v != 0.0).count() {
                0 => RunKind::Center,
                1 => RunKind::Axial,
                _ if p.iter().all(|v| v.abs() == 1.0) => RunKind::Corner,
                _ => RunKind::Design,
            };
            (kind, p)
        })
        .collect()
}

fn corners(k: usize) -> impl Iterator<Item = Vec<f64>> {
    (0..1usize << k).map(move |i| (0..k).map(|j| if i >> j & 1 == 1 { 1.0 } else { -1.0 }).collect())
}

fn factorial(k: usize, half: bool) -> Vec<Vec<f64>> {
    if !half {
        return corners(k).collect();
    }
    corners(k - 1)
        .map(|mut p| {
            p.push(p.iter().product());
            p
        })
        .collect()
}

fn composite(k: usize, kind: CcdKind, half: bool, out: &mut Layout) {
    let cube = factorial(k, half);
    let rotatable = (cube.len() as f64).powf(0.25);
    let (corner, star) = match kind {
        CcdKind::Faced => (1.0, 1.0),
        CcdKind::Circumscribed => (1.0, rotatable),
        CcdKind::Inscribed => (1.0 / rotatable, 1.0),
    };
    out.points = cube.iter().map(|p| (RunKind::Corner, p.iter().map(|v| v * corner).collect())).collect();
    for j in 0..k {
        for s in [-star, star] {
            let mut p = vec![0.0; k];
            p[j] = s;
            out.points.push((RunKind::Axial, p));
        }
    }
    out.size = corner;
    out.alpha = star / corner;
}

/// Variables that change together in each block of the Box–Behnken design.
fn blocks(k: usize) -> Result<Vec<Vec<usize>>, String> {
    match k {
        3..=5 => Ok((0..k).flat_map(|i| (i + 1..k).map(move |j| vec![i, j])).collect()),
        6 => Ok((0..6).map(|i| vec![i, (i + 1) % 6, (i + 3) % 6]).collect()),
        _ => Err("The Box–Behnken design is available for 3 to 6 variables.".into()),
    }
}

/// All differences between the corners of a regular simplex with edges of length 1.
fn doehlert(k: usize) -> Vec<Vec<f64>> {
    let mut simplex = vec![vec![0.0; k]];
    for i in 1..=k {
        simplex.push(
            (1..=k)
                .map(|j| match j.cmp(&i) {
                    std::cmp::Ordering::Less => 1.0 / ((2 * j * (j + 1)) as f64).sqrt(),
                    std::cmp::Ordering::Equal => ((i + 1) as f64 / (2 * i) as f64).sqrt(),
                    std::cmp::Ordering::Greater => 0.0,
                })
                .collect(),
        );
    }
    let mut out = Vec::new();
    for (i, a) in simplex.iter().enumerate() {
        for (_, b) in simplex.iter().enumerate().filter(|(j, _)| *j != i) {
            out.push(a.iter().zip(b).map(|(a, b)| a - b).collect());
        }
    }
    out
}

fn grid(k: usize) -> Vec<Vec<f64>> {
    (0..3usize.pow(k as u32)).map(|i| (0..k).map(|j| (i / 3usize.pow(j as u32) % 3) as f64 - 1.0).collect()).collect()
}

fn plackett_burman(k: usize) -> Vec<Vec<f64>> {
    const ROW: [f64; 11] = [1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, -1.0];
    let mut out: Vec<Vec<f64>> = (0..11).map(|i| (0..k).map(|j| ROW[(11 + j - i) % 11]).collect()).collect();
    out.push(vec![-1.0; k]);
    out
}

/// The L9 array for 3 or 4 variables, and columns of L27 for 5 or 6.
fn taguchi(k: usize) -> Vec<Vec<f64>> {
    let columns: &[[usize; 3]] = if k <= 4 {
        &[[1, 0, 0], [0, 1, 0], [1, 1, 0], [1, 2, 0]]
    } else {
        &[[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 1], [1, 1, 2], [1, 2, 1]]
    };
    let rows = if k <= 4 { 9 } else { 27 };
    (0..rows)
        .map(|i| {
            let digits = [i % 3, i / 3 % 3, i / 9];
            columns[..k].iter().map(|c| (c.iter().zip(digits).map(|(a, b)| a * b).sum::<usize>() % 3) as f64 - 1.0).collect()
        })
        .collect()
}

/// Every variable gets `n` evenly spread levels, used once each. Swaps then push the closest cases apart.
/// The random numbers always start the same, so the same choices give the same cases.
fn latin_hypercube(k: usize, n: usize) -> Vec<Vec<f64>> {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as usize % below
    };
    let mut points = vec![vec![0.0; k]; n];
    for j in 0..k {
        let mut levels: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            levels.swap(i, random(i + 1));
        }
        for (p, l) in points.iter_mut().zip(levels) {
            p[j] = (2 * l + 1) as f64 / n as f64 - 1.0;
        }
    }
    let crowding = |points: &[Vec<f64>], a: usize, b: usize| -> f64 {
        let near = |i: usize, m: usize| points[i].iter().zip(&points[m]).map(|(u, v)| (u - v).powi(2)).sum::<f64>().powi(-5);
        (0..n).filter(|m| *m != a && *m != b).map(|m| near(a, m) + near(b, m)).sum()
    };
    for _ in 0..20_000 {
        let (a, b, j) = (random(n), random(n), random(k));
        if a == b {
            continue;
        }
        let before = crowding(&points, a, b);
        let (u, v) = (points[a][j], points[b][j]);
        (points[a][j], points[b][j]) = (v, u);
        if crowding(&points, a, b) >= before {
            (points[a][j], points[b][j]) = (u, v);
        }
    }
    points
}

/// Picks the cases of the three-level grid that give the quadratic model the most information (Fedorov exchange).
/// No case is picked twice, because a simulation gives the same answer again.
fn d_optimal(k: usize, n: usize) -> Vec<Vec<f64>> {
    let candidates = grid(k);
    let terms = quadratic_terms(k);
    let p = terms.len() + 1;
    let x = DMatrix::from_fn(candidates.len(), p, |i, j| if j == 0 { 1.0 } else { term_value(&terms[j - 1], &candidates[i]) });
    let spread = |picked: &[usize]| {
        let rows = x.select_rows(picked);
        // The small ridge only matters while there are fewer cases than terms.
        let info = rows.transpose() * &rows + DMatrix::identity(p, p) * 1e-6;
        info.try_inverse().map(|inverse| &x * inverse)
    };
    let variance = |w: &DMatrix<f64>, i: usize, j: usize| w.row(i).dot(&x.row(j));
    let mut picked: Vec<usize> = Vec::new();
    while picked.len() < n {
        let Some(w) = spread(&picked) else { break };
        let mut best = (0.0, 0);
        for c in (0..candidates.len()).filter(|c| !picked.contains(c)) {
            let v = variance(&w, c, c);
            if v > best.0 * (1.0 + 1e-9) {
                best = (v, c);
            }
        }
        picked.push(best.1);
    }
    let mut w = spread(&picked);
    for _ in 0..10 {
        let mut changed = false;
        for i in 0..picked.len() {
            let Some(now) = &w else { break };
            let old = picked[i];
            let own = variance(now, old, old);
            let mut best = (1e-6, None);
            for c in (0..candidates.len()).filter(|c| !picked.contains(c)) {
                let v = variance(now, c, c);
                let gain = v - (v * own - variance(now, old, c).powi(2)) - own;
                if gain > best.0 + 1e-9 {
                    best = (gain, Some(c));
                }
            }
            if let Some(c) = best.1 {
                picked[i] = c;
                w = spread(&picked);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    picked.sort_unstable();
    picked.into_iter().map(|i| candidates[i].clone()).collect()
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
    use crate::model::{Observation, fit};

    fn factors(k: usize) -> Vec<Factor> {
        (0..k).map(|i| Factor { name: format!("x{i}"), unit: String::new(), min: 0.0, max: 10.0 }).collect()
    }
    fn spec(kind: CcdKind) -> DesignSpec {
        DesignSpec { method: Method::Ccd, kind, half: false, centers: 1, checks: 0, cases: None }
    }

    #[test]
    fn run_counts() {
        for (k, n) in [(2, 9), (3, 15), (4, 25), (5, 43), (6, 77)] {
            assert_eq!(build(&factors(k), &spec(CcdKind::Faced)).unwrap().runs.len(), n);
        }
        let half = DesignSpec { half: true, ..spec(CcdKind::Faced) };
        assert_eq!(build(&factors(5), &half).unwrap().runs.len(), 27);
        assert!(build(&factors(3), &half).is_err());
    }

    #[test]
    fn faced_and_inscribed_stay_inside_limits() {
        for kind in [CcdKind::Faced, CcdKind::Inscribed] {
            let s = DesignSpec { checks: 8, ..spec(kind) };
            let d = build(&factors(3), &s).unwrap();
            assert!(d.runs.iter().flat_map(|r| &r.x).all(|v| (0.0..=10.0).contains(v)));
        }
        let d = build(&factors(2), &spec(CcdKind::Circumscribed)).unwrap();
        assert!((d.alpha - 2f64.sqrt()).abs() < 1e-12);
        assert!(d.runs.iter().flat_map(|r| &r.x).any(|v| *v > 10.0));
    }

    const ALL: [Method; 9] = [
        Method::Ccd, Method::BoxBehnken, Method::Doehlert, Method::ThreeLevel, Method::DOptimal,
        Method::LatinHypercube, Method::TwoLevel, Method::PlackettBurman, Method::Taguchi,
    ];
    fn other(method: Method, k: usize) -> DesignSpec {
        let least = quadratic_terms(k).len() + 1;
        DesignSpec { method, cases: Some(if k == 2 { 8 } else { least + 5 }), ..spec(CcdKind::Faced) }
    }
    fn count(method: Method, k: usize) -> Option<usize> {
        build(&factors(k), &other(method, k)).ok().map(|d| d.runs.len())
    }

    #[test]
    fn published_run_counts() {
        let counts = |m| (2..=6).map(|k| count(m, k)).collect::<Vec<_>>();
        assert_eq!(counts(Method::BoxBehnken), [None, Some(13), Some(25), Some(41), Some(49)]);
        assert_eq!(counts(Method::Doehlert), [Some(7), Some(13), Some(21), Some(31), Some(43)]);
        assert_eq!(counts(Method::ThreeLevel), [Some(9), Some(27), Some(81), Some(243), None]);
        assert_eq!(counts(Method::TwoLevel), [Some(5), Some(9), Some(17), Some(33), Some(65)]);
        assert_eq!(counts(Method::PlackettBurman), [None, None, None, Some(13), Some(13)]);
        assert_eq!(counts(Method::Taguchi), [None, Some(9), Some(9), Some(27), Some(27)]);
    }

    #[test]
    fn every_method_supports_its_model_inside_the_limits() {
        for method in ALL {
            for k in 2..=6 {
                let s = DesignSpec { checks: 8, ..other(method, k) };
                let Ok(d) = build(&factors(k), &s) else { continue };
                assert!(d.runs.iter().flat_map(|r| &r.x).all(|v| (0.0..=10.0).contains(v)), "{method:?} {k}");
                let used: Vec<_> = d.runs.iter().filter(|r| r.fit).collect();
                for j in 0..k {
                    let top = used.iter().map(|r| r.coded[j]).fold(f64::MIN, f64::max);
                    assert!(if method == Method::LatinHypercube { top > 0.7 } else { (top - 1.0).abs() < 1e-12 }, "{method:?} {k}");
                }
                let mut seen: Vec<_> = used.iter().map(|r| format!("{:?}", r.x)).collect();
                seen.sort();
                seen.dedup();
                assert_eq!(seen.len(), used.len(), "{method:?} {k} repeats a case");
                let terms: Vec<_> = quadratic_terms(k)
                    .into_iter()
                    .filter(|t| match method {
                        Method::TwoLevel => !t.contains(&2),
                        Method::PlackettBurman => t.iter().sum::<u8>() == 1,
                        Method::Taguchi => t.iter().filter(|e| **e > 0).count() == 1,
                        _ => true,
                    })
                    .collect();
                let obs: Vec<_> = used.iter().enumerate().map(|(i, r)| Observation { x: r.x.clone(), y: Some((i * 7 % 5) as f64), fit: true }).collect();
                fit(&factors(k), &obs, Some(&terms)).unwrap_or_else(|e| panic!("{method:?} {k}: {e}"));
            }
        }
    }

    #[test]
    fn arrays_are_balanced() {
        for (method, k) in [(Method::PlackettBurman, 6), (Method::Taguchi, 4), (Method::Taguchi, 6), (Method::TwoLevel, 5), (Method::BoxBehnken, 6)] {
            let s = DesignSpec { half: method == Method::TwoLevel, ..other(method, k) };
            let runs = build(&factors(k), &s).unwrap().runs;
            for i in 0..k {
                assert_eq!(runs.iter().map(|r| r.coded[i]).sum::<f64>(), 0.0);
                for j in 0..i {
                    assert_eq!(runs.iter().map(|r| r.coded[i] * r.coded[j]).sum::<f64>(), 0.0, "{method:?} {i} {j}");
                }
            }
        }
    }

    #[test]
    fn latin_hypercube_uses_every_level_once() {
        let runs = build(&factors(3), &DesignSpec { cases: Some(20), ..other(Method::LatinHypercube, 3) }).unwrap().runs;
        for j in 0..3 {
            let mut levels: Vec<_> = runs.iter().map(|r| (r.x[j] * 2.0 - 0.5).round() as i32).collect();
            levels.sort();
            assert_eq!(levels, (0..20).collect::<Vec<_>>());
        }
    }

    #[test]
    fn older_studies_still_open() {
        let s: DesignSpec = serde_json::from_str(r#"{"kind":"faced","half":false,"centers":1,"checks":3}"#).unwrap();
        assert_eq!(s.method, Method::Ccd);
    }
}
