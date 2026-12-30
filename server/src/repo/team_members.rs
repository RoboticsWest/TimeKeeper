use shared::{
  Uuid,
  model::{MemberType, TeamMember},
};
use sqlx::PgExecutor;

macro_rules! columns {
  () => {
    "id, first_name, last_name, member_type, display_name, mobile_number,
  discord_id, quick_pin, joined_at, overtime_warnings"
  };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields<'a> {
  pub first_name: &'a str,
  pub last_name: &'a str,
  pub member_type: MemberType,
  pub display_name: Option<&'a str>,
  pub mobile_number: Option<&'a str>,
  pub discord_id: Option<&'a str>,
  pub quick_pin: Option<&'a str>,
}

pub async fn create(
  db: impl PgExecutor<'_>,
  id: Uuid,
  fields: &Fields<'_>,
) -> anyhow::Result<TeamMember> {
  let member = sqlx::query_as(concat!(
    "INSERT INTO team_members
      (id, first_name, last_name, member_type, display_name, mobile_number, discord_id, quick_pin)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
    RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(fields.first_name)
  .bind(fields.last_name)
  .bind(fields.member_type)
  .bind(fields.display_name)
  .bind(fields.mobile_number)
  .bind(fields.discord_id)
  .bind(fields.quick_pin)
  .fetch_one(db)
  .await?;
  Ok(member)
}

pub async fn update(
  db: impl PgExecutor<'_>,
  id: Uuid,
  fields: &Fields<'_>,
) -> anyhow::Result<Option<TeamMember>> {
  let member = sqlx::query_as(concat!(
    "UPDATE team_members SET first_name = $2, last_name = $3, member_type = $4,
      display_name = $5, mobile_number = $6, discord_id = $7, quick_pin = $8
    WHERE id = $1
    RETURNING ",
    columns!()
  ))
  .bind(id)
  .bind(fields.first_name)
  .bind(fields.last_name)
  .bind(fields.member_type)
  .bind(fields.display_name)
  .bind(fields.mobile_number)
  .bind(fields.discord_id)
  .bind(fields.quick_pin)
  .fetch_optional(db)
  .await?;
  Ok(member)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<Option<TeamMember>> {
  let member = sqlx::query_as(concat!("SELECT ", columns!(), " FROM team_members WHERE id = $1"))
    .bind(id)
    .fetch_optional(db)
    .await?;
  Ok(member)
}

pub async fn list(db: impl PgExecutor<'_>) -> anyhow::Result<Vec<TeamMember>> {
  let members = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM team_members ORDER BY last_name, first_name, id"
  ))
  .fetch_all(db)
  .await?;
  Ok(members)
}

pub async fn find_by_quick_pin(
  db: impl PgExecutor<'_>,
  quick_pin: &str,
) -> anyhow::Result<Option<TeamMember>> {
  let member =
    sqlx::query_as(concat!("SELECT ", columns!(), " FROM team_members WHERE quick_pin = $1"))
      .bind(quick_pin)
      .fetch_optional(db)
      .await?;
  Ok(member)
}

pub async fn find_by_discord_id(
  db: impl PgExecutor<'_>,
  discord_id: &str,
) -> anyhow::Result<Option<TeamMember>> {
  let member =
    sqlx::query_as(concat!("SELECT ", columns!(), " FROM team_members WHERE discord_id = $1"))
      .bind(discord_id)
      .fetch_optional(db)
      .await?;
  Ok(member)
}

pub async fn find_by_name(
  db: impl PgExecutor<'_>,
  first_name: &str,
  last_name: &str,
) -> anyhow::Result<Vec<TeamMember>> {
  let members = sqlx::query_as(concat!(
    "SELECT ",
    columns!(),
    " FROM team_members
    WHERE lower(first_name) = lower($1) AND lower(last_name) = lower($2)"
  ))
  .bind(first_name)
  .bind(last_name)
  .fetch_all(db)
  .await?;
  Ok(members)
}

/// Unlinks the Discord account from anyone else first
pub async fn set_discord_id(
  pool: &sqlx::PgPool,
  id: Uuid,
  discord_id: Option<&str>,
) -> anyhow::Result<bool> {
  let mut tx = pool.begin().await?;
  if let Some(discord_id) = discord_id {
    sqlx::query("UPDATE team_members SET discord_id = NULL WHERE discord_id = $1 AND id <> $2")
      .bind(discord_id)
      .bind(id)
      .execute(&mut *tx)
      .await?;
  }
  let done = sqlx::query("UPDATE team_members SET discord_id = $2 WHERE id = $1")
    .bind(id)
    .bind(discord_id)
    .execute(&mut *tx)
    .await?;
  tx.commit().await?;
  Ok(done.rows_affected() == 1)
}

pub async fn add_overtime_warning(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<()> {
  sqlx::query("UPDATE team_members SET overtime_warnings = overtime_warnings + 1 WHERE id = $1")
    .bind(id)
    .execute(db)
    .await?;
  Ok(())
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> anyhow::Result<bool> {
  let done = sqlx::query("DELETE FROM team_members WHERE id = $1").bind(id).execute(db).await?;
  Ok(done.rows_affected() == 1)
}

pub async fn delete_by_types(db: impl PgExecutor<'_>, types: &[MemberType]) -> anyhow::Result<u64> {
  let done = sqlx::query("DELETE FROM team_members WHERE member_type = ANY($1)")
    .bind(types)
    .execute(db)
    .await?;
  Ok(done.rows_affected())
}
