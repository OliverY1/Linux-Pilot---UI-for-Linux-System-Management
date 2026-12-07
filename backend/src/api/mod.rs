use crate::error::{ApiJson, ApiQuery};
use crate::{
    app::AppState,
    auth::{self, Auth},
    database::{self, now},
    error::{ApiError, ApiResult},
    modules::{inventory, systemd},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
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
pub async fn users(a: Auth) -> ApiResult<Json<Value>> {
    a.require("users.read")?;
    Ok(Json(inventory::users().await?))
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
pub async fn package_updates(a: Auth) -> ApiResult<Json<Value>> {
    a.require("packages.read")?;
    Ok(Json(inventory::package_updates().await?))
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
    let result = helper(
        &s,
        &a.id,
        linuxpilot_shared::Operation::ListSshKeys { username },
    )
    .await?;
    Ok(Json(result.data.unwrap_or_else(|| json!({"keys": []}))))
}
pub async fn network(a: Auth) -> ApiResult<Json<Value>> {
    a.require("network.read")?;
    Ok(Json(inventory::network().await?))
}
pub async fn storage(a: Auth) -> ApiResult<Json<Value>> {
    a.require("storage.read")?;
    Ok(Json(inventory::storage().await?))
}
pub async fn firewall(a: Auth) -> ApiResult<Json<Value>> {
    a.require("security.read")?;
    Ok(Json(inventory::firewall().await?))
}
pub async fn ssh(a: Auth) -> ApiResult<Json<Value>> {
    a.require("ssh.read")?;
    Ok(Json(inventory::ssh().await?))
}
pub async fn docker(a: Auth) -> ApiResult<Json<Value>> {
    a.require("docker.read")?;
    Ok(Json(inventory::docker().await?))
}
pub async fn scheduler(a: Auth) -> ApiResult<Json<Value>> {
    a.require("scheduler.read")?;
    Ok(Json(inventory::scheduler().await?))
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
        json!({"title":"Review OS grants independently","reason":"Helper grants are root-owned and separate from application roles. Installation grants no privileged operations.","level":"guidance"}),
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
    pub permission: &'static str,
    pub target: String,
    pub operation: linuxpilot_shared::Operation,
}
pub async fn run_job_worker(s: AppState, mut rx: tokio::sync::mpsc::Receiver<QueuedJob>) {
    while let Some(job) = rx.recv().await {
        let _ = sqlx::query("UPDATE operation_jobs SET status='running' WHERE id=?")
            .bind(&job.job_id)
            .execute(&s.db)
            .await;
        let _lock = s.privileged_lock.lock().await;
        let result = helper(&s, &job.actor, job.operation).await;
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
    .bind(&a.id)
    .bind(permission)
    .bind(kind)
    .bind(&target)
    .bind("running")
    .bind(started)
    .execute(&s.db)
    .await?;
    database::audit(&s.db, Some(&a.id), permission, &target, "requested").await?;
    let result = helper(&s, &a.id, body.operation).await;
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
        Some(&a.id),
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
    .bind(&a.id)
    .bind(permission)
    .bind(kind)
    .bind(&target)
    .bind("queued")
    .bind(now())
    .execute(&s.db)
    .await?;
    database::audit(&s.db, Some(&a.id), permission, &target, "requested").await?;
    if s.job_tx
        .try_send(QueuedJob {
            job_id: job_id.clone(),
            actor: a.id.clone(),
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
async fn helper(
    s: &AppState,
    actor: &str,
    operation: linuxpilot_shared::Operation,
) -> ApiResult<linuxpilot_shared::HelperResponse> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let result=tokio::time::timeout(std::time::Duration::from_secs(35),async {
        let mut socket=tokio::net::UnixStream::connect(&s.config.helper_socket).await.map_err(|_|ApiError::unsupported("Privileged helper is unavailable. An OS administrator must install and authorize it."))?;
        // Refuse to send credentials to a socket owned by an unprivileged process.
        if socket.peer_cred()?.uid()!=0 {return Err(ApiError::forbidden());}
        let request=linuxpilot_shared::HelperRequest{actor:actor.into(),operation};
        let mut data=serde_json::to_vec(&request).map_err(|_|ApiError::bad("Invalid operation"))?;data.push(b'\n');socket.write_all(&data).await?;
        let mut response=String::new();BufReader::new(socket).take(65536).read_line(&mut response).await?;
        let response:linuxpilot_shared::HelperResponse=serde_json::from_str(&response).map_err(|_|ApiError::bad("Invalid helper response"))?;
        if !response.ok {return Err(ApiError(StatusCode::FORBIDDEN,"helper_denied",response.message));}Ok(response)
    }).await;
    result.unwrap_or_else(|_| {
        Err(ApiError::unsupported(
            "Privileged operation timed out; inspect audit before retrying",
        ))
    })
}
pub async fn capabilities(a: Auth) -> Json<Value> {
    Json(
        json!({"permissions":a.permissions,"actor_id":a.id,"privileged_operations":"Require matching root-owned helper grants; web permissions alone are insufficient","disabled":{"terminal":"PTY OS identity isolation has not been implemented","network_changes":"Connection rollback adapter pending","firewall_changes":"Timed rollback adapter pending","package_changes":"Privileged APT execution and recovery pending (read-only simulation available)","disk_changes":"Device identity and recovery guards pending","scheduler_changes":"Typed user-job adapter pending","docker_control":"Independent root-equivalent authorization pending","sudo_policies":"Restricted policy validation pending"}}),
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
        Some(&a.id),
        "settings.update",
        "monitoring",
        "success",
    )
    .await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn accounts(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    a.require("accounts.manage")?;
    let rows =
        sqlx::query("SELECT id,username,role_id,disabled,created_at FROM users ORDER BY username")
            .fetch_all(&s.db)
            .await?;
    Ok(Json(json!(rows.iter().map(|r|json!({"id":r.get::<String,_>("id"),"username":r.get::<String,_>("username"),"role":r.get::<String,_>("role_id"),"disabled":r.get::<i64,_>("disabled")!=0,"created_at":r.get::<i64,_>("created_at")})).collect::<Vec<_>>())))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAccount {
    username: String,
    password: String,
    role: String,
}
fn valid_role(r: &str) -> bool {
    ["viewer", "operator", "user_manager", "administrator"].contains(&r)
}
pub async fn create_account(
    State(s): State<AppState>,
    a: Auth,
    ApiJson(b): ApiJson<NewAccount>,
) -> ApiResult<Json<Value>> {
    a.require("accounts.manage")?;
    if !linuxpilot_shared::valid_name(&b.username)
        || !auth::password_valid(&b.password)
        || !valid_role(&b.role)
    {
        return Err(ApiError::bad(
            "Invalid username, role, or password (minimum 12 bytes)",
        ));
    }
    let hash = auth::hash_password(b.password).await?;
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO users(id,username,password_hash,role_id,created_at) VALUES(?,?,?,?,?)",
    )
    .bind(&id)
    .bind(&b.username)
    .bind(hash)
    .bind(&b.role)
    .bind(now())
    .execute(&s.db)
    .await?;
    database::audit(&s.db, Some(&a.id), "accounts.create", &id, "success").await?;
    Ok(Json(json!({"id":id})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateAccount {
    role: String,
    disabled: bool,
}
pub async fn update_account(
    State(s): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<UpdateAccount>,
) -> ApiResult<Json<Value>> {
    a.require("accounts.manage")?;
    if id == a.id {
        return Err(ApiError::bad(
            "You cannot change your own role or disable your account",
        ));
    }
    if !valid_role(&b.role) {
        return Err(ApiError::bad("Unknown role"));
    }
    let mut tx = s.db.begin().await?;
    let result=sqlx::query("UPDATE users SET role_id=?,disabled=? WHERE id=? AND (role_id!='administrator' OR EXISTS(SELECT 1 FROM users WHERE role_id='administrator' AND disabled=0 AND id!=?))").bind(&b.role).bind(b.disabled).bind(&id).bind(&id).execute(&mut *tx).await?;
    if result.rows_affected() != 1 {
        return Err(ApiError::bad(
            "Account missing or it is the last active administrator",
        ));
    }
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    database::audit(&s.db, Some(&a.id), "accounts.update", &id, "success").await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn sessions(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    let rows = sqlx::query(
        "SELECT token_hash,created_at,expires_at FROM sessions WHERE user_id=? AND expires_at>? ORDER BY created_at DESC",
    )
    .bind(&a.id)
    .bind(now())
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(
        rows.iter()
            .map(|r| json!({
                "created_at": r.get::<i64, _>(1),
                "expires_at": r.get::<i64, _>(2),
                "current": auth::constant_eq(r.get::<String, _>(0).as_str(), &a.session_hash)
            }))
            .collect::<Vec<_>>()
    )))
}
pub async fn revoke_sessions(State(s): State<AppState>, a: Auth) -> ApiResult<Json<Value>> {
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(&a.id)
        .execute(&s.db)
        .await?;
    database::audit(&s.db, Some(&a.id), "sessions.revoke", "all", "success").await?;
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
        "SELECT id,actor,permission,operation,target,status,code,message,created_at,finished_at FROM operation_jobs WHERE id=?",
    )
    .bind(&id)
    .fetch_optional(&s.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "not_found", "Operation job not found".into()))?;
    let actor: String = row.get("actor");
    if actor != a.id {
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
    })))
}
pub async fn export_settings(
    State(s): State<AppState>,
    a: Auth,
) -> ApiResult<axum::response::Response> {
    use axum::{http::header, response::IntoResponse};
    a.require("accounts.manage")?;
    a.require("audit.read")?;
    let accounts =
        sqlx::query("SELECT id,username,role_id,disabled,created_at FROM users ORDER BY username")
            .fetch_all(&s.db)
            .await?;
    let perms =
        sqlx::query("SELECT role_id,permission FROM role_permissions ORDER BY role_id,permission")
            .fetch_all(&s.db)
            .await?;
    let payload = json!({
        "exported_at": now(),
        "version": env!("CARGO_PKG_VERSION"),
        "configuration": {
            "bind": s.config.bind.to_string(),
            "public_origin": s.config.public_origin,
            "secure_cookies": s.config.secure_cookies,
            "file_root": s.config.file_root,
            "sample_seconds": s.sample_seconds.load(Ordering::Relaxed),
            "retention_days": s.retention_days.load(Ordering::Relaxed),
        },
        "accounts": accounts.iter().map(|r| json!({
            "id": r.get::<String, _>("id"),
            "username": r.get::<String, _>("username"),
            "role": r.get::<String, _>("role_id"),
            "disabled": r.get::<i64, _>("disabled") != 0,
            "created_at": r.get::<i64, _>("created_at"),
        })).collect::<Vec<_>>(),
        "role_permissions": perms.iter().map(|r| json!({
            "role": r.get::<String, _>("role_id"),
            "permission": r.get::<String, _>("permission"),
        })).collect::<Vec<_>>(),
        "note": "Sanitized export: password hashes, session tokens, and setup tokens are excluded.",
    });
    database::audit(
        &s.db,
        Some(&a.id),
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
