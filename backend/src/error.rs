use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub &'static str, pub String);
impl ApiError {
    pub fn bad(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, "invalid_input", message.into())
    }
    pub fn forbidden() -> Self {
        Self(
            StatusCode::FORBIDDEN,
            "permission_denied",
            "You do not have permission for this operation".into(),
        )
    }
    pub fn unauthenticated() -> Self {
        Self(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "Sign in to continue".into(),
        )
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self(StatusCode::NOT_IMPLEMENTED, "unsupported", message.into())
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(json!({"error":{"code":self.1,"message":self.2}})),
        )
            .into_response()
    }
}
impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error = %e, "database operation failed");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "database_error",
            "Database operation failed".into(),
        )
    }
}
impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        tracing::warn!(error = %e, "OS operation failed");
        Self(
            StatusCode::CONFLICT,
            "os_error",
            "The operating system denied or could not complete this operation".into(),
        )
    }
}
pub type ApiResult<T> = Result<T, ApiError>;

/// Normalize framework extraction failures into the documented error envelope.
pub struct ApiJson<T>(pub T);
impl<T, S> axum::extract::FromRequest<S> for ApiJson<T>
where
    T: serde::de::DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;
    async fn from_request(req: axum::extract::Request, state: &S) -> Result<Self, Self::Rejection> {
        axum::Json::<T>::from_request(req, state)
            .await
            .map(|v| Self(v.0))
            .map_err(|_| {
                ApiError(
                    axum::http::StatusCode::BAD_REQUEST,
                    "invalid_json",
                    "Request body is malformed or contains invalid fields".into(),
                )
            })
    }
}
pub struct ApiQuery<T>(pub T);
impl<T, S> axum::extract::FromRequestParts<S> for ApiQuery<T>
where
    T: serde::de::DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;
    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        axum::extract::Query::<T>::from_request_parts(parts, state)
            .await
            .map(|v| Self(v.0))
            .map_err(|_| ApiError::bad("Query parameters are malformed or invalid"))
    }
}
