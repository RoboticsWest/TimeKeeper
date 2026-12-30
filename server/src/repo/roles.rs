use shared::{
  Uuid,
  model::{Permission, Role},
};
use sqlx::PgExecutor;

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<Role>> {
  let roles = sqlx::query_as("SELECT id, name, description, is_super FROM roles ORDER BY name")
    .fetch_all(db)
    .await?;
  Ok(roles)
}

pub async fn find(db: impl PgExecutor<'_>, name: &str) -> anyhow::Result<Option<Role>> {
  let role = sqlx::query_as("SELECT id, name, description, is_super FROM roles WHERE name = $1")
    .bind(name)
    .fetch_optional(db)
    .await?;
  Ok(role)
}

pub async fn permissions(db: impl PgExecutor<'_>, role_id: i16) -> anyhow::Result<Vec<Permission>> {
  let permissions = sqlx::query_as(
    "SELECT resource, level FROM role_permissions WHERE role_id = $1 ORDER BY resource",
  )
  .bind(role_id)
  .fetch_all(db)
  .await?;
  Ok(permissions)
}

pub async fn for_user(db: impl PgExecutor<'_>, user_id: Uuid) -> anyhow::Result<Vec<Permission>> {
  let permissions = sqlx::query_as(
    "SELECT resource, level FROM user_permissions WHERE user_id = $1 ORDER BY resource",
  )
  .bind(user_id)
  .fetch_all(db)
  .await?;
  Ok(permissions)
}
