use std::fmt::Write as _;

use twilight_model::channel::message::Embed;
use twilight_util::builder::embed::{EmbedBuilder, EmbedFieldBuilder, EmbedFooterBuilder};

pub const BRAND_BLUE: u32 = 0x0007_51B9;
pub const ERROR: u32 = 0x00D9_2B2B;
pub const WARNING: u32 = 0x00D9_822B;
pub const SUCCESS: u32 = 0x002B_D92B;
pub const INFO: u32 = 0x002B_65D9;
pub const CATALOGUE_PAGE_SIZE: usize = 8;

const MAX_FIELDS: usize = 24;
const LOCKED_PREVIEW: usize = 8;
const DESCRIPTION_LIMIT: usize = 4000;

fn base(title: &str, colour: u32) -> EmbedBuilder {
  EmbedBuilder::new().title(title).color(colour).footer(EmbedFooterBuilder::new("TimeKeeper"))
}

fn field(name: impl Into<String>, value: impl Into<String>, inline: bool) -> EmbedFieldBuilder {
  let field = EmbedFieldBuilder::new(name, value);
  if inline { field.inline() } else { field }
}

fn truncated(body: &str) -> String {
  if body.chars().count() <= DESCRIPTION_LIMIT {
    return body.to_owned();
  }
  body.chars().take(DESCRIPTION_LIMIT).collect::<String>() + "\n\u{2026}"
}

pub fn info(title: &str, description: &str) -> Embed {
  base(title, BRAND_BLUE).description(description).build()
}

pub fn success(title: &str, description: &str) -> Embed {
  base(title, SUCCESS).description(description).build()
}

pub fn warning(title: &str, description: &str) -> Embed {
  base(title, WARNING).description(description).build()
}

pub fn error(description: &str) -> Embed {
  base("Something went wrong", ERROR).description(description).build()
}

fn inline_fields(mut embed: EmbedBuilder, items: &[(String, String)]) -> Embed {
  for (name, value) in items.iter().take(MAX_FIELDS) {
    embed = embed.field(field(name, value, true));
  }
  if items.len() > MAX_FIELDS {
    embed = embed.field(field(
      "\u{200b}",
      format!("\u{2026}and {} more", items.len() - MAX_FIELDS),
      false,
    ));
  }
  embed.build()
}

pub fn help_text() -> String {
  "**TimeKeeper commands** \u{2014} start every command with `!`\n\
   `!ping` \u{2014} Check the bot is alive\n\
   `!leaderboard` \u{2014} Hours leaderboard (`!leaderboard help` for filters)\n\
   `!sessions` \u{2014} Active and upcoming sessions\n\
   `!checkedin` \u{2014} Who is checked in\n\
   `!locations` \u{2014} List the locations\n\
   `!link Name` \u{2014} Link your Discord account to your team member\n\
   `!checkout` \u{2014} Check yourself out of the current session\n\
   `!mystats` \u{2014} Your attendance, title and rank\n\
   `!awards` \u{2014} Your achievements (`!awards all` for the whole catalogue)\n\
   `!help` \u{2014} Show this message"
    .to_owned()
}

pub fn leaderboard_help() -> Embed {
  base("Leaderboard filters", BRAND_BLUE)
    .field(field("`!leaderboard`", "Everyone", true))
    .field(field("`!leaderboard students`", "Students only", true))
    .field(field("`!leaderboard mentors`", "Mentors only", true))
    .build()
}

pub struct LeaderboardRow {
  pub name: String,
  pub all_time: String,
  pub this_week: String,
}

fn medal(position: usize) -> &'static str {
  match position {
    1 => "\u{1f947} ",
    2 => "\u{1f948} ",
    3 => "\u{1f949} ",
    _ => "",
  }
}

pub fn leaderboard(rows: &[LeaderboardRow], subtitle: &str) -> Embed {
  let body: Vec<String> = rows
    .iter()
    .enumerate()
    .map(|(i, row)| {
      format!(
        "{}**{}.** {} \u{2014} **{}** \u{b7} {} this week",
        medal(i + 1),
        i + 1,
        row.name,
        row.all_time,
        row.this_week
      )
    })
    .collect();
  base("Leaderboard", BRAND_BLUE).description(format!("{subtitle}\n\n{}", body.join("\n"))).build()
}

pub struct SessionRow {
  pub location: String,
  pub when: String,
}

pub fn sessions(active: &[SessionRow], upcoming: &[SessionRow]) -> Embed {
  let mut embed = base("Sessions", BRAND_BLUE);
  for (label, rows) in [("Active", active), ("Upcoming", upcoming)] {
    if !rows.is_empty() {
      let body: Vec<String> =
        rows.iter().map(|s| format!("**{}** \u{2014} {}", s.location, s.when)).collect();
      embed = embed.field(field(format!("{label} ({})", rows.len()), body.join("\n"), false));
    }
  }
  embed.build()
}

pub struct CheckedInRow {
  pub name: String,
  pub location: String,
  pub since_secs: i64,
}

pub fn checked_in(rows: &[CheckedInRow]) -> Embed {
  let mut embed = base(&format!("Checked in ({})", rows.len()), SUCCESS);
  let mut locations: Vec<&str> = Vec::new();
  for row in rows {
    if !locations.contains(&row.location.as_str()) {
      locations.push(&row.location);
    }
  }
  for location in locations.iter().take(MAX_FIELDS) {
    let body: Vec<String> = rows
      .iter()
      .filter(|r| r.location == *location)
      .map(|r| {
        format!("**{}** \u{2014} since <t:{}:t> (<t:{}:R>)", r.name, r.since_secs, r.since_secs)
      })
      .collect();
    embed = embed.field(field(format!("{location} ({})", body.len()), body.join("\n"), false));
  }
  if locations.len() > MAX_FIELDS {
    let more = format!("\u{2026}and {} more locations", locations.len() - MAX_FIELDS);
    embed = embed.field(field("\u{200b}", more, false));
  }
  embed.build()
}

pub fn locations(names: &[String]) -> Embed {
  let items: Vec<(String, String)> =
    names.iter().map(|n| (n.clone(), "\u{200b}".to_owned())).collect();
  inline_fields(base(&format!("Locations ({})", names.len()), BRAND_BLUE), &items)
}

pub struct MyStats {
  pub name: String,
  pub title: String,
  pub title_reason: String,
  pub achievements: (usize, usize),
  pub member_type: String,
  pub group_rank: Option<(usize, usize)>,
  pub global_rank: Option<(usize, usize)>,
  pub member_since: Option<String>,
  pub attendance: Option<(usize, usize)>,
  pub forgot_checkout: usize,
  pub total: String,
  pub this_week: String,
  pub overtime: Option<String>,
  pub active_session: Option<String>,
  pub sessions_attended: usize,
  pub longest_session: Option<String>,
  pub avg_check_in: Option<String>,
  pub avg_check_out: Option<String>,
  pub latest_check_out: Option<String>,
}

fn rank(rank: Option<(usize, usize)>) -> String {
  rank.map_or_else(
    || "Not ranked yet".into(),
    |(position, total)| format!("{}#{position} of {total}", medal(position)),
  )
}

fn attendance_emoji(pct: usize) -> &'static str {
  match pct {
    100.. => "\u{1f525}",
    90..=99 => "\u{1f604}",
    75..=89 => "\u{1f642}",
    50..=74 => "\u{1f62c}",
    _ => "\u{1f634}",
  }
}

pub fn my_stats(stats: &MyStats) -> Embed {
  let dash = || "\u{2014}".to_owned();
  let mut items: Vec<(String, String)> = vec![
    (format!("{} rank", stats.member_type), rank(stats.group_rank)),
    ("Global rank".into(), rank(stats.global_rank)),
    ("In TimeKeeper since".into(), stats.member_since.clone().unwrap_or_else(dash)),
  ];
  items.push((
    "Attendance".into(),
    match stats.attendance {
      Some((attended, total)) => {
        let pct = attended.saturating_mul(100).checked_div(total).unwrap_or(100);
        format!("{attended} of {total} sessions ({pct}%) {}", attendance_emoji(pct))
      }
      None => "No sessions yet".into(),
    },
  ));
  items.push(("All-time hours".into(), stats.total.clone()));
  items.push(("This week".into(), stats.this_week.clone()));
  if let Some(overtime) = &stats.overtime {
    items.push(("Overtime".into(), overtime.clone()));
  }
  items.push(("Sessions attended".into(), stats.sessions_attended.to_string()));
  items.push(("Forgot to check out".into(), stats.forgot_checkout.to_string()));
  if let Some(longest) = &stats.longest_session {
    items.push(("Longest session".into(), longest.clone()));
  }
  items.push(("Avg check-in".into(), stats.avg_check_in.clone().unwrap_or_else(dash)));
  items.push(("Avg check-out".into(), stats.avg_check_out.clone().unwrap_or_else(dash)));
  if let Some(latest) = &stats.latest_check_out {
    items.push(("Latest check-out".into(), latest.clone()));
  }
  if let Some(active) = &stats.active_session {
    items.push(("Active session".into(), active.clone()));
  }
  let (earned, total) = stats.achievements;
  items.push(("Achievements".into(), format!("{earned} of {total} \u{1f3c6}")));
  let header = base(&format!("Stats for {}", stats.name), BRAND_BLUE)
    .description(format!("**{}**\n*{}*", stats.title, stats.title_reason));
  inline_fields(header, &items)
}

pub struct AchievementLine {
  pub emoji: String,
  pub name: String,
  pub how: String,
}

pub fn achievements(
  name: &str,
  earned: &[AchievementLine],
  locked: &[AchievementLine],
  total: usize,
) -> Embed {
  let mut body = format!("**{} of {total} unlocked**\n", earned.len());
  if earned.is_empty() {
    body.push_str("\nNothing yet \u{2014} check in to a session and the first one is yours.\n");
  } else {
    body.push('\n');
    for line in earned {
      let _ = writeln!(body, "{} **{}** \u{2014} {}", line.emoji, line.name, line.how);
    }
  }
  if !locked.is_empty() {
    body.push_str("\n**Still to get**\n");
    for line in locked.iter().take(LOCKED_PREVIEW) {
      let _ = writeln!(body, "\u{1f512} **{}** \u{2014} {}", line.name, line.how);
    }
    if locked.len() > LOCKED_PREVIEW {
      let _ =
        writeln!(body, "\u{2026}and {} more, some of them secret.", locked.len() - LOCKED_PREVIEW);
    }
  }
  base(&format!("Achievements for {name}"), BRAND_BLUE).description(truncated(&body)).build()
}

pub fn awards_help() -> Embed {
  base("Awards", BRAND_BLUE)
    .field(field("`!awards`", "Your achievements, and what is left", true))
    .field(field(
      "`!awards all`",
      "The whole catalogue \u{2014} every badge and how rare it is",
      true,
    ))
    .field(field("`!awards help`", "Show this page", true))
    .build()
}

pub struct CatalogueEntry {
  pub emoji: String,
  pub name: String,
  pub how: String,
  pub rarity: String,
  pub earned: bool,
}

pub fn catalogue_page(
  page: usize,
  total_pages: usize,
  total: usize,
  entries: &[CatalogueEntry],
) -> Embed {
  let mut body = String::new();
  for entry in entries {
    let tick = if entry.earned { " \u{2705}" } else { "" };
    let _ = writeln!(body, "{} **{}**{tick}", entry.emoji, entry.name);
    let _ = writeln!(body, "\u{2003}{}", entry.how);
    let _ = writeln!(body, "\u{2003}-# {}\n", entry.rarity);
  }
  if body.is_empty() {
    body.push_str("Nothing to show.");
  }
  EmbedBuilder::new()
    .title(format!("Achievements \u{2014} page {} of {}", page + 1, total_pages.max(1)))
    .color(BRAND_BLUE)
    .description(truncated(&body))
    .footer(EmbedFooterBuilder::new(format!("TimeKeeper \u{2022} {total} achievements to collect")))
    .build()
}

pub fn session_facts(
  title: &str,
  colour: u32,
  location: &str,
  start_secs: i64,
  end_secs: i64,
) -> EmbedBuilder {
  base(title, colour)
    .field(field("Location", location, true))
    .field(field("Starts", format!("<t:{start_secs}:t>"), true))
    .field(field("Ends", format!("<t:{end_secs}:t>"), true))
}

pub fn with_field(embed: EmbedBuilder, name: &str, value: &str) -> Embed {
  embed.field(field(name, value, true)).build()
}
