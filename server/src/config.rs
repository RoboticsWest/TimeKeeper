use std::{net::SocketAddr, path::PathBuf};

use clap::Parser;

use crate::secret::Secret;

#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Config {
  #[arg(long, env = "TIMEKEEPER_LISTEN", default_value = "127.0.0.1:8080")]
  pub listen: SocketAddr,
  /// Without it, an embedded Postgres runs under .pgdata/
  #[arg(long, env = "DATABASE_URL", hide_env_values = true, value_parser = secret)]
  pub database_url: Option<Secret<String>>,
  /// The web client's files, served at /
  #[arg(long, env = "TIMEKEEPER_WEB_DIR")]
  pub web_dir: Option<PathBuf>,
  /// Sets the reserved admin login's password at every start
  #[arg(long, env = "TIMEKEEPER_ADMIN_PASSWORD", hide_env_values = true, value_parser = secret)]
  pub admin_password: Option<Secret<String>>,
}

fn secret(value: &str) -> Result<Secret<String>, String> {
  Ok(Secret::from(value.to_owned()))
}
