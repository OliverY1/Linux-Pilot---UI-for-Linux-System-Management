use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use linuxpilot::{
    app::{AppState, router},
    auth::{self, AdminSession},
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
#[derive(Clone, Copy, PartialEq)]
enum Access {
    /// A signed-in Linux account with limited (read-only) access.
    Limited,
    /// A sudo member with administrative access turned on.
    Administrative,
}
use Access::{Administrative, Limited};
type Session = (String, String, String);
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
    /// A session as the helper would have created it. Administrative sessions
    /// get an administrator token; with no helper running, any root operation
    /// still fails at the helper boundary.
    async fn session(&self, access: Access) -> Session {
        let username = format!("user{}", &auth::random_token()[..8]);
        self.session_for(&username, access).await
    }
    async fn session_for(&self, username: &str, access: Access) -> Session {
        let token = auth::random_token();
        let csrf = auth::random_token();
        let hash = auth::digest(&token);
        sqlx::query("INSERT INTO sessions(token_hash,username,uid,can_administer,csrf,created_at,expires_at) VALUES(?,?,?,?,?,?,?)")
            .bind(&hash)
            .bind(username)
            .bind(1000)
            .bind(access == Administrative)
            .bind(&csrf)
            .bind(now())
            .bind(now() + 3600)
            .execute(&self.state.db)
            .await
            .unwrap();
        if access == Administrative {
            self.state.admin_sessions.lock().unwrap().insert(
                hash,
                AdminSession {
                    token: auth::random_token(),
                    validated: std::time::Instant::now(),
                },
            );
        }
        (
            format!("linuxpilot_session={token}"),
            csrf,
            username.to_string(),
        )
    }
    async fn call(
        &self,
        method: &str,
        path: &str,
        session: Option<&Session>,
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
async fn linux_sign_in_needs_the_helper_and_application_accounts_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    // A setup token left behind by LinuxPilot 0.1 is removed on start.
    std::fs::write(data.join("setup-token"), "old").unwrap();
    let cfg = Config {
        data_dir: data.clone(),
        file_root: dir.path().join("files"),
        helper_socket: dir.path().join("missing-helper.sock"),
        ..Config::default()
    };
    let state = AppState::initialize(cfg).await.unwrap();
    assert!(!data.join("setup-token").exists());
    let f = Fixture {
        _dir: dir,
        app: router(state.clone()),
        state,
    };
    let (_, status) = f.call("GET", "/auth/status", None, Value::Null).await;
    assert_eq!(status["authentication"], "linux");
    assert_eq!(status["helper_available"], false);

    // Malformed credentials never reach the helper and reveal nothing.
    for body in [
        json!({"username":"Root;id","password":"x"}),
        json!({"username":"alice","password":""}),
        json!({"username":"alice","password":"line\nbreak"}),
    ] {
        let (code, err) = f.call("POST", "/auth/login", None, body).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        assert_eq!(err["error"]["code"], "authentication_failed");
    }
    let (code, err) = f
        .call(
            "POST",
            "/auth/login",
            None,
            json!({"username":"alice","password":"secret-password","administrative":true}),
        )
        .await;
    assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(err["error"]["code"], "helper_unavailable");
    assert_eq!(
        f.call(
            "POST",
            "/auth/login",
            None,
            json!({"username":"alice","password":"x","setup_token":"legacy"})
        )
        .await
        .1["error"]["code"],
        "invalid_json"
    );
    let signed_in = f.session(Administrative).await;
    for removed in ["/auth/setup", "/accounts", "/auth/password"] {
        assert_eq!(
            f.call("POST", removed, Some(&signed_in), json!({})).await.0,
            StatusCode::NOT_FOUND,
            "{removed}"
        );
    }
    // Opening an existing DB reapplies migrations safely; 0.1 tables are gone.
    let reopened = linuxpilot::database::open(&f.state.config.data_dir.join("linuxpilot.db"))
        .await
        .unwrap();
    let legacy: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('users','roles','role_permissions')",
    )
    .fetch_one(&reopened)
    .await
    .unwrap();
    assert_eq!(legacy, 0);
    let audit: Vec<String> = sqlx::query_scalar("SELECT outcome FROM audit")
        .fetch_all(&reopened)
        .await
        .unwrap();
    assert!(audit.iter().any(|o| o == "helper_unavailable"));
    assert!(!audit.iter().any(|o| o.contains("secret-password")));
}
#[tokio::test]
async fn limited_and_administrative_access_follow_the_session() {
    let f = Fixture::new().await;
    let limited = f.session(Limited).await;
    let (_, me) = f.call("GET", "/auth/me", Some(&limited), Value::Null).await;
    assert_eq!(me["username"], limited.2);
    assert_eq!(me["administrator"], false);
    assert_eq!(me["can_administer"], false);
    let permissions = me["permissions"].to_string();
    assert!(permissions.contains("system.read") && !permissions.contains("files.read"));
    for (method, path, body) in [
        ("GET", "/files", Value::Null),
        ("GET", "/logs", Value::Null),
        ("GET", "/audit", Value::Null),
        ("GET", "/jobs", Value::Null),
        ("GET", "/users/alice/ssh-keys", Value::Null),
        (
            "POST",
            "/operations",
            json!({"operation":{"operation":"set_administrator","username":"alice","enabled":true},"confirmed":true}),
        ),
    ] {
        let (code, err) = f.call(method, path, Some(&limited), body).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(
            err["error"]["code"], "administrative_access_required",
            "{path}"
        );
    }
    // Turning administrative access on needs the helper (and the password).
    assert_eq!(
        f.call(
            "POST",
            "/auth/administrative",
            Some(&limited),
            json!({"password":"a-password"})
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        f.call(
            "POST",
            "/auth/administrative",
            Some(&limited),
            json!({"password":""})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );

    let admin = f.session(Administrative).await;
    let (_, me) = f.call("GET", "/auth/me", Some(&admin), Value::Null).await;
    assert_eq!(me["administrator"], true);
    assert!(
        me.get("admin_token").is_none(),
        "tokens never reach the browser"
    );
    assert_eq!(
        f.call("GET", "/files", Some(&admin), Value::Null).await.0,
        StatusCode::OK
    );
    // Back to limited access: the token is forgotten at once.
    assert_eq!(
        f.call("DELETE", "/auth/administrative", Some(&admin), Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    assert!(f.state.admin_sessions.lock().unwrap().is_empty());
    assert_eq!(
        f.call("GET", "/auth/me", Some(&admin), Value::Null).await.1["administrator"],
        false
    );
    assert_eq!(
        f.call("GET", "/files", Some(&admin), Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    let (_, audit) = f
        .call(
            "GET",
            "/audit",
            Some(&f.session(Administrative).await),
            Value::Null,
        )
        .await;
    assert!(audit.to_string().contains("auth.administrative"));
}
#[tokio::test]
async fn signing_out_everywhere_ends_every_session_and_administrative_access() {
    let f = Fixture::new().await;
    let first = f.session_for("alice", Administrative).await;
    let second = f.session_for("alice", Limited).await;
    let other = f.session_for("bob", Administrative).await;
    let (status, sessions) = f.call("GET", "/sessions", Some(&first), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let list = sessions.as_array().unwrap();
    assert_eq!(list.len(), 2, "only this Linux account's sessions");
    assert!(
        list.iter()
            .any(|s| s["current"] == true && s["administrative"] == true)
    );
    assert_eq!(
        f.call("DELETE", "/sessions", Some(&second), Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    for session in [&first, &second] {
        assert_eq!(
            f.call("GET", "/auth/me", Some(session), Value::Null)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(f.state.admin_sessions.lock().unwrap().len(), 1);
    assert_eq!(
        f.call("GET", "/auth/me", Some(&other), Value::Null).await.1["administrator"],
        true
    );
    assert_eq!(
        f.call("POST", "/auth/logout", Some(&other), json!({}))
            .await
            .0,
        StatusCode::OK
    );
    assert!(f.state.admin_sessions.lock().unwrap().is_empty());
}
#[tokio::test]
async fn sign_in_attempts_share_a_strict_rate_limit() {
    let f = Fixture::new().await;
    for _ in 0..8 {
        assert_eq!(
            f.call(
                "POST",
                "/auth/login",
                None,
                json!({"username":"Bad Name","password":"long-password"})
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (code, body) = f.call("POST", "/auth/login", None, json!({})).await;
    assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["code"], "rate_limited");
    // Re-entering the password for administrative access uses the same budget.
    let limited = f.session(Limited).await;
    assert_eq!(
        f.call(
            "POST",
            "/auth/administrative",
            Some(&limited),
            json!({"password":"guess"})
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        f.call("GET", "/unknown", None, Value::Null).await.1["error"]["code"],
        "not_found"
    );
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
        "/packages/updates",
        "/packages/sources",
        "/packages/bash",
        "/ssh",
        "/docker",
        "/scheduler",
        "/terminal/status",
        "/security/overview",
        "/files",
        "/files/acl?path=missing",
        "/users/alice/ssh-keys",
        "/settings",
        "/settings/export",
        "/audit",
        "/jobs",
        "/sessions",
        "/capabilities",
        "/openapi.json",
        "/auth/me",
        "/auth/2fa",
        "/ws/logs",
        "/ws/terminal",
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
    let viewer = f.session(Limited).await;
    let admin = f.session(Administrative).await;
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
    let admin = f.session(Administrative).await;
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
        StatusCode::SERVICE_UNAVAILABLE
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
    let admin = f.session(Administrative).await;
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
    let admin = f.session(Administrative).await;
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
        f.call("GET", "/logs?cursor=--help", Some(&admin), Value::Null)
            .await
            .0,
        StatusCode::BAD_REQUEST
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
        // The same holds for sign-in: the password is never sent.
        let listener = tokio::net::UnixListener::bind({
            let _ = std::fs::remove_file(&f.state.config.helper_socket);
            &f.state.config.helper_socket
        })
        .unwrap();
        let receiver = tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut data = Vec::new();
            socket.read_to_end(&mut data).await.unwrap();
            data
        });
        let login = json!({"username":"alice","password":"login-secret-value"});
        assert_eq!(
            f.call("POST", "/auth/login", None, login).await.0,
            StatusCode::FORBIDDEN
        );
        assert!(receiver.await.unwrap().is_empty());
    }
}
#[tokio::test]
async fn confined_file_lifecycle_and_conflict_detection() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    let upload_req = Request::builder()
        .method("POST")
        .uri("/api/v1/files/upload?path=notes.txt&confirmed=true")
        .header("origin", "http://127.0.0.1:8080")
        .header("content-type", "application/octet-stream")
        .header("cookie", &admin.0)
        .header("x-csrf-token", &admin.1)
        .body(Body::from("v1"))
        .unwrap();
    let upload_resp = f.app.clone().oneshot(upload_req).await.unwrap();
    assert_eq!(upload_resp.status(), StatusCode::OK);

    let (read_status, read_body) = f
        .call(
            "GET",
            "/files/content?path=notes.txt",
            Some(&admin),
            Value::Null,
        )
        .await;
    assert_eq!(read_status, StatusCode::OK);
    let sha1 = read_body["sha256"].as_str().unwrap().to_string();

    assert_eq!(
        f.call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"notes.txt","content":"v2","confirmed":true,"expected_sha256":sha1})
        )
        .await
        .0,
        StatusCode::OK
    );
    // Reusing the stale digest simulates concurrent overwrite and must conflict.
    let (conflict_status, conflict_body) = f
        .call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"notes.txt","content":"v3","confirmed":true,"expected_sha256":sha1}),
        )
        .await;
    assert_eq!(conflict_status, StatusCode::CONFLICT);
    assert_eq!(conflict_body["error"]["code"], "edit_conflict");

    assert_eq!(
        f.call(
            "POST",
            "/files/copy",
            Some(&admin),
            json!({"from":"notes.txt","to":"copy.txt","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        f.call(
            "POST",
            "/files/rename",
            Some(&admin),
            json!({"from":"copy.txt","to":"moved.txt","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    let dl_req = Request::builder()
        .method("GET")
        .uri("/api/v1/files/download?path=moved.txt")
        .header("cookie", &admin.0)
        .body(Body::empty())
        .unwrap();
    let dl_resp = f.app.clone().oneshot(dl_req).await.unwrap();
    assert_eq!(dl_resp.status(), StatusCode::OK);
    assert_eq!(
        dl_resp.headers()["content-disposition"],
        "attachment; filename=\"moved.txt\""
    );
    let dl_bytes = dl_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&dl_bytes[..], b"v2");

    assert_eq!(
        f.call(
            "POST",
            "/files/delete",
            Some(&admin),
            json!({"path":"moved.txt","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_ne!(
        f.call(
            "POST",
            "/files/delete",
            Some(&admin),
            json!({"path":"../outside","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
}
#[tokio::test]
async fn operation_jobs_track_attempts_without_leaking_secrets() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    let viewer = f.session(Limited).await;
    assert_eq!(
        f.call("GET", "/jobs", Some(&viewer), Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    let op = json!({
        "operation": {"operation": "set_password", "username": "alice", "password": "very-secret-job-password"},
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), op).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let (status, jobs) = f.call("GET", "/jobs", Some(&admin), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let arr = jobs.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["operation"], "set_password");
    assert_eq!(arr[0]["target"], "alice");
    assert_eq!(arr[0]["status"], "failed");
    assert_eq!(arr[0]["code"], "helper_unavailable");
    assert_eq!(arr[0]["actor"], admin.2);
    assert!(!jobs.to_string().contains("very-secret-job-password"));
}
#[tokio::test]
async fn async_operation_jobs_queue_and_recover_from_restart() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = Config {
        data_dir: dir.path().join("data"),
        file_root: dir.path().join("files"),
        helper_socket: dir.path().join("missing-helper.sock"),
        ..Config::default()
    };
    let state = AppState::initialize(cfg.clone()).await.unwrap();
    let app = router(state.clone());
    let f = Fixture {
        _dir: dir,
        state,
        app,
    };
    let admin = f.session(Administrative).await;
    let viewer = f.session(Limited).await;

    let op = json!({
        "operation": {"operation": "set_password", "username": "alice", "password": "async-secret-password"},
        "confirmed": true
    });
    let (status, queued) = f.call("POST", "/operations/async", Some(&admin), op).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let job_id = queued["job_id"].as_str().unwrap().to_string();

    assert_eq!(
        f.call(
            "GET",
            &format!("/jobs/{job_id}"),
            Some(&viewer),
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    let mut final_job = Value::Null;
    for _ in 0..25 {
        let (st, job) = f
            .call("GET", &format!("/jobs/{job_id}"), Some(&admin), Value::Null)
            .await;
        assert_eq!(st, StatusCode::OK);
        if job["status"] == "failed" {
            final_job = job;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(final_job["status"], "failed");
    assert_eq!(final_job["code"], "helper_unavailable");
    assert!(!final_job.to_string().contains("async-secret-password"));

    sqlx::query(
        "INSERT INTO operation_jobs(id,actor,permission,operation,target,status,created_at) VALUES('stale-job',?,'users.modify','lock_user','alice','running',1)",
    )
    .bind(&admin.2)
    .execute(&f.state.db)
    .await
    .unwrap();
    drop(f.app);
    let recovered_state = AppState::initialize(cfg).await.unwrap();
    let recovered_app = router(recovered_state);
    let req = Request::builder()
        .method("GET")
        .uri("/api/v1/jobs/stale-job")
        .header("cookie", &admin.0)
        .body(Body::empty())
        .unwrap();
    let resp = recovered_app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let job: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(job["status"], "failed");
    assert_eq!(job["code"], "interrupted");
}
#[tokio::test]
async fn files_acl_inspection_and_sanitized_config_export() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    let viewer = f.session(Limited).await;

    assert_eq!(
        f.call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"acl-check.txt","content":"hello","confirmed":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        f.call(
            "GET",
            "/files/acl?path=../escape",
            Some(&admin),
            Value::Null
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    if std::path::Path::new("/usr/bin/getfacl").is_file() {
        let (st, acl_body) = f
            .call(
                "GET",
                "/files/acl?path=acl-check.txt",
                Some(&admin),
                Value::Null,
            )
            .await;
        assert_eq!(st, StatusCode::OK);
        assert!(
            acl_body["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["subject_type"] == "other")
        );
    }

    assert_eq!(
        f.call("GET", "/settings/export", Some(&viewer), Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let req = Request::builder()
        .method("GET")
        .uri("/api/v1/settings/export")
        .header("cookie", &admin.0)
        .body(Body::empty())
        .unwrap();
    let resp = f.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()["content-disposition"],
        "attachment; filename=\"linuxpilot-config-export.json\""
    );
    let body_text = String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(!body_text.contains(&admin.1), "no CSRF or session material");
    for admin_session in f.state.admin_sessions.lock().unwrap().values() {
        assert!(!body_text.contains(&admin_session.token));
    }
    let exported: Value = serde_json::from_str(&body_text).unwrap();
    assert_eq!(exported["authentication"], "linux");
    assert!(exported.get("accounts").is_none());
}
#[tokio::test]
async fn package_detail_and_preview_validation() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    assert_eq!(
        f.call("GET", "/packages/-bad", Some(&admin), Value::Null)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "POST",
            "/packages/preview",
            Some(&admin),
            json!({"action":"rm","packages":[]})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "POST",
            "/packages/preview",
            Some(&admin),
            json!({"action":"install","packages":["-bad"]})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    if std::path::Path::new("/usr/bin/dpkg-query").is_file() {
        let (st, pkg) = f
            .call("GET", "/packages/dpkg", Some(&admin), Value::Null)
            .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(pkg["package"], "dpkg");
    }
}
#[tokio::test]
async fn file_listing_reports_metadata_for_the_file_manager() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    std::fs::create_dir(f.state.config.file_root.join("docs")).unwrap();
    std::fs::write(f.state.config.file_root.join("notes.txt"), "hello").unwrap();
    let (status, body) = f.call("GET", "/files", Some(&admin), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let entries = body["entries"].as_array().unwrap();
    // Folders first, then files, each with what the views and preview need.
    assert_eq!(entries[0]["name"], "docs");
    assert_eq!(entries[0]["directory"], true);
    let notes = entries.iter().find(|e| e["name"] == "notes.txt").unwrap();
    assert_eq!(notes["size"], 5);
    assert_eq!(notes["directory"], false);
    assert!(notes["mode"].as_str().unwrap().len() == 4);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let modified = notes["modified"].as_i64().unwrap();
    assert!((now - 60..=now + 60).contains(&modified), "{modified}");
}
#[tokio::test]
async fn saving_a_file_keeps_its_mode_and_acl() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    let path = f.state.config.file_root.join("shared.txt");
    std::fs::write(&path, "first").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    // A named-user ACL entry, as the ACL editor would set it.
    let uid = unsafe { libc::getuid() };
    let setfacl = std::path::Path::new("/usr/bin/setfacl");
    let has_acl = setfacl.is_file()
        && std::process::Command::new(setfacl)
            .args(["-m", &format!("u:{uid}:r"), path.to_str().unwrap()])
            .status()
            .is_ok_and(|s| s.success());
    let (status, opened) = f
        .call(
            "GET",
            "/files/content?path=shared.txt",
            Some(&admin),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = f
        .call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"shared.txt","content":"second","confirmed":true,"expected_sha256":opened["sha256"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    if has_acl {
        let acl = std::process::Command::new("/usr/bin/getfacl")
            .args(["--numeric", "--omit-header", path.to_str().unwrap()])
            .output()
            .unwrap();
        let acl = String::from_utf8_lossy(&acl.stdout);
        assert!(acl.contains(&format!("user:{uid}:r--")), "{acl}");
        // The mask stands in the group bits of a file with an ACL.
        assert_eq!(mode & 0o707, 0o600);
    } else {
        assert_eq!(mode, 0o640);
    }
    // A new file is still private to the service account.
    let (status, _) = f
        .call(
            "PUT",
            "/files/content",
            Some(&admin),
            json!({"path":"new.txt","content":"x","confirmed":true,"create_only":true}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mode = std::fs::metadata(f.state.config.file_root.join("new.txt"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}
#[tokio::test]
async fn package_transactions_need_administrative_access_and_survive_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = Config {
        data_dir: dir.path().join("data"),
        file_root: dir.path().join("files"),
        helper_socket: dir.path().join("missing-helper.sock"),
        ..Config::default()
    };
    let state = AppState::initialize(cfg.clone()).await.unwrap();
    let app = router(state.clone());
    let f = Fixture {
        _dir: dir,
        state,
        app,
    };
    let admin = f.session(Administrative).await;
    let viewer = f.session(Limited).await;
    let install = json!({
        "operation": {"operation":"packages","action":"install","packages":["hello"]},
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations/async", Some(&viewer), install.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let bad = json!({
        "operation": {"operation":"packages","action":"install","packages":["-oAPT::Get::Assume-Yes=1"]},
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations/async", Some(&admin), bad)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, queued) = f
        .call("POST", "/operations/async", Some(&admin), install)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(queued["job_id"].is_string());

    let (status, updates) = f
        .call("GET", "/packages/updates", Some(&viewer), Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        updates["management"], false,
        "no helper, no package management"
    );
    assert!(updates["interrupted"].is_boolean());
    assert!(updates["reboot_required"].is_boolean());

    // A transaction outlives the API: after a restart its job keeps running
    // and is followed again, unlike other unfinished jobs.
    sqlx::query(
        "INSERT INTO operation_jobs(id,actor,permission,operation,target,status,created_at,transaction_id) VALUES('apt-job',?,'packages.manage','package_upgrade','upgrade','running',1,'linuxpilot-apt-0123456789abcdef')",
    )
    .bind(&admin.2)
    .execute(&f.state.db)
    .await
    .unwrap();
    drop(f.app);
    let recovered = AppState::initialize(cfg).await.unwrap();
    let (status, code, transaction): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status,code,transaction_id FROM operation_jobs WHERE id='apt-job'")
            .fetch_one(&recovered.db)
            .await
            .unwrap();
    assert_eq!(status, "running");
    assert_ne!(code.as_deref(), Some("interrupted"));
    assert_eq!(
        transaction.as_deref(),
        Some("linuxpilot-apt-0123456789abcdef")
    );
}
#[tokio::test]
async fn firewall_and_ssh_endpoints_enforce_permissions_and_validation() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    let viewer = f.session(Limited).await;

    // Without a helper, GET /firewall and GET /ssh return structured graceful fallbacks.
    let (status, fw) = f.call("GET", "/firewall", Some(&viewer), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fw["backend"], "ufw");
    assert_eq!(fw["management"], false);

    let (status, ssh) = f.call("GET", "/ssh", Some(&viewer), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ssh["management"], false);

    // Limited sessions cannot perform firewall, SSH, or rollback operations.
    let fw_op = json!({
        "operation": {
            "operation": "firewall",
            "change": {
                "action": "add_rule",
                "rule_action": "allow",
                "direction": "in",
                "port": "22",
                "protocol": "tcp"
            },
            "rollback_seconds": 60
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&viewer), fw_op.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    let ssh_op = json!({
        "operation": {
            "operation": "ssh_config",
            "settings": {
                "permit_root_login": "no",
                "password_authentication": false,
                "pubkey_authentication": true
            },
            "rollback_seconds": 60
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&viewer), ssh_op.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // Invalid inputs are rejected with 400 before touching the helper.
    let bad_fw = json!({
        "operation": {
            "operation": "firewall",
            "change": {
                "action": "add_rule",
                "rule_action": "allow",
                "direction": "in",
                "port": "8000:8100",
                "protocol": "any"
            }
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), bad_fw).await.0,
        StatusCode::BAD_REQUEST
    );

    let bad_ssh = json!({
        "operation": {
            "operation": "ssh_config",
            "settings": {
                "password_authentication": false,
                "pubkey_authentication": false
            }
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), bad_ssh).await.0,
        StatusCode::BAD_REQUEST
    );

    let bad_confirm = json!({
        "operation": {
            "operation": "confirm_rollback",
            "domain": "firewall",
            "id": "invalid-id"
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), bad_confirm)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );

    // Valid admin operations reach the helper boundary (503 when no helper socket in fixture).
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), fw_op).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), ssh_op).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let confirm_ok = json!({
        "operation": {
            "operation": "confirm_rollback",
            "domain": "ssh",
            "id": "0123456789abcdef"
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&viewer), confirm_ok.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), confirm_ok)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
}
#[tokio::test]
async fn docker_and_scheduler_endpoints_enforce_permissions_and_validation() {
    let f = Fixture::new().await;
    let admin = f.session(Administrative).await;
    let viewer = f.session(Limited).await;

    // Docker requires administrative access (docker.read); limited sessions get 403.
    assert_eq!(
        f.call("GET", "/docker", Some(&viewer), Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, docker) = f.call("GET", "/docker", Some(&admin), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(docker["management"], false);

    assert_eq!(
        f.call(
            "GET",
            "/docker/containers/0123456789abcdef/logs",
            Some(&viewer),
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call(
            "GET",
            "/docker/containers/not-a-valid-id/logs",
            Some(&admin),
            Value::Null
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "GET",
            "/docker/containers/0123456789abcdef/logs?tail=999",
            Some(&admin),
            Value::Null
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "GET",
            "/docker/containers/0123456789abcdef/logs?tail=100",
            Some(&admin),
            Value::Null
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );

    // Scheduler read works for limited sessions; mutations require administrative access.
    let (status, sched) = f
        .call("GET", "/scheduler", Some(&viewer), Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sched["management"], false);

    let docker_op = json!({
        "operation": {
            "operation": "docker_container",
            "container": "0123456789abcdef",
            "action": "restart"
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&viewer), docker_op.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), docker_op)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );

    let sched_op = json!({
        "operation": {
            "operation": "scheduler_upsert",
            "job": {
                "name": "nightly-backup",
                "description": "Nightly sync",
                "user": "alice",
                "on_calendar": "daily",
                "command": "/usr/bin/true",
                "args": [],
                "persistent": true,
                "enabled": true
            }
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&viewer), sched_op.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), sched_op)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );

    // Root user or systemd specifier (%) in scheduled job is rejected with 400.
    let bad_sched = json!({
        "operation": {
            "operation": "scheduler_upsert",
            "job": {
                "name": "bad-job",
                "description": "",
                "user": "root",
                "on_calendar": "daily",
                "command": "/usr/bin/true",
                "args": ["%u"],
                "persistent": false,
                "enabled": true
            }
        },
        "confirmed": true
    });
    assert_eq!(
        f.call("POST", "/operations", Some(&admin), bad_sched)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
}
#[tokio::test]
async fn terminal_status_and_ws_require_auth_admin_and_origin() {
    let f = Fixture::new().await;
    let viewer = f.session(Limited).await;
    let admin = f.session(Administrative).await;

    // /terminal/status works for limited sessions and degrades gracefully without helper.
    let (status, body) = f
        .call("GET", "/terminal/status", Some(&viewer), Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["helper_available"], false);
    assert_eq!(body["enabled"], false);

    // /capabilities no longer lists terminal as disabled.
    let (cap_status, caps) = f
        .call("GET", "/capabilities", Some(&admin), Value::Null)
        .await;
    assert_eq!(cap_status, StatusCode::OK);
    assert!(caps["disabled"].get("terminal").is_none());

    // Bind an ephemeral listener so hyper attaches OnUpgrade for WebSocketUpgrade.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = f.app.clone();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    async fn ws_upgrade_status(addr: std::net::SocketAddr, cookie: &str, origin: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut conn = tokio::net::TcpStream::connect(addr).await.unwrap();
        let raw = format!(
            "GET /api/v1/ws/terminal?cols=80&rows=24 HTTP/1.1\r\n\
             Host: {addr}\r\n\
             Cookie: {cookie}\r\n\
             Origin: {origin}\r\n\
             Connection: Upgrade\r\n\
             Upgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        );
        conn.write_all(raw.as_bytes()).await.unwrap();
        let mut buf = [0u8; 512];
        let n = conn.read(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf[..n])
            .lines()
            .next()
            .unwrap_or("")
            .to_string()
    }
    // /ws/terminal refuses limited sessions before WebSocket upgrade.
    let limited_line = ws_upgrade_status(addr, &viewer.0, "http://127.0.0.1:8080").await;
    assert!(limited_line.contains("403"), "got: {limited_line}");

    // /ws/terminal refuses forged Origin even for an administrator.
    let bad_origin_line = ws_upgrade_status(addr, &admin.0, "https://evil.example").await;
    assert!(bad_origin_line.contains("403"), "got: {bad_origin_line}");
    server.abort();
}
#[tokio::test]
async fn openapi_and_settings_backup_restore_validation() {
    let f = Fixture::new().await;
    let viewer = f.session(Limited).await;
    let admin = f.session(Administrative).await;

    // OpenAPI 3.1.0 schema is available to any signed-in account.
    let (status, spec) = f
        .call("GET", "/openapi.json", Some(&viewer), Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["paths"].get("/openapi.json").is_some());
    assert!(spec["paths"].get("/settings/validate").is_some());
    assert!(spec["paths"].get("/settings/restore").is_some());

    // Limited sessions cannot export, validate, or restore configuration backups.
    assert_eq!(
        f.call("GET", "/settings/export", Some(&viewer), Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call(
            "POST",
            "/settings/validate",
            Some(&viewer),
            json!({"preferences": {"sample_seconds": 5, "retention_days": 10}})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Exported bundle validates cleanly against the live server.
    let (exp_status, exported) = f
        .call("GET", "/settings/export", Some(&admin), Value::Null)
        .await;
    assert_eq!(exp_status, StatusCode::OK);
    assert_eq!(exported["schema_version"], 2);
    let (val_status, val_res) = f
        .call("POST", "/settings/validate", Some(&admin), exported.clone())
        .await;
    assert_eq!(val_status, StatusCode::OK);
    assert_eq!(val_res["valid"], true);

    // Out-of-bounds, unknown schema_version, secret keys, and unconfirmed restores are rejected.
    assert_eq!(
        f.call(
            "POST",
            "/settings/validate",
            Some(&admin),
            json!({"preferences": {"sample_seconds": 1, "retention_days": 7}})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "POST",
            "/settings/validate",
            Some(&admin),
            json!({"schema_version": 99, "preferences": {"sample_seconds": 5, "retention_days": 7}})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.call(
            "POST",
            "/settings/validate",
            Some(&admin),
            json!({"preferences": {"sample_seconds": 5, "retention_days": 7}, "configuration": {"token": "secret"}})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    let incoming = json!({
        "schema_version": 2,
        "authentication": "linux",
        "preferences": { "sample_seconds": 12, "retention_days": 14 },
        "configuration": { "public_origin": "https://other.example" }
    });
    let (diff_status, diff) = f
        .call("POST", "/settings/validate", Some(&admin), incoming.clone())
        .await;
    assert_eq!(diff_status, StatusCode::OK);
    assert_eq!(diff["changes"][0]["changed"], true);
    assert!(!diff["warnings"].as_array().unwrap().is_empty());

    assert_eq!(
        f.call(
            "POST",
            "/settings/restore",
            Some(&admin),
            json!({ "backup": incoming, "confirmed": false })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    let (res_status, applied) = f
        .call(
            "POST",
            "/settings/restore",
            Some(&admin),
            json!({ "backup": incoming, "confirmed": true }),
        )
        .await;
    assert_eq!(res_status, StatusCode::OK);
    assert_eq!(applied["applied"]["sample_seconds"], 12);
    assert_eq!(applied["applied"]["retention_days"], 14);

    let (_, current) = f.call("GET", "/settings", Some(&admin), Value::Null).await;
    assert_eq!(current["sample_seconds"], 12);
    assert_eq!(current["retention_days"], 14);

    let (_, audit) = f.call("GET", "/audit", Some(&admin), Value::Null).await;
    assert!(
        audit
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["action"] == "settings.restore" && row["outcome"] == "success")
    );
}
#[tokio::test]
async fn totp_two_factor_lifecycle_and_replay_protection() {
    let f = Fixture::new().await;
    let viewer = f.session(Limited).await;
    let admin = f.session(Administrative).await;

    // 2FA starts disabled for any signed-in user (available in limited mode too).
    let (st, initial) = f.call("GET", "/auth/2fa", Some(&viewer), Value::Null).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(initial["enabled"], false);
    assert_eq!(initial["pending"], false);
    assert_eq!(initial["recovery_codes_remaining"], 0);

    // Setup creates a pending secret and otpauth URI.
    let (setup_st, setup) = f
        .call("POST", "/auth/2fa/setup", Some(&viewer), json!({}))
        .await;
    assert_eq!(setup_st, StatusCode::OK);
    let secret = setup["secret"].as_str().unwrap().to_string();
    assert!(
        setup["otpauth_uri"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/LinuxPilot:")
    );

    // Invalid code refuses confirmation and keeps 2FA disabled.
    assert_eq!(
        f.call(
            "POST",
            "/auth/2fa/confirm",
            Some(&viewer),
            json!({ "code": "000000" })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Confirm with valid live code enables 2FA and returns 8 hashed recovery codes.
    let live_code = auth::totp::totp_at(&secret, now() as u64).unwrap();
    let (conf_st, confirmed) = f
        .call(
            "POST",
            "/auth/2fa/confirm",
            Some(&viewer),
            json!({ "code": live_code }),
        )
        .await;
    assert_eq!(conf_st, StatusCode::OK);
    assert_eq!(confirmed["enabled"], true);
    let recovery_codes = confirmed["recovery_codes"].as_array().unwrap();
    assert_eq!(recovery_codes.len(), 8);

    // Replaying the exact same TOTP step to regenerate recovery codes is refused.
    assert_eq!(
        f.call(
            "POST",
            "/auth/2fa/recovery-codes",
            Some(&viewer),
            json!({ "code": live_code })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Next 30s step succeeds and rotates all 8 recovery codes.
    let next_code = auth::totp::totp_at(&secret, now() as u64 + 30).unwrap();
    let (regen_st, regen) = f
        .call(
            "POST",
            "/auth/2fa/recovery-codes",
            Some(&viewer),
            json!({ "code": next_code }),
        )
        .await;
    assert_eq!(regen_st, StatusCode::OK);
    assert_eq!(regen["recovery_codes"].as_array().unwrap().len(), 8);
    assert_ne!(regen["recovery_codes"][0], recovery_codes[0]);

    // Disabling 2FA verifies Linux password through the helper (503 without helper).
    assert_eq!(
        f.call(
            "POST",
            "/auth/2fa/disable",
            Some(&viewer),
            json!({ "password": "test-password", "code": next_code })
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );

    // Audit records 2FA enrollment and recovery rotation without leaking secrets.
    let (_, audit) = f.call("GET", "/audit", Some(&admin), Value::Null).await;
    let audit_str = audit.to_string();
    assert!(audit_str.contains("auth.2fa.enable"));
    assert!(audit_str.contains("auth.2fa.recovery_regen"));
    assert!(!audit_str.contains(&secret));
}
#[tokio::test]
async fn network_status_and_rollback_guarded_operations_enforce_policy_and_validation() {
    let f = Fixture::new().await;
    let viewer = f.session(Limited).await;
    let admin = f.session(Administrative).await;

    // Limited users can read live network inventory (helper fallback works cleanly).
    let (status, net) = f.call("GET", "/network", Some(&viewer), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(net["helper_available"], false);
    assert_eq!(net["management"], false);
    assert!(net["interfaces"].is_array());
    assert!(net["routes"].is_array());
    assert!(net["dns"]["nameservers"].is_array());

    // Capabilities no longer mark network_changes as disabled.
    let (cap_st, caps) = f
        .call("GET", "/capabilities", Some(&admin), Value::Null)
        .await;
    assert_eq!(cap_st, StatusCode::OK);
    assert!(caps["disabled"]["network_changes"].is_null());
    assert!(
        caps["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "network.manage")
    );

    // Limited access cannot mutate network configuration or confirm/revert rollbacks.
    assert_eq!(
        f.call(
            "POST",
            "/operations",
            Some(&viewer),
            json!({
                "operation": {
                    "operation": "network",
                    "change": { "action": "set_mtu", "interface": "eth0", "mtu": 1500 },
                    "rollback_seconds": 60
                },
                "confirmed": true
            })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call(
            "POST",
            "/operations",
            Some(&viewer),
            json!({
                "operation": {
                    "operation": "confirm_rollback",
                    "domain": "network",
                    "id": "0123456789abcdef"
                },
                "confirmed": true
            })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Invalid / protected network changes are rejected with 400 before touching helper.
    for bad in [
        json!({
            "operation": {
                "operation": "network",
                "change": { "action": "set_link_state", "interface": "lo", "up": false },
                "rollback_seconds": 60
            },
            "confirmed": true
        }),
        json!({
            "operation": {
                "operation": "network",
                "change": { "action": "add_address", "interface": "eth0", "cidr": "fe80::1/64" },
                "rollback_seconds": 60
            },
            "confirmed": true
        }),
        json!({
            "operation": {
                "operation": "network",
                "change": {
                    "action": "add_route",
                    "destination": "10.0.0.0/8",
                    "gateway": "2001:db8::1",
                    "interface": "eth0"
                },
                "rollback_seconds": 60
            },
            "confirmed": true
        }),
        json!({
            "operation": {
                "operation": "network",
                "change": { "action": "set_mtu", "interface": "eth0", "mtu": 1500 },
                "rollback_seconds": 60
            },
            "confirmed": false
        }),
    ] {
        assert_eq!(
            f.call("POST", "/operations", Some(&admin), bad).await.0,
            StatusCode::BAD_REQUEST
        );
    }

    // Valid network change with admin reaches the helper boundary (503 without helper).
    assert_eq!(
        f.call(
            "POST",
            "/operations",
            Some(&admin),
            json!({
                "operation": {
                    "operation": "network",
                    "change": { "action": "set_mtu", "interface": "eth0", "mtu": 1420 },
                    "rollback_seconds": 60
                },
                "confirmed": true
            })
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
}
#[tokio::test]
async fn audit_hash_chain_verify_export_external_sink_and_ws_jobs_work() {
    let dir = tempfile::tempdir().unwrap();
    let sink_path = dir.path().join("external-audit.jsonl");
    let cfg = Config {
        data_dir: dir.path().join("data"),
        file_root: dir.path().join("files"),
        helper_socket: dir.path().join("missing-helper.sock"),
        audit_sink_path: Some(sink_path.clone()),
        audit_syslog: false,
        ..Config::default()
    };
    cfg.validate().unwrap();

    // Symlink audit_sink_path is rejected by config validation.
    let link_path = dir.path().join("symlink.jsonl");
    std::os::unix::fs::symlink(dir.path().join("target.jsonl"), &link_path).unwrap();
    let bad_cfg = Config {
        audit_sink_path: Some(link_path),
        ..cfg.clone()
    };
    assert!(bad_cfg.validate().is_err());

    let state = AppState::initialize(cfg).await.unwrap();
    let app = router(state.clone());
    let f = Fixture {
        _dir: dir,
        state,
        app,
    };
    let viewer = f.session(Limited).await;
    let admin = f.session(Administrative).await;

    // Limited users cannot verify or export audit logs.
    assert_eq!(
        f.call("GET", "/audit/verify", Some(&viewer), Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call("GET", "/audit/export", Some(&viewer), Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // Real WebSocket handshake checks on /api/v1/ws/jobs (auth, origin, and 101 upgrade).
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ws_app = f.app.clone();
    let ws_server = tokio::spawn(async move {
        let _ = axum::serve(listener, ws_app).await;
    });
    async fn ws_jobs_status(addr: std::net::SocketAddr, cookie: &str, origin: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut conn = tokio::net::TcpStream::connect(addr).await.unwrap();
        let raw = format!(
            "GET /api/v1/ws/jobs HTTP/1.1\r\n\
             Host: {addr}\r\n\
             Cookie: {cookie}\r\n\
             Origin: {origin}\r\n\
             Connection: Upgrade\r\n\
             Upgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        );
        conn.write_all(raw.as_bytes()).await.unwrap();
        let mut buf = [0u8; 512];
        let n = conn.read(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf[..n])
            .lines()
            .next()
            .unwrap_or("")
            .to_string()
    }
    assert!(
        ws_jobs_status(addr, &viewer.0, "http://127.0.0.1:8080")
            .await
            .contains("403")
    );
    assert!(
        ws_jobs_status(addr, &admin.0, "https://evil.example")
            .await
            .contains("403")
    );
    assert!(
        ws_jobs_status(addr, &admin.0, "http://127.0.0.1:8080")
            .await
            .contains("101")
    );
    ws_server.abort();

    // Subscribe to the live jobs broadcast before queuing an async job.
    let mut rx = f.state.jobs_tx.subscribe();
    let op = json!({
        "operation": {"operation": "set_password", "username": "alice", "password": "stream-secret-password"},
        "confirmed": true
    });
    let (q_st, queued) = f.call("POST", "/operations/async", Some(&admin), op).await;
    assert_eq!(q_st, StatusCode::ACCEPTED);
    let job_id = queued["job_id"].as_str().unwrap().to_string();

    // Live broadcast receives queued -> running -> failed transitions.
    let mut statuses = Vec::new();
    for _ in 0..10 {
        let Ok(Ok(snap)) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv()).await
        else {
            break;
        };
        if snap.id == job_id {
            statuses.push(snap.status.clone());
            if snap.status == "failed" {
                break;
            }
        }
    }
    assert!(statuses.contains(&"queued".to_string()));
    assert!(statuses.contains(&"failed".to_string()));

    // Verify audit chain and external JSONL sink via /audit/verify.
    let (v_st, verify) = f
        .call("GET", "/audit/verify", Some(&admin), Value::Null)
        .await;
    assert_eq!(v_st, StatusCode::OK);
    assert_eq!(verify["valid"], true);
    assert!(verify["chained_entries"].as_u64().unwrap() >= 2);
    assert_eq!(verify["sink"]["file_configured"], true);
    assert_eq!(verify["sink"]["errors"], 0);

    // External JSONL sink file contains valid chained JSON lines.
    let sink_text = std::fs::read_to_string(&sink_path).unwrap();
    let sink_lines: Vec<Value> = sink_text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(sink_lines.len() >= 2);
    assert_eq!(sink_lines[1]["prev_hash"], sink_lines[0]["entry_hash"]);

    // Export audit trail as chronological JSONL.
    let exp_req = Request::builder()
        .method("GET")
        .uri("/api/v1/audit/export")
        .header("cookie", &admin.0)
        .body(Body::empty())
        .unwrap();
    let exp_resp = f.app.clone().oneshot(exp_req).await.unwrap();
    assert_eq!(exp_resp.status(), StatusCode::OK);
    assert!(
        exp_resp.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("application/x-ndjson")
    );
    let exp_bytes = exp_resp.into_body().collect().await.unwrap().to_bytes();
    let exp_lines: Vec<Value> = std::str::from_utf8(&exp_bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(exp_lines.len() >= 3); // includes audit.export itself
    assert!(
        exp_lines
            .windows(2)
            .all(|w| w[0]["id"].as_i64().unwrap() < w[1]["id"].as_i64().unwrap())
    );

    // Security overview exposes audit_integrity and audit_sink to administrators.
    let (sec_st, sec) = f
        .call("GET", "/security/overview", Some(&admin), Value::Null)
        .await;
    assert_eq!(sec_st, StatusCode::OK);
    assert_eq!(sec["audit_integrity"]["valid"], true);
    assert_eq!(sec["audit_sink"]["file_configured"], true);

    // Tampering with SQLite audit row is immediately caught by /audit/verify.
    sqlx::query("UPDATE audit SET outcome='forged' WHERE id=(SELECT MAX(id) FROM audit)")
        .execute(&f.state.db)
        .await
        .unwrap();
    let (bad_st, bad_verify) = f
        .call("GET", "/audit/verify", Some(&admin), Value::Null)
        .await;
    assert_eq!(bad_st, StatusCode::OK);
    assert_eq!(bad_verify["valid"], false);
    assert!(bad_verify["broken_at_id"].is_i64());
}
#[tokio::test]
async fn totp_confirm_has_strict_rate_limit_and_purge_cleans_deleted_user() {
    let f = Fixture::new().await;
    let user = f.session(Limited).await;
    assert_eq!(
        f.call("POST", "/auth/2fa/setup", Some(&user), json!({}))
            .await
            .0,
        StatusCode::OK
    );
    // 10 bad TOTP confirmation attempts exhaust the dedicated OTP budget; 11th returns 429.
    for _ in 0..10 {
        assert_eq!(
            f.call(
                "POST",
                "/auth/2fa/confirm",
                Some(&user),
                json!({ "code": "000000" })
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        f.call(
            "POST",
            "/auth/2fa/confirm",
            Some(&user),
            json!({ "code": "000000" })
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );

    // Purging a deleted user revokes their sessions and deletes their user_totp row.
    auth::purge_deleted_user(&f.state, &user.2).await;
    assert_eq!(
        f.call("GET", "/auth/me", Some(&user), Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    let totp_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_totp WHERE username=?")
        .bind(&user.2)
        .fetch_one(&f.state.db)
        .await
        .unwrap();
    assert_eq!(totp_left, 0);
}
