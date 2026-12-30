use std::env;

use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

const QUIET: &str = "rustls=warn,hyper_util=warn,h2=warn,tungstenite=warn,twilight_gateway=warn,\
  twilight_http=warn,sqlx=warn";

pub fn init(name: &str) -> anyhow::Result<()> {
  let level = env::var("LOG_LEVEL").unwrap_or_else(|_| "info".into());
  let logs = tracing_subscriber::registry().with(EnvFilter::try_new(format!("{level},{QUIET}"))?);
  if env::var_os("JOURNAL_STREAM").is_some() {
    logs.with(tracing_journald::layer()?.with_syslog_identifier(name.into())).try_init()?;
  } else {
    logs.with(fmt::layer()).try_init()?;
  }
  Ok(())
}
