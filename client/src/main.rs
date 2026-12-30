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
  let mut collapsed = use_signal(|| None::<bool>);
  let mut drawer = use_signal(|| false);
  #[cfg(feature = "desktop")]
  use_effect(|| {
    let kiosk = device::DEVICE.read().kiosk_mode;
    let window = dioxus::desktop::window();
    window.set_fullscreen(kiosk);
    window.set_always_on_top(kiosk);
  });
  let on_kiosk = route == (Route::Kiosk {});
  let narrow = collapsed().unwrap_or(on_kiosk);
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
  let (link_color, link_label) = match LINK() {
    Link::Online => ("var(--color-success)", "Live"),
    Link::Connecting => ("var(--color-warning)", "Connecting"),
    Link::Offline => ("var(--color-error)", "Offline"),
  };
  rsx! {
    div { class: "flex h-dvh overflow-hidden",
      if drawer() {
        div {
          class: "fixed inset-0 z-30 bg-black/50 animate-fade lg:hidden",
          onclick: move |_| drawer.set(false),
        }
      }
      aside {
        class: "bg-rail text-white fixed inset-y-0 left-0 z-40 flex flex-col transition-[width,transform] duration-200 lg:static lg:translate-x-0",
        class: if narrow { "lg:w-16" } else { "lg:w-60" },
        class: if drawer() { "w-60 translate-x-0" } else { "w-60 -translate-x-full" },
        div { class: "flex h-16 items-center border-b border-white/8 px-4",
          if narrow {
            img { src: CHEVRONS, class: "hidden h-6 lg:block mx-auto" }
            img { src: LOGO_WHITE, class: "h-8 lg:hidden" }
          } else {
            img { src: LOGO_WHITE, class: "h-8" }
          }
        }
        nav { class: "flex-1 overflow-y-auto overflow-x-hidden py-3",
          for (group, items) in nav() {
            div { class: "px-5 pt-4 pb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-white/35",
              class: if narrow { "lg:invisible lg:h-3 lg:p-0" },
              "{group}"
            }
            for item in items.into_iter().filter(|i| i.needs.is_none_or(|(r, l)| can(r, l))) {
              Link {
                to: item.route.clone(),
                class: if item.route == route { "rail-link active" } else { "rail-link" },
                title: "{item.label}",
                onclick: move |_| drawer.set(false),
                Icon { i: item.icon, class: "size-[1.125rem]" }
                span { class: if narrow { "lg:hidden" }, "{item.label}" }
              }
            }
          }
        }
        div { class: "border-t border-white/8 p-3 flex flex-col gap-2",
          div {
            class: "flex items-center gap-2 px-1 text-xs text-white/60",
            class: if narrow { "lg:justify-center" },
            title: "{link_label}",
            ui::LiveDot { color: link_color }
            span { class: if narrow { "lg:hidden" }, "{link_label}" }
          }
          div {
            class: "flex items-center gap-2",
            class: if narrow { "lg:flex-col" },
            div {
              class: "flex min-w-0 flex-1 items-center gap-2",
              class: if narrow { "lg:hidden" },
              span { class: "flex size-7 items-center justify-center bg-white/10 text-[0.6875rem] font-bold",
                "{ui::initials(&username)}"
              }
              span { class: "truncate text-sm", "{username}" }
            }
            button {
              class: "btn btn-ghost btn-sm btn-square text-white/70 hover:text-white hover:bg-white/10 border-0",
              title: "Sign out",
              onclick: move |_| live::sign_out(),
              Icon { i: I::LogOut }
            }
            button {
              class: "btn btn-ghost btn-sm btn-square text-white/70 hover:text-white hover:bg-white/10 border-0 hidden lg:inline-flex",
              title: if narrow { "Expand" } else { "Collapse" },
              onclick: move |_| collapsed.set(Some(!narrow)),
              Icon { i: if narrow { I::ChevronRight } else { I::ChevronLeft } }
            }
          }
        }
      }
      div { class: "flex min-w-0 flex-1 flex-col",
        div { class: "flex h-14 items-center gap-3 border-b border-line bg-base-100 px-3 lg:hidden",
          button {
            class: "btn btn-ghost btn-square",
            "aria-label": "Menu",
            onclick: move |_| drawer.set(true),
            Icon { i: I::Menu, class: "size-5" }
          }
          img { src: LOGO, class: "h-7" }
        }
        if let Some(text) = maintenance.filter(|_| !dismissed()) {
          div {
            role: "alert",
            class: "flex items-center gap-3 bg-warning px-4 py-2 text-sm text-warning-content animate-fade",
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
          div { class: "flex items-center gap-2 bg-error px-4 py-1.5 text-sm text-error-content animate-fade",
            Icon { i: I::Refresh, class: "size-4 animate-spin" }
            "Lost the server. Trying again\u{2026}"
          }
        }
        main { class: "relative flex-1 overflow-y-auto overflow-x-hidden",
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
          img { src: LOGO, class: "mb-6 h-10 self-start lg:hidden" }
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
