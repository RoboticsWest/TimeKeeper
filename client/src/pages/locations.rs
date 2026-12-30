use dioxus::prelude::*;
use shared::{
  api::{Count, LocationInput},
  model::{Location, PermissionLevel as Level, Resource},
};

use crate::{
  api, fmt,
  icons::{I, Icon},
  live::{self, can},
  ui::{self, done},
};

#[derive(Clone, PartialEq)]
enum Dialog {
  Edit(Option<Location>),
  Delete(Location),
  Clear,
}

#[component]
pub fn Locations() -> Element {
  let mut search = use_signal(String::new);
  let mut dialog = use_signal(|| None::<Dialog>);
  let write = can(Resource::Locations, Level::Write);
  let delete = can(Resource::Locations, Level::Delete);
  let sessions = live::SESSIONS.read();
  let mut locations: Vec<(Location, usize)> = live::LOCATIONS
    .read()
    .values()
    .filter(|l| ui::matches(&search(), &[&l.name]))
    .map(|l| (l.clone(), sessions.values().filter(|s| s.location_id == l.id).count()))
    .collect();
  locations.sort_by(|a, b| a.0.name.cmp(&b.0.name));
  rsx! {
    ui::Page {
      title: "Locations",
      subtitle: fmt::plural(live::LOCATIONS.read().len(), "location", "locations"),
      actions: rsx! {
        if write {
          button {
            class: "btn btn-primary gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Edit(None))),
            Icon { i: I::Plus }
            "Add location"
          }
        }
        if delete {
          button {
            class: "btn btn-ghost text-error gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Clear)),
            Icon { i: I::Trash }
            "Clear unused"
          }
        }
      },
      input {
        class: "input w-full",
        placeholder: "Search locations\u{2026}",
        value: "{search}",
        oninput: move |e| search.set(e.value()),
      }
      div { class: "card bg-base-100 overflow-x-auto",
        table { class: "table",
          thead {
            tr {
              th { "Name" }
              th { "Sessions" }
              th {}
            }
          }
          tbody {
            for (location, used) in locations {
              tr { key: "{location.id}",
                td { class: "font-semibold", "{location.name}" }
                td { "{used}" }
                td { class: "text-right",
                  if write {
                    button {
                      class: "btn btn-sm btn-ghost btn-square",
                      title: "Rename",
                      onclick: {
                          let l = location.clone();
                          move |_| dialog.set(Some(Dialog::Edit(Some(l.clone()))))
                      },
                      Icon { i: I::Pencil }
                    }
                  }
                  if delete && used == 0 {
                    button {
                      class: "btn btn-sm btn-ghost btn-square text-error",
                      title: "Delete",
                      onclick: {
                          let l = location.clone();
                          move |_| dialog.set(Some(Dialog::Delete(l.clone())))
                      },
                      Icon { i: I::Trash }
                    }
                  }
                }
              }
            }
          }
        }
        if live::LOCATIONS.read().is_empty() {
          ui::Empty { text: "No locations yet. Add one, or import a schedule in Setup." }
        }
      }
    }
    match dialog() {
        None => rsx! {},
        Some(Dialog::Edit(location)) => rsx! {
          LocationDialog { location, on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Delete(location)) => rsx! {
          ui::Confirm {
            title: "Delete location",
            message: format!("Delete {}?", location.name),
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                let name = location.name.clone();
                spawn(async move {
                    done(
                        api::delete(&format!("locations/{}", location.id)).await,
                        &format!("{name} deleted"),
                    );
                });
            },
          }
        },
        Some(Dialog::Clear) => rsx! {
          ui::Confirm {
            title: "Clear unused locations",
            message: "Delete every location no session uses?",
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    if let Some(Count { count }) = done(
                        api::post_empty::<Count>("locations/clear").await,
                        "",
                    ) {
                        ui::toast(
                            ui::Tone::Success,
                            "Deleted",
                            &fmt::plural(
                                usize::try_from(count).unwrap_or(0),
                                "location",
                                "locations",
                            ),
                        );
                    }
                });
            },
          }
        },
    }
  }
}

#[component]
fn LocationDialog(location: Option<Location>, on_close: EventHandler) -> Element {
  let id = location.as_ref().map(|l| l.id);
  let mut name = use_signal(|| location.as_ref().map(|l| l.name.clone()).unwrap_or_default());
  let save = move |event: FormEvent| async move {
    event.prevent_default();
    let input = LocationInput { name: name().trim().to_owned() };
    let saved = match id {
      Some(id) => api::put::<Location>(&format!("locations/{id}"), &input).await,
      None => api::post::<Location>("locations", &input).await,
    };
    if done(saved, &format!("{} saved", input.name)).is_some() {
      on_close.call(());
    }
  };
  rsx! {
    ui::Modal {
      title: if id.is_some() { "Rename location" } else { "Add location" },
      on_close,
      form { onsubmit: save,
        ui::Field { label: "Name",
          input {
            class: "input w-full",
            required: true,
            autofocus: true,
            value: "{name}",
            oninput: move |e| name.set(e.value()),
          }
        }
        div { class: "modal-action",
          button {
            class: "btn btn-ghost",
            r#type: "button",
            onclick: move |_| on_close.call(()),
            "Cancel"
          }
          button { class: "btn btn-primary", r#type: "submit", "Save" }
        }
      }
    }
  }
}
