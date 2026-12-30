use shared::{Timestamp, Uuid, model::Session};
use sqlx::PgExecutor;

macro_rules! columns {
  () => {
    "id, start_time, end_time, location_id, finished, actual_start_time, actual_end_time"
  };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fields {
  pub start_time: Timestamp,
  pub end_time: Timestamp,
  pub location_id: Uuid,
  pub finished: bool,
}

pub async fn create(db: impl PgExecutor<'_>, id: Uuid, fields: Fields) -> anyhow::Result<Session> {
  let session = sqlx::query_as(concat!(
    "INSERT INTO sessions (id, start_time, end_time, location_id, finished)
    VALUES ($1, $2, $3, $4, $5) RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(fields.start_time)
  .bind(fields.end_time)
  .bind(fields.location_id)
  .bind(fields.finished)
  .fetch_one(db)
  .await?;
  Ok(session)
}

pub async fn update(
  db: impl PgExecutor<'_>,
  id: Uuid,
  fields: Fields,
) -> anyhow::Result<Option<Session>> {
  let session = sqlx::query_as(concat!(
    "UPDATE sessions SET start_time = $2, end_time = $3, location_id = $4, finished = $5
    WHERE id = $1 RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(fields.start_time)
  .bind(fields.end_time)
  .bind(fields.location_id)
  .bind(fields.finished)
  .fetch_optional(db)
  .await?;
  Ok(session)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<Session>> {
  let session = sqlx::query_as(concat!("SELECT ", columns!(), " FROM sessions WHERE id = $1"))
    .bind(id)
    .fetch_optional(db)
    .await?;
  Ok(session)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Session>> {
  let sessions = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM sessions ORDER BY start_time DESC, id DESC"
  ))
  .fetch_all(db)
  .await?;
  Ok(sessions)
}

pub async fn unfinished(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Session>> {
  let sessions = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM sessions WHERE NOT finished ORDER BY start_time, id"
  ))
  .fetch_all(db)
  .await?;
  Ok(sessions)
}

pub async fn set_finished(
  db: impl PgExecutor<'_>,
  id: Uuid,
  finished: bool,
) -> anyhow::Result<bool> {
  let done = sqlx::query("UPDATE sessions SET finished = $2 WHERE id = $1")
    .bind(id)
    .bind(finished)
    .execute(db)
    .await?;
  Ok(done.rows_affected() == 1)
}

pub async fn refresh_actual_times(
  db: impl PgExecutor<'_>,
  id: Uuid,
) -> anyhow::Result<Option<Session>> {
  let session = sqlx::query_as(
    "UPDATE sessions s SET actual_start_time = a.first_in, actual_end_time = a.last_out
    FROM (
      SELECT min(check_in_time) AS first_in,
        CASE WHEN bool_or(check_out_time IS NULL) THEN NULL ELSE max(check_out_time) END AS last_out
      FROM attendance WHERE session_id = $1
    ) a
    WHERE s.id = $1
    RETURNING s.id, s.start_time, s.end_time, s.location_id, s.finished, s.actual_start_time,
      s.actual_end_time",
  )
  .bind(id)
  .fetch_optional(db)
  .await?;
  Ok(session)
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM sessions WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}

pub async fn delete_all(db: impl PgExecutor<'_>) -> anyhow::Result<u64> {
  Ok(sqlx::query("DELETE FROM sessions").execute(db).await?.rows_affected())
}
