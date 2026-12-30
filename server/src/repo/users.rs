use shared::{Uuid, model::User};
use sqlx::{PgExecutor, PgPool};

macro_rules! select {
  () => {
    "SELECT u.id, u.username, u.created_at,
    coalesce(array_agg(ur.role_id ORDER BY ur.role_id) FILTER (WHERE ur.role_id IS NOT NULL), '{}')
      AS role_ids
  FROM users u LEFT JOIN user_roles ur ON ur.user_id = u.id"
  };
}

pub struct Login {
  pub id: Uuid,
  pub password_hash: String,
}

pub async fn create(
  db: impl PgExecutor<'_>,
  id: Uuid,
  username: &str,
  password_hash: &str,
) -> anyhow::Result<()> {
  sqlx::query("INSERT INTO users (id, username, password_hash) VALUES ($1, $2, $3)")
    .bind(id)
    .bind(username)
    .bind(password_hash)
    .execute(db)
    .await?;
  Ok(())
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<User>> {
  let user = sqlx::query_as(concat!(select!(), " WHERE u.id = $1 GROUP BY u.id"))
    .bind(id)
    .fetch_optional(db)
    .await?;
  Ok(user)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<User>> {
  let users =
    sqlx::query_as(concat!(select!(), " GROUP BY u.id ORDER BY u.username")).fetch_all(db).await?;
  Ok(users)
}

pub async fn find_login(db: impl PgExecutor<'_>, username: &str) -> anyhow::Result<Option<Login>> {
  let row: Option<(Uuid, String)> =
    sqlx::query_as("SELECT id, password_hash FROM users WHERE username = $1")
      .bind(username)
      .fetch_optional(db)
      .await?;
  Ok(row.map(|(id, password_hash)| Login { id, password_hash }))
}

pub async fn count(db: impl PgExecutor<'_>) -> anyhow::Result<i64> {
  Ok(sqlx::query_scalar("SELECT count(*) FROM users").fetch_one(db).await?)
}

pub async fn rename(db: impl PgExecutor<'_>, id: Uuid, username: &str) -> anyhow::Result<bool> {
  let done = sqlx::query("UPDATE users SET username = $2 WHERE id = $1")
    .bind(id)
    .bind(username)
    .execute(db)
    .await?;
  Ok(done.rows_affected() == 1)
}

pub async fn set_password_hash(
  db: impl PgExecutor<'_>,
  id: Uuid,
  password_hash: &str,
) -> anyhow::Result<bool> {
  let done = sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
    .bind(id)
    .bind(password_hash)
    .execute(db)
    .await?;
  Ok(done.rows_affected() == 1)
}

pub async fn set_roles(pool: &PgPool, id: Uuid, role_ids: &[i16]) -> anyhow::Result<()> {
  let mut tx = pool.begin().await?;
  sqlx::query("DELETE FROM user_roles WHERE user_id = $1 AND NOT role_id = ANY($2)")
    .bind(id)
    .bind(role_ids)
    .execute(&mut *tx)
    .await?;
  sqlx::query(
    "INSERT INTO user_roles (user_id, role_id) SELECT $1, unnest($2::smallint[])
    ON CONFLICT DO NOTHING",
  )
  .bind(id)
  .bind(role_ids)
  .execute(&mut *tx)
  .await?;
  tx.commit().await?;
  Ok(())
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM users WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}
