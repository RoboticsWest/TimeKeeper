pub mod admin;
pub mod commands;
pub mod embeds;
pub mod notifier;

use std::{sync::Arc, time::Duration};

use shared::{Uuid, model::RsvpStatus};
use sqlx::PgPool;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use twilight_gateway::{Event as Gateway, EventTypeFlags, Intents, Shard, ShardId, StreamExt as _};
use twilight_http::Client;
use twilight_model::{
  application::interaction::InteractionData,
  channel::message::EmojiReactionType,
  gateway::GatewayReaction,
  id::{Id, marker::UserMarker},
};
use twilight_util::builder::interaction_response::UpdateMessageBuilder;

use crate::{
  repo::{rsvps, settings, team_members},
  service::topics::Event,
};

const RETRY_AFTER: Duration = Duration::from_secs(60);

async fn token(pool: &PgPool) -> anyhow::Result<Option<String>> {
  let enabled = settings::get(pool).await?.discord_enabled;
  let token = settings::discord_bot_token(pool).await?;
  Ok((enabled && !token.is_empty()).then_some(token))
}

pub async fn run(pool: PgPool, events: broadcast::Sender<Event>, cancel: CancellationToken) {
  let mut changes = events.subscribe();
  loop {
    let current = match token(&pool).await {
      Ok(current) => current,
      Err(error) => {
        tracing::error!(error = format!("{error:#}"), "discord settings unreadable");
        None
      }
    };
    let keep_going = match current {
      Some(token) => connect(&pool, token, &mut changes, &cancel).await,
      None => wait_for_settings(&pool, None, &mut changes, &cancel, None).await,
    };
    if !keep_going {
      return;
    }
  }
}

async fn wait_for_settings(
  pool: &PgPool,
  current: Option<&str>,
  changes: &mut broadcast::Receiver<Event>,
  cancel: &CancellationToken,
  timeout: Option<Duration>,
) -> bool {
  let sleep = tokio::time::sleep(timeout.unwrap_or(Duration::MAX / 4));
  tokio::pin!(sleep);
  loop {
    tokio::select! {
      () = cancel.cancelled() => return false,
      () = &mut sleep => return true,
      event = changes.recv() => match event {
        Ok(Event::Changed(change)) if change.table != "settings" => {}
        Err(broadcast::error::RecvError::Closed) => return false,
        _ => {
          if token(pool).await.ok().flatten().as_deref() != current {
            return true;
          }
        }
      },
    }
  }
}

async fn connect(
  pool: &PgPool,
  current: String,
  changes: &mut broadcast::Receiver<Event>,
  cancel: &CancellationToken,
) -> bool {
  let client = Arc::new(Client::new(current.clone()));
  let intents =
    Intents::GUILD_MESSAGES | Intents::MESSAGE_CONTENT | Intents::GUILD_MESSAGE_REACTIONS;
  let mut shard = Shard::new(ShardId::ONE, current.clone(), intents);
  let mut bot: Option<Id<UserMarker>> = None;
  loop {
    tokio::select! {
      () = cancel.cancelled() => return false,
      event = changes.recv() => match event {
        Ok(Event::Changed(change)) if change.table != "settings" => {}
        Err(broadcast::error::RecvError::Closed) => return false,
        _ => {
          if token(pool).await.ok().flatten().as_deref() != Some(current.as_str()) {
            tracing::info!("discord settings changed, reconnecting");
            return true;
          }
        }
      },
      item = shard.next_event(EventTypeFlags::all()) => match item {
        None => {
          tracing::warn!("discord connection ended; check the bot token");
          return wait_for_settings(pool, Some(&current), changes, cancel, Some(RETRY_AFTER)).await;
        }
        Some(Err(error)) => tracing::warn!(error = %error, "discord event not received"),
        Some(Ok(event)) => {
          if let Gateway::Ready(ready) = &event {
            bot = Some(ready.user.id);
            tracing::info!(name = %ready.user.name, "discord bot connected");
          }
          let (pool, client) = (pool.clone(), client.clone());
          tokio::spawn(async move {
            if let Err(error) = handle(&pool, &client, bot, event).await {
              tracing::warn!(error = format!("{error:#}"), "discord event not handled");
            }
          });
        }
      },
    }
  }
}

async fn handle(
  pool: &PgPool,
  client: &Client,
  bot: Option<Id<UserMarker>>,
  event: Gateway,
) -> anyhow::Result<()> {
  match event {
    Gateway::MessageCreate(message) => {
      let message = &message.message;
      if message.author.bot {
        return Ok(());
      }
      if bot.is_some_and(|bot| message.mentions.iter().any(|m| m.id == bot)) {
        client
          .create_message(message.channel_id)
          .content("Sup? Use `!help` to see what I can do.")
          .await?;
        return Ok(());
      }
      let author =
        commands::Author { id: message.author.id.to_string(), name: message.author.name.clone() };
      let Some(reply) = commands::handle(pool, &author, &message.content).await else {
        return Ok(());
      };
      let mut request = client
        .create_message(message.channel_id)
        .embeds(&reply.embeds)
        .components(&reply.components);
      if let Some(content) = reply.content.as_deref() {
        request = request.content(content);
      }
      request.await?;
    }
    Gateway::InteractionCreate(interaction) => {
      let interaction = &interaction.0;
      let Some(InteractionData::MessageComponent(data)) = &interaction.data else { return Ok(()) };
      let Some(page) = commands::catalogue_page_of(&data.custom_id) else { return Ok(()) };
      let viewer = interaction.author_id().map(|id| id.to_string()).unwrap_or_default();
      let reply = commands::catalogue(pool, &viewer, page).await?;
      let response =
        UpdateMessageBuilder::new().embeds(reply.embeds).components(reply.components).build();
      client
        .interaction(interaction.application_id)
        .create_response(interaction.id, &interaction.token, &response)
        .await?;
    }
    Gateway::ReactionAdd(reaction) => rsvp(pool, bot, &reaction.0, true).await?,
    Gateway::ReactionRemove(reaction) => rsvp(pool, bot, &reaction.0, false).await?,
    _ => {}
  }
  Ok(())
}

fn status(emoji: &EmojiReactionType) -> Option<RsvpStatus> {
  match emoji {
    EmojiReactionType::Unicode { name } if name == "\u{1F44D}" => Some(RsvpStatus::Going),
    EmojiReactionType::Unicode { name } if name == "\u{1F44E}" => Some(RsvpStatus::NotGoing),
    _ => None,
  }
}

async fn rsvp(
  pool: &PgPool,
  bot: Option<Id<UserMarker>>,
  reaction: &GatewayReaction,
  added: bool,
) -> anyhow::Result<()> {
  if Some(reaction.user_id) == bot || !settings::get(pool).await?.discord_rsvp_reactions_enabled {
    return Ok(());
  }
  let Some(status) = status(&reaction.emoji) else { return Ok(()) };
  let Some(session) = rsvps::session_for_message(pool, &reaction.message_id.to_string()).await?
  else {
    return Ok(());
  };
  let Some(member) = team_members::find_by_discord_id(pool, &reaction.user_id.to_string()).await?
  else {
    return Ok(());
  };
  if added {
    rsvps::set(pool, Uuid::now_v7(), session, member.id, status).await?;
  } else {
    rsvps::delete(pool, session, member.id).await?;
  }
  Ok(())
}
