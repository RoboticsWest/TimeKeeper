mod common;

use common::*;
use server::repo::{roles, secrets, users};
use shared::model::{PermissionLevel, Resource};
use sqlx::postgres::PgListener;

#[tokio::test]
async fn migration_reverts_cleanly() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  server::db::MIGRATOR.undo(&pool, 0).await?;
  let tables: i64 = sqlx::query_scalar(
    "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public'
    AND table_name <> '_sqlx_migrations'",
  )
  .fetch_one(&pool)
  .await?;
  assert_eq!(tables, 0);
  server::db::MIGRATOR.run(&pool).await?;
  Ok(())
}

#[tokio::test]
async fn admin_role_gets_every_resource_and_kiosk_only_its_own() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let admin = roles::find(&pool, "admin").await?.expect("seeded");
  let kiosk = roles::find(&pool, "kiosk").await?.expect("seeded");
  assert!(admin.is_super);

  let (a, k) = (id(), id());
  users::create(&pool, a, "admin", "hash").await?;
  users::create(&pool, k, "kiosk", "hash").await?;
  users::set_roles(&pool, a, &[admin.id]).await?;
  users::set_roles(&pool, k, &[kiosk.id]).await?;

  let all = roles::for_user(&pool, a).await?;
  assert_eq!(all.len(), Resource::ALL.len());
  assert!(all.iter().all(|p| p.level == PermissionLevel::Delete));

  let kiosk_permissions = roles::for_user(&pool, k).await?;
  let level = |resource| kiosk_permissions.iter().find(|p| p.resource == resource).map(|p| p.level);
  assert_eq!(level(Resource::Attendance), Some(PermissionLevel::Write));
  assert_eq!(level(Resource::TeamMembers), Some(PermissionLevel::Read));
  assert_eq!(level(Resource::Users), None);
  assert_eq!(level(Resource::Statistics), None);
  Ok(())
}

#[tokio::test]
async fn both_roles_give_the_higher_level() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let admin = roles::find(&pool, "admin").await?.expect("seeded");
  let kiosk = roles::find(&pool, "kiosk").await?.expect("seeded");
  let user = id();
  users::create(&pool, user, "both", "hash").await?;
  users::set_roles(&pool, user, &[kiosk.id, admin.id]).await?;
  let permissions = roles::for_user(&pool, user).await?;
  assert_eq!(permissions.len(), Resource::ALL.len());
  assert!(permissions.iter().all(|p| p.level == PermissionLevel::Delete));
  Ok(())
}

#[tokio::test]
async fn signing_key_is_created_once() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let first = secrets::get_or_create(&pool, "jwt", b"first").await?;
  let second = secrets::get_or_create(&pool, "jwt", b"second").await?;
  assert_eq!(first, b"first");
  assert_eq!(second, b"first");
  Ok(())
}

#[tokio::test]
async fn every_change_is_announced() -> anyhow::Result<()> {
  let (_pg, pool) = test_db().await?;
  let mut listener = PgListener::connect_with(&pool).await?;
  listener.listen("changes").await?;

  let user = id();
  users::create(&pool, user, "kiosk", "hash").await?;
  let kiosk = roles::find(&pool, "kiosk").await?.expect("seeded");
  users::set_roles(&pool, user, &[kiosk.id]).await?;
  let member = member(&pool, "Ada", "Lovelace").await;
  server::repo::team_members::delete(&pool, member.id).await?;

  let mut seen = Vec::new();
  for _ in 0..4 {
    let note = tokio::time::timeout(std::time::Duration::from_secs(5), listener.recv()).await??;
    let json: serde_json::Value = serde_json::from_str(note.payload())?;
    seen.push((
      json["table"].as_str().unwrap_or_default().to_owned(),
      json["op"].as_str().unwrap_or_default().to_owned(),
      json["id"].as_str().unwrap_or_default().to_owned(),
    ));
  }
  let (user, member) = (user.to_string(), member.id.to_string());
  assert_eq!(
    seen,
    [
      ("users".into(), "INSERT".into(), user.clone()),
      ("users".into(), "UPDATE".into(), user),
      ("team_members".into(), "INSERT".into(), member.clone()),
      ("team_members".into(), "DELETE".into(), member),
    ]
  );
  Ok(())
}
