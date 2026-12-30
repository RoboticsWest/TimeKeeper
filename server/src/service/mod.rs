pub mod attendance;
pub mod auth;
pub mod checkin;
pub mod imports;
pub mod reminders;
pub mod sessions;
pub mod settings;
pub mod stats;
pub mod throttle;
pub mod topics;
pub mod users;

use shared::{
  api::Me,
  model::{PermissionLevel, Resource},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
  #[error("Sign in first")]
  Unauthorized,
  #[error("You don't have permission to do that")]
  Forbidden,
  #[error("{0} not found")]
  NotFound(&'static str),
  #[error("{0}")]
  Invalid(String),
  #[error("{0}")]
  Conflict(String),
  #[error("{0}")]
  TooMany(String),
  #[error(transparent)]
  Internal(anyhow::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<anyhow::Error> for Error {
  fn from(error: anyhow::Error) -> Self {
    let Some(db) = error.downcast_ref::<sqlx::Error>().and_then(|e| e.as_database_error()) else {
      return Self::Internal(error);
    };
    if db.is_unique_violation() {
      Self::Conflict("That already exists".into())
    } else if db.is_foreign_key_violation() {
      Self::Conflict("That is still in use, or refers to something that doesn't exist".into())
    } else if db.is_check_violation() {
      Self::Invalid("That value isn't allowed".into())
    } else {
      Self::Internal(error)
    }
  }
}

impl From<sqlx::Error> for Error {
  fn from(error: sqlx::Error) -> Self {
    anyhow::Error::from(error).into()
  }
}

pub fn invalid(message: impl Into<String>) -> Error {
  Error::Invalid(message.into())
}

pub fn require(me: &Me, resource: Resource, level: PermissionLevel) -> Result<()> {
  if me.can(resource, level) { Ok(()) } else { Err(Error::Forbidden) }
}

pub fn found<T>(value: Option<T>, what: &'static str) -> Result<T> {
  value.ok_or(Error::NotFound(what))
}
