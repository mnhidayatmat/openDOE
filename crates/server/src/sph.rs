//! Reads the settings and boundary regions of an openFLOW or scFLOW case file (.sph), so they can be shown in plain words.

use crate::link::numbers;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// One number in the case file that a variable can change.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Setting {
    pub group: String,
    pub label: String,
    pub unit: String,
    pub file: String,
    pub line: usize,
    /// Position among the numbers on that line.
    pub index: usize,
    pub value: String,
}

#[derive(Debug, Default)]
pub struct Case {
    pub settings: Vec<Setting>,
    /// Boundary regions named in the conditions.
    pub regions: Vec<String>,
    /// Fields the solver writes, as named in the result file.
    pub fields: Vec<String>,
    pub mesh: Option<String>,
    /// Name of the result files without the cycle and `.fph`.
    pub results: Option<String>,
    pub density: Option<f64>,
    pub viscosity: Option<f64>,
}

fn key_label(key: &str) -> (&str, &str) {
    match key {
        "VELN" => ("Speed into the face", "m/s"),
        "VELX" => ("Velocity x", "m/s"),
        "VELY" => ("Velocity y", "m/s"),
        "VELZ" => ("Velocity z", "m/s"),
        "PRES" => ("Static pressure", "Pa"),
        "PTOT" | "TPRS" => ("Total pressure", "Pa"),
        "TEMP" => ("Temperature", ""),
        "TINT" => ("Turbulence intensity", "%"),
        "EVSR" => ("Eddy viscosity ratio", ""),
        "TURK" => ("Turbulent kinetic energy", "m²/s²"),
        "TEPS" => ("Turbulent dissipation rate", "m²/s³"),
        "MFLW" | "MASS" => ("Mass flow rate", "kg/s"),
        "VFLW" | "VOLU" => ("Volume flow rate", "m³/s"),
        _ => (key, ""),
    }
}

fn kind_label(kind: &str) -> &str {
    match kind {
        "normal_velocity" => "velocity into the face",
        "velocity" | "velocity_cylindrical" | "velocity_angle" => "velocity",
        "mass_flowrate" => "mass flow rate",
        "volume_flowrate" => "volume flow rate",
        "total_pressure" | "total_prestemp" => "total pressure",
        "pressure" | "pressure_prevent_backflow" => "static pressure",
        "natural_inout" => "natural inflow and outflow",
        "power_law" => "power law velocity",
        other => other,
    }
}

fn property_label(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "density" => Some(("Density", "kg/m³")),
        "viscosity" => Some(("Viscosity", "Pa·s")),
        "specific_heat" => Some(("Specific heat", "J/(kg·K)")),
        "heat_conductivity" => Some(("Thermal conductivity", "W/(m·K)")),
        _ => None,
    }
}

fn at(n: usize, line: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    numbers(line.as_bytes()).into_iter().map(move |(a, b)| (n, line[a..b].to_string()))
}

/// Reads the settings that a person would want to vary. Numbers it doesn't know stay reachable through the file itself.
pub fn read(file: &str, text: &str) -> Case {
    let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).map(|l| l.strip_prefix('\u{feff}').unwrap_or(l)).collect();
    let mut case = Case::default();
    let (mut energy, mut turbulence) = (false, false);
    let mut section = "";
    let push = |case: &mut Case, group: &str, label: String, unit: &str, line: usize, index: usize, value: String| {
        case.settings.push(Setting { group: group.into(), label, unit: unit.into(), file: file.into(), line, index, value });
    };

    // Inflow and outflow conditions: a name, a kind, key lines, "/", regions, "/".
    #[derive(PartialEq)]
    enum Flow {
        Name,
        Kind,
        Keys,
        Regions,
    }
    let mut flow = Flow::Name;
    let mut kind = String::new();
    let mut keys: Vec<(String, usize, usize, String, usize)> = Vec::new();
    let mut regions: Vec<String> = Vec::new();
    let (mut material, mut property) = (String::new(), None);

    for (n, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t == "#" {
            section = "";
            continue;
        }
        if !line.starts_with(char::is_whitespace) && !t.is_empty() && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
            section = t;
            flow = Flow::Name;
            match t {
                "GPH" => case.mesh = lines.get(n + 1).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()),
                "FPH" => case.results = lines.get(n + 1).map(|l| l.trim().trim_end_matches(".fph").to_string()).filter(|l| !l.is_empty()),
                _ => {}
            }
            continue;
        }
        match section {
            "EQUA" => {
                let mut words = t.split_whitespace();
                match (words.next(), words.next()) {
                    (Some("ENERGY"), Some(v)) => energy = v != "0",
                    (Some("TURB"), Some(v)) => turbulence = v != "0",
                    _ => {}
                }
            }
            "TM_CYCLE" => {
                if let Some((_, v)) = at(n, line).next() {
                    push(&mut case, "Run", "Cycles".into(), "", n, 0, v);
                    section = "";
                }
            }
            "GRAV" => {
                for (i, (_, v)) in at(n, line).enumerate().take(3) {
                    push(&mut case, "Run", format!("Gravity {}", ["x", "y", "z"][i]), "m/s²", n, i, v);
                }
                section = "";
            }
            "PROPERTY" => {
                let words: Vec<&str> = t.split_whitespace().collect();
                if words.len() >= 3 && words[0].parse::<u32>().is_ok() {
                    material = words[2..].join(" ");
                } else if let Some(p) = property_label(t) {
                    property = Some((t.to_string(), p));
                } else if let Some((key, (label, unit))) = property.clone() {
                    let found: Vec<_> = at(n, line).collect();
                    if found.len() == 1 && found[0].1 == t {
                        let v: f64 = t.parse().unwrap_or(f64::NAN);
                        match key.as_str() {
                            "density" if case.density.is_none() => case.density = Some(v),
                            "viscosity" if case.viscosity.is_none() => case.viscosity = Some(v),
                            _ => {}
                        }
                        push(&mut case, &format!("Material {material}"), label.into(), unit, n, 0, found[0].1.clone());
                        property = None;
                    }
                }
            }
            "BC_FLOWIO" => match flow {
                Flow::Name if t == "/" || t.is_empty() => {}
                Flow::Name => flow = Flow::Kind,
                Flow::Kind => {
                    kind = t.to_string();
                    keys.clear();
                    flow = Flow::Keys;
                }
                Flow::Keys if t == "/" => {
                    regions.clear();
                    flow = Flow::Regions;
                }
                Flow::Keys => {
                    let key = t.split_whitespace().next().unwrap_or("");
                    if key.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                        let found: Vec<_> = at(n, line).collect();
                        let count = found.len();
                        keys.extend(found.into_iter().enumerate().map(|(i, (_, v))| (key.to_string(), n, i, v, count)));
                    }
                }
                Flow::Regions if t == "/" => {
                    let group = format!("{} ({})", if regions.is_empty() { "No region".to_string() } else { regions.join(", ") }, kind_label(&kind));
                    for (key, line, index, value, count) in keys.drain(..) {
                        let (label, unit) = key_label(&key);
                        let label = if count > 1 { format!("{label} ({})", index + 1) } else { label.to_string() };
                        push(&mut case, &group, label, unit, line, index, value);
                    }
                    for r in regions.drain(..) {
                        if !case.regions.contains(&r) {
                            case.regions.push(r);
                        }
                    }
                    flow = Flow::Name;
                }
                Flow::Regions if !t.is_empty() => regions.push(t.to_string()),
                Flow::Regions => {}
            },
            _ => {}
        }
    }
    case.fields = ["PRES", "TPRS", "VEL"].iter().map(|s| s.to_string()).collect();
    if energy {
        case.fields.push("TEMP".into());
    }
    if turbulence {
        case.fields.push("TURK".into());
    }
    case
}

/// The first case file in a folder, read.
pub fn find(dir: &Path) -> Option<(String, Case)> {
    let mut names: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".sph")).collect();
    names.sort();
    let name = names.into_iter().next()?;
    let text = std::fs::read(dir.join(&name)).ok()?;
    let case = read(&name, &String::from_utf8_lossy(&text));
    Some((name, case))
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub cells: u64,
    pub regions: Vec<String>,
}

pub const POST: &str = if cfg!(windows) { "openflow-post.exe" } else { "openflow-post" };

/// Cells and boundary regions of a mesh, read by openflow-post. Remembered until the file changes.
pub fn mesh(programs: &Path, file: &Path) -> Option<Mesh> {
    static SEEN: OnceLock<Mutex<HashMap<(PathBuf, u64, SystemTime), Mesh>>> = OnceLock::new();
    let meta = std::fs::metadata(file).ok()?;
    let key = (file.to_path_buf(), meta.len(), meta.modified().ok()?);
    let seen = SEEN.get_or_init(Mutex::default);
    if let Some(m) = seen.lock().ok()?.get(&key) {
        return Some(m.clone());
    }
    let mut command = std::process::Command::new(programs.join(POST));
    command.arg(file).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().ok().filter(|o| o.status.success())?;
    let m = read_mesh(&String::from_utf8_lossy(&out.stdout))?;
    seen.lock().ok()?.insert(key, m.clone());
    Some(m)
}

fn read_mesh(report: &str) -> Option<Mesh> {
    let cells = report.lines().find_map(|l| l.trim().strip_prefix("cells")?.trim().strip_prefix(':')?.trim().parse().ok())?;
    let regions = report
        .lines()
        .skip_while(|l| !l.starts_with("Boundary regions"))
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .filter_map(|l| l.split_whitespace().next().map(String::from))
        .collect();
    Some(Mesh { cells, regions })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCFLOW: &str = "\u{feff}SDAT\r\nSCFLOW\r\nGPH\r\nduct.gph\r\nFPH\r\nduct\r\n/\r\n#\r\nTM_CYCLE\r\n    400\r\n#\r\nEQUA\r\n MOM    1\r\n ENERGY 0\r\n TURB   1\r\n/\r\n#\r\nPROPERTY\r\n    1 general air(incompressible/20C)\r\n      fluid\r\n        density\r\n          incompressible\r\n            1.206\r\n        viscosity\r\n          value\r\n            1.83e-05\r\n      /\r\n/\r\n#\r\nBC_FLOWIO\r\n  inflow\r\n    normal_velocity\r\n    VELN 1\r\n    TINT 5\r\n/\r\n    inlet\r\n/\r\n  outflow\r\n    pressure\r\n    PRES 0\r\n    TINT 5\r\n/\r\n    outlet\r\n/\r\n/\r\n#\r\nGOGO\r\n";

    #[test]
    fn reads_scflow_settings() {
        let c = read("duct.sph", SCFLOW);
        let shown: Vec<_> = c.settings.iter().map(|s| (s.group.as_str(), s.label.as_str(), s.unit.as_str(), s.line, s.value.as_str())).collect();
        assert_eq!(
            shown,
            [
                ("Run", "Cycles", "", 9, "400"),
                ("Material air(incompressible/20C)", "Density", "kg/m³", 22, "1.206"),
                ("Material air(incompressible/20C)", "Viscosity", "Pa·s", 25, "1.83e-05"),
                ("inlet (velocity into the face)", "Speed into the face", "m/s", 32, "1"),
                ("inlet (velocity into the face)", "Turbulence intensity", "%", 33, "5"),
                ("outlet (static pressure)", "Static pressure", "Pa", 39, "0"),
                ("outlet (static pressure)", "Turbulence intensity", "%", 40, "5"),
            ]
        );
        assert_eq!(c.regions, ["inlet", "outlet"]);
        assert_eq!((c.mesh.as_deref(), c.results.as_deref()), (Some("duct.gph"), Some("duct")));
        assert_eq!((c.density, c.viscosity), (Some(1.206), Some(1.83e-5)));
        assert_eq!(c.fields, ["PRES", "TPRS", "VEL", "TURK"]);
    }

    #[test]
    fn reads_openflow_blocks() {
        let text = "BC_FLOWIO\n  @inlet1\n  velocity\n  VELX 0.1\n  VELY 0\n/\n  xMin\n/\n/\n#\nBC_FLOWIO\n  @outlet1\n  pressure\n  PRES 0\n/\n  xMax\n/\n/\n#\nGRAV\n    0 -9.81 0\n#\n";
        let c = read("duct.sph", text);
        let shown: Vec<_> = c.settings.iter().map(|s| (s.group.as_str(), s.label.as_str(), s.index, s.value.as_str())).collect();
        assert_eq!(
            shown,
            [
                ("xMin (velocity)", "Velocity x", 0, "0.1"),
                ("xMin (velocity)", "Velocity y", 0, "0"),
                ("xMax (static pressure)", "Static pressure", 0, "0"),
                ("Run", "Gravity x", 0, "0"),
                ("Run", "Gravity y", 1, "-9.81"),
                ("Run", "Gravity z", 2, "0"),
            ]
        );
        assert_eq!(c.regions, ["xMin", "xMax"]);
    }

    #[test]
    fn reads_mesh_report() {
        let m = read_mesh("reading duct.gph\n\nMesh\n  cells  : 147521\n\nBoundary regions (3)\n  inlet    570 faces, area 0.01\n  outlet   578 faces\n  @PartSurface_duct  22798 faces\n\nFields (0 scalar)\n").unwrap();
        assert_eq!(m.cells, 147521);
        assert_eq!(m.regions, ["inlet", "outlet", "@PartSurface_duct"]);
    }
}
