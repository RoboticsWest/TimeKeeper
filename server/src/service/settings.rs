use shared::model::Settings;
use sqlx::PgPool;

use super::{Result, invalid};
use crate::{db, repo::settings, time};

pub async fn update(pool: &PgPool, mut new: Settings) -> Result<Settings> {
  new.timezone = new.timezone.trim().to_owned();
  new.maintenance_message = new.maintenance_message.trim().to_owned();
  if !time::is_valid_zone(&new.timezone) {
    return Err(invalid("Unknown timezone. Use a name like Australia/Perth or an offset like +8"));
  }
  let numbers = [
    new.check_in_window_secs,
    new.auto_checkout_after_secs,
    new.discord_start_reminder_mins,
    new.discord_end_reminder_mins,
    new.discord_overtime_dm_mins,
  ];
  if numbers.iter().any(|n| *n < 0) {
    return Err(invalid("Times can't be negative"));
  }
  for id in [
    &new.discord_guild_id,
    &new.discord_announcement_channel_id,
    &new.discord_notification_channel_id,
  ] {
    if !id.trim().is_empty() && id.trim().parse::<u64>().is_err() {
      return Err(invalid("Discord IDs are numbers"));
    }
  }
  let messages = [
    &new.discord_start_reminder_message,
    &new.discord_end_reminder_message,
    &new.discord_overtime_dm_message,
    &new.discord_auto_checkout_dm_message,
  ];
  if messages.iter().any(|m| m.trim().is_empty()) {
    return Err(invalid("Discord messages can't be empty"));
  }
  Ok(settings::update(pool, &new).await?)
}

pub async fn set_discord_token(pool: &PgPool, token: &str) -> Result<()> {
  settings::set_discord_bot_token(pool, token.trim()).await?;
  Ok(())
}

pub async fn purge(pool: &PgPool) -> Result<()> {
  db::purge(pool).await?;
  tracing::warn!("database purged");
  Ok(())
}
