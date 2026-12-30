use shared::{
  Timestamp, Uuid,
  model::{Checkout, CheckoutKind, CheckoutSource, MemberType, TeamMember},
};
use sqlx::PgPool;
use twilight_model::channel::message::{Component, Embed, component::ButtonStyle};
use twilight_util::builder::message::{ActionRowBuilder, ButtonBuilder};

use super::embeds;
use crate::{
  repo::{attendance, locations, sessions, settings, team_members},
  service::stats::{self, achievements},
  time,
};

const DEFAULT_MAINTENANCE: &str =
  "TimeKeeper is under maintenance. Some things may not work \u{2014} try again soon.";
const CATALOGUE_ID: &str = "tk_awards";
const COMMANDS: &[&str] = &[
  "ping",
  "help",
  "leaderboard",
  "sessions",
  "checkedin",
  "locations",
  "link",
  "checkout",
  "mystats",
  "awards",
];

#[derive(Default)]
pub struct Reply {
  pub content: Option<String>,
  pub embeds: Vec<Embed>,
  pub components: Vec<Component>,
}

impl From<Embed> for Reply {
  fn from(embed: Embed) -> Self {
    Self { embeds: vec![embed], ..Self::default() }
  }
}

pub struct Author {
  pub id: String,
  pub name: String,
}

fn failed(error: &anyhow::Error) -> Reply {
  tracing::error!(error = format!("{error:#}"), "discord command failed");
  embeds::error("Something went wrong. Try again in a moment.").into()
}

fn hours(secs: f64) -> String {
  #[allow(clippy::cast_possible_truncation)]
  let minutes = (secs / 60.0).round() as i64;
  format!("{}h {}m", minutes / 60, minutes % 60)
}

fn clock(minutes: i64) -> String {
  let (hour, minute) = (minutes / 60, minutes % 60);
  let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };
  format!("{hour12}:{minute:02}{}", if hour < 12 { "AM" } else { "PM" })
}

fn capitalised(text: &str) -> String {
  let mut chars = text.chars();
  chars
    .next()
    .map_or_else(String::new, |first| first.to_uppercase().collect::<String>() + chars.as_str())
}

pub async fn handle(pool: &PgPool, author: &Author, content: &str) -> Option<Reply> {
  let command = content.strip_prefix('!')?;
  let (name, args) = command.trim().split_once(' ').unwrap_or((command.trim(), ""));
  let name = name.to_lowercase();
  if !COMMANDS.contains(&name.as_str()) {
    return None;
  }
  let result = run(pool, author, &name, args.trim()).await;
  Some(result.unwrap_or_else(|error| failed(&error)))
}

async fn run(pool: &PgPool, author: &Author, name: &str, args: &str) -> anyhow::Result<Reply> {
  let settings = settings::get(pool).await?;
  if settings.maintenance_mode {
    let message = settings.maintenance_message.trim();
    let message = if message.is_empty() { DEFAULT_MAINTENANCE } else { message };
    return Ok(embeds::warning("Maintenance", message).into());
  }
  Ok(match name {
    "ping" => embeds::success("Pong!", "The bot is alive.").into(),
    "help" => Reply { content: Some(embeds::help_text()), ..Reply::default() },
    "leaderboard" => leaderboard(pool, args).await?.into(),
    "sessions" => sessions(pool).await?.into(),
    "checkedin" => checked_in(pool).await?.into(),
    "locations" => locations(pool).await?.into(),
    "link" => link(pool, author, args, settings.discord_self_link_enabled).await?.into(),
    "checkout" => checkout(pool, author, &settings).await?.into(),
    "mystats" => my_stats(pool, author).await?.into(),
    _ => awards(pool, author, args).await?,
  })
}

async fn leaderboard(pool: &PgPool, args: &str) -> anyhow::Result<Embed> {
  let (types, subtitle): (&[MemberType], &str) = match args.to_lowercase().as_str() {
    "help" => return Ok(embeds::leaderboard_help()),
    "" => (&[], "All members"),
    "students" | "student" => (&[MemberType::Student], "Students"),
    "mentors" | "mentor" => (&[MemberType::Mentor], "Mentors"),
    other => {
      let message = format!("`{other}` isn't a leaderboard filter. Try `!leaderboard help`.");
      return Ok(embeds::warning("Unknown filter", &message));
    }
  };
  let data = stats::Data::load(pool).await?;
  let rows: Vec<embeds::LeaderboardRow> = stats::leaderboard(&data, types, Timestamp::now())
    .into_iter()
    .take(15)
    .map(|entry| embeds::LeaderboardRow {
      name: entry.name,
      all_time: hours(entry.all_time.total_secs()),
      this_week: hours(entry.this_week.total_secs()),
    })
    .collect();
  if rows.is_empty() {
    return Ok(embeds::info("Leaderboard", "No attendance recorded yet."));
  }
  Ok(embeds::leaderboard(&rows, subtitle))
}

async fn location_names(pool: &PgPool) -> anyhow::Result<std::collections::HashMap<Uuid, String>> {
  Ok(locations::list(pool).await?.into_iter().map(|l| (l.id, l.name)).collect())
}

async fn sessions(pool: &PgPool) -> anyhow::Result<Embed> {
  let names = location_names(pool).await?;
  let now = Timestamp::now();
  let mut active = Vec::new();
  let mut upcoming = Vec::new();
  let mut all = sessions::list(pool).await?;
  all.sort_by_key(|s| s.start_time);
  for session in all {
    let row = embeds::SessionRow {
      location: names.get(&session.location_id).cloned().unwrap_or_else(|| "Unknown".into()),
      when: format!(
        "<t:{}:F> \u{2013} <t:{}:t>",
        session.start_time.as_secs(),
        session.end_time.as_secs()
      ),
    };
    if !session.finished && session.start_time <= now {
      active.push(row);
    } else if session.start_time > now {
      upcoming.push(row);
    }
  }
  if active.is_empty() && upcoming.is_empty() {
    return Ok(embeds::info("Sessions", "No active or upcoming sessions."));
  }
  upcoming.truncate(5);
  Ok(embeds::sessions(&active, &upcoming))
}

async fn checked_in(pool: &PgPool) -> anyhow::Result<Embed> {
  let names = location_names(pool).await?;
  let open = attendance::open(pool).await?;
  if open.is_empty() {
    return Ok(embeds::info("Checked in", "No one is checked in right now."));
  }
  let members: std::collections::HashMap<Uuid, TeamMember> =
    team_members::list(pool).await?.into_iter().map(|m| (m.id, m)).collect();
  let sessions: std::collections::HashMap<Uuid, Uuid> =
    sessions::list(pool).await?.into_iter().map(|s| (s.id, s.location_id)).collect();
  let mut rows: Vec<embeds::CheckedInRow> = open
    .iter()
    .filter_map(|row| {
      let member = members.get(&row.team_member_id)?;
      let location = sessions.get(&row.session_id).and_then(|l| names.get(l)).cloned();
      Some(embeds::CheckedInRow {
        name: member.name(),
        location: location.unwrap_or_else(|| "Unknown".into()),
        since_secs: row.check_in_time.as_secs(),
      })
    })
    .collect();
  rows.sort_by(|a, b| a.location.cmp(&b.location).then(a.since_secs.cmp(&b.since_secs)));
  Ok(embeds::checked_in(&rows))
}

async fn locations(pool: &PgPool) -> anyhow::Result<Embed> {
  let mut names: Vec<String> = locations::list(pool).await?.into_iter().map(|l| l.name).collect();
  if names.is_empty() {
    return Ok(embeds::info("Locations", "No locations yet."));
  }
  names.sort_unstable();
  Ok(embeds::locations(&names))
}

async fn link(pool: &PgPool, author: &Author, args: &str, enabled: bool) -> anyhow::Result<Embed> {
  if !enabled {
    return Ok(embeds::warning(
      "Linking is off",
      "Ask an admin to turn on self-linking in the settings.",
    ));
  }
  if args.is_empty() {
    return Ok(embeds::info(
      "Link your account",
      "Usage: `!link Name`, for example `!link Ada Lovelace`.",
    ));
  }
  let mut found = None;
  if let Some((first, last)) = args.split_once(char::is_whitespace) {
    found = team_members::find_by_name(pool, first.trim(), last.trim()).await?.into_iter().next();
  }
  if found.is_none() {
    let wanted = args.to_lowercase();
    found = team_members::list(pool)
      .await?
      .into_iter()
      .find(|m| m.display_name.as_deref().is_some_and(|d| d.trim().to_lowercase() == wanted));
  }
  let Some(member) = found else {
    return Ok(embeds::warning("No match", &format!("No team member is called `{args}`.")));
  };
  if member.discord_id.as_deref().is_some_and(|id| !id.is_empty()) {
    return Ok(embeds::warning(
      "Already linked",
      &format!("**{}** is already linked to a Discord account.", member.name()),
    ));
  }
  team_members::set_discord_id(pool, member.id, Some(&author.id)).await?;
  Ok(embeds::success(
    "Account linked",
    &format!("**{}** is now linked to **{}**.", member.name(), author.name),
  ))
}

async fn linked(pool: &PgPool, author: &Author) -> anyhow::Result<Result<TeamMember, Embed>> {
  if let Some(member) = team_members::find_by_discord_id(pool, &author.id).await? {
    return Ok(Ok(member));
  }
  let hint = if settings::get(pool).await?.discord_self_link_enabled {
    "Use `!link Name` to link it."
  } else {
    "Ask an admin to link it."
  };
  let message = format!("Your Discord account isn't linked to a team member. {hint}");
  Ok(Err(embeds::warning("Not linked", &message)))
}

async fn checkout(
  pool: &PgPool,
  author: &Author,
  settings: &shared::model::Settings,
) -> anyhow::Result<Embed> {
  if !settings.discord_checkout_enabled {
    return Ok(embeds::warning(
      "Checkout is off",
      "Ask an admin to turn on Discord checkout in the settings.",
    ));
  }
  let member = match linked(pool, author).await? {
    Ok(member) => member,
    Err(embed) => return Ok(embed),
  };
  let Some(open) = attendance::open_for_member(pool, member.id).await? else {
    return Ok(embeds::warning(
      "Not checked in",
      &format!("**{}** isn't checked in.", member.name()),
    ));
  };
  let Some(session) = sessions::get(pool, open.session_id).await? else {
    return Ok(embeds::error("That session no longer exists."));
  };
  let now = Timestamp::now();
  let late = now > session.end_time;
  let at = if late { session.end_time } else { now };
  let checkout = Checkout { at, kind: CheckoutKind::Manual, source: CheckoutSource::Discord, late };
  attendance::check_out(pool, open.id, checkout).await?;
  sessions::refresh_actual_times(pool, session.id).await?;
  let tz = time::zone(&settings.timezone);
  let message = if late {
    format!(
      "**{}** was checked out at the session's end ({}), as it had already finished.",
      member.name(),
      time::date_time(at, &tz)
    )
  } else {
    format!("**{}** was checked out at {}.", member.name(), time::date_time(at, &tz))
  };
  Ok(embeds::success("Checked out", &message))
}

async fn my_stats(pool: &PgPool, author: &Author) -> anyhow::Result<Embed> {
  let member = match linked(pool, author).await? {
    Ok(member) => member,
    Err(embed) => return Ok(embed),
  };
  let data = stats::Data::load(pool).await?;
  let snapshot = stats::snapshot(&data, Timestamp::now());
  let Some(p) = snapshot.profiles.get(&member.id) else {
    return Ok(embeds::error("Your team member record wasn't found."));
  };
  let tz = data.tz();
  let title = achievements::title_for(p);
  #[allow(clippy::cast_precision_loss)]
  let longest_session = p.longest_stint_secs.map(|secs| hours(secs as f64));
  Ok(embeds::my_stats(&embeds::MyStats {
    name: member.name(),
    title: title.name.into(),
    title_reason: title.reason.into(),
    achievements: (achievements::earned(p).len(), achievements::ACHIEVEMENTS.len()),
    member_type: capitalised(member.member_type.as_str()),
    group_rank: p.group_rank,
    global_rank: p.global_rank,
    member_since: snapshot.member_since.get(&member.id).map(|since| time::full_date(*since, &tz)),
    attendance: (p.sessions_possible > 0).then_some((p.sessions_attended, p.sessions_possible)),
    forgot_checkout: p.forgot_checkout,
    total: hours(p.total_secs),
    this_week: hours(p.this_week_secs),
    overtime: (p.overtime_secs > 0.0)
      .then(|| format!("{} ({}%)", hours(p.overtime_secs), p.overtime_pct())),
    active_session: (p.active_secs > 0.0).then(|| hours(p.active_secs)),
    sessions_attended: p.sessions_attended,
    longest_session,
    avg_check_in: p.avg_check_in_minutes.map(clock),
    avg_check_out: p.avg_check_out_minutes.map(clock),
    latest_check_out: p.latest_check_out_minutes.map(clock),
  }))
}

async fn awards(pool: &PgPool, author: &Author, args: &str) -> anyhow::Result<Reply> {
  match args.to_lowercase().as_str() {
    "help" => Ok(embeds::awards_help().into()),
    "all" => catalogue(pool, &author.id, 0).await,
    _ => {
      let member = match linked(pool, author).await? {
        Ok(member) => member,
        Err(embed) => return Ok(embed.into()),
      };
      let data = stats::Data::load(pool).await?;
      let snapshot = stats::snapshot(&data, Timestamp::now());
      let Some(p) = snapshot.profiles.get(&member.id) else {
        return Ok(embeds::error("Your team member record wasn't found.").into());
      };
      let line = |a: &achievements::Achievement| embeds::AchievementLine {
        emoji: a.emoji.into(),
        name: a.name.into(),
        how: a.how.into(),
      };
      let earned: Vec<_> = achievements::earned(p).into_iter().map(line).collect();
      let locked: Vec<_> = achievements::locked(p).into_iter().map(line).collect();
      Ok(
        embeds::achievements(&member.name(), &earned, &locked, achievements::ACHIEVEMENTS.len())
          .into(),
      )
    }
  }
}

fn button(page: usize, label: &str, disabled: bool) -> Component {
  ButtonBuilder::new(ButtonStyle::Secondary)
    .custom_id(format!("{CATALOGUE_ID}:{page}"))
    .label(label)
    .disabled(disabled)
    .build()
    .into()
}

pub fn catalogue_page_of(custom_id: &str) -> Option<usize> {
  custom_id.strip_prefix(CATALOGUE_ID)?.strip_prefix(':')?.parse().ok()
}

pub async fn catalogue(
  pool: &PgPool,
  viewer_discord_id: &str,
  page: usize,
) -> anyhow::Result<Reply> {
  let data = stats::Data::load(pool).await?;
  let snapshot = stats::snapshot(&data, Timestamp::now());
  let viewer = team_members::find_by_discord_id(pool, viewer_discord_id).await?;
  let held: Vec<&str> = viewer
    .and_then(|m| snapshot.profiles.get(&m.id))
    .map(|p| achievements::earned(p).iter().map(|a| a.key).collect())
    .unwrap_or_default();
  let all = stats::catalogue(&snapshot);
  let total_pages = all.len().div_ceil(embeds::CATALOGUE_PAGE_SIZE).max(1);
  let page = page.min(total_pages - 1);
  let entries: Vec<embeds::CatalogueEntry> = all
    .iter()
    .skip(page * embeds::CATALOGUE_PAGE_SIZE)
    .take(embeds::CATALOGUE_PAGE_SIZE)
    .map(|a| {
      let earned = held.contains(&a.key.as_str());
      let secret = a.hidden && !earned;
      embeds::CatalogueEntry {
        emoji: if secret { "\u{2753}".into() } else { a.emoji.clone() },
        name: if secret { "Secret".into() } else { a.name.clone() },
        how: if secret { "Hidden until you earn it.".into() } else { a.how.clone() },
        rarity: format!(
          "{} \u{b7} {:.0}% of active members ({} of {})",
          a.rarity(),
          a.rarity_pct(),
          a.holders,
          a.total_members
        ),
        earned,
      }
    })
    .collect();
  let row = ActionRowBuilder::new()
    .component(button(page.saturating_sub(1), "Previous", page == 0))
    .component(button(page + 1, "Next", page + 1 >= total_pages))
    .build()
    .into();
  Ok(Reply {
    content: None,
    embeds: vec![embeds::catalogue_page(page, total_pages, all.len(), &entries)],
    components: vec![row],
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn durations_and_clock_times_read_naturally() {
    assert_eq!(hours(3.0 * 3600.0 + 25.0 * 60.0), "3h 25m");
    assert_eq!(clock(0), "12:00AM");
    assert_eq!(clock(13 * 60 + 5), "1:05PM");
    assert_eq!(catalogue_page_of("tk_awards:3"), Some(3));
    assert_eq!(catalogue_page_of("other:3"), None);
  }
}
