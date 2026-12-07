use crate::error::ApiJson;
use crate::{
    app::AppState,
    database::{audit, now},
    error::{ApiError, ApiResult},
};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::Row;
use subtle::ConstantTimeEq;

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
pub fn password_valid(p: &str) -> bool {
    p.len() >= 12 && p.len() <= 256 && !p.contains('\0')
}
fn session_cookie(token: &str, max_age: u64, secure: bool) -> String {
    format!(
        "linuxpilot_session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{}",
        if secure { "; Secure" } else { "" }
    )
}
async fn verify_password(hash: String, password: String) -> bool {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash)
            .map(|h| {
                Argon2::default()
                    .verify_password(password.as_bytes(), &h)
                    .is_ok()
            })
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false)
}
pub async fn hash_password(password: String) -> ApiResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|h| h.to_string())
    })
    .await
    .map_err(|_| ApiError::bad("Password hashing failed"))?
    .map_err(|_| ApiError::bad("Password hashing failed"))
}
#[derive(Clone, Serialize)]
pub struct Auth {
    pub id: String,
    pub username: String,
    pub role: String,
    pub permissions: Vec<String>,
    pub csrf: String,
    #[serde(skip)]
    pub session_hash: String,
}
impl Auth {
    pub fn require(&self, p: &str) -> ApiResult<()> {
        if self.permissions.iter().any(|v| v == p) {
            Ok(())
        } else {
            Err(ApiError::forbidden())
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
    let row=sqlx::query("SELECT u.id,u.username,u.role_id,s.csrf FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=? AND s.expires_at>? AND u.disabled=0").bind(hash).bind(now()).fetch_optional(&s.db).await?.ok_or_else(ApiError::unauthenticated)?;
    let role: String = row.get("role_id");
    let permissions = sqlx::query_scalar("SELECT permission FROM role_permissions WHERE role_id=?")
        .bind(&role)
        .fetch_all(&s.db)
        .await?;
    Ok(Auth {
        id: row.get("id"),
        username: row.get("username"),
        role,
        csrf: row.get("csrf"),
        permissions,
        session_hash: hash.into(),
    })
}
impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        from_headers(state, &parts.headers).await
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    pub setup_token: Option<String>,
}
pub async fn status(State(s): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&s.db)
        .await?;
    Ok(Json(json!({"setup_required":count==0})))
}
pub async fn me(auth: Auth) -> Json<Auth> {
    Json(auth)
}
pub async fn setup(
    State(s): State<AppState>,
    ApiJson(c): ApiJson<Credentials>,
) -> ApiResult<Response> {
    if !constant_eq(
        c.setup_token.as_deref().unwrap_or("").trim(),
        &s.setup_token,
    ) {
        audit(&s.db, None, "auth.setup", "", "invalid_token").await?;
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "invalid_setup_token",
            "Invalid setup token. Use the token from this server's active installation, not a development/test token or your Linux password.".into(),
        ));
    }
    if !linuxpilot_shared::valid_name(&c.username) || !password_valid(&c.password) {
        return Err(ApiError::bad(
            "Use a lowercase username and a password of 12–256 bytes",
        ));
    }
    let hash = hash_password(c.password).await?;
    let mut tx = s.db.begin().await?;
    let id = uuid::Uuid::new_v4().to_string();
    let result=sqlx::query("INSERT INTO users(id,username,password_hash,role_id,created_at) SELECT ?,?,?,'administrator',? WHERE NOT EXISTS(SELECT 1 FROM users)").bind(&id).bind(&c.username).bind(hash).bind(now()).execute(&mut *tx).await?;
    if result.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "setup_complete",
            "Initial setup has already been completed".into(),
        ));
    }
    tx.commit().await?;
    audit(&s.db, Some(&id), "auth.setup", &c.username, "success").await?;
    let response = create_session(&s, &id).await?;
    let _ = tokio::fs::remove_file(s.config.data_dir.join("setup-token")).await;
    Ok(response)
}
pub async fn login(
    State(s): State<AppState>,
    ApiJson(c): ApiJson<Credentials>,
) -> ApiResult<Response> {
    if c.username.len() > 32 || c.password.len() > 256 {
        return Err(ApiError::unauthenticated());
    }
    let row = sqlx::query("SELECT id,password_hash FROM users WHERE username=? AND disabled=0")
        .bind(&c.username)
        .fetch_optional(&s.db)
        .await?;
    // Always perform Argon2, including unknown users, to reduce username timing disclosure.
    let hash = row
        .as_ref()
        .map(|r| r.get::<String, _>("password_hash"))
        .unwrap_or_else(|| s.dummy_hash.to_string());
    let valid = verify_password(hash, c.password).await;
    if !valid || row.is_none() {
        audit(&s.db, None, "auth.login", "", "denied").await?;
        return Err(ApiError::unauthenticated());
    }
    let id: String = row.unwrap().get("id");
    audit(&s.db, Some(&id), "auth.login", "", "success").await?;
    create_session(&s, &id).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    pub current_password: String,
    pub new_password: String,
}
pub async fn change_password(
    State(s): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<ChangePassword>,
) -> ApiResult<Response> {
    if body.current_password.is_empty() || body.current_password.len() > 256 {
        return Err(ApiError::bad("Current password is required"));
    }
    if !password_valid(&body.new_password) {
        return Err(ApiError::bad("Use a new password of 12–256 bytes"));
    }
    let hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id=? AND disabled=0")
            .bind(&auth.id)
            .fetch_optional(&s.db)
            .await?
            .ok_or_else(ApiError::unauthenticated)?;
    if !verify_password(hash, body.current_password).await {
        audit(&s.db, Some(&auth.id), "auth.password", "", "denied").await?;
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "invalid_credentials",
            "Current password is incorrect".into(),
        ));
    }
    let new_hash = hash_password(body.new_password).await?;
    let mut tx = s.db.begin().await?;
    let res = sqlx::query("UPDATE users SET password_hash=? WHERE id=? AND disabled=0")
        .bind(new_hash)
        .bind(&auth.id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() != 1 {
        return Err(ApiError::unauthenticated());
    }
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(&auth.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    audit(&s.db, Some(&auth.id), "auth.password", "", "success").await?;
    create_session(&s, &auth.id).await
}
async fn create_session(s: &AppState, id: &str) -> ApiResult<Response> {
    let token = random_token();
    let csrf = random_token();
    sqlx::query("INSERT INTO sessions VALUES(?,?,?,?,?)")
        .bind(digest(&token))
        .bind(id)
        .bind(&csrf)
        .bind(now())
        .bind(now() + 43200)
        .execute(&s.db)
        .await?;
    let mut response = Json(json!({"csrf":csrf})).into_response();
    response.headers_mut().insert(
        "set-cookie",
        session_cookie(&token, 43200, s.config.secure_cookies)
            .parse()
            .unwrap(),
    );
    Ok(response)
}
pub async fn logout(State(s): State<AppState>, auth: Auth) -> ApiResult<Response> {
    sqlx::query("DELETE FROM sessions WHERE token_hash=?")
        .bind(&auth.session_hash)
        .execute(&s.db)
        .await?;
    audit(&s.db, Some(&auth.id), "auth.logout", "", "success").await?;
    let mut r = Json(json!({"ok":true})).into_response();
    r.headers_mut().insert(
        "set-cookie",
        session_cookie("", 0, s.config.secure_cookies)
            .parse()
            .unwrap(),
    );
    Ok(r)
}
