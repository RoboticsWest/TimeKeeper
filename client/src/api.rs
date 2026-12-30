use dioxus::prelude::*;
use std::sync::OnceLock;

use reqwest::{Method, StatusCode};
use serde::{Serialize, de::DeserializeOwned};
use shared::api::ApiError;

use crate::{device, live};

fn client() -> &'static reqwest::Client {
  static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
  CLIENT.get_or_init(reqwest::Client::new)
}

enum Body {
  Empty,
  Json(serde_json::Value),
  Raw(Vec<u8>, String),
}

async fn call<T: DeserializeOwned>(method: Method, path: &str, body: Body) -> Result<T, String> {
  let url = format!("{}/api/{path}", device::base_url());
  let mut request = client().request(method, url);
  if let Some(token) = device::DEVICE.peek().token.clone() {
    request = request.bearer_auth(token);
  }
  request = match body {
    Body::Empty => request,
    Body::Json(value) => request.json(&value),
    Body::Raw(bytes, mime) => request.header("content-type", mime).body(bytes),
  };
  let response = request.send().await.map_err(|_| "Can't reach the server".to_owned())?;
  let status = response.status();
  let text = response.text().await.map_err(|_| "The server's answer was cut off".to_owned())?;
  if status == StatusCode::UNAUTHORIZED && path != "login" {
    live::sign_out();
    return Err("Sign in again".into());
  }
  if !status.is_success() {
    let message = serde_json::from_str::<ApiError>(&text).map(|e| e.error);
    return Err(message.unwrap_or_else(|_| format!("The server answered {status}")));
  }
  serde_json::from_str(if text.is_empty() { "null" } else { &text })
    .map_err(|_| "The server's answer didn't make sense".to_owned())
}

fn json(body: &impl Serialize) -> Body {
  Body::Json(serde_json::to_value(body).unwrap_or_default())
}

pub async fn get<T: DeserializeOwned>(path: &str) -> Result<T, String> {
  call(Method::GET, path, Body::Empty).await
}

pub async fn post<T: DeserializeOwned>(path: &str, body: &impl Serialize) -> Result<T, String> {
  call(Method::POST, path, json(body)).await
}

pub async fn post_empty<T: DeserializeOwned>(path: &str) -> Result<T, String> {
  call(Method::POST, path, Body::Empty).await
}

pub async fn put<T: DeserializeOwned>(path: &str, body: &impl Serialize) -> Result<T, String> {
  call(Method::PUT, path, json(body)).await
}

pub async fn delete(path: &str) -> Result<(), String> {
  call(Method::DELETE, path, Body::Empty).await
}

pub async fn upload<T: DeserializeOwned>(
  method: Method,
  path: &str,
  bytes: Vec<u8>,
  mime: &str,
) -> Result<T, String> {
  call(method, path, Body::Raw(bytes, mime.to_owned())).await
}
