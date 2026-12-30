use std::{collections::BTreeMap, time::Duration};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Presence {
  All,
  Here,
  Away,
}

fn here_now(sessions: &[Session]) -> BTreeMap<Uuid, Timestamp> {
  let ids: Vec<Uuid> = sessions.iter().map(|s| s.id).collect();
  live::OPEN
    .read()
    .values()
    .filter(|a| ids.contains(&a.session_id))
    .map(|a| (a.team_member_id, a.check_in_time))
    .collect()
}

pub fn sort_key(name: &str) -> String {
  name.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

fn first_letter(name: &str) -> char {
  name.chars().find(|c| c.is_alphanumeric()).map_or('#', |c| {
    let c = c.to_ascii_uppercase();
    if c.is_ascii_alphabetic() { c } else { '#' }
  })
}

#[component]
pub fn Kiosk() -> Element {
  let mut now = use_signal(Timestamp::now);
  let mut touched = use_signal(Timestamp::now);
  let mut selected = use_signal(|| None::<Uuid>);
  let mut presence = use_signal(|| Presence::All);
  let mut kind = use_signal(|| None::<MemberType>);
  let mut search = use_signal(String::new);
  use_future(move || async move {
    loop {
      platform::sleep(Duration::from_secs(1)).await;
      let at = Timestamp::now();
      now.set(at);
      let idle = at.as_secs() - touched.peek().as_secs();
      if idle >= SELECT_IDLE_SECS && selected.peek().is_some() {
        selected.set(None);
      }
      if idle >= RESET_IDLE_SECS
        && (!search.peek().is_empty() || *presence.peek() != Presence::All || kind.peek().is_some())
      {
        search.set(String::new());
        presence.set(Presence::All);
        kind.set(None);
        document::eval("document.getElementById('tk-tiles')?.scrollTo({top:0,behavior:'smooth'})");
      }
    }
  });
  let mut shown = use_signal(|| None::<Shown>);
  let mut next_id = use_signal(|| 0_u64);
  let mut link = use_signal(|| None::<String>);
  let mut pin = use_signal(|| false);
  let mut busy = use_signal(|| None::<Uuid>);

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
  let tap = move |member: Uuid| {
    spawn(async move {
      selected.set(None);
      busy.set(Some(member));
      run(CheckMethod::Member(member), false).await;
      busy.set(None);
    });
  };

  let can_check = can(Resource::Attendance, Level::Write);
  let pin_enabled = live::SETTINGS.read().as_ref().is_some_and(|s| s.quick_pin_enabled);
  let sessions = device_sessions();
  let here = here_now(&sessions);
  let ended = sessions.first().is_some_and(|s| now() > s.end_time);
  let device_location = device::DEVICE.read().location_id.map(location_name);

  let mut members: Vec<TeamMember> = live::TEAM.read().values().cloned().collect();
  members.sort_by_key(|m| sort_key(&m.name()));
  let total = members.len();
  let visible: Vec<TeamMember> = members
    .into_iter()
    .filter(|m| kind().is_none_or(|k| m.member_type == k))
    .filter(|m| match presence() {
      Presence::All => true,
      Presence::Here => here.contains_key(&m.id),
      Presence::Away => !here.contains_key(&m.id),
    })
    .filter(|m| ui::matches(&search(), &[&m.name(), &m.first_name, &m.last_name]))
    .collect();
  let mut letters: Vec<char> = Vec::new();
  let visible: Vec<(TeamMember, Option<char>)> = visible
    .into_iter()
    .map(|m| {
      let c = first_letter(&m.name());
      let anchor = (letters.last() != Some(&c)).then_some(c);
      if anchor.is_some() {
        letters.push(c);
      }
      (m, anchor)
    })
    .collect();

  rsx! {
    if can_check {
      scan::Scanner { on_scan }
    }
    div {
      class: "flex h-full min-h-0 flex-col",
      onpointerdown: move |_| touched.set(Timestamp::now()),
      onkeydown: move |_| touched.set(Timestamp::now()),
      SessionBar {
        sessions: sessions.clone(),
        now: now(),
        device_location,
        here: here.len(),
      }
      div { class: "flex min-h-0 flex-1",
        div { class: "flex min-w-0 flex-1 flex-col",
          div { class: "flex flex-wrap items-center gap-2 border-b border-line bg-base-100 px-4 py-2.5",
            div { class: "join",
              for (p , label , count) in [
                  (Presence::All, "Everyone", total),
                  (Presence::Here, "Here", here.len()),
                  (Presence::Away, "Not here", total.saturating_sub(here.len())),
              ]
              {
                button {
                  class: "btn join-item h-11 gap-2",
                  class: if presence() == p { "btn-primary" } else { "btn-ghost border-line" },
                  onclick: move |_| presence.set(p),
                  "{label}"
                  span { class: "text-xs opacity-60 tabular-nums", "{count}" }
                }
              }
            }
            div { class: "join",
              for (k , label) in [
                  (None, "All"),
                  (Some(MemberType::Student), "Students"),
                  (Some(MemberType::Mentor), "Mentors"),
              ]
              {
                button {
                  class: "btn join-item h-11",
                  class: if kind() == k { "btn-primary" } else { "btn-ghost border-line" },
                  onclick: move |_| kind.set(k),
                  "{label}"
                }
              }
            }
            label { class: "input h-11 min-w-48 flex-1",
              Icon { i: I::Search, class: "size-4 opacity-50" }
              input {
                r#type: "search",
                placeholder: "Find your name",
                value: "{search}",
                oninput: move |e| search.set(e.value()),
              }
              if !search().is_empty() {
                button {
                  class: "btn btn-ghost btn-xs btn-square",
                  onclick: move |_| search.set(String::new()),
                  Icon { i: I::X }
                }
              }
            }
          }
          div { class: "flex min-h-0 flex-1",
            div {
              id: "tk-tiles",
              class: "min-h-0 flex-1 overflow-y-auto scroll-smooth p-4",
              if visible.is_empty() {
                ui::Empty {
                  text: if total == 0 { "No team members yet." } else { "Nobody matches." },
                }
              }
              div { class: "grid gap-2.5 [grid-template-columns:repeat(auto-fill,minmax(11.5rem,1fr))]",
                for (member , anchor) in visible {
                  Tile {
                    key: "{member.id}",
                    anchor,
                    since: here.get(&member.id).copied(),
                    now: now(),
                    overtime: ended,
                    selected: selected() == Some(member.id),
                    busy: busy() == Some(member.id),
                    enabled: can_check,
                    on_select: move |id| selected.set(Some(id)),
                    on_cancel: move |()| selected.set(None),
                    on_confirm: tap,
                    member,
                  }
                }
              }
            }
            if letters.len() > 6 {
              div { class: "hidden w-9 flex-col items-stretch justify-center border-l border-line bg-base-100 py-2 md:flex",
                for c in letters.iter().copied() {
                  button {
                    class: "flex-1 max-h-8 text-[0.6875rem] font-bold opacity-60 hover:opacity-100 hover:bg-primary/10 hover:text-primary",
                    onclick: move |_| {
                        document::eval(
                            &format!(
                                "document.querySelector('[data-letter=\"{c}\"]')?.scrollIntoView({{behavior:'smooth',block:'start'}})",
                            ),
                        );
                    },
                    "{c}"
                  }
                }
              }
            }
          }
        }
        aside { class: "hidden w-80 shrink-0 flex-col border-l border-line bg-base-100 xl:flex 2xl:w-96",
          div { class: "flex items-center justify-between border-b border-line px-4 py-3",
            div { class: "flex items-center gap-2",
              ui::LiveDot {}
              span { class: "eyebrow !opacity-80", "Here now" }
            }
            span { class: "text-sm font-bold tabular-nums text-success", "{here.len()}" }
          }
          div { class: "min-h-0 flex-1",
            HereNow { here: here.clone(), now: now(), overtime: ended }
          }
          if can_check {
            div { class: "flex flex-col gap-2 border-t border-line p-4",
              if pin_enabled {
                button {
                  class: "btn btn-primary h-14 text-base gap-3",
                  onclick: move |_| pin.set(true),
                  Icon { i: I::Hash, class: "size-5" }
                  "Enter PIN"
                }
              }
              div { class: "flex items-center gap-3 bg-base-200 px-3 py-2.5 text-xs",
                Icon { i: I::Nfc, class: "size-5 text-primary" }
                span { class: "opacity-70", "Tap your card on the reader, or tap your name." }
              }
            }
          }
        }
      }
      if can_check && pin_enabled {
        div { class: "border-t border-line bg-base-100 p-3 xl:hidden",
          button {
            class: "btn btn-primary btn-block h-14 text-base gap-3",
            onclick: move |_| pin.set(true),
            Icon { i: I::Hash, class: "size-5" }
            "Enter PIN"
          }
        }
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

const RESULT_MS: u64 = 3500;
const SELECT_IDLE_SECS: i64 = 8;
const RESET_IDLE_SECS: i64 = 60;

#[component]
fn SessionBar(
  sessions: Vec<Session>,
  now: Timestamp,
  device_location: Option<String>,
  here: usize,
) -> Element {
  let (clock, meridiem) = fmt::clock(now);
  let current = sessions.first().cloned();
  let next = sessions.get(1).cloned();
  let place = device_location.clone().unwrap_or_else(|| "No location set".to_owned());
  let Some(current) = current else {
    return rsx! {
      header { class: "flex items-center justify-between gap-6 bg-rail px-6 py-5 text-white",
        div {
          div { class: "eyebrow text-white", "{place}" }
          div { class: "mt-1 text-2xl font-bold", "No session scheduled" }
          if device_location.is_none() {
            Link {
              to: crate::route::Route::DevicePage {},
              class: "mt-1 inline-block text-sm text-brand-300 underline",
              "Set this device's location"
            }
          }
        }
        Clock { clock, meridiem, now }
      }
    };
  };
  let (start, end) = (current.start_time.as_secs(), current.end_time.as_secs());
  let t = now.as_secs();
  let (state, label, countdown, color) = if t < start {
    ("Upcoming", "Starts in", fmt::countdown(start - t), "var(--color-brand-400)")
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
  let id = current.id;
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
  let show_rsvps = can(Resource::SessionRsvps, Level::Read);
  rsx! {
    header { class: "bg-rail text-white",
      div { class: "flex flex-wrap items-center gap-x-8 gap-y-3 px-6 pt-4 pb-3",
        div { class: "min-w-0",
          div { class: "flex items-center gap-2",
            ui::LiveDot { color }
            span { class: "eyebrow !opacity-90", color, "{state}" }
            span { class: "text-white/40", "\u{00b7}" }
            span { class: "eyebrow text-white", "{place}" }
          }
          div { class: "mt-1 text-2xl font-bold tracking-tight",
            "{fmt::time(current.start_time)} \u{2013} {fmt::time(current.end_time)}"
          }
          if let Some(next) = next {
            div { class: "text-xs text-white/50",
              "Next: {fmt::date_time(next.start_time)}, {location_name(next.location_id)}"
            }
          }
        }
        div { class: "flex gap-px bg-white/10",
          Stat { label: "Here", value: here.to_string(), color: "var(--color-success)" }
          Stat { label: "Seen", value: seen.to_string(), color: "#ffffff" }
          if show_rsvps {
            Stat { label: "Going", value: going.to_string(), color: "var(--color-brand-300)" }
          }
        }
        div { class: "ml-auto flex items-end gap-8",
          div { class: "text-right",
            div { class: "eyebrow text-white", "{label}" }
            div { class: "text-3xl font-bold tabular-nums", color, "{countdown}" }
          }
          Clock { clock, meridiem, now }
        }
      }
      div { class: "h-1.5 bg-white/10",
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
fn Stat(label: String, value: String, color: String) -> Element {
  rsx! {
    div { class: "bg-rail px-4 py-1.5 min-w-20",
      div { class: "eyebrow text-white", "{label}" }
      div { class: "text-2xl font-bold tabular-nums", color: "{color}", "{value}" }
    }
  }
}

#[component]
fn Clock(clock: String, meridiem: String, now: Timestamp) -> Element {
  rsx! {
    div { class: "text-right",
      div { class: "text-xs text-white/50", "{fmt::long_date(now)}" }
      div { class: "flex items-baseline justify-end gap-1.5",
        span { class: "text-4xl font-bold tabular-nums tracking-tight", "{clock}" }
        span { class: "text-sm font-semibold text-white/60", "{meridiem}" }
      }
    }
  }
}

#[component]
fn Tile(
  member: TeamMember,
  anchor: Option<char>,
  since: Option<Timestamp>,
  now: Timestamp,
  overtime: bool,
  selected: bool,
  busy: bool,
  enabled: bool,
  on_select: EventHandler<Uuid>,
  on_cancel: EventHandler,
  on_confirm: EventHandler<Uuid>,
) -> Element {
  let id = member.id;
  let name = member.name();
  let mentor = member.member_type == MemberType::Mentor;
  let accent = match since {
    Some(_) if overtime => "var(--tk-overtime)",
    Some(_) => "var(--color-success)",
    None => "transparent",
  };
  rsx! {
    div {
      class: "tile flex h-[5.5rem] cursor-pointer flex-col justify-center overflow-hidden pl-4 pr-3",
      class: if since.is_some() { "bg-success/7" },
      class: if selected { "border-primary ring-2 ring-primary/30" },
      class: if !enabled { "cursor-default" },
      "data-letter": anchor.map(String::from),
      onclick: move |_| {
          if enabled && !selected && !busy {
              on_select.call(id);
          }
      },
      div { class: "absolute inset-y-0 left-0 w-1", background: accent }
      div { class: "flex items-center gap-3",
        ui::Avatar { name: name.clone(), mentor, class: "size-10 text-sm" }
        div { class: "min-w-0 flex-1",
          div { class: "truncate text-sm font-semibold leading-tight", "{name}" }
          div { class: "mt-1 flex items-center gap-1.5 text-xs",
            match since {
                Some(at) => rsx! {
                  span { class: "size-1.5 shrink-0", background: accent }
                  span { color: accent, class: "font-semibold", "Here" }
                  span { class: "opacity-60 tabular-nums", "{fmt::hours((now.as_secs() - at.as_secs()) as f64)}" }
                },
                None => rsx! {
                  span { class: "opacity-50",
                    if mentor {
                      "Mentor"
                    } else {
                      "Student"
                    }
                  }
                },
            }
          }
        }
      }
      if busy {
        div { class: "absolute inset-0 flex items-center justify-center bg-base-100/80 animate-fade",
          span { class: "loading loading-spinner loading-md text-primary" }
        }
      }
      if selected {
        div {
          class: "absolute inset-0 flex animate-fade",
          onclick: move |e| e.stop_propagation(),
          button {
            class: "flex flex-1 items-center justify-center gap-2 text-sm font-bold text-white",
            class: if since.is_some() { "bg-neutral" } else { "bg-primary" },
            onclick: move |_| on_confirm.call(id),
            Icon { i: if since.is_some() { I::LogOut } else { I::LogIn }, class: "size-5" }
            if since.is_some() {
              "Check out"
            } else {
              "Check in"
            }
          }
          button {
            class: "flex w-12 items-center justify-center bg-base-300 hover:bg-base-content/15",
            "aria-label": "Cancel",
            onclick: move |_| on_cancel.call(()),
            Icon { i: I::X, class: "size-5" }
          }
        }
      }
    }
  }
}

#[component]
fn HereNow(here: BTreeMap<Uuid, Timestamp>, now: Timestamp, overtime: bool) -> Element {
  let team = live::TEAM.read();
  let mut rows: Vec<(Uuid, String, bool, Timestamp)> = here
    .iter()
    .filter_map(|(id, at)| {
      let m = team.get(&id.to_string())?;
      Some((*id, m.name(), m.member_type == MemberType::Mentor, *at))
    })
    .collect();
  rows.sort_by_key(|r| std::cmp::Reverse(r.3));
  if rows.is_empty() {
    return rsx! {
      ui::Empty { text: "Nobody is checked in yet." }
    };
  }
  let count = rows.len();
  rsx! {
    ui::AutoScroll {
      items: count,
      render: move |()| {
          rsx! {
            div { class: "flex flex-col pb-2",
              for (id , name , mentor , at) in rows.clone() {
                div {
                  key: "{id}",
                  class: "flex items-center gap-3 border-b border-line/60 px-4 py-2.5 animate-flash",
                  ui::Avatar { name: name.clone(), mentor, class: "size-8 text-[0.6875rem]" }
                  div { class: "min-w-0 flex-1",
                    div { class: "truncate text-sm font-semibold", "{name}" }
                    div { class: "text-xs opacity-55", "since {fmt::time(at)}" }
                  }
                  span {
                    class: "text-xs font-semibold tabular-nums",
                    color: if overtime { "var(--tk-overtime)" } else { "var(--color-success)" },
                    "{fmt::hours((now.as_secs() - at.as_secs()) as f64)}"
                  }
                }
              }
            }
          }
      },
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
            div { class: "text-xs font-semibold uppercase tracking-[0.14em] text-white/80",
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
              class: "key h-16 !text-sm uppercase tracking-wider",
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
            "Check in / out"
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
