use std::time::Duration;

use shared::{
  Timestamp, Uuid,
  model::{NotificationKind, NotificationStatus, Session, Settings},
};
use sqlx::PgPool;

use crate::repo::notifications;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Late {
  SendNow,
  Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Planned {
  pub kind: NotificationKind,
  pub scheduled_for: Timestamp,
  pub status: NotificationStatus,
  pub late: bool,
}

fn minutes(mins: i64) -> Duration {
  Duration::from_secs(u64::try_from(mins.max(0)).unwrap_or(0) * 60)
}

pub fn plan(session: &Session, settings: &Settings, now: Timestamp, late: Late) -> Vec<Planned> {
  let late_status = match late {
    Late::SendNow => NotificationStatus::Pending,
    Late::Skip => NotificationStatus::Skipped,
  };
  let mut planned = Vec::new();
  let mut add = |kind, at: Timestamp, lead: i64, not_before: Option<Timestamp>| {
    if lead <= 0 || at <= now {
      return;
    }
    let due = at - minutes(lead);
    let is_late = due <= now;
    let scheduled_for = if is_late { now } else { due };
    planned.push(Planned {
      kind,
      scheduled_for: not_before.map_or(scheduled_for, |start| scheduled_for.max(start)),
      status: if is_late { late_status } else { NotificationStatus::Pending },
      late: is_late,
    });
  };
  add(
    NotificationKind::SessionStartReminder,
    session.start_time,
    settings.discord_start_reminder_mins,
    None,
  );
  add(
    NotificationKind::SessionEndReminder,
    session.end_time,
    settings.discord_end_reminder_mins,
    Some(session.start_time),
  );
  planned
}

pub async fn ensure(
  pool: &PgPool,
  session: &Session,
  settings: &Settings,
  now: Timestamp,
  late: Late,
) -> anyhow::Result<()> {
  for reminder in plan(session, settings, now, late) {
    let new = notifications::New {
      kind: reminder.kind,
      session_id: session.id,
      team_member_id: None,
      scheduled_for: Some(reminder.scheduled_for),
      status: reminder.status,
    };
    notifications::schedule(pool, Uuid::now_v7(), new).await?;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn at(text: &str) -> Timestamp {
    text.parse().expect("timestamp")
  }

  fn session(start: &str, end: &str) -> Session {
    Session {
      id: Uuid::now_v7(),
      start_time: at(start),
      end_time: at(end),
      location_id: Uuid::now_v7(),
      finished: false,
      actual_start_time: None,
      actual_end_time: None,
    }
  }

  fn settings(start_mins: i64, end_mins: i64) -> Settings {
    Settings {
      timezone: String::new(),
      check_in_window_secs: 0,
      auto_checkout_after_secs: 0,
      quick_pin_enabled: false,
      maintenance_mode: false,
      maintenance_message: String::new(),
      leaderboard_show_overtime: true,
      leaderboard_member_types: Vec::new(),
      discord_enabled: true,
      discord_bot_token_set: false,
      discord_guild_id: String::new(),
      discord_announcement_channel_id: String::new(),
      discord_notification_channel_id: String::new(),
      discord_self_link_enabled: false,
      discord_name_sync_enabled: false,
      discord_checkout_enabled: false,
      discord_rsvp_reactions_enabled: false,
      discord_start_reminder_mins: start_mins,
      discord_start_reminder_message: String::new(),
      discord_auto_delete_start_reminder: false,
      discord_end_reminder_mins: end_mins,
      discord_end_reminder_message: String::new(),
      discord_auto_delete_end_reminder: false,
      discord_overtime_dm_enabled: false,
      discord_overtime_dm_mins: 0,
      discord_overtime_dm_message: String::new(),
      discord_auto_checkout_dm_enabled: false,
      discord_auto_checkout_dm_message: String::new(),
    }
  }

  #[test]
  fn reminders_go_out_at_their_lead_times() {
    let s = session("2026-09-25T10:00:00Z", "2026-09-25T14:00:00Z");
    let planned = plan(&s, &settings(24 * 60, 15), at("2026-09-19T00:00:00Z"), Late::SendNow);
    assert_eq!(planned.len(), 2);
    assert_eq!(planned[0].kind, NotificationKind::SessionStartReminder);
    assert_eq!(planned[0].scheduled_for, at("2026-09-24T10:00:00Z"));
    assert!(!planned[0].late);
    assert_eq!(planned[1].scheduled_for, at("2026-09-25T13:45:00Z"));
  }

  #[test]
  fn a_late_reminder_is_sent_now_or_skipped() {
    let now = at("2026-09-19T08:00:00Z");
    let s = session("2026-09-19T10:00:00Z", "2026-09-19T14:00:00Z");
    let send = plan(&s, &settings(24 * 60, 15), now, Late::SendNow);
    assert!(send[0].late);
    assert_eq!((send[0].scheduled_for, send[0].status), (now, NotificationStatus::Pending));
    let skip = plan(&s, &settings(24 * 60, 15), now, Late::Skip);
    assert_eq!(skip[0].status, NotificationStatus::Skipped);
  }

  #[test]
  fn nothing_is_planned_for_what_has_passed_or_is_turned_off() {
    let s = session("2026-09-19T10:00:00Z", "2026-09-19T14:00:00Z");
    assert!(plan(&s, &settings(0, 0), at("2026-09-01T00:00:00Z"), Late::SendNow).is_empty());
    assert!(plan(&s, &settings(60, 15), at("2026-09-20T00:00:00Z"), Late::SendNow).is_empty());
    let started = plan(&s, &settings(60, 15), at("2026-09-19T11:00:00Z"), Late::SendNow);
    assert_eq!(
      started.iter().map(|p| p.kind).collect::<Vec<_>>(),
      [NotificationKind::SessionEndReminder]
    );
  }

  #[test]
  fn an_end_reminder_never_comes_before_the_start() {
    let s = session("2026-09-19T10:00:00Z", "2026-09-19T14:00:00Z");
    let planned = plan(&s, &settings(0, 8 * 60), at("2026-09-19T00:00:00Z"), Late::SendNow);
    assert_eq!(planned[0].scheduled_for, s.start_time);
  }
}
