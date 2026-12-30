mod api;
mod device;
mod fmt;
mod icons;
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
  icons::{I, Icon},
  live::{LINK, Link, can},
  route::Route,
};

const TAILWIND: Asset = asset!("/assets/tailwind.css");
pub const LOGO: Asset = asset!("/brand/logos/logo-blue.svg");
const LOGO_WHITE: Asset = asset!("/brand/logos/logo-white.svg");
const CHEVRONS: Asset = asset!("/brand/logos/chevrons-white.svg");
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
  use_effect(|| device::DEVICE.read().theme.apply());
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
  icon: I,
  needs: Option<(Resource, Level)>,
}

fn nav() -> [(&'static str, Vec<NavItem>); 2] {
  let item = |route, label, icon, needs| NavItem { route, label, icon, needs };
  [
    (
      "Operations",
      vec![
        item(Route::Kiosk {}, "Kiosk", I::Tablet, None),
        item(Route::Team {}, "Team", I::Users, Some((Resource::TeamMembers, Level::Read))),
        item(Route::Sessions {}, "Sessions", I::Calendar, Some((Resource::Sessions, Level::Read))),
        item(Route::Locations {}, "Locations", I::Pin, Some((Resource::Locations, Level::Read))),
        item(
          Route::AttendancePage {},
          "Attendance",
          I::Attendance,
          Some((Resource::Attendance, Level::Read)),
        ),
        item(
          Route::Notifications {},
          "Notifications",
          I::Bell,
          Some((Resource::Notifications, Level::Read)),
        ),
        item(
          Route::Leaderboard {},
          "Leaderboard",
          I::Trophy,
          Some((Resource::Statistics, Level::Read)),
        ),
        item(
          Route::Achievements {},
          "Achievements",
          I::Award,
          Some((Resource::Statistics, Level::Read)),
        ),
        item(
          Route::Statistics {},
          "Statistics",
          I::Chart,
          Some((Resource::Statistics, Level::Read)),
        ),
      ],
    ),
    (
      "Admin",
      vec![
        item(Route::Users {}, "Users", I::Shield, Some((Resource::Users, Level::Read))),
        item(Route::Setup {}, "Setup", I::Sliders, Some((Resource::Settings, Level::Write))),
        item(Route::DevicePage {}, "This device", I::Monitor, None),
      ],
    ),
  ]
}

#[component]
fn Frame() -> Element {
  use_future(live::run);
  let route = use_route::<Route>();
  let mut dismissed = use_signal(|| false);
  let mut open = use_signal(|| false);
  #[cfg(feature = "desktop")]
  use_effect(|| {
    let kiosk = device::DEVICE.read().kiosk_mode;
    let window = dioxus::desktop::window();
    window.set_fullscreen(kiosk);
    window.set_always_on_top(kiosk);
  });
  let username = live::ME.read().as_ref().map(|me| me.user.username.clone()).unwrap_or_default();
  let groups: Vec<(&'static str, Vec<NavItem>)> = nav()
    .into_iter()
    .map(|(group, items)| {
      (group, items.into_iter().filter(|i| i.needs.is_none_or(|(r, l)| can(r, l))).collect())
    })
    .collect();
  let rail = groups.iter().map(|(_, items)| items.len()).sum::<usize>() > 2;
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
  let (link_color, link_label) = match LINK() {
    Link::Online => ("var(--color-success)", "Live"),
    Link::Connecting => ("var(--color-warning)", "Connecting"),
    Link::Offline => ("var(--color-error)", "Offline"),
  };
  rsx! {
    div { class: "flex h-dvh flex-col overflow-hidden",
      header { class: "z-30 flex h-14 shrink-0 items-center gap-3 border-b border-line bg-base-100 px-3",
        if rail {
          button {
            class: "btn btn-ghost btn-square",
            "aria-label": "Menu",
            onclick: move |_| open.set(!open()),
            Icon { i: I::Menu, class: "size-5" }
          }
        }
        Link { to: Route::Kiosk {}, class: "flex items-center gap-3 px-1",
          img { src: LOGO, class: "h-8 dark:hidden" }
          img { src: LOGO_WHITE, class: "hidden h-8 dark:block" }
          span { class: "hidden border-l border-line pl-3 font-bold sm:inline", "TimeKeeper" }
        }
        div { class: "ml-auto flex items-center gap-2",
          span { class: "mr-2 hidden items-center gap-2 text-sm text-base-content/70 sm:flex",
            ui::LiveDot { color: link_color }
            "{link_label}"
          }
          if !rail {
            Link {
              to: Route::DevicePage {},
              class: "btn btn-ghost btn-square",
              title: "This device",
              Icon { i: I::Monitor, class: "size-5" }
            }
          }
          ThemeButton {}
          span { class: "hidden text-sm font-semibold md:inline", "{username}" }
          button {
            class: "btn btn-ghost gap-2",
            onclick: move |_| live::sign_out(),
            Icon { i: I::LogOut }
            span { class: "hidden sm:inline", "Sign out" }
          }
        }
      }
      if let Some(text) = maintenance.filter(|_| !dismissed()) {
        div {
          role: "alert",
          class: "flex items-center gap-3 bg-warning px-4 py-2 text-sm text-warning-content",
          Icon { i: I::Warning }
          span { class: "flex-1", "{text}" }
          button {
            class: "btn btn-xs btn-ghost",
            onclick: move |_| dismissed.set(true),
            "Dismiss"
          }
        }
      }
      if LINK() == Link::Offline {
        div { class: "flex items-center gap-2 bg-error px-4 py-1.5 text-sm text-error-content",
          Icon { i: I::Refresh, class: "size-4 animate-spin" }
          "Lost the server. Trying again\u{2026}"
        }
      }
      div { class: "relative flex min-h-0 flex-1",
        if rail {
          if open() {
            div {
              class: "absolute inset-0 z-10 bg-black/20 animate-fade",
              onclick: move |_| open.set(false),
            }
          }
          nav {
            class: "absolute inset-y-0 left-0 z-20 flex flex-col overflow-y-auto overflow-x-hidden border-r border-line bg-base-100 py-2 transition-[width,transform] duration-200",
            class: if open() { "w-60 translate-x-0 shadow-xl" } else { "w-16 -translate-x-full md:translate-x-0" },
            for (group , items) in groups {
              div {
                class: "px-5 pt-3 pb-1 text-xs font-semibold text-base-content/55 whitespace-nowrap",
                class: if !open() { "invisible h-3 !p-0" },
                "{group}"
              }
              for item in items {
                Link {
                  to: item.route.clone(),
                  class: if item.route == route { "rail-link active" } else { "rail-link" },
                  title: "{item.label}",
                  onclick: move |_| open.set(false),
                  Icon { i: item.icon, class: "size-5" }
                  span { class: if !open() { "hidden" }, "{item.label}" }
                }
              }
            }
          }
        }
        main {
          class: "min-w-0 flex-1 overflow-y-auto overflow-x-hidden",
          class: if rail { "md:pl-16" },
          if blocked {
            ui::Page { title: "No access",
              ui::Empty { text: "This login can't open this page." }
            }
          } else {
            Outlet::<Route> {}
          }
        }
      }
    }
  }
}

#[component]
fn ThemeButton() -> Element {
  let theme = device::DEVICE.read().theme;
  let icon = match theme {
    device::Theme::System => I::Contrast,
    device::Theme::Light => I::Sun,
    device::Theme::Dark => I::Moon,
  };
  rsx! {
    button {
      class: "btn btn-ghost btn-square",
      title: "Theme: {theme.label()}. Click to change.",
      "aria-label": "Theme: {theme.label()}",
      onclick: move |_| device::update(|d| d.theme = d.theme.next()),
      Icon { i: icon, class: "size-5" }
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
    div { class: "grid min-h-dvh lg:grid-cols-[minmax(0,1fr)_32rem]",
      div { class: "relative hidden overflow-hidden bg-rail p-12 text-white lg:flex lg:flex-col",
        img { src: LOGO_WHITE, class: "h-12 self-start" }
        div { class: "mt-auto max-w-lg animate-rise",
          div { class: "eyebrow text-white", "TimeKeeper" }
          h1 { class: "mt-3 text-4xl font-bold leading-tight tracking-tight",
            "Check-ins, hours and sessions for the team."
          }
          p { class: "mt-4 text-white/60",
            "Sign in with a TimeKeeper login. Students and mentors check in at the kiosk and don't need one."
          }
        }
        img {
          src: CHEVRONS,
          class: "pointer-events-none absolute -right-24 -bottom-16 h-[28rem] opacity-[0.06]",
        }
      }
      div { class: "flex items-center justify-center bg-base-100 p-6",
        form { class: "flex w-full max-w-sm flex-col gap-3 animate-rise", onsubmit: submit,
          img { src: LOGO, class: "mb-6 h-10 self-start lg:hidden dark:hidden" }
          img { src: LOGO_WHITE, class: "mb-6 hidden h-10 self-start dark:block lg:!hidden" }
          if has_logo {
            img {
              src: "{device::base_url()}/api/logo",
              class: "mb-4 max-h-20 self-start",
            }
          }
          h2 { class: "text-2xl font-bold tracking-tight", "Sign in" }
          p { class: "mb-3 text-sm opacity-60", "Use the login your admin gave you." }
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
              class: "input input-lg w-full text-base",
              autocomplete: "username",
              autofocus: true,
              value: "{username}",
              oninput: move |e| username.set(e.value()),
            }
          }
          ui::Field { label: "Password",
            input {
              class: "input input-lg w-full text-base",
              r#type: "password",
              autocomplete: "current-password",
              value: "{password}",
              oninput: move |e| password.set(e.value()),
            }
          }
          if let Some(message) = error() {
            div {
              role: "alert",
              class: "flex items-center gap-2 border-l-4 border-error bg-error/10 px-3 py-2 text-sm animate-fade",
              Icon { i: I::Warning, class: "size-4 text-error" }
              "{message}"
            }
          }
          button {
            class: "btn btn-primary btn-lg mt-2 gap-2",
            r#type: "submit",
            disabled: busy(),
            if busy() {
              span { class: "loading loading-spinner loading-sm" }
            } else {
              Icon { i: I::LogIn, class: "size-5" }
            }
            "Sign in"
          }
        }
      }
    }
  }
}
