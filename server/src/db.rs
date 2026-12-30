use std::time::Duration;

use postgresql_embedded::{PostgreSQL, Settings};
use sqlx::{PgPool, postgres::PgPoolOptions};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

const EMBEDDED_NAME: &str = "timekeeper";
const EMBEDDED_PORT: u16 = 5434;

pub struct Store {
  pub pool: PgPool,
  _embedded: Option<PostgreSQL>,
}

pub async fn open(database_url: Option<&str>) -> anyhow::Result<Store> {
  if let Some(url) = database_url {
    return Ok(Store { pool: connect(url).await?, _embedded: None });
  }
  let running =
    format!("postgresql://postgres:{EMBEDDED_NAME}@localhost:{EMBEDDED_PORT}/{EMBEDDED_NAME}");
  if let Ok(pool) = connect(&running).await {
    ensure_ours(&pool).await?;
    return Ok(Store { pool, _embedded: None });
  }
  let (pg, url) = start_embedded().await?;
  let pool = connect(&url).await?;
  tracing::info!(port = EMBEDDED_PORT, "embedded database ready under .pgdata/");
  Ok(Store { pool, _embedded: Some(pg) })
}

async fn ensure_ours(pool: &PgPool) -> anyhow::Result<()> {
  let theirs: String = sqlx::query_scalar("SHOW data_directory").fetch_one(pool).await?;
  let ours = std::env::current_dir()?.join(".pgdata").join("data");
  let same = match (std::fs::canonicalize(&ours), std::fs::canonicalize(&theirs)) {
    (Ok(a), Ok(b)) => a == b,
    _ => false,
  };
  anyhow::ensure!(
    same,
    "port {EMBEDDED_PORT} is used by another embedded Postgres ({theirs}). Stop that TimeKeeper, or set DATABASE_URL"
  );
  Ok(())
}

async fn start_embedded() -> anyhow::Result<(PostgreSQL, String)> {
  let root = std::env::current_dir()?.join(".pgdata");
  std::fs::create_dir_all(&root)?;
  let mut settings = Settings::new();
  settings.data_dir = root.join("data");
  settings.password_file = root.join(".pgpass");
  settings.password = EMBEDDED_NAME.into();
  settings.port = EMBEDDED_PORT;
  settings.temporary = false;
  settings.timeout = Some(Duration::from_secs(60));
  let mut pg = PostgreSQL::new(settings);
  pg.setup().await?;
  pg.start().await?;
  if !pg.database_exists(EMBEDDED_NAME).await? {
    pg.create_database(EMBEDDED_NAME).await?;
  }
  let url = pg.settings().url(EMBEDDED_NAME);
  Ok((pg, url))
}

pub async fn connect(url: &str) -> anyhow::Result<PgPool> {
  let pool = PgPoolOptions::new()
    .max_connections(10)
    .acquire_timeout(Duration::from_secs(5))
    .connect(url)
    .await?;
  MIGRATOR.run(&pool).await?;
  Ok(pool)
}

pub async fn ping(pool: &PgPool) -> anyhow::Result<()> {
  sqlx::query("SELECT 1").execute(pool).await?;
  Ok(())
}

/// Logins, roles and the signing key stay
pub async fn purge(pool: &PgPool) -> anyhow::Result<()> {
  sqlx::raw_sql(
    "TRUNCATE notifications, session_rsvp_messages, session_rsvps, attendance, rfid_tags,
      sessions, locations, team_members, logo;
    DELETE FROM settings;
    INSERT INTO settings DEFAULT VALUES;",
  )
  .execute(pool)
  .await?;
  Ok(())
}
