use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use linuxpilot::{
    app::{AppState, router},
    auth,
    config::Config,
    database::now,
};
use serde_json::{Value, json};
use tower::ServiceExt;
struct Fixture {
    _dir: tempfile::TempDir,
    state: AppState,
    app: Router,
}
impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config {
            data_dir: dir.path().join("data"),
            file_root: dir.path().join("files"),
            helper_socket: dir.path().join("missing-helper.sock"),
            ..Config::default()
        };
        let state = AppState::initialize(cfg).await.unwrap();
        let app = router(state.clone());
        Self {
            _dir: dir,
            state,
            app,
        }
    }
    async fn session(&self, role: &str) -> (String, String, String) {
        let id = uuid::Uuid::new_v4().to_string();
        let token = auth::random_token();
        let csrf = auth::random_token();
        sqlx::query(
            "INSERT INTO users(id,username,password_hash,role_id,created_at) VALUES(?,?,?,?,?)",
        )
        .bind(&id)
        .bind(&id)
        .bind("not-a-password-hash")
        .bind(role)
        .bind(now())
        .execute(&self.state.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO sessions VALUES(?,?,?,?,?)")
            .bind(auth::digest(&token))
            .bind(&id)
            .bind(&csrf)
            .bind(now())
            .bind(now() + 3600)
            .execute(&self.state.db)
            .await
            .unwrap();
        (format!("linuxpilot_session={token}"), csrf, id)
    }
    async fn call(
        &self,
        method: &str,
        path: &str,
        session: Option<&(String, String, String)>,
        body: Value,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header("content-type", "application/json")
            .header("origin", "http://127.0.0.1:8080");
        if let Some((cookie, csrf, _)) = session {
            builder = builder
                .header("cookie", cookie)
                .header("x-csrf-token", csrf);
        }
        let r = self
            .app
            .clone()
            .oneshot(builder.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = r.status();
        let bytes = r.into_body().collect().await.unwrap().to_bytes();
        let payload = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, payload)
    }
}
#[tokio::test]
async fn setup_login_logout_and_migration() {
    let f = Fixture::new().await;
    assert_eq!(
        f.call("GET", "/auth/status", None, Value::Null).await.1["setup_required"],
        true
    );
    let (_, bad) = f
        .call(
            "POST",
            "/auth/setup",
            None,
            json!({"username":"admin","password":"a-long-password","setup_token":"wrong"}),
        )
        .await;
    assert_eq!(bad["error"]["code"], "invalid_setup_token");
    assert!(!bad.to_string().contains(f.state.setup_token.as_ref()));
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert_eq!(users, 0);
    let data = json!({"username":"admin","password":"a-long-password","setup_token":format!(" \n{}\t ",f.state.setup_token.as_ref())});
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/setup")
        .header("origin", "http://127.0.0.1:8080")
        .header("content-type", "application/json")
        .body(Body::from(data.to_string()))
        .unwrap();
    let response = f.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let session = (
        cookie.split(';').next().unwrap().into(),
        body["csrf"].as_str().unwrap().into(),
        String::new(),
    );
    assert!(!f.state.config.data_dir.join("setup-token").exists());
    let (_, me) = f.call("GET", "/auth/me", Some(&session), Value::Null).await;
    assert_eq!(me["role"], "administrator");
    assert!(me.get("password_hash").is_none());
    assert_eq!(
        f.call("POST", "/auth/setup", None, data).await.0,
        StatusCode::CONFLICT
    );
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users")
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert_eq!(
        f.call("POST", "/auth/logout", Some(&session), json!({}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        f.call("GET", "/auth/me", Some(&session), Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        f.call(
            "POST",
            "/auth/login",
            None,
            json!({"username":"admin","password":"wrong"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        f.call(
            "POST",
            "/auth/login",
            None,
            json!({"username":"admin","password":"a-long-password"})
        )
        .await
        .0,
        StatusCode::OK
    );
    // Opening an existing DB reapplies migrations safely without data loss.
    let reopened = linuxpilot::database::open(&f.state.config.data_dir.join("linuxpilot.db"))
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&reopened)
        .await
        .unwrap();
    assert_eq!(count, 1);
}
#[tokio::test]
async fn protects_every_inventory_route() {
    let f = Fixture::new().await;
    for path in [
        "/system",
        "/metrics",
        "/metrics/history",
        "/processes",
        "/users",
        "/groups",
        "/services",
        "/logs",
        "/network",
        "/firewall",
        "/storage",
        "/packages",
        "/ssh",
        "/docker",
        "/scheduler",
        "/security/overview",
        "/files",
        "/settings",
        "/accounts",
        "/audit",
        "/sessions",
        "/capabilities",
    ] {
        assert_eq!(
            f.call("GET", path, None, Value::Null).await.0,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
    }
}
#[tokio::test]
async fn csrf_origin_rbac_and_expiration() {
    let f = Fixture::new().await;
    let viewer = f.session("viewer").await;
    let admin = f.session("administrator").await;
    assert_eq!(
        f.call("GET", "/users", Some(&viewer), Value::Null).await.0,
        StatusCode::OK
    );
    let settings = json!({"sample_seconds":2,"retention_days":1});
    assert_eq!(
        f.call("PUT", "/settings", Some(&viewer), settings.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let missing = (admin.0.clone(), "wrong".into(), admin.2.clone());
    assert_eq!(
        f.call("PUT", "/settings", Some(&missing), settings.clone())
            .await
            .1["error"]["code"],
        "invalid_csrf"
    );
    let req = Request::builder()
        .method("PUT")
        .uri("/api/v1/settings")
        .header("origin", "https://evil.example")
        .header("cookie", &admin.0)
        .header("x-csrf-token", &admin.1)
        .header("content-type", "application/json")
        .body(Body::from(settings.to_string()))
        .unwrap();
    assert_eq!(
        f.app.clone().oneshot(req).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call("PUT", "/settings", Some(&admin), settings).await.0,
        StatusCode::OK
    );
    assert_eq!(
        f.call(
            "PUT",
            "/settings",
            Some(&admin),
            json!({"sample_seconds":0,"retention_days":365})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    sqlx::query("UPDATE sessions SET expires_at=0")
        .execute(&f.state.db)
        .await
        .unwrap();
    assert_eq!(
        f.call("GET", "/auth/me", Some(&admin), Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn safe_helper_failure_is_audited_without_passwords() {
    let f = Fixture::new().await;
    let admin = f.session("administrator").await;
    let op = json!({"operation":{"operation":"set_password","username":"testuser","password":"sensitive-passphrase"},"confirmed":false});
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), op.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let mut op = op;
    op["confirmed"] = json!(true);
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), op).await.0,
        StatusCode::NOT_IMPLEMENTED
    );
    let (_, audit) = f.call("GET", "/audit", Some(&admin), Value::Null).await;
    assert!(audit.to_string().contains("requested"));
    assert!(!audit.to_string().contains("sensitive-passphrase"));
    assert!(audit.to_string().contains("denied_or_failed"));
}
#[tokio::test]
async fn file_capabilities_prevent_traversal_symlinks_and_fifo() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new().await;
    let admin = f.session("administrator").await;
    let outside = f._dir.path().join("secret");
    std::fs::write(&outside, "DO_NOT_EXPOSE").unwrap();
    symlink(&outside, f.state.config.file_root.join("escape")).unwrap();
    symlink(f._dir.path(), f.state.config.file_root.join("parent")).unwrap();
    for path in [
        "/files/content?path=../secret",
        "/files/content?path=escape",
        "/files?path=parent",
    ] {
        assert_ne!(
            f.call("GET", path, Some(&admin), Value::Null).await.0,
            StatusCode::OK,
            "{path}"
        );
    }
    assert_ne!(
        f.call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"parent/secret","content":"BAD","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        f.call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"escape","content":"SAFE","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(std::fs::read_to_string(outside).unwrap(), "DO_NOT_EXPOSE");
    assert_eq!(
        f.call(
            "GET",
            "/files/content?path=escape",
            Some(&admin),
            Value::Null
        )
        .await
        .1["content"],
        "SAFE"
    );
    let path = std::ffi::CString::new(
        f.state
            .config
            .file_root
            .join("fifo")
            .as_os_str()
            .as_encoded_bytes(),
    )
    .unwrap();
    unsafe {
        libc::mkfifo(path.as_ptr(), 0o600);
    }
    let r = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        f.call("GET", "/files/content?path=fifo", Some(&admin), Value::Null),
    )
    .await
    .unwrap();
    assert_eq!(r.0, StatusCode::BAD_REQUEST);
}
#[tokio::test]
async fn roles_cannot_self_escalate_or_disable_last_admin() {
    let f = Fixture::new().await;
    let admin = f.session("administrator").await;
    let viewer = f.session("viewer").await;
    assert_eq!(
        f.call(
            "PUT",
            &format!("/accounts/{}", viewer.2),
            Some(&viewer),
            json!({"role":"administrator","disabled":false})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call(
            "PUT",
            &format!("/accounts/{}", admin.2),
            Some(&admin),
            json!({"role":"viewer","disabled":true})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "PUT",
            &format!("/accounts/{}", viewer.2),
            Some(&admin),
            json!({"role":"operator","disabled":false})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        f.call("GET", "/auth/me", Some(&viewer), Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn login_rate_is_bounded_and_errors_are_structured() {
    let f = Fixture::new().await;
    for _ in 0..8 {
        assert_eq!(
            f.call(
                "POST",
                "/auth/setup",
                None,
                json!({"username":"admin","password":"long-password","setup_token":"bad"})
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    let (code, body) = f.call("POST", "/auth/setup", None, json!({})).await;
    assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["code"], "rate_limited");
    assert_eq!(
        f.call("GET", "/unknown", None, Value::Null).await.1["error"]["code"],
        "not_found"
    );
}
#[tokio::test]
async fn real_collector_persists_and_broadcasts() {
    let f = Fixture::new().await;
    f.state
        .sample_seconds
        .store(2, std::sync::atomic::Ordering::Relaxed);
    let mut rx = f.state.metrics_tx.subscribe();
    linuxpilot::modules::monitoring::start(f.state.clone());
    let m = tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(m.memory_total > 0);
    assert!(!m.hostname.is_empty());
    assert!(!m.cores.is_empty());
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM metrics")
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert!(count > 0);
}

#[tokio::test]
async fn malformed_requests_are_structured_and_helper_does_not_trust_user_socket() {
    let f = Fixture::new().await;
    let admin = f.session("administrator").await;
    let (status, body) = f
        .call(
            "PUT",
            "/settings",
            Some(&admin),
            json!({"sample_seconds":"invalid","retention_days":1}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_json");
    assert_eq!(
        f.call("GET", "/logs?priority=banana", Some(&admin), Value::Null)
            .await
            .1["error"]["code"],
        "invalid_input"
    );
    assert_eq!(
        f.call(
            "POST",
            "/operations",
            Some(&admin),
            json!({"operation":{"operation":"create_user","username":"x;id"},"confirmed":true})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    // A service-user socket must never receive the request or password.
    if unsafe { libc::geteuid() } != 0 {
        let listener = tokio::net::UnixListener::bind(&f.state.config.helper_socket).unwrap();
        let receiver = tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut data = Vec::new();
            socket.read_to_end(&mut data).await.unwrap();
            data
        });
        let op = json!({"operation":{"operation":"set_password","username":"alice","password":"must-stay-private"},"confirmed":true});
        assert_eq!(
            f.call("POST", "/operations", Some(&admin), op).await.0,
            StatusCode::FORBIDDEN
        );
        assert!(receiver.await.unwrap().is_empty());
    }
}
