//! HTTP layer: ARM-style resource API, portal helper API, SSE events, embedded SPA.
pub mod arm;
pub mod easyauth;
pub mod entra;
pub mod web;

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use portal_core::Error;
use serde_json::json;

pub struct ApiError(pub Error);
impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError(e)
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self.0 {
            Error::NotFound(_) => (StatusCode::NOT_FOUND, "ResourceNotFound"),
            Error::Conflict(_) => (StatusCode::CONFLICT, "Conflict"),
            Error::Invalid(_) => (StatusCode::BAD_REQUEST, "InvalidRequest"),
            Error::Docker(_) => (StatusCode::SERVICE_UNAVAILABLE, "DockerUnavailable"),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "InternalError"),
        };
        (status, Json(json!({"error": {"code": code, "message": self.0.to_string()}}))).into_response()
    }
}
pub type ApiResult<T> = Result<T, ApiError>;
