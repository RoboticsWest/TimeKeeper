use std::collections::{HashMap, HashSet};

use jiff::tz::TimeZone;
use shared::{
  Timestamp, Uuid,
  model::{Attendance, CheckoutKind, CheckoutSource, MemberType, Session},
};

use crate::time;

const SMALL_HOURS_END: i64 = 4 * 60;

#[derive(Debug, Clone, Default)]
pub struct MemberProfile {
  pub member_type: MemberType,
  pub sessions_attended: usize,
  pub sessions_possible: usize,
  pub total_secs: f64,
  pub overtime_secs: f64,
  pub this_week_secs: f64,
  pub active_secs: f64,
  pub forgot_checkout: usize,
  pub forgot_checkout_streak: usize,
  pub attendance_streak: usize,
  pub longest_stint_secs: Option<i64>,
  pub shortest_stint_secs: Option<i64>,
  pub avg_check_in_minutes: Option<i64>,
  pub avg_check_out_minutes: Option<i64>,
  pub earliest_check_in_minutes: Option<i64>,
  pub latest_check_out_minutes: Option<i64>,
  pub check_in_spread_minutes: Option<i64>,
  pub early_arrivals: usize,
  pub late_stays: usize,
  pub discord_checkouts: usize,
  pub kiosk_checkouts: usize,
  pub overtime_warnings: usize,
  pub lifetime_check_ins: usize,
  pub after_midnight_checkouts: usize,
  pub weekend_sessions: usize,
  pub distinct_locations: usize,
  pub days_since_first: Option<i64>,
  pub global_rank: Option<(usize, usize)>,
  pub group_rank: Option<(usize, usize)>,
  pub currently_checked_in: bool,
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
impl MemberProfile {
  pub fn overtime_pct(&self) -> i64 {
    if self.total_secs <= 0.0 {
      return 0;
    }
    ((self.overtime_secs * 100.0 / self.total_secs).round() as i64).clamp(0, 100)
  }

  pub fn attendance_pct(&self) -> i64 {
    if self.sessions_possible == 0 {
      return 0;
    }
    (self.sessions_attended.min(self.sessions_possible) * 100 / self.sessions_possible) as i64
  }

  pub fn forgot_pct(&self) -> i64 {
    if self.sessions_attended == 0 {
      return 0;
    }
    (self.forgot_checkout * 100 / self.sessions_attended) as i64
  }

  pub fn total_hours(&self) -> f64 {
    self.total_secs / 3600.0
  }

  pub fn this_week_hours(&self) -> f64 {
    self.this_week_secs / 3600.0
  }

  pub fn longest_stint_hours(&self) -> f64 {
    self.longest_stint_secs.unwrap_or(0) as f64 / 3600.0
  }
}

pub struct ProfileInput<'a> {
  pub member_type: MemberType,
  pub rows: &'a [&'a Attendance],
  pub sessions: &'a [Session],
  pub overtime_warnings: i32,
  pub tz: &'a TimeZone,
  pub now: Timestamp,
  pub total_secs: f64,
  pub this_week_secs: f64,
  pub active_secs: f64,
  pub global_rank: Option<(usize, usize)>,
  pub group_rank: Option<(usize, usize)>,
}

fn forgot(row: &Attendance, session: &Session) -> bool {
  match row.checkout_kind {
    Some(kind) => kind == CheckoutKind::Auto,
    None => row.check_out_time == Some(session.end_time),
  }
}

fn stayed_late(row: &Attendance, session: &Session) -> bool {
  match row.checkout_kind {
    Some(kind) => kind == CheckoutKind::Manual && row.checked_out_late,
    None => row.check_out_time.is_some_and(|out| out > session.end_time),
  }
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn average(total: i64, count: usize) -> Option<i64> {
  (count > 0).then(|| (total as f64 / count as f64).round() as i64)
}

#[allow(clippy::cast_precision_loss)]
pub fn build(input: &ProfileInput) -> MemberProfile {
  let (tz, now) = (input.tz, input.now);
  let by_id: HashMap<Uuid, &Session> = input.sessions.iter().map(|s| (s.id, s)).collect();
  let mut p = MemberProfile {
    member_type: input.member_type,
    sessions_attended: input.rows.len(),
    sessions_possible: input.sessions.iter().filter(|s| s.end_time <= now).count(),
    total_secs: input.total_secs,
    this_week_secs: input.this_week_secs,
    active_secs: input.active_secs,
    overtime_warnings: usize::try_from(input.overtime_warnings).unwrap_or(0),
    lifetime_check_ins: input.rows.len(),
    global_rank: input.global_rank,
    group_rank: input.group_rank,
    ..MemberProfile::default()
  };
  let (mut check_in_total, mut check_out_total, mut check_outs) = (0i64, 0i64, 0usize);
  let mut locations = HashSet::new();
  let mut attended = HashSet::new();
  let mut completed: Vec<(Timestamp, bool)> = Vec::new();
  let mut first: Option<Timestamp> = None;
  for row in input.rows {
    attended.insert(row.session_id);
    first = Some(first.map_or(row.check_in_time, |f| f.min(row.check_in_time)));
    let in_minutes = time::minutes_of_day(row.check_in_time, tz);
    check_in_total += in_minutes;
    p.earliest_check_in_minutes =
      Some(p.earliest_check_in_minutes.map_or(in_minutes, |m| m.min(in_minutes)));
    if time::is_weekend(row.check_in_time, tz) {
      p.weekend_sessions += 1;
    }
    match row.check_out_time {
      Some(out) => {
        let out_minutes = time::minutes_of_day(out, tz);
        check_out_total += out_minutes;
        check_outs += 1;
        p.latest_check_out_minutes =
          Some(p.latest_check_out_minutes.map_or(out_minutes, |m| m.max(out_minutes)));
        if out_minutes < SMALL_HOURS_END {
          p.after_midnight_checkouts += 1;
        }
        let stint = out.as_secs() - row.check_in_time.as_secs();
        let stint = stint.max(0);
        p.longest_stint_secs = Some(p.longest_stint_secs.map_or(stint, |s| s.max(stint)));
        if stint > 0 {
          p.shortest_stint_secs = Some(p.shortest_stint_secs.map_or(stint, |s| s.min(stint)));
        }
      }
      None => p.currently_checked_in = true,
    }
    let Some(session) = by_id.get(&row.session_id) else { continue };
    locations.insert(session.location_id);
    let forgot = forgot(row, session);
    if forgot {
      p.forgot_checkout += 1;
    }
    if row.check_out_time.is_some() {
      completed.push((row.check_in_time, forgot));
    }
    if stayed_late(row, session) {
      p.late_stays += 1;
    }
    match row.checkout_source {
      Some(CheckoutSource::Discord) => p.discord_checkouts += 1,
      Some(CheckoutSource::Kiosk | CheckoutSource::Rfid) => p.kiosk_checkouts += 1,
      _ => {}
    }
    if row.check_in_time < session.start_time {
      p.early_arrivals += 1;
    }
    let (start, end) = (session.start_time.as_secs(), session.end_time.as_secs());
    let check_in = row.check_in_time.as_secs();
    let check_out = row.check_out_time.unwrap_or(now).as_secs();
    if check_out > check_in {
      let regular = (check_out.min(end) - check_in.max(start)).max(0);
      p.overtime_secs += (check_out - check_in - regular) as f64;
    }
  }
  completed.sort_by_key(|(check_in, _)| std::cmp::Reverse(*check_in));
  p.forgot_checkout_streak = completed.iter().take_while(|(_, forgot)| *forgot).count();
  let mut finished: Vec<&Session> = input.sessions.iter().filter(|s| s.end_time <= now).collect();
  finished.sort_by_key(|s| std::cmp::Reverse(s.end_time));
  p.attendance_streak = finished.iter().take_while(|s| attended.contains(&s.id)).count();
  p.avg_check_in_minutes = average(check_in_total, input.rows.len());
  p.avg_check_out_minutes = average(check_out_total, check_outs);
  let latest_check_in = input.rows.iter().map(|r| time::minutes_of_day(r.check_in_time, tz)).max();
  p.check_in_spread_minutes = p.earliest_check_in_minutes.zip(latest_check_in).map(|(a, b)| b - a);
  p.distinct_locations = locations.len();
  p.days_since_first = first.map(|f| now.since(f).as_secs().cast_signed() / 86_400);
  p
}
