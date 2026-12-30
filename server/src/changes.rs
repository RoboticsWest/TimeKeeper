use std::time::Duration;

use sqlx::{PgPool, postgres::PgListener};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::service::topics::{Change, Event};

const CHANNEL: &str = "changes";

pub async fn listen(pool: PgPool, events: broadcast::Sender<Event>, cancel: CancellationToken) {
  let mut first = true;
  loop {
    let result = tokio::select! {
      () = cancel.cancelled() => return,
      result = forward(&pool, &events, &mut first) => result,
    };
    if let Err(error) = result {
      tracing::error!(error = format!("{error:#}"), "database change feed lost");
    }
    tokio::select! {
      () = cancel.cancelled() => return,
      () = tokio::time::sleep(Duration::from_secs(5)) => {}
    }
  }
}

async fn forward(
  pool: &PgPool,
  events: &broadcast::Sender<Event>,
  first: &mut bool,
) -> anyhow::Result<()> {
  let mut listener = PgListener::connect_with(pool).await?;
  listener.listen(CHANNEL).await?;
  if !std::mem::take(first) {
    let _ = events.send(Event::Reset);
  }
  loop {
    let notification = listener.recv().await?;
    match serde_json::from_str::<Change>(notification.payload()) {
      Ok(change) => {
        let _ = events.send(Event::Changed(change));
      }
      Err(error) => {
        tracing::warn!(error = %error, payload = notification.payload(), "unreadable change")
      }
    }
  }
}
