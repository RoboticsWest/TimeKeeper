use std::{collections::HashMap, time::Duration};

use jiff::tz::TimeZone;
use shared::{
  Timestamp, Uuid,
  model::{
    Location, Notification, NotificationKind, NotificationStatus, Session, Settings, TeamMember,
  },
};
use sqlx::PgPool;
use twilight_http::{Client, request::channel::reaction::RequestReactionType};
use twilight_model::id::{Id, marker::ChannelMarker};

use super::{admin, embeds};
use crate::{
  jobs::Job,
  repo::{locations, notifications, rsvps, sessions, settings, team_members},
  service::{reminders, sessions as session_service},
  time,
};

pub struct Notifier {
  pub pool: PgPool,
}

struct Context<'a> {
  client: &'a Client,
  settings: &'a Settings,
  tz: TimeZone,
  now: Timestamp,
  announcements: Id<ChannelMarker>,
  dms: Id<ChannelMarker>,
  sessions: HashMap<Uuid, Session>,
  locations: HashMap<Uuid, Location>,
  members: HashMap<Uuid, TeamMember>,
}

pub fn fill(
  template: &str,
  session: &Session,
  location: &str,
  tz: &TimeZone,
  now: Timestamp,
  mins: Option<i64>,
) -> String {
  let (start, end) = (session.start_time, session.end_time);
  let mut message = template
    .replace("{location}", location)
    .replace("{date}", &time::date(start, tz))
    .replace("{start_date}", &time::date(start, tz))
    .replace("{end_date}", &time::date(end, tz))
    .replace("{start_time}", &time::time(start, tz))
    .replace("{end_time}", &time::time(end, tz))
    .replace("{start_date_time}", &format!("<t:{}:F>", start.as_secs()))
    .replace("{end_date_time}", &format!("<t:{}:F>", end.as_secs()))
    .replace("{relative_day}", &time::relative_day(start, tz, now))
    .replace("{weekday}", &time::weekday(start, tz))
    .replace("{end_weekday}", &time::weekday(end, tz));
  if let Some(mins) = mins {
    message = message.replace("{mins}", &mins.to_string());
  }
  message
}

fn minutes_until(at: Timestamp, now: Timestamp) -> i64 {
  (at.as_secs() - now.as_secs()).max(0) / 60
}

impl Context<'_> {
  fn location(&self, session: &Session) -> &str {
    self.locations.get(&session.location_id).map_or("Unknown", |l| l.name.as_str())
  }

  async fn dispatch(
    &self,
    pool: &PgPool,
    notification: &Notification,
  ) -> anyhow::Result<Option<String>> {
    let Some(session) = self.sessions.get(&notification.session_id) else {
      anyhow::bail!("session {} no longer exists", notification.session_id);
    };
    let location = self.location(session);
    let (start, end) = (session.start_time.as_secs(), session.end_time.as_secs());
    let s = self.settings;
    match notification.kind {
      NotificationKind::SessionStartReminder | NotificationKind::SessionEndReminder => {
        let starting = notification.kind == NotificationKind::SessionStartReminder;
        let (template, at, title, colour) = if starting {
          (
            &s.discord_start_reminder_message,
            session.start_time,
            "Session starting soon",
            embeds::INFO,
          )
        } else {
          (
            &s.discord_end_reminder_message,
            session.end_time,
            "Session ending soon",
            embeds::WARNING,
          )
        };
        let text =
          fill(template, session, location, &self.tz, self.now, Some(minutes_until(at, self.now)));
        let facts = [embeds::session_facts(title, colour, location, start, end).build()];
        let sent =
          self.client.create_message(self.announcements).content(&text).embeds(&facts).await?;
        let message = sent.model().await?;
        if starting && s.discord_rsvp_reactions_enabled {
          for emoji in ["\u{1F44D}", "\u{1F44E}"] {
            let reaction = RequestReactionType::Unicode { name: emoji };
            if let Err(error) =
              self.client.create_reaction(self.announcements, message.id, &reaction).await
            {
              tracing::warn!(error = %error, "reaction not added");
            }
          }
          rsvps::set_message(pool, &message.id.to_string(), session.id).await?;
        }
        Ok(Some(message.id.to_string()))
      }
      NotificationKind::Overtime | NotificationKind::AutoCheckout => {
        let overtime = notification.kind == NotificationKind::Overtime;
        let enabled =
          if overtime { s.discord_overtime_dm_enabled } else { s.discord_auto_checkout_dm_enabled };
        if !enabled {
          return Ok(None);
        }
        let Some(member) = notification.team_member_id.and_then(|id| self.members.get(&id)) else {
          anyhow::bail!("the team member no longer exists");
        };
        let Some(discord_id) = member.discord_id.as_deref().filter(|id| !id.is_empty()) else {
          anyhow::bail!("{} has no linked Discord account", member.name());
        };
        let (template, title, colour) = if overtime {
          (&s.discord_overtime_dm_message, "In overtime", embeds::WARNING)
        } else {
          (&s.discord_auto_checkout_dm_message, "Auto checked out", embeds::INFO)
        };
        let text = fill(template, session, location, &self.tz, self.now, None)
          .replace("{username}", &format!("<@{discord_id}>"))
          .replace("{name}", &member.name());
        let facts = [embeds::with_field(
          embeds::session_facts(title, colour, location, start, end),
          "Member",
          &member.name(),
        )];
        let sent = self.client.create_message(self.dms).content(&text).embeds(&facts).await?;
        Ok(Some(sent.model().await?.id.to_string()))
      }
    }
  }
}

impl Notifier {
  async fn backfill(&self, settings: &Settings, now: Timestamp) -> anyhow::Result<()> {
    for session in sessions::unfinished(&self.pool).await? {
      if session.end_time > now {
        reminders::ensure(&self.pool, &session, settings, now, reminders::Late::Skip).await?;
      }
    }
    Ok(())
  }

  async fn schedule_overtime(&self, settings: &Settings, now: Timestamp) -> anyhow::Result<()> {
    if !settings.discord_overtime_dm_enabled {
      return Ok(());
    }
    let after = Duration::from_secs(
      u64::try_from(settings.discord_overtime_dm_mins.max(0)).unwrap_or(0) * 60,
    );
    for past in session_service::past_end(&self.pool, now).await? {
      let due = past.session.end_time + after;
      if now < due {
        continue;
      }
      for row in &past.open {
        let new = notifications::New {
          kind: NotificationKind::Overtime,
          session_id: past.session.id,
          team_member_id: Some(row.team_member_id),
          scheduled_for: Some(due),
          status: NotificationStatus::Pending,
        };
        notifications::schedule(&self.pool, Uuid::now_v7(), new).await?;
      }
    }
    Ok(())
  }

  async fn delete_expired(&self, ctx: &Context<'_>) -> anyhow::Result<()> {
    let kinds = [
      (NotificationKind::SessionStartReminder, ctx.settings.discord_auto_delete_start_reminder),
      (NotificationKind::SessionEndReminder, ctx.settings.discord_auto_delete_end_reminder),
    ];
    for (kind, enabled) in kinds {
      if !enabled {
        continue;
      }
      for notification in notifications::sent_with_message(&self.pool, kind).await? {
        let Some(session) = ctx.sessions.get(&notification.session_id) else { continue };
        let at = if kind == NotificationKind::SessionStartReminder {
          session.start_time
        } else {
          session.end_time
        };
        if ctx.now < at {
          continue;
        }
        if let Some(id) = notification.discord_message_id.as_deref().and_then(|id| id.parse().ok())
          && let Err(error) = ctx.client.delete_message(ctx.announcements, id).await
        {
          tracing::warn!(error = %error, "reminder not deleted");
        }
        notifications::clear_message_id(&self.pool, notification.id).await?;
      }
    }
    Ok(())
  }

  async fn sync_names(&self, ctx: &Context<'_>) -> anyhow::Result<()> {
    let Ok(guild) = ctx.settings.discord_guild_id.trim().parse() else { return Ok(()) };
    let guild_members = admin::guild_members(ctx.client, guild).await?;
    for member in ctx.members.values() {
      let Some(discord_id) = member.discord_id.as_deref().filter(|id| !id.is_empty()) else {
        continue;
      };
      let Some(guild_member) = guild_members.iter().find(|g| g.user.id.to_string() == discord_id)
      else {
        continue;
      };
      let name = admin::display_name(guild_member);
      if member.display_name.as_deref() != Some(name.as_str()) {
        let mut fields = admin::fields(member);
        fields.display_name = Some(&name);
        team_members::update(&self.pool, member.id, &fields).await?;
      }
    }
    Ok(())
  }
}

impl Job for Notifier {
  fn name(&self) -> &'static str {
    "discord notifications"
  }

  fn every(&self) -> Duration {
    Duration::from_secs(60)
  }

  async fn run(&self) -> anyhow::Result<()> {
    let settings = settings::get(&self.pool).await?;
    let token = settings::discord_bot_token(&self.pool).await?;
    if !settings.discord_enabled || token.is_empty() {
      return Ok(());
    }
    let (Ok(announcements), Ok(dms)) = (
      settings.discord_announcement_channel_id.trim().parse(),
      settings.discord_notification_channel_id.trim().parse(),
    ) else {
      return Ok(());
    };
    let now = Timestamp::now();
    self.backfill(&settings, now).await?;
    self.schedule_overtime(&settings, now).await?;
    let client = Client::new(token);
    let ctx = Context {
      client: &client,
      settings: &settings,
      tz: time::zone(&settings.timezone),
      now,
      announcements,
      dms,
      sessions: sessions::list(&self.pool).await?.into_iter().map(|s| (s.id, s)).collect(),
      locations: locations::list(&self.pool).await?.into_iter().map(|l| (l.id, l)).collect(),
      members: team_members::list(&self.pool).await?.into_iter().map(|m| (m.id, m)).collect(),
    };
    for notification in notifications::due(&self.pool, now).await? {
      match ctx.dispatch(&self.pool, &notification).await {
        Ok(Some(message_id)) => {
          notifications::mark_sent(
            &self.pool,
            notification.id,
            Timestamp::now(),
            Some(&message_id),
          )
          .await?;
          if let (NotificationKind::Overtime, Some(member)) =
            (notification.kind, notification.team_member_id)
          {
            team_members::add_overtime_warning(&self.pool, member).await?;
          }
        }
        Ok(None) => {
          notifications::set_status(&self.pool, notification.id, NotificationStatus::Skipped)
            .await?;
        }
        Err(error) => {
          tracing::warn!(error = format!("{error:#}"), kind = %notification.kind, "notification not sent");
          notifications::set_status(&self.pool, notification.id, NotificationStatus::Failed)
            .await?;
        }
      }
    }
    self.delete_expired(&ctx).await?;
    if settings.discord_name_sync_enabled {
      self.sync_names(&ctx).await?;
    }
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn placeholders_are_filled_in_the_local_zone() {
    let at = |text: &str| -> Timestamp { text.parse().expect("timestamp") };
    let session = Session {
      id: Uuid::nil(),
      start_time: at("2026-12-18T09:00:00Z"),
      end_time: at("2026-12-18T12:00:00Z"),
      location_id: Uuid::nil(),
      finished: false,
      actual_start_time: None,
      actual_end_time: None,
    };
    let text = fill(
      "Session {relative_day} from {start_time} to {end_time} @ **{location}**, in ~{mins} minutes",
      &session,
      "Lab",
      &time::zone("+8"),
      at("2026-12-18T07:00:00Z"),
      Some(120),
    );
    assert_eq!(text, "Session today from 5:00PM to 8:00PM @ **Lab**, in ~120 minutes");
  }
}
