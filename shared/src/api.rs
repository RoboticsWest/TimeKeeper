use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::Timestamp;
use crate::model::{
  MemberType, NotificationKind, NotificationStatus, Permission, PermissionLevel, Resource, User,
};

pub const RESERVED_ADMIN: &str = "admin";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
  pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
  pub version: String,
  pub maintenance_mode: bool,
  pub maintenance_message: String,
  pub has_logo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
  pub username: String,
  pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
  pub token: String,
  pub me: Me,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
  pub user: User,
  pub permissions: Vec<Permission>,
}

impl Me {
  pub fn can(&self, resource: Resource, level: PermissionLevel) -> bool {
    self.permissions.iter().any(|p| p.resource == resource && p.level >= level)
  }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewUser {
  pub username: String,
  pub password: String,
  #[serde(default)]
  pub role_ids: Vec<i16>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserUpdate {
  pub username: Option<String>,
  pub password: Option<String>,
  pub role_ids: Option<Vec<i16>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleView {
  pub id: i16,
  pub name: String,
  pub description: Option<String>,
  pub is_super: bool,
  pub permissions: Vec<Permission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInput {
  pub start_time: Timestamp,
  pub end_time: Timestamp,
  pub location_id: Uuid,
  #[serde(default)]
  pub finished: bool,
  #[serde(default)]
  pub send_late_reminders: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderPreview {
  pub late_reminders: Vec<NotificationKind>,
  pub relative_day: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "by", content = "value", rename_all = "snake_case")]
pub enum CheckMethod {
  Tag(String),
  Pin(String),
  Member(Uuid),
  Admin(Uuid),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckRequest {
  pub method: CheckMethod,
  pub location_id: Option<Uuid>,
  #[serde(default)]
  pub debounce_secs: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum CheckResult {
  CheckedIn { team_member_id: Uuid, name: String, at: Timestamp },
  CheckedOut { team_member_id: Uuid, name: String, at: Timestamp, late: bool },
  TooSoon { team_member_id: Uuid, name: String, wait_secs: i64 },
  NoSession { team_member_id: Uuid, name: String },
  UnknownTag { tag: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceInput {
  pub session_id: Uuid,
  pub check_in_time: Timestamp,
  pub check_out_time: Option<Timestamp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RfidTagInput {
  pub team_member_id: Uuid,
  pub tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationInput {
  pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationInput {
  pub kind: NotificationKind,
  pub session_id: Uuid,
  pub team_member_id: Option<Uuid>,
  pub scheduled_for: Option<Timestamp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusUpdate {
  pub status: NotificationStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberTypes {
  pub member_types: Vec<MemberType>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenInput {
  pub token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
  pub count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ImportResult {
  pub imported: u64,
  pub skipped: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscordRole {
  pub id: String,
  pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscordImport {
  pub role_id: String,
  pub member_type: MemberType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DiscordImportResult {
  pub imported: u64,
  pub linked: u64,
  pub already_linked: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Hours {
  pub regular_secs: f64,
  pub overtime_secs: f64,
}

impl Hours {
  #[allow(clippy::cast_precision_loss)]
  pub fn of(
    row: &crate::model::Attendance,
    session: &crate::model::Session,
    now: crate::Timestamp,
  ) -> Self {
    let check_in = row.check_in_time.as_secs();
    let check_out = row.check_out_time.unwrap_or(now).as_secs();
    if check_out <= check_in {
      return Self::default();
    }
    let regular = (check_out.min(session.end_time.as_secs())
      - check_in.max(session.start_time.as_secs()))
    .max(0);
    Self { regular_secs: regular as f64, overtime_secs: (check_out - check_in - regular) as f64 }
  }

  pub fn add(&mut self, more: Self) {
    self.regular_secs += more.regular_secs;
    self.overtime_secs += more.overtime_secs;
  }

  pub fn total_secs(self) -> f64 {
    self.regular_secs + self.overtime_secs
  }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeaderboardEntry {
  pub team_member_id: Uuid,
  pub name: String,
  pub member_type: MemberType,
  pub active_session: Hours,
  pub this_week: Hours,
  pub all_time: Hours,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Achievement {
  pub key: String,
  pub emoji: String,
  pub name: String,
  pub how: String,
  pub hidden: bool,
  pub holders: u32,
  pub total_members: u32,
}

impl Achievement {
  pub fn rarity_pct(&self) -> f64 {
    if self.total_members == 0 {
      return 0.0;
    }
    f64::from(self.holders) * 100.0 / f64::from(self.total_members)
  }

  pub fn rarity(&self) -> &'static str {
    if self.total_members == 0 {
      return "Unrated";
    }
    match self.rarity_pct() {
      p if p <= 0.0 => "Unclaimed",
      p if p < 10.0 => "Legendary",
      p if p < 25.0 => "Rare",
      p if p < 50.0 => "Uncommon",
      p if p < 90.0 => "Common",
      _ => "Everyone",
    }
  }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberStats {
  pub team_member_id: Uuid,
  pub name: String,
  pub member_type: MemberType,
  pub title: String,
  pub title_reason: String,
  pub earned: Vec<String>,
  pub total_secs: f64,
  pub this_week_secs: f64,
  pub overtime_secs: f64,
  pub sessions_attended: u32,
  pub sessions_possible: u32,
  pub forgot_checkout: u32,
  pub longest_stint_secs: Option<i64>,
  pub avg_check_in_minutes: Option<i64>,
  pub avg_check_out_minutes: Option<i64>,
  pub latest_check_out_minutes: Option<i64>,
  pub rank: Option<(u32, u32)>,
  pub group_rank: Option<(u32, u32)>,
  pub member_since: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Accolades {
  pub achievements: Vec<Achievement>,
  pub members: Vec<MemberStats>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
  Me,
  Users,
  Roles,
  TeamMembers,
  Locations,
  Sessions,
  RfidTags,
  Attendance,
  OpenAttendance,
  Rsvps,
  Notifications,
  Settings,
  Leaderboard,
  Accolades,
}

impl Topic {
  pub const ALL: [Self; 14] = [
    Self::Me,
    Self::Users,
    Self::Roles,
    Self::TeamMembers,
    Self::Locations,
    Self::Sessions,
    Self::RfidTags,
    Self::Attendance,
    Self::OpenAttendance,
    Self::Rsvps,
    Self::Notifications,
    Self::Settings,
    Self::Leaderboard,
    Self::Accolades,
  ];

  pub fn resource(self) -> Option<Resource> {
    Some(match self {
      Self::Me => return None,
      Self::Users | Self::Roles => Resource::Users,
      Self::TeamMembers => Resource::TeamMembers,
      Self::Locations => Resource::Locations,
      Self::Sessions => Resource::Sessions,
      Self::RfidTags => Resource::RfidTags,
      Self::Attendance | Self::OpenAttendance => Resource::Attendance,
      Self::Rsvps => Resource::SessionRsvps,
      Self::Notifications => Resource::Notifications,
      Self::Settings => Resource::Settings,
      Self::Leaderboard | Self::Accolades => Resource::Statistics,
    })
  }

  pub fn is_single(self) -> bool {
    matches!(self, Self::Me | Self::Settings | Self::Leaderboard | Self::Accolades)
  }
}

impl Me {
  pub fn sees(&self, topic: Topic) -> bool {
    topic.resource().is_none_or(|resource| self.can(resource, PermissionLevel::Read))
  }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
  Auth { token: String },
  Subscribe { topic: Topic },
  Unsubscribe { topic: Topic },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
  Ready { me: Me },
  Snapshot { topic: Topic, data: Value },
  Upsert { topic: Topic, data: Value },
  Remove { topic: Topic, id: String },
  Error { topic: Option<Topic>, message: String },
}
