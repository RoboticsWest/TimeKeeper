use shared::{
  Timestamp, Uuid,
  model::{Attendance, Checkout},
};
use sqlx::PgExecutor;

macro_rules! columns {
  () => {
    "id, team_member_id, session_id, check_in_time, check_out_time,
  checkout_kind, checkout_source, checked_out_late"
  };
}

/// Errors with a unique violation if the member is already checked in
pub async fn check_in(
  db: impl PgExecutor<'_>,
  id: Uuid,
  team_member_id: Uuid,
  session_id: Uuid,
  at: Timestamp,
) -> anyhow::Result<Attendance> {
  let row = sqlx::query_as(concat!(
    "INSERT INTO attendance (id, team_member_id, session_id, check_in_time)
    VALUES ($1, $2, $3, $4) RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(team_member_id)
  .bind(session_id)
  .bind(at)
  .fetch_one(db)
  .await?;
  Ok(row)
}

pub async fn check_out(
  db: impl PgExecutor<'_>,
  id: Uuid,
  checkout: Checkout,
) -> anyhow::Result<Option<Attendance>> {
  let row = sqlx::query_as(concat!(
    "UPDATE attendance SET check_out_time = $2, checkout_kind = $3, checkout_source = $4,
      checked_out_late = $5
    WHERE id = $1 AND check_out_time IS NULL RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(checkout.at)
  .bind(checkout.kind)
  .bind(checkout.source)
  .bind(checkout.late)
  .fetch_optional(db)
  .await?;
  Ok(row)
}

pub async fn update(
  db: impl PgExecutor<'_>,
  id: Uuid,
  session_id: Uuid,
  check_in_time: Timestamp,
  check_out_time: Option<Timestamp>,
) -> anyhow::Result<Option<Attendance>> {
  let row = sqlx::query_as(concat!(
    "UPDATE attendance SET session_id = $2, check_in_time = $3, check_out_time = $4,
      checkout_kind = CASE WHEN $4 IS NULL THEN NULL
        ELSE coalesce(checkout_kind, 'manual') END,
      checkout_source = CASE WHEN $4 IS NULL THEN NULL
        WHEN check_out_time IS NULL THEN 'admin' ELSE checkout_source END,
      checked_out_late = $4 IS NOT NULL AND checked_out_late
    WHERE id = $1 RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(session_id)
  .bind(check_in_time)
  .bind(check_out_time)
  .fetch_optional(db)
  .await?;
  Ok(row)
}

pub async fn insert(db: impl PgExecutor<'_>, row: &Attendance) -> anyhow::Result<()> {
  sqlx::query(
    "INSERT INTO attendance (id, team_member_id, session_id, check_in_time, check_out_time,
      checkout_kind, checkout_source, checked_out_late)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
  )
  .bind(row.id)
  .bind(row.team_member_id)
  .bind(row.session_id)
  .bind(row.check_in_time)
  .bind(row.check_out_time)
  .bind(row.checkout_kind)
  .bind(row.checkout_source)
  .bind(row.checked_out_late)
  .execute(db)
  .await?;
  Ok(())
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<Attendance>> {
  let row = sqlx::query_as(concat!("SELECT ", columns!(), " FROM attendance WHERE id = $1"))
    .bind(id)
    .fetch_optional(db)
    .await?;
  Ok(row)
}

pub async fn open(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Attendance>> {
  let rows = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM attendance WHERE check_out_time IS NULL ORDER BY check_in_time DESC, id DESC"
  ))
  .fetch_all(db)
  .await?;
  Ok(rows)
}

pub async fn open_for_member(
  db: impl PgExecutor<'_>,
  team_member_id: Uuid,
) -> anyhow::Result<Option<Attendance>> {
  let row = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM attendance WHERE team_member_id = $1 AND check_out_time IS NULL"
  ))
  .bind(team_member_id)
  .fetch_optional(db)
  .await?;
  Ok(row)
}

pub async fn for_session(
  db: impl PgExecutor<'_>,
  session_id: Uuid,
) -> anyhow::Result<Vec<Attendance>> {
  let rows = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM attendance WHERE session_id = $1 ORDER BY check_in_time, id"
  ))
  .bind(session_id)
  .fetch_all(db)
  .await?;
  Ok(rows)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Attendance>> {
  let rows =
    sqlx::query_as(concat!("SELECT ", columns!(), " FROM attendance ORDER BY check_in_time, id"))
      .fetch_all(db)
      .await?;
  Ok(rows)
}

pub async fn last_activity(
  db: impl PgExecutor<'_>,
  team_member_id: Uuid,
) -> anyhow::Result<Option<Timestamp>> {
  let at = sqlx::query_scalar(
    "SELECT max(coalesce(check_out_time, check_in_time)) FROM attendance WHERE team_member_id = $1",
  )
  .bind(team_member_id)
  .fetch_one(db)
  .await?;
  Ok(at)
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM attendance WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}

pub async fn delete_all(db: impl PgExecutor<'_>) -> anyhow::Result<u64> {
  Ok(sqlx::query("DELETE FROM attendance").execute(db).await?.rows_affected())
}
