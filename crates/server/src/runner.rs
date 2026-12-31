//! Runs prepared cases one after another or side by side, and remembers how each one ended.

use crate::link::{self, EXIT, LOG, Link, STATE, Solver};
use crate::store::Store;
use opendoe_core::Factor;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::process::{Child, Command};
use tokio::sync::{Notify, Semaphore};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    None,
    Queued,
    Running,
    Reading,
    /// Folder made, to be run on another computer.
    Prepared,
    Done,
    Failed,
    Stopped,
}

/// Saved in each case folder.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub state: State,
    pub x: Vec<f64>,
    pub setup: String,
    pub after: String,
    pub outputs: String,
    pub started: u64,
    pub finished: u64,
    pub message: Option<String>,
    pub warnings: Vec<String>,
    pub y: Vec<Option<f64>>,
}

#[derive(Serialize)]
pub struct Status {
    #[serde(flatten)]
    record: Record,
    /// The setup changed after this case ran.
    outdated: bool,
    /// Changes whenever there are new results to take over.
    stamp: String,
}

#[derive(Deserialize)]
struct Run {
    x: Vec<f64>,
}
#[derive(Deserialize)]
struct Named {
    name: String,
}

/// The parts of a study that running it needs.
#[derive(Deserialize)]
pub struct Plan {
    #[serde(default)]
    name: String,
    factors: Vec<Factor>,
    responses: Vec<Named>,
    runs: Vec<Run>,
    link: Option<Link>,
}

impl Plan {
    pub fn load(store: &Store, id: &str) -> Result<Self, String> {
        let body = store.get(id).map_err(|e| e.to_string())?.ok_or("This study no longer exists.")?;
        let mut plan: Plan = serde_json::from_str(&body).map_err(|_| "Finish the variables first.")?;
        if let Some(l) = &mut plan.link {
            l.outputs.resize(plan.responses.len(), None);
        }
        Ok(plan)
    }
    pub fn link(&self) -> Result<&Link, String> {
        self.link.as_ref().ok_or_else(|| "Link this study to a solver first.".into())
    }
    fn names(&self) -> Vec<String> {
        self.responses.iter().map(|r| r.name.clone()).collect()
    }
    fn case(&self, i: usize) -> Result<&[f64], String> {
        self.runs.get(i).map(|r| r.x.as_slice()).ok_or_else(|| format!("Case {} is not in this study.", i + 1))
    }
}

struct Job {
    x: Vec<f64>,
    state: State,
    started: u64,
    stop: Arc<Notify>,
}

#[derive(Default)]
pub struct Runner {
    jobs: Mutex<HashMap<(String, usize), Job>>,
    gates: Mutex<HashMap<String, Arc<Semaphore>>>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Folder that holds the cases of all studies. No spaces, because OpenFOAM refuses them.
pub fn runs_root(store: &Store) -> PathBuf {
    match store.setting("runs").map(PathBuf::from).or_else(|| std::env::var_os("OPENDOE_RUNS").map(PathBuf::from)) {
        Some(p) => p,
        None => dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("openDOE-runs"),
    }
}

pub fn study_dir(store: &Store, plan: &Plan, id: &str) -> PathBuf {
    let root = runs_root(store);
    let tail = format!("-{}", &id[..id.len().min(8)]);
    let made = std::fs::read_dir(&root).into_iter().flatten().flatten().find(|e| e.file_name().to_string_lossy().ends_with(&tail));
    if let Some(e) = made {
        return e.path();
    }
    let slug: String = plan.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let slug = slug.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    root.join(format!("{}{tail}", if slug.is_empty() { "study" } else { &slug[..slug.len().min(40)] }))
}
pub fn case_dir(study: &Path, i: usize) -> PathBuf {
    study.join(format!("case-{:03}", i + 1))
}

fn read_record(dir: &Path) -> Record {
    std::fs::read(dir.join(STATE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn write_record(dir: &Path, r: &Record) {
    let text = serde_json::to_vec_pretty(r).unwrap_or_default();
    if let Err(e) = std::fs::write(dir.join(STATE), text) {
        eprintln!("{}: {e}", dir.display());
    }
}
fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()))
}

/// Last lines of the log of a case.
pub fn log_tail(dir: &Path, bytes: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let mut out = Vec::new();
    if let Ok(mut f) = std::fs::File::open(dir.join(LOG)) {
        let size = f.metadata().map_or(0, |m| m.len());
        let _ = f.seek(SeekFrom::Start(size.saturating_sub(bytes)));
        let _ = f.read_to_end(&mut out);
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn last_line(dir: &Path) -> String {
    log_tail(dir, 4000).lines().rev().map(str::trim).find(|l| !l.is_empty()).map(|l| format!(" Last message: {}", l.chars().take(300).collect::<String>())).unwrap_or_default()
}

/// Where the solver programs are on this computer.
#[derive(Clone, Default)]
pub struct Programs {
    pub openfoam: Option<PathBuf>,
    pub openflow: Option<PathBuf>,
    pub scflow: Option<PathBuf>,
}

const FLOW_EXE: &str = if cfg!(windows) { "openflow-sol.exe" } else { "openflow-sol" };
const FOAM_EXE: &str = "blockMesh";
const SC_EXE: &str = "JobLauncher_Bx64.exe";

fn on_path(exe: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).find(|d| d.join(exe).is_file())
}
/// Newest installation: `parent/prefix*/rest`.
fn installed(parent: &str, prefix: &str, rest: &str) -> Option<PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(parent).ok()?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix)).map(|e| e.path().join(rest)).filter(|p| p.exists()).collect();
    found.sort_by(|a, b| link::natural(&a.to_string_lossy(), &b.to_string_lossy()));
    found.pop()
}

/// Turns what the user typed, such as an application or a program inside a folder, into the path that openDOE needs.
pub fn resolve(key: &str, typed: &str) -> Result<String, String> {
    let p = PathBuf::from(typed.trim());
    if key == "runs" {
        if !p.is_absolute() {
            return Err("Enter the full path of the folder.".into());
        }
        return Ok(p.to_string_lossy().into_owned());
    }
    let folder = if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or_default() } else { p.clone() };
    let (name, tries): (&str, Vec<PathBuf>) = match key {
        "openfoam" => ("OpenFOAM", ["Contents/Resources/etc/openfoam", "etc/openfoam", "etc/bashrc", "openfoam", "bashrc"].iter().map(|t| p.join(t)).chain([p.clone()]).filter(|p| p.is_file()).collect()),
        "openflow" => ("openflow-sol", [folder.clone(), folder.join("bin"), folder.join("build/bin"), folder.join("build/bin/Release")].into_iter().filter(|d| d.join(FLOW_EXE).is_file()).collect()),
        "scflow" => (SC_EXE, [folder.clone(), folder.join("Programs_x64")].into_iter().filter(|d| d.join(SC_EXE).is_file()).collect()),
        _ => return Err("Unknown setting.".into()),
    };
    tries.first().map(|p| p.to_string_lossy().into_owned()).ok_or_else(|| format!("{name} is not in {}.", p.display()))
}

impl Programs {
    pub fn find(store: &Store) -> Self {
        let set = |k: &str| store.setting(k).map(PathBuf::from);
        Programs {
            openfoam: set("openfoam").filter(|p| p.is_file()).or_else(|| {
                installed("/Applications", "OpenFOAM-v", "Contents/Resources/etc/openfoam")
                    .or_else(|| installed("/usr/lib/openfoam", "openfoam", "etc/openfoam"))
                    .or_else(|| installed("/opt", "openfoam", "etc/bashrc"))
                    .or_else(|| on_path(FOAM_EXE).map(|d| d.join(FOAM_EXE)))
            }),
            openflow: set("openflow")
                .filter(|p| p.join(FLOW_EXE).is_file())
                .or_else(|| on_path(FLOW_EXE))
                .or_else(|| dirs::data_dir().map(|d| d.join("openDOE/solvers/openflow")).filter(|p| p.join(FLOW_EXE).is_file())),
            scflow: set("scflow").filter(|p| p.join(SC_EXE).is_file()).or_else(|| {
                let base = "C:\\Program Files\\Cradle";
                installed(base, "CradleCFD", "Programs_x64").filter(|p| p.join(SC_EXE).is_file())
            }),
        }
    }
    pub fn of(&self, s: Solver) -> Option<&PathBuf> {
        match s {
            Solver::OpenFoam => self.openfoam.as_ref(),
            Solver::OpenFlow => self.openflow.as_ref(),
            Solver::ScFlow => self.scflow.as_ref(),
        }
    }

    /// The command that starts a script with the solver's programs ready to use.
    fn command(&self, solver: Solver, dir: &Path, script: &str) -> Command {
        let path = dir.join(if cfg!(windows) { format!("{script}.bat") } else { format!("{script}.sh") });
        let foam = self.openfoam.as_ref().filter(|p| solver == Solver::OpenFoam && !p.ends_with(FOAM_EXE));
        let mut c = match foam {
            Some(rc) if rc.ends_with("bashrc") => {
                let mut c = Command::new("bash");
                c.args(["-c", ". \"$OPENDOE_RC\"; exec bash \"$OPENDOE_SCRIPT\""]).env("OPENDOE_RC", rc).env("OPENDOE_SCRIPT", &path);
                c
            }
            Some(launcher) => {
                let mut c = Command::new(launcher);
                c.arg(&path);
                c
            }
            None if cfg!(windows) => {
                let mut c = Command::new("cmd");
                c.arg("/C").arg(&path);
                c
            }
            None => {
                let mut c = Command::new("bash");
                c.arg(&path);
                c
            }
        };
        let old = std::env::var_os("PATH").unwrap_or_default();
        let dirs = self.openflow.iter().chain(&self.scflow).cloned().chain(std::env::split_paths(&old));
        if let Ok(p) = std::env::join_paths(dirs) {
            c.env("PATH", p);
        }
        c.current_dir(dir).stdin(Stdio::null());
        c
    }
}

/// The desktop app has no console, so each solver would open one.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// Ends a script and everything it started.
async fn end(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // The script leads its own process group, so the negative number reaches its programs too.
        unsafe { libc::kill(-(pid as i32), libc::SIGTERM) };
        if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() {
            unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
        }
    }
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).creation_flags(NO_WINDOW).status().await;
    }
    let _ = child.kill().await;
}

enum Ended {
    Ok,
    Failed(String),
    Stopped,
}

async fn execute(mut command: Command, dir: &Path, fresh: bool, limit: Option<f64>, stop: &Notify) -> Ended {
    let log = std::fs::OpenOptions::new().create(true).write(true).append(!fresh).truncate(fresh).open(dir.join(LOG));
    let (out, err) = match log.and_then(|f| Ok((f.try_clone()?, f))) {
        Ok(p) => p,
        Err(e) => return Ended::Failed(format!("The log could not be written: {e}")),
    };
    command.stdout(out).stderr(err).kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(NO_WINDOW);
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return Ended::Failed(format!("The solver could not be started: {e}")),
    };
    let time = Duration::from_secs_f64(limit.filter(|m| m.is_finite() && *m > 0.0).map_or(3.15e8, |m| (m * 60.0).min(3.15e8)));
    let ended = tokio::select! {
        r = child.wait() => Some(r),
        () = stop.notified() => None,
        () = tokio::time::sleep(time) => {
            end(&mut child).await;
            return Ended::Failed(format!("Stopped after the time limit of {} minutes.", limit.unwrap_or(0.0)));
        }
    };
    match ended {
        None => {
            end(&mut child).await;
            Ended::Stopped
        }
        Some(Ok(s)) if s.success() => Ended::Ok,
        Some(Ok(s)) => Ended::Failed(format!("The run ended with an error (code {}).{}", s.code().map_or("none".into(), |c| c.to_string()), last_line(dir))),
        Some(Err(e)) => Ended::Failed(e.to_string()),
    }
}

/// Runs file work on a thread that may wait for the disk.
async fn disk<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| Err("The work stopped unexpectedly.".into()))
}

struct Task {
    study: String,
    index: usize,
    plan: Arc<Plan>,
    link: Link,
    programs: Programs,
    dir: PathBuf,
    /// Only repeat the commands after the run and read the results.
    collect: bool,
}

impl Task {
    fn x(&self) -> &[f64] {
        &self.plan.runs[self.index].x
    }

    async fn go(self: Arc<Self>, runner: Arc<Runner>, stop: Arc<Notify>) {
        let gate = lock(&runner.gates).entry(self.study.clone()).or_insert_with(|| Arc::new(Semaphore::new(self.link.parallel.clamp(1, 64)))).clone();
        let permit = tokio::select! {
            p = gate.acquire_owned() => p.ok(),
            () = stop.notified() => None,
        };
        if permit.is_some() {
            self.work(&runner, &stop).await;
        }
        lock(&runner.jobs).remove(&(self.study.clone(), self.index));
        drop(permit);
    }

    async fn work(self: &Arc<Self>, runner: &Runner, stop: &Notify) {
        let started = now();
        let phase = |state| {
            if let Some(j) = lock(&runner.jobs).get_mut(&(self.study.clone(), self.index)) {
                j.state = state;
                j.started = started;
            }
        };
        let (factors, x) = (&self.plan.factors, self.x());
        let mut record = if self.collect { read_record(&self.dir) } else { Record { started, x: x.to_vec(), ..Default::default() } };
        let waiting = record.state == State::Prepared;
        let finish = |mut r: Record, state, message: Option<String>| {
            r.state = state;
            r.message = message;
            r.finished = now();
            write_record(&self.dir, &r);
        };

        if !self.collect {
            phase(State::Running);
            let me = self.clone();
            let made = disk(move || me.link.prepare(&me.plan.factors, me.x(), &me.dir)).await;
            record.setup = self.link.setup_id(factors, x).unwrap_or_default();
            if let Err(e) = made {
                // A folder that openDOE did not make stays untouched.
                if self.dir.join(STATE).is_file() || !self.dir.exists() {
                    let _ = std::fs::create_dir_all(&self.dir);
                    finish(record, State::Failed, Some(e));
                }
                return;
            }
            if self.link.remote {
                return finish(record, State::Prepared, None);
            }
            record.state = State::Running;
            write_record(&self.dir, &record);
            let command = self.programs.command(self.link.solver, &self.dir, "openDOE-run");
            match execute(command, &self.dir, true, self.link.minutes, stop).await {
                Ended::Ok => {}
                Ended::Failed(e) => return finish(record, State::Failed, Some(self.link.hidden_failure(&self.dir).unwrap_or(e))),
                Ended::Stopped => return finish(record, State::Stopped, None),
            }
        } else if let Ok(code) = std::fs::read_to_string(self.dir.join(EXIT))
            && code.trim() != "0"
        {
            return finish(record, State::Failed, Some(format!("The run ended with an error (code {}).{}", code.trim(), last_line(&self.dir))));
        }

        if let Some(e) = self.link.hidden_failure(&self.dir) {
            return finish(record, State::Failed, Some(e));
        }
        phase(State::Reading);
        // Without a finished run, missing files only mean that the case still has to run.
        let keep = |e: String| if waiting && !self.dir.join(EXIT).exists() { (State::Prepared, format!("No results yet. {e}")) } else { (State::Done, e) };
        match self.link.write_after(factors, x, &self.dir) {
            Ok(false) => {}
            Ok(true) => {
                let command = self.programs.command(self.link.solver, &self.dir, "openDOE-after");
                match execute(command, &self.dir, false, Some(30.0), stop).await {
                    Ended::Ok => {}
                    Ended::Failed(e) => {
                        record.y.clear();
                        let (state, e) = keep(format!("The commands after the run failed. {e}"));
                        return finish(record, state, Some(e));
                    }
                    Ended::Stopped if self.collect => return,
                    Ended::Stopped => return finish(record, State::Stopped, None),
                }
            }
            Err(e) => {
                record.y.clear();
                let (state, e) = keep(e);
                return finish(record, state, Some(e));
            }
        }
        record.after = self.link.after_id();
        let me = self.clone();
        let names = self.plan.names();
        let Ok((y, problems, warnings)) = disk(move || Ok(me.link.read_all(&names, &me.dir))).await else { return };
        record.outputs = self.link.outputs_id();
        record.warnings = warnings;
        let empty = y.iter().all(Option::is_none);
        record.y = y;
        let (state, message) = if problems.is_empty() { (State::Done, None) } else if empty { let (s, m) = keep(problems.join(" ")); (s, Some(m)) } else { (State::Done, Some(problems.join(" "))) };
        finish(record, state, message);
    }
}

impl Runner {
    pub fn start(self: &Arc<Self>, store: &Store, id: &str, cases: &[usize], collect: bool) -> Result<(), String> {
        let plan = Arc::new(Plan::load(store, id)?);
        let link = plan.link()?.clone();
        let programs = Programs::find(store);
        if !link.remote && !collect && programs.of(link.solver).is_none() {
            return Err("This solver was not found on this computer. Set where it is, or prepare the cases for another computer.".into());
        }
        let study = study_dir(store, &plan, id);
        if study.to_string_lossy().contains(' ') && link.solver == Solver::OpenFoam {
            return Err(format!("OpenFOAM can't work in a folder with spaces in its name: {}.", study.display()));
        }
        let mut checked = collect;
        for &i in cases {
            let x = plan.case(i)?;
            if !checked {
                link.check(&plan.factors, x)?;
                checked = true;
            }
            link.setup_id(&plan.factors, x)?;
        }
        if link.remote && !collect {
            std::fs::create_dir_all(&study).map_err(|e| format!("The folder for the cases could not be made: {e}"))?;
            link::write_run_all(&study, link.solver)?;
        }
        let mut jobs = lock(&self.jobs);
        if !jobs.keys().any(|(s, _)| s == id) {
            lock(&self.gates).remove(id);
        }
        for &i in cases {
            let dir = case_dir(&study, i);
            let key = (id.to_string(), i);
            let x = plan.case(i)?;
            let ready = || {
                let r = read_record(&dir);
                same(&r.x, x) && matches!(r.state, State::Done | State::Prepared) || r.state == State::Failed && link.remote && same(&r.x, x)
            };
            if jobs.contains_key(&key) || (collect && !ready()) {
                continue;
            }
            let stop = Arc::new(Notify::new());
            jobs.insert(key, Job { x: x.to_vec(), state: State::Queued, started: now(), stop: stop.clone() });
            let task = Arc::new(Task { study: id.to_string(), index: i, plan: plan.clone(), link: link.clone(), programs: programs.clone(), dir, collect });
            tokio::spawn(task.go(self.clone(), stop));
        }
        Ok(())
    }

    /// Stops the cases of one study, or everything.
    pub fn stop(&self, id: Option<&str>) {
        for ((s, _), j) in lock(&self.jobs).iter() {
            if id.is_none_or(|id| id == s) {
                j.stop.notify_one();
            }
        }
    }
    pub fn busy(&self) -> bool {
        !lock(&self.jobs).is_empty()
    }

    pub fn status(&self, store: &Store, id: &str) -> Result<(PathBuf, Vec<Status>, Option<String>), String> {
        let plan = Plan::load(store, id)?;
        let link = plan.link()?;
        let study = study_dir(store, &plan, id);
        let (outputs, after) = (link.outputs_id(), link.after_id());
        let names = plan.names();
        let mut problem = None;
        let cases = plan
            .runs
            .iter()
            .enumerate()
            .map(|(i, run)| {
                let dir = case_dir(&study, i);
                let active = lock(&self.jobs).get(&(id.to_string(), i)).filter(|j| same(&j.x, &run.x)).map(|j| (j.state, j.started));
                let mut r = read_record(&dir);
                if let Some((state, started)) = active {
                    let record = Record { state, started, x: run.x.clone(), ..Default::default() };
                    return Status { record, outdated: false, stamp: String::new() };
                }
                if !same(&r.x, &run.x) {
                    return Status { record: Record::default(), outdated: false, stamp: String::new() };
                }
                if r.state == State::Running {
                    r.state = State::Stopped;
                    r.message = Some("openDOE closed while this case was running.".into());
                }
                let outdated = match link.setup_id(&plan.factors, &run.x) {
                    Ok(s) => s != r.setup,
                    Err(e) => {
                        problem.get_or_insert(e);
                        false
                    }
                };
                if r.state == State::Done && r.outputs != outputs && r.after == after {
                    let (y, problems, warnings) = link.read_all(&names, &dir);
                    (r.y, r.warnings, r.outputs) = (y, warnings, outputs.clone());
                    r.message = (!problems.is_empty()).then(|| problems.join(" "));
                    write_record(&dir, &r);
                } else if r.state == State::Done && r.after != after && r.message.is_none() {
                    r.message = Some("The commands after the run changed. Read the results again.".into());
                }
                let stamp = if r.state == State::Done { format!("{}-{}", r.finished, r.outputs) } else { String::new() };
                Status { record: r, outdated, stamp }
            })
            .collect();
        Ok((study, cases, problem))
    }
}
