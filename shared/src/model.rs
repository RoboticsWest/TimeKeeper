use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::Timestamp;

macro_rules! db_enum {
  ($name:ident, $pg:literal, [$($variant:ident = $text:literal),+ $(,)?]) => {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    #[cfg_attr(feature = "sqlx", derive(sqlx::Type))]
    #[cfg_attr(feature = "sqlx", sqlx(type_name = $pg, rename_all = "snake_case"))]
    pub enum $name {
      $($variant),+
    }

    impl $name {
      pub const ALL: &[Self] = &[$(Self::$variant),+];

      pub fn as_str(self) -> &'static str {
        match self {
          $(Self::$variant => $text),+
        }
      }
    }

    impl std::str::FromStr for $name {
      type Err = UnknownValue;
      fn from_str(text: &str) -> Result<Self, UnknownValue> {
        match text {
          $($text => Ok(Self::$variant),)+
          _ => Err(UnknownValue(text.to_owned())),
        }
      }
    }

    impl std::fmt::Display for $name {
      fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
      }
    }
  };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownValue(pub String);

impl std::fmt::Display for UnknownValue {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "unknown value {:?}", self.0)
  }
}

impl std::error::Error for UnknownValue {}

db_enum!(PermissionLevel, "permission_level", [Read = "read", Write = "write", Delete = "delete"]);

db_enum!(
  Resource,
  "resource",
  [
    Attendance = "attendance",
    Locations = "locations",
    Notifications = "notifications",
    RfidTags = "rfid_tags",
    SessionRsvps = "session_rsvps",
    Sessions = "sessions",
    Settings = "settings",
    Statistics = "statistics",
    TeamMembers = "team_members",
    Users = "users",
  ]
);

db_enum!(MemberType, "member_type", [Student = "student", Mentor = "mentor"]);

#[allow(clippy::derivable_impls)]
impl Default for MemberType {
  fn default() -> Self {
    Self::Student
  }
}
db_enum!(CheckoutKind, "checkout_kind", [Manual = "manual", Auto = "auto"]);
db_enum!(
  CheckoutSource,
  "checkout_source",
  [Kiosk = "kiosk", Rfid = "rfid", Discord = "discord", Admin = "admin", Auto = "auto",]
);
db_enum!(RsvpStatus, "rsvp_status", [Going = "going", NotGoing = "not_going"]);
db_enum!(
  NotificationKind,
  "notification_kind",
  [
    SessionStartReminder = "session_start_reminder",
    SessionEndReminder = "session_end_reminder",
    Overtime = "overtime",
    AutoCheckout = "auto_checkout",
  ]
);
db_enum!(
  NotificationStatus,
  "notification_status",
  [
    Pending = "pending",
    Sent = "sent",
    Skipped = "skipped",
    Cancelled = "cancelled",
    Failed = "failed",
  ]
);

/// A login such as admin or kiosk. Not a team member
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct User {
  pub id: Uuid,
  pub username: String,
  pub role_ids: Vec<i16>,
  pub created_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Role {
  pub id: i16,
  pub name: String,
  pub description: Option<String>,
  pub is_super: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Permission {
  pub resource: Resource,
  pub level: PermissionLevel,
}

/// A student or mentor who checks in. Not a login
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct TeamMember {
  pub id: Uuid,
  pub first_name: String,
  pub last_name: String,
  pub member_type: MemberType,
  pub display_name: Option<String>,
  pub mobile_number: Option<String>,
  pub discord_id: Option<String>,
  /// Only sent to logins that can edit team members
  pub quick_pin: Option<String>,
  pub joined_at: Option<Timestamp>,
  pub overtime_warnings: i32,
}

impl TeamMember {
  pub fn name(&self) -> String {
    match self.display_name.as_deref().filter(|name| !name.trim().is_empty()) {
      Some(name) => name.to_owned(),
      None => format!("{} {}", self.first_name, self.last_name),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TeamMemberInput {
  pub first_name: String,
  pub last_name: String,
  pub member_type: Option<MemberType>,
  pub display_name: Option<String>,
  pub mobile_number: Option<String>,
  pub discord_id: Option<String>,
  pub quick_pin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Location {
  pub id: Uuid,
  pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Session {
  pub id: Uuid,
  pub start_time: Timestamp,
  pub end_time: Timestamp,
  pub location_id: Uuid,
  pub finished: bool,
  pub actual_start_time: Option<Timestamp>,
  pub actual_end_time: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct RfidTag {
  pub id: Uuid,
  pub team_member_id: Uuid,
  pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Attendance {
  pub id: Uuid,
  pub team_member_id: Uuid,
  pub session_id: Uuid,
  pub check_in_time: Timestamp,
  pub check_out_time: Option<Timestamp>,
  pub checkout_kind: Option<CheckoutKind>,
  pub checkout_source: Option<CheckoutSource>,
  pub checked_out_late: bool,
}

impl Attendance {
  pub fn is_open(&self) -> bool {
    self.check_out_time.is_none()
  }

  pub fn last_activity(&self) -> Timestamp {
    self.check_out_time.unwrap_or(self.check_in_time)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkout {
  pub at: Timestamp,
  pub kind: CheckoutKind,
  pub source: CheckoutSource,
  pub late: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct SessionRsvp {
  pub id: Uuid,
  pub session_id: Uuid,
  pub team_member_id: Uuid,
  pub status: RsvpStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Notification {
  pub id: Uuid,
  pub kind: NotificationKind,
  pub session_id: Uuid,
  pub team_member_id: Option<Uuid>,
  pub discord_message_id: Option<String>,
  pub scheduled_for: Option<Timestamp>,
  pub sent_at: Option<Timestamp>,
  pub status: NotificationStatus,
}

impl Notification {
  pub fn is_due(&self, now: Timestamp) -> bool {
    self.status == NotificationStatus::Pending && self.scheduled_for.is_none_or(|due| due <= now)
  }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
pub struct Settings {
  pub timezone: String,
  pub check_in_window_secs: i64,
  pub auto_checkout_after_secs: i64,
  pub quick_pin_enabled: bool,
  pub maintenance_mode: bool,
  pub maintenance_message: String,
  pub leaderboard_show_overtime: bool,
  pub leaderboard_member_types: Vec<MemberType>,
  pub discord_enabled: bool,
  pub discord_bot_token_set: bool,
  pub discord_guild_id: String,
  pub discord_announcement_channel_id: String,
  pub discord_notification_channel_id: String,
  pub discord_self_link_enabled: bool,
  pub discord_name_sync_enabled: bool,
  pub discord_checkout_enabled: bool,
  pub discord_rsvp_reactions_enabled: bool,
  pub discord_start_reminder_mins: i64,
  pub discord_start_reminder_message: String,
  pub discord_auto_delete_start_reminder: bool,
  pub discord_end_reminder_mins: i64,
  pub discord_end_reminder_message: String,
  pub discord_auto_delete_end_reminder: bool,
  pub discord_overtime_dm_enabled: bool,
  pub discord_overtime_dm_mins: i64,
  pub discord_overtime_dm_message: String,
  pub discord_auto_checkout_dm_enabled: bool,
  pub discord_auto_checkout_dm_message: String,
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn enums_round_trip_as_snake_case() {
    for kind in NotificationKind::ALL {
      let json = serde_json::to_string(kind).expect("serialises");
      assert_eq!(json, format!("\"{}\"", kind.as_str()));
      assert_eq!(kind.as_str().parse::<NotificationKind>(), Ok(*kind));
    }
    assert!("nope".parse::<MemberType>().is_err());
  }

  #[test]
  fn permission_levels_are_ordered() {
    assert!(PermissionLevel::Read < PermissionLevel::Write);
    assert!(PermissionLevel::Write < PermissionLevel::Delete);
  }

  #[test]
  fn member_name_prefers_display_name() {
    let mut member = TeamMember {
      id: Uuid::nil(),
      first_name: "Ada".into(),
      last_name: "Lovelace".into(),
      member_type: MemberType::Student,
      display_name: Some("  ".into()),
      mobile_number: None,
      discord_id: None,
      quick_pin: None,
      joined_at: None,
      overtime_warnings: 0,
    };
    assert_eq!(member.name(), "Ada Lovelace");
    member.display_name = Some("Countess".into());
    assert_eq!(member.name(), "Countess");
  }
}
