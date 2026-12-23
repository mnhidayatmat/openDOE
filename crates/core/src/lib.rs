pub mod doe;
pub mod expr;
pub mod model;
pub mod optimize;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Factor {
    pub name: String,
    #[serde(default)]
    pub unit: String,
    pub min: f64,
    pub max: f64,
}

impl Factor {
    pub fn center(&self) -> f64 {
        (self.min + self.max) / 2.0
    }
    pub fn half(&self) -> f64 {
        (self.max - self.min) / 2.0
    }
    pub fn code(&self, actual: f64) -> f64 {
        (actual - self.center()) / self.half()
    }
    pub fn decode(&self, coded: f64) -> f64 {
        self.center() + coded * self.half()
    }
}

pub fn check_factors(factors: &[Factor]) -> Result<(), String> {
    if !(2..=6).contains(&factors.len()) {
        return Err("Use 2 to 6 variables.".into());
    }
    for (i, f) in factors.iter().enumerate() {
        let name = f.name.trim();
        if name.is_empty() {
            return Err(format!("Variable {} needs a name.", i + 1));
        }
        if !f.min.is_finite() || !f.max.is_finite() || f.min >= f.max {
            return Err(format!("{name}: the minimum must be lower than the maximum."));
        }
        if factors[..i].iter().any(|g| g.name.trim().eq_ignore_ascii_case(name)) {
            return Err(format!("Two variables are both called {name}."));
        }
    }
    Ok(())
}
