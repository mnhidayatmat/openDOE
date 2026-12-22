use crate::Factor;
use crate::doe::{PRIMES, halton};
use crate::model::Fit;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Aim {
    Maximize,
    Minimize,
    Target,
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Goal {
    pub aim: Aim,
    #[serde(default)]
    pub target: Option<f64>,
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
    #[serde(default = "one")]
    pub weight: f64,
    #[serde(default = "one")]
    pub importance: f64,
    #[serde(default)]
    pub limit_min: Option<f64>,
    #[serde(default)]
    pub limit_max: Option<f64>,
}
fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug)]
struct Scored {
    aim: Aim,
    low: f64,
    high: f64,
    target: f64,
    range: f64,
    goal: Goal,
}

impl Scored {
    fn ramp(&self, y: f64) -> f64 {
        match self.aim {
            Aim::Maximize => (y - self.low) / (self.high - self.low),
            Aim::Minimize => (self.high - y) / (self.high - self.low),
            Aim::Target if y <= self.target => (y - self.low) / (self.target - self.low),
            Aim::Target => (self.high - y) / (self.high - self.target),
            Aim::None => 1.0,
        }
    }
    fn desirability(&self, y: f64) -> f64 {
        self.ramp(y).clamp(0.0, 1.0).powf(self.goal.weight)
    }
    fn violation(&self, y: f64) -> f64 {
        let under = self.goal.limit_min.map_or(0.0, |l| (l - y).max(0.0));
        let over = self.goal.limit_max.map_or(0.0, |l| (y - l).max(0.0));
        (under + over) / self.range
    }
}

pub struct Problem<'a> {
    factors: &'a [Factor],
    fits: &'a [Fit],
    goals: Vec<Scored>,
    fixed: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ResponseAtPoint {
    pub predicted: f64,
    pub interval: Option<f64>,
    pub desirability: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Solution {
    pub x: Vec<f64>,
    pub desirability: f64,
    pub feasible: bool,
    pub extrapolated: bool,
    pub responses: Vec<ResponseAtPoint>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Optimum {
    pub solutions: Vec<Solution>,
    pub ranges: Vec<(f64, f64)>,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

fn starts(k: usize, fixed: &[Option<f64>], n: usize) -> Vec<Vec<f64>> {
    let mut pts: Vec<Vec<f64>> = (0..1usize << k)
        .map(|i| (0..k).map(|j| if i >> j & 1 == 1 { 1.0 } else { -1.0 }).collect())
        .collect();
    pts.push(vec![0.0; k]);
    pts.extend((1..=n).map(|i| (0..k).map(|j| 2.0 * halton(i, PRIMES[j]) - 1.0).collect()));
    for p in &mut pts {
        for (v, f) in p.iter_mut().zip(fixed) {
            if let Some(f) = f {
                *v = *f;
            }
        }
    }
    pts
}

fn climb(mut x: Vec<f64>, free: &[usize], score: &dyn Fn(&[f64]) -> f64, rng: &mut Rng) -> (Vec<f64>, f64) {
    let mut best = score(&x);
    let mut step = 0.3;
    for _ in 0..2000 {
        if step < 1e-7 || free.is_empty() {
            break;
        }
        let mut dirs: Vec<Vec<f64>> = Vec::new();
        for i in 0..free.len() {
            for s in [-1.0, 1.0] {
                let mut d = vec![0.0; free.len()];
                d[i] = s;
                dirs.push(d);
            }
        }
        dirs.extend((0..4 * free.len()).map(|_| free.iter().map(|_| rng.next()).collect()));
        let mut moved = false;
        for d in dirs {
            let mut c = x.clone();
            for (j, i) in free.iter().enumerate() {
                c[*i] = (c[*i] + step * d[j]).clamp(-1.0, 1.0);
            }
            let s = score(&c);
            if s > best {
                best = s;
                x = c;
                moved = true;
            }
        }
        step *= if moved { 1.2 } else { 0.5 };
    }
    (x, best)
}

fn search(k: usize, fixed: &[Option<f64>], keep: usize, score: &dyn Fn(&[f64]) -> f64) -> Vec<(Vec<f64>, f64)> {
    let free: Vec<usize> = (0..k).filter(|i| fixed[*i].is_none()).collect();
    let mut pts: Vec<(Vec<f64>, f64)> = starts(k, fixed, 1500).into_iter().map(|p| { let s = score(&p); (p, s) }).collect();
    pts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut picked: Vec<Vec<f64>> = Vec::new();
    for (p, _) in pts {
        if picked.iter().all(|q| distance(q, &p) > 0.15) {
            picked.push(p);
        }
        if picked.len() == keep {
            break;
        }
    }
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut found: Vec<_> = picked.into_iter().map(|p| climb(p, &free, score, &mut rng)).collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

impl<'a> Problem<'a> {
    /// `fixed` holds actual values for variables that must not change.
    pub fn new(factors: &'a [Factor], fits: &'a [Fit], goals: &[Goal], fixed: &[Option<f64>]) -> Result<Self, String> {
        let k = factors.len();
        if fits.len() != goals.len() || fixed.len() != k {
            return Err("The goals don't match the project.".into());
        }
        if goals.iter().all(|g| g.aim == Aim::None) {
            return Err("Choose a goal for at least one result.".into());
        }
        let mut coded = Vec::new();
        for (v, f) in fixed.iter().zip(factors) {
            coded.push(match v {
                Some(v) if *v < f.min || *v > f.max => {
                    return Err(format!("The fixed value for {} is outside its limits.", f.name));
                }
                Some(v) => Some(f.code(*v)),
                None => None,
            });
        }
        let mut scored = Vec::new();
        for (fit, g) in fits.iter().zip(goals) {
            let hi = search(k, &coded, 8, &|x| fit.predict(x))[0].1;
            let lo = -search(k, &coded, 8, &|x| -fit.predict(x))[0].1;
            let range = if hi - lo > 1e-12 * hi.abs().max(1.0) { hi - lo } else { hi.abs().max(1.0) };
            let (mut low, mut high) = (g.low.unwrap_or(lo), g.high.unwrap_or(hi));
            let mut target = 0.0;
            if !(g.weight > 0.0 && g.importance > 0.0) {
                return Err("Weight and importance must be above zero.".into());
            }
            if let (Some(a), Some(b)) = (g.limit_min, g.limit_max) {
                if a > b {
                    return Err("A lower limit is above its upper limit.".into());
                }
            }
            if g.aim == Aim::Target {
                target = g.target.ok_or("Enter the target value.")?;
                low = g.low.unwrap_or_else(|| lo.min(target - range * 0.5));
                high = g.high.unwrap_or_else(|| hi.max(target + range * 0.5));
                if !(low < target && target < high) {
                    return Err("The target must be between its lowest and highest acceptable values.".into());
                }
            } else if g.aim != Aim::None && high <= low {
                if g.low.is_none() && g.high.is_none() {
                    high = low + range;
                } else if g.low.is_none() {
                    low = high - range;
                } else if g.high.is_none() {
                    high = low + range;
                } else {
                    return Err("The lowest acceptable value must be below the highest.".into());
                }
            }
            scored.push(Scored { aim: g.aim, low, high, target, range, goal: g.clone() });
        }
        Ok(Self { factors, fits, goals: scored, fixed: coded })
    }

    pub fn overall(&self, coded: &[f64]) -> (f64, f64) {
        let (mut log, mut weight, mut violation) = (0.0, 0.0, 0.0);
        for (fit, g) in self.fits.iter().zip(&self.goals) {
            let y = fit.predict(coded);
            violation += g.violation(y);
            if g.aim != Aim::None {
                log += g.goal.importance * g.desirability(y).ln();
                weight += g.goal.importance;
            }
        }
        ((log / weight).exp(), violation)
    }

    fn score(&self, coded: &[f64]) -> f64 {
        let (d, violation) = self.overall(coded);
        if violation > 1e-9 {
            return -1.0 - violation;
        }
        let tie: f64 = self
            .fits
            .iter()
            .zip(&self.goals)
            .filter(|(_, g)| g.aim != Aim::None)
            .map(|(f, g)| g.ramp(f.predict(coded)).clamp(-1e3, 1e3))
            .sum();
        d + 1e-6 * tie / self.goals.len() as f64
    }

    pub fn solution(&self, coded: &[f64]) -> Solution {
        let (d, violation) = self.overall(coded);
        Solution {
            x: coded.iter().zip(self.factors).map(|(c, f)| f.decode(*c)).collect(),
            desirability: d,
            feasible: violation <= 1e-9,
            extrapolated: self.fits.iter().any(|f| f.leverage(coded) > f.max_leverage * (1.0 + 1e-9)),
            responses: self
                .fits
                .iter()
                .zip(&self.goals)
                .map(|(f, g)| {
                    let y = f.predict(coded);
                    ResponseAtPoint {
                        predicted: y,
                        interval: f.interval(coded),
                        desirability: (g.aim != Aim::None).then(|| g.desirability(y)),
                    }
                })
                .collect(),
        }
    }

    pub fn solve(&self) -> Optimum {
        let found = search(self.factors.len(), &self.fixed, 40, &|x| self.score(x));
        let mut distinct: Vec<Vec<f64>> = Vec::new();
        for (x, _) in found {
            if distinct.iter().all(|d| distance(d, &x) > 0.2) {
                distinct.push(x);
            }
            if distinct.len() == 5 {
                break;
            }
        }
        Optimum {
            solutions: distinct.iter().map(|x| self.solution(x)).collect(),
            ranges: self.goals.iter().map(|g| (g.low, g.high)).collect(),
        }
    }
}
