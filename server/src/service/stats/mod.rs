pub mod achievements;
pub mod profile;

use std::collections::HashMap;

use jiff::tz::TimeZone;
use shared::{
  Timestamp, Uuid,
  api::{Accolades, Achievement, Hours, LeaderboardEntry, MemberStats},
  model::{Attendance, MemberType, Session, Settings, TeamMember},
};
use sqlx::PgPool;

use self::profile::{MemberProfile, ProfileInput};
use crate::{
  repo::{attendance, sessions, settings, team_members},
  time,
};

const WEEK: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

pub struct Data {
  pub sessions: Vec<Session>,
  pub members: Vec<TeamMember>,
  pub rows: Vec<Attendance>,
  pub settings: Settings,
}

impl Data {
  pub async fn load(pool: &PgPool) -> anyhow::Result<Self> {
    Ok(Self {
      sessions: sessions::list(pool).await?,
      members: team_members::list(pool).await?,
      rows: attendance::list(pool).await?,
      settings: settings::get(pool).await?,
    })
  }

  pub fn tz(&self) -> TimeZone {
    time::zone(&self.settings.timezone)
  }
}

fn merged(hours: Hours) -> Hours {
  Hours { regular_secs: hours.total_secs(), overtime_secs: 0.0 }
}

pub fn leaderboard(
  data: &Data,
  member_types: &[MemberType],
  now: Timestamp,
) -> Vec<LeaderboardEntry> {
  let sessions: HashMap<Uuid, &Session> = data.sessions.iter().map(|s| (s.id, s)).collect();
  let week_start = time::week_start(now, &data.tz());
  let week_end = week_start + WEEK;
  let mut totals: HashMap<Uuid, [Hours; 3]> = HashMap::new();
  for row in &data.rows {
    let Some(session) = sessions.get(&row.session_id) else { continue };
    let worked = Hours::of(row, session, now);
    let [active, week, all] = totals.entry(row.team_member_id).or_default();
    all.add(worked);
    if session.start_time >= week_start && session.start_time < week_end {
      week.add(worked);
    }
    if !session.finished {
      active.add(worked);
    }
  }
  let show_overtime = data.settings.leaderboard_show_overtime;
  let mut entries: Vec<LeaderboardEntry> = data
    .members
    .iter()
    .filter(|m| member_types.is_empty() || member_types.contains(&m.member_type))
    .filter_map(|m| {
      let [active, week, all] = totals.get(&m.id).copied()?;
      let shown = |h| if show_overtime { h } else { merged(h) };
      Some(LeaderboardEntry {
        team_member_id: m.id,
        name: m.name(),
        member_type: m.member_type,
        active_session: shown(active),
        this_week: shown(week),
        all_time: shown(all),
      })
    })
    .collect();
  entries.sort_by(|a, b| b.all_time.total_secs().total_cmp(&a.all_time.total_secs()));
  entries
}

pub fn default_leaderboard(data: &Data, now: Timestamp) -> Vec<LeaderboardEntry> {
  leaderboard(data, &data.settings.leaderboard_member_types, now)
}

pub struct Snapshot {
  pub profiles: HashMap<Uuid, MemberProfile>,
  pub member_since: HashMap<Uuid, Timestamp>,
  pub active_members: usize,
}

fn rank(ids: &[Uuid], id: Uuid) -> Option<(usize, usize)> {
  ids.iter().position(|i| *i == id).map(|i| (i + 1, ids.len()))
}

pub fn snapshot(data: &Data, now: Timestamp) -> Snapshot {
  let tz = data.tz();
  let entries = leaderboard(data, &[], now);
  let ranked: Vec<Uuid> = entries.iter().map(|e| e.team_member_id).collect();
  let mut by_member: HashMap<Uuid, Vec<&Attendance>> = HashMap::new();
  for row in &data.rows {
    by_member.entry(row.team_member_id).or_default().push(row);
  }
  let mut profiles = HashMap::new();
  let mut member_since = HashMap::new();
  for member in &data.members {
    let entry = entries.iter().find(|e| e.team_member_id == member.id);
    let group: Vec<Uuid> = entries
      .iter()
      .filter(|e| e.member_type == member.member_type)
      .map(|e| e.team_member_id)
      .collect();
    let rows = by_member.get(&member.id).map(Vec::as_slice).unwrap_or_default();
    let input = ProfileInput {
      member_type: member.member_type,
      rows,
      sessions: &data.sessions,
      overtime_warnings: member.overtime_warnings,
      tz: &tz,
      now,
      total_secs: entry.map_or(0.0, |e| e.all_time.total_secs()),
      this_week_secs: entry.map_or(0.0, |e| e.this_week.total_secs()),
      active_secs: entry.map_or(0.0, |e| e.active_session.total_secs()),
      global_rank: rank(&ranked, member.id),
      group_rank: rank(&group, member.id),
    };
    profiles.insert(member.id, profile::build(&input));
    let first = rows.iter().map(|r| r.check_in_time).min();
    if let Some(since) = member.joined_at.or(first) {
      member_since.insert(member.id, since);
    }
  }
  Snapshot { profiles, member_since, active_members: by_member.len() }
}

fn count(n: usize) -> u32 {
  u32::try_from(n).unwrap_or(u32::MAX)
}

pub fn catalogue(snapshot: &Snapshot) -> Vec<Achievement> {
  achievements::ACHIEVEMENTS
    .iter()
    .map(|a| Achievement {
      key: a.key.into(),
      emoji: a.emoji.into(),
      name: a.name.into(),
      how: a.how.into(),
      hidden: a.hidden,
      holders: count(snapshot.profiles.values().filter(|p| (a.check)(p)).count()),
      total_members: count(snapshot.active_members),
    })
    .collect()
}

pub fn member_stats(member: &TeamMember, snapshot: &Snapshot) -> Option<MemberStats> {
  let p = snapshot.profiles.get(&member.id)?;
  let title = achievements::title_for(p);
  let ranked = |r: Option<(usize, usize)>| r.map(|(position, of)| (count(position), count(of)));
  Some(MemberStats {
    team_member_id: member.id,
    name: member.name(),
    member_type: member.member_type,
    title: title.name.into(),
    title_reason: title.reason.into(),
    earned: achievements::earned(p).iter().map(|a| a.key.to_owned()).collect(),
    total_secs: p.total_secs,
    this_week_secs: p.this_week_secs,
    overtime_secs: p.overtime_secs,
    sessions_attended: count(p.sessions_attended),
    sessions_possible: count(p.sessions_possible),
    forgot_checkout: count(p.forgot_checkout),
    longest_stint_secs: p.longest_stint_secs,
    avg_check_in_minutes: p.avg_check_in_minutes,
    avg_check_out_minutes: p.avg_check_out_minutes,
    latest_check_out_minutes: p.latest_check_out_minutes,
    rank: ranked(p.global_rank),
    group_rank: ranked(p.group_rank),
    member_since: snapshot.member_since.get(&member.id).copied(),
  })
}

pub fn accolades(data: &Data, now: Timestamp) -> Accolades {
  let snapshot = snapshot(data, now);
  let mut members: Vec<MemberStats> =
    data.members.iter().filter_map(|m| member_stats(m, &snapshot)).collect();
  members.sort_by(|a, b| {
    b.earned
      .len()
      .cmp(&a.earned.len())
      .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
  });
  Accolades { achievements: catalogue(&snapshot), members }
}

#[cfg(test)]
mod tests {
  use shared::model::{CheckoutKind, CheckoutSource};

  use super::*;

  fn at(text: &str) -> Timestamp {
    text.parse().expect("timestamp")
  }

  fn member(first: &str, member_type: MemberType) -> TeamMember {
    TeamMember {
      id: Uuid::now_v7(),
      first_name: first.into(),
      last_name: "Test".into(),
      member_type,
      display_name: None,
      mobile_number: None,
      discord_id: None,
      quick_pin: None,
      joined_at: None,
      overtime_warnings: 0,
    }
  }

  fn row(
    member: &TeamMember,
    session: &Session,
    check_in: &str,
    check_out: Option<&str>,
  ) -> Attendance {
    Attendance {
      id: Uuid::now_v7(),
      team_member_id: member.id,
      session_id: session.id,
      check_in_time: at(check_in),
      check_out_time: check_out.map(at),
      checkout_kind: check_out.map(|_| CheckoutKind::Manual),
      checkout_source: check_out.map(|_| CheckoutSource::Rfid),
      checked_out_late: false,
    }
  }

  fn data(
    settings: Settings,
    members: Vec<TeamMember>,
    sessions: Vec<Session>,
    rows: Vec<Attendance>,
  ) -> Data {
    Data { sessions, members, rows, settings }
  }

  fn settings() -> Settings {
    serde_json::from_value(serde_json::json!({
      "timezone": "UTC", "check_in_window_secs": 0, "auto_checkout_after_secs": 0,
      "quick_pin_enabled": false, "maintenance_mode": false, "maintenance_message": "",
      "leaderboard_show_overtime": true, "leaderboard_member_types": [],
      "discord_enabled": false, "discord_bot_token_set": false, "discord_guild_id": "",
      "discord_announcement_channel_id": "", "discord_notification_channel_id": "",
      "discord_self_link_enabled": false, "discord_name_sync_enabled": false,
      "discord_checkout_enabled": false, "discord_rsvp_reactions_enabled": false,
      "discord_start_reminder_mins": 0, "discord_start_reminder_message": "",
      "discord_auto_delete_start_reminder": false, "discord_end_reminder_mins": 0,
      "discord_end_reminder_message": "", "discord_auto_delete_end_reminder": false,
      "discord_overtime_dm_enabled": false, "discord_overtime_dm_mins": 0,
      "discord_overtime_dm_message": "", "discord_auto_checkout_dm_enabled": false,
      "discord_auto_checkout_dm_message": ""
    }))
    .expect("settings")
  }

  fn session(start: &str, end: &str, finished: bool) -> Session {
    Session {
      id: Uuid::now_v7(),
      start_time: at(start),
      end_time: at(end),
      location_id: Uuid::nil(),
      finished,
      actual_start_time: None,
      actual_end_time: None,
    }
  }

  #[test]
  fn hours_split_into_scheduled_and_overtime() {
    let ada = member("Ada", MemberType::Student);
    let charles = member("Charles", MemberType::Mentor);
    let done = session("2026-12-14T01:00:00Z", "2026-12-14T03:00:00Z", true);
    let live = session("2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z", false);
    let rows = vec![
      row(&ada, &done, "2026-12-14T00:30:00Z", Some("2026-12-14T03:30:00Z")),
      row(&charles, &live, "2026-12-18T01:00:00Z", None),
    ];
    let mut data = data(settings(), vec![ada.clone(), charles.clone()], vec![done, live], rows);
    let now = at("2026-12-18T02:00:00Z");
    let board = leaderboard(&data, &[], now);
    assert_eq!(board[0].team_member_id, ada.id, "most hours first");
    assert_eq!(board[0].all_time, Hours { regular_secs: 7200.0, overtime_secs: 3600.0 });
    assert_eq!(board[0].this_week, board[0].all_time);
    assert_eq!(board[0].active_session, Hours::default());
    assert_eq!(board[1].active_session.total_secs(), 3600.0, "an open check-in counts until now");
    assert_eq!(leaderboard(&data, &[MemberType::Mentor], now).len(), 1);
    data.settings.leaderboard_show_overtime = false;
    assert_eq!(leaderboard(&data, &[], now)[0].all_time.overtime_secs, 0.0);
    let ada_stats = accolades(&data, now).members.into_iter().find(|m| m.team_member_id == ada.id);
    let ada_stats = ada_stats.expect("ranked");
    assert_eq!(ada_stats.rank, Some((1, 2)));
    assert_eq!(ada_stats.group_rank, Some((1, 1)));
    assert!(ada_stats.earned.contains(&"first_steps".to_owned()));
    assert_eq!(ada_stats.member_since, Some(at("2026-12-14T00:30:00Z")));
  }

  #[test]
  fn an_auto_checkout_counts_as_forgetting() {
    let ada = member("Ada", MemberType::Student);
    let s = session("2026-12-14T01:00:00Z", "2026-12-14T03:00:00Z", true);
    let mut forgot = row(&ada, &s, "2026-12-14T01:00:00Z", Some("2026-12-14T03:00:00Z"));
    forgot.checkout_kind = Some(CheckoutKind::Auto);
    forgot.checkout_source = Some(CheckoutSource::Auto);
    let data = data(settings(), vec![ada.clone()], vec![s], vec![forgot]);
    let snap = snapshot(&data, at("2026-12-15T00:00:00Z"));
    let p = &snap.profiles[&ada.id];
    assert_eq!((p.forgot_checkout, p.forgot_checkout_streak, p.attendance_streak), (1, 1, 1));
    let left_lights = catalogue(&snap).into_iter().find(|a| a.key == "forgot_1").expect("exists");
    assert_eq!((left_lights.holders, left_lights.total_members), (1, 1));
  }
}
