use std::{collections::HashSet, time::Duration};

use shared::{
  Timestamp, Uuid,
  api::{CheckMethod, CheckRequest, CheckResult},
  model::{Checkout, CheckoutKind, CheckoutSource, RfidTag, Session, TeamMember},
};
use sqlx::PgPool;

use super::{Error, Result, found, invalid, throttle::Throttle};
use crate::repo::{attendance, rfid_tags, sessions, settings, team_members};

static PIN_THROTTLE: Throttle = Throttle::new(Duration::from_secs(60), 10);

pub async fn check(pool: &PgPool, request: CheckRequest, now: Timestamp) -> Result<CheckResult> {
  let (member, source) = match &request.method {
    CheckMethod::Tag(scanned) => {
      let tags = rfid_tags::list(pool).await?;
      let Some(tag) = match_tag(&tags, scanned) else {
        return Ok(CheckResult::UnknownTag { tag: scanned.trim().to_owned() });
      };
      (
        found(team_members::get(pool, tag.team_member_id).await?, "Team member")?,
        CheckoutSource::Rfid,
      )
    }
    CheckMethod::Pin(pin) => {
      if !settings::get(pool).await?.quick_pin_enabled {
        return Err(invalid("PIN sign-in is turned off"));
      }
      if !PIN_THROTTLE.allowed() {
        return Err(Error::TooMany("Too many wrong PINs. Wait a minute and try again".into()));
      }
      let Some(member) = team_members::find_by_quick_pin(pool, pin.trim()).await? else {
        PIN_THROTTLE.failed();
        return Err(invalid("PIN not recognised"));
      };
      (member, CheckoutSource::Kiosk)
    }
    CheckMethod::Member(id) => {
      (found(team_members::get(pool, *id).await?, "Team member")?, CheckoutSource::Kiosk)
    }
    CheckMethod::Admin(id) => {
      (found(team_members::get(pool, *id).await?, "Team member")?, CheckoutSource::Admin)
    }
  };
  let scanned = matches!(request.method, CheckMethod::Tag(_) | CheckMethod::Pin(_));
  if scanned && request.debounce_secs > 0 {
    let window = Duration::from_secs(u64::try_from(request.debounce_secs).unwrap_or(0));
    if let Some(last) = attendance::last_activity(pool, member.id).await? {
      let since = now.since(last);
      if since < window {
        let wait_secs = i64::try_from((window - since).as_secs()).unwrap_or(0).max(1);
        return Ok(CheckResult::TooSoon {
          team_member_id: member.id,
          name: member.name(),
          wait_secs,
        });
      }
    }
  }
  toggle(pool, &member, request.location_id, source, now).await
}

pub async fn toggle(
  pool: &PgPool,
  member: &TeamMember,
  location_id: Option<Uuid>,
  source: CheckoutSource,
  now: Timestamp,
) -> Result<CheckResult> {
  if let Some(open) = attendance::open_for_member(pool, member.id).await? {
    let late = sessions::get(pool, open.session_id).await?.is_some_and(|s| now > s.end_time);
    let checkout = Checkout { at: now, kind: CheckoutKind::Manual, source, late };
    if attendance::check_out(pool, open.id, checkout).await?.is_some() {
      sessions::refresh_actual_times(pool, open.session_id).await?;
    }
    return Ok(CheckResult::CheckedOut {
      team_member_id: member.id,
      name: member.name(),
      at: now,
      late,
    });
  }
  let Some(location_id) = location_id else {
    return Err(invalid("This device has no location. Choose one in its settings first"));
  };
  let window = settings::get(pool).await?.check_in_window_secs;
  let unfinished = sessions::unfinished(pool).await?;
  let Some(session) = best_session(&unfinished, location_id, now, window) else {
    return Ok(CheckResult::NoSession { team_member_id: member.id, name: member.name() });
  };
  match attendance::check_in(pool, Uuid::now_v7(), member.id, session.id, now).await {
    Ok(_) => {}
    Err(error) => {
      return match Error::from(error) {
        Error::Conflict(_) => {
          Err(Error::Conflict(format!("{} is already checked in", member.name())))
        }
        other => Err(other),
      };
    }
  }
  sessions::refresh_actual_times(pool, session.id).await?;
  Ok(CheckResult::CheckedIn { team_member_id: member.id, name: member.name(), at: now })
}

pub fn best_session(
  sessions: &[Session],
  location_id: Uuid,
  now: Timestamp,
  window_secs: i64,
) -> Option<&Session> {
  let now = now.as_secs();
  sessions
    .iter()
    .filter(|s| !s.finished && s.location_id == location_id)
    .filter_map(|s| {
      let (start, end) = (s.start_time.as_secs(), s.end_time.as_secs());
      if now < start - window_secs || now > end + window_secs {
        return None;
      }
      let distance = if now < start { start - now } else { (now - end).max(0) };
      Some((s, distance))
    })
    .min_by_key(|(_, distance)| *distance)
    .map(|(s, _)| s)
}

pub fn match_tag<'a>(tags: &'a [RfidTag], scanned: &str) -> Option<&'a RfidTag> {
  let variants = variants(scanned);
  tags.iter().find(|t| !t.tag.trim().is_empty() && variants.contains(&t.tag.trim().to_lowercase()))
}

fn hex(bytes: &[u8], separator: &str) -> String {
  bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(separator)
}

fn add_byte_forms(variants: &mut HashSet<String>, bytes: &[u8]) {
  for separator in [":", " ", ""] {
    variants.insert(hex(bytes, separator));
  }
}

fn hex_bytes(input: &str) -> Option<Vec<u8>> {
  for separator in [':', ' ', '-'] {
    if input.contains(separator) {
      return input
        .split(separator)
        .map(|part| {
          (1..=2).contains(&part.len()).then(|| u8::from_str_radix(part, 16).ok()).flatten()
        })
        .collect();
    }
  }
  if input.len() >= 4
    && input.len().is_multiple_of(2)
    && input.bytes().all(|b| b.is_ascii_hexdigit())
  {
    return (0..input.len())
      .step_by(2)
      .map(|i| u8::from_str_radix(&input[i..i + 2], 16).ok())
      .collect();
  }
  None
}

fn number(bytes: &[u8]) -> Option<u128> {
  (bytes.len() <= 16).then(|| bytes.iter().fold(0u128, |n, b| (n << 8) | u128::from(*b)))
}

pub fn variants(scanned: &str) -> HashSet<String> {
  let input = scanned.trim().to_lowercase();
  let mut variants = HashSet::new();
  if let Some(bytes) = hex_bytes(&input).filter(|b| !b.is_empty()) {
    add_byte_forms(&mut variants, &bytes);
    let reversed: Vec<u8> = bytes.iter().rev().copied().collect();
    variants.extend(number(&bytes).map(|n| n.to_string()));
    variants.extend(number(&reversed).map(|n| n.to_string()));
  }
  if let Ok(value) = input.parse::<u128>()
    && value > 0
  {
    let bytes: Vec<u8> = value.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
    add_byte_forms(&mut variants, &bytes);
    let reversed: Vec<u8> = bytes.iter().rev().copied().collect();
    add_byte_forms(&mut variants, &reversed);
  }
  variants.insert(input);
  variants
}

#[cfg(test)]
mod tests {
  use super::*;

  fn tag(text: &str) -> RfidTag {
    RfidTag { id: Uuid::now_v7(), team_member_id: Uuid::now_v7(), tag: text.into() }
  }

  #[test]
  fn a_reader_finds_a_tag_however_it_was_stored() {
    let stored = [tag("89:02:9E:40")];
    for scanned in
      ["89:02:9e:40", "89 02 9E 40", "89029e40", "89-02-9e-40", "1084097161", "2298650176"]
    {
      assert!(match_tag(&stored, scanned).is_some(), "{scanned}");
    }
    let decimal = [tag("1084097161")];
    assert!(match_tag(&decimal, "89:02:9E:40").is_some());
    assert!(match_tag(&stored, "12345").is_none());
    assert!(match_tag(&[tag("  ")], "").is_none());
  }

  #[test]
  fn the_nearest_session_in_the_window_is_chosen() {
    let lab = Uuid::now_v7();
    let at = |text: &str| -> Timestamp { text.parse().expect("timestamp") };
    let session = |start: &str, end: &str, location_id| Session {
      id: Uuid::now_v7(),
      start_time: at(start),
      end_time: at(end),
      location_id,
      finished: false,
      actual_start_time: None,
      actual_end_time: None,
    };
    let morning = session("2026-12-18T01:00:00Z", "2026-12-18T03:00:00Z", lab);
    let afternoon = session("2026-12-18T05:00:00Z", "2026-12-18T07:00:00Z", lab);
    let elsewhere = session("2026-12-18T03:30:00Z", "2026-12-18T04:30:00Z", Uuid::now_v7());
    let all = [morning.clone(), afternoon.clone(), elsewhere];
    let hour = 3600;
    assert_eq!(
      best_session(&all, lab, at("2026-12-18T02:00:00Z"), hour).map(|s| s.id),
      Some(morning.id)
    );
    assert_eq!(
      best_session(&all, lab, at("2026-12-18T04:30:00Z"), hour).map(|s| s.id),
      Some(afternoon.id)
    );
    assert_eq!(best_session(&all, lab, at("2026-12-18T09:00:00Z"), hour), None);
  }
}
