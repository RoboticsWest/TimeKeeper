use std::time::Duration;

use dioxus::prelude::*;
use shared::{
  Timestamp, Uuid,
  api::{CheckMethod, CheckRequest, CheckResult, RfidTagInput},
  model::{MemberType, PermissionLevel as Level, Resource, RsvpStatus, Session, TeamMember},
};

use crate::{
  api, device, fmt,
  icons::{I, Icon},
  live::{self, can},
  platform, scan,
  ui::{self, Tone, toast},
};

fn device_sessions() -> Vec<Session> {
  let location = device::DEVICE.read().location_id;
  let mut sessions: Vec<Session> = live::SESSIONS
    .read()
    .values()
    .filter(|s| !s.finished && location.is_none_or(|l| s.location_id == l))
    .cloned()
    .collect();
  sessions.sort_by_key(|s| s.start_time);
  sessions
}

fn location_name(id: Uuid) -> String {
  live::LOCATIONS
    .read()
    .get(&id.to_string())
    .map_or_else(|| "Unknown".to_owned(), |l| l.name.clone())
}

pub async fn submit(
  method: CheckMethod,
  location_id: Option<Uuid>,
  debounce: bool,
) -> Result<CheckResult, String> {
  let debounce_secs =
    if debounce { i64::from(device::DEVICE.peek().debounce_mins) * 60 } else { 0 };
  let request = CheckRequest { method, location_id, debounce_secs };
  api::post::<CheckResult>("check", &request).await
}

pub async fn check(
  method: CheckMethod,
  location_id: Option<Uuid>,
  debounce: bool,
) -> Option<CheckResult> {
  match submit(method, location_id, debounce).await {
    Ok(result) => {
      announce(&result);
      Some(result)
    }
    Err(error) => {
      toast(Tone::Error, "Check-in failed", &error);
      None
    }
  }
}

fn announce(result: &CheckResult) {
  match result {
    CheckResult::CheckedIn { name, at, .. } => {
      toast(Tone::Success, "Checked in", &format!("{name}\n{}", fmt::time(*at)))
    }
    CheckResult::CheckedOut { name, at, late, .. } => {
      let note = if *late { " (after the session ended)" } else { "" };
      toast(Tone::Info, "Checked out", &format!("{name}\n{}{note}", fmt::time(*at)));
    }
    CheckResult::TooSoon { name, wait_secs, .. } => {
      toast(
        Tone::Warning,
        "Too soon",
        &format!("{name}\nWait {} before scanning again.", fmt::countdown(*wait_secs)),
      );
    }
    CheckResult::NoSession { name, .. } => {
      toast(Tone::Info, "No session", &format!("{name}\nNo session is running at this location."));
    }
    CheckResult::UnknownTag { tag } => {
      toast(Tone::Error, "Unknown card", &format!("{tag} isn't linked to anyone."))
    }
  }
}

#[derive(Clone, PartialEq)]
struct Shown {
  id: u64,
  outcome: Result<CheckResult, String>,
}

pub fn sort_key(name: &str) -> String {
  name.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

const RESULT_MS: u64 = 3500;

#[component]
pub fn Kiosk() -> Element {
  let mut now = use_signal(Timestamp::now);
  use_future(move || async move {
    loop {
      platform::sleep(Duration::from_secs(1)).await;
      now.set(Timestamp::now());
    }
  });
  let mut shown = use_signal(|| None::<Shown>);
  let mut next_id = use_signal(|| 0_u64);
  let mut link = use_signal(|| None::<String>);
  let mut pin = use_signal(|| false);
  let mut picking = use_signal(|| false);

  let mut show = move |outcome: Result<CheckResult, String>| {
    let id = next_id() + 1;
    next_id.set(id);
    shown.set(Some(Shown { id, outcome }));
    spawn(async move {
      platform::sleep(Duration::from_millis(RESULT_MS)).await;
      if shown.peek().as_ref().is_some_and(|s| s.id == id) {
        shown.set(None);
      }
    });
  };
  let run = move |method: CheckMethod, debounce: bool| async move {
    let location = device::DEVICE.peek().location_id;
    if location.is_none() {
      show(Err("This device has no location yet. Set it under This device.".to_owned()));
      return;
    }
    let outcome = submit(method, location, debounce).await;
    show(outcome);
  };
  let on_scan = move |uid: String| {
    spawn(async move {
      run(CheckMethod::Tag(uid), true).await;
    });
  };

  let can_check = can(Resource::Attendance, Level::Write);
  let pin_enabled = live::SETTINGS.read().as_ref().is_some_and(|s| s.quick_pin_enabled);
  let sessions = device_sessions();
  let device_location = device::DEVICE.read().location_id.map(location_name);

  rsx! {
    if can_check {
      scan::Scanner { on_scan }
    }
    div { class: "flex h-full min-h-0 flex-col gap-4 p-6",
      if can_check {
        div { class: "flex flex-wrap items-center justify-center gap-3",
          button {
            class: "btn btn-primary btn-lg gap-2",
            onclick: move |_| picking.set(true),
            Icon { i: I::UserCheck, class: "size-5" }
            "Check in / out"
          }
          if pin_enabled {
            button {
              class: "btn btn-outline btn-primary btn-lg gap-2",
              onclick: move |_| pin.set(true),
              Icon { i: I::Hash, class: "size-5" }
              "Sign in with PIN"
            }
          }
          span { class: "flex items-center gap-2 text-sm text-base-content/70",
            Icon { i: I::Nfc, class: "size-5 text-primary" }
            "or tap your card"
          }
        }
      }
      SessionInfo { sessions: sessions.clone(), now: now(), device_location }
      CheckedIn { sessions, now: now() }
    }
    if picking() {
      Picker {
        on_close: move |()| picking.set(false),
        on_pick: move |member: Uuid| {
            picking.set(false);
            spawn(async move {
                run(CheckMethod::Member(member), false).await;
            });
        },
      }
    }
    if pin() {
      PinPad {
        on_close: move |()| pin.set(false),
        on_submit: move |code: String| {
            pin.set(false);
            spawn(async move {
                run(CheckMethod::Pin(code), true).await;
            });
        },
      }
    }
    if let Some(s) = shown() {
      ResultScreen {
        key: "{s.id}",
        outcome: s.outcome,
        can_link: can(Resource::RfidTags, Level::Write),
        on_close: move |()| shown.set(None),
        on_link: move |tag| {
            shown.set(None);
            link.set(Some(tag));
        },
      }
    }
    if let Some(tag) = link() {
      LinkCard { tag, on_close: move |_| link.set(None) }
    }
  }
}

#[component]
fn SessionInfo(sessions: Vec<Session>, now: Timestamp, device_location: Option<String>) -> Element {
  let next = sessions.get(1).cloned();
  let current = sessions.first().cloned();
  let window = live::SETTINGS.read().as_ref().map_or(0, |s| s.check_in_window_secs);
  let place = device_location.unwrap_or_else(|| "No location set".to_owned());
  rsx! {
    div { class: "grid gap-4 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]",
      match current {
          None => rsx! {
            div { class: "card flex flex-row items-center gap-3 px-5 py-4",
              Icon { i: I::Calendar, class: "size-5 text-base-content/60" }
              div {
                div { class: "font-semibold", "No session scheduled" }
                div { class: "text-sm text-base-content/70", "{place}" }
              }
            }
          },
          Some(current) => rsx! {
            Current { session: current, now, window, place }
          },
      }
      div { class: "card px-5 py-4",
        div { class: "flex items-center gap-2 text-sm font-semibold text-base-content/70",
          Icon { i: I::ChevronRight }
          "Next"
        }
        match next {
            Some(next) => rsx! {
              div { class: "mt-1 font-semibold", "{fmt::date_time(next.start_time)}" }
              div { class: "text-sm text-base-content/70",
                "until {fmt::time(next.end_time)}, {location_name(next.location_id)}"
              }
            },
            None => rsx! {
              div { class: "mt-1 text-sm text-base-content/70", "Nothing else scheduled" }
            },
        }
      }
    }
  }
}

#[component]
fn Current(session: Session, now: Timestamp, window: i64, place: String) -> Element {
  let (start, end, t) = (session.start_time.as_secs(), session.end_time.as_secs(), now.as_secs());
  let upcoming = t < start - window;
  let (state, label, countdown, color) = if t < start {
    ("Upcoming", "Starts in", fmt::countdown(start - t), "var(--color-primary)")
  } else if t <= end {
    ("In session", "Ends in", fmt::countdown(end - t), "var(--color-success)")
  } else {
    ("Overtime", "Over by", fmt::countdown(t - end), "var(--tk-overtime)")
  };
  #[allow(clippy::cast_precision_loss)]
  let progress = if t < start {
    0.0
  } else {
    ((t - start) as f64 / (end - start).max(1) as f64).min(1.0) * 100.0
  };
  let id = session.id;
  let here = live::OPEN.read().values().filter(|a| a.session_id == id).count();
  let seen = {
    let attendance = live::ATTENDANCE.read();
    let mut members: Vec<Uuid> =
      attendance.values().filter(|a| a.session_id == id).map(|a| a.team_member_id).collect();
    members.sort_unstable();
    members.dedup();
    members.len()
  };
  let rsvps = live::RSVPS.read();
  let going =
    rsvps.values().filter(|r| r.session_id == id && r.status == RsvpStatus::Going).count();
  let not_going =
    rsvps.values().filter(|r| r.session_id == id && r.status == RsvpStatus::NotGoing).count();
  let show_rsvps = can(Resource::SessionRsvps, Level::Read);
  rsx! {
    div {
      class: "card overflow-hidden",
      class: if !upcoming { "border-primary/30" },
      div { class: "flex flex-wrap items-center gap-x-8 gap-y-3 px-5 py-4",
        div { class: "min-w-0",
          div { class: "flex items-center gap-2 text-sm font-semibold", color,
            ui::LiveDot { color }
            "{state}"
            span { class: "font-normal text-base-content/60", "\u{00b7} {place}" }
          }
          div { class: "mt-1 text-xl font-bold",
            "{fmt::time(session.start_time)} \u{2013} {fmt::time(session.end_time)}"
          }
        }
        div { class: "flex gap-5 text-sm",
          Count { icon: I::Users, value: here, label: "here", color: "var(--color-success)" }
          Count { icon: I::UserCheck, value: seen, label: "seen", color: "var(--color-base-content)" }
          if show_rsvps {
            Count { icon: I::Check, value: going, label: "going", color: "var(--color-primary)" }
            if not_going > 0 {
              Count { icon: I::X, value: not_going, label: "not going", color: "var(--color-error)" }
            }
          }
        }
        div { class: "ml-auto text-right",
          div { class: "text-sm text-base-content/70", "{label}" }
          div { class: "text-2xl font-bold tabular-nums", color, "{countdown}" }
        }
      }
      div { class: "h-1 bg-base-200",
        div {
          class: "h-full transition-[width] duration-1000 ease-linear",
          width: "{progress:.2}%",
          background: color,
        }
      }
    }
  }
}

#[component]
fn Count(icon: I, value: usize, label: String, color: String) -> Element {
  rsx! {
    div { class: "flex items-center gap-1.5",
      span { color: "{color}",
        Icon { i: icon }
      }
      span { class: "text-lg font-bold tabular-nums", color: "{color}", "{value}" }
      span { class: "text-base-content/70", "{label}" }
    }
  }
}

#[component]
fn CheckedIn(sessions: Vec<Session>, now: Timestamp) -> Element {
  let ids: Vec<Uuid> = sessions.iter().map(|s| s.id).collect();
  let overtime: Vec<Uuid> = sessions.iter().filter(|s| now > s.end_time).map(|s| s.id).collect();
  let team = live::TEAM.read();
  let session_place: Vec<(Uuid, String)> =
    sessions.iter().map(|s| (s.id, location_name(s.location_id))).collect();
  let mut rows: Vec<(Uuid, String, bool, String, Timestamp, bool)> = live::OPEN
    .read()
    .values()
    .filter(|a| ids.contains(&a.session_id))
    .filter_map(|a| {
      let m = team.get(&a.team_member_id.to_string())?;
      let place =
        session_place.iter().find(|(id, _)| *id == a.session_id).map(|(_, p)| p.clone())?;
      Some((
        a.id,
        m.name(),
        m.member_type == MemberType::Mentor,
        place,
        a.check_in_time,
        overtime.contains(&a.session_id),
      ))
    })
    .collect();
  rows.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| a.1.cmp(&b.1)));
  let count = rows.len();
  rsx! {
    div { class: "card flex min-h-0 flex-1 flex-col overflow-hidden",
      div { class: "grid grid-cols-[2fr_1fr_1fr_1fr_1fr] border-b border-line px-5 py-3 text-sm font-semibold text-base-content/75",
        span { "Team member ({count})" }
        span { "Type" }
        span { "Location" }
        span { "Time in" }
        span { class: "text-right", "Here for" }
      }
      div { class: "min-h-0 flex-1",
        if rows.is_empty() {
          ui::Empty { text: "Nobody is checked in." }
        } else {
          ui::AutoScroll {
            items: count,
            secs_per_item: 2.0,
            render: move |()| rsx! {
              div {
                for (id , name , mentor , place , at , late) in rows.clone() {
                  div {
                    key: "{id}",
                    class: "grid grid-cols-[2fr_1fr_1fr_1fr_1fr] items-center px-5 py-2.5 even:bg-base-200/60",
                    span { class: "truncate font-semibold", "{name}" }
                    span {
                      span { class: if mentor { "badge bg-brand-700 text-white border-0" } else { "badge bg-primary/12 text-primary border-0" },
                        if mentor {
                          "Mentor"
                        } else {
                          "Student"
                        }
                      }
                    }
                    span { class: "truncate text-base-content/80", "{place}" }
                    span { class: "tabular-nums", "{fmt::time(at)}" }
                    span {
                      class: "text-right font-semibold tabular-nums",
                      color: if late { "var(--tk-overtime)" } else { "var(--color-success)" },
                      "{fmt::hours((now.as_secs() - at.as_secs()) as f64)}"
                    }
                  }
                }
              }
            },
          }
        }
      }
    }
  }
}

#[component]
fn Picker(on_close: EventHandler, on_pick: EventHandler<Uuid>) -> Element {
  let mut search = use_signal(String::new);
  let open: Vec<(Uuid, Timestamp)> =
    live::OPEN.read().values().map(|a| (a.team_member_id, a.check_in_time)).collect();
  let mut members: Vec<TeamMember> = live::TEAM
    .read()
    .values()
    .filter(|m| ui::matches(&search(), &[&m.name(), &m.first_name, &m.last_name]))
    .cloned()
    .collect();
  members.sort_by_key(|m| sort_key(&m.name()));
  rsx! {
    ui::Modal { title: "Check in / out", on_close, wide: true,
      label { class: "input input-lg mb-3 w-full",
        Icon { i: I::Search, class: "size-5 text-base-content/50" }
        input {
          r#type: "search",
          placeholder: "Type your name",
          onmounted: move |e| async move {
              let _ = e.set_focus(true).await;
          },
          value: "{search}",
          oninput: move |e| search.set(e.value()),
        }
      }
      div { class: "-mx-2 flex max-h-[60vh] flex-col overflow-y-auto",
        if members.is_empty() {
          ui::Empty { text: "Nobody matches." }
        }
        for member in members {
          {
              let since = open.iter().find(|(id, _)| *id == member.id).map(|(_, at)| *at);
              let id = member.id;
              rsx! {
                button {
                  key: "{member.id}",
                  class: "flex items-center gap-3 px-2 py-2 text-left hover:bg-base-200",
                  onclick: move |_| on_pick.call(id),
                  ui::Avatar {
                    name: member.name(),
                    mentor: member.member_type == MemberType::Mentor,
                    class: "size-9 text-xs",
                  }
                  div { class: "min-w-0 flex-1",
                    div { class: "truncate font-semibold", "{member.name()}" }
                    if let Some(at) = since {
                      div { class: "text-sm text-success", "Here since {fmt::time(at)}" }
                    }
                  }
                  if since.is_some() {
                    span { class: "btn btn-sm btn-outline gap-1.5",
                      Icon { i: I::LogOut }
                      "Check out"
                    }
                  } else {
                    span { class: "btn btn-sm btn-primary gap-1.5",
                      Icon { i: I::LogIn }
                      "Check in"
                    }
                  }
                }
              }
          }
        }
      }
    }
  }
}

#[component]
fn ResultScreen(
  outcome: Result<CheckResult, String>,
  can_link: bool,
  on_close: EventHandler,
  on_link: EventHandler<String>,
) -> Element {
  let (color, icon, eyebrow, title, detail) = match &outcome {
    Ok(CheckResult::CheckedIn { name, at, .. }) => (
      "var(--color-success)",
      I::LogIn,
      "Checked in".to_owned(),
      format!("Welcome, {name}"),
      format!("Checked in at {}", fmt::time(*at)),
    ),
    Ok(CheckResult::CheckedOut { name, at, late, .. }) => (
      if *late { "var(--tk-overtime)" } else { "var(--color-primary)" },
      I::LogOut,
      "Checked out".to_owned(),
      format!("See you, {name}"),
      if *late {
        format!("Checked out at {}, after the session ended", fmt::time(*at))
      } else {
        format!("Checked out at {}", fmt::time(*at))
      },
    ),
    Ok(CheckResult::TooSoon { name, wait_secs, .. }) => (
      "var(--color-warning)",
      I::Timer,
      "Too soon".to_owned(),
      name.clone(),
      format!("You just scanned. Try again in {}.", fmt::countdown(*wait_secs)),
    ),
    Ok(CheckResult::NoSession { name, .. }) => (
      "var(--color-neutral)",
      I::Calendar,
      "No session".to_owned(),
      name.clone(),
      "No session is running here right now.".to_owned(),
    ),
    Ok(CheckResult::UnknownTag { tag }) => (
      "var(--color-error)",
      I::Card,
      "Unknown card".to_owned(),
      "This card isn't linked".to_owned(),
      format!("Card {tag}. Ask a mentor to link it."),
    ),
    Err(error) => (
      "var(--color-error)",
      I::Warning,
      "Not recorded".to_owned(),
      error.clone(),
      "Try again, or ask a mentor.".to_owned(),
    ),
  };
  let unknown = match &outcome {
    Ok(CheckResult::UnknownTag { tag }) if can_link => Some(tag.clone()),
    _ => None,
  };
  rsx! {
    div {
      class: "fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-6 backdrop-blur-sm animate-fade",
      onclick: move |_| on_close.call(()),
      div {
        class: "w-full max-w-lg overflow-hidden bg-base-100 animate-pop",
        box_shadow: "var(--tk-lift)",
        div {
          class: "flex items-center gap-5 px-8 py-7 text-white",
          background: color,
          div { class: "flex size-16 items-center justify-center bg-white/15",
            Icon { i: icon, class: "size-9" }
          }
          div {
            div { class: "text-sm font-semibold text-white/85",
              "{eyebrow}"
            }
            div { class: "mt-1 text-2xl font-bold leading-tight", "{title}" }
          }
        }
        div { class: "px-8 py-6 text-lg", "{detail}" }
        if let Some(tag) = unknown {
          div { class: "px-8 pb-6",
            button {
              class: "btn btn-primary btn-lg w-full",
              onclick: move |e| {
                  e.stop_propagation();
                  on_link.call(tag.clone());
              },
              Icon { i: I::Card, class: "size-5" }
              "Link this card"
            }
          }
        }
        div { class: "h-1 bg-base-200",
          div {
            class: "drain h-full",
            background: color,
            animation_duration: "{RESULT_MS}ms",
          }
        }
      }
    }
  }
}

#[component]
fn PinPad(on_close: EventHandler, on_submit: EventHandler<String>) -> Element {
  let mut code = use_signal(String::new);
  let mut press = move |c: char| {
    if code.peek().len() < 12 {
      code.write().push(c);
    }
  };
  let enter = move || {
    let value = code();
    if !value.is_empty() {
      on_submit.call(value);
    }
  };
  rsx! {
    div {
      class: "fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-sm animate-fade",
      "data-no-scan": "true",
      onclick: move |_| on_close.call(()),
      div {
        class: "w-full max-w-sm bg-base-100 animate-pop",
        box_shadow: "var(--tk-lift)",
        onclick: move |e| e.stop_propagation(),
        div { class: "flex items-center justify-between border-b border-line px-5 py-4",
          div { class: "flex items-center gap-2 font-bold",
            Icon { i: I::Hash, class: "size-5 text-primary" }
            "Enter your PIN"
          }
          button {
            class: "btn btn-ghost btn-sm btn-square",
            "aria-label": "Close",
            onclick: move |_| on_close.call(()),
            Icon { i: I::X }
          }
        }
        form {
          class: "p-5",
          onsubmit: move |e| {
              e.prevent_default();
              enter();
          },
          input {
            class: "h-16 w-full border border-line bg-base-200 text-center text-3xl tracking-[0.5em] outline-none focus:border-primary",
            r#type: "password",
            inputmode: "none",
            autocomplete: "off",
            onmounted: move |e| async move {
                let _ = e.set_focus(true).await;
            },
            value: "{code}",
            oninput: move |e| code.set(e.value().chars().filter(char::is_ascii_digit).collect()),
          }
          div { class: "mt-4 grid grid-cols-3 gap-2",
            for c in ['1', '2', '3', '4', '5', '6', '7', '8', '9'] {
              button {
                r#type: "button",
                class: "key h-16",
                onclick: move |_| press(c),
                "{c}"
              }
            }
            button {
              r#type: "button",
              class: "key h-16 !text-base",
              onclick: move |_| code.set(String::new()),
              "Clear"
            }
            button {
              r#type: "button",
              class: "key h-16",
              onclick: move |_| press('0'),
              "0"
            }
            button {
              r#type: "button",
              class: "key h-16 flex items-center justify-center",
              "aria-label": "Delete",
              onclick: move |_| {
                  code.write().pop();
              },
              Icon { i: I::Backspace, class: "size-6" }
            }
          }
          button {
            r#type: "submit",
            class: "btn btn-primary btn-block mt-3 h-14 text-base",
            disabled: code().is_empty(),
            "Enter"
          }
        }
      }
    }
  }
}

#[component]
fn LinkCard(tag: String, on_close: EventHandler) -> Element {
  let mut search = use_signal(String::new);
  let mut members: Vec<TeamMember> =
    live::TEAM.read().values().filter(|m| ui::matches(&search(), &[&m.name()])).cloned().collect();
  members.sort_by_key(TeamMember::name);
  rsx! {
    ui::Modal { title: "Link this card", on_close,
      p { class: "mb-3", "Card {tag} isn't linked to anyone. Pick who it belongs to." }
      input {
        class: "input w-full mb-3",
        placeholder: "Search by name\u{2026}",
        value: "{search}",
        oninput: move |e| search.set(e.value()),
      }
      div { class: "max-h-[50vh] overflow-y-auto flex flex-col gap-1",
        for member in members {
          button {
            key: "{member.id}",
            class: "btn btn-ghost justify-start",
            onclick: {
                let tag = tag.clone();
                let name = member.name();
                move |_| {
                    let input = RfidTagInput {
                        team_member_id: member.id,
                        tag: tag.clone(),
                    };
                    let name = name.clone();
                    async move {
                        if ui::done(
                                api::post::<serde_json::Value>("rfid-tags", &input).await,
                                &format!("Linked to {name}"),
                            )
                            .is_some()
                        {
                            on_close.call(());
                        }
                    }
                }
            },
            "{member.name()}"
          }
        }
      }
      div { class: "modal-action",
        button { class: "btn btn-ghost", onclick: move |_| on_close.call(()), "Cancel" }
      }
    }
  }
}
