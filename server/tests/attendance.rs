mod common;

use common::*;
use server::repo::{attendance, locations, rsvps, sessions};
use shared::model::{Checkout, CheckoutKind, CheckoutSource, RsvpStatus};

fn checkout(at_text: &str, source: CheckoutSource) -> Checkout {
  Checkout { at: at(at_text), kind: CheckoutKind::Manual, source, late: false }
}

#[tokio::test]
async fn a_member_checks_in_once_at_a_time() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;

  let row = attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:05:00Z")).await?;
  assert!(row.is_open());
  assert_eq!(row.checkout_kind, None);
  let again = attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:06:00Z")).await;
  assert!(is_unique_violation(&again.expect_err("already in")));
  assert_eq!(attendance::open_for_member(&pool, ada.id).await?.map(|r| r.id), Some(row.id));

  let out = checkout("2026-12-18T04:00:00Z", CheckoutSource::Rfid);
  let closed = attendance::check_out(&pool, row.id, out).await?.expect("was open");
  assert_eq!(closed.check_out_time, Some(out.at));
  assert_eq!(closed.checkout_source, Some(CheckoutSource::Rfid));
  assert!(attendance::check_out(&pool, row.id, out).await?.is_none(), "only once");

  attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T04:30:00Z")).await?;
  assert_eq!(attendance::open(&pool).await?.len(), 1);
  Ok(())
}

#[tokio::test]
async fn open_records_carry_no_checkout_details() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;
  let row = attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:05:00Z")).await?;
  let broken = sqlx::query("UPDATE attendance SET checkout_kind = 'manual' WHERE id = $1")
    .bind(row.id)
    .execute(&pool)
    .await
    .expect_err("open rows stay blank");
  assert!(broken.as_database_error().is_some_and(|e| e.is_check_violation()));
  Ok(())
}

#[tokio::test]
async fn admin_edits_keep_or_clear_how_it_was_closed() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;
  let row = attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:05:00Z")).await?;

  let closed_by_admin =
    attendance::update(&pool, row.id, s.id, row.check_in_time, Some(at("2026-12-18T03:00:00Z")))
      .await?
      .expect("exists");
  assert_eq!(closed_by_admin.checkout_kind, Some(CheckoutKind::Manual));
  assert_eq!(closed_by_admin.checkout_source, Some(CheckoutSource::Admin));

  let moved =
    attendance::update(&pool, row.id, s.id, row.check_in_time, Some(at("2026-12-18T04:00:00Z")))
      .await?
      .expect("exists");
  assert_eq!(moved.checkout_source, Some(CheckoutSource::Admin));

  let reopened =
    attendance::update(&pool, row.id, s.id, row.check_in_time, None).await?.expect("exists");
  assert!(reopened.is_open());
  assert_eq!((reopened.checkout_kind, reopened.checkout_source), (None, None));
  Ok(())
}

#[tokio::test]
async fn sessions_track_their_actual_times() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let charles = member(&pool, "Charles", "Babbage").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;

  let a = attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:10:00Z")).await?;
  let c = attendance::check_in(&pool, id(), charles.id, s.id, at("2026-12-18T00:50:00Z")).await?;
  attendance::check_out(&pool, a.id, checkout("2026-12-18T04:00:00Z", CheckoutSource::Rfid))
    .await?;
  let refreshed = sessions::refresh_actual_times(&pool, s.id).await?.expect("exists");
  assert_eq!(refreshed.actual_start_time, Some(at("2026-12-18T00:50:00Z")));
  assert_eq!(refreshed.actual_end_time, None, "someone is still in");

  attendance::check_out(&pool, c.id, checkout("2026-12-18T05:10:00Z", CheckoutSource::Rfid))
    .await?;
  let refreshed = sessions::refresh_actual_times(&pool, s.id).await?.expect("exists");
  assert_eq!(refreshed.actual_end_time, Some(at("2026-12-18T05:10:00Z")));
  assert!(sessions::refresh_actual_times(&pool, id()).await?.is_none());
  Ok(())
}

#[tokio::test]
async fn sessions_are_listed_and_finished() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let lab = location(&pool, "Lab").await;
  let hall = location(&pool, "Hall").await;
  let monday = session(&pool, &lab, "2026-12-14T01:00:00Z", "2026-12-14T05:00:00Z").await;
  let tuesday = session(&pool, &hall, "2026-12-15T01:00:00Z", "2026-12-15T05:00:00Z").await;

  let backwards = sessions::Fields {
    start_time: at("2026-12-16T05:00:00Z"),
    end_time: at("2026-12-16T01:00:00Z"),
    location_id: lab.id,
    finished: false,
  };
  assert!(is_check_violation(
    &sessions::create(&pool, id(), backwards).await.expect_err("ends first")
  ));

  assert_eq!(sessions::list(&pool).await?[0].id, tuesday.id, "newest first");
  assert!(sessions::set_finished(&pool, monday.id, true).await?);
  assert_eq!(sessions::unfinished(&pool).await?.len(), 1);

  let moved = sessions::Fields {
    start_time: at("2026-12-14T02:00:00Z"),
    end_time: at("2026-12-14T06:00:00Z"),
    location_id: hall.id,
    finished: true,
  };
  let updated = sessions::update(&pool, monday.id, moved).await?.expect("exists");
  assert_eq!(updated.location_id, hall.id);
  Ok(())
}

#[tokio::test]
async fn locations_in_use_cannot_be_deleted() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let lab = location(&pool, "Lab").await;
  let spare = location(&pool, "Spare room").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;

  assert!(locations::is_used(&pool, lab.id).await?);
  assert!(locations::delete(&pool, lab.id).await.is_err());
  assert_eq!(locations::find_by_name(&pool, " lab ").await?.map(|l| l.id), Some(lab.id));
  assert_eq!(locations::delete_unused(&pool).await?, 1);
  assert!(locations::get(&pool, spare.id).await?.is_none());

  let renamed = locations::rename(&pool, lab.id, "Workshop").await?.expect("exists");
  assert_eq!(renamed.name, "Workshop");

  sessions::delete(&pool, s.id).await?;
  assert!(locations::delete(&pool, lab.id).await?);
  assert!(locations::list(&pool).await?.is_empty());
  Ok(())
}

#[tokio::test]
async fn rsvps_change_rather_than_duplicate() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;

  let going = rsvps::set(&pool, id(), s.id, ada.id, RsvpStatus::Going).await?;
  let not_going = rsvps::set(&pool, id(), s.id, ada.id, RsvpStatus::NotGoing).await?;
  assert_eq!(going.id, not_going.id);
  assert_eq!(rsvps::for_session(&pool, s.id).await?[0].status, RsvpStatus::NotGoing);
  assert_eq!(rsvps::list(&pool).await?.len(), 1);
  assert!(rsvps::delete(&pool, s.id, ada.id).await?);
  assert!(!rsvps::delete(&pool, s.id, ada.id).await?);

  rsvps::set_message(&pool, "111", s.id).await?;
  assert_eq!(rsvps::session_for_message(&pool, "111").await?, Some(s.id));
  sessions::delete(&pool, s.id).await?;
  assert_eq!(rsvps::session_for_message(&pool, "111").await?, None);
  Ok(())
}

#[tokio::test]
async fn deleting_a_session_takes_its_attendance() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let lab = location(&pool, "Lab").await;
  let s = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T05:00:00Z").await;
  attendance::check_in(&pool, id(), ada.id, s.id, at("2026-12-18T01:05:00Z")).await?;
  assert_eq!(sessions::delete_all(&pool).await?, 1);
  assert!(attendance::open(&pool).await?.is_empty());
  Ok(())
}

#[tokio::test]
async fn imported_check_ins_find_the_nearest_session_including_early_arrivals() -> anyhow::Result<()>
{
  let (_pg, pool) = test_db().await?;
  member(&pool, "Ada", "Lovelace").await;
  member(&pool, "Grace", "Hopper").await;
  let lab = location(&pool, "Lab").await;
  let morning = session(&pool, &lab, "2026-12-18T01:00:00Z", "2026-12-18T03:00:00Z").await;
  let evening = session(&pool, &lab, "2026-12-18T08:00:00Z", "2026-12-18T10:00:00Z").await;
  let csv = "FIRST_NAME,LAST_NAME,LOCATION,CHECK_IN_TIME,CHECK_OUT_TIME
Ada,Lovelace,Lab,2026-12-18T00:50:00Z,2026-12-18T03:00:00Z
Grace,Hopper,Lab,2026-12-18T05:30:00Z,
Grace,Hopper,Lab,2026-12-18T05:35:00Z,
Ada,Lovelace,Lab,2026-12-17T12:00:00Z,";
  let result = server::service::imports::attendance(&pool, csv).await?;
  assert_eq!((result.imported, result.skipped), (2, 2));
  let ada = attendance::for_session(&pool, morning.id).await?;
  assert_eq!(ada.len(), 1);
  assert_eq!(ada[0].check_in_time, at("2026-12-18T00:50:00Z"));
  assert_eq!(attendance::for_session(&pool, evening.id).await?.len(), 1, "nearest start wins");
  Ok(())
}
