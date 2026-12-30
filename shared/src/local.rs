use crate::Timestamp;
use jiff::{
  ToSpan, ZonedDateTime,
  civil::Weekday,
  tz::{Offset, TimeZone},
};

pub fn zone(name: &str) -> TimeZone {
  let name = name.trim();
  if name.is_empty() || name.eq_ignore_ascii_case("utc") {
    return TimeZone::UTC;
  }
  if let Some(offset) = fixed_offset(name) {
    return TimeZone::fixed(offset);
  }
  TimeZone::get(name).unwrap_or(TimeZone::UTC)
}

pub fn is_valid_zone(name: &str) -> bool {
  let name = name.trim();
  name.is_empty()
    || name.eq_ignore_ascii_case("utc")
    || fixed_offset(name).is_some()
    || TimeZone::get(name).is_ok()
}

fn fixed_offset(name: &str) -> Option<Offset> {
  let rest = name.strip_prefix("UTC").or_else(|| name.strip_prefix("utc")).unwrap_or(name);
  let (sign, rest) = match rest.as_bytes().first()? {
    b'+' => (1, &rest[1..]),
    b'-' => (-1, &rest[1..]),
    _ => return None,
  };
  let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "0"));
  let hours: i32 = hours.parse().ok()?;
  let minutes: i32 = minutes.parse().ok()?;
  if !(0..=14).contains(&hours) || !(0..60).contains(&minutes) {
    return None;
  }
  Offset::from_seconds(sign * (hours * 3600 + minutes * 60)).ok()
}

pub fn local(at: Timestamp, tz: &TimeZone) -> ZonedDateTime {
  at.in_zone(tz)
}

pub fn time(at: Timestamp, tz: &TimeZone) -> String {
  local(at, tz).strftime("%-I:%M%p").to_string()
}

pub fn date(at: Timestamp, tz: &TimeZone) -> String {
  local(at, tz).strftime("%b %-d").to_string()
}

pub fn full_date(at: Timestamp, tz: &TimeZone) -> String {
  local(at, tz).strftime("%b %-d, %Y").to_string()
}

pub fn date_time(at: Timestamp, tz: &TimeZone) -> String {
  local(at, tz).strftime("%a, %b %-d, %-I:%M%p").to_string()
}

pub fn weekday(at: Timestamp, tz: &TimeZone) -> String {
  local(at, tz).strftime("%A").to_string()
}

pub fn relative_day(at: Timestamp, tz: &TimeZone, now: Timestamp) -> String {
  let days = local(now, tz)
    .date()
    .until(local(at, tz).date())
    .map_or(i64::MAX, |span| i64::from(span.get_days()));
  match days {
    0 => "today".into(),
    1 => "tomorrow".into(),
    -1 => "yesterday".into(),
    2..=6 => weekday(at, tz),
    _ => date(at, tz),
  }
}

pub fn minutes_of_day(at: Timestamp, tz: &TimeZone) -> i64 {
  let zoned = local(at, tz);
  i64::from(zoned.hour()) * 60 + i64::from(zoned.minute())
}

pub fn is_weekend(at: Timestamp, tz: &TimeZone) -> bool {
  matches!(local(at, tz).weekday(), Weekday::Saturday | Weekday::Sunday)
}

pub fn week_start(now: Timestamp, tz: &TimeZone) -> Timestamp {
  let today = local(now, tz).date();
  let monday =
    today.checked_sub(i64::from(today.weekday().to_monday_zero_offset()).days()).unwrap_or(today);
  monday.to_zoned_datetime(tz.clone()).map_or(now, |zoned| Timestamp::from_zoned(&zoned))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn at(text: &str) -> Timestamp {
    text.parse().expect("timestamp")
  }

  #[test]
  fn zones_accept_names_and_offsets() {
    assert_eq!(zone(""), TimeZone::UTC);
    assert_eq!(zone("UTC+8"), TimeZone::fixed(Offset::from_seconds(8 * 3600).expect("offset")));
    assert_eq!(zone("+8"), zone("UTC+8"));
    assert_eq!(zone("-5:30"), TimeZone::fixed(Offset::from_seconds(-19800).expect("offset")));
    assert_eq!(zone("nonsense"), TimeZone::UTC);
    assert!(is_valid_zone("Australia/Perth"));
    assert!(!is_valid_zone("+99"));
  }

  #[test]
  fn times_are_shown_in_the_zone() {
    let perth = zone("Australia/Perth");
    let noon = at("2026-09-19T04:00:00Z");
    assert_eq!(time(noon, &perth), "12:00PM");
    assert_eq!(date(noon, &perth), "Sep 19");
    assert_eq!(date_time(noon, &perth), "Sat, Sep 19, 12:00PM");
    assert_eq!(minutes_of_day(noon, &perth), 12 * 60);
    assert!(is_weekend(noon, &perth));
  }

  #[test]
  fn relative_days_are_decided_locally() {
    let now = at("2026-09-19T12:00:00Z");
    let utc = TimeZone::UTC;
    assert_eq!(relative_day(at("2026-09-19T14:00:00Z"), &utc, now), "today");
    assert_eq!(relative_day(at("2026-09-20T12:00:00Z"), &utc, now), "tomorrow");
    assert_eq!(relative_day(at("2026-09-18T12:00:00Z"), &utc, now), "yesterday");
    assert_eq!(relative_day(at("2026-09-23T12:00:00Z"), &utc, now), "Wednesday");
    assert_eq!(relative_day(at("2026-09-29T12:00:00Z"), &utc, now), "Sep 29");
    let late = at("2026-09-19T20:00:00Z");
    assert_eq!(relative_day(late, &utc, now), "today");
    assert_eq!(relative_day(late, &zone("+8"), now), "tomorrow");
  }

  #[test]
  fn weeks_start_on_local_monday() {
    let perth = zone("+8");
    assert_eq!(week_start(at("2026-09-19T12:00:00Z"), &perth), at("2026-09-13T16:00:00Z"));
  }
}
