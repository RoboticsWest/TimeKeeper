use jiff::{civil, tz::TimeZone};
use shared::{
  Timestamp, Uuid,
  api::ImportResult,
  model::{Attendance, MemberType},
};
use sqlx::PgPool;

use super::{Result, invalid};
use crate::{
  repo::{attendance, locations, rfid_tags, sessions, settings, team_members},
  time,
};

const LATE_CHECK_IN: std::time::Duration = std::time::Duration::from_secs(4 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSession {
  pub location: String,
  pub start_time: Timestamp,
  pub end_time: Timestamp,
}

fn rows<'a>(csv: &'a str, header: &'a str) -> impl Iterator<Item = (usize, Vec<&'a str>)> + 'a {
  csv
    .lines()
    .enumerate()
    .map(|(i, line)| (i + 1, line.split(',').map(str::trim).collect::<Vec<_>>()))
    .filter(move |(_, fields)| {
      !fields.iter().all(|f| f.is_empty()) && !fields[0].eq_ignore_ascii_case(header)
    })
}

fn field<'a>(fields: &[&'a str], i: usize) -> Option<&'a str> {
  fields.get(i).copied().filter(|f| !f.is_empty())
}

fn required<'a>(fields: &[&'a str], i: usize, line: usize, what: &str) -> Result<&'a str> {
  field(fields, i).ok_or_else(|| invalid(format!("Line {line}: missing {what}")))
}

pub fn parse_time(text: &str, tz: &TimeZone) -> Option<Timestamp> {
  if let Ok(at) = text.parse::<Timestamp>() {
    return Some(at);
  }
  let civil: civil::DateTime = text.replace(' ', "T").parse().ok()?;
  civil.to_zoned_datetime(tz.clone()).ok().map(|zoned| Timestamp::from_zoned(&zoned))
}

fn time_field(
  fields: &[&str],
  i: usize,
  line: usize,
  what: &str,
  tz: &TimeZone,
) -> Result<Timestamp> {
  let text = required(fields, i, line, what)?;
  parse_time(text, tz)
    .ok_or_else(|| invalid(format!("Line {line}: {what} {text:?} isn't a date and time")))
}

pub async fn members(pool: &PgPool, csv: &str, member_type: MemberType) -> Result<ImportResult> {
  let mut result = ImportResult::default();
  for (line, fields) in rows(csv, "FIRST_NAME") {
    let first_name = required(&fields, 0, line, "first name")?;
    let last_name = field(&fields, 1).unwrap_or_default();
    if !team_members::find_by_name(pool, first_name, last_name).await?.is_empty() {
      result.skipped += 1;
      continue;
    }
    let new = team_members::Fields {
      first_name,
      last_name,
      member_type,
      display_name: field(&fields, 2),
      mobile_number: None,
      discord_id: field(&fields, 4),
      quick_pin: None,
    };
    let member = team_members::create(pool, Uuid::now_v7(), &new).await?;
    if let Some(tag) = field(&fields, 3)
      && let Err(error) = rfid_tags::create(pool, Uuid::now_v7(), member.id, tag).await
    {
      tracing::warn!(error = format!("{error:#}"), line, "tag not added");
    }
    result.imported += 1;
  }
  Ok(result)
}

pub fn parse_schedule_csv(csv: &str, tz: &TimeZone) -> Result<Vec<PlannedSession>> {
  rows(csv, "LOCATION")
    .map(|(line, fields)| {
      Ok(PlannedSession {
        location: required(&fields, 0, line, "location")?.to_owned(),
        start_time: time_field(&fields, 1, line, "start time", tz)?,
        end_time: time_field(&fields, 2, line, "end time", tz)?,
      })
    })
    .collect()
}

fn unfold(ics: &str) -> Vec<String> {
  let mut lines: Vec<String> = Vec::new();
  for raw in ics.lines() {
    match (raw.strip_prefix(' ').or_else(|| raw.strip_prefix('\t')), lines.last_mut()) {
      (Some(rest), Some(last)) => last.push_str(rest),
      _ => lines.push(raw.to_owned()),
    }
  }
  lines
}

fn ics_value(text: &str) -> String {
  text
    .replace("\\n", " ")
    .replace("\\N", " ")
    .replace("\\,", ",")
    .replace("\\;", ";")
    .replace("\\\\", "\\")
}

fn ics_time(params: &str, value: &str, default_tz: &TimeZone) -> Option<Timestamp> {
  let tz = params
    .split(';')
    .find_map(|p| p.strip_prefix("TZID="))
    .map_or_else(|| default_tz.clone(), |name| time::zone(name.trim_matches('"')));
  if value.len() == 8 {
    let date = civil::Date::strptime("%Y%m%d", value).ok()?;
    return date.to_zoned_datetime(tz).ok().map(|z| Timestamp::from_zoned(&z));
  }
  let (value, utc) = value.strip_suffix('Z').map_or((value, false), |v| (v, true));
  let civil = civil::DateTime::strptime("%Y%m%dT%H%M%S", value).ok()?;
  let tz = if utc { TimeZone::UTC } else { tz };
  civil.to_zoned_datetime(tz).ok().map(|z| Timestamp::from_zoned(&z))
}

pub fn parse_ics(ics: &str, fallback_tz: &TimeZone) -> Result<Vec<PlannedSession>> {
  let lines = unfold(ics);
  if !lines.iter().any(|l| l.trim() == "BEGIN:VCALENDAR") {
    return Err(invalid("That isn't an iCalendar file"));
  }
  let default_tz = lines
    .iter()
    .find_map(|l| l.strip_prefix("X-WR-TIMEZONE:"))
    .map_or_else(|| fallback_tz.clone(), |name| time::zone(name.trim()));
  let mut planned = Vec::new();
  let mut event: Option<(Option<String>, Option<Timestamp>, Option<Timestamp>)> = None;
  for line in &lines {
    let line = line.trim_end();
    if line == "BEGIN:VEVENT" {
      event = Some((None, None, None));
      continue;
    }
    if line == "END:VEVENT" {
      if let Some((Some(location), Some(start_time), end)) = event.take() {
        let end_time = end.unwrap_or(start_time + std::time::Duration::from_secs(3600));
        planned.push(PlannedSession { location, start_time, end_time });
      }
      continue;
    }
    let Some((name, value)) = line.split_once(':') else { continue };
    let Some((location, start, end)) = event.as_mut() else { continue };
    let (key, params) = name.split_once(';').unwrap_or((name, ""));
    match key {
      "LOCATION" => *location = Some(ics_value(value)).filter(|l| !l.trim().is_empty()),
      "DTSTART" => *start = ics_time(params, value, &default_tz),
      "DTEND" => *end = ics_time(params, value, &default_tz),
      _ => {}
    }
  }
  if planned.is_empty() {
    return Err(invalid("No events with a location were found"));
  }
  Ok(planned)
}

async fn location_id(pool: &PgPool, name: &str) -> anyhow::Result<Uuid> {
  match locations::find_by_name(pool, name).await? {
    Some(location) => Ok(location.id),
    None => Ok(locations::create(pool, Uuid::now_v7(), name.trim()).await?.id),
  }
}

pub async fn schedule(pool: &PgPool, planned: Vec<PlannedSession>) -> Result<ImportResult> {
  let mut result = ImportResult::default();
  let existing = sessions::list(pool).await?;
  for session in planned {
    if session.end_time <= session.start_time {
      result.skipped += 1;
      continue;
    }
    let location_id = location_id(pool, &session.location).await?;
    let duplicate = existing.iter().any(|s| {
      s.location_id == location_id
        && s.start_time == session.start_time
        && s.end_time == session.end_time
    });
    if duplicate {
      result.skipped += 1;
      continue;
    }
    let fields = sessions::Fields {
      start_time: session.start_time,
      end_time: session.end_time,
      location_id,
      finished: false,
    };
    sessions::create(pool, Uuid::now_v7(), fields).await?;
    result.imported += 1;
  }
  Ok(result)
}

pub async fn zone(pool: &PgPool) -> anyhow::Result<TimeZone> {
  Ok(time::zone(&settings::get(pool).await?.timezone))
}

pub async fn attendance(pool: &PgPool, csv: &str) -> Result<ImportResult> {
  let config = settings::get(pool).await?;
  let tz = time::zone(&config.timezone);
  let early = std::time::Duration::from_secs(config.check_in_window_secs.max(0).unsigned_abs());
  let all_sessions = sessions::list(pool).await?;
  let mut result = ImportResult::default();
  for (line, fields) in rows(csv, "FIRST_NAME") {
    let first_name = required(&fields, 0, line, "first name")?;
    let last_name = field(&fields, 1).unwrap_or_default();
    let location = required(&fields, 2, line, "location")?;
    let check_in_time = time_field(&fields, 3, line, "check-in time", &tz)?;
    let check_out_time = match field(&fields, 4) {
      Some(_) => Some(time_field(&fields, 4, line, "check-out time", &tz)?),
      None => None,
    };
    let member = team_members::find_by_name(pool, first_name, last_name).await?.into_iter().next();
    let location = locations::find_by_name(pool, location).await?;
    let session = location.and_then(|location| {
      all_sessions
        .iter()
        .filter(|s| {
          s.location_id == location.id
            && s.start_time - early <= check_in_time
            && check_in_time <= s.end_time + LATE_CHECK_IN
        })
        .min_by_key(|s| (s.start_time.as_secs() - check_in_time.as_secs()).abs())
    });
    let (Some(member), Some(session)) = (member, session) else {
      tracing::info!(line, "attendance row skipped: no matching member or session");
      result.skipped += 1;
      continue;
    };
    if attendance::for_session(pool, session.id)
      .await?
      .iter()
      .any(|a| a.team_member_id == member.id)
    {
      result.skipped += 1;
      continue;
    }
    let row = Attendance {
      id: Uuid::now_v7(),
      team_member_id: member.id,
      session_id: session.id,
      check_in_time,
      check_out_time,
      checkout_kind: None,
      checkout_source: None,
      checked_out_late: false,
    };
    attendance::insert(pool, &row).await?;
    sessions::refresh_actual_times(pool, session.id).await?;
    result.imported += 1;
  }
  Ok(result)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn at(text: &str) -> Timestamp {
    text.parse().expect("timestamp")
  }

  #[test]
  fn schedule_csv_reads_local_and_utc_times() {
    let perth = time::zone("+8");
    let csv = "LOCATION,START,END\n\nLab, 2026-12-18T09:00:00 , 2026-12-18 12:00:00\nHall,2026-12-19T01:00:00Z,2026-12-19T04:00:00Z\n";
    let planned = parse_schedule_csv(csv, &perth).expect("parses");
    assert_eq!(
      planned,
      [
        PlannedSession {
          location: "Lab".into(),
          start_time: at("2026-12-18T01:00:00Z"),
          end_time: at("2026-12-18T04:00:00Z")
        },
        PlannedSession {
          location: "Hall".into(),
          start_time: at("2026-12-19T01:00:00Z"),
          end_time: at("2026-12-19T04:00:00Z")
        },
      ]
    );
    let error = parse_schedule_csv("Lab,tomorrow,later", &perth).expect_err("bad time");
    assert!(error.to_string().contains("Line 1"));
  }

  #[test]
  fn ics_events_become_sessions() {
    let ics = "BEGIN:VCALENDAR\r\nX-WR-TIMEZONE:Australia/Perth\r\nBEGIN:VEVENT\r\nSUMMARY:Build\r\n\
      DTSTART;TZID=Australia/Perth:20261218T170000\r\nDTEND;TZID=Australia/Perth:20261218T2\r\n 00000\r\n\
      LOCATION:Workshop\\, Shed 2\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261219T010000Z\r\n\
      DTEND:20261219T030000Z\r\nLOCATION:Hall\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261220\r\n\
      LOCATION:Camp\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261221T010000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let planned = parse_ics(ics, &TimeZone::UTC).expect("parses");
    assert_eq!(planned.len(), 3, "the event without a location is left out");
    assert_eq!(planned[0].location, "Workshop, Shed 2");
    assert_eq!(planned[0].start_time, at("2026-12-18T09:00:00Z"));
    assert_eq!(planned[0].end_time, at("2026-12-18T12:00:00Z"));
    assert_eq!(planned[1].start_time, at("2026-12-19T01:00:00Z"));
    assert_eq!(planned[2].start_time, at("2026-12-19T16:00:00Z"));
    assert_eq!(planned[2].end_time, at("2026-12-19T17:00:00Z"));
    assert!(parse_ics("not a calendar", &TimeZone::UTC).is_err());
  }
}
