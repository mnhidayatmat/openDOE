//! Small formulas such as `0.5 * Wind_speed * cosd(Louvre_angle)`.

/// The name a variable has inside formulas: letters, digits and single underscores.
pub fn ident(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    if out.starts_with(|c: char| c.is_ascii_digit()) { format!("v_{out}") } else { out }
}

/// Named values for formulas. Remembers which names were used.
pub struct Scope<'a> {
    names: &'a [(String, f64)],
    pub used: Vec<bool>,
}

impl<'a> Scope<'a> {
    pub fn new(names: &'a [(String, f64)]) -> Self {
        Scope { names, used: vec![false; names.len()] }
    }

    pub fn eval(&mut self, text: &str) -> Result<f64, String> {
        let mut p = Parser { rest: text, scope: self, depth: 0 };
        let v = p.sum()?;
        p.skip();
        if let Some(c) = p.rest.chars().next() {
            return Err(format!("The formula \"{}\" has an unexpected \"{c}\".", text.trim()));
        }
        if !v.is_finite() {
            return Err(format!("The formula \"{}\" doesn't give a number.", text.trim()));
        }
        Ok(v)
    }
}

struct Parser<'t, 's, 'a> {
    rest: &'t str,
    scope: &'s mut Scope<'a>,
    depth: usize,
}

impl Parser<'_, '_, '_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
    }
    fn take(&mut self, c: char) -> bool {
        self.skip();
        match self.rest.strip_prefix(c) {
            Some(r) => {
                self.rest = r;
                true
            }
            None => false,
        }
    }
    fn split(&mut self, at: usize) -> String {
        let (a, b) = self.rest.split_at(at);
        self.rest = b;
        a.to_string()
    }

    fn sum(&mut self) -> Result<f64, String> {
        self.depth += 1;
        if self.depth > 60 {
            return Err("The formula has too many brackets.".into());
        }
        let mut v = self.product()?;
        loop {
            if self.take('+') {
                v += self.product()?;
            } else if self.take('-') {
                v -= self.product()?;
            } else {
                self.depth -= 1;
                return Ok(v);
            }
        }
    }
    fn product(&mut self) -> Result<f64, String> {
        let mut v = self.signed()?;
        loop {
            if self.take('*') {
                v *= self.signed()?;
            } else if self.take('/') {
                v /= self.signed()?;
            } else {
                return Ok(v);
            }
        }
    }
    fn signed(&mut self) -> Result<f64, String> {
        let mut sign = 1.0;
        loop {
            if self.take('-') {
                sign = -sign;
            } else if !self.take('+') {
                return Ok(sign * self.power()?);
            }
        }
    }
    fn power(&mut self) -> Result<f64, String> {
        let base = self.atom()?;
        if !self.take('^') {
            return Ok(base);
        }
        self.depth += 1;
        if self.depth > 60 {
            return Err("The formula has too many powers.".into());
        }
        let v = base.powf(self.signed()?);
        self.depth -= 1;
        Ok(v)
    }
    fn atom(&mut self) -> Result<f64, String> {
        if self.take('(') {
            let v = self.sum()?;
            return if self.take(')') { Ok(v) } else { Err("The formula is missing a closing bracket.".into()) };
        }
        self.skip();
        let Some(first) = self.rest.chars().next() else { return Err("The formula is not finished.".into()) };
        if first.is_ascii_digit() || first == '.' {
            let b = self.rest.as_bytes();
            let digits = |mut i: usize| {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                i
            };
            let mut end = digits(0);
            if b.get(end) == Some(&b'.') {
                end = digits(end + 1);
            }
            if matches!(b.get(end), Some(b'e' | b'E')) {
                let from = end + 1 + usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
                if digits(from) > from {
                    end = digits(from);
                }
            }
            let text = self.split(end);
            return text.parse().map_err(|_| format!("\"{text}\" is not a number."));
        }
        let end = self.rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(self.rest.len());
        if end == 0 {
            return Err(format!("The formula has an unexpected \"{first}\"."));
        }
        let name = self.split(end);
        if self.take('(') {
            let mut args = vec![self.sum()?];
            while self.take(',') {
                args.push(self.sum()?);
            }
            if !self.take(')') {
                return Err("The formula is missing a closing bracket.".into());
            }
            return call(&name, &args);
        }
        let low = name.to_lowercase();
        if let Some(i) = self.scope.names.iter().position(|(n, _)| n.to_lowercase() == low) {
            self.scope.used[i] = true;
            return Ok(self.scope.names[i].1);
        }
        if low == "pi" {
            return Ok(std::f64::consts::PI);
        }
        let known: Vec<_> = self.scope.names.iter().map(|(n, _)| n.as_str()).collect();
        Err(format!("\"{name}\" is not a known name. You can use: {}.", known.join(", ")))
    }
}

fn call(name: &str, args: &[f64]) -> Result<f64, String> {
    Ok(match (name.to_lowercase().as_str(), args) {
        ("sin", [a]) => a.sin(),
        ("cos", [a]) => a.cos(),
        ("tan", [a]) => a.tan(),
        ("sind", [a]) => a.to_radians().sin(),
        ("cosd", [a]) => a.to_radians().cos(),
        ("tand", [a]) => a.to_radians().tan(),
        ("sqrt", [a]) => a.sqrt(),
        ("abs", [a]) => a.abs(),
        ("exp", [a]) => a.exp(),
        ("ln", [a]) => a.ln(),
        ("round", [a]) => a.round(),
        ("min", [a, b]) => a.min(*b),
        ("max", [a, b]) => a.max(*b),
        _ => return Err(format!("\"{name}\" with {} value(s) is not a known function.", args.len())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas() {
        let names = vec![("Wind_speed".to_string(), 4.0), ("Angle".to_string(), 60.0)];
        let mut s = Scope::new(&names);
        for (text, want) in [
            ("1 + 2 * 3", 7.0),
            ("-2^2", -4.0),
            ("2^3^2", 512.0),
            ("2^-1", 0.5),
            ("8/4/2", 1.0),
            ("1.5e-3*2", 0.003),
            ("(1+2)*3 - -1", 10.0),
            ("max(1, 2) + min(3,4)", 5.0),
            ("wind_speed", 4.0),
        ] {
            assert!((s.eval(text).unwrap() - want).abs() < 1e-12, "{text}");
        }
        assert_eq!(s.used, [true, false]);
        assert!((s.eval("Wind_speed * cosd(Angle)").unwrap() - 2.0).abs() < 1e-12);
        for bad in ["", "1 +", "2 3", "(1", "nope", "sqrt(-1)", "1/0", "sin(1,2)", "3 $"] {
            assert!(s.eval(bad).is_err(), "{bad}");
        }
        assert!(s.eval(&"(".repeat(100_000)).is_err());
        assert!(s.eval(&"2^".repeat(100_000)).is_err());
    }

    #[test]
    fn names() {
        assert_eq!(ident(" Opening width "), "Opening_width");
        assert_eq!(ident("ΔP (total)"), "ΔP_total");
        assert_eq!(ident("2nd inlet"), "v_2nd_inlet");
    }
}
