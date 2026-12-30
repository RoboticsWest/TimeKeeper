use std::collections::BTreeSet;

use shared::{Uuid, api::AttendanceInput, model::Attendance};
use sqlx::PgPool;

use super::{Result, found, invalid};
use crate::repo::{attendance, sessions};

pub async fn update(pool: &PgPool, id: Uuid, input: AttendanceInput) -> Result<Attendance> {
  if input.check_out_time.is_some_and(|out| out < input.check_in_time) {
    return Err(invalid("Check-out can't be before check-in"));
  }
  let previous = found(attendance::get(pool, id).await?, "Attendance")?;
  let row =
    attendance::update(pool, id, input.session_id, input.check_in_time, input.check_out_time)
      .await?;
  let row = found(row, "Attendance")?;
  sessions::refresh_actual_times(pool, row.session_id).await?;
  if previous.session_id != row.session_id {
    sessions::refresh_actual_times(pool, previous.session_id).await?;
  }
  Ok(row)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
  let row = found(attendance::get(pool, id).await?, "Attendance")?;
  attendance::delete(pool, id).await?;
  sessions::refresh_actual_times(pool, row.session_id).await?;
  Ok(())
}

pub async fn clear(pool: &PgPool) -> Result<u64> {
  let session_ids: BTreeSet<Uuid> = sessions::list(pool).await?.into_iter().map(|s| s.id).collect();
  let deleted = attendance::delete_all(pool).await?;
  for id in session_ids {
    sessions::refresh_actual_times(pool, id).await?;
  }
  Ok(deleted)
}
