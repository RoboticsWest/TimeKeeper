use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use shared::Uuid;

use crate::platform;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
  pub server: String,
  pub token: Option<String>,
  pub location_id: Option<Uuid>,
  pub debounce_mins: u32,
  pub kiosk_mode: bool,
}

impl Default for Device {
  fn default() -> Self {
    Self {
      server: String::new(),
      token: None,
      location_id: None,
      debounce_mins: 5,
      kiosk_mode: false,
    }
  }
}

pub static DEVICE: GlobalSignal<Device> = Signal::global(|| {
  platform::load_text("device")
    .and_then(|text| serde_json::from_str(&text).ok())
    .unwrap_or_default()
});

pub fn update(change: impl FnOnce(&mut Device)) {
  let mut device = DEVICE.write();
  change(&mut device);
  if let Ok(text) = serde_json::to_string(&*device) {
    platform::save_text("device", &text);
  }
}

pub fn base_url() -> String {
  platform::origin().unwrap_or_else(|| DEVICE.read().server.trim().trim_end_matches('/').to_owned())
}

pub fn ws_url() -> String {
  let base = base_url();
  let base = base.strip_prefix("http").map_or(base.clone(), |rest| format!("ws{rest}"));
  format!("{base}/api/ws")
}

pub fn needs_server() -> bool {
  platform::origin().is_none()
}
