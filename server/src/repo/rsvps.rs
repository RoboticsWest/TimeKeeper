use shared::{
  Uuid,
  model::{RsvpStatus, SessionRsvp},
};
use sqlx::PgExecutor;

pub async fn set(
  db: impl PgExecutor<'_>,
  id: Uuid,
  session_id: Uuid,
  team_member_id: Uuid,
  status: RsvpStatus,
) -> anyhow::Result<SessionRsvp> {
  let rsvp = sqlx::query_as(
    "INSERT INTO session_rsvps (id, session_id, team_member_id, status) VALUES ($1, $2, $3, $4)
    ON CONFLICT (session_id, team_member_id) DO UPDATE SET status = excluded.status
    RETURNING id, session_id, team_member_id, status",
  )
  .bind(id)
  .bind(session_id)
  .bind(team_member_id)
  .bind(status)
  .fetch_one(db)
  .await?;
  Ok(rsvp)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<SessionRsvp>> {
  let rsvp = sqlx::query_as(
    "SELECT id, session_id, team_member_id, status FROM session_rsvps WHERE id = $1",
  )
  .bind(id)
  .fetch_optional(db)
  .await?;
  Ok(rsvp)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<SessionRsvp>> {
  let rsvps = sqlx::query_as(
    "SELECT id, session_id, team_member_id, status FROM session_rsvps ORDER BY session_id, id",
  )
  .fetch_all(db)
  .await?;
  Ok(rsvps)
}

pub async fn for_session(
  db: impl PgExecutor<'_>,
  session_id: Uuid,
) -> anyhow::Result<Vec<SessionRsvp>> {
  let rsvps = sqlx::query_as(
    "SELECT id, session_id, team_member_id, status FROM session_rsvps WHERE session_id = $1
    ORDER BY id",
  )
  .bind(session_id)
  .fetch_all(db)
  .await?;
  Ok(rsvps)
}

pub async fn delete(
  db: impl PgExecutor<'_>,
  session_id: Uuid,
  team_member_id: Uuid,
) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM session_rsvps WHERE session_id = $1 AND team_member_id = $2")
    .bind(session_id)
    .bind(team_member_id)
    .execute(db)
    .await?;
  Ok(done.rows_affected() == 1)
}

pub async fn set_message(
  db: impl PgExecutor<'_>,
  discord_message_id: &str,
  session_id: Uuid,
) -> anyhow::Result<()> {
  sqlx::query(
    "INSERT INTO session_rsvp_messages (discord_message_id, session_id) VALUES ($1, $2)
    ON CONFLICT (discord_message_id) DO UPDATE SET session_id = excluded.session_id",
  )
  .bind(discord_message_id)
  .bind(session_id)
  .execute(db)
  .await?;
  Ok(())
}

pub async fn session_for_message(
  db: impl PgExecutor<'_>,
  discord_message_id: &str,
) -> anyhow::Result<Option<Uuid>> {
  let session_id = sqlx::query_scalar(
    "SELECT session_id FROM session_rsvp_messages WHERE discord_message_id = $1",
  )
  .bind(discord_message_id)
  .fetch_optional(db)
  .await?;
  Ok(session_id)
}
