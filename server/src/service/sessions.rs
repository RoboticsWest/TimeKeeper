use std::time::Duration;

use shared::{
  Timestamp, Uuid,
  api::{ReminderPreview, SessionInput},
  model::{
    Attendance, Checkout, CheckoutKind, CheckoutSource, NotificationKind, NotificationStatus,
    Session,
  },
};
use sqlx::PgPool;

use super::{Result, found, invalid, reminders, reminders::Late};
use crate::jobs::Job;
use crate::{
  repo::{attendance, notifications, sessions, settings},
  time,
};

fn fields(input: &SessionInput) -> Result<sessions::Fields> {
  if input.end_time <= input.start_time {
    return Err(invalid("A session has to end after it starts"));
  }
  Ok(sessions::Fields {
    start_time: input.start_time,
    end_time: input.end_time,
    location_id: input.location_id,
    finished: input.finished,
  })
}

pub async fn create(pool: &PgPool, input: SessionInput, now: Timestamp) -> Result<Session> {
  let session = sessions::create(pool, Uuid::now_v7(), fields(&input)?).await?;
  let late = if input.send_late_reminders { Late::SendNow } else { Late::Skip };
  let settings = settings::get(pool).await?;
  if let Err(error) = reminders::ensure(pool, &session, &settings, now, late).await {
    tracing::error!(error = format!("{error:#}"), session = %session.id, "reminders not scheduled");
  }
  Ok(session)
}

pub async fn update(
  pool: &PgPool,
  id: Uuid,
  input: SessionInput,
  now: Timestamp,
) -> Result<Session> {
  let previous = found(sessions::get(pool, id).await?, "Session")?;
  let session = found(sessions::update(pool, id, fields(&input)?).await?, "Session")?;
  if previous.start_time != session.start_time || previous.end_time != session.end_time {
    for notification in notifications::for_session(pool, id).await? {
      let session_wide = matches!(
        notification.kind,
        NotificationKind::SessionStartReminder | NotificationKind::SessionEndReminder
      );
      if session_wide && notification.status == NotificationStatus::Pending {
        notifications::delete(pool, notification.id).await?;
      }
    }
    let settings = settings::get(pool).await?;
    if let Err(error) = reminders::ensure(pool, &session, &settings, now, Late::Skip).await {
      tracing::error!(error = format!("{error:#}"), session = %id, "reminders not rescheduled");
    }
  }
  Ok(session)
}

pub async fn preview(
  pool: &PgPool,
  input: &SessionInput,
  now: Timestamp,
) -> Result<ReminderPreview> {
  let settings = settings::get(pool).await?;
  let candidate = Session {
    id: Uuid::nil(),
    start_time: input.start_time,
    end_time: input.end_time,
    location_id: input.location_id,
    finished: false,
    actual_start_time: None,
    actual_end_time: None,
  };
  let late_reminders = reminders::plan(&candidate, &settings, now, Late::SendNow)
    .into_iter()
    .filter(|p| p.late)
    .map(|p| p.kind)
    .collect();
  let tz = time::zone(&settings.timezone);
  Ok(ReminderPreview {
    late_reminders,
    relative_day: time::relative_day(input.start_time, &tz, now),
  })
}

pub struct PastEnd {
  pub session: Session,
  pub open: Vec<Attendance>,
  pub next_start: Option<Timestamp>,
}

pub async fn past_end(pool: &PgPool, now: Timestamp) -> anyhow::Result<Vec<PastEnd>> {
  let unfinished = sessions::unfinished(pool).await?;
  let mut past = Vec::new();
  for (i, session) in unfinished.iter().enumerate() {
    if now <= session.end_time {
      continue;
    }
    let open =
      attendance::for_session(pool, session.id).await?.into_iter().filter(Attendance::is_open);
    let next_start = unfinished[i + 1..]
      .iter()
      .find(|next| next.location_id == session.location_id)
      .map(|next| next.start_time);
    past.push(PastEnd { session: session.clone(), open: open.collect(), next_start });
  }
  Ok(past)
}

pub async fn finish_past(pool: &PgPool, now: Timestamp) -> anyhow::Result<()> {
  let grace = settings::get(pool).await?.auto_checkout_after_secs;
  let grace = Duration::from_secs(u64::try_from(grace.max(0)).unwrap_or(0));
  for PastEnd { session, open, next_start } in past_end(pool, now).await? {
    let grace_over = now >= session.end_time + grace;
    let next_started = next_start.is_some_and(|start| now >= start);
    if !open.is_empty() && !grace_over && !next_started {
      continue;
    }
    for row in &open {
      let checkout = Checkout {
        at: session.end_time,
        kind: CheckoutKind::Auto,
        source: CheckoutSource::Auto,
        late: false,
      };
      if attendance::check_out(pool, row.id, checkout).await?.is_none() {
        continue;
      }
      let dm = notifications::New {
        kind: NotificationKind::AutoCheckout,
        session_id: session.id,
        team_member_id: Some(row.team_member_id),
        scheduled_for: None,
        status: NotificationStatus::Pending,
      };
      if let Err(error) = notifications::schedule(pool, Uuid::now_v7(), dm).await {
        tracing::error!(error = format!("{error:#}"), member = %row.team_member_id, "auto checkout DM not queued");
      }
    }
    sessions::set_finished(pool, session.id, true).await?;
    sessions::refresh_actual_times(pool, session.id).await?;
    if !open.is_empty() {
      tracing::info!(session = %session.id, checked_out = open.len(), next_started, "session force-finished");
    }
  }
  Ok(())
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
  if !sessions::delete(pool, id).await? {
    return Err(super::Error::NotFound("Session"));
  }
  Ok(())
}

pub struct SessionFinisher {
  pub pool: PgPool,
}

impl Job for SessionFinisher {
  fn name(&self) -> &'static str {
    "finish sessions"
  }

  fn every(&self) -> Duration {
    Duration::from_secs(60)
  }

  async fn run(&self) -> anyhow::Result<()> {
    finish_past(&self.pool, Timestamp::now()).await
  }
}
