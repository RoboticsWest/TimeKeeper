use dioxus::prelude::*;
use shared::{Uuid, model::Location};

use crate::{
  device::{self, DEVICE},
  live, ui,
};

#[component]
pub fn DevicePage() -> Element {
  let device = DEVICE();
  let mut locations: Vec<Location> = live::LOCATIONS.read().values().cloned().collect();
  locations.sort_by(|a, b| a.name.cmp(&b.name));
  let location = device.location_id.map(|id| id.to_string()).unwrap_or_default();
  rsx! {
    ui::Page {
      title: "This device",
      subtitle: "Settings kept on this device only",
      div { class: "card bg-base-100 max-w-2xl",
        div { class: "card-body",
          ui::Field {
            label: "Location",
            hint: "Card and PIN check-ins on this device go to sessions here.",
            select {
              class: "select w-full",
              value: "{location}",
              onchange: move |e| {
                  let id = e.value().parse::<Uuid>().ok();
                  device::update(|d| d.location_id = id);
              },
              option { value: "", "None" }
              for l in locations {
                option {
                  value: "{l.id}",
                  selected: Some(l.id) == device.location_id,
                  "{l.name}"
                }
              }
            }
          }
          ui::Field {
            label: "Scan debounce (minutes)",
            hint: "How long the same member must wait between scans, so a double scan doesn't check them straight out. 0 turns it off.",
            input {
              class: "input w-32",
              r#type: "number",
              min: "0",
              value: "{device.debounce_mins}",
              onchange: move |e| {
                  let mins = e.value().parse().unwrap_or(0);
                  device::update(|d| d.debounce_mins = mins);
              },
            }
          }
          if device::needs_server() {
            ui::Field {
              label: "Server",
              hint: "Changing it signs you out.",
              input {
                class: "input w-full",
                value: "{device.server}",
                onchange: move |e| {
                    let server = e.value().trim().to_owned();
                    device::update(|d| d.server = server);
                    live::sign_out();
                },
              }
            }
            label { class: "label gap-3 mt-2",
              input {
                r#type: "checkbox",
                class: "toggle",
                checked: device.kiosk_mode,
                onchange: move |e| {
                    let on = e.checked();
                    device::update(|d| d.kiosk_mode = on);
                },
              }
              "Kiosk mode: full screen and always on top"
            }
          }
        }
      }
    }
  }
}
