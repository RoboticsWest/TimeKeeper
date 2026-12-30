use dioxus::prelude::*;
use jiff::{civil::DateTime, tz::TimeZone};
use shared::{
  Timestamp, local,
  model::{CheckoutSource, MemberType, NotificationKind, NotificationStatus},
};

use crate::live::SETTINGS;

pub fn zone() -> TimeZone {
  local::zone(SETTINGS.read().as_ref().map_or("", |s| s.timezone.as_str()))
}

pub fn time(at: Timestamp) -> String {
  local::time(at, &zone())
}

pub fn date(at: Timestamp) -> String {
  local::date(at, &zone())
}

pub fn date_time(at: Timestamp) -> String {
  local::date_time(at, &zone())
}

pub fn relative_day(at: Timestamp) -> String {
  local::relative_day(at, &zone(), Timestamp::now())
}

pub fn span(start: Timestamp, end: Timestamp) -> String {
  format!("{} {} \u{2013} {}", date(start), time(start), time(end))
}

#[allow(clippy::cast_possible_truncation)]
pub fn hours(secs: f64) -> String {
  let minutes = (secs / 60.0).round() as i64;
  if minutes < 60 {
    format!("{minutes}m")
  } else {
    format!("{}h {:02}m", minutes / 60, minutes % 60)
  }
}

pub fn countdown(secs: i64) -> String {
  let secs = secs.max(0);
  let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
  if h > 0 {
    format!("{h}h {m:02}m")
  } else if m > 0 {
    format!("{m}m {s:02}s")
  } else {
    format!("{s}s")
  }
}

pub fn input_value(at: Timestamp) -> String {
  at.in_zone(&zone()).strftime("%Y-%m-%dT%H:%M").to_string()
}

pub fn from_input(value: &str) -> Option<Timestamp> {
  let civil = DateTime::strptime("%Y-%m-%dT%H:%M", value).ok()?;
  Some(Timestamp::from_zoned(&civil.to_zoned_datetime(zone()).ok()?))
}

pub fn member_type(kind: MemberType) -> &'static str {
  match kind {
    MemberType::Student => "Student",
    MemberType::Mentor => "Mentor",
  }
}

pub fn notification_kind(kind: NotificationKind) -> &'static str {
  match kind {
    NotificationKind::SessionStartReminder => "Start reminder",
    NotificationKind::SessionEndReminder => "End reminder",
    NotificationKind::Overtime => "Overtime DM",
    NotificationKind::AutoCheckout => "Auto check-out DM",
  }
}

pub fn notification_status(status: NotificationStatus) -> &'static str {
  match status {
    NotificationStatus::Pending => "Pending",
    NotificationStatus::Sent => "Sent",
    NotificationStatus::Skipped => "Skipped",
    NotificationStatus::Cancelled => "Cancelled",
    NotificationStatus::Failed => "Failed",
  }
}

pub fn source(source: CheckoutSource) -> &'static str {
  match source {
    CheckoutSource::Kiosk => "Kiosk",
    CheckoutSource::Rfid => "Card",
    CheckoutSource::Discord => "Discord",
    CheckoutSource::Admin => "Admin",
    CheckoutSource::Auto => "Automatic",
  }
}

pub fn plural(count: usize, one: &str, many: &str) -> String {
  format!("{count} {}", if count == 1 { one } else { many })
}

pub fn csv(rows: &[Vec<String>]) -> String {
  let cell = |value: &String| {
    if value.contains([',', '"', '\n']) {
      format!("\"{}\"", value.replace('"', "\"\""))
    } else {
      value.clone()
    }
  };
  rows
    .iter()
    .map(|row| row.iter().map(cell).collect::<Vec<_>>().join(","))
    .collect::<Vec<_>>()
    .join("\n")
    + "\n"
}

pub fn clock(at: Timestamp) -> (String, String) {
  let local = at.in_zone(&zone());
  (local.strftime("%-I:%M").to_string(), local.strftime("%p").to_string())
}

pub fn long_date(at: Timestamp) -> String {
  at.in_zone(&zone()).strftime("%A %-d %B").to_string()
}
