use shared::{
  Uuid,
  api::{DiscordImportResult, DiscordRole},
  model::{MemberType, TeamMember},
};
use sqlx::PgPool;
use twilight_http::Client;
use twilight_model::{
  guild::Member,
  id::{Id, marker::GuildMarker},
};

use crate::{
  repo::{settings, team_members},
  service::{Error, Result, invalid},
};

fn unreachable(error: impl std::fmt::Display) -> Error {
  tracing::warn!(error = %error, "discord request failed");
  invalid("Discord didn't accept the request. Check the bot token and server ID")
}

async fn client(pool: &PgPool) -> Result<(Client, Id<GuildMarker>)> {
  let token = settings::discord_bot_token(pool).await?;
  if token.is_empty() {
    return Err(invalid("Set the Discord bot token first"));
  }
  let guild = settings::get(pool).await?.discord_guild_id;
  let guild = guild.trim().parse().map_err(|_| invalid("Set the Discord server ID first"))?;
  Ok((Client::new(token), guild))
}

pub fn display_name(member: &Member) -> String {
  member
    .nick
    .clone()
    .or_else(|| member.user.global_name.clone())
    .unwrap_or_else(|| member.user.name.clone())
}

pub async fn guild_members(client: &Client, guild: Id<GuildMarker>) -> anyhow::Result<Vec<Member>> {
  Ok(client.guild_members(guild).limit(1000).await?.models().await?)
}

pub async fn roles(pool: &PgPool) -> Result<Vec<DiscordRole>> {
  let (client, guild) = client(pool).await?;
  let roles =
    client.roles(guild).await.map_err(unreachable)?.models().await.map_err(unreachable)?;
  let mut roles: Vec<DiscordRole> = roles
    .into_iter()
    .filter(|r| r.name != "@everyone")
    .map(|r| DiscordRole { id: r.id.to_string(), name: r.name })
    .collect();
  roles.sort_by_key(|r| r.name.to_lowercase());
  Ok(roles)
}

pub fn fields(member: &TeamMember) -> team_members::Fields<'_> {
  team_members::Fields {
    first_name: &member.first_name,
    last_name: &member.last_name,
    member_type: member.member_type,
    display_name: member.display_name.as_deref(),
    mobile_number: member.mobile_number.as_deref(),
    discord_id: member.discord_id.as_deref(),
    quick_pin: member.quick_pin.as_deref(),
  }
}

pub async fn import_members(
  pool: &PgPool,
  role_id: &str,
  member_type: MemberType,
) -> Result<DiscordImportResult> {
  let role = role_id.trim().parse().map_err(|_| invalid("Pick a Discord role"))?;
  let (client, guild) = client(pool).await?;
  let guild_members = guild_members(&client, guild).await.map_err(unreachable)?;
  let existing = team_members::list(pool).await?;
  let mut result = DiscordImportResult::default();
  for guild_member in guild_members.iter().filter(|m| m.roles.contains(&role)) {
    let discord_id = guild_member.user.id.to_string();
    let name = display_name(guild_member);
    if existing.iter().any(|m| m.discord_id.as_deref() == Some(discord_id.as_str())) {
      result.already_linked += 1;
      continue;
    }
    let unlinked = existing.iter().find(|m| {
      m.discord_id.as_deref().is_none_or(str::is_empty)
        && m.display_name.as_deref() == Some(name.as_str())
    });
    if let Some(member) = unlinked {
      team_members::set_discord_id(pool, member.id, Some(&discord_id)).await?;
      result.linked += 1;
      continue;
    }
    let new = team_members::Fields {
      first_name: "",
      last_name: "",
      member_type,
      display_name: Some(&name),
      mobile_number: None,
      discord_id: Some(&discord_id),
      quick_pin: None,
    };
    team_members::create(pool, Uuid::now_v7(), &new).await?;
    result.imported += 1;
  }
  tracing::info!(?result, "discord members imported");
  Ok(result)
}
