use axum::{
  Json,
  body::Bytes,
  extract::{Path, State},
  http::{HeaderMap, StatusCode, header},
};
use shared::{
  Timestamp, Uuid,
  api::{
    AttendanceInput, CheckRequest, CheckResult, Count, DiscordImport, DiscordImportResult,
    DiscordRole, ImportResult, LocationInput, MemberTypes, NewUser, NotificationInput,
    ReminderPreview, RfidTagInput, SessionInput, StatusUpdate, TokenInput, UserUpdate,
  },
  model::{
    Location, MemberType, Notification, NotificationStatus, PermissionLevel as Level, Resource,
    RfidTag, Session, Settings, TeamMember, TeamMemberInput, User,
  },
};

use super::{AppState, Caller, error::ApiError};
use crate::{
  discord,
  repo::{locations, logo, notifications, rfid_tags, sessions, team_members},
  service::{
    Error, attendance, checkin, found, imports, invalid, require, sessions as session_service,
    settings, topics::Event, users,
  },
};

type Reply<T> = Result<Json<T>, ApiError>;
type Done = Result<StatusCode, ApiError>;

const MAX_LOGO_BYTES: usize = 1024 * 1024;

fn count(n: u64) -> Json<Count> {
  Json(Count { count: n })
}

fn gone(deleted: bool, what: &'static str) -> Done {
  if deleted { Ok(StatusCode::NO_CONTENT) } else { Err(Error::NotFound(what).into()) }
}

pub async fn create_user(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(new): Json<NewUser>,
) -> Reply<User> {
  require(&me, Resource::Users, Level::Write)?;
  Ok(Json(users::create(&s.pool, new).await?))
}

pub async fn update_user(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
  Json(update): Json<UserUpdate>,
) -> Reply<User> {
  require(&me, Resource::Users, Level::Write)?;
  Ok(Json(users::update(&s.pool, id, update).await?))
}

pub async fn delete_user(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::Users, Level::Delete)?;
  users::delete(&s.pool, id).await?;
  Ok(StatusCode::NO_CONTENT)
}

fn optional(value: Option<&str>) -> Option<&str> {
  value.map(str::trim).filter(|v| !v.is_empty())
}

fn member_fields(input: &TeamMemberInput) -> team_members::Fields<'_> {
  team_members::Fields {
    first_name: input.first_name.trim(),
    last_name: input.last_name.trim(),
    member_type: input.member_type.unwrap_or_default(),
    display_name: optional(input.display_name.as_deref()),
    mobile_number: optional(input.mobile_number.as_deref()),
    discord_id: optional(input.discord_id.as_deref()),
    quick_pin: optional(input.quick_pin.as_deref()),
  }
}

fn named(input: &TeamMemberInput) -> Result<(), ApiError> {
  let has_name = [&input.first_name, &input.last_name].iter().any(|n| !n.trim().is_empty())
    || optional(input.display_name.as_deref()).is_some();
  if has_name { Ok(()) } else { Err(invalid("Give the team member a name").into()) }
}

pub async fn create_member(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<TeamMemberInput>,
) -> Reply<TeamMember> {
  require(&me, Resource::TeamMembers, Level::Write)?;
  named(&input)?;
  Ok(Json(team_members::create(&s.pool, Uuid::now_v7(), &member_fields(&input)).await?))
}

pub async fn update_member(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
  Json(input): Json<TeamMemberInput>,
) -> Reply<TeamMember> {
  require(&me, Resource::TeamMembers, Level::Write)?;
  named(&input)?;
  Ok(Json(found(team_members::update(&s.pool, id, &member_fields(&input)).await?, "Team member")?))
}

pub async fn delete_member(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::TeamMembers, Level::Delete)?;
  gone(team_members::delete(&s.pool, id).await?, "Team member")
}

pub async fn clear_members(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(types): Json<MemberTypes>,
) -> Reply<Count> {
  require(&me, Resource::TeamMembers, Level::Delete)?;
  let types =
    if types.member_types.is_empty() { MemberType::ALL.to_vec() } else { types.member_types };
  Ok(count(team_members::delete_by_types(&s.pool, &types).await?))
}

pub async fn import_members(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(member_type): Path<MemberType>,
  csv: String,
) -> Reply<ImportResult> {
  require(&me, Resource::TeamMembers, Level::Write)?;
  Ok(Json(imports::members(&s.pool, &csv, member_type).await?))
}

pub async fn create_tag(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<RfidTagInput>,
) -> Reply<RfidTag> {
  require(&me, Resource::RfidTags, Level::Write)?;
  let tag = input.tag.trim();
  if tag.is_empty() {
    return Err(invalid("The tag is empty").into());
  }
  Ok(Json(rfid_tags::create(&s.pool, Uuid::now_v7(), input.team_member_id, tag).await?))
}

pub async fn delete_tag(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::RfidTags, Level::Delete)?;
  gone(rfid_tags::delete(&s.pool, id).await?, "Tag")
}

pub async fn delete_member_tags(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Reply<Count> {
  require(&me, Resource::RfidTags, Level::Delete)?;
  Ok(count(rfid_tags::delete_for_member(&s.pool, id).await?))
}

fn location_name(input: &LocationInput) -> Result<&str, ApiError> {
  let name = input.name.trim();
  if name.is_empty() { Err(invalid("Give the location a name").into()) } else { Ok(name) }
}

pub async fn create_location(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<LocationInput>,
) -> Reply<Location> {
  require(&me, Resource::Locations, Level::Write)?;
  Ok(Json(locations::create(&s.pool, Uuid::now_v7(), location_name(&input)?).await?))
}

pub async fn rename_location(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
  Json(input): Json<LocationInput>,
) -> Reply<Location> {
  require(&me, Resource::Locations, Level::Write)?;
  Ok(Json(found(locations::rename(&s.pool, id, location_name(&input)?).await?, "Location")?))
}

pub async fn delete_location(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::Locations, Level::Delete)?;
  if locations::is_used(&s.pool, id).await? {
    return Err(Error::Conflict("Sessions use this location. Delete them first".into()).into());
  }
  gone(locations::delete(&s.pool, id).await?, "Location")
}

pub async fn clear_locations(State(s): State<AppState>, Caller(me): Caller) -> Reply<Count> {
  require(&me, Resource::Locations, Level::Delete)?;
  Ok(count(locations::delete_unused(&s.pool).await?))
}

pub async fn create_session(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<SessionInput>,
) -> Reply<Session> {
  require(&me, Resource::Sessions, Level::Write)?;
  Ok(Json(session_service::create(&s.pool, input, Timestamp::now()).await?))
}

pub async fn update_session(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
  Json(input): Json<SessionInput>,
) -> Reply<Session> {
  require(&me, Resource::Sessions, Level::Write)?;
  Ok(Json(session_service::update(&s.pool, id, input, Timestamp::now()).await?))
}

pub async fn delete_session(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::Sessions, Level::Delete)?;
  session_service::delete(&s.pool, id).await?;
  Ok(StatusCode::NO_CONTENT)
}

pub async fn clear_sessions(State(s): State<AppState>, Caller(me): Caller) -> Reply<Count> {
  require(&me, Resource::Sessions, Level::Delete)?;
  Ok(count(sessions::delete_all(&s.pool).await?))
}

pub async fn preview_session(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<SessionInput>,
) -> Reply<ReminderPreview> {
  require(&me, Resource::Sessions, Level::Read)?;
  Ok(Json(session_service::preview(&s.pool, &input, Timestamp::now()).await?))
}

pub async fn import_schedule(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(format): Path<String>,
  body: String,
) -> Reply<ImportResult> {
  require(&me, Resource::Sessions, Level::Write)?;
  let tz = imports::zone(&s.pool).await?;
  let planned = match format.as_str() {
    "csv" => imports::parse_schedule_csv(&body, &tz)?,
    "ics" => imports::parse_ics(&body, &tz)?,
    _ => return Err(invalid("Import a .csv or .ics file").into()),
  };
  Ok(Json(imports::schedule(&s.pool, planned).await?))
}

pub async fn check(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(request): Json<CheckRequest>,
) -> Reply<CheckResult> {
  require(&me, Resource::Attendance, Level::Write)?;
  Ok(Json(checkin::check(&s.pool, request, Timestamp::now()).await?))
}

pub async fn update_attendance(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
  Json(input): Json<AttendanceInput>,
) -> Reply<shared::model::Attendance> {
  require(&me, Resource::Attendance, Level::Write)?;
  Ok(Json(attendance::update(&s.pool, id, input).await?))
}

pub async fn delete_attendance(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::Attendance, Level::Delete)?;
  attendance::delete(&s.pool, id).await?;
  Ok(StatusCode::NO_CONTENT)
}

pub async fn clear_attendance(State(s): State<AppState>, Caller(me): Caller) -> Reply<Count> {
  require(&me, Resource::Attendance, Level::Delete)?;
  Ok(count(attendance::clear(&s.pool).await?))
}

pub async fn import_attendance(
  State(s): State<AppState>,
  Caller(me): Caller,
  csv: String,
) -> Reply<ImportResult> {
  require(&me, Resource::Attendance, Level::Write)?;
  Ok(Json(imports::attendance(&s.pool, &csv).await?))
}

pub async fn schedule_notification(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<NotificationInput>,
) -> Reply<Notification> {
  require(&me, Resource::Notifications, Level::Write)?;
  let new = notifications::New {
    kind: input.kind,
    session_id: input.session_id,
    team_member_id: input.team_member_id,
    scheduled_for: input.scheduled_for,
    status: NotificationStatus::Pending,
  };
  Ok(Json(notifications::schedule(&s.pool, Uuid::now_v7(), new).await?))
}

pub async fn set_notification_status(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
  Json(update): Json<StatusUpdate>,
) -> Reply<Notification> {
  require(&me, Resource::Notifications, Level::Write)?;
  Ok(Json(found(notifications::set_status(&s.pool, id, update.status).await?, "Notification")?))
}

pub async fn delete_notification(
  State(s): State<AppState>,
  Caller(me): Caller,
  Path(id): Path<Uuid>,
) -> Done {
  require(&me, Resource::Notifications, Level::Delete)?;
  gone(notifications::delete(&s.pool, id).await?, "Notification")
}

pub async fn clear_notifications(State(s): State<AppState>, Caller(me): Caller) -> Reply<Count> {
  require(&me, Resource::Notifications, Level::Delete)?;
  Ok(count(notifications::delete_all(&s.pool).await?))
}

pub async fn update_settings(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(new): Json<Settings>,
) -> Reply<Settings> {
  require(&me, Resource::Settings, Level::Write)?;
  Ok(Json(settings::update(&s.pool, new).await?))
}

pub async fn set_discord_token(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<TokenInput>,
) -> Done {
  require(&me, Resource::Settings, Level::Write)?;
  settings::set_discord_token(&s.pool, &input.token).await?;
  Ok(StatusCode::NO_CONTENT)
}

pub async fn set_logo(
  State(s): State<AppState>,
  Caller(me): Caller,
  headers: HeaderMap,
  data: Bytes,
) -> Done {
  require(&me, Resource::Settings, Level::Write)?;
  let content_type =
    headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
  if !content_type.starts_with("image/") {
    return Err(invalid("The logo has to be an image").into());
  }
  if data.is_empty() || data.len() > MAX_LOGO_BYTES {
    return Err(invalid("The logo has to be under 1 MB").into());
  }
  logo::set(&s.pool, &data, content_type).await?;
  Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_logo(State(s): State<AppState>, Caller(me): Caller) -> Done {
  require(&me, Resource::Settings, Level::Write)?;
  logo::delete(&s.pool).await?;
  Ok(StatusCode::NO_CONTENT)
}

pub async fn purge(State(s): State<AppState>, Caller(me): Caller) -> Done {
  require(&me, Resource::Settings, Level::Delete)?;
  settings::purge(&s.pool).await?;
  let _ = s.events.send(Event::Reset);
  Ok(StatusCode::NO_CONTENT)
}

pub async fn discord_roles(
  State(s): State<AppState>,
  Caller(me): Caller,
) -> Reply<Vec<DiscordRole>> {
  require(&me, Resource::Settings, Level::Write)?;
  Ok(Json(discord::admin::roles(&s.pool).await?))
}

pub async fn discord_import(
  State(s): State<AppState>,
  Caller(me): Caller,
  Json(input): Json<DiscordImport>,
) -> Reply<DiscordImportResult> {
  require(&me, Resource::TeamMembers, Level::Write)?;
  require(&me, Resource::Settings, Level::Read)?;
  Ok(Json(discord::admin::import_members(&s.pool, &input.role_id, input.member_type).await?))
}
