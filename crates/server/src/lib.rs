mod figure;
mod link;
mod runner;
mod sheet;
mod sph;
mod store;

use anyhow::Context;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, FromRef, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use link::Link;
use opendoe_core::doe::{Design, DesignSpec, build};
use opendoe_core::model::{Fit, Observation, Term, fit, reduce};
use opendoe_core::optimize::{Goal, Optimum, Problem, Solution};
use opendoe_core::{Factor, check_factors};
use runner::{Plan, Programs, Runner};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use store::Store;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Web;

#[derive(RustEmbed)]
#[folder = "../../examples"]
struct Examples;

#[derive(Clone)]
struct App {
    store: Arc<Store>,
    runner: Arc<Runner>,
    shell: Option<Arc<dyn Shell>>,
}

/// What the desktop app does for the pages. A browser needs none of it.
pub trait Shell: Send + Sync {
    /// Brings the window to the front.
    fn show(&self);
    /// Asks where to keep a file and writes it. `None` means that the user cancelled.
    fn save(&self, name: String, data: Vec<u8>) -> oneshot::Receiver<Result<Option<PathBuf>, String>>;
}
impl FromRef<App> for Arc<Store> {
    fn from_ref(a: &App) -> Self {
        a.store.clone()
    }
}

struct Failure(StatusCode, String);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}
impl From<String> for Failure {
    fn from(m: String) -> Self {
        Failure(StatusCode::UNPROCESSABLE_ENTITY, m)
    }
}
impl From<rusqlite::Error> for Failure {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("database: {e}");
        Failure(StatusCode::INTERNAL_SERVER_ERROR, "The study could not be saved or loaded.".into())
    }
}
type Reply<T> = Result<T, Failure>;

/// Runs heavy maths and file work away from the threads that answer requests.
async fn heavy<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Reply<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Failure(StatusCode::INTERNAL_SERVER_ERROR, "The calculation stopped unexpectedly.".into()))?
        .map_err(Failure::from)
}

#[derive(Deserialize)]
struct DesignRequest {
    factors: Vec<Factor>,
    design: DesignSpec,
}

async fn design(Json(r): Json<DesignRequest>) -> Reply<Json<Design>> {
    heavy(move || Ok(Json(build(&r.factors, &r.design)?))).await
}

#[derive(Clone, Deserialize)]
struct Case {
    x: Vec<f64>,
    y: Vec<Option<f64>>,
    fit: bool,
}

#[derive(Deserialize)]
struct Study {
    factors: Vec<Factor>,
    runs: Vec<Case>,
    /// Model terms for each result; null means the full quadratic model.
    terms: Vec<Option<Vec<Term>>>,
}

impl Study {
    fn observations(&self, response: usize) -> Vec<Observation> {
        self.runs.iter().map(|r| Observation { x: r.x.clone(), y: r.y.get(response).copied().flatten(), fit: r.fit }).collect()
    }
    fn fit(&self, response: usize) -> Result<Fit, String> {
        let terms = self.terms.get(response).ok_or("Unknown result.")?;
        fit(&self.factors, &self.observations(response), terms.as_deref())
    }
}

/// One entry for each result, so a result without enough data doesn't hide the others.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Ok(Box<Fit>),
    Error(String),
}

async fn analyze(Json(s): Json<Study>) -> Reply<Json<Vec<Outcome>>> {
    heavy(move || {
        check_factors(&s.factors)?;
        Ok(Json(
            (0..s.terms.len())
                .map(|i| s.fit(i).map_or_else(Outcome::Error, |f| Outcome::Ok(Box::new(f))))
                .collect(),
        ))
    })
    .await
}

#[derive(Deserialize)]
struct ReduceRequest {
    #[serde(flatten)]
    study: Study,
    response: usize,
    /// Terms to start from; null means the full quadratic model.
    #[serde(default)]
    start: Option<Vec<Term>>,
}

async fn simplify(Json(r): Json<ReduceRequest>) -> Reply<Json<Vec<Term>>> {
    heavy(move || Ok(Json(reduce(&r.study.factors, &r.study.observations(r.response), r.start.as_deref(), 0.1)?))).await
}

#[derive(Deserialize)]
struct GoalRequest {
    #[serde(flatten)]
    study: Study,
    goals: Vec<Goal>,
    fixed: Vec<Option<f64>>,
}

impl GoalRequest {
    /// Results with neither a goal nor a limit don't need a model.
    fn with_problem<T>(&self, f: impl FnOnce(&Problem, &[usize]) -> Result<T, String>) -> Result<T, String> {
        use opendoe_core::optimize::Aim;
        if self.goals.len() != self.study.terms.len() {
            return Err("The goals don't match the results.".into());
        }
        let used: Vec<usize> = (0..self.goals.len())
            .filter(|i| {
                let g = &self.goals[*i];
                g.aim != Aim::None || g.limit_min.is_some() || g.limit_max.is_some()
            })
            .collect();
        let fits = used.iter().map(|i| self.study.fit(*i)).collect::<Result<Vec<_>, _>>()?;
        let goals: Vec<Goal> = used.iter().map(|i| self.goals[*i].clone()).collect();
        f(&Problem::new(&self.study.factors, &fits, &goals, &self.fixed)?, &used)
    }
}

#[derive(Serialize)]
struct OptimizeReply {
    /// Index of the result behind each entry in `responses` and `ranges`.
    used: Vec<usize>,
    #[serde(flatten)]
    optimum: Optimum,
}

async fn optimize(Json(r): Json<GoalRequest>) -> Reply<Json<OptimizeReply>> {
    heavy(move || r.with_problem(|p, used| Ok(Json(OptimizeReply { used: used.to_vec(), optimum: p.solve() })))).await
}

#[derive(Deserialize)]
struct GridRequest {
    #[serde(flatten)]
    goal: GoalRequest,
    points: Vec<Vec<f64>>,
}

#[derive(Serialize)]
struct GridPoint {
    desirability: f64,
    feasible: bool,
}

/// Overall desirability at many points, for the goal map.
async fn goal_map(Json(r): Json<GridRequest>) -> Reply<Json<Vec<GridPoint>>> {
    heavy(move || {
        let k = r.goal.study.factors.len();
        if r.points.len() > 20_000 || r.points.iter().any(|p| p.len() != k) {
            return Err("The map has too many points or the wrong variables.".into());
        }
        r.goal.with_problem(|p, _| {
            Ok(Json(
                r.points
                    .iter()
                    .map(|x| {
                        let coded: Vec<f64> = x.iter().zip(&r.goal.study.factors).map(|(v, f)| f.code(*v)).collect();
                        let (desirability, violation) = p.overall(&coded);
                        GridPoint { desirability, feasible: violation <= 1e-9 }
                    })
                    .collect(),
            ))
        })
    })
    .await
}

#[derive(Deserialize)]
struct PointRequest {
    #[serde(flatten)]
    goal: GoalRequest,
    x: Vec<f64>,
}

async fn evaluate(Json(r): Json<PointRequest>) -> Reply<Json<Solution>> {
    heavy(move || {
        if r.x.len() != r.goal.study.factors.len() {
            return Err("Enter a value for every variable.".into());
        }
        let coded: Vec<f64> = r.x.iter().zip(&r.goal.study.factors).map(|(v, f)| f.code(*v)).collect();
        r.goal.with_problem(|p, _| Ok(Json(p.solution(&coded))))
    })
    .await
}

#[derive(Deserialize)]
struct FigureQuery {
    #[serde(default)]
    dpi: Option<u32>,
}

async fn convert(Path(format): Path<String>, Query(q): Query<FigureQuery>, body: Bytes) -> Reply<Response> {
    let dpi = q.dpi.unwrap_or(300).clamp(72, 1200);
    let (kind, bytes) = heavy(move || match format.as_str() {
        "pdf" => {
            let svg = std::str::from_utf8(&body).map_err(|_| "The figure is not readable text.")?;
            Ok(("application/pdf", figure::svg_to_pdf(svg)?))
        }
        "png" => Ok(("image/png", figure::png_with_dpi(&body, dpi)?)),
        "tiff" => Ok(("image/tiff", figure::png_to_tiff(&body, dpi)?)),
        _ => Err("Unknown figure format.".into()),
    })
    .await?;
    Ok(([(header::CONTENT_TYPE, kind)], bytes).into_response())
}

async fn sheet_write(Json(t): Json<sheet::Table>) -> Reply<Response> {
    let bytes = heavy(move || sheet::write(&t).map_err(|e| format!("The Excel file could not be made: {e}"))).await?;
    Ok(([(header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")], bytes).into_response())
}

async fn sheet_read(body: Bytes) -> Reply<Json<Vec<Vec<Value>>>> {
    heavy(move || Ok(Json(sheet::read(&body)?))).await
}

type Db = State<Arc<Store>>;

fn missing() -> Failure {
    Failure(StatusCode::NOT_FOUND, "This study no longer exists.".into())
}

async fn list(State(s): Db) -> Reply<Response> {
    Ok(Json(s.list()?).into_response())
}
async fn create(State(s): Db, Json(body): Json<Value>) -> Reply<Json<Value>> {
    Ok(Json(json!({ "id": s.create(&body)? })))
}
async fn load(State(s): Db, Path(id): Path<String>) -> Reply<Response> {
    let body = s.get(&id)?.ok_or_else(missing)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], body).into_response())
}
async fn save(State(s): Db, Path(id): Path<String>, Json(body): Json<Value>) -> Reply<StatusCode> {
    if s.save(&id, &body)? { Ok(StatusCode::NO_CONTENT) } else { Err(missing()) }
}
async fn remove(State(a): State<App>, Path(id): Path<String>) -> Reply<StatusCode> {
    a.runner.stop(Some(&id));
    if a.store.delete(&id)? { Ok(StatusCode::NO_CONTENT) } else { Err(missing()) }
}

const PATHS: [&str; 4] = ["openfoam", "openflow", "scflow", "runs"];

async fn solvers(State(s): Db) -> Reply<Json<Value>> {
    heavy(move || {
        let p = Programs::find(&s);
        let set: Vec<_> = PATHS.iter().map(|k| (k.to_string(), json!(s.setting(k)))).collect();
        Ok(Json(json!({
            "openfoam": p.openfoam, "openflow": p.openflow, "scflow": p.scflow, "runs": runner::runs_root(&s),
            "set": set.into_iter().collect::<serde_json::Map<_, _>>(),
        })))
    })
    .await
}

#[derive(Deserialize)]
struct Setting {
    key: String,
    value: String,
}

async fn set_solver(State(s): Db, Json(r): Json<Setting>) -> Reply<StatusCode> {
    heavy(move || {
        let value = if r.value.trim().is_empty() { String::new() } else { runner::resolve(&r.key, &r.value)? };
        s.set(&r.key, &value).map_err(|_| "The setting could not be saved.".to_string())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct FolderQuery {
    #[serde(default)]
    path: String,
}

async fn folders(Query(q): Query<FolderQuery>) -> Reply<Json<Value>> {
    heavy(move || {
        let path = if q.path.trim().is_empty() { dirs::home_dir().unwrap_or_default() } else { PathBuf::from(q.path.trim()) };
        let list = std::fs::read_dir(&path).map_err(|_| format!("{} could not be opened.", path.display()))?;
        let mut names: Vec<String> = Vec::new();
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') && e.path().is_dir() {
                names.push(name);
            }
        }
        names.sort_by_key(|n| n.to_lowercase());
        let paths: Vec<_> = names.iter().map(|n| json!({ "name": n, "path": path.join(n) })).collect();
        Ok(Json(json!({ "path": path, "parent": path.parent(), "folders": paths })))
    })
    .await
}

async fn inspect(State(s): Db, Json(l): Json<Link>) -> Reply<Response> {
    heavy(move || {
        let post = Programs::find(&s).openflow;
        Ok(Json(l.inspect(post.as_deref())?).into_response())
    })
    .await
}

#[derive(Deserialize)]
struct FileRequest {
    template: String,
    file: String,
}
async fn show(Json(r): Json<FileRequest>) -> Reply<Response> {
    heavy(move || Ok(Json(link::show(std::path::Path::new(&r.template), &r.file)?).into_response())).await
}

/// The folder of one case of a study.
fn case_dir(s: &Store, id: &str, case: usize) -> Result<(Plan, PathBuf), String> {
    let plan = Plan::load(s, id)?;
    let dir = runner::case_dir(&runner::study_dir(s, &plan, id), case);
    Ok((plan, dir))
}

#[derive(Deserialize)]
struct PreviewRequest {
    case: usize,
    output: Option<link::Output>,
}
/// Without an output it lists the result files.
async fn preview(State(s): Db, Path(id): Path<String>, Json(r): Json<PreviewRequest>) -> Reply<Response> {
    heavy(move || {
        let (plan, dir) = case_dir(&s, &id, r.case)?;
        Ok(match r.output {
            None => Json(link::result_files(&dir)).into_response(),
            Some(o) => Json(link::preview(plan.link()?, &dir, &o)?).into_response(),
        })
    })
    .await
}

async fn runs(State(a): State<App>, Path(id): Path<String>) -> Reply<Json<Value>> {
    heavy(move || {
        let (dir, cases, problem) = a.runner.status(&a.store, &id)?;
        Ok(Json(json!({ "dir": dir, "cases": cases, "problem": problem })))
    })
    .await
}

#[derive(Deserialize)]
struct Cases {
    #[serde(default)]
    cases: Vec<usize>,
}
async fn run_action(State(a): State<App>, Path((id, action)): Path<(String, String)>, Json(r): Json<Cases>) -> Reply<StatusCode> {
    heavy(move || match action.as_str() {
        "start" => a.runner.start(&a.store, &id, &r.cases, false),
        "collect" => a.runner.start(&a.store, &id, &r.cases, true),
        "stop" => {
            a.runner.stop(Some(&id));
            Ok(())
        }
        _ => Err("Unknown action.".into()),
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn log(State(s): Db, Path((id, case)): Path<(String, usize)>) -> Reply<String> {
    heavy(move || Ok(runner::log_tail(&case_dir(&s, &id, case)?.1, 60_000))).await
}

/// Copies a small ready-made case next to the simulations and makes a study that uses it.
async fn example(State(s): Db, Path(name): Path<String>) -> Reply<Json<Value>> {
    heavy(move || {
        let study = Examples::get(&format!("{name}/study.json")).ok_or("Unknown example.")?;
        let mut body: Value = serde_json::from_slice(&study.data).map_err(|e| e.to_string())?;
        let dir = runner::runs_root(&s).join("examples").join(&name);
        let prefix = format!("{name}/case/");
        for f in Examples::iter().filter(|f| f.starts_with(&prefix)) {
            let to = dir.join(&f[prefix.len()..]);
            // The user may have changed the copy.
            if let (false, Some(data), Some(parent)) = (to.exists(), Examples::get(&f), to.parent()) {
                std::fs::create_dir_all(parent).and_then(|()| std::fs::write(&to, data.data)).map_err(|e| format!("The example could not be copied: {e}"))?;
            }
        }
        body["link"]["template"] = json!(dir);
        let factors: Vec<Factor> = serde_json::from_value(body["factors"].clone()).map_err(|e| e.to_string())?;
        let design: DesignSpec = serde_json::from_value(body["design"].clone()).map_err(|e| e.to_string())?;
        let empty: Vec<Option<f64>> = vec![None; body["responses"].as_array().map_or(0, Vec::len)];
        let mut runs = serde_json::to_value(build(&factors, &design)?.runs).map_err(|e| e.to_string())?;
        for r in runs.as_array_mut().into_iter().flatten() {
            r["y"] = json!(empty);
        }
        body["runs"] = runs;
        Ok(Json(json!({ "id": s.create(&body).map_err(|e| e.to_string())? })))
    })
    .await
}

fn no_window() -> Failure {
    Failure(StatusCode::NOT_FOUND, "openDOE runs without its own window.".into())
}

async fn window_show(State(a): State<App>) -> Reply<StatusCode> {
    a.shell.ok_or_else(no_window)?.show();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct SaveQuery {
    name: String,
}

async fn window_save(State(a): State<App>, Query(q): Query<SaveQuery>, body: Bytes) -> Reply<Json<Value>> {
    let name = std::path::Path::new(&q.name).file_name().map_or("openDOE".into(), |n| n.to_string_lossy().into_owned());
    let answer = a.shell.ok_or_else(no_window)?.save(name, body.into());
    let path = answer.await.map_err(|_| "The file was not saved.".to_string())??;
    Ok(Json(json!({ "path": path })))
}

async fn page(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Web::get(path) {
        Some(f) => {
            let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
            let kind = mime_guess::from_path(path).first_or_octet_stream();
            ([(header::CONTENT_TYPE, kind.as_ref()), (header::CACHE_CONTROL, cache)], f.data).into_response()
        }
        None if path == "index.html" => {
            (StatusCode::SERVICE_UNAVAILABLE, "The web pages are not built yet. Run: npm run build (in web)").into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Refuses requests under another host name or from another website, because openDOE can read files and start programs.
async fn local_only(headers: HeaderMap, req: Request, next: Next) -> Response {
    let local = |host: &str| matches!(host.rsplit_once(':').map_or(host, |(n, _)| n), "localhost" | "127.0.0.1");
    let text = |h| headers.get(h).map(|v: &HeaderValue| v.to_str().unwrap_or(""));
    let origin = text(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://").is_some_and(local));
    if origin && local(text(header::HOST).unwrap_or("")) {
        next.run(req).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn app(state: App) -> Router {
    Router::new()
        .route("/api/projects", get(list).post(create))
        .route("/api/projects/{id}", get(load).put(save).delete(remove))
        .route("/api/design", post(design))
        .route("/api/analyze", post(analyze))
        .route("/api/simplify", post(simplify))
        .route("/api/optimize", post(optimize))
        .route("/api/goal-map", post(goal_map))
        .route("/api/evaluate", post(evaluate))
        .route("/api/figure/{format}", post(convert))
        .route("/api/sheet/write", post(sheet_write))
        .route("/api/sheet/read", post(sheet_read))
        .route("/api/solvers", get(solvers).put(set_solver))
        .route("/api/folders", get(folders))
        .route("/api/link/inspect", post(inspect))
        .route("/api/link/file", post(show))
        .route("/api/runs/{id}", get(runs))
        .route("/api/runs/{id}/preview", post(preview))
        .route("/api/runs/{id}/log/{case}", get(log))
        .route("/api/runs/{id}/{action}", post(run_action))
        .route("/api/example/{name}", post(example))
        .route("/api/window/show", post(window_show))
        .route("/api/window/save", post(window_save))
        .fallback(page)
        .layer(DefaultBodyLimit::max(200 * 1024 * 1024))
        .layer(middleware::from_fn(local_only))
        .with_state(state)
}

/// Sends one short request to the program that holds the port.
fn ask(port: u16, method: &str, path: &str) -> std::io::Result<String> {
    use std::io::{Read, Write};
    let wait = std::time::Duration::from_secs(3);
    let mut c = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), wait)?;
    c.set_read_timeout(Some(wait))?;
    write!(c, "{method} {path} HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    let mut answer = Vec::new();
    c.take(64 * 1024).read_to_end(&mut answer)?;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

/// Whether the program that holds the port is openDOE itself.
pub fn already_running(port: u16) -> bool {
    ask(port, "GET", "/").is_ok_and(|p| p.contains("<title>openDOE</title>"))
}

/// Brings the window of a running desktop app to the front. False if it has no window.
pub fn show_running(port: u16) -> bool {
    ask(port, "POST", "/api/window/show").is_ok_and(|a| a.starts_with("HTTP/1.1 204"))
}

pub fn wanted_port() -> u16 {
    std::env::var("OPENDOE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4870)
}

pub async fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port)).await
}

pub struct Server {
    listener: TcpListener,
    state: App,
    pub url: String,
    pub db: PathBuf,
}

impl Server {
    pub fn new(listener: TcpListener, shell: Option<Arc<dyn Shell>>) -> anyhow::Result<Self> {
        let db = match std::env::var_os("OPENDOE_DB") {
            Some(p) => PathBuf::from(p),
            None => dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("openDOE").join("studies.db"),
        };
        let url = format!("http://localhost:{}", listener.local_addr()?.port());
        let store = Store::open(&db).with_context(|| format!("The studies in {} could not be opened", db.display()))?;
        Ok(Self { listener, state: App { store: Arc::new(store), runner: Arc::default(), shell }, url, db })
    }
    pub fn runs(&self) -> Runs {
        Runs(self.state.runner.clone())
    }
    pub async fn serve(self) -> std::io::Result<()> {
        axum::serve(self.listener, app(self.state)).await
    }
}

/// The simulations that this program started.
#[derive(Clone)]
pub struct Runs(Arc<Runner>);

impl Runs {
    pub fn busy(&self) -> bool {
        self.0.busy()
    }
    /// Stops every simulation and waits a few seconds for the solvers to end.
    pub async fn stop(&self) {
        self.0.stop(None);
        for _ in 0..50 {
            if !self.0.busy() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
}

pub async fn asked_to_close() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut term) = signal(SignalKind::terminate()) else { return };
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
    }
    #[cfg(windows)]
    {
        let Ok(mut close) = tokio::signal::windows::ctrl_close() else { return };
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = close.recv() => {} }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl Shell for Fake {
        fn show(&self) {}
        fn save(&self, name: String, data: Vec<u8>) -> oneshot::Receiver<Result<Option<PathBuf>, String>> {
            let (send, receive) = oneshot::channel();
            let _ = send.send(if data.is_empty() { Ok(None) } else { Ok(Some(PathBuf::from(name))) });
            receive
        }
    }

    async fn start(shell: Option<Arc<dyn Shell>>) -> u16 {
        let listener = listen(0).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let store = Store::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let state = App { store: Arc::new(store), runner: Arc::default(), shell };
        tokio::spawn(async move { axum::serve(listener, app(state)).await });
        port
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn window_requests() {
        let browser = start(None).await;
        assert!(!show_running(browser));
        assert!(ask(browser, "POST", "/api/window/save?name=a.csv").unwrap().starts_with("HTTP/1.1 404"));
        let desktop = start(Some(Arc::new(Fake))).await;
        assert!(show_running(desktop));
        assert!(ask(desktop, "POST", "/api/window/save?name=a.csv").unwrap().ends_with(r#"{"path":null}"#));
        let Json(saved) = window_save(
            State(App { store: Arc::new(Store::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap()), runner: Arc::default(), shell: Some(Arc::new(Fake)) }),
            Query(SaveQuery { name: "../../a.csv".into() }),
            Bytes::from_static(b"1"),
        )
        .await
        .unwrap_or_else(|f| panic!("{}", f.1));
        assert_eq!(saved["path"], "a.csv");
    }
}
