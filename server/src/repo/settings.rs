use shared::model::Settings;
use sqlx::PgExecutor;

macro_rules! columns {
  () => {
    "timezone, check_in_window_secs, auto_checkout_after_secs, quick_pin_enabled,
    maintenance_mode, maintenance_message, leaderboard_show_overtime, leaderboard_member_types,
    discord_enabled, discord_guild_id, discord_announcement_channel_id,
    discord_notification_channel_id, discord_self_link_enabled, discord_name_sync_enabled,
    discord_checkout_enabled, discord_rsvp_reactions_enabled, discord_start_reminder_mins,
    discord_start_reminder_message, discord_auto_delete_start_reminder,
    discord_end_reminder_mins, discord_end_reminder_message, discord_auto_delete_end_reminder,
    discord_overtime_dm_enabled, discord_overtime_dm_mins, discord_overtime_dm_message,
    discord_auto_checkout_dm_enabled, discord_auto_checkout_dm_message,
    discord_bot_token <> '' AS discord_bot_token_set"
  };
}

pub async fn get(db: impl PgExecutor<'_>) -> anyhow::Result<Settings> {
  Ok(sqlx::query_as(concat!("SELECT ", columns!(), " FROM settings")).fetch_one(db).await?)
}

pub async fn update(db: impl PgExecutor<'_>, s: &Settings) -> anyhow::Result<Settings> {
  let updated = sqlx::query_as(concat!(
    "UPDATE settings SET
      timezone = $1, check_in_window_secs = $2, auto_checkout_after_secs = $3,
      quick_pin_enabled = $4, maintenance_mode = $5, maintenance_message = $6,
      leaderboard_show_overtime = $7, leaderboard_member_types = $8, discord_enabled = $9,
      discord_guild_id = $10, discord_announcement_channel_id = $11,
      discord_notification_channel_id = $12, discord_self_link_enabled = $13,
      discord_name_sync_enabled = $14, discord_checkout_enabled = $15,
      discord_rsvp_reactions_enabled = $16, discord_start_reminder_mins = $17,
      discord_start_reminder_message = $18, discord_auto_delete_start_reminder = $19,
      discord_end_reminder_mins = $20, discord_end_reminder_message = $21,
      discord_auto_delete_end_reminder = $22, discord_overtime_dm_enabled = $23,
      discord_overtime_dm_mins = $24, discord_overtime_dm_message = $25,
      discord_auto_checkout_dm_enabled = $26, discord_auto_checkout_dm_message = $27
    RETURNING ",
    columns!()
  ))
  .bind(&s.timezone)
  .bind(s.check_in_window_secs)
  .bind(s.auto_checkout_after_secs)
  .bind(s.quick_pin_enabled)
  .bind(s.maintenance_mode)
  .bind(&s.maintenance_message)
  .bind(s.leaderboard_show_overtime)
  .bind(&s.leaderboard_member_types)
  .bind(s.discord_enabled)
  .bind(&s.discord_guild_id)
  .bind(&s.discord_announcement_channel_id)
  .bind(&s.discord_notification_channel_id)
  .bind(s.discord_self_link_enabled)
  .bind(s.discord_name_sync_enabled)
  .bind(s.discord_checkout_enabled)
  .bind(s.discord_rsvp_reactions_enabled)
  .bind(s.discord_start_reminder_mins)
  .bind(&s.discord_start_reminder_message)
  .bind(s.discord_auto_delete_start_reminder)
  .bind(s.discord_end_reminder_mins)
  .bind(&s.discord_end_reminder_message)
  .bind(s.discord_auto_delete_end_reminder)
  .bind(s.discord_overtime_dm_enabled)
  .bind(s.discord_overtime_dm_mins)
  .bind(&s.discord_overtime_dm_message)
  .bind(s.discord_auto_checkout_dm_enabled)
  .bind(&s.discord_auto_checkout_dm_message)
  .fetch_one(db)
  .await?;
  Ok(updated)
}

pub async fn discord_bot_token(db: impl PgExecutor<'_>) -> anyhow::Result<String> {
  Ok(sqlx::query_scalar("SELECT discord_bot_token FROM settings").fetch_one(db).await?)
}

pub async fn set_discord_bot_token(db: impl PgExecutor<'_>, token: &str) -> anyhow::Result<()> {
  sqlx::query("UPDATE settings SET discord_bot_token = $1").bind(token).execute(db).await?;
  Ok(())
}
