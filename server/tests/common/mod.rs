#![allow(dead_code)]

use std::time::Duration;

use postgresql_embedded::{PostgreSQL, Settings};
use shared::{
  Timestamp, Uuid,
  model::{Location, MemberType, Session, TeamMember},
};
use sqlx::PgPool;

/// Dropping the `PostgreSQL` stops the server and deletes its data
pub async fn test_db() -> anyhow::Result<(PostgreSQL, PgPool)> {
  let mut settings = Settings::new();
  settings.timeout = Some(Duration::from_secs(60));
  let mut pg = PostgreSQL::new(settings);
  pg.setup().await?;
  pg.start().await?;
  pg.create_database("test").await?;
  let pool = server::db::connect(&pg.settings().url("test")).await?;
  Ok((pg, pool))
}

pub fn at(text: &str) -> Timestamp {
  text.parse().expect("valid time")
}

pub fn id() -> Uuid {
  Uuid::now_v7()
}

pub async fn member(pool: &PgPool, first: &str, last: &str) -> TeamMember {
  let fields = server::repo::team_members::Fields {
    first_name: first,
    last_name: last,
    member_type: MemberType::Student,
    display_name: None,
    mobile_number: None,
    discord_id: None,
    quick_pin: None,
  };
  server::repo::team_members::create(pool, id(), &fields).await.expect("member created")
}

pub async fn location(pool: &PgPool, name: &str) -> Location {
  server::repo::locations::create(pool, id(), name).await.expect("location created")
}

pub async fn session(pool: &PgPool, location: &Location, start: &str, end: &str) -> Session {
  let fields = server::repo::sessions::Fields {
    start_time: at(start),
    end_time: at(end),
    location_id: location.id,
    finished: false,
  };
  server::repo::sessions::create(pool, id(), fields).await.expect("session created")
}

pub fn is_unique_violation(error: &anyhow::Error) -> bool {
  error
    .downcast_ref::<sqlx::Error>()
    .and_then(sqlx::Error::as_database_error)
    .is_some_and(|e| e.is_unique_violation())
}

pub fn is_check_violation(error: &anyhow::Error) -> bool {
  error
    .downcast_ref::<sqlx::Error>()
    .and_then(sqlx::Error::as_database_error)
    .is_some_and(|e| e.is_check_violation())
}
