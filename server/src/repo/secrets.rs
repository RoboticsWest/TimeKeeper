use sqlx::PgExecutor;

pub async fn get_or_create(
  db: impl PgExecutor<'_>,
  key: &str,
  generated: &[u8],
) -> anyhow::Result<Vec<u8>> {
  let value = sqlx::query_scalar(
    "WITH new AS (
      INSERT INTO secrets (key, value) VALUES ($1, $2) ON CONFLICT (key) DO NOTHING RETURNING value
    )
    SELECT value FROM new UNION ALL SELECT value FROM secrets WHERE key = $1 LIMIT 1",
  )
  .bind(key)
  .bind(generated)
  .fetch_one(db)
  .await?;
  Ok(value)
}
