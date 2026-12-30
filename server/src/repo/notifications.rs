use shared::{
  Timestamp, Uuid,
  model::{Notification, NotificationKind, NotificationStatus},
};
use sqlx::PgExecutor;

macro_rules! columns {
  () => {
    "id, kind, session_id, team_member_id, discord_message_id, scheduled_for, sent_at, status"
  };
}

#[derive(Debug, Clone, Copy)]
pub struct New {
  pub kind: NotificationKind,
  pub session_id: Uuid,
  pub team_member_id: Option<Uuid>,
  pub scheduled_for: Option<Timestamp>,
  pub status: NotificationStatus,
}

/// One per kind per session (per member for DMs): scheduling again returns the existing one
pub async fn schedule(db: &sqlx::PgPool, id: Uuid, new: New) -> anyhow::Result<Notification> {
  let notification = sqlx::query_as(concat!(
    "WITH new AS (
      INSERT INTO notifications (id, kind, session_id, team_member_id, scheduled_for, status)
      VALUES ($1, $2, $3, $4, $5, $6)
      ON CONFLICT DO NOTHING
      RETURNING ",
    columns!(),
    "
    )
    SELECT ",
    columns!(),
    " FROM new
    UNION ALL
    SELECT ",
    columns!(),
    " FROM notifications
    WHERE kind = $2 AND session_id = $3 AND team_member_id IS NOT DISTINCT FROM $4
    LIMIT 1"
  ))
  .bind(id)
  .bind(new.kind)
  .bind(new.session_id)
  .bind(new.team_member_id)
  .bind(new.scheduled_for)
  .bind(new.status)
  .fetch_one(db)
  .await?;
  Ok(notification)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Notification>> {
  let rows = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM notifications ORDER BY coalesce(sent_at, scheduled_for) DESC NULLS LAST, id DESC"
  ))
  .fetch_all(db)
  .await?;
  Ok(rows)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<Notification>> {
  let notification =
    sqlx::query_as(concat!("SELECT ", columns!(), " FROM notifications WHERE id = $1"))
      .bind(id)
      .fetch_optional(db)
      .await?;
  Ok(notification)
}

pub async fn for_session(
  db: impl PgExecutor<'_>,
  session_id: Uuid,
) -> anyhow::Result<Vec<Notification>> {
  let notifications = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM notifications WHERE session_id = $1 ORDER BY scheduled_for, id"
  ))
  .bind(session_id)
  .fetch_all(db)
  .await?;
  Ok(notifications)
}

pub async fn due(db: impl PgExecutor<'_>, now: Timestamp) -> anyhow::Result<Vec<Notification>> {
  let notifications = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM notifications
    WHERE status = 'pending' AND (scheduled_for IS NULL OR scheduled_for <= $1)
    ORDER BY scheduled_for NULLS FIRST, id"
  ))
  .bind(now)
  .fetch_all(db)
  .await?;
  Ok(notifications)
}

pub async fn sent_with_message(
  db: impl PgExecutor<'_>,
  kind: NotificationKind,
) -> anyhow::Result<Vec<Notification>> {
  let notifications = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM notifications
    WHERE kind = $1 AND status = 'sent' AND discord_message_id IS NOT NULL ORDER BY id"
  ))
  .bind(kind)
  .fetch_all(db)
  .await?;
  Ok(notifications)
}

pub async fn set_status(
  db: impl PgExecutor<'_>,
  id: Uuid,
  status: NotificationStatus,
) -> anyhow::Result<Option<Notification>> {
  let notification = sqlx::query_as(concat!(
    "UPDATE notifications SET status = $2 WHERE id = $1 RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(status)
  .fetch_optional(db)
  .await?;
  Ok(notification)
}

pub async fn mark_sent(
  db: impl PgExecutor<'_>,
  id: Uuid,
  at: Timestamp,
  discord_message_id: Option<&str>,
) -> anyhow::Result<Option<Notification>> {
  let notification = sqlx::query_as(concat!(
    "UPDATE notifications SET status = 'sent', sent_at = $2, discord_message_id = $3
    WHERE id = $1 AND status = 'pending' RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(at)
  .bind(discord_message_id)
  .fetch_optional(db)
  .await?;
  Ok(notification)
}

pub async fn clear_message_id(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<()> {
  sqlx::query("UPDATE notifications SET discord_message_id = NULL WHERE id = $1")
    .bind(id)
    .execute(db)
    .await?;
  Ok(())
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM notifications WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}

pub async fn delete_all(db: impl PgExecutor<'_>) -> anyhow::Result<u64> {
  Ok(sqlx::query("DELETE FROM notifications").execute(db).await?.rows_affected())
}
