mod auth;
mod error;
mod routes;
mod ws;

use std::path::Path;

use axum::{
  Json, Router,
  extract::State,
  http::{StatusCode, header},
  response::{IntoResponse, Response},
  routing::{delete, get, post, put},
};
use shared::api::Status;
use sqlx::PgPool;
use tokio::sync::broadcast;
use tower_http::services::{ServeDir, ServeFile};

pub use self::auth::Caller;
use crate::{
  db,
  repo::{logo, settings},
  service::{auth::Keys, topics::Event},
};

#[derive(Clone)]
pub struct AppState {
  pub pool: PgPool,
  pub keys: Keys,
  pub events: broadcast::Sender<Event>,
}

pub fn router(state: AppState, web_dir: Option<&Path>) -> Router {
  let api = Router::new()
    .route("/login", post(auth::login))
    .route("/status", get(status))
    .route("/logo", get(get_logo).put(routes::set_logo).delete(routes::delete_logo))
    .route("/ws", get(ws::upgrade))
    .route("/users", post(routes::create_user))
    .route("/users/{id}", put(routes::update_user).delete(routes::delete_user))
    .route("/team-members", post(routes::create_member))
    .route("/team-members/{id}", put(routes::update_member).delete(routes::delete_member))
    .route("/team-members/{id}/rfid-tags", delete(routes::delete_member_tags))
    .route("/team-members/clear", post(routes::clear_members))
    .route("/team-members/import/{member_type}", post(routes::import_members))
    .route("/rfid-tags", post(routes::create_tag))
    .route("/rfid-tags/{id}", delete(routes::delete_tag))
    .route("/locations", post(routes::create_location))
    .route("/locations/{id}", put(routes::rename_location).delete(routes::delete_location))
    .route("/locations/clear", post(routes::clear_locations))
    .route("/sessions", post(routes::create_session))
    .route("/sessions/{id}", put(routes::update_session).delete(routes::delete_session))
    .route("/sessions/clear", post(routes::clear_sessions))
    .route("/sessions/preview", post(routes::preview_session))
    .route("/sessions/import/{format}", post(routes::import_schedule))
    .route("/check", post(routes::check))
    .route("/attendance/{id}", put(routes::update_attendance).delete(routes::delete_attendance))
    .route("/attendance/clear", post(routes::clear_attendance))
    .route("/attendance/import", post(routes::import_attendance))
    .route("/notifications", post(routes::schedule_notification))
    .route("/notifications/{id}", delete(routes::delete_notification))
    .route("/notifications/{id}/status", put(routes::set_notification_status))
    .route("/notifications/clear", post(routes::clear_notifications))
    .route("/settings", put(routes::update_settings))
    .route("/settings/discord-token", put(routes::set_discord_token))
    .route("/purge", post(routes::purge))
    .route("/discord/roles", get(routes::discord_roles))
    .route("/discord/import", post(routes::discord_import));
  let app = Router::new().nest("/api", api).route("/healthz", get(healthz));
  let app = match web_dir {
    Some(dir) => {
      app.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html"))))
    }
    None => app,
  };
  app.with_state(state)
}

async fn healthz(State(state): State<AppState>) -> StatusCode {
  match db::ping(&state.pool).await {
    Ok(()) => StatusCode::OK,
    Err(error) => {
      tracing::error!(error = format!("{error:#}"), "health check failed");
      StatusCode::SERVICE_UNAVAILABLE
    }
  }
}

async fn status(State(state): State<AppState>) -> Result<Json<Status>, error::ApiError> {
  let settings = settings::get(&state.pool).await?;
  Ok(Json(Status {
    version: env!("CARGO_PKG_VERSION").into(),
    maintenance_mode: settings.maintenance_mode,
    maintenance_message: settings.maintenance_message,
    has_logo: logo::get(&state.pool).await?.is_some(),
  }))
}

async fn get_logo(State(state): State<AppState>) -> Result<Response, error::ApiError> {
  Ok(match logo::get(&state.pool).await? {
    Some(logo) => (
      [(header::CONTENT_TYPE, logo.content_type), (header::CACHE_CONTROL, "no-cache".into())],
      logo.data,
    )
      .into_response(),
    None => StatusCode::NOT_FOUND.into_response(),
  })
}
