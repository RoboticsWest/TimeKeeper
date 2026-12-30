use shared::{
  Uuid,
  api::{NewUser, UserUpdate},
  model::User,
};
use sqlx::PgPool;

use super::{Error, Result, auth, found, invalid};
use crate::repo::users;

const RESERVED: &str = "The admin login is managed by the server's settings";

pub async fn create(pool: &PgPool, new: NewUser) -> Result<User> {
  let username = new.username.trim();
  if username.is_empty() || new.password.is_empty() {
    return Err(invalid("Username and password are required"));
  }
  if auth::is_reserved(username) {
    return Err(invalid(RESERVED));
  }
  if users::find_login(pool, username).await?.is_some() {
    return Err(Error::Conflict("That username is taken".into()));
  }
  let id = Uuid::now_v7();
  users::create(pool, id, username, &auth::hash(&new.password)?).await?;
  users::set_roles(pool, id, &new.role_ids).await?;
  found(users::get(pool, id).await?, "User")
}

pub async fn update(pool: &PgPool, id: Uuid, update: UserUpdate) -> Result<User> {
  let user = found(users::get(pool, id).await?, "User")?;
  if auth::is_reserved(&user.username) {
    return Err(invalid(RESERVED));
  }
  if let Some(username) = update.username.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
    if auth::is_reserved(username) {
      return Err(invalid(RESERVED));
    }
    users::rename(pool, id, username).await?;
  }
  if let Some(password) = update.password.filter(|p| !p.is_empty()) {
    users::set_password_hash(pool, id, &auth::hash(&password)?).await?;
  }
  if let Some(role_ids) = update.role_ids {
    users::set_roles(pool, id, &role_ids).await?;
  }
  found(users::get(pool, id).await?, "User")
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
  let user = found(users::get(pool, id).await?, "User")?;
  if auth::is_reserved(&user.username) {
    return Err(invalid(RESERVED));
  }
  users::delete(pool, id).await?;
  Ok(())
}
