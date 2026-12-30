use std::{
  fmt,
  ops::{Add, Sub},
  str::FromStr,
  time::Duration,
};

use jiff::{SignedDuration, ZonedDateTime, tz::TimeZone};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub use jiff::Error;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(jiff::Timestamp);

impl Timestamp {
  pub fn now() -> Self {
    Self::new(jiff::Timestamp::now())
  }

  // Postgres keeps microseconds: anything finer would change once stored
  fn new(at: jiff::Timestamp) -> Self {
    Self(at - SignedDuration::from_nanos(i64::from(at.subsec_nanosecond() % 1_000)))
  }

  pub fn from_secs(secs: i64) -> Result<Self, Error> {
    jiff::Timestamp::from_second(secs).map(Self)
  }

  pub fn as_secs(self) -> i64 {
    self.0.as_second()
  }

  pub fn as_millis(self) -> i64 {
    self.0.as_millisecond()
  }

  pub fn in_zone(self, zone: &TimeZone) -> ZonedDateTime {
    self.0.to_zoned_datetime(zone.clone())
  }

  pub fn from_zoned(zoned: &ZonedDateTime) -> Self {
    Self::new(zoned.timestamp())
  }

  pub fn since(self, earlier: Self) -> Duration {
    self.0.duration_since(earlier.0).try_into().unwrap_or_default()
  }
}

impl Add<Duration> for Timestamp {
  type Output = Self;
  fn add(self, duration: Duration) -> Self {
    Self::new(self.0 + duration)
  }
}

impl Sub<Duration> for Timestamp {
  type Output = Self;
  fn sub(self, duration: Duration) -> Self {
    Self::new(self.0 - duration)
  }
}

impl fmt::Display for Timestamp {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.0.fmt(f)
  }
}

impl fmt::Debug for Timestamp {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self, f)
  }
}

impl FromStr for Timestamp {
  type Err = Error;
  fn from_str(text: &str) -> Result<Self, Error> {
    text.parse().map(Self::new)
  }
}

impl Serialize for Timestamp {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(self)
  }
}

impl<'de> Deserialize<'de> for Timestamp {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
  }
}

#[cfg(feature = "sqlx")]
mod postgres {
  use sqlx::{
    Decode, Encode, Postgres, Type,
    encode::IsNull,
    error::BoxDynError,
    postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef},
  };

  use super::Timestamp;

  impl Type<Postgres> for Timestamp {
    fn type_info() -> PgTypeInfo {
      <jiff_sqlx::Timestamp as Type<Postgres>>::type_info()
    }
  }

  impl PgHasArrayType for Timestamp {
    fn array_type_info() -> PgTypeInfo {
      jiff_sqlx::Timestamp::array_type_info()
    }
  }

  impl Encode<'_, Postgres> for Timestamp {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
      <jiff_sqlx::Timestamp as Encode<Postgres>>::encode_by_ref(&self.0.into(), buf)
    }
  }

  impl<'r> Decode<'r, Postgres> for Timestamp {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
      let at = <jiff_sqlx::Timestamp as Decode<Postgres>>::decode(value)?;
      Ok(Self::new(at.to_jiff()))
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn ts(text: &str) -> Timestamp {
    text.parse().expect("valid time")
  }

  #[test]
  fn keeps_microseconds_only() {
    assert_eq!(ts("2026-12-18T01:00:00.123456789Z").to_string(), "2026-12-18T01:00:00.123456Z");
  }

  #[test]
  fn any_offset_becomes_utc() {
    assert_eq!(ts("2026-12-18T09:00:00+08:00"), ts("2026-12-18T01:00:00Z"));
  }

  #[test]
  fn json_is_rfc3339() {
    let at = ts("2026-12-18T01:00:00Z");
    let json = serde_json::to_string(&at).expect("serialises");
    assert_eq!(json, "\"2026-12-18T01:00:00Z\"");
    assert_eq!(serde_json::from_str::<Timestamp>(&json).expect("parses"), at);
  }

  #[test]
  fn since_never_goes_negative() {
    let (early, late) = (ts("2026-12-18T01:00:00Z"), ts("2026-12-18T02:00:00Z"));
    assert_eq!(late.since(early), Duration::from_secs(3600));
    assert_eq!(early.since(late), Duration::ZERO);
  }
}
