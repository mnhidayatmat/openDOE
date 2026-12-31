//! Checks against the chemical process yield example in D. C. Montgomery,
//! Design and Analysis of Experiments (response surface chapter).
use opendoe_core::Factor;
use opendoe_core::model::{Observation, fit, quadratic_terms, reduce};
use opendoe_core::optimize::{Aim, Goal, Problem};

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not within {tol} of {b}");
}

fn factors() -> Vec<Factor> {
    vec![
        Factor { name: "Time".into(), unit: "min".into(), min: 80.0, max: 90.0 },
        Factor { name: "Temperature".into(), unit: "F".into(), min: 170.0, max: 180.0 },
    ]
}

fn yield_data() -> Vec<Observation> {
    let a = 2f64.sqrt();
    [
        (-1.0, -1.0, 76.5), (-1.0, 1.0, 77.0), (1.0, -1.0, 78.0), (1.0, 1.0, 79.5),
        (0.0, 0.0, 79.9), (0.0, 0.0, 80.3), (0.0, 0.0, 80.0), (0.0, 0.0, 79.7), (0.0, 0.0, 79.8),
        (a, 0.0, 78.4), (-a, 0.0, 75.6), (0.0, a, 78.5), (0.0, -a, 77.0),
    ]
    .iter()
    .map(|(p, q, y)| Observation { x: vec![85.0 + 5.0 * p, 175.0 + 5.0 * q], y: Some(*y), fit: true })
    .collect()
}

#[test]
fn matches_published_yield_example() {
    let f = fit(&factors(), &yield_data(), None).unwrap();
    let want = [79.94, 0.995, 0.515, 0.25, -1.376, -1.001];
    for (c, w) in f.coefficients.iter().zip(want) {
        close(c.coded, w, 0.001);
    }
    let row = |s: &str| f.anova.iter().find(|r| r.source == s).unwrap();
    close(row("Model").ss, 28.25, 0.01);
    close(row("Residual").ss, 0.50, 0.005);
    close(row("Lack of fit").ss, 0.28, 0.005);
    close(row("Pure error").ss, 0.21, 0.005);
    close(row("Total").ss, 28.74, 0.01);
    close(f.r2.unwrap(), 0.9827, 0.0005);
    close(f.pred_r2.unwrap(), 0.9184, 0.001);
    let s = f.stationary.as_ref().unwrap();
    assert_eq!(s.kind, "peak");
    close(s.x[0], 86.95, 0.02);
    close(s.x[1], 176.53, 0.02);
    close(s.y, 80.21, 0.01);
}

#[test]
fn actual_equation_equals_coded_equation() {
    let (fs, data) = (factors(), yield_data());
    let f = fit(&fs, &data, None).unwrap();
    let x = [83.2f64, 178.1];
    let actual: f64 = f.actual.iter().map(|(t, c)| c * x[0].powi(t[0].into()) * x[1].powi(t[1].into())).sum();
    close(actual, f.predict(&[fs[0].code(x[0]), fs[1].code(x[1])]), 1e-8);
}

#[test]
fn optimizer_finds_the_published_peak_and_respects_limits() {
    let fs = factors();
    let fits = [fit(&fs, &yield_data(), None).unwrap()];
    let goal = Goal { aim: Aim::Maximize, target: None, low: None, high: None, weight: 1.0, importance: 1.0, limit_min: None, limit_max: None };
    let best = &Problem::new(&fs, &fits, &[goal.clone()], &[None, None]).unwrap().solve().solutions[0];
    close(best.x[0], 86.95, 0.02);
    close(best.x[1], 176.53, 0.02);
    close(best.desirability, 1.0, 1e-6);

    let capped = Goal { limit_max: Some(79.0), ..goal.clone() };
    let p = Problem::new(&fs, &fits, &[capped], &[None, None]).unwrap();
    let s = &p.solve().solutions[0];
    assert!(s.feasible);
    close(s.responses[0].predicted, 79.0, 1e-3);

    let impossible = Goal { limit_min: Some(200.0), ..goal.clone() };
    assert!(!Problem::new(&fs, &fits, &[impossible], &[None, None]).unwrap().solve().solutions[0].feasible);

    let fixed = &Problem::new(&fs, &fits, &[goal], &[Some(82.0), None]).unwrap().solve().solutions[0];
    close(fixed.x[0], 82.0, 1e-9);
}

/// Two competing results with a limit: the search must do at least as well as a fine grid.
#[test]
fn competing_goals_beat_a_dense_grid() {
    let fs = factors();
    let grid: Vec<Observation> = yield_data();
    let second: Vec<Observation> = grid.iter().map(|o| {
        let (a, b) = (fs[0].code(o.x[0]), fs[1].code(o.x[1]));
        Observation { x: o.x.clone(), y: Some(10.0 + 4.0 * a + 3.0 * b + a * b), fit: true }
    }).collect();
    let fits = [fit(&fs, &grid, None).unwrap(), fit(&fs, &second, None).unwrap()];
    let g = |aim, limit_max| Goal { aim, target: None, low: None, high: None, weight: 1.0, importance: 1.0, limit_min: None, limit_max };
    let p = Problem::new(&fs, &fits, &[g(Aim::Maximize, None), g(Aim::Minimize, Some(8.0))], &[None, None]).unwrap();
    let best = p.solve().solutions[0].desirability;
    let mut top: f64 = 0.0;
    for i in 0..=400 {
        for j in 0..=400 {
            let (d, v) = p.overall(&[i as f64 / 200.0 - 1.0, j as f64 / 200.0 - 1.0]);
            if v <= 1e-9 { top = top.max(d); }
        }
    }
    assert!(best >= top - 1e-6, "{best} < {top}");
}

#[test]
fn simulation_cases() {
    let fs = factors();
    let mut data = yield_data();
    for o in &mut data {
        let (a, b) = (fs[0].code(o.x[0]), fs[1].code(o.x[1]));
        o.y = Some(5.0 + 2.0 * a - b * b);
    }
    data.push(Observation { x: vec![86.0, 176.0], y: Some(6.0), fit: false });
    let f = fit(&fs, &data, None).unwrap();
    assert_eq!((f.n, f.check_n), (13, 1));
    assert!(f.notes.iter().any(|n| n.contains("identical")));
    assert!(f.anova.iter().all(|r| r.source != "Lack of fit"));

    data.truncate(5);
    assert!(fit(&fs, &data, None).unwrap_err().contains("at least 6"));
}

#[test]
fn reduction_keeps_needed_main_effects() {
    let terms = reduce(&factors(), &yield_data(), None, 0.1).unwrap();
    assert_eq!(terms.len(), 4);
    assert!(!terms.contains(&vec![1, 1]));
    assert_eq!(quadratic_terms(2).len(), 5);
}
