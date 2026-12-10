use crate::error::{ApiJson, ApiQuery};
use crate::{
    app::AppState,
    auth::{self, Auth},
    database::{self, now},
    error::{ApiError, ApiResult},
    helper,
    modules::{inventory, systemd},
    transactions,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use linuxpilot_shared::{HelperRequest, HelperResponse, Operation};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use std::sync::atomic::Ordering;

pub async fn system(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("system.read")?;
    Ok(Json(
        json!({"metrics":*s.metrics.read().await,"version":env!("CARGO_PKG_VERSION")}),
    ))
}
pub async fn metrics(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("system.read")?;
    Ok(Json(json!(*s.metrics.read().await)))
}
pub async fn history(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("system.read")?;
    let payloads:Vec<String>=sqlx::query_scalar("SELECT payload FROM (SELECT timestamp,payload FROM metrics ORDER BY timestamp DESC LIMIT 360) ORDER BY timestamp").fetch_all(&s.db).await?;
    Ok(Json(json!(
        payloads
            .iter()
            .filter_map(|p| serde_json::from_str::<Value>(p).ok())
            .collect::<Vec<_>>()
    )))
}
pub async fn processes(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("processes.read")?;
    Ok(Json(json!(*s.processes.read().await)))
}
pub async fn users(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("users.read")?;
    // Mark server administrators: members of an administrator group, directly
    // or through their primary group, as the helper decides it.
    let admin_groups = helper::admin_groups(&s).await;
    let groups = inventory::groups().await?;
    let admins: Vec<&Value> = groups
        .as_array()
        .into_iter()
        .flatten()
        .filter(|g| admin_groups.iter().any(|a| g["name"] == a.as_str()))
        .collect();
    let mut users = inventory::users().await?;
    for user in users.as_array_mut().into_iter().flatten() {
        let administrator = admins.iter().any(|g| {
            g["gid"] == user["gid"]
                || g["members"]
                    .as_array()
                    .is_some_and(|m| m.iter().any(|n| *n == user["name"]))
        });
        user["administrator"] = json!(administrator);
    }
    Ok(Json(users))
}
pub async fn groups(a: Auth) -> ApiResult<Json<Value>> {
    a.require("groups.read")?;
    Ok(Json(inventory::groups().await?))
}
pub async fn services(a: Auth) -> ApiResult<Json<Value>> {
    a.require("services.read")?;
    Ok(Json(systemd::services().await?))
}
pub async fn service_detail(a: Auth, Path(name): Path<String>) -> ApiResult<Json<Value>> {
    a.require("services.read")?;
    Ok(Json(systemd::details(&name).await?))
}
#[derive(Default, Deserialize)]
pub struct Search {
    #[serde(default)]
    pub q: String,
}
pub async fn packages(a: Auth, ApiQuery(q): ApiQuery<Search>) -> ApiResult<Json<Value>> {
    a.require("packages.read")?;
    if q.q.len() > 128 {
        return Err(ApiError::bad("Search is too long"));
    }
    Ok(Json(inventory::packages(&q.q).await?))
}
pub async fn package_updates(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("packages.read")?;
    let mut status = inventory::package_updates().await?;
    status["management"] = json!(helper::package_management(&s).await);
    Ok(Json(status))
}
pub async fn package_sources(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("packages.read")?;
    let mut data = inventory::package_sources().await?;
    data["management"] = json!(helper::package_management(&s).await);
    Ok(Json(data))
}
pub async fn package_detail(a: Auth, Path(name): Path<String>) -> ApiResult<Json<Value>> {
    a.require("packages.read")?;
    Ok(Json(inventory::package_detail(&name).await?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagePreviewRequest {
    pub action: String,
    #[serde(default)]
    pub packages: Vec<String>,
}
pub async fn package_preview(
    a: Auth,
    ApiJson(body): ApiJson<PackagePreviewRequest>,
) -> ApiResult<Json<Value>> {
    a.require("packages.read")?;
    Ok(Json(
        inventory::package_preview(&body.action, &body.packages).await?,
    ))
}
pub async fn user_ssh_keys(
    State(s): State<AppState>,
    a: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Value>> {
    a.require("users.modify")?;
    if !linuxpilot_shared::valid_name(&username) {
        return Err(ApiError::bad("Invalid account name"));
    }
    let result = privileged(&s, &a, Operation::ListSshKeys { username }).await?;
    Ok(Json(result.data.unwrap_or_else(|| json!({"keys": []}))))
}
pub async fn network(a: Auth) -> ApiResult<Json<Value>> {
    a.require("network.read")?;
    Ok(Json(inventory::network().await?))
}
pub async fn storage(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("storage.read")?;
    match helper::call(&s, HelperRequest::StorageStatus).await {
        Ok(resp) => Ok(Json(resp.data.unwrap_or_else(|| json!({})))),
        Err(e) if e.1 == "helper_unavailable" => Ok(Json(inventory::storage().await?)),
        Err(e) => Err(e),
    }
}
pub async fn terminal_status(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("system.read")?;
    match helper::call(&s, HelperRequest::Status).await {
        Ok(resp) => {
            let d = resp.data.unwrap_or_else(|| json!({}));
            Ok(Json(json!({
                "enabled": d["terminal_enabled"].as_bool().unwrap_or(false),
                "idle_seconds": d["terminal_idle_seconds"].as_u64().unwrap_or(900),
                "helper_available": true,
            })))
        }
        Err(e) if e.1 == "helper_unavailable" => Ok(Json(json!({
            "enabled": false,
            "idle_seconds": 900,
            "helper_available": false,
        }))),
        Err(e) => Err(e),
    }
}
pub async fn firewall(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("security.read")?;
    match helper::call(&s, HelperRequest::FirewallStatus).await {
        Ok(resp) => Ok(Json(resp.data.unwrap_or_else(|| json!({})))),
        Err(e) if e.1 == "helper_unavailable" => Ok(Json(json!({
            "installed": null,
            "backend": "ufw",
            "active": false,
            "management": false,
            "helper_available": false,
            "reason": "The LinuxPilot helper service is not running. Start linuxpilot-helper.service to inspect and manage UFW.",
            "pending_rollback": null,
        }))),
        Err(e) => Err(e),
    }
}
pub async fn ssh(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("ssh.read")?;
    match helper::call(&s, HelperRequest::SshStatus).await {
        Ok(resp) => Ok(Json(resp.data.unwrap_or_else(|| json!({})))),
        Err(e) if e.1 == "helper_unavailable" => match inventory::ssh().await {
            Ok(mut fallback) => {
                fallback["installed"] = json!(true);
                fallback["management"] = json!(false);
                fallback["helper_available"] = json!(false);
                Ok(Json(fallback))
            }
            Err(_) => Ok(Json(json!({
                "installed": false,
                "management": false,
                "helper_available": false,
                "reason": "OpenSSH server is not installed or the LinuxPilot helper service is not running.",
                "pending_rollback": null,
            }))),
        },
        Err(e) => Err(e),
    }
}
pub async fn docker(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("docker.read")?;
    match helper::call(&s, HelperRequest::DockerStatus).await {
        Ok(resp) => Ok(Json(resp.data.unwrap_or_else(|| json!({})))),
        Err(e) if e.1 == "helper_unavailable" => Ok(Json(json!({
            "installed": null,
            "running": false,
            "containers": [],
            "images": [],
            "volumes": [],
            "networks": [],
            "management": false,
            "helper_available": false,
            "reason": "The LinuxPilot helper service is not running. Start linuxpilot-helper.service to inspect Docker.",
        }))),
        Err(e) => Err(e),
    }
}
#[derive(Default, Deserialize)]
pub struct DockerLogsQuery {
    pub tail: Option<u16>,
}
pub async fn docker_logs(
    State(s): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    ApiQuery(q): ApiQuery<DockerLogsQuery>,
) -> ApiResult<Json<Value>> {
    a.require("docker.read")?;
    let tail = q.tail.unwrap_or(200);
    if !linuxpilot_shared::valid_docker_id(&id) || !(1..=500).contains(&tail) {
        return Err(ApiError::bad(
            "Provide a valid container ID and tail between 1 and 500 lines",
        ));
    }
    let result = privileged(
        &s,
        &a,
        Operation::DockerLogs {
            container: id,
            tail,
        },
    )
    .await?;
    Ok(Json(result.data.unwrap_or_else(|| json!({"output": ""}))))
}
pub async fn scheduler(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("scheduler.read")?;
    match helper::call(&s, HelperRequest::SchedulerStatus).await {
        Ok(resp) => Ok(Json(resp.data.unwrap_or_else(|| json!({})))),
        Err(e) if e.1 == "helper_unavailable" => {
            let mut fallback = inventory::scheduler()
                .await
                .unwrap_or_else(|_| json!({"timers": []}));
            fallback["management"] = json!(false);
            fallback["helper_available"] = json!(false);
            Ok(Json(fallback))
        }
        Err(e) => Err(e),
    }
}
#[derive(Deserialize)]
pub struct LogQuery {
    pub unit: Option<String>,
    pub priority: Option<u8>,
    pub since: Option<String>,
    #[serde(default)]
    pub boot: bool,
    pub cursor: Option<String>,
}
pub async fn logs(a: Auth, ApiQuery(q): ApiQuery<LogQuery>) -> ApiResult<Json<Value>> {
    a.require("logs.read")?;
    Ok(Json(
        inventory::logs(
            q.unit.as_deref(),
            q.priority,
            q.since.as_deref(),
            q.boot,
            q.cursor.as_deref(),
        )
        .await?,
    ))
}
pub async fn security(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("security.read")?;
    let users = inventory::users().await?;
    let accounts = users
        .as_array()
        .into_iter()
        .flatten()
        .filter(|u| u["uid"] == 0)
        .collect::<Vec<_>>();
    let findings = vec![
        json!({"title":"Keep access private","reason":"LinuxPilot manages host resources. Use loopback binding with a TLS reverse proxy or VPN.","level":"guidance"}),
        json!({"title":"Administrators are sudo members","reason":"Members of the administrator group (sudo on Debian) can turn on administrative access with their password. Review who belongs to it; LinuxPilot administrators are root-equivalent.","level":"guidance"}),
        json!({"title":"Journal scope is limited","reason":"Failed login counts are not reported when the OS identity cannot read the authentication journal.","level":"information"}),
    ];
    Ok(Json(
        json!({"findings":findings,"uid_zero_accounts":accounts,"secure_cookies":s.config.secure_cookies,"public_origin":s.config.public_origin,"audit_visible":a.permissions.iter().any(|p|p=="audit.read"),"vulnerability_scan":false}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationRequest {
    pub operation: linuxpilot_shared::Operation,
    pub confirmed: bool,
}
pub struct QueuedJob {
    pub job_id: String,
    pub actor: String,
    pub session_hash: String,
    pub token: String,
    pub permission: &'static str,
    pub target: String,
    pub operation: Operation,
}
/// Send one root operation with the session's administrator token. If the
/// helper reports that administrative access has ended, forget it here too.
async fn privileged(s: &AppState, a: &Auth, operation: Operation) -> ApiResult<HelperResponse> {
    let token = a.admin_token()?;
    run_privileged(s, &a.session_hash, token, operation).await
}
async fn run_privileged(
    s: &AppState,
    session_hash: &str,
    token: String,
    operation: Operation,
) -> ApiResult<HelperResponse> {
    let result = helper::call(s, HelperRequest::Operate { token, operation }).await;
    if matches!(&result, Err(e) if e.1 == "admin_session_invalid") {
        auth::forget_admin(s, session_hash);
    }
    result
}
pub async fn run_job_worker(s: AppState, mut rx: tokio::sync::mpsc::Receiver<QueuedJob>) {
    while let Some(job) = rx.recv().await {
        let _ = sqlx::query("UPDATE operation_jobs SET status='running' WHERE id=?")
            .bind(&job.job_id)
            .execute(&s.db)
            .await;
        let _lock = s.privileged_lock.lock().await;
        // The helper checks the token when the job runs, not when it was queued:
        // signing out or losing administrator rights cancels queued work.
        let result = run_privileged(&s, &job.session_hash, job.token, job.operation).await;
        if let Some(transaction) = result.as_ref().ok().and_then(transactions::started) {
            let _ = database::audit(
                &s.db,
                Some(&job.actor),
                job.permission,
                &job.target,
                "started",
            )
            .await;
            transactions::track(
                &s,
                transactions::Tracked {
                    job_id: job.job_id,
                    transaction,
                    actor: job.actor,
                    permission: job.permission.into(),
                    target: job.target,
                },
            )
            .await;
            continue;
        }
        let (status, code, msg) = match &result {
            Ok(r) => ("succeeded", r.code.as_str(), r.message.as_str()),
            Err(e) => ("failed", e.1, e.2.as_str()),
        };
        let _ = sqlx::query(
            "UPDATE operation_jobs SET status=?,code=?,message=?,finished_at=? WHERE id=?",
        )
        .bind(status)
        .bind(code)
        .bind(msg)
        .bind(now())
        .bind(&job.job_id)
        .execute(&s.db)
        .await;
        let _ = database::audit(
            &s.db,
            Some(&job.actor),
            job.permission,
            &job.target,
            if result.is_ok() {
                "success"
            } else {
                "denied_or_failed"
            },
        )
        .await;
    }
}
pub async fn operate(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<OperationRequest>,
) -> ApiResult<Json<Value>> {
    a.require(body.operation.permission())?;
    let token = a.admin_token()?;
    body.operation.validate_input().map_err(ApiError::bad)?;
    if !body.confirmed {
        return Err(ApiError::bad("Explicit confirmation is required"));
    }
    // Serialize mutations, and audit intent before crossing the privilege boundary.
    let _lock = s.privileged_lock.lock().await;
    let target = body.operation.target();
    let permission = body.operation.permission();
    let kind = body.operation.kind();
    let job_id = uuid::Uuid::new_v4().to_string();
    let started = now();
    sqlx::query(
        "INSERT INTO operation_jobs(id,actor,permission,operation,target,status,created_at) VALUES(?,?,?,?,?,?,?)",
    )
    .bind(&job_id)
    .bind(&a.username)
    .bind(permission)
    .bind(kind)
    .bind(&target)
    .bind("running")
    .bind(started)
    .execute(&s.db)
    .await?;
    database::audit(&s.db, Some(&a.username), permission, &target, "requested").await?;
    let result = run_privileged(&s, &a.session_hash, token, body.operation).await;
    if let Some(transaction) = result.as_ref().ok().and_then(transactions::started) {
        database::audit(&s.db, Some(&a.username), permission, &target, "started").await?;
        transactions::track(
            &s,
            transactions::Tracked {
                job_id: job_id.clone(),
                transaction,
                actor: a.username.clone(),
                permission: permission.into(),
                target,
            },
        )
        .await;
        return Ok(Json(json!({"job_id":job_id,"result":result?})));
    }
    let (status, code, msg) = match &result {
        Ok(r) => ("succeeded", r.code.as_str(), r.message.as_str()),
        Err(e) => ("failed", e.1, e.2.as_str()),
    };
    sqlx::query("UPDATE operation_jobs SET status=?,code=?,message=?,finished_at=? WHERE id=?")
        .bind(status)
        .bind(code)
        .bind(msg)
        .bind(now())
        .bind(&job_id)
        .execute(&s.db)
        .await?;
    database::audit(
        &s.db,
        Some(&a.username),
        permission,
        &target,
        if result.is_ok() {
            "success"
        } else {
            "denied_or_failed"
        },
    )
    .await?;
    Ok(Json(json!({"job_id":job_id,"result":result?})))
}
pub async fn operate_async(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(body): ApiJson<OperationRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    a.require(body.operation.permission())?;
    let token = a.admin_token()?;
    body.operation.validate_input().map_err(ApiError::bad)?;
    if !body.confirmed {
        return Err(ApiError::bad("Explicit confirmation is required"));
    }
    let target = body.operation.target();
    let permission = body.operation.permission();
    let kind = body.operation.kind();
    let job_id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO operation_jobs(id,actor,permission,operation,target,status,created_at) VALUES(?,?,?,?,?,?,?)",
    )
    .bind(&job_id)
    .bind(&a.username)
    .bind(permission)
    .bind(kind)
    .bind(&target)
    .bind("queued")
    .bind(now())
    .execute(&s.db)
    .await?;
    database::audit(&s.db, Some(&a.username), permission, &target, "requested").await?;
    if s.job_tx
        .try_send(QueuedJob {
            job_id: job_id.clone(),
            actor: a.username.clone(),
            session_hash: a.session_hash.clone(),
            token,
            permission,
            target,
            operation: body.operation,
        })
        .is_err()
    {
        let _ = sqlx::query(
            "UPDATE operation_jobs SET status='failed',code='queue_full',message=?,finished_at=? WHERE id=?",
        )
        .bind("Background job queue is full")
        .bind(now())
        .bind(&job_id)
        .execute(&s.db)
        .await;
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "queue_full",
            "Operation queue is full; try again shortly".into(),
        ));
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"job_id": job_id, "status": "queued"})),
    ))
}
pub async fn capabilities(a: Auth) -> Json<Value> {
    Json(
        json!({"permissions":a.permissions,"username":a.username,"administrator":a.administrator,"can_administer":a.can_administer,"privileged_operations":"Require administrative access: a helper-issued token for a member of the administrator group","disabled":{"network_changes":"Connection rollback adapter pending","disk_changes":"Device identity and recovery guards pending","sudo_policies":"Restricted policy validation pending"}}),
    )
}
pub async fn settings(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("system.read")?;
    Ok(Json(
        json!({"sample_seconds":s.sample_seconds.load(Ordering::Relaxed),"retention_days":s.retention_days.load(Ordering::Relaxed),"version":env!("CARGO_PKG_VERSION"),"bind":s.config.bind.to_string(),"public_origin":s.config.public_origin,"file_root":s.config.file_root,"secure_cookies":s.config.secure_cookies}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    sample_seconds: u64,
    retention_days: u64,
}
pub async fn update_settings(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(b): ApiJson<Settings>,
) -> ApiResult<Json<Value>> {
    a.require("settings.manage")?;
    if !(2..=60).contains(&b.sample_seconds) || !(1..=30).contains(&b.retention_days) {
        return Err(ApiError::bad(
            "Sampling must be 2–60 seconds and retention 1–30 days",
        ));
    }
    let mut tx = s.db.begin().await?;
    for (k, v) in [
        ("sample_seconds", b.sample_seconds),
        ("retention_days", b.retention_days),
    ] {
        sqlx::query(
            "INSERT INTO settings VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        )
        .bind(k)
        .bind(v.to_string())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    s.sample_seconds.store(b.sample_seconds, Ordering::Relaxed);
    s.retention_days.store(b.retention_days, Ordering::Relaxed);
    database::audit(
        &s.db,
        Some(&a.username),
        "settings.update",
        "monitoring",
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn sessions(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    let rows = sqlx::query(
        "SELECT token_hash,created_at,expires_at FROM sessions WHERE username=? AND expires_at>? ORDER BY created_at DESC",
    )
    .bind(&a.username)
    .bind(now())
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(
        rows.iter()
            .map(|r| json!({
                "created_at": r.get::<i64, _>(1),
                "expires_at": r.get::<i64, _>(2),
                "current": auth::constant_eq(r.get::<String, _>(0).as_str(), &a.session_hash),
                "administrative": s.admin_sessions.lock().unwrap().contains_key(r.get::<String, _>(0).as_str())
            }))
            .collect::<Vec<_>>()
    )))
}
/// Sign this Linux account out everywhere, including this browser.
pub async fn revoke_sessions(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    let hashes: Vec<String> =
        sqlx::query_scalar("SELECT token_hash FROM sessions WHERE username=?")
            .bind(&a.username)
            .fetch_all(&s.db)
            .await?;
    for hash in &hashes {
        auth::revoke_admin(&s, hash).await;
    }
    sqlx::query("DELETE FROM sessions WHERE username=?")
        .bind(&a.username)
        .execute(&s.db)
        .await?;
    database::audit(
        &s.db,
        Some(&a.username),
        "sessions.revoke",
        "all",
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn audit_log(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("audit.read")?;
    let rows = sqlx::query(
        "SELECT id,timestamp,actor,action,target,outcome FROM audit ORDER BY id DESC LIMIT 200",
    )
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(rows.iter().map(|r|json!({"id":r.get::<i64,_>("id"),"timestamp":r.get::<i64,_>("timestamp"),"actor":r.get::<Option<String>,_>("actor"),"action":r.get::<String,_>("action"),"target":r.get::<Option<String>,_>("target"),"outcome":r.get::<String,_>("outcome")})).collect::<Vec<_>>())))
}
pub async fn jobs(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("audit.read")?;
    let rows = sqlx::query(
        "SELECT id,actor,permission,operation,target,status,code,message,created_at,finished_at FROM operation_jobs ORDER BY created_at DESC, rowid DESC LIMIT 100",
    )
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(
        rows.iter()
            .map(|r| json!({
                "id": r.get::<String, _>("id"),
                "actor": r.get::<String, _>("actor"),
                "permission": r.get::<String, _>("permission"),
                "operation": r.get::<String, _>("operation"),
                "target": r.get::<String, _>("target"),
                "status": r.get::<String, _>("status"),
                "code": r.get::<Option<String>, _>("code"),
                "message": r.get::<Option<String>, _>("message"),
                "created_at": r.get::<i64, _>("created_at"),
                "finished_at": r.get::<Option<i64>, _>("finished_at"),
            }))
            .collect::<Vec<_>>()
    )))
}
pub async fn job_detail(
    State(s): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let row = sqlx::query(
        "SELECT id,actor,permission,operation,target,status,code,message,created_at,finished_at,transaction_id,output FROM operation_jobs WHERE id=?",
    )
    .bind(&id)
    .fetch_optional(&s.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "not_found", "Operation job not found".into()))?;
    let actor: String = row.get("actor");
    if actor != a.username {
        a.require("audit.read")?;
    }
    Ok(Json(json!({
        "id": row.get::<String, _>("id"),
        "actor": actor,
        "permission": row.get::<String, _>("permission"),
        "operation": row.get::<String, _>("operation"),
        "target": row.get::<String, _>("target"),
        "status": row.get::<String, _>("status"),
        "code": row.get::<Option<String>, _>("code"),
        "message": row.get::<Option<String>, _>("message"),
        "created_at": row.get::<i64, _>("created_at"),
        "finished_at": row.get::<Option<i64>, _>("finished_at"),
        "transaction": row.get::<Option<String>, _>("transaction_id"),
        "output": row.get::<Option<String>, _>("output"),
    })))
}
pub async fn export_settings(
    State(s): State<AppState>,
    a: Auth,
) -> ApiResult<axum::response::Response> {
    use axum::{http::header, response::IntoResponse};
    a.require("settings.manage")?;
    a.require("audit.read")?;
    let payload = json!({
        "exported_at": now(),
        "version": env!("CARGO_PKG_VERSION"),
        "authentication": "linux",
        "configuration": {
            "bind": s.config.bind.to_string(),
            "public_origin": s.config.public_origin,
            "secure_cookies": s.config.secure_cookies,
            "file_root": s.config.file_root,
            "sample_seconds": s.sample_seconds.load(Ordering::Relaxed),
            "retention_days": s.retention_days.load(Ordering::Relaxed),
        },
        "note": "Sanitized export: sessions and administrator tokens are excluded. Accounts and administrator rights come from the operating system.",
    });
    database::audit(
        &s.db,
        Some(&a.username),
        "settings.export",
        "sanitized_config",
        "success",
    )
    .await?;
    let bytes = serde_json::to_vec_pretty(&payload)
        .map_err(|_| ApiError::bad("Configuration export serialization failed"))?;
    let mut response = bytes.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"linuxpilot-config-export.json\""
            .parse()
            .unwrap(),
    );
    Ok(response)
}
