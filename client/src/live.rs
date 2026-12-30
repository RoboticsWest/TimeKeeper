use std::{collections::BTreeMap, time::Duration};

use dioxus::{logger::tracing, prelude::*};
use serde::de::DeserializeOwned;
use shared::{
  api::{Accolades, ClientMessage, LeaderboardEntry, Me, RoleView, ServerMessage, Topic},
  model::{
    Attendance, Location, Notification, PermissionLevel, Resource, RfidTag, Session, SessionRsvp,
    Settings, TeamMember, User,
  },
};

use crate::{device, platform::Socket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
  Connecting,
  Online,
  Offline,
}

pub type Table<T> = BTreeMap<String, T>;

pub static LINK: GlobalSignal<Link> = Signal::global(|| Link::Connecting);
pub static ME: GlobalSignal<Option<Me>> = Signal::global(|| None);
pub static SETTINGS: GlobalSignal<Option<Settings>> = Signal::global(|| None);
pub static LEADERBOARD: GlobalSignal<Vec<LeaderboardEntry>> = Signal::global(Vec::new);
pub static ACCOLADES: GlobalSignal<Option<Accolades>> = Signal::global(|| None);

trait Keyed {
  fn key(&self) -> String;
}

macro_rules! tables {
  ($($topic:ident => $store:ident: $ty:ty),* $(,)?) => {
    $(
      impl Keyed for $ty {
        fn key(&self) -> String {
          self.id.to_string()
        }
      }
    )*

    fn set_rows(topic: Topic, data: serde_json::Value, whole: bool) -> serde_json::Result<()> {
      match topic {
        $(Topic::$topic => {
          if whole {
            let rows: Vec<$ty> = serde_json::from_value(data)?;
            *$store.write() = rows.into_iter().map(|row| (row.key(), row)).collect();
          } else {
            let row: $ty = serde_json::from_value(data)?;
            $store.write().insert(row.key(), row);
          }
        })*
        _ => {}
      }
      Ok(())
    }

    fn remove_row(topic: Topic, id: &str) {
      match topic {
        $(Topic::$topic => {
          $store.write().remove(id);
        })*
        _ => {}
      }
    }

    fn clear_rows(topic: Topic) {
      match topic {
        $(Topic::$topic => $store.write().clear(),)*
        _ => {}
      }
    }
  };
}

pub static USERS: GlobalSignal<Table<User>> = Signal::global(BTreeMap::new);
pub static ROLES: GlobalSignal<Table<RoleView>> = Signal::global(BTreeMap::new);
pub static TEAM: GlobalSignal<Table<TeamMember>> = Signal::global(BTreeMap::new);
pub static LOCATIONS: GlobalSignal<Table<Location>> = Signal::global(BTreeMap::new);
pub static SESSIONS: GlobalSignal<Table<Session>> = Signal::global(BTreeMap::new);
pub static TAGS: GlobalSignal<Table<RfidTag>> = Signal::global(BTreeMap::new);
pub static ATTENDANCE: GlobalSignal<Table<Attendance>> = Signal::global(BTreeMap::new);
pub static RSVPS: GlobalSignal<Table<SessionRsvp>> = Signal::global(BTreeMap::new);
pub static NOTIFICATIONS: GlobalSignal<Table<Notification>> = Signal::global(BTreeMap::new);
pub static OPEN: GlobalSignal<Table<Attendance>> = Signal::global(BTreeMap::new);

tables! {
  Users => USERS: User,
  Roles => ROLES: RoleView,
  TeamMembers => TEAM: TeamMember,
  Locations => LOCATIONS: Location,
  Sessions => SESSIONS: Session,
  RfidTags => TAGS: RfidTag,
  Attendance => ATTENDANCE: Attendance,
  Rsvps => RSVPS: SessionRsvp,
  Notifications => NOTIFICATIONS: Notification,
}

fn single<T: DeserializeOwned>(data: serde_json::Value) -> serde_json::Result<T> {
  serde_json::from_value(data)
}

fn apply(topic: Topic, data: serde_json::Value, whole: bool) -> serde_json::Result<()> {
  match topic {
    Topic::Me => *ME.write() = Some(single(data)?),
    Topic::Settings => *SETTINGS.write() = Some(single(data)?),
    Topic::Leaderboard => *LEADERBOARD.write() = single(data)?,
    Topic::Accolades => *ACCOLADES.write() = Some(single(data)?),
    Topic::OpenAttendance if whole => {
      let rows: Vec<Attendance> = single(data)?;
      *OPEN.write() = rows.into_iter().map(|row| (row.key(), row)).collect();
    }
    Topic::OpenAttendance => {
      let row: Attendance = single(data)?;
      OPEN.write().insert(row.key(), row);
    }
    _ => set_rows(topic, data, whole)?,
  }
  Ok(())
}

fn forget(topic: Topic) {
  match topic {
    Topic::Me => {}
    Topic::Settings => *SETTINGS.write() = None,
    Topic::Leaderboard => LEADERBOARD.write().clear(),
    Topic::Accolades => *ACCOLADES.write() = None,
    Topic::OpenAttendance => OPEN.write().clear(),
    _ => clear_rows(topic),
  }
}

pub fn can(resource: Resource, level: PermissionLevel) -> bool {
  ME.read().as_ref().is_some_and(|me| me.can(resource, level))
}

pub fn signed_in() -> bool {
  device::DEVICE.read().token.is_some()
}

pub fn sign_in(token: String, me: Me) {
  device::update(|d| d.token = Some(token));
  *ME.write() = Some(me);
}

pub fn sign_out() {
  device::update(|d| d.token = None);
  *ME.write() = None;
  for topic in Topic::ALL {
    forget(topic);
  }
}

enum End {
  Lost,
  Refused,
}

async fn send(socket: &mut Socket, message: &ClientMessage) -> Result<(), End> {
  let text = serde_json::to_string(message).map_err(|_| End::Lost)?;
  socket.send(text).await.map_err(|_| End::Lost)
}

async fn sync(socket: &mut Socket, me: &Me, subscribed: &mut Vec<Topic>) -> Result<(), End> {
  for topic in Topic::ALL {
    let wanted = topic != Topic::Me && me.sees(topic);
    let has = subscribed.contains(&topic);
    if wanted && !has {
      send(socket, &ClientMessage::Subscribe { topic }).await?;
      subscribed.push(topic);
    } else if !wanted && has {
      subscribed.retain(|t| *t != topic);
      forget(topic);
    }
  }
  Ok(())
}

async fn changed(
  socket: &mut Socket,
  subscribed: &mut Vec<Topic>,
  topic: Topic,
  data: serde_json::Value,
  whole: bool,
) -> Result<(), End> {
  if let Err(error) = apply(topic, data, whole) {
    tracing::warn!(?topic, %error, "unreadable update");
  }
  if topic == Topic::Me {
    let me = ME.peek().clone();
    if let Some(me) = me {
      sync(socket, &me, subscribed).await?;
    }
  }
  Ok(())
}

async fn session(token: String) -> Result<(), End> {
  let mut socket = Socket::connect(&device::ws_url()).await.map_err(|_| End::Lost)?;
  send(&mut socket, &ClientMessage::Auth { token }).await?;
  let mut subscribed = vec![Topic::Me];
  loop {
    let text = socket.next().await.ok_or(End::Lost)?;
    let Ok(message) = serde_json::from_str::<ServerMessage>(&text) else { continue };
    match message {
      ServerMessage::Ready { me } => {
        *LINK.write() = Link::Online;
        sync(&mut socket, &me, &mut subscribed).await?;
        *ME.write() = Some(me);
      }
      ServerMessage::Error { topic: None, .. } if *LINK.peek() != Link::Online => {
        return Err(End::Refused);
      }
      ServerMessage::Error { .. } => {}
      ServerMessage::Snapshot { topic, data } => {
        changed(&mut socket, &mut subscribed, topic, data, true).await?
      }
      ServerMessage::Upsert { topic, data } => {
        changed(&mut socket, &mut subscribed, topic, data, false).await?
      }
      ServerMessage::Remove { topic, id } => {
        if topic == Topic::OpenAttendance {
          OPEN.write().remove(&id);
        } else {
          remove_row(topic, &id);
        }
      }
    }
  }
}

pub async fn run() {
  loop {
    let Some(token) = device::DEVICE.peek().token.clone() else { return };
    *LINK.write() = Link::Connecting;
    if let Err(End::Refused) = session(token).await {
      sign_out();
      return;
    }
    *LINK.write() = Link::Offline;
    crate::platform::sleep(Duration::from_secs(3)).await;
  }
}
