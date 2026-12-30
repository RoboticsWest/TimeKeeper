use axum::{Json, extract::FromRequestParts, extract::State, http::request::Parts};
use shared::api::{LoginRequest, LoginResponse, Me};

use super::{AppState, error::ApiError};
use crate::service::{Error, auth};

pub struct Caller(pub Me);

impl FromRequestParts<AppState> for Caller {
  type Rejection = ApiError;

  async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
    let token = parts
      .headers
      .get(axum::http::header::AUTHORIZATION)
      .and_then(|value| value.to_str().ok())
      .and_then(|value| value.strip_prefix("Bearer "))
      .ok_or(Error::Unauthorized)?;
    Ok(Self(auth::authenticate(&state.pool, &state.keys, token.trim()).await?))
  }
}

pub async fn login(
  State(state): State<AppState>,
  Json(request): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
  let password = request.password.into();
  Ok(Json(auth::login(&state.pool, &state.keys, &request.username, &password).await?))
}
