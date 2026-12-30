use axum::{
  Json,
  http::StatusCode,
  response::{IntoResponse, Response},
};
use shared::api;

use crate::service::Error;

pub struct ApiError(pub Error);

impl<E: Into<Error>> From<E> for ApiError {
  fn from(error: E) -> Self {
    Self(error.into())
  }
}

impl IntoResponse for ApiError {
  fn into_response(self) -> Response {
    let status = match &self.0 {
      Error::Unauthorized => StatusCode::UNAUTHORIZED,
      Error::Forbidden => StatusCode::FORBIDDEN,
      Error::NotFound(_) => StatusCode::NOT_FOUND,
      Error::Invalid(_) => StatusCode::BAD_REQUEST,
      Error::Conflict(_) => StatusCode::CONFLICT,
      Error::TooMany(_) => StatusCode::TOO_MANY_REQUESTS,
      Error::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    let message = match self.0 {
      Error::Internal(error) => {
        tracing::error!(error = format!("{error:#}"), "request failed");
        "Something went wrong. Try again".to_owned()
      }
      other => other.to_string(),
    };
    (status, Json(api::ApiError { error: message })).into_response()
  }
}
