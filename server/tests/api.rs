mod common;

use std::time::Duration;

use axum::{
  Router,
  body::Body,
  http::{Method, Request, StatusCode},
};
use futures_util::{SinkExt as _, StreamExt as _};
use http_body_util::BodyExt as _;
use postgresql_embedded::PostgreSQL;
use serde_json::{Value, json};
use server::{
  http::{self, AppState},
  repo::{attendance, roles},
  secret::Secret,
  service::{auth, sessions},
};
use shared::{
  Timestamp,
  model::{CheckoutKind, CheckoutSource},
};
use sqlx::PgPool;
use tokio::{net::TcpListener, sync::broadcast};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

const PASSWORD: &str = "correct horse battery";

struct App {
  _pg: PostgreSQL,
  pool: PgPool,
  router: Router,
  state: AppState,
}

async fn configure(pool: &PgPool, change: impl FnOnce(&mut shared::model::Settings)) {
  let mut settings = server::repo::settings::get(pool).await.expect("settings");
  change(&mut settings);
  server::repo::settings::update(pool, &settings).await.expect("settings saved");
}

async fn app() -> App {
  let (pg, pool) = common::test_db().await.expect("database");
  auth::ensure_admin(&pool, Some(&Secret::from(PASSWORD.to_owned()))).await.expect("admin");
  let keys = auth::Keys::load(&pool).await.expect("keys");
  let (events, _) = broadcast::channel(256);
  let state = AppState { pool: pool.clone(), keys, events };
  App { _pg: pg, pool, router: http::router(state.clone(), None), state }
}

impl App {
  async fn call(
    &self,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
  ) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
      request = request.header("authorization", format!("Bearer {token}"));
    }
    let body = match body {
      Some(body) => {
        request = request.header("content-type", "application/json");
        Body::from(body.to_string())
      }
      None => Body::empty(),
    };
    let response =
      self.router.clone().oneshot(request.body(body).expect("request")).await.expect("response");
    let status = response.status();
    let bytes = response.into_body().collect().await.expect("body").to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
  }

  async fn login(&self, username: &str, password: &str) -> String {
    let (status, body) = self
      .call(
        Method::POST,
        "/api/login",
        None,
        Some(json!({"username": username, "password": password})),
      )
      .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["token"].as_str().expect("token").to_owned()
  }

  async fn kiosk(&self, admin: &str) -> String {
    let role = roles::find(&self.pool, "kiosk").await.expect("roles").expect("kiosk role");
    let user =
      json!({"username": "front-desk", "password": "kiosk password", "role_ids": [role.id]});
    let (status, body) = self.call(Method::POST, "/api/users", Some(admin), Some(user)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    self.login("front-desk", "kiosk password").await
  }

  async fn create(&self, token: &str, path: &str, body: Value) -> Value {
    let (status, body) = self.call(Method::POST, path, Some(token), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    body
  }
}

fn member(first: &str, pin: &str) -> Value {
  json!({"first_name": first, "last_name": "Tester", "member_type": "student", "quick_pin": pin})
}

fn session_now(location: &Value, minutes_ago: u64, minutes_left: u64) -> Value {
  let start = Timestamp::now() - Duration::from_secs(minutes_ago * 60);
  let end = Timestamp::now() + Duration::from_secs(minutes_left * 60);
  json!({"start_time": start, "end_time": end, "location_id": location["id"], "finished": false})
}

#[tokio::test]
async fn logins_are_checked_and_needed() {
  let app = app().await;
  let (status, _) = app
    .call(Method::POST, "/api/login", None, Some(json!({"username": "admin", "password": "wrong"})))
    .await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  let (status, body) = app.call(Method::GET, "/api/status", None, None).await;
  assert_eq!(status, StatusCode::OK);
  assert_eq!(body["maintenance_mode"], false);
  let (status, _) =
    app.call(Method::POST, "/api/locations", None, Some(json!({"name": "Lab"}))).await;
  assert_eq!(status, StatusCode::UNAUTHORIZED);
  let (status, _) = app
    .call(Method::POST, "/api/locations", Some("not a token"), Some(json!({"name": "Lab"})))
    .await;
  assert_eq!(status, StatusCode::UNAUTHORIZED);
  let admin = app.login("admin", PASSWORD).await;
  app.create(&admin, "/api/locations", json!({"name": "Lab"})).await;
  let (status, _) = app.call(Method::GET, "/healthz", None, None).await;
  assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_reserved_admin_cannot_be_changed_through_the_api() {
  let app = app().await;
  let admin = app.login("admin", PASSWORD).await;
  let me = auth::authenticate(&app.pool, &app.state.keys, &admin).await.expect("me");
  let path = format!("/api/users/{}", me.user.id);
  let (status, _) = app.call(Method::DELETE, &path, Some(&admin), None).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  let (status, _) =
    app.call(Method::PUT, &path, Some(&admin), Some(json!({"password": "new one"}))).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  let new = json!({"username": "Admin", "password": "x", "role_ids": []});
  let (status, _) = app.call(Method::POST, "/api/users", Some(&admin), Some(new)).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  app.login("admin", PASSWORD).await;
}

#[tokio::test]
async fn kiosks_can_check_in_but_not_manage() {
  let app = app().await;
  let admin = app.login("admin", PASSWORD).await;
  let kiosk = app.kiosk(&admin).await;
  let (status, _) =
    app.call(Method::POST, "/api/team-members", Some(&kiosk), Some(member("Ada", "1234"))).await;
  assert_eq!(status, StatusCode::FORBIDDEN);
  let (status, _) = app.call(Method::POST, "/api/purge", Some(&kiosk), None).await;
  assert_eq!(status, StatusCode::FORBIDDEN);
  let ada = app.create(&admin, "/api/team-members", member("Ada", "1234")).await;
  let lab = app.create(&admin, "/api/locations", json!({"name": "Lab"})).await;
  app.create(&admin, "/api/sessions", session_now(&lab, 10, 120)).await;
  let check = json!({"method": {"by": "pin", "value": "1234"}, "location_id": lab["id"]});
  let (status, _) = app.call(Method::POST, "/api/check", Some(&kiosk), Some(check.clone())).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  configure(&app.pool, |s| s.quick_pin_enabled = true).await;
  let result = app.create(&kiosk, "/api/check", check).await;
  assert_eq!(result["outcome"], "checked_in", "{result}");
  assert_eq!(result["team_member_id"], ada["id"]);

  let me = auth::authenticate(&app.pool, &app.state.keys, &kiosk).await.expect("me");
  server::repo::users::set_roles(&app.pool, me.user.id, &[]).await.expect("roles removed");
  let check = json!({"method": {"by": "pin", "value": "1234"}, "location_id": lab["id"]});
  let (status, _) = app.call(Method::POST, "/api/check", Some(&kiosk), Some(check)).await;
  assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn checking_in_and_out_by_tag_and_pin() {
  let app = app().await;
  let admin = app.login("admin", PASSWORD).await;
  let ada = app.create(&admin, "/api/team-members", member("Ada", "1234")).await;
  app
    .create(&admin, "/api/rfid-tags", json!({"team_member_id": ada["id"], "tag": "04:A2:B3:C4"}))
    .await;
  let lab = app.create(&admin, "/api/locations", json!({"name": "Lab"})).await;

  let tag = |value: &str, debounce: i64| json!({"method": {"by": "tag", "value": value}, "debounce_secs": debounce, "location_id": lab["id"]});
  let result = app.create(&admin, "/api/check", tag("04A2B3C4", 30)).await;
  assert_eq!(result["outcome"], "no_session", "{result}");

  app.create(&admin, "/api/sessions", session_now(&lab, 10, 120)).await;
  let result = app.create(&admin, "/api/check", tag("04a2b3c4", 30)).await;
  assert_eq!(result["outcome"], "checked_in", "{result}");
  assert_eq!(attendance::open(&app.pool).await.expect("open").len(), 1);

  let result = app.create(&admin, "/api/check", tag("04A2B3C4", 30)).await;
  assert_eq!(result["outcome"], "too_soon", "{result}");
  let result = app.create(&admin, "/api/check", tag("04A2B3C4", 0)).await;
  assert_eq!(result["outcome"], "checked_out", "{result}");
  assert_eq!(result["late"], false);
  let rows = attendance::list(&app.pool).await.expect("rows");
  assert_eq!(rows[0].checkout_source, Some(CheckoutSource::Rfid));

  let result = app.create(&admin, "/api/check", tag("DEADBEEF", 0)).await;
  assert_eq!(result["outcome"], "unknown_tag", "{result}");
  configure(&app.pool, |s| s.quick_pin_enabled = true).await;
  let pin = json!({"method": {"by": "pin", "value": "9999"}, "location_id": lab["id"]});
  let (status, body) = app.call(Method::POST, "/api/check", Some(&admin), Some(pin)).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  assert_eq!(body["error"], "PIN not recognised");
  let elsewhere = app.create(&admin, "/api/locations", json!({"name": "Workshop"})).await;
  let pin = json!({"method": {"by": "pin", "value": "1234"}, "location_id": elsewhere["id"]});
  let result = app.create(&admin, "/api/check", pin).await;
  assert_eq!(result["outcome"], "no_session", "{result}");
}

#[tokio::test]
async fn sessions_past_their_grace_are_finished_and_members_checked_out() {
  let app = app().await;
  let ada = common::member(&app.pool, "Ada", "Tester").await;
  let lab = common::location(&app.pool, "Lab").await;
  let start = Timestamp::now() - Duration::from_secs(4 * 3600);
  let end = Timestamp::now() - Duration::from_secs(2 * 3600);
  let session = server::repo::sessions::create(
    &app.pool,
    common::id(),
    server::repo::sessions::Fields {
      start_time: start,
      end_time: end,
      location_id: lab.id,
      finished: false,
    },
  )
  .await
  .expect("session");
  attendance::check_in(&app.pool, common::id(), ada.id, session.id, start).await.expect("check in");

  sessions::finish_past(&app.pool, Timestamp::now()).await.expect("finished");
  assert_eq!(
    attendance::open(&app.pool).await.expect("open").len(),
    1,
    "still within the grace period"
  );
  configure(&app.pool, |s| s.auto_checkout_after_secs = 3600).await;
  sessions::finish_past(&app.pool, Timestamp::now()).await.expect("finished");
  let rows = attendance::list(&app.pool).await.expect("rows");
  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0].check_out_time, Some(end));
  assert_eq!(rows[0].checkout_kind, Some(CheckoutKind::Auto));
  assert_eq!(rows[0].checkout_source, Some(CheckoutSource::Auto));
  let session =
    server::repo::sessions::get(&app.pool, session.id).await.expect("get").expect("session");
  assert!(session.finished);
}

struct Socket {
  stream:
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
}

impl Socket {
  async fn open(address: std::net::SocketAddr, token: &str) -> (Self, Value) {
    let (stream, _) =
      tokio_tungstenite::connect_async(format!("ws://{address}/api/ws")).await.expect("connect");
    let mut socket = Self { stream };
    socket.send(json!({"type": "auth", "token": token})).await;
    let ready = socket.next().await;
    (socket, ready)
  }

  async fn send(&mut self, message: Value) {
    self.stream.send(Message::text(message.to_string())).await.expect("send");
  }

  async fn next(&mut self) -> Value {
    loop {
      let message = tokio::time::timeout(Duration::from_secs(10), self.stream.next())
        .await
        .expect("message in time")
        .expect("open")
        .expect("message");
      if let Message::Text(text) = message {
        return serde_json::from_str(&text).expect("json");
      }
    }
  }

  async fn next_for(&mut self, topic: &str) -> Value {
    loop {
      let message = self.next().await;
      if message["topic"] == topic {
        return message;
      }
    }
  }

  async fn subscribe(&mut self, topic: &str) -> Value {
    self.send(json!({"type": "subscribe", "topic": topic})).await;
    self.next_for(topic).await
  }
}

async fn serve(app: &App) -> (std::net::SocketAddr, CancellationToken) {
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
  let address = listener.local_addr().expect("address");
  let cancel = CancellationToken::new();
  tokio::spawn(server::changes::listen(app.pool.clone(), app.state.events.clone(), cancel.clone()));
  let router = app.router.clone();
  let stop = cancel.clone();
  tokio::spawn(async move {
    axum::serve(listener, router).with_graceful_shutdown(stop.cancelled_owned()).await
  });
  tokio::time::sleep(Duration::from_millis(300)).await;
  (address, cancel)
}

#[tokio::test]
async fn sockets_send_snapshots_then_changes() {
  let app = app().await;
  let (address, cancel) = serve(&app).await;
  let admin = app.login("admin", PASSWORD).await;
  let (mut socket, ready) = Socket::open(address, &admin).await;
  assert_eq!(ready["type"], "ready", "{ready}");
  assert_eq!(ready["me"]["user"]["username"], "admin");

  let snapshot = socket.subscribe("team_members").await;
  assert_eq!(snapshot["type"], "snapshot");
  assert_eq!(snapshot["data"], json!([]));

  let ada = app.create(&admin, "/api/team-members", member("Ada", "1234")).await;
  let upsert = socket.next_for("team_members").await;
  assert_eq!(upsert["type"], "upsert", "{upsert}");
  assert_eq!(upsert["data"]["id"], ada["id"]);
  assert_eq!(upsert["data"]["quick_pin"], "1234");

  let (status, _) = app
    .call(
      Method::DELETE,
      &format!("/api/team-members/{}", ada["id"].as_str().expect("id")),
      Some(&admin),
      None,
    )
    .await;
  assert_eq!(status, StatusCode::NO_CONTENT);
  let remove = socket.next_for("team_members").await;
  assert_eq!(remove["type"], "remove", "{remove}");
  assert_eq!(remove["id"], ada["id"]);

  app.create(&admin, "/api/team-members", member("Grace", "5678")).await;
  socket.next_for("team_members").await;
  let (status, _) = app.call(Method::POST, "/api/purge", Some(&admin), None).await;
  assert_eq!(status, StatusCode::NO_CONTENT);
  let reset = socket.next_for("team_members").await;
  assert_eq!(reset["type"], "snapshot", "{reset}");
  assert_eq!(reset["data"], json!([]));
  cancel.cancel();
}

#[tokio::test]
async fn sockets_only_show_what_the_login_may_see() {
  let app = app().await;
  let (address, cancel) = serve(&app).await;
  let admin = app.login("admin", PASSWORD).await;
  let kiosk = app.kiosk(&admin).await;
  app.create(&admin, "/api/team-members", member("Ada", "1234")).await;

  let (status, _) = app.call(Method::GET, "/api/ws", None, None).await;
  assert_ne!(status, StatusCode::OK);
  let (mut socket, ready) = Socket::open(address, &kiosk).await;
  assert_eq!(ready["type"], "ready", "{ready}");
  let snapshot = socket.subscribe("team_members").await;
  assert_eq!(snapshot["data"][0]["first_name"], "Ada");
  assert_eq!(snapshot["data"][0]["quick_pin"], Value::Null);
  let denied = socket.subscribe("users").await;
  assert_eq!(denied["type"], "error", "{denied}");
  let settings = socket.subscribe("settings").await;
  assert_eq!(settings["type"], "snapshot");
  assert!(settings["data"].get("discord_bot_token").is_none());

  let (stream, _) =
    tokio_tungstenite::connect_async(format!("ws://{address}/api/ws")).await.expect("connect");
  let mut bad = Socket { stream };
  bad.send(json!({"type": "auth", "token": "nope"})).await;
  let answer = bad.next().await;
  assert_eq!(answer["type"], "error", "{answer}");
  cancel.cancel();
}

#[tokio::test]
async fn settings_are_checked_before_saving() {
  let app = app().await;
  let admin = app.login("admin", PASSWORD).await;
  let mut settings =
    serde_json::to_value(server::repo::settings::get(&app.pool).await.expect("settings"))
      .expect("json");
  settings["timezone"] = json!("Australia/Perth");
  let saved = app.call(Method::PUT, "/api/settings", Some(&admin), Some(settings.clone())).await;
  assert_eq!(saved.0, StatusCode::OK, "{}", saved.1);
  for (field, value) in [
    ("timezone", json!("Mars/Olympus")),
    ("check_in_window_secs", json!(-1)),
    ("discord_guild_id", json!("not a number")),
    ("discord_end_reminder_message", json!("  ")),
  ] {
    let mut bad = settings.clone();
    bad[field] = value;
    let (status, body) = app.call(Method::PUT, "/api/settings", Some(&admin), Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {body}");
  }
  let kiosk = app.kiosk(&admin).await;
  let (status, _) = app.call(Method::PUT, "/api/settings", Some(&kiosk), Some(settings)).await;
  assert_eq!(status, StatusCode::FORBIDDEN);
}
