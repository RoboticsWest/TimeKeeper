mod dev;

use clap::Parser as _;
use server::{
  changes,
  config::Config,
  db, discord, http,
  jobs::{self, Jobs},
  log,
  service::{auth, sessions::SessionFinisher},
};
use tokio::sync::broadcast;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
  let config = Config::parse();
  log::init("timekeeper")?;
  let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
  let store = db::open(config.database_url.as_ref().map(|url| url.expose().as_str())).await?;
  let pool = store.pool.clone();
  auth::ensure_admin(&pool, config.admin_password.as_ref()).await?;
  let keys = auth::Keys::load(&pool).await?;
  let (events, _) = broadcast::channel(1024);
  let cancel = jobs::shutdown()?;

  let mut jobs = Jobs::default();
  jobs.add(SessionFinisher { pool: pool.clone() }, cancel.clone());
  jobs.add(discord::notifier::Notifier { pool: pool.clone() }, cancel.clone());
  let listener = tokio::spawn(changes::listen(pool.clone(), events.clone(), cancel.clone()));
  let bot = tokio::spawn(discord::run(pool.clone(), events.clone(), cancel.clone()));

  let web_dir = match config.web_dir {
    Some(dir) => Some(dir),
    None => dev::web_client().await?,
  };
  let state = http::AppState { pool, keys, events };
  let app = http::router(state, web_dir.as_deref());
  let socket = tokio::net::TcpListener::bind(config.listen).await?;
  tracing::info!(address = %config.listen, "listening");
  axum::serve(socket, app).with_graceful_shutdown(cancel.clone().cancelled_owned()).await?;

  jobs.wait().await;
  let _ = tokio::join!(listener, bot);
  tracing::info!("stopped");
  Ok(())
}
