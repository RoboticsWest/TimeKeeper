use std::time::Duration;

use dioxus::prelude::*;
use shared::{
  Timestamp, Uuid,
  api::{CheckMethod, CheckRequest, CheckResult, RfidTagInput},
  model::{PermissionLevel as Level, Resource, RsvpStatus, Session, TeamMember},
};

use crate::{
  api, device, fmt,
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

pub async fn check(
  method: CheckMethod,
  location_id: Option<Uuid>,
  debounce: bool,
) -> Option<CheckResult> {
  let debounce_secs =
    if debounce { i64::from(device::DEVICE.peek().debounce_mins) * 60 } else { 0 };
  let request = CheckRequest { method, location_id, debounce_secs };
  match api::post::<CheckResult>("check", &request).await {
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

#[component]
pub fn Kiosk() -> Element {
  let mut now = use_signal(Timestamp::now);
  use_future(move || async move {
    loop {
      platform::sleep(Duration::from_secs(1)).await;
      now.set(Timestamp::now());
    }
  });
  let mut unknown = use_signal(|| None::<String>);
  let mut picking = use_signal(|| false);
  let mut pin = use_signal(|| false);
  let on_scan = move |uid: String| {
    spawn(async move {
      let location = device::DEVICE.peek().location_id;
      if location.is_none() {
        toast(
          Tone::Error,
          "No location set",
          "Choose this device's location under This device first.",
        );
        return;
      }
      if let Some(CheckResult::UnknownTag { tag }) =
        check(CheckMethod::Tag(uid), location, true).await
        && can(Resource::RfidTags, Level::Write)
      {
        unknown.set(Some(tag));
      }
    });
  };
  let can_check = can(Resource::Attendance, Level::Write);
  let pin_enabled = live::SETTINGS.read().as_ref().is_some_and(|s| s.quick_pin_enabled);
  let window = live::SETTINGS.read().as_ref().map_or(0, |s| s.check_in_window_secs);
  let sessions = device_sessions();
  let device_location = device::DEVICE.read().location_id.map(location_name);
  rsx! {
    div { class: "flex flex-col gap-6 p-6",
      if can_check {
        scan::Scanner { on_scan }
        div { class: "flex flex-wrap justify-center gap-3",
          button {
            class: "btn btn-primary btn-lg",
            onclick: move |_| picking.set(true),
            "Check in / out"
          }
          if pin_enabled {
            button {
              class: "btn btn-outline btn-lg",
              onclick: move |_| pin.set(true),
              "Sign in with PIN"
            }
          }
        }
      }
      SessionBar {
        sessions: sessions.clone(),
        now: now(),
        window,
        device_location,
      }
      CheckedIn { sessions }
    }
    if picking() {
      Picker { on_close: move |_| picking.set(false) }
    }
    if pin() {
      PinEntry { on_close: move |_| pin.set(false) }
    }
    if let Some(tag) = unknown() {
      LinkCard { tag, on_close: move |_| unknown.set(None) }
    }
  }
}

#[component]
fn SessionBar(
  sessions: Vec<Session>,
  now: Timestamp,
  window: i64,
  device_location: Option<String>,
) -> Element {
  let where_ = device_location.map(|l| format!(" \u{2014} {l}")).unwrap_or_default();
  let Some(current) = sessions.first().cloned() else {
    return rsx! {
      div { class: "card bg-base-100",
        div { class: "card-body items-center",
          h2 { class: "card-title", "No upcoming sessions{where_}" }
        }
      }
    };
  };
  let opens = current.start_time - Duration::from_secs(u64::try_from(window).unwrap_or(0));
  let upcoming = now < opens;
  let started = now >= current.start_time;
  let (label, countdown, tone) = if !started {
    ("Starts in", fmt::countdown(current.start_time.as_secs() - now.as_secs()), "")
  } else if now <= current.end_time {
    ("Ends in", fmt::countdown(current.end_time.as_secs() - now.as_secs()), "")
  } else {
    ("OVERTIME", fmt::countdown(now.as_secs() - current.end_time.as_secs()), "text-error")
  };
  let id = current.id;
  let checked_in = live::OPEN.read().values().filter(|a| a.session_id == id).count();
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
  let next = sessions.get(1).cloned();
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        div { class: "flex flex-wrap items-center justify-between gap-4",
          div {
            p { class: "text-sm opacity-70",
              if upcoming {
                "Upcoming session"
              } else {
                "Current session"
              }
            }
            h2 { class: "text-2xl font-bold", "{location_name(current.location_id)}" }
            p { "{fmt::span(current.start_time, current.end_time)}" }
          }
          div { class: "text-right",
            p { class: "text-sm opacity-70", "{label}" }
            p { class: "text-3xl font-bold tabular-nums {tone}", "{countdown}" }
          }
        }
        div { class: "stats stats-horizontal bg-base-200 mt-2",
          div { class: "stat",
            div { class: "stat-title", "Checked in" }
            div { class: "stat-value",
              if seen > 0 {
                "{checked_in} / {seen}"
              } else {
                "{checked_in}"
              }
            }
          }
          if show_rsvps {
            div { class: "stat",
              div { class: "stat-title", "Going" }
              div { class: "stat-value text-success", "{going}" }
            }
            div { class: "stat",
              div { class: "stat-title", "Not going" }
              div { class: "stat-value text-error", "{not_going}" }
            }
          }
        }
        if let Some(next) = next {
          p { class: "text-sm opacity-70 mt-2",
            "Next: {location_name(next.location_id)}, {fmt::span(next.start_time, next.end_time)}"
          }
        }
      }
    }
  }
}

#[component]
fn CheckedIn(sessions: Vec<Session>) -> Element {
  let ids: Vec<Uuid> = sessions.iter().map(|s| s.id).collect();
  let team = live::TEAM.read();
  let mut rows: Vec<(String, Timestamp)> = live::OPEN
    .read()
    .values()
    .filter(|a| ids.contains(&a.session_id))
    .filter_map(|a| Some((team.get(&a.team_member_id.to_string())?.name(), a.check_in_time)))
    .collect();
  rows.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        h2 { class: "card-title", "Checked in ({rows.len()})" }
        if rows.is_empty() {
          ui::Empty { text: "Nobody is checked in." }
        }
        div { class: "grid gap-2 sm:grid-cols-2 lg:grid-cols-3",
          for (name, at) in rows {
            div { class: "flex justify-between rounded-box bg-base-200 px-3 py-2",
              span { class: "font-semibold", "{name}" }
              span { class: "opacity-70", "since {fmt::time(at)}" }
            }
          }
        }
      }
    }
  }
}

#[component]
fn Picker(on_close: EventHandler) -> Element {
  let mut search = use_signal(String::new);
  let location = device::DEVICE.read().location_id;
  let open: Vec<Uuid> = live::OPEN.read().values().map(|a| a.team_member_id).collect();
  let mut members: Vec<TeamMember> = live::TEAM
    .read()
    .values()
    .filter(|m| ui::matches(&search(), &[&m.name(), &m.first_name, &m.last_name]))
    .cloned()
    .collect();
  members.sort_by_key(TeamMember::name);
  rsx! {
    ui::Modal { title: "Check in / out", on_close, wide: true,
      input {
        class: "input w-full mb-3",
        placeholder: "Search by name\u{2026}",
        autofocus: true,
        value: "{search}",
        oninput: move |e| search.set(e.value()),
      }
      div { class: "max-h-[60vh] overflow-y-auto flex flex-col gap-1",
        for member in members {
          div {
            key: "{member.id}",
            class: "flex items-center justify-between rounded-box px-3 py-2 hover:bg-base-200",
            span { "{member.name()}" }
            if open.contains(&member.id) {
              button {
                class: "btn btn-sm",
                onclick: move |_| async move {
                    check(CheckMethod::Member(member.id), location, false).await;
                },
                "Check out"
              }
            } else {
              button {
                class: "btn btn-sm btn-primary",
                onclick: move |_| async move {
                    check(CheckMethod::Member(member.id), location, false).await;
                },
                "Check in"
              }
            }
          }
        }
      }
      div { class: "modal-action",
        button { class: "btn", onclick: move |_| on_close.call(()), "Close" }
      }
    }
  }
}

#[component]
fn PinEntry(on_close: EventHandler) -> Element {
  let mut pin = use_signal(String::new);
  let submit = move |event: FormEvent| async move {
    event.prevent_default();
    let location = device::DEVICE.peek().location_id;
    if check(CheckMethod::Pin(pin()), location, true).await.is_some() {
      on_close.call(());
    }
    pin.set(String::new());
  };
  rsx! {
    ui::Modal { title: "Sign in with PIN", on_close,
      form { onsubmit: submit,
        input {
          class: "input input-lg w-full text-center tracking-widest",
          r#type: "password",
          inputmode: "numeric",
          autofocus: true,
          placeholder: "PIN",
          value: "{pin}",
          oninput: move |e| pin.set(e.value()),
        }
        div { class: "modal-action",
          button {
            class: "btn",
            r#type: "button",
            onclick: move |_| on_close.call(()),
            "Cancel"
          }
          button { class: "btn btn-primary", r#type: "submit", "Check in / out" }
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
        button { class: "btn", onclick: move |_| on_close.call(()), "Cancel" }
      }
    }
  }
}
