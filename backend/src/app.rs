use crate::{
    auth,
    config::Config,
    database,
    error::ApiError,
    modules::monitoring::{Metrics, Process},
};
use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use sqlx::SqlitePool;
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, atomic::AtomicU64},
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, RwLock, broadcast};
use tower_http::services::{ServeDir, ServeFile};
#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub setup_token: Arc<str>,
    pub dummy_hash: Arc<str>,
    pub metrics: Arc<RwLock<Option<Metrics>>>,
    pub processes: Arc<RwLock<Vec<Process>>>,
    pub metrics_tx: broadcast::Sender<Metrics>,
    pub sample_seconds: Arc<AtomicU64>,
    pub retention_days: Arc<AtomicU64>,
    pub files: Arc<cap_std::fs::Dir>,
    limits: Arc<Mutex<HashMap<String, (Instant, u32)>>>,
    pub privileged_lock: Arc<Mutex<()>>,
    pub websocket_slots: Arc<tokio::sync::Semaphore>,
    pub log_websocket_slots: Arc<tokio::sync::Semaphore>,
    pub job_tx: tokio::sync::mpsc::Sender<crate::api::QueuedJob>,
}
impl AppState {
    pub async fn initialize(config: Config) -> anyhow::Result<Self> {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        std::fs::create_dir_all(&config.data_dir)?;
        std::fs::set_permissions(&config.data_dir, std::fs::Permissions::from_mode(0o700))?;
        std::fs::create_dir_all(&config.file_root)?;
        let db = database::open(&config.data_dir.join("linuxpilot.db")).await?;
        std::fs::set_permissions(
            config.data_dir.join("linuxpilot.db"),
            std::fs::Permissions::from_mode(0o600),
        )?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&db)
            .await?;
        let token_path = config.data_dir.join("setup-token");
        let setup_token = if count == 0 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&token_path)
            {
                Ok(mut f) => {
                    use std::io::Write;
                    let token = auth::random_token();
                    writeln!(f, "{token}")?;
                    token
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let m = std::fs::symlink_metadata(&token_path)?;
                    anyhow::ensure!(
                        m.is_file() && m.permissions().mode() & 0o077 == 0,
                        "setup-token must be a private regular file"
                    );
                    std::fs::read_to_string(token_path)?.trim().to_string()
                }
                Err(e) => return Err(e.into()),
            }
        } else {
            let _ = std::fs::remove_file(token_path);
            auth::random_token()
        };
        let sample: u64 = sqlx::query_scalar::<_, String>(
            "SELECT value FROM settings WHERE key='sample_seconds'",
        )
        .fetch_optional(&db)
        .await?
        .and_then(|v| v.parse().ok())
        .filter(|v| (2..=60).contains(v))
        .unwrap_or(config.sample_seconds);
        let retention: u64 = sqlx::query_scalar::<_, String>(
            "SELECT value FROM settings WHERE key='retention_days'",
        )
        .fetch_optional(&db)
        .await?
        .and_then(|v| v.parse().ok())
        .filter(|v| (1..=30).contains(v))
        .unwrap_or(config.retention_days);
        let files =
            cap_std::fs::Dir::open_ambient_dir(&config.file_root, cap_std::ambient_authority())?;
        let dummy_hash = auth::hash_password(auth::random_token())
            .await
            .map_err(|_| anyhow::anyhow!("password initialization failed"))?;
        let _ = sqlx::query(
            "UPDATE operation_jobs SET status='failed',code='interrupted',message='Server restarted before job completed',finished_at=? WHERE status IN ('queued','running')",
        )
        .bind(database::now())
        .execute(&db)
        .await;
        let (job_tx, job_rx) = tokio::sync::mpsc::channel(32);
        let state = Self {
            db,
            config: Arc::new(config),
            setup_token: setup_token.into(),
            dummy_hash: dummy_hash.into(),
            metrics: Arc::new(RwLock::new(None)),
            processes: Arc::new(RwLock::new(Vec::new())),
            metrics_tx: broadcast::channel(16).0,
            sample_seconds: Arc::new(AtomicU64::new(sample)),
            retention_days: Arc::new(AtomicU64::new(retention)),
            files: Arc::new(files),
            limits: Arc::new(Mutex::new(HashMap::new())),
            privileged_lock: Arc::new(Mutex::new(())),
            websocket_slots: Arc::new(tokio::sync::Semaphore::new(32)),
            log_websocket_slots: Arc::new(tokio::sync::Semaphore::new(16)),
            job_tx,
        };
        tokio::spawn(crate::api::run_job_worker(state.clone(), job_rx));
        Ok(state)
    }
}
pub fn router(s: AppState) -> Router {
    let api = Router::new()
        .route("/auth/status", get(auth::status))
        .route("/auth/setup", post(auth::setup))
        .route("/auth/login", post(auth::login))
        .route("/auth/me", get(auth::me))
        .route("/auth/password", put(auth::change_password))
        .route("/auth/logout", post(auth::logout))
        .route("/system", get(crate::api::system))
        .route("/metrics", get(crate::api::metrics))
        .route("/metrics/history", get(crate::api::history))
        .route("/processes", get(crate::api::processes))
        .route("/users", get(crate::api::users))
        .route("/users/{username}/ssh-keys", get(crate::api::user_ssh_keys))
        .route("/groups", get(crate::api::groups))
        .route("/services", get(crate::api::services))
        .route("/services/{name}", get(crate::api::service_detail))
        .route("/logs", get(crate::api::logs))
        .route("/network", get(crate::api::network))
        .route("/firewall", get(crate::api::firewall))
        .route("/storage", get(crate::api::storage))
        .route("/packages", get(crate::api::packages))
        .route("/packages/updates", get(crate::api::package_updates))
        .route("/packages/preview", post(crate::api::package_preview))
        .route("/packages/{name}", get(crate::api::package_detail))
        .route("/ssh", get(crate::api::ssh))
        .route("/docker", get(crate::api::docker))
        .route("/scheduler", get(crate::api::scheduler))
        .route("/security/overview", get(crate::api::security))
        .route("/files", get(crate::modules::filesystem::list))
        .route(
            "/files/content",
            get(crate::modules::filesystem::read).put(crate::modules::filesystem::write),
        )
        .route("/files/directory", post(crate::modules::filesystem::mkdir))
        .route(
            "/files/rename",
            post(crate::modules::filesystem::rename_entry),
        )
        .route("/files/copy", post(crate::modules::filesystem::copy_entry))
        .route(
            "/files/delete",
            post(crate::modules::filesystem::delete_entry),
        )
        .route("/files/download", get(crate::modules::filesystem::download))
        .route("/files/upload", post(crate::modules::filesystem::upload))
        .route("/files/acl", get(crate::modules::filesystem::acl))
        .route("/operations", post(crate::api::operate))
        .route("/operations/async", post(crate::api::operate_async))
        .route("/capabilities", get(crate::api::capabilities))
        .route(
            "/settings",
            get(crate::api::settings).put(crate::api::update_settings),
        )
        .route("/settings/export", get(crate::api::export_settings))
        .route(
            "/accounts",
            get(crate::api::accounts).post(crate::api::create_account),
        )
        .route("/accounts/{id}", put(crate::api::update_account))
        .route(
            "/sessions",
            get(crate::api::sessions).delete(crate::api::revoke_sessions),
        )
        .route("/audit", get(crate::api::audit_log))
        .route("/jobs", get(crate::api::jobs))
        .route("/jobs/{id}", get(crate::api::job_detail))
        .route("/ws/metrics", get(crate::websocket::metrics))
        .route("/ws/logs", get(crate::websocket::logs))
        .fallback(|| async {
            ApiError(
                StatusCode::NOT_FOUND,
                "not_found",
                "Unknown API endpoint".into(),
            )
        });
    let web = ServeDir::new(&s.config.web_dir)
        .not_found_service(ServeFile::new(s.config.web_dir.join("index.html")));
    Router::new()
        .nest("/api/v1", api)
        .fallback_service(web)
        .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024))
        .layer(middleware::from_fn_with_state(s.clone(), guard))
        .with_state(s)
}
async fn guard(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    if path.starts_with("/api/") {
        let ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip().to_string())
            .unwrap_or_else(|| "local".into());
        let login = path == "/api/v1/auth/login" || path == "/api/v1/auth/setup";
        let key = format!("{}:{ip}", if login { "auth" } else { "api" });
        let mut limits = s.limits.lock().await;
        if limits.len() >= 10000 {
            limits.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(60));
        }
        if limits.len() >= 10000 && !limits.contains_key(&key) {
            return ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "Try again later".into(),
            )
            .into_response();
        }
        let item = limits.entry(key).or_insert((Instant::now(), 0));
        if item.0.elapsed() >= Duration::from_secs(60) {
            *item = (Instant::now(), 0);
        }
        item.1 += 1;
        if item.1 > if login { 8 } else { 600 } {
            return ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "Too many requests; try again in a minute".into(),
            )
            .into_response();
        }
        drop(limits);
        if !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
            if req.headers().get("origin").and_then(|v| v.to_str().ok())
                != Some(&s.config.public_origin)
            {
                return ApiError(
                    StatusCode::FORBIDDEN,
                    "invalid_origin",
                    "Request origin is not permitted".into(),
                )
                .into_response();
            }
            if !login {
                match auth::from_headers(&s, req.headers()).await {
                    Ok(a)
                        if auth::constant_eq(
                            req.headers()
                                .get("x-csrf-token")
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or(""),
                            &a.csrf,
                        ) => {}
                    Ok(_) => {
                        return ApiError(
                            StatusCode::FORBIDDEN,
                            "invalid_csrf",
                            "CSRF token is missing or invalid".into(),
                        )
                        .into_response();
                    }
                    Err(e) => return e.into_response(),
                }
            }
        }
    }
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    h.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
    h.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    h.insert(header::CONTENT_SECURITY_POLICY,"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'".parse().unwrap());
    h.insert(
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()".parse().unwrap(),
    );
    if path.starts_with("/api/") {
        h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    }
    if s.config.secure_cookies {
        h.insert(
            header::STRICT_TRANSPORT_SECURITY,
            "max-age=31536000".parse().unwrap(),
        );
    }
    response
}
