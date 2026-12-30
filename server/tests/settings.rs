mod common;

use common::*;
use server::repo::{attendance, logo, notifications, settings, users};
use shared::model::{MemberType, NotificationKind, NotificationStatus};

#[tokio::test]
async fn settings_start_at_the_defaults_and_save_every_field() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let defaults = settings::get(&pool).await?;
  assert_eq!(defaults.check_in_window_secs, 4 * 60 * 60);
  assert_eq!(defaults.leaderboard_member_types, [MemberType::Student, MemberType::Mentor]);
  assert!(!defaults.discord_bot_token_set);
  assert!(defaults.discord_overtime_dm_message.contains("{username}"));

  let mut changed = defaults.clone();
  changed.timezone = "Australia/Perth".into();
  changed.check_in_window_secs = 60;
  changed.leaderboard_member_types = vec![MemberType::Mentor];
  changed.maintenance_mode = true;
  changed.discord_auto_checkout_dm_message = "bye".into();
  changed.discord_bot_token_set = true;
  let saved = settings::update(&pool, &changed).await?;
  changed.discord_bot_token_set = false;
  assert_eq!(saved, changed, "the token flag can't be set this way");
  assert_eq!(settings::get(&pool).await?, changed);

  settings::set_discord_bot_token(&pool, "secret").await?;
  assert!(settings::get(&pool).await?.discord_bot_token_set);
  assert_eq!(settings::discord_bot_token(&pool).await?, "secret");
  Ok(())
}

#[tokio::test]
async fn notifications_are_scheduled_once() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;
  let reminder = notifications::New {
    kind: NotificationKind::SessionStartReminder,
    session_id: s.id,
    team_member_id: None,
    scheduled_for: Some(at("2026-12-17T01:00:00Z")),
    status: NotificationStatus::Pending,
  };
  let first = notifications::schedule(&pool, id(), reminder).await?;
  let second = notifications::schedule(&pool, id(), reminder).await?;
  assert_eq!(first.id, second.id);

  let dm = notifications::New {
    kind: NotificationKind::Overtime,
    team_member_id: Some(ada.id),
    scheduled_for: None,
    ..reminder
  };
  let dm = notifications::schedule(&pool, id(), dm).await?;
  assert_ne!(dm.id, first.id);
  assert_eq!(notifications::for_session(&pool, s.id).await?.len(), 2);

  let due = notifications::due(&pool, at("2026-12-16T00:00:00Z")).await?;
  assert_eq!(due.iter().map(|n| n.id).collect::<Vec<_>>(), [dm.id], "no time means now");
  assert_eq!(notifications::due(&pool, at("2026-12-17T01:00:00Z")).await?.len(), 2);

  let sent =
    notifications::mark_sent(&pool, first.id, at("2026-12-17T01:00:01Z"), Some("99")).await?;
  assert_eq!(sent.expect("was pending").status, NotificationStatus::Sent);
  assert!(
    notifications::mark_sent(&pool, first.id, at("2026-12-17T01:00:02Z"), None).await?.is_none()
  );
  let with_message =
    notifications::sent_with_message(&pool, NotificationKind::SessionStartReminder).await?;
  assert_eq!(with_message.len(), 1);
  notifications::clear_message_id(&pool, first.id).await?;
  let with_message =
    notifications::sent_with_message(&pool, NotificationKind::SessionStartReminder).await?;
  assert!(with_message.is_empty());

  let cancelled = notifications::set_status(&pool, dm.id, NotificationStatus::Cancelled).await?;
  assert_eq!(cancelled.expect("exists").status, NotificationStatus::Cancelled);
  let retried = notifications::set_status(&pool, dm.id, NotificationStatus::Pending).await?;
  assert!(retried.expect("exists").is_due(at("2026-12-18T00:00:00Z")));
  Ok(())
}

#[tokio::test]
async fn logo_is_replaced_and_removed() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  assert!(logo::get(&pool).await?.is_none());
  logo::set(&pool, b"png", "image/png").await?;
  logo::set(&pool, b"svg", "image/svg+xml").await?;
  let current = logo::get(&pool).await?.expect("set");
  assert_eq!(
    (current.data.as_slice(), current.content_type.as_str()),
    (&b"svg"[..], "image/svg+xml")
  );
  logo::delete(&pool).await?;
  assert!(logo::get(&pool).await?.is_none());
  Ok(())
}

#[tokio::test]
async fn purge_clears_data_but_keeps_logins() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  users::create(&pool, id(), "admin", "hash").await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;
  attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:05:00Z")).await?;
  let mut changed = settings::get(&pool).await?;
  changed.timezone = "Australia/Perth".into();
  settings::update(&pool, &changed).await?;
  logo::set(&pool, b"png", "image/png").await?;

  server::db::purge(&pool).await?;
  assert_eq!(users::count(&pool).await?, 1);
  assert!(server::repo::team_members::list(&pool).await?.is_empty());
  assert!(server::repo::sessions::list(&pool).await?.is_empty());
  assert!(server::repo::locations::list(&pool).await?.is_empty());
  assert!(logo::get(&pool).await?.is_none());
  assert_eq!(settings::get(&pool).await?.timezone, "");
  Ok(())
}
