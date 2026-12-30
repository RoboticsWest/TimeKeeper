use std::{collections::HashSet, time::Duration};

use axum::{
  extract::{
    State, WebSocketUpgrade,
    ws::{Message, WebSocket},
  },
  response::Response,
};
use futures_util::{SinkExt, StreamExt, stream::SplitSink};
use shared::api::{ClientMessage, Me, ServerMessage, Topic};
use tokio::sync::broadcast::error::RecvError;

use super::AppState;
use crate::service::{
  Error, auth,
  topics::{self, Change, Event},
};

const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const FLUSH_EVERY: Duration = Duration::from_secs(2);
const LIVE_STATS_EVERY: Duration = Duration::from_secs(60);

pub async fn upgrade(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
  upgrade.on_upgrade(move |socket| async move {
    if let Err(error) = serve(state, socket).await {
      tracing::debug!(error = format!("{error:#}"), "websocket closed");
    }
  })
}

struct Connection {
  sink: SplitSink<WebSocket, Message>,
  state: AppState,
  me: Me,
  topics: HashSet<Topic>,
  dirty: HashSet<Topic>,
}

impl Connection {
  async fn send(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
    self.sink.send(Message::Text(serde_json::to_string(message)?.into())).await?;
    Ok(())
  }

  async fn error(&mut self, topic: Option<Topic>, message: String) -> anyhow::Result<()> {
    self.send(&ServerMessage::Error { topic, message }).await
  }

  async fn snapshot(&mut self, topic: Topic) -> anyhow::Result<()> {
    match topics::snapshot(&self.state.pool, &self.me, topic).await {
      Ok(data) => self.send(&ServerMessage::Snapshot { topic, data }).await,
      Err(error) => {
        self.topics.remove(&topic);
        self.error(Some(topic), user_message(error)).await
      }
    }
  }

  async fn subscribe(&mut self, topic: Topic) -> anyhow::Result<()> {
    if !topics::allowed(&self.me, topic) {
      return self.error(Some(topic), Error::Forbidden.to_string()).await;
    }
    self.topics.insert(topic);
    self.snapshot(topic).await
  }

  async fn resend_all(&mut self) -> anyhow::Result<()> {
    self.dirty.clear();
    let topics: Vec<Topic> = self.topics.iter().copied().collect();
    for topic in topics {
      self.snapshot(topic).await?;
    }
    Ok(())
  }

  async fn refresh_me(&mut self) -> anyhow::Result<bool> {
    let Ok(me) = auth::me(&self.state.pool, self.me.user.id).await else {
      self.error(None, "This login no longer exists".into()).await?;
      return Ok(false);
    };
    if me != self.me {
      self.me = me;
      let lost: Vec<Topic> =
        self.topics.iter().copied().filter(|t| !topics::allowed(&self.me, *t)).collect();
      for topic in lost {
        self.topics.remove(&topic);
        self.error(Some(topic), Error::Forbidden.to_string()).await?;
      }
      if self.topics.contains(&Topic::Me) {
        self.dirty.insert(Topic::Me);
      }
    }
    Ok(true)
  }

  async fn changed(&mut self, change: &Change) -> anyhow::Result<bool> {
    let mine = change.table == "users" && change.id == self.me.user.id.to_string();
    if (mine || change.table == "roles") && !self.refresh_me().await? {
      return Ok(false);
    }
    let affected: Vec<Topic> =
      self.topics.iter().copied().filter(|t| topics::affected_by(*t, &change.table)).collect();
    for topic in affected {
      if topic.is_single() {
        self.dirty.insert(topic);
        continue;
      }
      match topics::update(&self.state.pool, &self.me, topic, change).await {
        Ok(message) => self.send(&message).await?,
        Err(error) => self.error(Some(topic), user_message(error)).await?,
      }
    }
    Ok(true)
  }

  async fn flush(&mut self) -> anyhow::Result<()> {
    let dirty: Vec<Topic> = self.dirty.drain().filter(|t| self.topics.contains(t)).collect();
    for topic in dirty {
      self.snapshot(topic).await?;
    }
    Ok(())
  }
}

fn user_message(error: Error) -> String {
  if let Error::Internal(error) = &error {
    tracing::error!(error = format!("{error:#}"), "topic failed");
    return "Something went wrong".into();
  }
  error.to_string()
}

fn parse(message: Message) -> Option<Result<ClientMessage, String>> {
  match message {
    Message::Text(text) => {
      Some(serde_json::from_str(&text).map_err(|e| format!("Bad message: {e}")))
    }
    Message::Close(_) => None,
    _ => Some(Err(String::new())),
  }
}

async fn serve(state: AppState, socket: WebSocket) -> anyhow::Result<()> {
  let (mut sink, mut stream) = socket.split();
  let first = tokio::time::timeout(AUTH_TIMEOUT, stream.next()).await.ok().flatten().transpose()?;
  let me = match first.and_then(parse) {
    Some(Ok(ClientMessage::Auth { token })) => {
      auth::authenticate(&state.pool, &state.keys, &token).await
    }
    _ => Err(Error::Unauthorized),
  };
  let me = match me {
    Ok(me) => me,
    Err(error) => {
      let message = ServerMessage::Error { topic: None, message: user_message(error) };
      sink.send(Message::Text(serde_json::to_string(&message)?.into())).await?;
      return Ok(());
    }
  };
  let mut events = state.events.subscribe();
  let mut connection =
    Connection { sink, state, me, topics: HashSet::new(), dirty: HashSet::new() };
  let ready = ServerMessage::Ready { me: connection.me.clone() };
  connection.send(&ready).await?;
  let mut flush = tokio::time::interval(FLUSH_EVERY);
  let mut live_stats = tokio::time::interval(LIVE_STATS_EVERY);
  loop {
    tokio::select! {
      message = stream.next() => {
        let Some(message) = message.transpose()?.and_then(parse) else { return Ok(()) };
        match message {
          Ok(ClientMessage::Subscribe { topic }) => connection.subscribe(topic).await?,
          Ok(ClientMessage::Unsubscribe { topic }) => {
            connection.topics.remove(&topic);
          }
          Ok(ClientMessage::Auth { .. }) => {}
          Err(error) if error.is_empty() => {}
          Err(error) => connection.error(None, error).await?,
        }
      }
      event = events.recv() => match event {
        Ok(Event::Changed(change)) => {
          if !connection.changed(&change).await? {
            return Ok(());
          }
        }
        Ok(Event::Reset) | Err(RecvError::Lagged(_)) => connection.resend_all().await?,
        Err(RecvError::Closed) => return Ok(()),
      },
      _ = flush.tick() => connection.flush().await?,
      _ = live_stats.tick() => {
        for topic in [Topic::Leaderboard, Topic::Accolades] {
          if connection.topics.contains(&topic) {
            connection.dirty.insert(topic);
          }
        }
      }
    }
  }
}
