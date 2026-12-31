use crate::Factor;
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use statrs::distribution::{ContinuousCDF, FisherSnedecor, StudentsT};
use std::collections::BTreeMap;

/// Exponent of each variable, so [1, 1, 0] is x1*x2 and [0, 0, 2] is x3 squared.
pub type Term = Vec<u8>;

#[derive(Clone, Debug, Deserialize)]
pub struct Observation {
    pub x: Vec<f64>,
    pub y: Option<f64>,
    #[serde(default = "yes")]
    pub fit: bool,
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize)]
pub struct Coefficient {
    pub term: Term,
    pub coded: f64,
    pub se: Option<f64>,
    pub t: Option<f64>,
    pub p: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AnovaRow {
    pub source: String,
    pub term: Option<Term>,
    pub ss: f64,
    pub df: usize,
    pub ms: Option<f64>,
    pub f: Option<f64>,
    pub p: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CasePoint {
    pub run: usize,
    pub fit: bool,
    pub actual: f64,
    pub predicted: f64,
    pub residual: f64,
    pub studentized: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Stationary {
    pub x: Vec<f64>,
    pub y: f64,
    pub kind: String,
    pub inside: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Fit {
    pub n: usize,
    pub coefficients: Vec<Coefficient>,
    pub actual: Vec<(Term, f64)>,
    pub anova: Vec<AnovaRow>,
    pub r2: Option<f64>,
    pub adj_r2: Option<f64>,
    pub pred_r2: Option<f64>,
    pub press: Option<f64>,
    pub std_dev: Option<f64>,
    pub check_rmse: Option<f64>,
    pub check_max: Option<f64>,
    pub check_n: usize,
    pub t_critical: Option<f64>,
    pub points: Vec<CasePoint>,
    pub stationary: Option<Stationary>,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub cov: DMatrix<f64>,
    #[serde(skip)]
    pub max_leverage: f64,
    #[serde(skip)]
    pub df_resid: usize,
}

pub fn quadratic_terms(k: usize) -> Vec<Term> {
    let unit = |i: usize| (0..k).map(|j| u8::from(i == j)).collect::<Term>();
    let mut out: Vec<Term> = (0..k).map(unit).collect();
    for i in 0..k {
        for j in i + 1..k {
            let mut t = unit(i);
            t[j] = 1;
            out.push(t);
        }
    }
    for i in 0..k {
        let mut t = unit(i);
        t[i] = 2;
        out.push(t);
    }
    out
}

/// Keeps the main effect of every variable that appears in a higher term.
fn with_parents(k: usize, terms: &[Term]) -> Vec<Term> {
    quadratic_terms(k)
        .into_iter()
        .filter(|t| {
            terms.contains(t)
                || (degree(t) == 1 && terms.iter().any(|u| u.iter().zip(t).any(|(a, b)| *a > 0 && *b > 0)))
        })
        .collect()
}

fn degree(t: &[u8]) -> u8 {
    t.iter().sum()
}

pub fn term_value(term: &[u8], coded: &[f64]) -> f64 {
    term.iter().zip(coded).map(|(e, x)| x.powi(*e as i32)).product()
}

pub fn term_label(term: &[u8], factors: &[Factor]) -> String {
    let parts: Vec<String> = term
        .iter()
        .zip(factors)
        .filter(|(e, _)| **e > 0)
        .map(|(e, f)| if *e == 2 { format!("{}²", f.name) } else { f.name.clone() })
        .collect();
    if parts.is_empty() { "Constant".into() } else { parts.join(" × ") }
}

impl Fit {
    fn terms(&self) -> impl Iterator<Item = &Coefficient> {
        self.coefficients.iter()
    }
    pub fn predict(&self, coded: &[f64]) -> f64 {
        self.terms().map(|c| c.coded * term_value(&c.term, coded)).sum()
    }
    pub fn leverage(&self, coded: &[f64]) -> f64 {
        let v = DVector::from_iterator(
            self.coefficients.len(),
            self.terms().map(|c| term_value(&c.term, coded)),
        );
        (v.transpose() * &self.cov * &v)[0]
    }
    /// Half-width of the 95% prediction interval.
    pub fn interval(&self, coded: &[f64]) -> Option<f64> {
        Some(self.t_critical? * self.std_dev? * (1.0 + self.leverage(coded)).sqrt())
    }
}

fn p_from_f(f: f64, d1: usize, d2: usize) -> Option<f64> {
    if !f.is_finite() || f < 0.0 || d1 == 0 || d2 == 0 {
        return None;
    }
    FisherSnedecor::new(d1 as f64, d2 as f64).ok().map(|d| d.sf(f))
}

pub fn fit(factors: &[Factor], obs: &[Observation], terms: Option<&[Term]>) -> Result<Fit, String> {
    crate::check_factors(factors)?;
    let k = factors.len();
    if obs.iter().any(|o| o.x.len() != k) {
        return Err("A case has the wrong number of variables.".into());
    }
    let terms = match terms {
        Some(t) => with_parents(k, t),
        None => quadratic_terms(k),
    };
    if terms.is_empty() {
        return Err("Keep at least one term in the model.".into());
    }
    let code = |x: &[f64]| -> Vec<f64> { x.iter().zip(factors).map(|(v, f)| f.code(*v)).collect() };
    let used: Vec<(usize, Vec<f64>, f64)> = obs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.fit)
        .filter_map(|(i, o)| o.y.filter(|y| y.is_finite()).map(|y| (i, code(&o.x), y)))
        .collect();
    let (n, p) = (used.len(), terms.len() + 1);
    if n < p {
        return Err(format!("This model needs at least {p} finished cases; {n} have results so far."));
    }

    let x = DMatrix::from_fn(n, p, |i, j| if j == 0 { 1.0 } else { term_value(&terms[j - 1], &used[i].1) });
    let y = DVector::from_iterator(n, used.iter().map(|u| u.2));
    let sv = x.clone().svd(false, false).singular_values;
    if sv.min() <= sv.max() * 1e-9 {
        return Err("The finished cases can't separate all the model terms yet. Add more results or remove terms.".into());
    }
    let qr = x.clone().qr();
    let r_inv = qr.r().try_inverse().ok_or("The model could not be solved.")?;
    let cov = &r_inv * r_inv.transpose();
    let beta = &r_inv * (qr.q().transpose() * &y);

    let fitted = &x * &beta;
    let resid = &y - &fitted;
    let mean = y.mean();
    let ss_total: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
    let scale = y.iter().map(|v| v * v).sum::<f64>().max(f64::MIN_POSITIVE);
    let mut ss_res = resid.norm_squared();
    if ss_res < scale * 1e-24 {
        ss_res = 0.0;
    }
    let ss_model = (ss_total - ss_res).max(0.0);
    let df_res = n - p;
    let varies = ss_total > scale * 1e-24;
    let mse = (df_res > 0).then(|| ss_res / df_res as f64);
    let usable_mse = mse.filter(|m| *m > 0.0);
    let std_dev = mse.map(f64::sqrt);
    let t_dist = (df_res > 0).then(|| StudentsT::new(0.0, 1.0, df_res as f64).unwrap());
    let t_critical = t_dist.as_ref().map(|d| d.inverse_cdf(0.975));

    let coefficients: Vec<Coefficient> = (0..p)
        .map(|j| {
            let se = usable_mse.map(|m| (m * cov[(j, j)]).sqrt());
            let t = se.map(|s| beta[j] / s);
            Coefficient {
                term: if j == 0 { vec![0; k] } else { terms[j - 1].clone() },
                coded: beta[j],
                se,
                t,
                p: t.zip(t_dist.as_ref()).map(|(t, d)| 2.0 * d.sf(t.abs())),
            }
        })
        .collect();

    let test = |ss: f64, df: usize, ms_err: Option<f64>, df_err: usize| {
        let f = ms_err.filter(|m| *m > 0.0).map(|m| ss / df as f64 / m);
        (f, f.and_then(|f| p_from_f(f, df, df_err)))
    };
    let make = |source: String, term: Option<Term>, ss: f64, df: usize, fp: (Option<f64>, Option<f64>)| AnovaRow {
        source, term, ss, df, ms: (df > 0).then(|| ss / df as f64), f: fp.0, p: fp.1,
    };
    let mut anova = vec![make("Model".into(), None, ss_model, p - 1, test(ss_model, p - 1, usable_mse, df_res))];
    for (j, t) in terms.iter().enumerate() {
        let ss = beta[j + 1].powi(2) / cov[(j + 1, j + 1)];
        anova.push(make(term_label(t, factors), Some(t.clone()), ss, 1, test(ss, 1, usable_mse, df_res)));
    }
    anova.push(make("Residual".into(), None, ss_res, df_res, (None, None)));

    let mut notes = Vec::new();
    let mut groups: BTreeMap<Vec<i64>, Vec<f64>> = BTreeMap::new();
    for (_, c, v) in &used {
        groups.entry(c.iter().map(|v| (v * 1e6).round() as i64).collect()).or_default().push(*v);
    }
    let df_pe = n - groups.len();
    if df_pe > 0 {
        let ss_pe: f64 = groups
            .values()
            .map(|g| {
                let m = g.iter().sum::<f64>() / g.len() as f64;
                g.iter().map(|v| (v - m).powi(2)).sum::<f64>()
            })
            .sum();
        if ss_pe <= scale * 1e-20 {
            notes.push("Repeated cases gave identical results, so lack of fit can't be tested. This is normal for simulations.".into());
        } else if df_res > df_pe {
            let df_lof = df_res - df_pe;
            let ss_lof = (ss_res - ss_pe).max(0.0);
            anova.push(make("Lack of fit".into(), None, ss_lof, df_lof, test(ss_lof, df_lof, Some(ss_pe / df_pe as f64), df_pe)));
            anova.push(make("Pure error".into(), None, ss_pe, df_pe, (None, None)));
        }
    }
    anova.push(make("Total".into(), None, ss_total, n - 1, (None, None)));
    if let Some(last) = anova.last_mut() {
        last.ms = None;
    }

    let lev: Vec<f64> = (0..n).map(|i| (x.row(i) * &cov * x.row(i).transpose())[0]).collect();
    let press = lev
        .iter()
        .all(|h| *h < 1.0 - 1e-9)
        .then(|| resid.iter().zip(&lev).map(|(e, h)| (e / (1.0 - h)).powi(2)).sum::<f64>());
    if df_res == 0 {
        notes.push("There are no spare cases, so the fit passes through every point and its quality can't be judged.".into());
    }
    if !varies {
        notes.push("All results are the same, so no variable has an effect to analyse.".into());
    }

    let mut out = Fit {
        n,
        actual: to_actual(factors, &coefficients),
        coefficients,
        anova,
        r2: varies.then(|| 1.0 - ss_res / ss_total),
        adj_r2: mse.filter(|_| varies).map(|m| 1.0 - m / (ss_total / (n - 1) as f64)),
        pred_r2: press.filter(|_| varies).map(|s| 1.0 - s / ss_total),
        press,
        std_dev,
        check_rmse: None,
        check_max: None,
        check_n: 0,
        t_critical,
        points: Vec::new(),
        stationary: None,
        notes,
        cov,
        max_leverage: lev.iter().cloned().fold(0.0, f64::max),
        df_resid: df_res,
    };
    out.points = used
        .iter()
        .enumerate()
        .map(|(i, (run, _, v))| CasePoint {
            run: *run,
            fit: true,
            actual: *v,
            predicted: fitted[i],
            residual: resid[i],
            studentized: std_dev.filter(|s| *s > 0.0 && lev[i] < 1.0 - 1e-9).map(|s| resid[i] / (s * (1.0 - lev[i]).sqrt())),
        })
        .collect();
    let mut errors = Vec::new();
    for (run, o) in obs.iter().enumerate().filter(|(_, o)| !o.fit) {
        if let Some(v) = o.y.filter(|y| y.is_finite()) {
            let predicted = out.predict(&code(&o.x));
            errors.push(v - predicted);
            out.points.push(CasePoint { run, fit: false, actual: v, predicted, residual: v - predicted, studentized: None });
        }
    }
    if !errors.is_empty() {
        out.check_n = errors.len();
        out.check_rmse = Some((errors.iter().map(|e| e * e).sum::<f64>() / errors.len() as f64).sqrt());
        out.check_max = Some(errors.iter().fold(0.0, |a: f64, e| a.max(e.abs())));
    }
    out.stationary = stationary(factors, &out);
    Ok(out)
}

/// Starts from the given terms, or the full quadratic model. Removes the weakest term (p above the limit) one at a time, keeping main effects that higher terms need.
pub fn reduce(factors: &[Factor], obs: &[Observation], start: Option<&[Term]>, limit: f64) -> Result<Vec<Term>, String> {
    let mut terms = start.map_or_else(|| quadratic_terms(factors.len()), |t| with_parents(factors.len(), t));
    loop {
        let f = fit(factors, obs, Some(&terms))?;
        let worst = f
            .coefficients
            .iter()
            .skip(1)
            .filter(|c| {
                degree(&c.term) > 1
                    || !terms.iter().any(|t| degree(t) > 1 && t.iter().zip(&c.term).any(|(a, b)| *a > 0 && *b > 0))
            })
            .filter_map(|c| c.p.map(|p| (p, c.term.clone())))
            .filter(|(p, _)| *p > limit)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match worst {
            Some((_, t)) if terms.len() > 1 => terms.retain(|u| *u != t),
            _ => return Ok(terms),
        }
    }
}

fn to_actual(factors: &[Factor], coefs: &[Coefficient]) -> Vec<(Term, f64)> {
    let k = factors.len();
    let mut out: BTreeMap<Term, f64> = BTreeMap::new();
    for c in coefs {
        let mut poly: Vec<(Term, f64)> = vec![(vec![0; k], c.coded)];
        for (i, e) in c.term.iter().enumerate() {
            let (a, b) = (1.0 / factors[i].half(), -factors[i].center() / factors[i].half());
            for _ in 0..*e {
                poly = poly
                    .into_iter()
                    .flat_map(|(t, v)| {
                        let mut up = t.clone();
                        up[i] += 1;
                        [(up, v * a), (t, v * b)]
                    })
                    .collect();
            }
        }
        for (t, v) in poly {
            *out.entry(t).or_default() += v;
        }
    }
    let mut order = vec![vec![0; k]];
    order.extend(quadratic_terms(k));
    order.into_iter().filter_map(|t| out.get(&t).map(|v| (t.clone(), *v))).collect()
}

fn stationary(factors: &[Factor], f: &Fit) -> Option<Stationary> {
    let k = factors.len();
    let mut b = DVector::zeros(k);
    let mut m = DMatrix::zeros(k, k);
    for c in &f.coefficients {
        let idx: Vec<usize> = (0..k).filter(|i| c.term[*i] > 0).collect();
        match (degree(&c.term), idx.as_slice()) {
            (1, [i]) => b[*i] = c.coded,
            (2, [i]) => m[(*i, *i)] = c.coded,
            (2, [i, j]) => {
                m[(*i, *j)] = c.coded / 2.0;
                m[(*j, *i)] = c.coded / 2.0;
            }
            _ => {}
        }
    }
    let eig = m.clone().symmetric_eigenvalues();
    let big = eig.amax();
    if big == 0.0 || eig.iter().any(|e| e.abs() < big * 1e-6) {
        return None;
    }
    let x = m.lu().solve(&(b * -0.5))?;
    let coded: Vec<f64> = x.iter().cloned().collect();
    let kind = if eig.iter().all(|e| *e < 0.0) {
        "peak"
    } else if eig.iter().all(|e| *e > 0.0) {
        "valley"
    } else {
        "saddle"
    };
    Some(Stationary {
        y: f.predict(&coded),
        inside: coded.iter().all(|c| c.abs() <= 1.0 + 1e-9),
        x: coded.iter().zip(factors).map(|(c, f)| f.decode(*c)).collect(),
        kind: kind.into(),
    })
}
