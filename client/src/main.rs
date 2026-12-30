mod api;
mod device;
mod fmt;
mod live;
mod pages;
mod platform;
mod route;
mod scan;
mod ui;

use dioxus::prelude::*;
use shared::{
  api::{LoginRequest, LoginResponse, Status},
  model::{PermissionLevel as Level, Resource},
};

use crate::{
  live::{LINK, Link, can},
  route::Route,
};

const TAILWIND: Asset = asset!("/assets/tailwind.css");
pub const LOGO: Asset = asset!("/brand/logos/logo-blue.svg");
const ICON: Asset = asset!("/brand/icons/icon-inverted.svg");
const FONTS: [(&str, Asset); 4] = [
  (
    "jetbrains-mono-latin-wght-normal.woff2",
    asset!("/brand/fonts/jetbrains-mono-latin-wght-normal.woff2"),
  ),
  (
    "jetbrains-mono-latin-wght-italic.woff2",
    asset!("/brand/fonts/jetbrains-mono-latin-wght-italic.woff2"),
  ),
  (
    "jetbrains-mono-latin-ext-wght-normal.woff2",
    asset!("/brand/fonts/jetbrains-mono-latin-ext-wght-normal.woff2"),
  ),
  (
    "jetbrains-mono-latin-ext-wght-italic.woff2",
    asset!("/brand/fonts/jetbrains-mono-latin-ext-wght-italic.woff2"),
  ),
];

fn font_faces() -> String {
  FONTS.iter().fold(include_str!("../brand/fonts.css").to_owned(), |css, (file, asset)| {
    css.replace(&format!("./fonts/{file}"), &asset.to_string())
  })
}

fn main() {
  #[cfg(not(target_arch = "wasm32"))]
  let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
  #[cfg(feature = "desktop")]
  {
    use dioxus::desktop::{Config, WindowBuilder};
    let window = WindowBuilder::new().with_title("TimeKeeper").with_maximized(true);
    dioxus::LaunchBuilder::desktop()
      .with_cfg(Config::new().with_window(window).with_menu(None))
      .launch(App);
  }
  #[cfg(not(feature = "desktop"))]
  dioxus::launch(App);
}

#[component]
fn App() -> Element {
  rsx! {
    document::Title { "TimeKeeper" }
    document::Link { rel: "icon", href: ICON }
    document::Style { {font_faces()} }
    document::Stylesheet { href: TAILWIND }
    Router::<Route> {}
    ui::Toasts {}
  }
}

#[component]
fn Missing(rest: Vec<String>) -> Element {
  navigator().replace(Route::Kiosk {});
  rsx! {}
}

#[component]
fn Shell() -> Element {
  if live::signed_in() {
    rsx! {
      Frame {}
    }
  } else {
    rsx! {
      Login {}
    }
  }
}

struct NavItem {
  route: Route,
  label: &'static str,
  needs: Option<(Resource, Level)>,
}

fn nav() -> [(&'static str, Vec<NavItem>); 2] {
  let item = |route, label, needs| NavItem { route, label, needs };
  [
    (
      "Operations",
      vec![
        item(Route::Kiosk {}, "Kiosk", None),
        item(Route::Team {}, "Team", Some((Resource::TeamMembers, Level::Read))),
        item(Route::Sessions {}, "Sessions", Some((Resource::Sessions, Level::Read))),
        item(Route::Locations {}, "Locations", Some((Resource::Locations, Level::Read))),
        item(Route::AttendancePage {}, "Attendance", Some((Resource::Attendance, Level::Read))),
        item(
          Route::Notifications {},
          "Notifications",
          Some((Resource::Notifications, Level::Read)),
        ),
        item(Route::Leaderboard {}, "Leaderboard", Some((Resource::Statistics, Level::Read))),
        item(Route::Achievements {}, "Achievements", Some((Resource::Statistics, Level::Read))),
        item(Route::Statistics {}, "Statistics", Some((Resource::Statistics, Level::Read))),
      ],
    ),
    (
      "Admin",
      vec![
        item(Route::Users {}, "Users", Some((Resource::Users, Level::Read))),
        item(Route::Setup {}, "Setup", Some((Resource::Settings, Level::Write))),
        item(Route::DevicePage {}, "This device", None),
      ],
    ),
  ]
}

#[component]
fn Frame() -> Element {
  use_future(live::run);
  let route = use_route::<Route>();
  let mut dismissed = use_signal(|| false);
  #[cfg(feature = "desktop")]
  use_effect(|| {
    let kiosk = device::DEVICE.read().kiosk_mode;
    let window = dioxus::desktop::window();
    window.set_fullscreen(kiosk);
    window.set_always_on_top(kiosk);
  });
  let username = live::ME.read().as_ref().map(|me| me.user.username.clone()).unwrap_or_default();
  let blocked = live::ME.read().is_some()
    && nav()
      .into_iter()
      .flat_map(|(_, items)| items)
      .find(|item| item.route == route)
      .and_then(|item| item.needs)
      .is_some_and(|(resource, level)| !can(resource, level));
  let maintenance = live::SETTINGS.read().as_ref().filter(|s| s.maintenance_mode).map(|s| {
    let text = s.maintenance_message.trim();
    if text.is_empty() {
      "TimeKeeper is under maintenance. Some things may not work.".to_owned()
    } else {
      text.to_owned()
    }
  });
  rsx! {
    div { class: "drawer lg:drawer-open min-h-screen",
      input { id: "nav", r#type: "checkbox", class: "drawer-toggle" }
      div { class: "drawer-content flex flex-col bg-base-200",
        div { class: "navbar bg-base-100 border-b border-base-300 lg:hidden",
          label { r#for: "nav", class: "btn btn-ghost", "\u{2630}" }
          img { src: LOGO, class: "h-8" }
        }
        if let Some(text) = maintenance.filter(|_| !dismissed()) {
          div {
            role: "alert",
            class: "alert alert-warning rounded-none",
            span { "{text}" }
            button {
              class: "btn btn-sm btn-ghost",
              onclick: move |_| dismissed.set(true),
              "Dismiss"
            }
          }
        }
        match LINK() {
            Link::Online => rsx! {},
            Link::Connecting => rsx! {
              div { class: "alert alert-info rounded-none py-1", "Connecting to the server\u{2026}" }
            },
            Link::Offline => rsx! {
              div { class: "alert alert-error rounded-none py-1", "Lost the server. Trying again\u{2026}" }
            },
        }
        main { class: "flex-1",
          if blocked {
            ui::Page { title: "No access",
              ui::Empty { text: "This login can't open this page." }
            }
          } else {
            Outlet::<Route> {}
          }
        }
      }
      div { class: "drawer-side z-40",
        label { r#for: "nav", class: "drawer-overlay" }
        aside { class: "bg-base-100 min-h-full w-60 border-r border-base-300 flex flex-col",
          div { class: "p-4",
            img { src: LOGO, class: "h-10" }
          }
          ul { class: "menu w-full flex-1",
            for (group, items) in nav() {
              li { class: "menu-title", "{group}" }
              for item in items.into_iter().filter(|i| i.needs.is_none_or(|(r, l)| can(r, l))) {
                li {
                  Link {
                    to: item.route.clone(),
                    class: if item.route == route { "menu-active" } else { "" },
                    "{item.label}"
                  }
                }
              }
            }
          }
          div { class: "p-4 border-t border-base-300 flex items-center justify-between gap-2",
            span { class: "text-sm truncate", "{username}" }
            button {
              class: "btn btn-sm",
              onclick: move |_| live::sign_out(),
              "Sign out"
            }
          }
        }
      }
    }
  }
}

#[component]
fn Login() -> Element {
  let mut username = use_signal(String::new);
  let mut password = use_signal(String::new);
  let mut server = use_signal(|| device::DEVICE.peek().server.clone());
  let mut busy = use_signal(|| false);
  let mut error = use_signal(|| None::<String>);
  let status = use_resource(move || async move {
    let _ = server();
    api::get::<Status>("status").await.ok()
  });
  let has_logo = status.read().as_ref().and_then(|s| s.as_ref()).is_some_and(|s| s.has_logo);
  let submit = move |event: FormEvent| async move {
    event.prevent_default();
    busy.set(true);
    error.set(None);
    if device::needs_server() {
      device::update(|d| d.server = server().trim().to_owned());
    }
    let request = LoginRequest { username: username(), password: password() };
    match api::post::<LoginResponse>("login", &request).await {
      Ok(response) => live::sign_in(response.token, response.me),
      Err(message) => error.set(Some(message)),
    }
    busy.set(false);
  };
  rsx! {
    div { class: "min-h-screen flex items-center justify-center bg-base-200 p-4",
      form {
        class: "card bg-base-100 w-full max-w-sm shadow",
        onsubmit: submit,
        div { class: "card-body gap-3",
          div { class: "flex flex-col items-center gap-3 mb-2",
            img { src: LOGO, class: "h-12" }
            if has_logo {
              img {
                src: "{device::base_url()}/api/logo",
                class: "max-h-24",
              }
            }
            h1 { class: "text-xl font-bold", "TimeKeeper" }
          }
          if device::needs_server() {
            ui::Field {
              label: "Server",
              hint: "For example https://timekeeper.roboticswest.org",
              input {
                class: "input w-full",
                value: "{server}",
                oninput: move |e| server.set(e.value()),
              }
            }
          }
          ui::Field { label: "Username",
            input {
              class: "input w-full",
              autocomplete: "username",
              value: "{username}",
              oninput: move |e| username.set(e.value()),
            }
          }
          ui::Field { label: "Password",
            input {
              class: "input w-full",
              r#type: "password",
              autocomplete: "current-password",
              value: "{password}",
              oninput: move |e| password.set(e.value()),
            }
          }
          if let Some(message) = error() {
            div { role: "alert", class: "alert alert-error", "{message}" }
          }
          button {
            class: "btn btn-primary",
            r#type: "submit",
            disabled: busy(),
            "Sign in"
          }
        }
      }
    }
  }
}
