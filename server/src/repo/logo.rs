use sqlx::PgExecutor;

pub struct Logo {
  pub data: Vec<u8>,
  pub content_type: String,
}

pub async fn get(db: impl PgExecutor<'_>) -> anyhow::Result<Option<Logo>> {
  let row: Option<(Vec<u8>, String)> =
    sqlx::query_as("SELECT data, content_type FROM logo").fetch_optional(db).await?;
  Ok(row.map(|(data, content_type)| Logo { data, content_type }))
}

pub async fn set(db: impl PgExecutor<'_>, data: &[u8], content_type: &str) -> anyhow::Result<()> {
  sqlx::query(
    "INSERT INTO logo (data, content_type) VALUES ($1, $2)
    ON CONFLICT (id) DO UPDATE SET data = excluded.data, content_type = excluded.content_type",
  )
  .bind(data)
  .bind(content_type)
  .execute(db)
  .await?;
  Ok(())
}

pub async fn delete(db: impl PgExecutor<'_>) -> anyhow::Result<()> {
  sqlx::query("DELETE FROM logo").execute(db).await?;
  Ok(())
}
