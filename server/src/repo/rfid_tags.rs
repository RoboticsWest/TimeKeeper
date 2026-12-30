use shared::{Uuid, model::RfidTag};
use sqlx::PgExecutor;

pub async fn create(
  db: impl PgExecutor<'_>,
  id: Uuid,
  team_member_id: Uuid,
  tag: &str,
) -> anyhow::Result<RfidTag> {
  let tag = sqlx::query_as(
    "INSERT INTO rfid_tags (id, team_member_id, tag) VALUES ($1, $2, $3)
    RETURNING id, team_member_id, tag",
  )
  .bind(id)
  .bind(team_member_id)
  .bind(tag)
  .fetch_one(db)
  .await?;
  Ok(tag)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<RfidTag>> {
  let tag = sqlx::query_as("SELECT id, team_member_id, tag FROM rfid_tags WHERE id = $1")
    .bind(id)
    .fetch_optional(db)
    .await?;
  Ok(tag)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<RfidTag>> {
  let tags =
    sqlx::query_as("SELECT id, team_member_id, tag FROM rfid_tags ORDER BY team_member_id, tag")
      .fetch_all(db)
      .await?;
  Ok(tags)
}

pub async fn find(db: impl PgExecutor<'_>, tag: &str) -> anyhow::Result<Option<RfidTag>> {
  let tag = sqlx::query_as("SELECT id, team_member_id, tag FROM rfid_tags WHERE tag = $1")
    .bind(tag)
    .fetch_optional(db)
    .await?;
  Ok(tag)
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM rfid_tags WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}

pub async fn delete_for_member(
  db: impl PgExecutor<'_>,
  team_member_id: Uuid,
) -> anyhow::Result<u64> {
  let done = sqlx::query("DELETE FROM rfid_tags WHERE team_member_id = $1")
    .bind(team_member_id)
    .execute(db)
    .await?;
  Ok(done.rows_affected())
}
