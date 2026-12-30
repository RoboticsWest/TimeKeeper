use std::{future::Future, time::Duration};

use tokio::{
  signal::unix::{SignalKind, signal},
  task::JoinSet,
};
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

pub trait Job: Send + Sync + 'static {
  fn name(&self) -> &'static str;
  fn every(&self) -> Duration;
  fn run(&self) -> impl Future<Output = anyhow::Result<()>> + Send;
}

#[derive(Default)]
pub struct Jobs {
  tasks: JoinSet<()>,
}

impl Jobs {
  pub fn add(&mut self, job: impl Job, cancel: CancellationToken) {
    let span = tracing::info_span!("job", name = job.name());
    self.tasks.spawn(run(job, cancel).instrument(span));
  }

  pub async fn wait(&mut self) {
    while self.tasks.join_next().await.is_some() {}
  }
}

pub fn shutdown() -> std::io::Result<CancellationToken> {
  let mut term = signal(SignalKind::terminate())?;
  let token = CancellationToken::new();
  let cancel = token.clone();
  tokio::spawn(async move {
    tokio::select! {
      _ = term.recv() => {}
      _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("shutting down");
    cancel.cancel();
  });
  Ok(token)
}

async fn run(job: impl Job, cancel: CancellationToken) {
  let mut ticks = tokio::time::interval(job.every());
  ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
  loop {
    tokio::select! {
      () = cancel.cancelled() => return,
      _ = ticks.tick() => {
        if let Err(error) = job.run().await {
          tracing::error!(error = format!("{error:#}"), "job failed");
        }
      }
    }
  }
}
