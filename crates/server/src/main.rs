mod figure;
mod sheet;
mod store;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use opendoe_core::doe::{Design, DesignSpec, ccd};
use opendoe_core::model::{Fit, Observation, Term, fit, reduce};
use opendoe_core::optimize::{Goal, Optimum, Problem, Solution};
use opendoe_core::{Factor, check_factors};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use store::Store;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Web;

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
    Ok(Json(ccd(&r.factors, &r.design)?))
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
}

async fn simplify(Json(r): Json<ReduceRequest>) -> Reply<Json<Vec<Term>>> {
    heavy(move || Ok(Json(reduce(&r.study.factors, &r.study.observations(r.response), 0.1)?))).await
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
async fn remove(State(s): Db, Path(id): Path<String>) -> Reply<StatusCode> {
    if s.delete(&id)? { Ok(StatusCode::NO_CONTENT) } else { Err(missing()) }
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

/// Refuses requests under another host name, so other websites can't reach the studies through the browser.
async fn local_only(headers: HeaderMap, req: Request, next: Next) -> Response {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |(n, _)| n);
    if matches!(name, "localhost" | "127.0.0.1") {
        next.run(req).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn app(store: Store) -> Router {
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
        .fallback(page)
        .layer(DefaultBodyLimit::max(200 * 1024 * 1024))
        .layer(middleware::from_fn(local_only))
        .with_state(Arc::new(store))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let db = match std::env::var_os("OPENDOE_DB") {
        Some(p) => PathBuf::from(p),
        None => dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("openDOE").join("studies.db"),
    };
    let port: u16 = std::env::var("OPENDOE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4870);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("openDOE is running at http://localhost:{port}");
    println!("Studies are saved in {}", db.display());
    axum::serve(listener, app(Store::open(&db)?)).await?;
    Ok(())
}
