mod common;

use common::*;
use server::repo::{rfid_tags, roles, team_members, users};
use shared::model::MemberType;

fn fields<'a>(first: &'a str, last: &'a str) -> team_members::Fields<'a> {
  team_members::Fields {
    first_name: first,
    last_name: last,
    member_type: MemberType::Student,
    display_name: None,
    mobile_number: None,
    discord_id: None,
    quick_pin: None,
  }
}

#[tokio::test]
async fn users_are_listed_with_their_roles() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let kiosk = roles::find(&pool, "kiosk").await?.expect("seeded");
  let user = id();
  users::create(&pool, user, "front-desk", "hash").await?;
  assert_eq!(users::get(&pool, user).await?.expect("exists").role_ids, Vec::<i16>::new());

  users::set_roles(&pool, user, &[kiosk.id]).await?;
  let listed = users::list(&pool).await?;
  assert_eq!(listed.len(), 1);
  assert_eq!(listed[0].role_ids, vec![kiosk.id]);

  users::set_roles(&pool, user, &[]).await?;
  assert!(users::get(&pool, user).await?.expect("exists").role_ids.is_empty());
  Ok(())
}

#[tokio::test]
async fn logins_are_found_by_username_and_kept_unique() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let user = id();
  users::create(&pool, user, "admin", "hash-1").await?;
  let login = users::find_login(&pool, "admin").await?.expect("exists");
  assert_eq!((login.id, login.password_hash.as_str()), (user, "hash-1"));
  assert!(users::find_login(&pool, "Admin").await?.is_none());

  let duplicate = users::create(&pool, id(), "admin", "hash").await.expect_err("taken");
  assert!(is_unique_violation(&duplicate));

  assert!(users::set_password_hash(&pool, user, "hash-2").await?);
  assert_eq!(users::find_login(&pool, "admin").await?.expect("exists").password_hash, "hash-2");
  assert!(users::rename(&pool, user, "boss").await?);
  assert!(users::find_login(&pool, "admin").await?.is_none());
  assert_eq!(users::count(&pool).await?, 1);
  assert!(users::delete(&pool, user).await?);
  assert!(!users::delete(&pool, user).await?);
  Ok(())
}

#[tokio::test]
async fn team_members_are_created_and_updated() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = team_members::create(&pool, id(), &fields("Ada", "Lovelace")).await?;
  assert!(ada.joined_at.is_some());
  assert_eq!(ada.overtime_warnings, 0);

  let mut changed = fields("Ada", "Lovelace");
  changed.member_type = MemberType::Mentor;
  changed.display_name = Some("Countess");
  changed.quick_pin = Some("1234");
  let ada = team_members::update(&pool, ada.id, &changed).await?.expect("exists");
  assert_eq!(ada.member_type, MemberType::Mentor);
  assert_eq!(ada.name(), "Countess");

  team_members::create(&pool, id(), &fields("Charles", "Babbage")).await?;

  assert_eq!(team_members::find_by_quick_pin(&pool, "1234").await?.map(|m| m.id), Some(ada.id));
  assert_eq!(team_members::find_by_name(&pool, "ada", "LOVELACE").await?.len(), 1);
  assert_eq!(team_members::list(&pool).await?.len(), 2);

  team_members::add_overtime_warning(&pool, ada.id).await?;
  assert_eq!(team_members::get(&pool, ada.id).await?.expect("exists").overtime_warnings, 1);
  Ok(())
}

#[tokio::test]
async fn quick_pins_are_unique_and_never_blank() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let mut with_pin = fields("Ada", "Lovelace");
  with_pin.quick_pin = Some("1234");
  team_members::create(&pool, id(), &with_pin).await?;
  let mut same = fields("Charles", "Babbage");
  same.quick_pin = Some("1234");
  assert!(is_unique_violation(&team_members::create(&pool, id(), &same).await.expect_err("taken")));
  same.quick_pin = Some("");
  assert!(is_check_violation(&team_members::create(&pool, id(), &same).await.expect_err("blank")));
  let long = "1".repeat(51);
  same.quick_pin = Some(&long);
  assert!(is_check_violation(&team_members::create(&pool, id(), &same).await.expect_err("long")));
  Ok(())
}

#[tokio::test]
async fn linking_discord_moves_it_from_anyone_else() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let charles = member(&pool, "Charles", "Babbage").await;
  assert!(team_members::set_discord_id(&pool, ada.id, Some("42")).await?);
  assert!(team_members::set_discord_id(&pool, charles.id, Some("42")).await?);
  assert_eq!(team_members::find_by_discord_id(&pool, "42").await?.map(|m| m.id), Some(charles.id));
  assert_eq!(team_members::get(&pool, ada.id).await?.expect("exists").discord_id, None);
  assert!(team_members::set_discord_id(&pool, charles.id, None).await?);
  assert!(team_members::find_by_discord_id(&pool, "42").await?.is_none());
  Ok(())
}

#[tokio::test]
async fn deleting_by_type_keeps_the_others() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  member(&pool, "Ada", "Lovelace").await;
  let mut mentor = fields("Grace", "Hopper");
  mentor.member_type = MemberType::Mentor;
  team_members::create(&pool, id(), &mentor).await?;
  assert_eq!(team_members::delete_by_types(&pool, &[MemberType::Student]).await?, 1);
  let left = team_members::list(&pool).await?;
  assert_eq!(left.len(), 1);
  assert_eq!(left[0].member_type, MemberType::Mentor);
  Ok(())
}

#[tokio::test]
async fn tags_belong_to_one_member_and_go_with_them() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let ada = member(&pool, "Ada", "Lovelace").await;
  let charles = member(&pool, "Charles", "Babbage").await;
  let tag = rfid_tags::create(&pool, id(), ada.id, "DE:AD:BE:EF").await?;
  rfid_tags::create(&pool, id(), ada.id, "01:02:03:04").await?;
  let taken = rfid_tags::create(&pool, id(), charles.id, "DE:AD:BE:EF").await.expect_err("taken");
  assert!(is_unique_violation(&taken));

  assert_eq!(rfid_tags::find(&pool, "DE:AD:BE:EF").await?.map(|t| t.team_member_id), Some(ada.id));
  assert!(rfid_tags::delete(&pool, tag.id).await?);
  assert_eq!(rfid_tags::list(&pool).await?.len(), 1);

  team_members::delete(&pool, ada.id).await?;
  assert!(rfid_tags::list(&pool).await?.is_empty());
  Ok(())
}
