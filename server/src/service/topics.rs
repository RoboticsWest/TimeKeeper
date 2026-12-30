use serde::{Deserialize, Serialize};
use serde_json::{Value, to_value};
use shared::{
  Timestamp, Uuid,
  api::{Me, RoleView, ServerMessage, Topic},
  model::{PermissionLevel, Resource, TeamMember},
};
use sqlx::PgPool;

use super::{Error, Result, stats};
use crate::repo::{
  attendance, locations, notifications, rfid_tags, roles, rsvps, sessions, settings, team_members,
  users,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Op {
  Insert,
  Update,
  Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
  pub table: String,
  pub op: Op,
  pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
  Changed(Change),
  Reset,
}

pub fn allowed(me: &Me, topic: Topic) -> bool {
  me.sees(topic)
}

pub fn affected_by(topic: Topic, table: &str) -> bool {
  let tables: &[&str] = match topic {
    Topic::Me => &["users", "roles"],
    Topic::Users => &["users"],
    Topic::Roles => &["roles"],
    Topic::TeamMembers => &["team_members"],
    Topic::Locations => &["locations"],
    Topic::Sessions => &["sessions"],
    Topic::RfidTags => &["rfid_tags"],
    Topic::Attendance | Topic::OpenAttendance => &["attendance"],
    Topic::Rsvps => &["session_rsvps"],
    Topic::Notifications => &["notifications"],
    Topic::Settings => &["settings", "logo"],
    Topic::Leaderboard | Topic::Accolades => {
      &["attendance", "sessions", "team_members", "settings"]
    }
  };
  tables.contains(&table)
}

fn json(value: impl Serialize) -> Result<Value> {
  to_value(value).map_err(|e| Error::Internal(e.into()))
}

fn member_for(me: &Me, mut member: TeamMember) -> TeamMember {
  if !me.can(Resource::TeamMembers, PermissionLevel::Write) {
    member.quick_pin = None;
  }
  member
}

async fn role_view(pool: &PgPool, role: shared::model::Role) -> Result<RoleView> {
  let permissions = roles::permissions(pool, role.id).await?;
  Ok(RoleView {
    id: role.id,
    name: role.name,
    description: role.description,
    is_super: role.is_super,
    permissions,
  })
}

pub async fn snapshot(pool: &PgPool, me: &Me, topic: Topic) -> Result<Value> {
  if !allowed(me, topic) {
    return Err(Error::Forbidden);
  }
  match topic {
    Topic::Me => json(me),
    Topic::Users => json(users::list(pool).await?),
    Topic::Roles => {
      let mut views = Vec::new();
      for role in roles::list(pool).await? {
        views.push(role_view(pool, role).await?);
      }
      json(views)
    }
    Topic::TeamMembers => {
      let members: Vec<TeamMember> =
        team_members::list(pool).await?.into_iter().map(|m| member_for(me, m)).collect();
      json(members)
    }
    Topic::Locations => json(locations::list(pool).await?),
    Topic::Sessions => json(sessions::list(pool).await?),
    Topic::RfidTags => json(rfid_tags::list(pool).await?),
    Topic::Attendance => json(attendance::list(pool).await?),
    Topic::OpenAttendance => json(attendance::open(pool).await?),
    Topic::Rsvps => json(rsvps::list(pool).await?),
    Topic::Notifications => json(notifications::list(pool).await?),
    Topic::Settings => json(settings::get(pool).await?),
    Topic::Leaderboard => {
      json(stats::default_leaderboard(&stats::Data::load(pool).await?, Timestamp::now()))
    }
    Topic::Accolades => json(stats::accolades(&stats::Data::load(pool).await?, Timestamp::now())),
  }
}

fn upsert(topic: Topic, data: Option<impl Serialize>, id: &str) -> Result<ServerMessage> {
  Ok(match data {
    Some(data) => ServerMessage::Upsert { topic, data: json(data)? },
    None => ServerMessage::Remove { topic, id: id.to_owned() },
  })
}

pub async fn update(
  pool: &PgPool,
  me: &Me,
  topic: Topic,
  change: &Change,
) -> Result<ServerMessage> {
  if topic.is_single() {
    return Ok(ServerMessage::Snapshot { topic, data: snapshot(pool, me, topic).await? });
  }
  let id = change.id.as_str();
  if change.op == Op::Delete {
    return Ok(ServerMessage::Remove { topic, id: id.to_owned() });
  }
  if topic == Topic::Roles {
    let role_id: i16 = id.parse().map_err(|_| Error::NotFound("Role"))?;
    let role = roles::list(pool).await?.into_iter().find(|r| r.id == role_id);
    let view = match role {
      Some(role) => Some(role_view(pool, role).await?),
      None => None,
    };
    return upsert(topic, view, id);
  }
  let uuid: Uuid = id.parse().map_err(|_| Error::NotFound("Record"))?;
  match topic {
    Topic::Users => upsert(topic, users::get(pool, uuid).await?, id),
    Topic::TeamMembers => {
      upsert(topic, team_members::get(pool, uuid).await?.map(|m| member_for(me, m)), id)
    }
    Topic::Locations => upsert(topic, locations::get(pool, uuid).await?, id),
    Topic::Sessions => upsert(topic, sessions::get(pool, uuid).await?, id),
    Topic::RfidTags => upsert(topic, rfid_tags::get(pool, uuid).await?, id),
    Topic::Attendance => upsert(topic, attendance::get(pool, uuid).await?, id),
    Topic::OpenAttendance => {
      upsert(topic, attendance::get(pool, uuid).await?.filter(|a| a.is_open()), id)
    }
    Topic::Rsvps => upsert(topic, rsvps::get(pool, uuid).await?, id),
    Topic::Notifications => upsert(topic, notifications::get(pool, uuid).await?, id),
    Topic::Me | Topic::Roles | Topic::Settings | Topic::Leaderboard | Topic::Accolades => {
      Err(Error::Internal(anyhow::anyhow!("{topic:?} is handled above")))
    }
  }
}
