use shared::{Uuid, model::Location};
use sqlx::PgExecutor;

pub async fn create(db: impl PgExecutor<'_>, id: Uuid, name: &str) -> anyhow::Result<Location> {
  let location =
    sqlx::query_as("INSERT INTO locations (id, name) VALUES ($1, $2) RETURNING id, name")
      .bind(id)
      .bind(name)
      .fetch_one(db)
      .await?;
  Ok(location)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<Location>> {
  let location = sqlx::query_as("SELECT id, name FROM locations WHERE id = $1")
    .bind(id)
    .fetch_optional(db)
    .await?;
  Ok(location)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Location>> {
  let locations =
    sqlx::query_as("SELECT id, name FROM locations ORDER BY name, id").fetch_all(db).await?;
  Ok(locations)
}

pub async fn find_by_name(db: impl PgExecutor<'_>, name: &str) -> anyhow::Result<Option<Location>> {
  let location = sqlx::query_as(
    "SELECT id, name FROM locations WHERE lower(name) = lower($1) ORDER BY id LIMIT 1",
  )
  .bind(name.trim())
  .fetch_optional(db)
  .await?;
  Ok(location)
}

pub async fn rename(
  db: impl PgExecutor<'_>,
  id: Uuid,
  name: &str,
) -> anyhow::Result<Option<Location>> {
  let location = sqlx::query_as("UPDATE locations SET name = $2 WHERE id = $1 RETURNING id, name")
    .bind(id)
    .bind(name)
    .fetch_optional(db)
    .await?;
  Ok(location)
}

pub async fn is_used(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  Ok(
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sessions WHERE location_id = $1)")
      .bind(id)
      .fetch_one(db)
      .await?,
  )
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM locations WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}

pub async fn delete_unused(db: impl PgExecutor<'_>) -> anyhow::Result<u64> {
  let done = sqlx::query(
    "DELETE FROM locations l WHERE NOT EXISTS (SELECT 1 FROM sessions s WHERE s.location_id = l.id)",
  )
  .execute(db)
  .await?;
  Ok(done.rows_affected())
}
