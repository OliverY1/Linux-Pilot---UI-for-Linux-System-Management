//! Sign-in with Linux accounts and per-session administrative access, as in Cockpit.
//!
//! The privileged helper authenticates through PAM. Every signed-in account has
//! limited, read-only access. A member of an administrator group (`sudo` on
//! Debian) can turn on administrative access by entering the password again;
//! the helper then issues an administrator token that this process keeps in
//! memory only. Root operations need that token, and the helper checks it.
use crate::error::ApiJson;
use crate::{
    app::AppState,
    database::{audit, now},
    error::{ApiError, ApiResult},
    helper,
};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use linuxpilot_shared::{
    AuthenticationResult, HelperRequest, HelperResponse, valid_login_password, valid_name,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const SESSION_SECONDS: i64 = 12 * 60 * 60;
/// How long the API trusts an administrator token before asking the helper again.
const ADMIN_REVALIDATION: Duration = Duration::from_secs(30);
/// Available to every signed-in Linux account: information that a local
/// account can read anyway.
pub const LIMITED_PERMISSIONS: &[&str] = &[
    "system.read",
    "processes.read",
    "users.read",
    "groups.read",
    "services.read",
    "network.read",
    "storage.read",
    "packages.read",
    "ssh.read",
    "scheduler.read",
    "security.read",
];
/// Added while administrative access is on.
pub const ADMINISTRATIVE_PERMISSIONS: &[&str] = &[
    "logs.read",
    "files.read",
    "files.write",
    "permissions.read",
    "permissions.manage",
    "docker.read",
    "docker.manage",
    "scheduler.manage",
    "storage.manage",
    "terminal.access",
    "audit.read",
    "settings.manage",
    "processes.manage",
    "services.manage",
    "packages.manage",
    "firewall.manage",
    "ssh.manage",
    "users.create",
    "users.modify",
    "users.delete",
    "groups.manage",
];

/// Administrative state of one browser session, kept in memory only.
pub struct AdminSession {
    pub token: String,
    pub validated: Instant,
}

pub fn random_token() -> String {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}
pub fn digest(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}
pub fn constant_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}
fn session_cookie(token: &str, max_age: i64, secure: bool) -> String {
    format!(
        "linuxpilot_session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{}",
        if secure { "; Secure" } else { "" }
    )
}
fn authentication_failed() -> ApiError {
    ApiError(
        StatusCode::UNAUTHORIZED,
        "authentication_failed",
        "Wrong user name or password".into(),
    )
}
pub fn administrative_access_required() -> ApiError {
    ApiError(
        StatusCode::FORBIDDEN,
        "administrative_access_required",
        "Turn on administrative access to do this".into(),
    )
}

#[derive(Clone, Serialize)]
pub struct Auth {
    /// The Linux account name.
    pub username: String,
    pub uid: u32,
    /// Member of an administrator group when it signed in.
    pub can_administer: bool,
    /// Administrative access is on for this session.
    pub administrator: bool,
    pub permissions: Vec<String>,
    pub csrf: String,
    #[serde(skip)]
    pub session_hash: String,
    #[serde(skip)]
    admin_token: Option<String>,
}
impl Auth {
    pub fn require(&self, p: &str) -> ApiResult<()> {
        if self.permissions.iter().any(|v| v == p) {
            Ok(())
        } else if ADMINISTRATIVE_PERMISSIONS.contains(&p) {
            Err(administrative_access_required())
        } else {
            Err(ApiError::forbidden())
        }
    }
    /// The helper-issued token for root operations.
    pub fn admin_token(&self) -> ApiResult<String> {
        self.admin_token
            .clone()
            .ok_or_else(administrative_access_required)
    }
}
/// End this process's record of a session's administrative access.
pub fn forget_admin(s: &AppState, session_hash: &str) -> Option<String> {
    s.admin_sessions
        .lock()
        .unwrap()
        .remove(session_hash)
        .map(|a| a.token)
}
/// Forget and revoke administrative access; the helper call is best effort.
pub async fn revoke_admin(s: &AppState, session_hash: &str) {
    if let Some(token) = forget_admin(s, session_hash) {
        let _ = helper::call(s, HelperRequest::Revoke { token }).await;
    }
}
/// The session's administrator token, revalidated with the helper at most
/// every 30 seconds so that removal from `sudo` ends access promptly.
async fn live_admin_token(s: &AppState, session_hash: &str) -> Option<String> {
    let (token, fresh) = {
        let sessions = s.admin_sessions.lock().unwrap();
        let admin = sessions.get(session_hash)?;
        (
            admin.token.clone(),
            admin.validated.elapsed() < ADMIN_REVALIDATION,
        )
    };
    if fresh {
        return Some(token);
    }
    match helper::call(
        s,
        HelperRequest::Validate {
            token: token.clone(),
        },
    )
    .await
    {
        Ok(_) => {
            if let Some(admin) = s.admin_sessions.lock().unwrap().get_mut(session_hash) {
                admin.validated = Instant::now();
            }
            Some(token)
        }
        Err(_) => {
            forget_admin(s, session_hash);
            None
        }
    }
}
pub async fn from_headers(s: &AppState, headers: &HeaderMap) -> ApiResult<Auth> {
    let token = headers
        .get("cookie")
        .and_then(|v| v.to_str().ok())
        .and_then(|c| {
            c.split(';')
                .map(str::trim)
                .find_map(|c| c.strip_prefix("linuxpilot_session="))
        })
        .ok_or_else(ApiError::unauthenticated)?;
    if token.len() != 64 {
        return Err(ApiError::unauthenticated());
    }
    from_hash(s, &digest(token)).await
}
pub async fn from_hash(s: &AppState, hash: &str) -> ApiResult<Auth> {
    let row = sqlx::query(
        "SELECT username,uid,can_administer,csrf FROM sessions WHERE token_hash=? AND expires_at>?",
    )
    .bind(hash)
    .bind(now())
    .fetch_optional(&s.db)
    .await?
    .ok_or_else(ApiError::unauthenticated)?;
    let admin_token = live_admin_token(s, hash).await;
    let mut permissions: Vec<String> = LIMITED_PERMISSIONS.iter().map(|p| p.to_string()).collect();
    if admin_token.is_some() {
        permissions.extend(ADMINISTRATIVE_PERMISSIONS.iter().map(|p| p.to_string()));
    }
    Ok(Auth {
        username: row.get("username"),
        uid: row.get::<i64, _>("uid") as u32,
        can_administer: row.get::<i64, _>("can_administer") != 0,
        administrator: admin_token.is_some(),
        permissions,
        csrf: row.get("csrf"),
        session_hash: hash.into(),
        admin_token,
    })
}
impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        from_headers(state, &parts.headers).await
    }
}
fn authentication_result(response: HelperResponse) -> ApiResult<AuthenticationResult> {
    response
        .data
        .and_then(|d| serde_json::from_value(d).ok())
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_GATEWAY,
                "helper_protocol",
                "Invalid helper response".into(),
            )
        })
}
pub async fn status(State(s): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    Ok(Json(
        json!({"authentication":"linux","helper_available":helper::available(&s).await}),
    ))
}
pub async fn me(auth: Auth) -> Json<Auth> {
    Json(auth)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    /// Turn on administrative access immediately (Cockpit remembers this choice).
    #[serde(default)]
    pub administrative: bool,
}
pub async fn login(
    State(s): State<AppState>,
    ApiJson(c): ApiJson<Credentials>,
) -> ApiResult<Response> {
    if !valid_name(&c.username) || !valid_login_password(&c.password) {
        audit(&s.db, None, "auth.login", "", "denied").await?;
        return Err(authentication_failed());
    }
    let username = c.username;
    let response = helper::call(
        &s,
        HelperRequest::Authenticate {
            username: username.clone(),
            password: c.password,
            elevate: c.administrative,
        },
    )
    .await;
    let response = match response {
        Ok(r) => r,
        Err(e) => {
            audit(&s.db, None, "auth.login", &username, e.1).await?;
            return Err(e);
        }
    };
    let result = authentication_result(response)?;
    if result.identity.username != username {
        return Err(authentication_failed());
    }
    audit(
        &s.db,
        Some(&username),
        "auth.login",
        "",
        if result.admin_token.is_some() {
            "success_administrative"
        } else {
            "success"
        },
    )
    .await?;
    let token = random_token();
    let csrf = random_token();
    let hash = digest(&token);
    sqlx::query("INSERT INTO sessions(token_hash,username,uid,can_administer,csrf,created_at,expires_at) VALUES(?,?,?,?,?,?,?)")
        .bind(&hash)
        .bind(&result.identity.username)
        .bind(i64::from(result.identity.uid))
        .bind(result.identity.can_administer)
        .bind(&csrf)
        .bind(now())
        .bind(now() + SESSION_SECONDS)
        .execute(&s.db)
        .await?;
    let administrator = result.admin_token.is_some();
    if let Some(admin_token) = result.admin_token {
        s.admin_sessions.lock().unwrap().insert(
            hash,
            AdminSession {
                token: admin_token,
                validated: Instant::now(),
            },
        );
    }
    let mut response = Json(json!({"csrf":csrf,"administrator":administrator})).into_response();
    response.headers_mut().insert(
        "set-cookie",
        session_cookie(&token, SESSION_SECONDS, s.config.secure_cookies)
            .parse()
            .unwrap(),
    );
    Ok(response)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Elevation {
    pub password: String,
}
/// Turn on administrative access (Cockpit's "Limited access" switch).
pub async fn enable_administrative(
    State(s): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<Elevation>,
) -> ApiResult<Json<serde_json::Value>> {
    if auth.administrator {
        return Ok(Json(json!({"administrator":true})));
    }
    if !valid_login_password(&body.password) {
        return Err(authentication_failed());
    }
    // The helper decides from live group membership, so an account that was
    // added to `sudo` after signing in can turn administrative access on.
    let response = helper::call(
        &s,
        HelperRequest::Elevate {
            username: auth.username.clone(),
            password: body.password,
        },
    )
    .await;
    let response = match response {
        Ok(r) => r,
        Err(e) => {
            if e.1 == "not_administrator" {
                sqlx::query("UPDATE sessions SET can_administer=0 WHERE token_hash=?")
                    .bind(&auth.session_hash)
                    .execute(&s.db)
                    .await?;
            }
            audit(
                &s.db,
                Some(&auth.username),
                "auth.administrative",
                "on",
                e.1,
            )
            .await?;
            return Err(e);
        }
    };
    let result = authentication_result(response)?;
    let token = result
        .admin_token
        .filter(|_| result.identity.username == auth.username)
        .ok_or_else(administrative_access_required)?;
    sqlx::query("UPDATE sessions SET can_administer=1 WHERE token_hash=?")
        .bind(&auth.session_hash)
        .execute(&s.db)
        .await?;
    s.admin_sessions.lock().unwrap().insert(
        auth.session_hash.clone(),
        AdminSession {
            token,
            validated: Instant::now(),
        },
    );
    audit(
        &s.db,
        Some(&auth.username),
        "auth.administrative",
        "on",
        "success",
    )
    .await?;
    Ok(Json(json!({"administrator":true})))
}
/// Return to limited access.
pub async fn disable_administrative(
    State(s): State<AppState>,
    auth: Auth,
) -> ApiResult<Json<serde_json::Value>> {
    revoke_admin(&s, &auth.session_hash).await;
    audit(
        &s.db,
        Some(&auth.username),
        "auth.administrative",
        "off",
        "success",
    )
    .await?;
    Ok(Json(json!({"administrator":false})))
}
pub async fn logout(State(s): State<AppState>, auth: Auth) -> ApiResult<Response> {
    revoke_admin(&s, &auth.session_hash).await;
    sqlx::query("DELETE FROM sessions WHERE token_hash=?")
        .bind(&auth.session_hash)
        .execute(&s.db)
        .await?;
    audit(&s.db, Some(&auth.username), "auth.logout", "", "success").await?;
    let mut r = Json(json!({"ok":true})).into_response();
    r.headers_mut().insert(
        "set-cookie",
        session_cookie("", 0, s.config.secure_cookies)
            .parse()
            .unwrap(),
    );
    Ok(r)
}
