//! Links a study to a simulation case: fills the variables in, writes the run scripts and reads the results.

use opendoe_core::Factor;
use opendoe_core::expr::{Scope, ident};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const STATE: &str = "openDOE-case.json";
pub const LOG: &str = "openDOE-log.txt";
pub const EXIT: &str = "openDOE-exit.txt";
const TEXT_LIMIT: u64 = 2 * 1024 * 1024;
const RESULT_LIMIT: u64 = 300 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Solver {
    OpenFoam,
    OpenFlow,
    ScFlow,
}

/// One number in a case file that a formula replaces.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub file: String,
    pub line: usize,
    /// Position among the numbers on that line.
    pub index: usize,
    pub old: String,
    pub expr: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Read {
    #[default]
    Table,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasureKind {
    /// Area-weighted average of a field on a region.
    Average,
    /// Mass-flow-weighted average of a field on a region.
    FlowAverage,
    FlowRate,
    /// One component of the force on a region; the field is x, y or z.
    Force,
}

/// A result that openDOE measures itself with openflow-post, so nobody has to write the command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub kind: MeasureKind,
    #[serde(default)]
    pub field: String,
    pub region: String,
}

impl Measure {
    fn args(&self, force: &str) -> String {
        let region = format!("\"{}\"", self.region);
        match self.kind {
            MeasureKind::Average => format!("--average {region} {}", self.field),
            MeasureKind::FlowAverage => format!("--flow-average {region} {}", self.field),
            MeasureKind::FlowRate => format!("--flow-rate {region}"),
            MeasureKind::Force => format!("--force {region}{force}"),
        }
    }
    /// The text before the number in the report, and which number after it.
    fn find(&self) -> (String, usize) {
        let (field, region) = (&self.field, &self.region);
        match self.kind {
            // The leading spaces keep the flow-weighted line from matching.
            MeasureKind::Average => (format!("  average of '{field}' on '{region}':"), 1),
            MeasureKind::FlowAverage => (format!("flow-weighted average of '{field}' on '{region}':"), 1),
            MeasureKind::FlowRate => (format!("flow rate through '{region}':"), 1),
            // rho and mu come first, then the pressure, viscous and total vectors.
            MeasureKind::Force => (format!("force on '{region}'"), 9 + ["x", "y", "z"].iter().position(|a| a == field).unwrap_or(0)),
        }
    }
}

pub const REPORT: &str = "openDOE-report.txt";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Output {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<Measure>,
    pub file: String,
    #[serde(default)]
    pub read: Read,
    /// Column of a table, or which number after the text; from 1.
    pub column: usize,
    /// Mean of this many last rows.
    #[serde(default)]
    pub rows: usize,
    #[serde(default)]
    pub find: String,
    /// Formula applied to the number, called `value`.
    #[serde(default)]
    pub convert: String,
}

impl Output {
    /// A measured result is read from openDOE's own report.
    fn resolved(&self) -> Output {
        match &self.measure {
            None => self.clone(),
            Some(m) => {
                let (find, column) = m.find();
                Output { measure: None, file: REPORT.into(), read: Read::Text, column, rows: 1, find, convert: self.convert.clone() }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    pub solver: Solver,
    pub template: String,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub run: String,
    #[serde(default)]
    pub after: String,
    #[serde(default)]
    pub remote: bool,
    #[serde(default)]
    pub parallel: usize,
    #[serde(default)]
    pub minutes: Option<f64>,
    #[serde(default)]
    pub outputs: Vec<Option<Output>>,
}

type Named = Vec<(String, f64)>;

pub fn named(factors: &[Factor], x: &[f64]) -> Result<Named, String> {
    let names: Named = factors.iter().zip(x).map(|(f, v)| (ident(&f.name), *v)).collect();
    for (i, (n, _)) in names.iter().enumerate() {
        if n.is_empty() || names[..i].iter().any(|(m, _)| m.to_lowercase() == n.to_lowercase()) {
            return Err(format!("Give \"{}\" a clearer name. It can't be told apart from another variable in a formula.", factors[i].name));
        }
    }
    Ok(names)
}

/// Writes a number without the noise of binary fractions, such as 0.30000000000000004.
fn number(v: f64) -> String {
    let tidy: f64 = format!("{v:.11e}").parse().unwrap_or(v);
    if tidy != 0.0 && !(1e-5..1e12).contains(&tidy.abs()) { format!("{tidy:e}") } else { format!("{tidy}") }
}

/// Byte ranges of the plain numbers on a line; digits inside names are left out.
pub fn numbers(line: &[u8]) -> Vec<(usize, usize)> {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    let digits = |mut i: usize| {
        while i < line.len() && line[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        let before = i.checked_sub(1).map(|p| line[p]);
        if before.is_some_and(|b| word(b) || b == b'.' || b == b'$') && !(c == b'-' || c == b'+') {
            i += 1;
            continue;
        }
        let mut at = i;
        if (c == b'-' || c == b'+') && !before.is_some_and(|b| word(b) || b == b')' || b == b'.') {
            at += 1;
        }
        let whole = digits(at);
        let mut end = whole;
        if line.get(end) == Some(&b'.') {
            end = digits(end + 1);
        }
        if whole == at && end <= at + 1 {
            i += 1;
            continue;
        }
        if matches!(line.get(end), Some(b'e' | b'E')) {
            let from = end + 1 + usize::from(matches!(line.get(end + 1), Some(b'+' | b'-')));
            if digits(from) > from {
                end = digits(from);
            }
        }
        if line.get(end).is_some_and(|c| word(*c) || *c == b'.') {
            while line.get(end).is_some_and(|c| word(*c) || *c == b'.') {
                end += 1;
            }
            i = end;
            continue;
        }
        out.push((i, end));
        i = end;
    }
    out
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

/// Replaces every `{{formula}}`. `special` handles entries such as `{{latest:*.fph}}` first.
fn fill(text: &[u8], scope: &mut Scope, special: &dyn Fn(&str) -> Option<Result<String, String>>) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while let Some(open) = find(text, b"{{", at) {
        let close = find(text, b"}}", open + 2).ok_or("A {{ has no matching }}.")?;
        let inner = std::str::from_utf8(&text[open + 2..close]).map_err(|_| "The text between {{ and }} is not readable.")?;
        out.extend_from_slice(&text[at..open]);
        out.extend_from_slice(match special(inner.trim()) {
            Some(r) => r?,
            None => number(scope.eval(inner)?),
        }.as_bytes());
        at = close + 2;
    }
    out.extend_from_slice(&text[at..]);
    Ok(out)
}

fn formulas(text: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = find(text, b"{{", at) {
        let Some(close) = find(text, b"}}", open + 2) else { break };
        out.push(String::from_utf8_lossy(&text[open + 2..close]).into_owned());
        at = close + 2;
    }
    out
}

/// A path inside a folder. Refuses absolute paths and `..`.
pub fn inside(dir: &Path, relative: &str) -> Result<PathBuf, String> {
    let p = Path::new(relative);
    if relative.is_empty() || p.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(format!("\"{relative}\" must be a file inside the case folder."));
    }
    Ok(dir.join(p))
}

/// Everything about one case that decides its result.
struct Resolved {
    marks: Vec<String>,
    run: String,
}

impl Link {
    fn resolve(&self, scope: &mut Scope) -> Result<Resolved, String> {
        let marks = self
            .marks
            .iter()
            .map(|m| scope.eval(&m.expr).map(number).map_err(|e| format!("{}, line {}: {e}", m.file, m.line + 1)))
            .collect::<Result<_, _>>()?;
        let run = fill(self.run.as_bytes(), scope, &|_| None).map_err(|e| format!("Run commands: {e}"))?;
        Ok(Resolved { marks, run: String::from_utf8_lossy(&run).into_owned() })
    }

    /// Changes when a case would be simulated differently.
    pub fn setup_id(&self, factors: &[Factor], x: &[f64]) -> Result<String, String> {
        let names = named(factors, x)?;
        let r = self.resolve(&mut Scope::new(&names))?;
        let places: Vec<_> = self.marks.iter().map(|m| (&m.file, m.line, m.index)).collect();
        Ok(digest(&(self.solver, &self.template, places, r.marks, r.run)))
    }
    pub fn after_id(&self) -> String {
        let m = self.measures();
        // Studies without measured results keep the id they had before measuring existed.
        if m.is_empty() { digest(&self.after) } else { digest(&(&self.after, m)) }
    }
    pub fn outputs_id(&self) -> String {
        digest(&self.outputs)
    }

    fn measures(&self) -> Vec<&Measure> {
        self.outputs.iter().flatten().filter_map(|o| o.measure.as_ref()).collect()
    }

    /// The openflow-post command that writes every measured result, run after the user's own commands.
    fn measure_command(&self, dir: &Path) -> Result<String, String> {
        let m = self.measures();
        if m.is_empty() {
            return Ok(String::new());
        }
        if self.solver == Solver::OpenFoam {
            return Err("Measured results need an openFLOW or scFLOW case. Read them from a file instead.".into());
        }
        let (name, case) = crate::sph::find(dir).ok_or("There is no .sph case file, so the results can't be measured.")?;
        let stem = case.results.unwrap_or_else(|| name.trim_end_matches(".sph").to_string());
        let fph = if self.solver == Solver::ScFlow { format!("{{{{latest:{stem}_*.fph}}}}") } else { format!("{stem}.fph") };
        // The force needs the fluid's density and viscosity, which this case may have had changed.
        let force = match (case.density, case.viscosity) {
            (Some(rho), Some(mu)) => format!(" {} {}", number(rho), number(mu)),
            (Some(rho), None) => format!(" {}", number(rho)),
            _ => String::new(),
        };
        let args: Vec<String> = m.iter().map(|m| m.args(&force)).collect();
        Ok(format!("openflow-post \"{fph}\" {} > {REPORT}", args.join(" ")))
    }

    fn after_text(&self, names: &Named, dir: &Path) -> Result<String, String> {
        let latest = |t: &str| {
            t.strip_prefix("latest:").map(|p| {
                let found = newest(dir, p.trim())?;
                Ok(found.strip_prefix(dir).unwrap_or(&found).to_string_lossy().into_owned())
            })
        };
        let text = fill(self.after.as_bytes(), &mut Scope::new(names), &latest).map_err(|e| format!("Commands after the run: {e}"))?;
        let mut text = String::from_utf8_lossy(&text).into_owned();
        let measure = self.measure_command(dir)?;
        if !measure.is_empty() {
            let measure = fill(measure.as_bytes(), &mut Scope::new(names), &latest).map_err(|e| format!("Measured results: {e}"))?;
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&String::from_utf8_lossy(&measure));
        }
        Ok(text)
    }

    /// Writes the script with the commands that follow the run. Returns false when there are none.
    pub fn write_after(&self, factors: &[Factor], x: &[f64], dir: &Path) -> Result<bool, String> {
        let text = self.after_text(&named(factors, x)?, dir)?;
        if !has_commands(&text) {
            return Ok(false);
        }
        write_script(dir, "openDOE-after", &text, cfg!(windows))?;
        Ok(true)
    }

    /// Finds problems before any case starts, without writing anything.
    pub fn check(&self, factors: &[Factor], x: &[f64]) -> Result<(), String> {
        let template = Path::new(&self.template);
        if self.template.is_empty() || !template.is_dir() {
            return Err("Choose the folder of your prepared case first.".into());
        }
        if !has_commands(&self.run) {
            return Err("Add the commands that run the simulation.".into());
        }
        let names = named(factors, x)?;
        let mut scope = Scope::new(&names);
        self.resolve(&mut scope)?;
        let mut files = Vec::new();
        self.walk(template, "", 0, &mut files)?;
        for f in files.iter().filter(|f| !self.made_by_run(template, f)) {
            let path = template.join(f);
            if is_text(&path) {
                let text = fs::read(&path).map_err(|e| format!("{f}: {e}"))?;
                if find(&text, b"{{", 0).is_some() {
                    fill(&text, &mut scope, &|_| None).map_err(|e| format!("{f}: {e}"))?;
                }
            }
        }
        self.all_used(factors, &mut scope)
    }

    fn all_used(&self, factors: &[Factor], scope: &mut Scope) -> Result<(), String> {
        // The later commands may use a variable too, but their files don't exist yet.
        fill(self.after.as_bytes(), scope, &|t| t.starts_with("latest:").then(|| Ok(String::new()))).map_err(|e| format!("Commands after the run: {e}"))?;
        match scope.used.iter().position(|u| !u) {
            Some(i) => Err(format!("{} is not linked to anything in the case, so every simulation would ignore it.", factors[i].name)),
            None => Ok(()),
        }
    }

    /// Makes the folder of one case from the template.
    pub fn prepare(&self, factors: &[Factor], x: &[f64], dir: &Path) -> Result<(), String> {
        let template = Path::new(&self.template);
        if self.template.is_empty() || !template.is_dir() {
            return Err("Choose the folder of your prepared case first.".into());
        }
        let real = |p: &Path| p.ancestors().find_map(|a| a.canonicalize().ok().map(|r| r.join(p.strip_prefix(a).unwrap_or(Path::new("")))));
        if let (Some(t), Some(d)) = (real(template), real(dir))
            && (d.starts_with(&t) || t.starts_with(&d))
        {
            return Err("The case folder and the folder for the simulations overlap. Move your case to another folder.".into());
        }
        if !has_commands(&self.run) {
            return Err("Add the commands that run the simulation.".into());
        }
        let names = named(factors, x)?;
        let mut scope = Scope::new(&names);
        let resolved = self.resolve(&mut scope)?;

        if dir.exists() {
            if !dir.join(STATE).is_file() {
                return Err(format!("{} already exists and was not made by openDOE. Move it first.", dir.display()));
            }
            fs::remove_dir_all(dir).map_err(|e| format!("The old case folder could not be replaced: {e}"))?;
        }
        fs::create_dir_all(dir).map_err(|e| format!("The case folder could not be made: {e}"))?;
        fs::write(dir.join(STATE), "{}").map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        self.walk(template, "", 0, &mut files)?;
        for f in files.iter().filter(|f| !self.made_by_run(template, f)) {
            let to = dir.join(f);
            if let Some(p) = to.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::copy(template.join(f), &to).map_err(|e| format!("{f} could not be copied: {e}"))?;
            writable(&to);
        }

        let mut order: Vec<usize> = (0..self.marks.len()).collect();
        order.sort_by_key(|i| (&self.marks[*i].file, self.marks[*i].line, std::cmp::Reverse(self.marks[*i].index)));
        for group in order.chunk_by(|a, b| self.marks[*a].file == self.marks[*b].file) {
            let name = &self.marks[group[0]].file;
            let path = inside(dir, name)?;
            let text = fs::read(&path).map_err(|_| format!("{name} is no longer in your case folder."))?;
            let mut lines: Vec<Vec<u8>> = text.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
            for (n, i) in group.iter().enumerate() {
                let m = &self.marks[*i];
                if n > 0 && self.marks[group[n - 1]].line == m.line && self.marks[group[n - 1]].index == m.index {
                    return Err(format!("{name}, line {}: the same number is linked twice.", m.line + 1));
                }
                let spot = lines.get(m.line).and_then(|l| numbers(l).get(m.index).copied()).filter(|(a, b)| lines[m.line][*a..*b] == *m.old.as_bytes());
                let Some((a, b)) = spot else {
                    return Err(format!("{name} has changed: line {} no longer has {} in the same place. Link it again.", m.line + 1, m.old));
                };
                lines[m.line].splice(a..b, resolved.marks[*i].bytes());
            }
            fs::write(&path, lines.join(&b'\n')).map_err(|e| format!("{name} could not be written: {e}"))?;
        }

        for f in &files {
            let path = dir.join(f);
            if !is_text(&path) {
                continue;
            }
            let text = fs::read(&path).map_err(|e| e.to_string())?;
            if find(&text, b"{{", 0).is_some() {
                let text = fill(&text, &mut scope, &|_| None).map_err(|e| format!("{f}: {e}"))?;
                fs::write(&path, text).map_err(|e| format!("{f} could not be written: {e}"))?;
            }
        }

        self.all_used(factors, &mut scope)?;

        let windows = if self.remote { self.solver == Solver::ScFlow } else { cfg!(windows) };
        write_script(dir, "openDOE-run", &resolved.run, windows)?;
        if self.remote && self.solver == Solver::OpenFlow {
            write_script(dir, "openDOE-run", &resolved.run, !windows)?;
        }
        Ok(())
    }

    /// Files in a folder, as paths relative to it with `/`.
    fn walk(&self, dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) -> Result<(), String> {
        let list = fs::read_dir(dir).map_err(|e| format!("{} could not be opened: {e}", dir.display()))?;
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = fs::metadata(e.path()) else { continue };
            if name == ".git" || name == ".DS_Store" {
                continue;
            }
            if meta.is_dir() {
                let time = name.parse::<f64>().is_ok_and(|t| t != 0.0);
                let old = depth == 0 && (time || name == "postProcessing" || name == "VTK" || name.starts_with("processor"));
                if self.solver == Solver::OpenFoam && old {
                    continue;
                }
                if depth > 20 {
                    return Err("The case folder has too many levels.".into());
                }
                self.walk(&e.path(), &format!("{prefix}{name}/"), depth + 1, out)?;
            } else if meta.is_file() {
                out.push(format!("{prefix}{name}"));
            }
            if out.len() > 50_000 {
                return Err("This folder has more than 50,000 files. Choose the folder of one case.".into());
            }
        }
        Ok(())
    }

    /// Old results in the template must not be mistaken for new ones.
    fn made_by_run(&self, template: &Path, file: &str) -> bool {
        let wanted = self.outputs.iter().flatten().any(|o| {
            let (a, b): (Vec<_>, Vec<_>) = (o.file.split('/').collect(), file.split('/').collect());
            a.len() == b.len() && a.iter().zip(&b).all(|(p, n)| wildcard(p, n))
        });
        let log = self.solver == Solver::OpenFoam && file.starts_with("log.");
        let field = self.solver != Solver::OpenFoam && file.ends_with(".fph") && {
            let name = file.rsplit('/').next().unwrap_or(file);
            !fs::read_dir(template).into_iter().flatten().flatten().any(|e| {
                e.path().extension().is_some_and(|x| x == "sph") && fs::read(e.path()).is_ok_and(|t| find(&t, name.as_bytes(), 0).is_some())
            })
        };
        wanted || log || field || file.starts_with("openDOE-")
    }

    /// Reads one result. The second value is a warning for the user.
    fn read_output(&self, o: &Output, dir: &Path) -> Result<(f64, Option<String>), String> {
        let o = &o.resolved();
        let path = newest(dir, &o.file)?;
        let text = read_text(&path)?;
        let column = o.column.max(1);
        let (raw, warning) = match o.read {
            Read::Table => {
                let mut rows: Vec<f64> = Vec::new();
                let mut last_ok = true;
                for l in text.lines().filter(|l| data_line(l)) {
                    match cells(l).nth(column - 1).and_then(value) {
                        Some(v) => {
                            rows.push(v);
                            last_ok = true;
                        }
                        None => last_ok = false,
                    }
                }
                if rows.is_empty() || !last_ok {
                    return Err(format!("column {column} of {} has no number in the last row", o.file));
                }
                let n = o.rows.clamp(1, rows.len());
                let v = rows[rows.len() - n..].iter().sum::<f64>() / n as f64;
                let tail = &rows[rows.len() - rows.len() / 10..];
                let (low, high) = tail.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                let drift = (high - low) / v.abs();
                let moving = n == 1 && rows.len() >= 20 && drift > 0.01;
                (v, moving.then(|| format!("was still changing by {:.0}% at the end", drift * 100.0)))
            }
            Read::Text => {
                if o.find.trim().is_empty() {
                    return Err("the text before the number is empty".into());
                }
                let at = text.rfind(&o.find).ok_or_else(|| format!("\"{}\" is not in {}", o.find, o.file))?;
                let rest = &text.as_bytes()[at + o.find.len()..];
                let rest = &rest[..rest.len().min(2000)];
                let (a, b) = *numbers(rest).get(column - 1).ok_or_else(|| format!("there is no number {column} after \"{}\"", o.find))?;
                let v = std::str::from_utf8(&rest[a..b]).ok().and_then(value).ok_or("the number is not readable")?;
                (v, None)
            }
        };
        if o.convert.trim().is_empty() {
            return Ok((raw, warning));
        }
        let names = vec![("value".to_string(), raw)];
        Ok((Scope::new(&names).eval(&o.convert)?, warning))
    }

    /// Every result of one case, with messages about the ones that could not be read.
    pub fn read_all(&self, names: &[String], dir: &Path) -> (Vec<Option<f64>>, Vec<String>, Vec<String>) {
        let (mut problems, mut warnings) = (Vec::new(), Vec::new());
        let y = names
            .iter()
            .enumerate()
            .map(|(i, name)| match self.outputs.get(i).cloned().flatten() {
                None => None,
                Some(o) => match self.read_output(&o, dir) {
                    Ok((v, w)) => {
                        warnings.extend(w.map(|w| format!("{name} {w}.")));
                        Some(v)
                    }
                    Err(e) => {
                        problems.push(format!("{name} could not be read: {e}."));
                        None
                    }
                },
            })
            .collect();
        (y, problems, warnings)
    }

    /// OpenFOAM scripts can end normally after a program inside them failed, so the logs decide.
    pub fn hidden_failure(&self, dir: &Path) -> Option<String> {
        if self.solver != Solver::OpenFoam {
            return None;
        }
        let logs = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n == LOG || n.to_string_lossy().starts_with("log.")));
        for p in logs {
            let text = read_text(&p).unwrap_or_default();
            if let Some(at) = text.find("FOAM FATAL") {
                let lines: Vec<_> = text[at..].lines().map(str::trim).filter(|l| !l.is_empty()).take(4).collect();
                return Some(lines.join(" "));
            }
        }
        None
    }

    /// Looks at a case folder: what to run, what can be changed, and what is missing. `post` is the folder of openflow-post.
    pub fn inspect(&self, post: Option<&Path>) -> Result<Inspection, String> {
        let dir = Path::new(&self.template);
        if !dir.is_dir() {
            return Err("This folder does not exist.".into());
        }
        let mut files = Vec::new();
        self.walk(dir, "", 0, &mut files)?;
        files.sort();
        let has = |f: &str| files.iter().any(|x| x == f);
        let mut run = Vec::new();
        let after = String::new();
        let mut problem = None;
        let (mut checks, mut settings, mut regions, mut fields) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        match self.solver {
            Solver::OpenFoam => {
                let control = fs::read_to_string(dir.join("system/controlDict")).unwrap_or_default();
                let entry = |key: &str| {
                    control.lines().find_map(|l| {
                        let (k, v) = l.trim().split_once(char::is_whitespace)?;
                        (k == key).then(|| v.trim().trim_end_matches(';').trim().to_string())
                    })
                };
                if control.is_empty() {
                    problem = Some("This is not an OpenFOAM case: system/controlDict is missing.".to_string());
                } else if has("Allrun") {
                    run.push("./Allrun".to_string());
                } else {
                    if files.iter().any(|f| f.starts_with("0.orig/")) && !files.iter().any(|f| f.starts_with("0/")) {
                        run.push("cp -r 0.orig 0".into());
                    }
                    if has("system/blockMeshDict") || has("constant/polyMesh/blockMeshDict") {
                        run.push("blockMesh".into());
                    }
                    if has("system/snappyHexMeshDict") {
                        run.push("snappyHexMesh -overwrite".into());
                    }
                    match (entry("application"), entry("solver")) {
                        (Some(a), _) => run.push(a),
                        (None, Some(_)) => run.push("foamRun".into()),
                        _ => {}
                    }
                }
            }
            Solver::OpenFlow | Solver::ScFlow => match crate::sph::find(dir) {
                None => problem = Some("There is no .sph case file in this folder. Export the solver files first.".to_string()),
                Some((f, case)) => {
                    // openDOE measures the results itself, so no command is needed after the run.
                    if self.solver == Solver::OpenFlow {
                        run.push(format!("openflow-sol --case \"{f}\" --no-vtk"));
                    } else {
                        run.push(format!("JobLauncher_Bx64.exe -integrated_hpc \"{f}\" 1"));
                    }
                    checks.push(Check { ok: true, text: format!("{f}: the case settings") });
                    let mesh = case.mesh.clone().unwrap_or_else(|| f.replace(".sph", ".gph"));
                    let path = dir.join(&mesh);
                    let read = post.filter(|p| p.join(crate::sph::POST).is_file()).and_then(|p| crate::sph::mesh(p, &path));
                    if path.is_file() {
                        let size = read.as_ref().map(|m| format!(", {} cells", thousands(m.cells))).unwrap_or_default();
                        checks.push(Check { ok: true, text: format!("{mesh}: the mesh{size}") });
                    } else if self.solver == Solver::ScFlow {
                        checks.push(Check { ok: false, text: format!("{mesh}: the mesh is not in this folder. Save it from scFLOWpre next to the case file.") });
                    } else {
                        checks.push(Check { ok: false, text: format!("{mesh}: the mesh is not in this folder. Add it, or a run command that makes it.") });
                    }
                    regions = read.map(|m| m.regions).filter(|r| !r.is_empty()).unwrap_or(case.regions);
                    settings = case.settings;
                    fields = case.fields;
                }
            },
        }
        let texts: Vec<_> = files.into_iter().filter(|f| !f.starts_with("constant/polyMesh/") && is_text(&dir.join(f))).take(2000).collect();
        let formulas = texts.iter().filter_map(|f| {
            let found = formulas(&fs::read(dir.join(f)).ok()?);
            (!found.is_empty()).then(|| (f.clone(), found))
        }).collect();
        Ok(Inspection { problem, files: texts, formulas, run: run.join("\n"), after, checks, settings, regions, fields })
    }
}

#[derive(Serialize)]
pub struct Inspection {
    problem: Option<String>,
    files: Vec<String>,
    /// Files that already hold `{{formula}}`, with those formulas.
    formulas: Vec<(String, Vec<String>)>,
    run: String,
    after: String,
    /// What was found in the folder, good or missing.
    checks: Vec<Check>,
    /// Numbers of the case file in plain words, for openFLOW and scFLOW.
    settings: Vec<crate::sph::Setting>,
    /// Boundary regions that results can be measured on.
    regions: Vec<String>,
    /// Fields that results can be measured from.
    fields: Vec<String>,
}

#[derive(Serialize)]
pub struct Check {
    ok: bool,
    text: String,
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[derive(Serialize)]
pub struct Line {
    text: String,
    /// Start and end of each number, in characters.
    numbers: Vec<(usize, usize)>,
}

/// A case file with its numbers, for picking which ones to link.
pub fn show(dir: &Path, file: &str) -> Result<Vec<Line>, String> {
    let path = inside(dir, file)?;
    if !is_text(&path) {
        return Err("This is not a text file, or it is too large to show.".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let width = |b: &[u8]| String::from_utf8_lossy(b).encode_utf16().count();
    Ok(bytes
        .split(|b| *b == b'\n')
        .take(5000)
        .map(|l| {
            let l = l.strip_suffix(b"\r").unwrap_or(l);
            Line {
                text: String::from_utf8_lossy(l).into_owned(),
                numbers: numbers(l).into_iter().map(|(a, b)| (width(&l[..a]), width(&l[..b]))).collect(),
            }
        })
        .collect())
}

#[derive(Serialize)]
pub struct Preview {
    file: String,
    header: Option<String>,
    /// Number, text and heading of each cell in the last row.
    columns: Vec<(Option<f64>, String, Option<String>)>,
    rows: usize,
    tail: String,
    value: Option<f64>,
    problem: Option<String>,
}

/// Shows what a result file holds, for picking the right number.
pub fn preview(link: &Link, dir: &Path, o: &Output) -> Result<Preview, String> {
    let o = &o.resolved();
    let path = newest(dir, &o.file)?;
    let text = read_text(&path)?;
    let rows: Vec<_> = text.lines().filter(|l| data_line(l)).collect();
    let header = text.lines().take_while(|l| !data_line(l)).filter(|l| !l.trim().is_empty()).last().map(|l| l.trim_start_matches(['#', ' ']).to_string());
    let names: Vec<String> = header.iter().flat_map(|h| h.split([' ', '\t', ',', ';']).filter(|s| !s.is_empty()).map(|s| s.trim_matches('"').to_string())).collect();
    let last: Vec<String> = rows.last().map(|l| cells(l).map(String::from).collect()).unwrap_or_default();
    let fits = names.len() == last.len();
    let result = link.read_output(o, dir);
    let lines: Vec<_> = text.lines().collect();
    Ok(Preview {
        file: path.strip_prefix(dir).unwrap_or(&path).to_string_lossy().into_owned(),
        columns: last.into_iter().take(200).enumerate().map(|(i, c)| (value(&c), c, fits.then(|| names[i].clone()))).collect(),
        header,
        rows: rows.len(),
        tail: lines[lines.len().saturating_sub(300)..].join("\n"),
        value: result.as_ref().ok().map(|r| r.0),
        problem: result.err(),
    })
}

/// Text files in a finished case, newest results included.
pub fn result_files(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            // The fields of each time step are no use here, and there can be thousands.
            let time = depth == 0 && name.parse::<f64>().is_ok();
            if out.len() > 2000 || time || name.starts_with("processor") || name == "polyMesh" || (name.starts_with("openDOE-") && name != LOG) {
                continue;
            }
            if path.is_dir() {
                if depth < 6 {
                    walk(&path, &format!("{prefix}{name}/"), depth + 1, out);
                }
            } else if looks_like_text(&path) {
                out.push(format!("{prefix}{name}"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", 0, &mut out);
    out.sort_by_key(|f| (!f.starts_with("postProcessing/"), f.contains('/') && !f.starts_with("postProcessing/"), f.clone()));
    out
}

fn digest(v: &impl Serialize) -> String {
    let text = serde_json::to_string(v).unwrap_or_default();
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{h:016x}")
}

fn has_commands(text: &str) -> bool {
    text.lines().any(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
}

/// A script that stops at the first command that fails.
fn write_script(dir: &Path, name: &str, commands: &str, windows: bool) -> Result<(), String> {
    let lines = commands.lines().map(str::trim_end).filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'));
    let (path, text) = if windows {
        let body: String = lines.map(|l| format!("call {}\r\nif %errorlevel% neq 0 exit /b %errorlevel%\r\n", l.trim())).collect();
        (dir.join(format!("{name}.bat")), format!("@echo off\r\ncd /d \"%~dp0\"\r\n{body}"))
    } else {
        let body: String = lines.map(|l| format!("{l}\n")).collect();
        (dir.join(format!("{name}.sh")), format!("#!/bin/bash\nset -e -o pipefail\ncd \"$(dirname \"$0\")\"\n{body}"))
    };
    fs::write(&path, text).map_err(|e| format!("The run script could not be written: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Scripts that run every prepared case on another computer and skip the finished ones.
pub fn write_run_all(root: &Path, solver: Solver) -> Result<(), String> {
    let sh = format!(
        "#!/bin/bash\ncd \"$(dirname \"$0\")\"\nfor d in case-*/; do\n  [ -f \"$d/openDOE-run.sh\" ] || continue\n  [ \"$(cat \"$d/{EXIT}\" 2>/dev/null)\" = 0 ] && continue\n  echo \"Running $d\"\n  bash \"$d/openDOE-run.sh\" > \"$d/{LOG}\" 2>&1\n  echo $? > \"$d/{EXIT}\"\ndone\n"
    );
    let bat = format!(
        "@echo off\r\nrem Set this to the Programs_x64 folder of your Cradle CFD installation.\r\nif not defined CRADLE_BIN set \"CRADLE_BIN=C:\\Program Files\\Cradle\\CradleCFD2025.1\\Programs_x64\"\r\nset \"PATH=%CRADLE_BIN%;%PATH%\"\r\ncd /d \"%~dp0\"\r\nfor /d %%d in (case-*) do call :one \"%%d\"\r\nexit /b 0\r\n:one\r\nif not exist \"%~1\\openDOE-run.bat\" exit /b 0\r\nset \"code=\"\r\nif exist \"%~1\\{EXIT}\" set /p code=<\"%~1\\{EXIT}\"\r\nif \"%code%\"==\"0\" exit /b 0\r\necho Running %~1\r\ncmd /c \"%~1\\openDOE-run.bat\" > \"%~1\\{LOG}\" 2>&1\r\n>\"%~1\\{EXIT}\" echo %errorlevel%\r\nexit /b 0\r\n"
    );
    if solver != Solver::OpenFoam {
        fs::write(root.join("run-all.bat"), bat).map_err(|e| e.to_string())?;
    }
    if solver != Solver::ScFlow {
        fs::write(root.join("run-all.sh"), sh).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn writable(path: &Path) {
    if let Ok(m) = fs::metadata(path) {
        let mut p = m.permissions();
        if p.readonly() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.set_mode(p.mode() | 0o200);
            }
            #[cfg(not(unix))]
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = fs::set_permissions(path, p);
        }
    }
}

fn is_text(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() <= TEXT_LIMIT) && looks_like_text(path)
}

fn looks_like_text(path: &Path) -> bool {
    use std::io::Read as _;
    let mut head = Vec::new();
    fs::File::open(path).and_then(|f| f.take(4096).read_to_end(&mut head)).is_ok() && !head.is_empty() && !head.contains(&0)
}

fn read_text(path: &Path) -> Result<String, String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > RESULT_LIMIT {
        return Err(format!("{} is too large to read", path.display()));
    }
    Ok(String::from_utf8_lossy(&fs::read(path).map_err(|e| e.to_string())?).into_owned())
}

fn cells(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')')).filter(|s| !s.is_empty())
}
fn value(cell: &str) -> Option<f64> {
    cell.parse::<f64>().ok().filter(|v| v.is_finite())
}
/// Rows that start with a number hold data; the others are headings or comments.
fn data_line(line: &str) -> bool {
    cells(line).next().is_some_and(|c| c.parse::<f64>().is_ok())
}

fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    let parts: Vec<_> = parts.collect();
    let Some((last, middle)) = parts.split_last() else { return rest.is_empty() };
    for m in middle {
        match rest.find(m) {
            Some(i) => rest = &rest[i + m.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// Compares names by the numbers in them, so 1000 comes after 900.
pub fn natural(a: &str, b: &str) -> Ordering {
    let key = |s: &str| {
        s.parse::<f64>().ok().or_else(|| {
            let stem = s.rsplit_once('.').map_or(s, |(n, _)| n).trim_end_matches(|c: char| !c.is_ascii_digit());
            let digits = stem.len() - stem.bytes().rev().take_while(u8::is_ascii_digit).count();
            stem[digits..].parse().ok()
        })
    };
    match (key(a), key(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y).then_with(|| a.cmp(b)),
        _ => a.cmp(b),
    }
}

/// Finds a file whose path may hold `*`; the highest number wins, such as the last time step.
pub fn newest(dir: &Path, pattern: &str) -> Result<PathBuf, String> {
    inside(dir, pattern)?;
    fn go(dir: &Path, parts: &[&str]) -> Option<PathBuf> {
        let (first, rest) = parts.split_first()?;
        let mut names: Vec<String> = if first.contains('*') {
            fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| wildcard(first, n)).collect()
        } else {
            vec![first.to_string()]
        };
        names.sort_by(|a, b| natural(b, a));
        names.iter().find_map(|n| {
            let p = dir.join(n);
            if rest.is_empty() { p.is_file().then_some(p) } else { go(&p, rest) }
        })
    }
    let parts: Vec<_> = pattern.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    go(dir, &parts).ok_or_else(|| format!("{pattern} was not found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: &str) -> Vec<&str> {
        numbers(line.as_bytes()).into_iter().map(|(a, b)| &line[a..b]).collect()
    }

    #[test]
    fn finds_numbers() {
        assert_eq!(at("internalField uniform (10 0 -0.5);"), ["10", "0", "-0.5"]);
        assert_eq!(at("nu 1.5e-05; // v2512 k1 $x2 a_3 0.1.2"), ["1.5e-05"]);
        assert_eq!(at("VELX 0.1,2;.5 +3 4. 5-3"), ["0.1", "2", ".5", "+3", "4.", "5", "3"]);
        assert_eq!(at("p= 3.2Pa 1e5"), ["1e5"]);
    }

    #[test]
    fn number_text() {
        assert_eq!(number(0.1 + 0.2), "0.3");
        assert_eq!(number(1.82e-5), "0.0000182");
        assert_eq!(number(1e-9), "1e-9");
        assert_eq!(number(-2.0), "-2");
    }

    #[test]
    fn wildcards() {
        assert!(wildcard("duct_*.fph", "duct_10.fph") && wildcard("*", "a") && wildcard("a*b*c", "aXbYc"));
        assert!(!wildcard("duct_*.fph", "duct.fph") && !wildcard("a", "ab"));
        assert_eq!(natural("duct_900.fph", "duct_1000.fph"), Ordering::Less);
        assert_eq!(natural("0.5", "0.10"), Ordering::Greater);
    }

    fn link(template: &Path) -> Link {
        Link {
            solver: Solver::OpenFoam,
            template: template.to_string_lossy().into_owned(),
            marks: vec![
                Mark { file: "0/U".into(), line: 1, index: 0, old: "10".into(), expr: "Speed*cosd(Angle)".into() },
                Mark { file: "0/U".into(), line: 1, index: 1, old: "0".into(), expr: "Speed*sind(Angle)".into() },
            ],
            run: "echo {{Speed}}".into(),
            after: String::new(),
            remote: false,
            parallel: 1,
            minutes: None,
            outputs: vec![Some(Output { measure: None, file: "postProcessing/p/*/v.dat".into(), read: Read::Table, column: 3, rows: 0, find: String::new(), convert: "-value*2".into() })],
        }
    }

    #[test]
    fn prepare_and_read() {
        let root = std::env::temp_dir().join(format!("opendoe-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let t = root.join("template");
        for (f, text) in [("0/U", "a\nuniform (10 0 0);\r\n\n"), ("system/controlDict", "application simpleFoam;\ndepth {{ Angle / 2 }};"), ("100/U", "old"), ("postProcessing/p/0/v.dat", "1 1 1"), ("log.simpleFoam", "old")] {
            fs::create_dir_all(t.join(f).parent().unwrap()).unwrap();
            fs::write(t.join(f), text).unwrap();
        }
        let factor = |n: &str| Factor { name: n.into(), unit: String::new(), min: 0.0, max: 60.0 };
        let factors = [factor("Speed"), factor("Angle")];
        let l = link(&t);
        let dir = root.join("runs/case-001");
        l.check(&factors, &[4.0, 60.0]).unwrap();
        l.prepare(&factors, &[4.0, 60.0], &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("0/U")).unwrap(), "a\nuniform (2 3.46410161514 0);\r\n\n");
        assert!(fs::read_to_string(dir.join("system/controlDict")).unwrap().ends_with("depth 30;"));
        assert!(!dir.join("100").exists() && !dir.join("postProcessing").exists() && !dir.join("log.simpleFoam").exists());
        assert!(fs::read_to_string(t.join("0/U")).unwrap().contains("(10 0 0)"));
        assert_ne!(l.setup_id(&factors, &[4.0, 60.0]).unwrap(), l.setup_id(&factors, &[4.0, 50.0]).unwrap());

        let names = ["Drop".to_string()];
        assert!(l.read_all(&names, &dir).1[0].contains("was not found"));
        fs::create_dir_all(dir.join("postProcessing/p/50")).unwrap();
        fs::create_dir_all(dir.join("postProcessing/p/0")).unwrap();
        fs::write(dir.join("postProcessing/p/0/v.dat"), "# t v\n1 (1 1)\n").unwrap();
        fs::write(dir.join("postProcessing/p/50/v.dat"), "# t v\n1 (1 1)\n2 (5 -7)\n").unwrap();
        assert_eq!(l.read_all(&names, &dir).0, [Some(14.0)]);
        fs::write(dir.join("log.x"), "ok\n--> FOAM FATAL ERROR: bad").unwrap();
        assert!(l.hidden_failure(&dir).unwrap().contains("bad"));

        let mut unused = l.clone();
        unused.marks.pop();
        unused.marks[0].expr = "Speed".into();
        fs::write(t.join("system/controlDict"), "application simpleFoam;").unwrap();
        assert!(unused.check(&factors, &[4.0, 60.0]).unwrap_err().contains("Angle is not linked"));
        assert!(unused.prepare(&factors, &[4.0, 60.0], &dir).unwrap_err().contains("Angle is not linked"));
        let mut moved = l.clone();
        moved.marks[0].old = "11".into();
        assert!(moved.prepare(&factors, &[4.0, 60.0], &dir).unwrap_err().contains("has changed"));
        let foreign = root.join("mine");
        fs::create_dir_all(&foreign).unwrap();
        assert!(l.prepare(&factors, &[4.0, 60.0], &foreign).unwrap_err().contains("not made by openDOE"));
        assert!(l.prepare(&factors, &[4.0, 60.0], &t.join("runs")).unwrap_err().contains("overlap"));
        assert!(inside(&t, "../x").is_err() && inside(&t, "/etc/passwd").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn measured_results() {
        let dir = std::env::temp_dir().join(format!("opendoe-measure-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("duct.sph"), "FPH\nduct\n#\nPROPERTY\n    1 general air\n        density\n          incompressible\n            1.2\n#\n").unwrap();
        fs::write(dir.join("duct_100.fph"), "").unwrap();
        let measure = |kind, field: &str, region: &str| Some(Output { measure: Some(Measure { kind, field: field.into(), region: region.into() }), file: String::new(), read: Read::Text, column: 1, rows: 1, find: String::new(), convert: String::new() });
        let mut l = link(&dir);
        l.solver = Solver::ScFlow;
        l.after = String::new();
        let before = l.after_id();
        l.outputs = vec![measure(MeasureKind::Average, "PRES", "inlet"), measure(MeasureKind::FlowAverage, "PRES", "inlet"), measure(MeasureKind::Force, "y", "wall")];
        assert_ne!(l.after_id(), before);
        assert_eq!(
            l.after_text(&vec![], &dir).unwrap(),
            "openflow-post \"duct_100.fph\" --average \"inlet\" PRES --flow-average \"inlet\" PRES --force \"wall\" 1.2 > openDOE-report.txt"
        );
        fs::write(dir.join(REPORT), "  average of 'PRES' on 'inlet': 0.5\n  flow-weighted average of 'PRES' on 'inlet': 0.7\n  force on 'wall' (rho 1.2, mu 0):\n    pressure (1 2 3)\n    viscous  (0 0.5 0)\n    total    (1 2.5 3)\n").unwrap();
        let names = ["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(l.read_all(&names, &dir).0, [Some(0.5), Some(0.7), Some(2.5)]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn text_and_drift() {
        let dir = std::env::temp_dir().join(format!("opendoe-read-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let l = link(&dir);
        fs::write(dir.join("r.txt"), "total (1 2 3)\n total (4 -5e-1 6)\n").unwrap();
        let mut o = Output { measure: None, file: "r.txt".into(), read: Read::Text, column: 2, rows: 0, find: "total".into(), convert: String::new() };
        assert_eq!(l.read_output(&o, &dir).unwrap().0, -0.5);
        o = Output { measure: None, file: "t.csv".into(), read: Read::Table, column: 2, rows: 0, find: String::new(), convert: String::new() };
        fs::write(dir.join("t.csv"), (1..=40).map(|i| format!("{i},{i}\n")).collect::<String>()).unwrap();
        let (v, w) = l.read_output(&o, &dir).unwrap();
        assert!(v == 40.0 && w.unwrap().contains("still changing"));
        o.rows = 2;
        assert_eq!(l.read_output(&o, &dir).unwrap(), (39.5, None));
        fs::write(dir.join("t.csv"), "1,2\n2,nan\n").unwrap();
        assert!(l.read_output(&o, &dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
