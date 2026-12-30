use std::{sync::LazyLock, time::Duration};

use argon2::{
  Argon2,
  password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use shared::{
  Timestamp, Uuid,
  api::{LoginResponse, Me, RESERVED_ADMIN},
};
use sqlx::PgPool;

use super::{Error, Result, throttle::Throttle};
use crate::{
  repo::{roles, secrets, users},
  secret::Secret,
};

const TOKEN_LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);
static LOGIN_THROTTLE: Throttle = Throttle::new(Duration::from_secs(60), 20);
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| hash("not a password").unwrap_or_default());

#[derive(Clone)]
pub struct Keys {
  encoding: EncodingKey,
  decoding: DecodingKey,
}

impl Keys {
  pub async fn load(pool: &PgPool) -> anyhow::Result<Self> {
    let mut generated = [0u8; 64];
    getrandom::fill(&mut generated).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    let secret = secrets::get_or_create(pool, "jwt", &generated).await?;
    Ok(Self {
      encoding: EncodingKey::from_secret(&secret)?,
      decoding: DecodingKey::from_secret(&secret)?,
    })
  }
}

#[derive(Serialize, Deserialize)]
struct Claims {
  sub: Uuid,
  iat: i64,
  exp: i64,
}

pub fn hash(password: &str) -> anyhow::Result<String> {
  let hash = Argon2::default()
    .hash_password(password.as_bytes())
    .map_err(|e| anyhow::anyhow!("can't hash password: {e}"))?;
  Ok(hash.to_string())
}

pub fn verify(password: &str, hash: &str) -> bool {
  PasswordHash::new(hash)
    .is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
}

pub fn issue(keys: &Keys, user_id: Uuid, now: Timestamp) -> anyhow::Result<String> {
  let claims = Claims { sub: user_id, iat: now.as_secs(), exp: (now + TOKEN_LIFETIME).as_secs() };
  Ok(jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &keys.encoding)?)
}

pub async fn me(pool: &PgPool, user_id: Uuid) -> Result<Me> {
  let user = users::get(pool, user_id).await?.ok_or(Error::Unauthorized)?;
  let permissions = roles::for_user(pool, user_id).await?;
  Ok(Me { user, permissions })
}

pub async fn authenticate(pool: &PgPool, keys: &Keys, token: &str) -> Result<Me> {
  let claims =
    jsonwebtoken::decode::<Claims>(token, &keys.decoding, &Validation::new(Algorithm::HS256))
      .map_err(|_| Error::Unauthorized)?
      .claims;
  me(pool, claims.sub).await
}

pub async fn login(
  pool: &PgPool,
  keys: &Keys,
  username: &str,
  password: &Secret<String>,
) -> Result<LoginResponse> {
  if !LOGIN_THROTTLE.allowed() {
    return Err(Error::TooMany("Too many failed sign-ins. Wait a minute and try again".into()));
  }
  let login = users::find_login(pool, username.trim()).await?;
  let hash = login.as_ref().map_or(DUMMY_HASH.as_str(), |l| l.password_hash.as_str());
  let password = password.expose().clone();
  let hash = hash.to_owned();
  let valid = tokio::task::spawn_blocking(move || verify(&password, &hash))
    .await
    .map_err(anyhow::Error::from)?;
  let Some(login) = login.filter(|_| valid) else {
    LOGIN_THROTTLE.failed();
    return Err(Error::Invalid("Wrong username or password".into()));
  };
  let me = me(pool, login.id).await?;
  let token = issue(keys, login.id, Timestamp::now())?;
  Ok(LoginResponse { token, me })
}

pub async fn ensure_admin(pool: &PgPool, password: Option<&Secret<String>>) -> anyhow::Result<()> {
  let existing = users::find_login(pool, RESERVED_ADMIN).await?;
  let id = match (existing, password) {
    (None, None) => {
      tracing::warn!("no admin login: set TIMEKEEPER_ADMIN_PASSWORD to create it");
      return Ok(());
    }
    (None, Some(password)) => {
      let id = Uuid::now_v7();
      users::create(pool, id, RESERVED_ADMIN, &hash(password.expose())?).await?;
      tracing::info!("admin login created");
      id
    }
    (Some(login), Some(password)) if !verify(password.expose(), &login.password_hash) => {
      users::set_password_hash(pool, login.id, &hash(password.expose())?).await?;
      tracing::info!("admin password updated");
      login.id
    }
    (Some(login), _) => login.id,
  };
  let admin =
    roles::find(pool, "admin").await?.ok_or_else(|| anyhow::anyhow!("admin role missing"))?;
  let mut role_ids = users::get(pool, id).await?.map(|u| u.role_ids).unwrap_or_default();
  if !role_ids.contains(&admin.id) {
    role_ids.push(admin.id);
    users::set_roles(pool, id, &role_ids).await?;
  }
  Ok(())
}

pub fn is_reserved(username: &str) -> bool {
  username.trim().eq_ignore_ascii_case(RESERVED_ADMIN)
}
